//! Checks Level 1's lock reading against lock files the real tools just wrote (E19-01), in the
//! Laravel boot CI job (owner decision 2026-12-17). Not shipped.
//!
//! `compat_boot <app dir> <catalogue bundle dir>`: compares the engine's Composer content-hash
//! of `composer.json` with the one Composer wrote into `composer.lock`, then runs Level 1 with
//! PHP 8.4 (and Node.js 24 when there's a `package.json`) and prints the report. Exits 1 if the
//! hashes differ or a lock Composer or npm just wrote isn't judged in sync (L1-004); other
//! checks depend on the example catalogue and only print.

// A CI tool: it fails loudly.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::path::Path;

use serde_json::{Value, json};
use veltrix_core::compat::{self, Catalogue, Inputs, Status, Targets};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [app, bundle] = args.as_slice() else {
        eprintln!("usage: compat_boot <app dir> <catalogue bundle dir>");
        std::process::exit(2);
    };
    let app = Path::new(app);
    let mut failed = false;

    if let (Ok(manifest), Ok(lock)) = (
        std::fs::read(app.join("composer.json")),
        std::fs::read(app.join("composer.lock")),
    ) {
        let written = serde_json::from_slice::<Value>(&lock)
            .ok()
            .and_then(|l| l["content-hash"].as_str().map(str::to_owned));
        let computed = compat::hash::content_hash(&manifest);
        eprintln!("composer.lock content-hash: {written:?}; engine: {computed:?}");
        if written.is_none() || written != computed {
            eprintln!("CONTENT-HASH MISMATCH");
            failed = true;
        }
    }

    let Some(catalogue) = Catalogue::from_dir(Path::new(bundle)) else {
        eprintln!("{bundle}: no catalogue bundle");
        std::process::exit(2);
    };
    let mut runtimes = json!({});
    if app.join("composer.json").exists() {
        runtimes["php"] = json!({ "selected": "8.4" });
    }
    if app.join("package.json").exists() {
        runtimes["node"] = json!({ "selected": "24" });
    }
    let deps = json!({ "runtimes": runtimes, "services": [] });
    let targets = Targets::from_server_arches(&[]);
    let report = compat::level1(&Inputs {
        top: app,
        root: app,
        dependencies: &deps,
        catalogue: &catalogue,
        targets: &targets,
        previous: &[],
        production: false,
        today: "2026-12-17",
        framework: None,
        app_type: None,
    });
    println!("{:#}", report.json());
    for c in report.checks("L1-004") {
        eprintln!("L1-004 {:?}: {}", c.status, c.message);
        if matches!(c.status, Status::Failed | Status::Unknown) {
            failed = true;
        }
    }
    std::process::exit(i32::from(failed));
}
