//! Runs discovery on one folder, for the hostile-fixture syscall check (Discovery Spec §19.2;
//! E14-08). Not shipped: CI builds it as a Cargo example and runs it under `strace`, which must
//! show no program started, no network socket and no file opened for writing.
//!
//!   discover_probe make <folder>   build the hostile fixtures there (not traced)
//!   discover_probe run <folder>    discover one fixture; prints a short summary
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use veltrix_core::discovery::{detectors, hostile, run};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let (Some(cmd), Some(dir)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: discover_probe make|run <folder>");
        return ExitCode::from(2);
    };
    let dir = Path::new(dir);
    match cmd.as_str() {
        "make" => match hostile::make(dir, 100 << 20) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("make: {e}");
                ExitCode::FAILURE
            }
        },
        "run" => {
            let mut ds = match detectors::built_in() {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("detectors: {e}");
                    return ExitCode::FAILURE;
                }
            };
            match hostile::detectors() {
                Ok(h) => ds.extend(h),
                Err(e) => {
                    eprintln!("hostile detectors: {e}");
                    return ExitCode::FAILURE;
                }
            }
            let deadline = Instant::now() + run::RUN_TIME;
            match run::discover(dir, dir, &ds, None, &BTreeMap::new(), deadline) {
                Ok(o) => {
                    println!(
                        "{}: {} facts, {} notes, {} skipped",
                        dir.display(),
                        o.found.facts.len(),
                        o.found.notes.len(),
                        o.index.entries.iter().filter(|e| e.too_large).count()
                            + o.index.links_outside.len()
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("discover: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => ExitCode::from(2),
    }
}
