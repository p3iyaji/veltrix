use std::path::Path;

use serde_json::json;

use super::*;
use crate::discovery::detectors::{DETECTOR_TIME, Detector, run};
use crate::discovery::index::{Limits, index};
use crate::discovery::parsers::Parsers;
use crate::test_support::TempDir;

fn write(root: &Path, path: &str, text: &str) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// A pnpm/turbo monorepo: two apps, a shared library, a docs package that only builds.
fn pnpm_repo(t: &TempDir) -> std::path::PathBuf {
    let r = t.path().join("mono");
    write(
        &r,
        "package.json",
        r#"{ "name": "mono", "private": true, "scripts": { "build": "turbo build" } }"#,
    );
    write(
        &r,
        "pnpm-workspace.yaml",
        "packages:\n  - 'apps/*'\n  - 'packages/*'\n  - '!packages/internal-*'\n",
    );
    write(&r, "turbo.json", "{}");
    write(
        &r,
        "apps/web/package.json",
        r#"{ "name": "web", "scripts": { "dev": "next dev", "build": "next build", "start": "next start" }, "dependencies": { "next": "^15.0.0" } }"#,
    );
    write(
        &r,
        "apps/api/package.json",
        r#"{ "name": "api", "scripts": { "start": "node server.js" }, "dependencies": { "fastify": "^5.0.0" } }"#,
    );
    write(
        &r,
        "packages/ui/package.json",
        r#"{ "name": "@mono/ui", "scripts": { "lint": "eslint ." } }"#,
    );
    write(
        &r,
        "packages/internal-tools/package.json",
        r#"{ "name": "tools", "scripts": { "start": "x" } }"#,
    );
    write(
        &r,
        "pnpm-lock.yaml",
        "lockfileVersion: '9.0'\nimporters:\n  .:\n    devDependencies:\n      turbo:\n        specifier: ^2.0.0\n        version: 2.3.0\n  apps/web:\n    dependencies:\n      next:\n        specifier: ^15.0.0\n        version: 15.0.3(react@19.0.0)\n  apps/api:\n    dependencies:\n      fastify:\n        specifier: ^5.0.0\n        version: 5.1.0\n",
    );
    r
}

#[test]
fn a_pnpm_workspace_lists_runnable_packages_as_candidates() {
    let t = TempDir::new("mono-pnpm");
    let r = pnpm_repo(&t);
    let i = index(&r, &r, &Limits::default()).unwrap();
    let ws = detect(&i).unwrap();
    assert_eq!(ws.tools, ["pnpm", "turbo"]);
    assert_eq!(
        ws.patterns,
        ["apps/*", "packages/*", "!packages/internal-*"]
    );
    let candidates: Vec<(&str, &str, Vec<String>)> = ws
        .candidates()
        .map(|p| (p.path.as_str(), p.kind, p.runs.clone()))
        .collect();
    assert_eq!(
        candidates,
        [
            ("apps/api", "node", vec!["start".to_owned()]),
            (
                "apps/web",
                "node",
                vec!["start".to_owned(), "build".to_owned(), "dev".to_owned()]
            ),
        ]
    );
    let j = ws.json(&BTreeMap::from([("apps/web".to_owned(), json!("nextjs"))]));
    assert_eq!(
        j["other_packages"], 1,
        "the UI library; the excluded package isn't counted"
    );
    assert_eq!(
        j["candidates"][1],
        json!({ "path": "apps/web", "name": "web", "kind": "node", "runs": ["start", "build", "dev"], "framework": "nextjs" })
    );
}

