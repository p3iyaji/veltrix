//! Schema versions, upgrades and writing (Config Spec §4, §3.9; E13-04).
//!
//! - **Reading** (§4.2): every `schema_version` from 1 to the newest is read. A file is checked
//!   against **its own version's** schema, then upgraded in memory, one version at a time, to
//!   the current model. A version newer than the engine knows is G002.
//! - **Writing** (§4.3): a change is written **at the file's existing version** if the result
//!   fits that version's schema. If it needs a newer version, [`Registry::write`] says so (which
//!   fields need it, and which VELTRIX reads it), and writes the newer version only with
//!   [`Upgrade::Allow`]. `templates.lock` is engine-owned and always written at the newest.
//! - **Explicit upgrade** (§4.3): [`Registry::upgrade_all`] rewrites every file to the newest
//!   versions, as one change. (The command that runs it, and its check that `.veltrix/` has no
//!   uncommitted changes, come with the editor that offers it; owner decision 2026-12-09.)
//!
//! Only version 1 exists so far ([`Registry::production`]); the tests prove the chain with a
//! test-only version 2.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::schema::{self, Kind};
use super::write::{Orders, Schemas, key_orders};
use super::{Finding, strict_json};
use crate::validate;

/// Turns a valid version-N document into a valid version-N+1 document. Must be total
/// (§4.2 rule 3).
pub type Upgrader = fn(Value) -> Value;

/// One schema version of one kind of file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version {
    pub kind: Kind,
    pub number: u64,
    /// The schema document's name in the registry.
    pub schema: &'static str,
    /// The first VELTRIX release that reads it.
    pub since: &'static str,
}

/// Whether a write may move a file to a newer schema version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upgrade {
    /// Only at the file's existing version (the default).
    Keep,
    /// The user agreed to the newer version.
    Allow,
}

/// What [`Registry::write`] produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// The file's bytes: canonical text, or the previous bytes unchanged when the content
    /// didn't change (§3.9: no reformatting without a change).
    pub bytes: Vec<u8>,
    /// The `schema_version` written.
    pub version: u64,
    pub changed: bool,
}

/// Why a write didn't happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteError {
    /// The content isn't valid at the newest version: these findings say why. VELTRIX never
    /// writes an invalid configuration (§8.4).
    Invalid(Vec<Finding>),
    /// The content needs a newer version of the file than it has; ask the user first.
    NeedsUpgrade {
        file: String,
        from: u64,
        to: u64,
        /// The first VELTRIX release that reads version `to`.
        since: String,
        /// The fields that need it, as JSON Pointers.
        fields: Vec<String>,
        /// What to tell the user.
        message: String,
    },
}

/// The schema versions and upgraders the engine knows.
#[derive(Debug, Clone)]
pub struct Registry {
    schemas: Schemas,
    versions: Vec<Version>,
    upgraders: Vec<(Kind, u64, Upgrader)>,
}

/// The first VELTRIX release, which reads version 1 of every file.
const FIRST_RELEASE: &str = "0.1.0";

