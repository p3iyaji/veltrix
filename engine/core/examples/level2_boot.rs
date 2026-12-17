//! Runs Compatibility Level 2 (E19-03) on a golden fixture's app in the Laravel and Node.js
//! boot CI jobs (owner decision 2026-12-17). Not shipped.
//!
//! `level2_boot <fixture dir> <app dir>`: the app is a copy the boot job made (with its
//! Dockerfile rendered); its folder's parent stands in for `<data>/worktrees`. The project's
//! `project.json`, `dependencies.json` and `pipeline.json` are what VELTRIX proposes from the
//! fixture's `expected.json` (`generate::plan`), at the selected versions (PHP 8.4, Node.js
//! 24). The catalogue is the example bundle with the real images of
//! `fixtures/laravel/boot-images.json`. Level 2 runs forced (a Level 1 finding on a fixture
//! mustn't hide Level 2), prints the report, and exits 0 only when no Level 2 check failed and
//! the install and the boot passed.

// A CI tool: it fails loudly.
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use veltrix_core::cancel::CancelToken;
use veltrix_core::compat::level2::{self, Env, Request};
use veltrix_core::compat::{Catalogue, Status};
use veltrix_core::joblogs::Stream;
use veltrix_core::runtime::build::{Output, Tool};
use veltrix_core::runtime::container::{Host, Labels};
use veltrix_core::{generate, runtime};

fn read(p: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

struct Log;

impl Output for Log {
    fn line(&self, _: Stream, line: &str) {
        eprintln!("{line}");
    }
    fn protect(&self, _: &str, _: &secrecy::SecretString) -> bool {
        true
    }
}

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, fixture, app] = args.as_slice() else {
        eprintln!("usage: level2_boot <fixture dir> <app dir>");
        std::process::exit(2);
    };
    let fixture = PathBuf::from(fixture);
    let app = PathBuf::from(app);
    let bundle = PathBuf::from("schemas/catalogue/v1/examples/bundle");

    // What discovery found, as a result VELTRIX generates from.
    let fields = read(&fixture.join("expected.json"))["fields"].clone();
    let mut result = json!({ "fields": {} });
    for (k, v) in fields.as_object().expect("fields") {
        result["fields"][k] = json!({ "value": v });
    }
    result["fields"]["runtime.php.selected"] = json!({ "value": "8.4" });
    result["fields"]["runtime.node.selected"] = json!({ "value": "24" });
    let gcat = generate::Catalogue::load(&bundle, "2026.12.1").expect("the example bundle");
    let plan = generate::plan(&app, "Golden", "golden", &result, Some(&gcat), None);
    let config = |rel: &str| -> Option<Value> {
        plan.items
            .iter()
            .find(|i| i.path == rel)
            .and_then(|i| i.content.as_ref())
            .map(|b| serde_json::from_slice(b).expect("generated JSON"))
    };
    let (Some(project), Some(dependencies)) = (
        config(".veltrix/project.json"),
        config(".veltrix/dependencies.json"),
    ) else {
        panic!("nothing generated: {:?}", plan.findings);
    };
    let pipeline = config(".veltrix/pipeline.json");
    eprintln!("dependencies.json: {dependencies:#}");
    eprintln!(
        "pipeline.json: {:#}",
        pipeline.clone().unwrap_or(Value::Null)
    );

    // The example bundle, with the boot job's real images (keeping the bundle's platform
    // list where the boot file has none, for Level 1's image check).
    let mut catalogue = Catalogue::from_dir(&bundle).expect("the example bundle");
    let boot_images = read(Path::new("fixtures/laravel/boot-images.json"));
    for (id, entry) in boot_images.as_object().expect("images") {
        if !id.starts_with("catalogue:") {
            continue;
        }
        let mut e = entry.clone();
        if e.get("platforms").is_none() {
            e["platforms"] = catalogue.images[id]["platforms"].clone();
        }
        catalogue.images[id] = e;
    }
    let variables: BTreeMap<String, String> = std::fs::read(fixture.join("boot.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|b| b["env"].as_object().cloned())
        .map(|o| {
            o.into_iter()
                .map(|(k, v)| (k, v.as_str().map_or_else(|| v.to_string(), str::to_owned)))
                .collect()
        })
        .unwrap_or_default();

    let detected = runtime::detect(&runtime::Search::system(), None).await;
    let (i, docker) = detected.selected.clone().expect("a container runtime");
    let report = &detected.reports[i];
    let info = report.info.clone().expect("runtime info");
    let host = Host::of(&docker, &info.product)
        .await
        .expect("runtime limits");
    let tool = Tool::find(&info.product, &report.candidate.url)
        .await
        .expect("a build CLI");
    let platform = runtime::image::platform(&info.os, &info.arch);
    let worktrees = app.parent().expect("the app's folder").to_path_buf();
    let derived = worktrees.join("derived");
    std::fs::create_dir_all(&derived).expect("a folder for derived images");
    let id = veltrix_core::ipc::secret::uuid_v7_bytes().expect("randomness");
    let labels = Labels {
        install: "ci-level2".into(),
        job: id,
        run: Some(id),
        project: None,
    };
    let token = CancelToken::new();
    let targets = BTreeMap::new();
    let env = Env {
        docker: &docker,
        host: &host,
        tool: &tool,
        endpoint: &report.candidate.url,
        worktrees: &worktrees,
        derived: &derived,
        platform: &platform,
        dns: None,
        labels: &labels,
        token: &token,
        out: &Log,
    };
    let r = Request {
        worktree: &app,
        commit: "ci",
        project: &project,
        dependencies: &dependencies,
        pipeline: pipeline.as_ref(),
        catalogue: &catalogue,
        targets: &targets,
        test_commands: None,
        variables: &variables,
        force: true,
        previous: &[],
        production: false,
        today: "2026-12-17",
        project_id: None,
    };
    let got = level2::run(&env, &r)
        .await
        .unwrap_or_else(|e| panic!("Level 2 couldn't run: {e:?}"));
    println!("{:#}", got.json());
    let mut ok = true;
    for c in got.checks.iter().filter(|c| c.id.starts_with("L2-")) {
        eprintln!("{} {:?}: {}", c.id, c.status, c.message);
        if matches!(c.status, Status::Failed | Status::Unknown) {
            ok = false;
        }
    }
    for id in ["L2-install", "L2-boot"] {
        if got.checks(id).next().map(|c| c.status) != Some(Status::Passed) {
            eprintln!("{id} didn't pass");
            ok = false;
        }
    }
    std::process::exit(i32::from(!ok));
}
