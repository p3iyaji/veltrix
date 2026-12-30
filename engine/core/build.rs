//! Finds the catalogue baseline to build into the engine (Catalogue Spec §8: the bundle current
//! at build time ships inside every installer; E12-03).
//!
//! `catalogue/bundles/BASELINE` names the version; when `catalogue/bundles/<version>.tar.zst`
//! exists, the engine embeds it (`cfg(veltrix_baseline)`, path in `VELTRIX_CATALOGUE_BASELINE`)
//! and installs it on start. Without one (before the first catalogue is signed) the engine
//! builds without a baseline.
use std::path::Path;

fn main() {
    println!("cargo::rustc-check-cfg=cfg(veltrix_baseline)");
    let bundles = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalogue/bundles");
    let pointer = bundles.join("BASELINE");
    println!("cargo::rerun-if-changed={}", pointer.display());
    let Ok(version) = std::fs::read_to_string(&pointer) else {
        return;
    };
    let version = version.trim();
    let valid = !version.is_empty() && version.chars().all(|c| c.is_ascii_digit() || c == '.');
    if !valid {
        println!(
            "cargo::error=catalogue/bundles/BASELINE must hold a catalogue version, e.g. 2026.12.1"
        );
        return;
    }
    let archive = bundles.join(format!("{version}.tar.zst"));
    println!("cargo::rerun-if-changed={}", archive.display());
    if archive.is_file() {
        let Ok(path) = archive.canonicalize() else {
            println!("cargo::error=can't resolve {}", archive.display());
            return;
        };
        println!("cargo::rustc-cfg=veltrix_baseline");
        println!(
            "cargo::rustc-env=VELTRIX_CATALOGUE_BASELINE={}",
            path.display()
        );
    }
}
