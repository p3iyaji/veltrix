use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use serde_json::{Value, json};

use super::*;
use crate::discovery::{detectors, run};
use crate::test_support::TempDir;

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let p = e.path();
        let name = e.file_name();
        if name == "expected.json" || name == "boot.json" {
            continue;
        }
        if p.is_dir() {
            copy(&p, &to.join(&name));
        } else {
            std::fs::copy(&p, to.join(&name)).unwrap();
        }
    }
}

fn fixture(t: &TempDir, name: &str) -> std::path::PathBuf {
    let dir = t.path().join(name);
    copy(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures")
            .join(name),
        &dir,
    );
    dir
}

/// Discovery's result for `dir`, with every question answered as proposed (the first candidate
/// when there's no value) and `extra` answers on top.
fn answered(dir: &Path, extra: &[(&str, Value)]) -> Value {
    let o = run::discover(
        dir,
        dir,
        &detectors::built_in().unwrap(),
        None,
        &BTreeMap::new(),
        Instant::now() + run::RUN_TIME,
    )
    .unwrap();
    let mut r = run::result(
        "0190f6a0-0000-7000-8000-000000000001",
        &run::Repository::default(),
        "0.1.0",
        &BTreeMap::new(),
        None,
        &o,
    );
    let asked: Vec<String> = r["requires_confirmation"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    for k in asked {
        let f = &mut r["fields"][&k];
        if f["value"].is_null() {
            f["value"] = f["candidates"][0]["value"].clone();
        }
    }
    for (k, v) in extra {
        r["fields"][*k]["value"] = v.clone();
    }
    r["requires_confirmation"] = json!([]);
    r
}

fn catalogue() -> Catalogue {
    Catalogue::load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/catalogue/v1/examples/bundle"),
        "2026.11.1",
    )
    .unwrap()
}

fn status(plan: &Plan, path: &str) -> Status {
    plan.items
        .iter()
        .find(|i| i.path == path)
        .unwrap_or_else(|| {
            panic!(
                "no {path} in {:?}",
                plan.items.iter().map(|i| &i.path).collect::<Vec<_>>()
            )
        })
        .status
}

#[test]
fn without_a_catalogue_it_writes_what_it_can() {
    let t = TempDir::new("gen-nocat");
    let dir = fixture(&t, "laravel-13-mysql-redis");
    let r = answered(&dir, &[]);
    let plan = plan(&dir, "Shop", "shop", &r, None, None);
    assert!(plan.findings.is_empty(), "{:?}", plan.findings);
    assert_eq!(status(&plan, ".veltrix/project.json"), Status::New);
    for waits in [
        ".veltrix/dependencies.json",
        ".veltrix/pipeline.json",
        "Dockerfile",
        ".dockerignore",
    ] {
        assert_eq!(status(&plan, waits), Status::Waiting, "{waits}");
    }
    // The trusted-proxies change (E15-08) is proposed.
    let proxies = plan.items.iter().find(|i| i.kind == "code").unwrap();
    assert_eq!(proxies.change.as_deref(), Some("laravel.trust_proxies"));
    assert_eq!(proxies.status, Status::Changed);

    let project: Value = serde_json::from_slice(
        plan.items
            .iter()
            .find(|i| i.path == ".veltrix/project.json")
            .unwrap()
            .content
            .as_ref()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        project["app"],
        json!({ "language": "php", "framework": "laravel", "type": "server" })
    );
    assert_eq!(
        project["package_managers"],
        json!({ "php": "composer", "node": "npm" })
    );
    assert_eq!(
        project["build"],
        json!({ "dockerfile": "generated", "frontend": { "script": "build" } })
    );
    assert_eq!(project["processes"]["web"]["port"], 8080);

    let (written, skipped) = apply(&dir, &plan, &[]).unwrap();
    assert_eq!(written, [".veltrix/project.json", "bootstrap/app.php"]);
    assert_eq!(skipped.len(), 4, "the four waiting files");
    assert!(
        std::fs::read_to_string(dir.join("bootstrap/app.php"))
            .unwrap()
            .contains("trustProxies(at: '*')")
    );
}

