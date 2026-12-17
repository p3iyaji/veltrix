//! What Level 1 reads from Node.js lock files (Catalogue Spec §12.1, §12.2 L1-002 and L1-004;
//! E19-01).
//!
//! - `package-lock.json` (versions 2 and 3): the app's own entry (`packages[""]`, or the
//!   workspace member's path) with the ranges it was locked for, each installed package's
//!   version, and every package's `engines.node`.
//! - `pnpm-lock.yaml`: the importer (`importers["."]` or the member's path; a version 5 lock
//!   without importers keeps them at the top) with each dependency's `specifier` and `version`,
//!   and every package's `engines.node`.
//! - `yarn.lock` (Yarn 1 and 2+): the descriptors each entry was resolved for (`left-pad@^1.0.0`,
//!   `left-pad@npm:^1.0.0`) and their version. Yarn records no `engines`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::discovery::yaml;

/// Which lock file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Npm,
    Pnpm,
    Yarn,
}

impl Kind {
    pub fn file(self) -> &'static str {
        match self {
            Self::Npm => "package-lock.json",
            Self::Pnpm => "pnpm-lock.yaml",
            Self::Yarn => "yarn.lock",
        }
    }
}

/// One direct dependency as the lock recorded it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Locked {
    /// The range the lock was made for; `None` if the lock doesn't name one (npm records it,
    /// pnpm records it, Yarn records it in the descriptor).
    pub spec: Option<String>,
    /// The version installed.
    pub version: Option<String>,
}

/// A Node.js lock file, as Level 1 needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeLock {
    pub kind: Kind,
    /// Locks Level 1 can't read in sync (npm's version 1).
    pub unsupported: Option<String>,
    /// The app's direct dependencies, by name.
    pub direct: BTreeMap<String, Locked>,
    /// Yarn: every descriptor in the lock, with its version.
    pub descriptors: BTreeMap<String, String>,
    /// `engines.node` of locked packages: (package, version, range).
    pub engines: Vec<(String, String, String)>,
    /// Every locked package, direct or not, with its versions (known-issue rules, E19-02).
    pub packages: BTreeMap<String, BTreeSet<String>>,
}

/// The groups of `package.json` dependencies a lock must match.
pub const GROUPS: &[&str] = &["dependencies", "devDependencies", "optionalDependencies"];

/// `name@1.2.3(peer@4)` → (`name`, `1.2.3`); pnpm 6+ keys may start with `/`.
fn split_at_version(key: &str) -> Option<(String, String)> {
    let key = key.strip_prefix('/').unwrap_or(key);
    let at = key[1..].find('@')? + 1;
    let version = key[at + 1..].split('(').next()?;
    Some((key[..at].to_owned(), version.to_owned()))
}

/// pnpm's `1.2.3(react@18.0.0)` → `1.2.3`.
fn pnpm_version(v: &str) -> String {
    v.split('(').next().unwrap_or(v).to_owned()
}

/// Reads `bytes` as `kind`; `member` is the app's path inside the repository (`""` at the top).
pub fn read(kind: Kind, bytes: &[u8], member: &str) -> Result<NodeLock, String> {
    let mut lock = NodeLock {
        kind,
        unsupported: None,
        direct: BTreeMap::new(),
        descriptors: BTreeMap::new(),
        engines: Vec::new(),
        packages: BTreeMap::new(),
    };
    match kind {
        Kind::Npm => npm(bytes, member, &mut lock)?,
        Kind::Pnpm => pnpm(bytes, member, &mut lock)?,
        Kind::Yarn => yarn(bytes, &mut lock)?,
    }
    Ok(lock)
}

fn npm(bytes: &[u8], member: &str, lock: &mut NodeLock) -> Result<(), String> {
    let doc: Value =
        serde_json::from_slice(bytes).map_err(|e| format!("package-lock.json: {e}"))?;
    let Some(packages) = doc["packages"].as_object() else {
        lock.unsupported = Some(format!(
            "package-lock.json version {} has no `packages`",
            doc["lockfileVersion"]
        ));
        return Ok(());
    };
    let root = &packages.get(member).cloned().unwrap_or(Value::Null);
    for group in GROUPS.iter().chain(["peerDependencies"].iter()) {
        for (name, spec) in root[*group].as_object().into_iter().flatten() {
            // Installed next to the member, or hoisted to the top.
            let nested = if member.is_empty() {
                format!("node_modules/{name}")
            } else {
                format!("{member}/node_modules/{name}")
            };
            let entry = packages
                .get(&nested)
                .or_else(|| packages.get(&format!("node_modules/{name}")));
            lock.direct.insert(
                name.clone(),
                Locked {
                    spec: spec.as_str().map(str::to_owned),
                    version: entry.and_then(|e| e["version"].as_str()).map(str::to_owned),
                },
            );
        }
    }
    for (path, entry) in packages {
        if path.is_empty() || entry["link"] == true {
            continue;
        }
        // Workspace members' own folders aren't installed packages.
        let Some((_, tail)) = path.rsplit_once("node_modules/") else {
            continue;
        };
        let name = entry["name"].as_str().unwrap_or(tail).to_owned();
        let version = entry["version"].as_str().unwrap_or("").to_owned();
        if !version.is_empty() {
            lock.packages
                .entry(name.clone())
                .or_default()
                .insert(version.clone());
        }
        if let Some(range) = entry["engines"]["node"].as_str() {
            lock.engines.push((name, version, range.to_owned()));
        }
    }
    Ok(())
}