#[test]
fn npm_workspaces_lerna_and_plain_folders_are_recognised() {
    let t = TempDir::new("mono-npm");
    let r = t.path().join("a");
    write(
        &r,
        "package.json",
        r#"{ "workspaces": { "packages": ["services/*"] } }"#,
    );
    write(
        &r,
        "services/api/package.json",
        r#"{ "scripts": { "start": "node ." } }"#,
    );
    let ws = detect(&index(&r, &r, &Limits::default()).unwrap()).unwrap();
    assert_eq!(
        (ws.tools.clone(), ws.candidates().count()),
        (vec!["npm"], 1)
    );

    let r = t.path().join("b");
    write(&r, "lerna.json", r#"{ "packages": ["modules/*"] }"#);
    write(
        &r,
        "modules/site/package.json",
        r#"{ "scripts": { "build": "vite build" } }"#,
    );
    assert_eq!(
        detect(&index(&r, &r, &Limits::default()).unwrap())
            .unwrap()
            .tools,
        ["lerna"]
    );

    // No workspace file, but apps in two folders: a PHP one and a Node one.
    let r = t.path().join("c");
    write(&r, "backend/composer.json", r#"{ "name": "acme/backend" }"#);
    write(&r, "backend/artisan", "<?php");
    write(
        &r,
        "frontend/package.json",
        r#"{ "scripts": { "build": "vite build" } }"#,
    );
    let ws = detect(&index(&r, &r, &Limits::default()).unwrap()).unwrap();
    assert_eq!(ws.tools, ["folders"]);
    let c: Vec<(&str, &str)> = ws.candidates().map(|p| (p.path.as_str(), p.kind)).collect();
    assert_eq!(c, [("backend", "php"), ("frontend", "node")]);

    // One app, no workspace: not a monorepo.
    let r = t.path().join("d");
    write(
        &r,
        "package.json",
        r#"{ "scripts": { "start": "node ." } }"#,
    );
    write(&r, "docs/package.json", "{}");
    assert!(detect(&index(&r, &r, &Limits::default()).unwrap()).is_none());
}

#[test]
fn an_app_in_a_sub_folder_reads_the_top_folders_lock_file() {
    let t = TempDir::new("mono-lock");
    let r = pnpm_repo(&t);
    let web = r.join("apps/web");
    let i = index(&r, &web, &Limits::default()).unwrap();
    let d = Detector::parse(
        &json!({
            "id": "test.next", "version": "1.0.0", "pack": "test",
            "facts": [{ "fact": "framework.version_locked", "confidence": "high",
                        "from": { "lock": { "parser": "pnpm_lock", "package": "next" } } }]
        })
        .to_string(),
    )
    .unwrap();
    let found = run(
        &i,
        &[d],
        &Parsers::for_project(r.clone(), "apps/web"),
        DETECTOR_TIME,
    );
    assert_eq!(found.facts.len(), 1, "{:?}", found.notes);
    let f = &found.facts[0];
    assert_eq!(
        (f.value.as_str(), f.file.as_deref(), f.line),
        (Some("15.0.3"), Some("../../pnpm-lock.yaml"), Some(12))
    );
    // It reads as a lock file for precedence.
    assert_eq!(
        crate::discovery::index::classify("../../pnpm-lock.yaml"),
        crate::discovery::index::Category::Lock
    );
    // Without the fallback (no repository top given), there's nothing.
    let none = run(&i, &[Detector::parse(&json!({
        "id": "test.next", "version": "1.0.0", "pack": "test",
        "facts": [{ "fact": "x", "confidence": "high", "from": { "lock": { "parser": "pnpm_lock", "package": "next" } } }]
    }).to_string()).unwrap()], &Parsers::default(), DETECTOR_TIME);
    assert!(none.facts.is_empty());
}

#[cfg(unix)]
#[test]
fn a_linked_top_lock_file_isnt_followed() {
    let t = TempDir::new("mono-link");
    let r = pnpm_repo(&t);
    std::fs::rename(r.join("pnpm-lock.yaml"), t.path().join("elsewhere.yaml")).unwrap();
    std::os::unix::fs::symlink(t.path().join("elsewhere.yaml"), r.join("pnpm-lock.yaml")).unwrap();
    let web = r.join("apps/web");
    let i = index(&r, &web, &Limits::default()).unwrap();
    let d = Detector::parse(&json!({
        "id": "test.next", "version": "1.0.0", "pack": "test",
        "facts": [{ "fact": "x", "confidence": "high", "from": { "lock": { "parser": "pnpm_lock", "package": "next" } } }]
    }).to_string()).unwrap();
    assert!(
        run(
            &i,
            &[d],
            &Parsers::for_project(r, "apps/web"),
            DETECTOR_TIME
        )
        .facts
        .is_empty()
    );
}

#[test]
fn npm_workspace_members_resolve_their_own_or_hoisted_installs() {
    let lock = br#"{
      "lockfileVersion": 3,
      "packages": {
        "": { "workspaces": ["apps/*"] },
        "apps/web": { "dependencies": { "react": "^18.0.0", "vite": "^6.0.0" } },
        "apps/web/node_modules/react": { "version": "18.3.1" },
        "node_modules/react": { "version": "19.0.0" },
        "node_modules/vite": { "version": "6.0.1" },
        "node_modules/web": { "link": true, "resolved": "apps/web" }
      }
    }"#;
    let l = crate::discovery::parsers::npm::parse(lock, Some("apps/web")).unwrap();
    let got: Vec<(&str, &str)> = l
        .direct
        .iter()
        .map(|(k, r)| (k.as_str(), r.version.as_str()))
        .collect();
    assert_eq!(got, [("react", "18.3.1"), ("vite", "6.0.1")]);
    assert!(crate::discovery::parsers::npm::parse(lock, Some("apps/none")).is_err());
}

#[test]
fn discovery_at_the_top_asks_which_app_the_project_is() {
    let t = TempDir::new("mono-discover");
    let r = pnpm_repo(&t);
    let ds = crate::discovery::detectors::built_in().unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let o = crate::discovery::run::discover(&r, &r, &ds, None, &BTreeMap::new(), deadline).unwrap();
    let root = &o.profile.fields["project.root"];
    assert_eq!(root.value, None);
    assert!(root.requires_confirmation);
    assert_eq!(
        root.candidates
            .iter()
            .map(|c| c.value.clone())
            .collect::<Vec<_>>(),
        [json!("apps/api"), json!("apps/web")]
    );
    let m = o.monorepo.as_ref().unwrap();
    assert_eq!(m["tools"], json!(["pnpm", "turbo"]));
    // In an app's folder, it's not asked again.
    let o = crate::discovery::run::discover(
        &r,
        &r.join("apps/web"),
        &ds,
        None,
        &BTreeMap::new(),
        deadline,
    )
    .unwrap();
    assert!(o.monorepo.is_none() && !o.profile.fields.contains_key("project.root"));
}
