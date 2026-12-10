//! The Node.js package manager (Discovery Spec §10.1; E16-01, owner decision 2026-12-10).
//!
//! - **Evidence:** `package.json`'s `packageManager` (Corepack, `pnpm@9.12.0`), and the lock
//!   files: `package-lock.json` or `npm-shrinkwrap.json` (npm), `pnpm-lock.yaml` (pnpm),
//!   `yarn.lock` (Yarn: classic with the v1 header, Berry with `__metadata` or a `.yarnrc.yml`),
//!   `bun.lock` or `bun.lockb` (Bun, Release 2). An app in a sub-folder with none of its own uses
//!   the repository top's, like the lock-file parsers (E14-06); Corepack's field is read there
//!   too.
//! - **Decision:**
//!   - `packageManager` names the manager (high), with its version. If the lock files point
//!     elsewhere, it's asked, with their manager as a candidate (owner decision): a frozen
//!     install with the wrong manager fails.
//!   - Otherwise exactly one manager's lock file names it (high); several are a conflict to
//!     confirm.
//!   - No lock file: npm (low, confirmed), and `DISCOVERY_NO_LOCKFILE` because installs can't be
//!     frozen.
//!   - Bun gets `DISCOVERY_BUN_UNSUPPORTED`; with no other manager, nothing is proposed.
//! - **Fields:** `package_managers.node` (`npm`, `pnpm` or `yarn`, as `project.json` has it),
//!   `package_managers.node.version` (Corepack's), and `package_managers.node.yarn` (`classic`
//!   or `berry`), which the templates need and `project.json` doesn't hold.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

use super::detectors::Confidence;
use super::index::Index;
use super::parsers::read_plain;
use super::resolve::{Candidate, Field, Profile, Provenance, Source};

const DETECTOR: &str = "node.package_manager";

/// Lock files, in the order they're looked for, with their manager.
const LOCKS: &[(&str, &str)] = &[
    ("package-lock.json", "npm"),
    ("npm-shrinkwrap.json", "npm"),
    ("pnpm-lock.yaml", "pnpm"),
    ("yarn.lock", "yarn"),
    ("bun.lock", "bun"),
    ("bun.lockb", "bun"),
];

/// Where the project's files are read: its own index, or the repository top for an app in a
/// sub-folder.
struct Files<'a> {
    index: &'a Index,
    /// The repository top, and how to name its files from the project (`../../`).
    top: Option<(&'a Path, String)>,
}

impl Files<'_> {
    /// `name`'s bytes and the path to cite, from the project, else the top.
    fn read(&self, name: &str) -> Option<(Vec<u8>, String)> {
        if self.index.get(name).is_some() {
            return self.index.read(name).map(|b| (b, name.to_owned()));
        }
        None
    }

    fn top_read(&self, name: &str) -> Option<(Vec<u8>, String)> {
        let (top, up) = self.top.as_ref()?;
        let bytes = read_plain(top, name)?.ok()?;
        Some((bytes, format!("{up}{name}")))
    }

    fn exists_here(&self, name: &str) -> bool {
        self.index.get(name).is_some()
    }

    fn exists_top(&self, name: &str) -> bool {
        self.top
            .as_ref()
            .is_some_and(|(top, _)| top.join(name).symlink_metadata().is_ok_and(|m| m.is_file()))
    }
}

fn source(file: &str, pointer: Option<&str>) -> Source {
    Source {
        file: Some(file.to_owned()),
        pointer: pointer.map(str::to_owned),
        line: None,
        detector: DETECTOR.into(),
    }
}

fn new_field(
    value: Option<Value>,
    provenance: Provenance,
    confidence: Confidence,
    sources: Vec<Source>,
) -> Field {
    Field {
        value,
        provenance,
        confidence,
        sources,
        candidates: Vec::new(),
        requires_confirmation: false,
        reasons: Vec::new(),
    }
}

