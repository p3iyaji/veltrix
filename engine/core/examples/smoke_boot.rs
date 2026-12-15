//! Runs the engine's image smoke test (E18-06) on a golden fixture's built image, in the
//! Laravel and Node.js boot CI jobs (owner decision 2026-12-15). Not shipped.
//!
//! `smoke_boot <fixture dir> <image>`: builds `project.json` and `dependencies.json` from the
//! fixture's `expected.json` (what discovery proposes), takes the environment's non-secret
//! variables from its `boot.json` `env` (as the boot job does), the service images from
//! `fixtures/laravel/boot-images.json`, runs `runtime::smoke::smoke_test` against the runtime
//! detection finds, prints the report, and exits 0 only when it passed, or, for a fixture
//! whose `boot.json` records a known failure (`smoke: {expect: "failed", step}`), only when it
//! failed at that step: a fixed template then shows up as a CI failure, so the record goes.

// A CI tool: it fails loudly.
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic
)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Value, json};
use veltrix_core::cancel::CancelToken;
use veltrix_core::runtime::container::{Host, Labels};
use veltrix_core::runtime::{self, smoke};

fn read(p: &PathBuf) -> Value {
    serde_json::from_slice(&std::fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, fixture, image] = args.as_slice() else {
        eprintln!("usage: smoke_boot <fixture dir> <image>");
        std::process::exit(2);
    };
    let fixture = PathBuf::from(fixture);
    let fields = read(&fixture.join("expected.json"))["fields"].clone();
    let images = read(&PathBuf::from("fixtures/laravel/boot-images.json"));
    let boot = read(&fixture.join("boot.json"));
    let variables: BTreeMap<String, String> = boot["env"]
        .as_object()
        .map(|o| {
            o.iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        v.as_str().map_or_else(|| v.to_string(), str::to_owned),
                    )
                })
                .collect()
        })
        .unwrap_or_default();

    let language = fields["app.language"].as_str().unwrap_or_default();
    let mut project = json!({
        "app": {
            "language": language,
            "framework": fields["framework"],
            "type": fields["app.type"],
        },
        "processes": {
            "web": fields["processes.web"],
            "release_tasks": fields["processes.release_tasks"],
        },
    });
    if fields["migrations"].is_object() {
        project["migrations"] = fields["migrations"].clone();
    }
    // Each service's version is the one the boot job pins.
    let services: Vec<Value> = fields["services"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| {
            let engine = s["engine"].as_str().unwrap_or_default();
            let version = images
                .as_object()
                .and_then(|o| {
                    o.keys().find_map(|k| {
                        k.strip_prefix(&format!("catalogue:{engine}-"))
                            .map(str::to_owned)
                    })
                })
                .unwrap_or_default();
            let mut s = s.clone();
            s["version"] = json!(version);
            s
        })
        .collect();
    let dependencies = json!({ "services": services });

    let detected = runtime::detect(&runtime::Search::system(), None).await;
    let (i, docker) = detected.selected.clone().expect("a container runtime");
    let info = detected.reports[i].info.clone().expect("runtime info");
    let host = Host::of(&docker, &info.product)
        .await
        .expect("runtime limits");
    let platform = runtime::image::platform(&info.os, &info.arch);
    let worktrees = std::env::temp_dir().join("veltrix-smoke-boot");
    std::fs::create_dir_all(&worktrees).expect("a scratch folder");
    let id = veltrix_core::ipc::secret::uuid_v7_bytes().expect("randomness");
    let labels = Labels {
        install: "ci-smoke".into(),
        job: id,
        run: Some(id),
        project: None,
    };
    let report = smoke::smoke_test(
        &docker,
        &host,
        &worktrees,
        image,
        &project,
        &dependencies,
        &variables,
        Some(&images),
        &labels,
        &platform,
        None,
        &CancelToken::new(),
        &|line| eprintln!("{line}"),
    )
    .await
    .unwrap_or_else(|e| panic!("the smoke test couldn't run: {e:?}"));
    println!("{:#}", report.json());
    let ok = match boot["smoke"]["expect"].as_str() {
        Some("failed") => {
            let step = boot["smoke"]["step"].as_str().unwrap_or_default();
            let failed_at = report.steps.last().map(|s| s.name).unwrap_or_default();
            let as_expected = report.outcome == smoke::Outcome::Failed && failed_at == step;
            eprintln!(
                "known failure expected at {step} ({}): {}",
                boot["smoke"]["reason"].as_str().unwrap_or_default(),
                if as_expected {
                    "reported as expected"
                } else {
                    "NOT as expected"
                }
            );
            as_expected
        }
        _ => report.outcome == smoke::Outcome::Passed,
    };
    std::process::exit(if ok { 0 } else { 1 });
}
