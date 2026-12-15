//! Reads real audit reports with the engine's parser (E18-08), in the Laravel and Node.js boot
//! CI jobs (owner decision 2026-12-15). Not shipped.
//!
//! `audit_boot <report.json>…`: prints each report's tool and findings per severity, and exits
//! 1 if any report can't be read, so a change in a tool's JSON shows up in CI.

// A CI tool: it fails loudly.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use veltrix_core::vulnaudit;

fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    if files.is_empty() {
        eprintln!("usage: audit_boot <report.json>…");
        std::process::exit(2);
    }
    let reports: Vec<(String, String)> = files
        .iter()
        .map(|f| (f.clone(), std::fs::read_to_string(f).unwrap_or_default()))
        .collect();
    let r = vulnaudit::evaluate(&reports, "critical", None);
    println!("{:#}", r.json());
    for (file, tool) in &r.read {
        eprintln!("{file}: read as {tool}");
    }
    for (file, why) in &r.unreadable {
        eprintln!("{file}: UNREADABLE: {why}");
    }
    std::process::exit(if r.unreadable.is_empty() { 0 } else { 1 });
}
