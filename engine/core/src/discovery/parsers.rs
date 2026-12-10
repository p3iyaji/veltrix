//! Built-in parsers (Discovery Spec §6.2; E14-03, owner decisions 2026-12-10).
//!
//! - **Lock files:** [`composer`] (`composer.lock`), [`npm`] (`package-lock.json` v2/v3),
//!   [`pnpm`] (`pnpm-lock.yaml` v6–v9), [`yarn`] (`yarn.lock`, v1 and Berry). They keep only
//!   what discovery needs as they read, so a 50 MiB lock file costs memory near the size of
//!   the answer: JSON straight into small typed records, YAML from the event stream keeping
//!   only the importer sections, Yarn v1 line by line.
//! - **What a `lock` query reports:** the version resolved for the project's **direct**
//!   dependency (from its manifest, or the lock file's root entry). A package only other
//!   packages pull in isn't reported: discovery describes what the app itself chose.
//! - **Other files:** [`compose`] (services, images, builds, ports) and [`dockerfile`]
//!   (stages, `EXPOSE`, `CMD`, `ENTRYPOINT`); `.env` files are read by [`super::env`].
//!
//! [`Parsers`] answers the detectors' `lock` matcher. Every parser is fuzzed in CI.

pub mod compose;
pub mod composer;
pub mod dockerfile;
pub mod npm;
pub mod pnpm;
pub mod yarn;

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use super::detectors::{LockHit, LockParsers};
use super::formats;
use super::index::Index;

/// The version resolved for one direct dependency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub version: String,
    /// The line, when the parser knows it.
    pub line: Option<usize>,
    /// For JSON lock files: the pointer of the version, to find its line on demand.
    pub pointer: Option<String>,
}

/// A lock file's direct dependencies, by package name.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lock {
    pub direct: BTreeMap<String, Resolved>,
}

/// `v1.2.3` → `1.2.3`.
pub(crate) fn plain_version(v: &str) -> String {
    match v.strip_prefix(['v', 'V']) {
        Some(rest) if rest.starts_with(|c: char| c.is_ascii_digit()) => rest.to_owned(),
        _ => v.to_owned(),
    }
}

/// A parsed lock file: its path and what it holds, or why it couldn't be read.
type Loaded = Result<Arc<(String, Lock)>, String>;

/// The lock-file parsers, reading through a project's [`Index`]. Each lock file is parsed once.
#[derive(Debug, Default)]
pub struct Parsers {
    cache: Mutex<HashMap<String, Loaded>>,
}

/// Lock files each parser reads, in order of preference, and the manifest it needs.
fn files(parser: &str) -> Option<(&'static [&'static str], Option<&'static str>)> {
    Some(match parser {
        "composer_lock" => (&["composer.lock"], Some("composer.json")),
        "npm_lock" => (&["package-lock.json", "npm-shrinkwrap.json"], None),
        "pnpm_lock" => (&["pnpm-lock.yaml"], None),
        "yarn_lock" => (&["yarn.lock"], Some("package.json")),
        _ => return None,
    })
}

impl Parsers {
    fn load(&self, index: &Index, parser: &str) -> Loaded {
        let Ok(mut cache) = self.cache.lock() else {
            return Err("the parser cache is unavailable".into());
        };
        if let Some(hit) = cache.get(parser) {
            return hit.clone();
        }
        let result = (|| {
            let (locks, manifest) = files(parser).ok_or_else(|| format!("no parser {parser}"))?;
            let Some(file) = locks.iter().find(|f| index.get(f).is_some()) else {
                return Ok(Arc::new((String::new(), Lock::default())));
            };
            let entry = index
                .get(file)
                .ok_or_else(|| format!("`{file}` isn't indexed"))?;
            if entry.too_large {
                return Err(format!("`{file}` is too large to read"));
            }
            let bytes = index
                .read(file)
                .ok_or_else(|| format!("`{file}` couldn't be read"))?;
            let man = manifest.and_then(|m| index.read(m));
            let lock = match parser {
                "composer_lock" => composer::parse(&bytes, man.as_deref()).map(|c| c.lock),
                "npm_lock" => npm::parse(&bytes),
                "pnpm_lock" => pnpm::parse(&bytes),
                _ => yarn::parse(&bytes, man.as_deref()),
            }
            .map_err(|e| format!("`{file}` couldn't be read: {e}"))?;
            Ok(Arc::new(((*file).to_owned(), lock)))
        })();
        cache.insert(parser.to_owned(), result.clone());
        result
    }
}

impl LockParsers for Parsers {
    fn has(&self, parser: &str) -> bool {
        files(parser).is_some()
    }

    fn query(&self, index: &Index, parser: &str, package: &str) -> Result<Option<LockHit>, String> {
        let lock = self.load(index, parser)?;
        let (file, lock) = (&lock.0, &lock.1);
        let Some(r) = lock.direct.get(package) else {
            return Ok(None);
        };
        let line = r.line.or_else(|| {
            let p = r.pointer.as_deref()?;
            formats::json_line(&index.read(file)?, p)
        });
        Ok(Some(LockHit {
            version: r.version.clone(),
            file: file.clone(),
            line,
        }))
    }
}

#[cfg(test)]
mod tests;
