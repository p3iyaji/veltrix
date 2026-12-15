//! Software bills of materials for releases (Deployment Spec §6.1, FR-10; E18-09, owner
//! decisions 2026-12-15).
//!
//! A CycloneDX 1.5 JSON document (the format of VELTRIX's own release SBOMs, E10-05) for the
//! image a build made, built in Rust from what the engine already knows:
//!
//! - **The app's packages** from its lock files ([`packages`]): `composer.lock` (`packages`,
//!   not `packages-dev`, which `composer install --no-dev` leaves out), `package-lock.json`
//!   (versions 2 and 3, without entries marked `dev`), `pnpm-lock.yaml` and `yarn.lock` (Yarn 1
//!   and 2+). pnpm and Yarn lock files don't say which packages are for development, so theirs
//!   are all listed. Each has a package URL (`pkg:composer/…`, `pkg:npm/…`).
//! - **The catalogue images** the image is built from (runtime base, Composer, Node.js, the
//!   extension installer), with their digests (`pkg:oci/…`).
//! - **Not listed:** the operating-system packages inside the base images. The document says so
//!   (`veltrix:coverage`); a full image scan is an R2 item.
//!
//! [`store`] puts the document in the content-addressed artefact store (Engine Spec §9.4) as
//! an `sbom` artefact, for `releases.sbom_artifact_id`; the executor (E20) calls it after
//! `image_build` and records it on the release.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::discovery::yaml;
use crate::templates::Image;

/// The lock files read, at the app's root.
pub const LOCK_FILES: &[&str] = &[
    "composer.lock",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
];
/// What the document says it doesn't cover.
pub const COVERAGE: &str = "The app's packages from its lock files and the catalogue images it is built from. Operating-system packages inside the base images aren't listed.";

/// One package from a lock file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Package {
    /// `composer` or `npm`.
    pub ecosystem: &'static str,
    pub name: String,
    pub version: String,
}

impl Package {
    /// Its package URL.
    pub fn purl(&self) -> String {
        match self.ecosystem {
            "composer" => format!("pkg:composer/{}@{}", self.name, self.version),
            _ => format!(
                "pkg:npm/{}@{}",
                self.name.replacen('@', "%40", 1),
                self.version
            ),
        }
    }
}

fn plain(v: &str) -> String {
    crate::discovery::parsers::plain_version(v)
}

fn composer(lock: &[u8]) -> Result<Vec<Package>, String> {
    let v: Value = serde_json::from_slice(lock).map_err(|e| format!("composer.lock: {e}"))?;
    Ok(v["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some(Package {
                ecosystem: "composer",
                name: p["name"].as_str()?.to_owned(),
                version: plain(p["version"].as_str()?),
            })
        })
        .collect())
}

fn npm(lock: &[u8]) -> Result<Vec<Package>, String> {
    let v: Value = serde_json::from_slice(lock).map_err(|e| format!("package-lock.json: {e}"))?;
    let Some(packages) = v["packages"].as_object() else {
        return Err("package-lock.json: lockfile version 1 isn't read (2 and 3 are)".into());
    };
    Ok(packages
        .iter()
        .filter(|(path, e)| path.contains("node_modules/") && e["dev"] != true && e["link"] != true)
        .filter_map(|(path, e)| {
            let name = e["name"]
                .as_str()
                .map(str::to_owned)
                .or_else(|| path.rsplit("node_modules/").next().map(str::to_owned))?;
            Some(Package {
                ecosystem: "npm",
                name,
                version: e["version"].as_str()?.to_owned(),
            })
        })
        .collect())
}

/// `name@version` → (name, version), the version without pnpm's `(peer)` suffixes.
fn split_at_version(key: &str) -> Option<(String, String)> {
    let key = key.trim_start_matches('/');
    let key = key.split('(').next().unwrap_or(key);
    let at = key[1..].find('@')? + 1;
    let (name, version) = (&key[..at], &key[at + 1..]);
    (!name.is_empty() && !version.is_empty()).then(|| (name.to_owned(), version.to_owned()))
}