#[test]
fn with_a_catalogue_every_file_is_generated_and_kept_in_step() {
    let t = TempDir::new("gen-cat");
    let dir = fixture(&t, "laravel-13-mysql-redis");
    let r = answered(
        &dir,
        &[
            ("runtime.php.selected", json!("8.4")),
            ("runtime.node.selected", json!("24")),
        ],
    );
    let cat = catalogue();
    let plan = plan(&dir, "Shop", "shop", &r, Some(&cat), None);
    assert!(plan.findings.is_empty(), "{:?}", plan.findings);
    for new in [
        ".veltrix/project.json",
        ".veltrix/dependencies.json",
        ".veltrix/pipeline.json",
        "Dockerfile",
        ".dockerignore",
        ".veltrix/templates.lock",
    ] {
        assert_eq!(status(&plan, new), Status::New, "{new}");
    }
    let deps: Value = serde_json::from_slice(
        plan.items
            .iter()
            .find(|i| i.path == ".veltrix/dependencies.json")
            .unwrap()
            .content
            .as_ref()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(deps["catalogue_version"], "2026.11.1");
    assert_eq!(deps["runtimes"]["php"]["selected"], "8.4");
    assert_eq!(deps["runtimes"]["php"]["constraint"], "^8.3");
    assert_eq!(deps["services"][0]["engine"], "mysql");
    assert!(
        plan.items
            .iter()
            .find(|i| i.path == "Dockerfile")
            .unwrap()
            .diff
            .as_ref()
            .unwrap()
            .contains("+# generated by VELTRIX: laravel/dockerfile")
    );

    // Skip the code change; write the rest.
    let (written, _) = apply(&dir, &plan, &["laravel.trust_proxies".into()]).unwrap();
    assert_eq!(written.len(), 6);
    assert!(
        !std::fs::read_to_string(dir.join("bootstrap/app.php"))
            .unwrap()
            .contains("trustProxies")
    );

    // Again: nothing changes.
    let lock: Value =
        serde_json::from_slice(&std::fs::read(dir.join(".veltrix/templates.lock")).unwrap())
            .unwrap();
    let again = super::plan(&dir, "Shop", "shop", &r, Some(&cat), Some(&lock));
    for p in [
        ".veltrix/project.json",
        ".veltrix/dependencies.json",
        "Dockerfile",
        ".veltrix/templates.lock",
    ] {
        assert_eq!(status(&again, p), Status::Unchanged, "{p}");
    }

    // A generated file edited by hand is left alone.
    let mut d = std::fs::read_to_string(dir.join("Dockerfile")).unwrap();
    d.push_str("# my tweak\n");
    std::fs::write(dir.join("Dockerfile"), d).unwrap();
    let edited = super::plan(&dir, "Shop", "shop", &r, Some(&cat), Some(&lock));
    assert_eq!(status(&edited, "Dockerfile"), Status::Edited);
    let (written, skipped) = apply(&dir, &edited, &[]).unwrap();
    assert!(!written.contains(&"Dockerfile".to_owned()));
    assert!(
        skipped
            .iter()
            .any(|(p, why)| p == "Dockerfile" && why.contains("edited by hand"))
    );
}

#[test]
fn the_users_own_files_and_stale_changes_are_left_alone() {
    let t = TempDir::new("gen-theirs");
    let dir = fixture(&t, "laravel-13-mysql-redis");
    std::fs::write(dir.join("Dockerfile"), "FROM php:8.4-apache\n").unwrap();
    std::fs::write(dir.join(".dockerignore"), "node_modules\n.git\n").unwrap();
    let r = answered(
        &dir,
        &[
            ("runtime.php.selected", json!("8.4")),
            ("runtime.node.selected", json!("24")),
        ],
    );
    // The app changed after discovery: the code change no longer applies.
    let app = dir.join("bootstrap/app.php");
    std::fs::write(
        &app,
        std::fs::read_to_string(&app).unwrap() + "\n// changed\n",
    )
    .unwrap();
    let plan = plan(&dir, "Shop", "shop", &r, Some(&catalogue()), None);
    assert_eq!(status(&plan, "Dockerfile"), Status::Theirs);
    assert_eq!(status(&plan, "bootstrap/app.php"), Status::Stale);
    // The existing .dockerignore gets the required exclusions it lacks.
    let ignore = plan
        .items
        .iter()
        .find(|i| i.path == ".dockerignore")
        .unwrap();
    assert_eq!(ignore.status, Status::Changed);
    let text = String::from_utf8(ignore.content.clone().unwrap()).unwrap();
    assert!(text.ends_with(".env*\n*.pem\n*.key\n"), "{text}");
    assert!(text.starts_with("node_modules\n.git\n"));
    let (written, skipped) = apply(&dir, &plan, &[]).unwrap();
    assert!(
        !written.contains(&"Dockerfile".to_owned())
            && !written.contains(&"bootstrap/app.php".to_owned())
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("Dockerfile")).unwrap(),
        "FROM php:8.4-apache\n"
    );
    assert!(skipped.iter().any(|(p, _)| p == "bootstrap/app.php"));
}

#[test]
fn a_nextjs_app_gets_its_template() {
    let t = TempDir::new("gen-next");
    let dir = fixture(&t, "next-standalone-prisma");
    let r = answered(&dir, &[("runtime.node.selected", json!("24"))]);
    let plan = plan(&dir, "Shopfront", "shopfront", &r, Some(&catalogue()), None);
    assert!(plan.findings.is_empty(), "{:?}", plan.findings);
    let d = String::from_utf8(
        plan.items
            .iter()
            .find(|i| i.path == "Dockerfile")
            .unwrap()
            .content
            .clone()
            .unwrap(),
    )
    .unwrap();
    assert!(
        d.starts_with("# generated by VELTRIX: nodejs/dockerfile"),
        "{d}"
    );
    assert!(d.contains(r#"CMD ["node","server.js"]"#), "{d}");
    let pipeline: Value = serde_json::from_slice(
        plan.items
            .iter()
            .find(|i| i.path == ".veltrix/pipeline.json")
            .unwrap()
            .content
            .as_ref()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(pipeline["name"], "Node.js CI/CD");
}

#[test]
fn writing_stays_inside_and_never_follows_links() {
    let t = TempDir::new("gen-write");
    let dir = t.path().join("app");
    std::fs::create_dir_all(&dir).unwrap();
    write_in(&dir, ".veltrix/project.json", b"{}").unwrap();
    assert_eq!(
        std::fs::read(dir.join(".veltrix/project.json")).unwrap(),
        b"{}"
    );
    for bad in ["../outside", "/etc/x", "a/../../b", ""] {
        assert!(write_in(&dir, bad, b"x").is_err(), "{bad}");
    }
    #[cfg(unix)]
    {
        let outside = t.path().join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("linked")).unwrap();
        assert!(write_in(&dir, "linked/x", b"x").is_err());
        std::os::unix::fs::symlink(outside.join("f"), dir.join("file-link")).unwrap();
        assert!(write_in(&dir, "file-link", b"x").is_err());
        assert!(!outside.join("x").exists() && !outside.join("f").exists());
    }
}
