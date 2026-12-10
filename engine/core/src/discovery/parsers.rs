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
use std::path::{Path, PathBuf};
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
    /// `composer.lock`: every `ext-*` the locked packages and the platform require (E15-01).
    pub extensions: Vec<String>,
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
    /// For a project in a sub-folder: the repository's top folder and the project's root
    /// there (`apps/web`), whose lock files are read when the project has none of its own
    /// (Discovery Spec §8.4; E14-06).
    top: Option<(PathBuf, String)>,
}

/// The largest lock file read from the repository's top folder (as the index's limit).
const TOP_LOCK_LIMIT: u64 = 50 << 20;

/// A file in `dir`, if it is a regular file (not a link) within the limit.
pub(crate) fn read_plain(dir: &Path, name: &str) -> Option<Result<Vec<u8>, String>> {
    let path = dir.join(name);
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() {
        return None;
    }
    if meta.len() > TOP_LOCK_LIMIT {
        return Some(Err(format!(
            "`{name}` in the repository's top folder is too large to read"
        )));
    }
    Some(std::fs::read(&path).map_err(|e| format!("`{name}` couldn't be read: {e}")))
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
    /// Parsers for a project at `root` (from the repository's top folder `top`, `""` when it
    /// is the top), which fall back to the top folder's lock files.
    pub fn for_project(top: PathBuf, root: &str) -> Self {
        let root = if root == "." {
            String::new()
        } else {
            root.trim_matches('/').to_owned()
        };
        Self {
            cache: Mutex::new(HashMap::new()),
            top: Some((top, root)),
        }
    }

    fn load(&self, index: &Index, parser: &str) -> Loaded {
        let Ok(mut cache) = self.cache.lock() else {
            return Err("the parser cache is unavailable".into());
        };
        if let Some(hit) = cache.get(parser) {
            return hit.clone();
        }
        let result = (|| {
            let (locks, manifest) = files(parser).ok_or_else(|| format!("no parser {parser}"))?;
            let man = manifest.and_then(|m| index.read(m));
            // The project's own lock file, or else the repository top's for an app in a
            // sub-folder: then the app is a workspace member of it.
            let (file, bytes, member) = match locks.iter().find(|f| index.get(f).is_some()) {
                Some(file) => {
                    let entry = index
                        .get(file)
                        .ok_or_else(|| format!("`{file}` isn't indexed"))?;
                    if entry.too_large {
                        return Err(format!("`{file}` is too large to read"));
                    }
                    let bytes = index
                        .read(file)
                        .ok_or_else(|| format!("`{file}` couldn't be read"))?;
                    ((*file).to_owned(), bytes, None)
                }
                None => {
                    let Some((top, root)) = self.top.as_ref().filter(|(_, r)| !r.is_empty()) else {
                        return Ok(Arc::new((String::new(), Lock::default())));
                    };
                    let Some((name, read)) = locks
                        .iter()
                        .find_map(|f| read_plain(top, f).map(|r| (*f, r)))
                    else {
                        return Ok(Arc::new((String::new(), Lock::default())));
                    };
                    // Named from the project folder, so it reads as a lock file.
                    let up = "../".repeat(root.split('/').count());
                    (format!("{up}{name}"), read?, Some(root.as_str()))
                }
            };
            let lock = match parser {
                "composer_lock" => composer::parse(&bytes, man.as_deref()).map(|c| Lock {
                    extensions: c.extensions.into_iter().collect(),
                    ..c.lock
                }),
                "npm_lock" => npm::parse(&bytes, member),
                "pnpm_lock" => pnpm::parse(&bytes, member),
                _ => yarn::parse(&bytes, man.as_deref()),
            }
            .map_err(|e| format!("`{file}` couldn't be read: {e}"))?;
            let mut lock = lock;
            if member.is_some() {
                // Lines are found now: the file isn't in the index to read again.
                for r in lock.direct.values_mut() {
                    if r.line.is_none()
                        && let Some(p) = r.pointer.take()
                    {
                        r.line = formats::json_line(&bytes, &p);
                    }
                }
            }
            Ok(Arc::new((file, lock)))
        })();
        cache.insert(parser.to_owned(), result.clone());
        result
    }
}

impl LockParsers for Parsers {
    fn has(&self, parser: &str) -> bool {
        files(parser).is_some()
    }

    fn fingerprint(&self, index: &Index, parser: &str) -> String {
        use sha2::Digest;
        let Some((locks, manifest)) = files(parser) else {
            return String::new();
        };
        let mut h = sha2::Sha256::new();
        let own = locks.iter().find(|f| index.get(f).is_some());
        match own {
            Some(f) => {
                h.update(f.as_bytes());
                h.update(index.read(f).unwrap_or_default());
            }
            None => {
                if let Some((top, root)) = self.top.as_ref().filter(|(_, r)| !r.is_empty()) {
                    h.update(root.as_bytes());
                    for f in locks.iter() {
                        if let Some(Ok(bytes)) = read_plain(top, f) {
                            h.update(f.as_bytes());
                            h.update(&bytes);
                            break;
                        }
                    }
                }
            }
        }
        if let Some(m) = manifest {
            h.update(m.as_bytes());
            h.update(index.read(m).unwrap_or_default());
        }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    fn query(&self, index: &Index, parser: &str, package: &str) -> Result<Option<LockHit>, String> {
        let lock = self.load(index, parser)?;
        let (file, lock) = (&lock.0, &lock.1);
        // `ext-*` lists the PHP extensions the locked packages require (E15-01).
        if parser == "composer_lock" && package == "ext-*" {
            return Ok((!lock.extensions.is_empty()).then(|| LockHit {
                version: String::new(),
                file: file.clone(),
                line: None,
                list: Some(lock.extensions.clone()),
            }));
        }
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
            list: None,
        }))
    }
}

#[cfg(test)]
mod tests;