fn pnpm(lock: &[u8]) -> Result<Vec<Package>, String> {
    let text = std::str::from_utf8(lock).map_err(|e| format!("pnpm-lock.yaml: {e}"))?;
    let doc = yaml::parse_kept(text, &|p| {
        p.starts_with("/packages/") && p.matches('/').count() == 2
    })
    .map_err(|e| format!("pnpm-lock.yaml: {e}"))?;
    Ok(doc.value["packages"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(key, _)| {
            let (name, version) = split_at_version(key)?;
            Some(Package {
                ecosystem: "npm",
                name,
                version,
            })
        })
        .collect())
}

/// A Yarn descriptor's package name: `left-pad@^1.0.0`, `@scope/x@npm:^2`.
fn descriptor_name(d: &str) -> Option<String> {
    let d = d.trim().trim_matches('"');
    let at = d[1..].find('@')? + 1;
    Some(d[..at].to_owned())
}

fn yarn(lock: &[u8]) -> Result<Vec<Package>, String> {
    let text = std::str::from_utf8(lock).map_err(|e| format!("yarn.lock: {e}"))?;
    let mut out = Vec::new();
    if text.lines().any(|l| l.starts_with("__metadata:")) {
        let doc = yaml::parse_kept(text, &|p| {
            p.matches('/').count() == 2 && p.ends_with("/version")
        })
        .map_err(|e| format!("yarn.lock: {e}"))?;
        for (key, entry) in doc.value.as_object().into_iter().flatten() {
            // The workspace itself isn't a dependency.
            if key == "__metadata" || key.contains("@workspace:") {
                continue;
            }
            let version = entry["version"]
                .as_str()
                .map(str::to_owned)
                .or_else(|| entry["version"].as_number().map(ToString::to_string));
            if let (Some(name), Some(version)) =
                (key.split(", ").next().and_then(descriptor_name), version)
            {
                out.push(Package {
                    ecosystem: "npm",
                    name,
                    version,
                });
            }
        }
    } else {
        let mut name: Option<String> = None;
        for line in text.lines() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            if !line.starts_with(' ') {
                name = line
                    .strip_suffix(':')
                    .and_then(|h| h.split(", ").next().and_then(descriptor_name));
                continue;
            }
            if let (Some(n), Some(rest)) = (&name, line.strip_prefix("  version "))
                && !rest.starts_with(' ')
            {
                out.push(Package {
                    ecosystem: "npm",
                    name: n.clone(),
                    version: rest.trim().trim_matches('"').to_owned(),
                });
            }
        }
    }
    Ok(out)
}

/// Every package in a lock file named `file` (one of [`LOCK_FILES`]).
pub fn packages(file: &str, lock: &[u8]) -> Result<Vec<Package>, String> {
    match file {
        "composer.lock" => composer(lock),
        "package-lock.json" => npm(lock),
        "pnpm-lock.yaml" => pnpm(lock),
        "yarn.lock" => yarn(lock),
        other => Err(format!("{other} isn't a lock file the SBOM reads")),
    }
}

/// The lock files at `root` (the app's folder in the run's worktree), name and contents.
pub fn lock_files(root: &Path) -> Vec<(String, Vec<u8>)> {
    LOCK_FILES
        .iter()
        .filter_map(|f| Some(((*f).to_owned(), std::fs::read(root.join(f)).ok()?)))
        .collect()
}

/// What the document describes.
#[derive(Debug, Clone)]
pub struct Inputs<'a> {
    /// The project's slug.
    pub app: &'a str,
    /// The release ID, or the commit when there's no release yet.
    pub version: &'a str,
    /// The built image's ID (`sha256:…`).
    pub image_id: &'a str,
    /// `linux/amd64` or `linux/arm64`.
    pub platform: &'a str,
    pub lock_files: &'a [(String, Vec<u8>)],
    /// The catalogue images the image is built from.
    pub images: &'a [Image],
    /// RFC 3339.
    pub timestamp: &'a str,
}

