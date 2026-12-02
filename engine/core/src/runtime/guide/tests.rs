use super::*;
use crate::ipc::types::RuntimeGuideResult;

fn info(product: &str) -> Info {
    Info {
        product: product.into(),
        version: "1.2.3".into(),
        api_version: "1.47".into(),
        os: "linux".into(),
        arch: "arm64".into(),
    }
}

const FOLDER: &str = "/Users/me/Library/Application Support/dev.veltrix/worktrees";

fn facts<'a>(os: &'a str, selected: Option<Found<'a>>, report: Option<&'a Value>) -> Facts<'a> {
    Facts {
        os,
        selected,
        too_old: None,
        installed_not_running: false,
        report,
        folder: FOLDER,
    }
}

/// Every guide matches the `runtime.guide` result schema (through its generated type).
fn checked(v: Value) -> Value {
    let _: RuntimeGuideResult =
        serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{e}: {v:#}"));
    v
}

fn ids(v: &Value) -> Vec<&str> {
    v["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_str().unwrap())
        .collect()
}

#[test]
fn products_come_from_where_the_runtime_was_found() {
    let docker = info("Docker Engine - Community");
    let of = |source: &str, info: &Info| Product::of(Found { source, info });
    assert_eq!(of("Colima", &docker), Product::Colima);
    assert_eq!(of("Rancher Desktop", &docker), Product::RancherDesktop);
    assert_eq!(of("OrbStack", &docker), Product::OrbStack);
    assert_eq!(of("Docker (rootless)", &docker), Product::DockerEngine);
    assert_eq!(
        of("selected", &info("Docker Desktop 4.93.0 (210434)")),
        Product::DockerDesktop
    );
    assert_eq!(
        of("context:default", &info("Podman Engine")),
        Product::Podman
    );
    assert_eq!(of("DOCKER_HOST", &info("Mystery")), Product::Other);
}

#[test]
fn nothing_running_lists_free_options_first() {
    let mac = checked(guide(&facts("macos", None, None)));
    assert_eq!(mac["state"], "missing");
    assert_eq!(mac["runtime"], Value::Null);
    assert_eq!(
        ids(&mac),
        [
            "colima",
            "rancher_desktop",
            "podman_desktop",
            "orbstack",
            "docker_desktop"
        ]
    );
    assert!(mac["explanation"].as_str().unwrap().contains("Install one"));
    assert!(mac.get("licence_note").is_none());
    let dd = &mac["options"][4];
    assert_eq!(dd["licence"], "paid_for_larger_organisations");
    assert!(
        dd["licence_note"]
            .as_str()
            .unwrap()
            .contains("250 employees")
    );
    assert_eq!(mac["options"][3]["licence"], "free_personal");

    let win = checked(guide(&facts("windows", None, None)));
    assert_eq!(
        ids(&win),
        ["rancher_desktop", "podman_desktop", "docker_desktop"]
    );
    let linux = checked(guide(&facts("linux", None, None)));
    assert_eq!(ids(&linux), ["docker_engine", "podman", "docker_desktop"]);

    let stopped = checked(guide(&Facts {
        installed_not_running: true,
        ..facts("macos", None, None)
    }));
    assert!(
        stopped["explanation"]
            .as_str()
            .unwrap()
            .contains("start it")
    );
}

#[test]
fn a_runtime_too_old_is_told_to_update() {
    let old = info("Docker Engine - Community");
    let g = checked(guide(&Facts {
        too_old: Some(Found {
            source: "Docker",
            info: &old,
        }),
        ..facts("linux", None, None)
    }));
    assert_eq!(g["state"], "too_old");
    assert_eq!(g["runtime"]["source"], "Docker");
    assert_eq!(g["fixes"][0]["guidance"], "update_runtime");
    assert!(g["explanation"].as_str().unwrap().contains("1.47"));
}

fn report(usable: bool, failed: &[(&str, &str, &str)]) -> Value {
    json!({
        "usable": usable,
        "capabilities": failed.iter().map(|(id, required, guidance)| json!({
            "id": id, "required": required, "status": "failed",
            "detail": "it failed", "guidance": guidance,
        })).chain([json!({ "id": "volumes", "required": "yes", "status": "passed", "detail": "ok" })])
        .collect::<Vec<_>>(),
    })
}

#[test]
fn failed_checks_get_steps_for_the_product_in_use() {
    let colima = info("Docker Engine - Community");
    let r = report(false, &[("bind_mount", "yes", "share_data_folder")]);
    let g = checked(guide(&facts(
        "macos",
        Some(Found {
            source: "Colima",
            info: &colima,
        }),
        Some(&r),
    )));
    assert_eq!(g["state"], "unusable");
    assert_eq!(g["title"], "Colima can't run VELTRIX's jobs yet");
    let fixes = g["fixes"].as_array().unwrap();
    assert_eq!(fixes.len(), 1, "passed checks need no fix");
    let steps = fixes[0]["steps"].to_string();
    assert!(
        steps.contains(&format!("colima start --mount {FOLDER}:w")),
        "{steps}"
    );
    assert!(steps.contains("run the runtime check again"));

    let desktop = info("Docker Desktop 4.93.0 (210434)");
    let g = checked(guide(&facts(
        "macos",
        Some(Found {
            source: "Docker Desktop",
            info: &desktop,
        }),
        Some(&r),
    )));
    assert!(g["fixes"][0]["steps"].to_string().contains("File sharing"));
    assert!(
        g["licence_note"].as_str().unwrap().contains("Docker"),
        "licence of the runtime in use"
    );

    let podman = info("Podman Engine");
    let g = checked(guide(&facts(
        "macos",
        Some(Found {
            source: "Podman",
            info: &podman,
        }),
        Some(&r),
    )));
    assert!(
        g["fixes"][0]["steps"]
            .to_string()
            .contains("podman machine init -v")
    );
    let g = checked(guide(&facts(
        "linux",
        Some(Found {
            source: "Podman",
            info: &podman,
        }),
        Some(&r),
    )));
    assert!(
        g["fixes"][0]["steps"].to_string().contains("SELinux"),
        "no VM on Linux"
    );
}

#[test]
fn ready_and_unchecked_runtimes() {
    let desktop = info("Docker Desktop 4.93.0 (210434)");
    let found = Some(Found {
        source: "Docker Desktop",
        info: &desktop,
    });
    let g = checked(guide(&facts("macos", found, None)));
    assert_eq!(g["state"], "unchecked");
    // Optional capabilities still get a fix when they failed.
    let r = report(
        true,
        &[
            ("buildkit", "no", "install_buildx"),
            ("dns_isolation", "tests", "dns_fallback"),
        ],
    );
    let g = checked(guide(&facts("macos", found, Some(&r))));
    assert_eq!(g["state"], "ready");
    assert_eq!(g["title"], "Docker Desktop is ready");
    assert_eq!(g["fixes"].as_array().unwrap().len(), 2);
    let dns = g["fixes"][1]["steps"].to_string();
    assert!(
        !dns.contains("check again"),
        "nothing for the user to do: {dns}"
    );
}

#[test]
fn every_guidance_value_has_steps_for_every_product() {
    for g in [
        "share_data_folder",
        "update_runtime",
        "check_network",
        "enable_cgroups",
        "install_cli",
        "install_buildx",
        "dns_fallback",
        "enable_emulation",
    ] {
        assert_ne!(title(g), "Fix the runtime", "{g}");
        for p in [
            Product::DockerDesktop,
            Product::OrbStack,
            Product::Colima,
            Product::RancherDesktop,
            Product::Podman,
            Product::DockerEngine,
            Product::Other,
        ] {
            for os in ["macos", "windows", "linux"] {
                let s = steps(g, p, os, FOLDER);
                assert!(
                    !s.is_empty() && s.iter().all(|l| !l.is_empty()),
                    "{g} {p:?} {os}"
                );
                assert!(
                    !s.iter().any(|l| l.contains("See ")),
                    "{g} {p:?}: no generic fallback"
                );
            }
        }
    }
}