/// `packageManager`'s name and version: `pnpm@9.12.0+sha512.…` → (`pnpm`, `9.12.0`).
fn corepack(text: &str) -> Option<(String, Option<String>)> {
    let (name, rest) = match text.split_once('@') {
        Some((n, r)) => (n, Some(r)),
        None => (text, None),
    };
    let name = name.trim();
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_lowercase()) {
        return None;
    }
    let version = rest
        .map(|r| r.split('+').next().unwrap_or(r).trim().to_owned())
        .filter(|v| {
            !v.is_empty()
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        });
    Some((name.to_owned(), version))
}

/// Adds the package manager fields and warnings, for a project with a `package.json`.
pub fn propose(
    top: &Path,
    root: &str,
    index: &Index,
    previous: &BTreeMap<String, Value>,
    p: &mut Profile,
) {
    if index.get("package.json").is_none() {
        return;
    }
    let files = Files {
        index,
        top: (!root.is_empty()).then(|| (top, "../".repeat(root.split('/').count()))),
    };

    // Lock files: the project's own, else the top's.
    let mut found: Vec<(&str, String)> = LOCKS
        .iter()
        .filter(|(f, _)| files.exists_here(f))
        .map(|(f, m)| (*m, (*f).to_owned()))
        .collect();
    if found.is_empty() {
        found = LOCKS
            .iter()
            .filter(|(f, _)| files.exists_top(f))
            .map(|(f, m)| {
                (
                    *m,
                    format!("{}{f}", files.top.as_ref().map_or("", |t| t.1.as_str())),
                )
            })
            .collect();
    }
    let bun: Vec<String> = found
        .iter()
        .filter(|(m, _)| *m == "bun")
        .map(|(_, f)| f.clone())
        .collect();
    let locks: Vec<(&str, String)> = found.into_iter().filter(|(m, _)| *m != "bun").collect();
    let mut managers: Vec<&str> = locks.iter().map(|(m, _)| *m).collect();
    managers.dedup();
    if !bun.is_empty() {
        p.warnings.push((
            "DISCOVERY_BUN_UNSUPPORTED".into(),
            format!(
                "{} is Bun's: Bun arrives in Release 2, so it isn't used.",
                bun.join(", ")
            ),
        ));
    }

    // Corepack's field: the project's package.json, else the top's.
    let pm = files
        .read("package.json")
        .and_then(|(b, f)| {
            let v: Value = serde_json::from_slice(&b).ok()?;
            Some((v["packageManager"].as_str()?.to_owned(), f))
        })
        .or_else(|| {
            let (b, f) = files.top_read("package.json")?;
            let v: Value = serde_json::from_slice(&b).ok()?;
            Some((v["packageManager"].as_str()?.to_owned(), f))
        })
        .and_then(|(text, f)| corepack(&text).map(|c| (c, f)));

    let lock_sources = |m: &str| -> Vec<Source> {
        locks
            .iter()
            .filter(|(lm, _)| *lm == m)
            .map(|(_, f)| source(f, None))
            .collect()
    };
    let lock_provenance = Provenance::Lock;

    let mut field = match &pm {
        Some(((name, _), file)) if name == "bun" => {
            p.warnings.push((
                "DISCOVERY_BUN_UNSUPPORTED".into(),
                format!("{file} asks for Bun: Bun arrives in Release 2."),
            ));
            let mut f = new_field(
                None,
                Provenance::Manifest,
                Confidence::High,
                vec![source(file, Some("/packageManager"))],
            );
            f.confirm("Bun isn't supported yet: choose npm, pnpm or Yarn");
            f
        }
        Some(((name, _), file)) if ["npm", "pnpm", "yarn"].contains(&name.as_str()) => {
            let mut f = new_field(
                Some(json!(name)),
                Provenance::Manifest,
                Confidence::High,
                vec![source(file, Some("/packageManager"))],
            );
            let others: Vec<&&str> = managers.iter().filter(|m| **m != name.as_str()).collect();
            if !locks.is_empty() && !managers.contains(&name.as_str()) {
                for m in others {
                    f.candidates.push(Candidate {
                        value: json!(m),
                        provenance: lock_provenance,
                        confidence: Confidence::High,
                        sources: lock_sources(m),
                    });
                }
                f.confirm(format!(
                    "packageManager says {name}, but the lock file is {}'s",
                    managers.join(" and ")
                ));
            }
            f
        }
        _ => match managers.as_slice() {
            [] if bun.is_empty() => {
                let mut f = new_field(
                    Some(json!("npm")),
                    Provenance::Default,
                    Confidence::Low,
                    Vec::new(),
                );
                f.confirm("there's no lock file, so npm is assumed");
                f
            }
            [] => {
                let mut f = new_field(
                    None,
                    Provenance::Lock,
                    Confidence::High,
                    bun.iter().map(|b| source(b, None)).collect(),
                );
                f.confirm("Bun isn't supported yet: choose npm, pnpm or Yarn");
                f
            }
            [one] => new_field(
                Some(json!(one)),
                lock_provenance,
                Confidence::High,
                lock_sources(one),
            ),
            several => {
                let mut f = new_field(None, lock_provenance, Confidence::High, Vec::new());
                for m in several {
                    f.candidates.push(Candidate {
                        value: json!(m),
                        provenance: lock_provenance,
                        confidence: Confidence::High,
                        sources: lock_sources(m),
                    });
                }
                f.confirm(format!(
                    "lock files for {} were found",
                    several.join(" and ")
                ));
                f
            }
        },
    };
    if locks.is_empty() {
        p.warnings.push((
            "DISCOVERY_NO_LOCKFILE".into(),
            "There's no lock file, so installs can't be frozen: each build may get different dependency versions.".into(),
        ));
    }
    if let Some(v) = previous.get("package_managers.node") {
        field.value = Some(v.clone());
        field.provenance = Provenance::User;
        field.requires_confirmation = false;
        field.reasons.clear();
    }
    let chosen = field
        .value
        .as_ref()
        .and_then(Value::as_str)
        .map(str::to_owned);
    p.fields.insert("package_managers.node".into(), field);

    // Corepack's version, when it names the chosen manager.
    if let Some(((name, Some(version)), file)) = &pm
        && chosen.as_deref() == Some(name.as_str())
    {
        p.fields.insert(
            "package_managers.node.version".into(),
            new_field(
                Some(json!(version)),
                Provenance::Manifest,
                Confidence::High,
                vec![source(file, Some("/packageManager"))],
            ),
        );
    }

    // Yarn classic or Berry: the lock file's header, or a .yarnrc.yml.
    if chosen.as_deref() == Some("yarn") {
        let lock = files
            .read("yarn.lock")
            .or_else(|| files.top_read("yarn.lock"));
        let rc = files.exists_here(".yarnrc.yml") || files.exists_top(".yarnrc.yml");
        let flavour = match &lock {
            Some((b, _))
                if String::from_utf8_lossy(&b[..b.len().min(4096)]).contains("__metadata:") =>
            {
                Some("berry")
            }
            Some((b, _))
                if String::from_utf8_lossy(&b[..b.len().min(4096)])
                    .contains("# yarn lockfile v1") =>
            {
                Some("classic")
            }
            _ if rc => Some("berry"),
            _ => match &pm {
                Some(((_, Some(v)), _)) if v.starts_with('1') => Some("classic"),
                Some(((_, Some(_)), _)) => Some("berry"),
                _ => None,
            },
        };
        if let Some(fl) = flavour {
            let sources = lock
                .map(|(_, f)| vec![source(&f, None)])
                .unwrap_or_default();
            p.fields.insert(
                "package_managers.node.yarn".into(),
                new_field(Some(json!(fl)), Provenance::Lock, Confidence::High, sources),
            );
        }
    }
}

#[cfg(test)]
mod tests;