fn pnpm(bytes: &[u8], member: &str, lock: &mut NodeLock) -> Result<(), String> {
    let text = std::str::from_utf8(bytes).map_err(|e| format!("pnpm-lock.yaml: {e}"))?;
    let doc = yaml::parse_kept(text, &|p| {
        p.starts_with("/importers/")
            || p.starts_with("/specifiers/")
            || p.starts_with("/dependencies/")
            || p.starts_with("/devDependencies/")
            || p.starts_with("/optionalDependencies/")
            || (p.starts_with("/packages/")
                && (p.ends_with("/engines/node") || p.contains("/resolution/")))
    })
    .map_err(|e| format!("pnpm-lock.yaml: {e}"))?;
    let v = &doc.value;
    let importer_key = if member.is_empty() { "." } else { member };
    if let Some(importer) = v["importers"].get(importer_key) {
        for group in GROUPS {
            for (name, dep) in importer[*group].as_object().into_iter().flatten() {
                lock.direct.insert(
                    name.clone(),
                    Locked {
                        spec: dep["specifier"].as_str().map(str::to_owned),
                        version: dep["version"].as_str().map(pnpm_version),
                    },
                );
            }
        }
    } else if member.is_empty() {
        // Version 5: the top holds the root's specifiers and versions.
        for group in GROUPS {
            for (name, version) in v[*group].as_object().into_iter().flatten() {
                lock.direct.insert(
                    name.clone(),
                    Locked {
                        spec: v["specifiers"][name].as_str().map(str::to_owned),
                        version: version.as_str().map(pnpm_version),
                    },
                );
            }
        }
    }
    for (key, entry) in v["packages"].as_object().into_iter().flatten() {
        let Some((name, version)) = split_at_version(key) else {
            continue;
        };
        lock.packages
            .entry(name.clone())
            .or_default()
            .insert(version.clone());
        if let Some(range) = entry["engines"]["node"].as_str() {
            lock.engines.push((name, version, range.to_owned()));
        }
    }
    Ok(())
}

/// Every `yarn.lock` entry's descriptors and version, Yarn 1 (`version "1.2.3"`) or 2+
/// (`version: 1.2.3`).
fn yarn(bytes: &[u8], lock: &mut NodeLock) -> Result<(), String> {
    let text = std::str::from_utf8(bytes).map_err(|e| format!("yarn.lock: {e}"))?;
    let mut current: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') {
            current = line
                .trim_end_matches(':')
                .split(", ")
                .map(|d| d.trim().trim_matches('"').to_owned())
                .filter(|d| !d.is_empty() && d != "__metadata")
                .collect();
            continue;
        }
        let trimmed = line.trim();
        // Only the entry's own `version`, two spaces in.
        if line.starts_with("  ") && !line.starts_with("   ") {
            let version = trimmed
                .strip_prefix("version:")
                .or_else(|| trimmed.strip_prefix("version "))
                .map(|v| v.trim().trim_matches('"').to_owned());
            if let Some(version) = version {
                for d in current.drain(..) {
                    if let Some(at) = d.get(1..).and_then(|rest| rest.find('@')) {
                        lock.packages
                            .entry(d[..at + 1].to_owned())
                            .or_default()
                            .insert(version.clone());
                    }
                    lock.descriptors.insert(d, version.clone());
                }
            }
        }
    }
    Ok(())
}

impl NodeLock {
    /// Yarn: the entry for `name` at `spec` (`left-pad@^1.0.0`, or Yarn 2+'s
    /// `left-pad@npm:^1.0.0`).
    pub fn yarn_entry(&self, name: &str, spec: &str) -> Option<&String> {
        self.descriptors
            .get(&format!("{name}@{spec}"))
            .or_else(|| self.descriptors.get(&format!("{name}@npm:{spec}")))
    }
}