/// A UUID-shaped serial number derived from the image and the packages, so the same build gives
/// the same serial.
fn serial(inputs: &Inputs<'_>, packages: &BTreeSet<Package>) -> String {
    let mut h = Sha256::new();
    h.update(inputs.image_id.as_bytes());
    for p in packages {
        h.update(p.purl().as_bytes());
    }
    let b = h.finalize();
    let x: String = b[..16].iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "urn:uuid:{}-{}-4{}-8{}-{}",
        &x[..8],
        &x[8..12],
        &x[13..16],
        &x[17..20],
        &x[20..32]
    )
}

/// The OCI package URL of a pinned image reference (`docker.io/library/php:8.4@sha256:…`).
pub fn image_purl(reference: &str) -> Option<(String, String)> {
    let (name, digest) = reference.split_once('@')?;
    let repo = crate::runtime::image::repository(name);
    let last = repo.rsplit('/').next()?;
    Some((
        repo.to_owned(),
        format!(
            "pkg:oci/{last}@{}?repository_url={}",
            digest.replace(':', "%3A"),
            repo
        ),
    ))
}

/// The CycloneDX document, and why any lock file couldn't be read.
pub fn generate(inputs: &Inputs<'_>) -> (Value, Vec<String>) {
    let mut problems = Vec::new();
    let mut all = BTreeSet::new();
    for (file, bytes) in inputs.lock_files {
        match packages(file, bytes) {
            Ok(p) => all.extend(p),
            Err(e) => problems.push(e),
        }
    }
    let mut components: Vec<Value> = inputs
        .images
        .iter()
        .filter_map(|i| {
            let (repo, purl) = image_purl(&i.reference)?;
            let digest = i.reference.split_once('@')?.1;
            Some(json!({
                "type": "container",
                "bom-ref": purl,
                "name": repo,
                "version": digest,
                "purl": purl,
                "properties": [{ "name": "veltrix:catalogue_id", "value": i.id }],
            }))
        })
        .collect();
    components.extend(all.iter().map(|p| {
        json!({
            "type": "library",
            "bom-ref": p.purl(),
            "name": p.name,
            "version": p.version,
            "purl": p.purl(),
        })
    }));
    let doc = json!({
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "serialNumber": serial(inputs, &all),
        "version": 1,
        "metadata": {
            "timestamp": inputs.timestamp,
            "tools": { "components": [{
                "type": "application",
                "name": "VELTRIX",
                "version": crate::ENGINE_VERSION,
            }] },
            "component": {
                "type": "container",
                "bom-ref": format!("{}@{}", inputs.app, inputs.image_id),
                "name": inputs.app,
                "version": inputs.version,
                "hashes": inputs.image_id.strip_prefix("sha256:").map(|h| vec![json!({ "alg": "SHA-256", "content": h })]).unwrap_or_default(),
                "properties": [{ "name": "veltrix:platform", "value": inputs.platform }],
            },
            "properties": [{ "name": "veltrix:coverage", "value": COVERAGE }],
        },
        "components": components,
    });
    (doc, problems)
}

/// Stores `doc` in the artefact store and records it as an `sbom` artefact; its ID, for
/// `releases.sbom_artifact_id`.
pub async fn store(
    store: &crate::artefacts::Store,
    database: &crate::db::Database,
    doc: &Value,
) -> Result<[u8; 16], String> {
    let bytes = serde_json::to_vec_pretty(doc).map_err(|e| e.to_string())?;
    let stored = store
        .put(&bytes)
        .map_err(|e| format!("the SBOM couldn't be stored: {}", e.kind()))?;
    crate::artefacts::record(
        database,
        crate::artefacts::Kind::Sbom,
        &stored.0,
        stored.1,
        &stored.2,
    )
    .await
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