impl Registry {
    /// What this engine knows: version 1 of every file.
    pub fn production() -> &'static Self {
        static REGISTRY: std::sync::OnceLock<Registry> = std::sync::OnceLock::new();
        REGISTRY.get_or_init(|| {
            let v1 = |kind: Kind| Version {
                kind,
                number: 1,
                schema: kind.schema(),
                since: FIRST_RELEASE,
            };
            Self::new(
                schema::SCHEMAS,
                [
                    Kind::Project,
                    Kind::Dependencies,
                    Kind::Pipeline,
                    Kind::Environment,
                    Kind::TemplatesLock,
                ]
                .into_iter()
                .map(v1)
                .collect(),
                Vec::new(),
            )
        })
    }

    /// A registry of schema texts by name, the versions they define, and the upgraders between
    /// them (`(kind, from, upgrader)`: from version `from` to `from + 1`).
    pub fn new(
        texts: &[(&str, &str)],
        versions: Vec<Version>,
        upgraders: Vec<(Kind, u64, Upgrader)>,
    ) -> Self {
        Self {
            schemas: Schemas::new(texts),
            versions,
            upgraders,
        }
    }

    /// The newest version of `kind`.
    pub fn newest(&self, kind: Kind) -> u64 {
        self.versions
            .iter()
            .filter(|v| v.kind == kind)
            .map(|v| v.number)
            .max()
            .unwrap_or(1)
    }

    fn version(&self, kind: Kind, number: u64) -> Option<&Version> {
        self.versions
            .iter()
            .find(|v| v.kind == kind && v.number == number)
    }

    /// Validates `value`, the file at `path`, against its own version's schema.
    pub fn validate(&self, path: &str, value: &Value) -> Vec<Finding> {
        let Some(kind) = Kind::of(path) else {
            return vec![Finding::error(
                path,
                "",
                "S:file",
                "config.unknown_file",
                "This isn't a VELTRIX configuration file.",
            )];
        };
        let newest = self.newest(kind);
        let number = value.get("schema_version").and_then(Value::as_u64);
        if let Some(n) = number
            && n > newest
        {
            return vec![Finding::error(
                path,
                "/schema_version",
                "G002",
                "config.schema_too_new",
                format!(
                    "This file uses schema version {n}, written by a newer VELTRIX. This version reads up to {newest}: update VELTRIX to use it."
                ),
            )];
        }
        // A missing or unusable version is checked against version 1, whose schema says what's
        // wrong with it.
        let number = number.filter(|n| *n >= 1).unwrap_or(1);
        let Some(doc) = self
            .version(kind, number)
            .and_then(|v| self.schemas.doc(v.schema))
        else {
            return vec![Finding::error(
                path,
                "/schema_version",
                "G002",
                "config.schema_too_new",
                format!("This VELTRIX can't read schema version {number} of this file."),
            )];
        };
        let mut findings: Vec<Finding> =
            validate::validate_in(&self.schemas.for_validator(), doc, value)
                .into_iter()
                .map(|v| schema::finding(path, &v))
                .collect();
        // One finding per place and rule: alternatives that all fail say the same thing.
        findings
            .dedup_by(|a, b| a.pointer == b.pointer && a.rule == b.rule && a.message == b.message);
        findings
    }

    /// `value`, a valid file of `kind` at version `from`, upgraded to the newest version.
    pub fn upgrade(&self, kind: Kind, mut value: Value, from: u64) -> Value {
        for n in from..self.newest(kind) {
            if let Some((_, _, up)) = self
                .upgraders
                .iter()
                .find(|(k, f, _)| *k == kind && *f == n)
            {
                value = up(value);
            }
            if let Some(o) = value.as_object_mut() {
                o.insert("schema_version".into(), json!(n + 1));
            }
        }
        value
    }

    /// Reads the file at `path`: strictly, then against its own version's schema, then upgraded
    /// to the current model (§4.2).
    pub fn read(&self, path: &str, bytes: &[u8]) -> Result<Value, Vec<Finding>> {
        let value = strict_json::parse(path, bytes).map_err(|f| vec![*f])?;
        let findings = self.validate(path, &value);
        if !findings.is_empty() {
            return Err(findings);
        }
        let Some(kind) = Kind::of(path) else {
            return Ok(value);
        };
        let from = value["schema_version"].as_u64().unwrap_or(1);
        Ok(self.upgrade(kind, value, from))
    }

    /// Writes `new`, the whole content of the file at `path` in the current model, replacing
    /// `previous` (the file's bytes, if it exists).
    pub fn write(
        &self,
        path: &str,
        previous: Option<&[u8]>,
        new: &Value,
        upgrade: Upgrade,
    ) -> Result<Written, WriteError> {
        let Some(kind) = Kind::of(path) else {
            return Err(WriteError::Invalid(self.validate(path, new)));
        };
        let newest = self.newest(kind);
        let old: Option<Value> = previous.and_then(|b| strict_json::parse(path, b).ok());
        let old_version = old
            .as_ref()
            .and_then(|v| v["schema_version"].as_u64())
            .filter(|n| (1..=newest).contains(n));

        // The content must be valid at the newest version.
        let mut current = new.clone();
        set(&mut current, "schema_version", json!(newest));
        let findings = self.validate(path, &current);
        if !findings.is_empty() {
            return Err(WriteError::Invalid(findings));
        }

        // Keep the file's version if the content fits it (§4.3); templates.lock always newest.
        let mut target = newest;
        if let Some(from) = old_version
            && from < newest
            && kind != Kind::TemplatesLock
        {
            let mut at_old = new.clone();
            set(&mut at_old, "schema_version", json!(from));
            let misfit = self.validate(path, &at_old);
            if misfit.is_empty() {
                target = from;
            } else if upgrade == Upgrade::Keep {
                let since = self
                    .version(kind, newest)
                    .map_or(FIRST_RELEASE, |v| v.since)
                    .to_owned();
                let mut fields: Vec<String> = misfit.iter().map(|f| f.pointer.clone()).collect();
                fields.dedup();
                let name = path.trim_start_matches(".veltrix/");
                let names: Vec<String> = fields
                    .iter()
                    .map(|p| format!("`{}`", p.rsplit('/').next().unwrap_or(p)))
                    .collect();
                return Err(WriteError::NeedsUpgrade {
                    file: path.to_owned(),
                    from,
                    to: newest,
                    message: format!(
                        "Using {} upgrades {name} to version {newest}. VELTRIX older than {since} won't be able to run this commit.",
                        names.join(", ")
                    ),
                    since,
                    fields,
                });
            }
        }

        let mut out = new.clone();
        set(&mut out, "schema_version", json!(target));
        // `$schema` only if the file had it (§3.3), naming the version written.
        let had = old.as_ref().and_then(|v| v.get("$schema")).cloned();
        if let Some(o) = out.as_object_mut() {
            match had {
                None => {
                    o.remove("$schema");
                }
                Some(Value::String(url)) => {
                    let url = o
                        .get("$schema")
                        .and_then(Value::as_str)
                        .map_or(url.clone(), str::to_owned);
                    o.insert("$schema".into(), json!(retarget(&url, target)));
                }
                Some(_) => {}
            }
        }

        if let (Some(prev), Some(bytes)) = (&old, previous)
            && *prev == out
        {
            return Ok(Written {
                bytes: bytes.to_vec(),
                version: target,
                changed: false,
            });
        }
        let schema_name = self
            .version(kind, target)
            .map(|v| v.schema)
            .unwrap_or_default();
        let orders: Orders = previous.and_then(key_orders).unwrap_or_default();
        let text = self
            .schemas
            .text(schema_name, &out, &orders)
            .ok_or_else(|| WriteError::Invalid(Vec::new()))?;
        Ok(Written {
            bytes: text.into_bytes(),
            version: target,
            changed: true,
        })
    }

    /// Rewrites every configuration file in `files` (path → bytes) at the newest versions:
    /// the files that change, path → new bytes. Any unreadable file stops it, with its findings.
    pub fn upgrade_all(
        &self,
        files: &BTreeMap<String, Vec<u8>>,
    ) -> Result<BTreeMap<String, Vec<u8>>, Vec<Finding>> {
        let mut findings = Vec::new();
        let mut out = BTreeMap::new();
        for (path, bytes) in files {
            let Some(kind) = Kind::of(path) else { continue };
            let from = match strict_json::parse(path, bytes) {
                Ok(v) => v["schema_version"].as_u64().unwrap_or(1),
                Err(f) => {
                    findings.push(*f);
                    continue;
                }
            };
            if from >= self.newest(kind) {
                continue;
            }
            match self.read(path, bytes) {
                Ok(current) => match self.write(path, Some(bytes), &current, Upgrade::Allow) {
                    Ok(w) => {
                        out.insert(path.clone(), w.bytes);
                    }
                    Err(WriteError::Invalid(f)) => findings.extend(f),
                    Err(WriteError::NeedsUpgrade { .. }) => {}
                },
                Err(f) => findings.extend(f),
            }
        }
        if findings.is_empty() {
            Ok(out)
        } else {
            Err(findings)
        }
    }
}

fn set(v: &mut Value, key: &str, to: Value) {
    if let Some(o) = v.as_object_mut() {
        o.insert(key.into(), to);
    }
}

/// A `$schema` URL (`https://schemas.veltrix.dev/v1/pipeline.schema.json`) for version `n`.
fn retarget(url: &str, n: u64) -> String {
    let parts: Vec<&str> = url.split('/').collect();
    parts
        .iter()
        .map(|p| {
            let is_version =
                p.len() > 1 && p.starts_with('v') && p[1..].bytes().all(|b| b.is_ascii_digit());
            if is_version {
                format!("v{n}")
            } else {
                (*p).to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests;
