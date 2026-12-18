//! The configuration hash, the snapshot cache and drift (Config Spec §3.8, Engine Spec §9.2;
//! E13-05).
//!
//! - **Hash** ([`config_hash`]): SHA-256 over every file under `.veltrix/` except `ui/`, sorted
//!   by path in byte order, each as `<path> NUL <hex SHA-256 of its bytes> LF`. Formatting
//!   changes change it: it names exactly what was reviewed.
//! - **The working folder** ([`read_folder`]) counts every file on disk, committed or not
//!   (owner decision 2026-12-09); runs will hash the commit's tree.
//! - **Checking** ([`check`]) runs every check ([`super::rules::check`]); [`record`] keeps the
//!   result: `config_snapshots` (the parsed files, upgraded, by hash, when every file reads),
//!   `config_validations` (the latest findings for the working folder) and the project's
//!   `last_config_hash` and `config_valid`.
//! - **Drift** (§9.2): edits made outside VELTRIX are seen at the next check. Valid ones are
//!   accepted silently; invalid ones mark the project invalid, and [`require_valid`] blocks runs
//!   until they're fixed.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::rules::{Context, NotChecked, Report};
use super::schema::Kind;
use super::versions::Registry;
use super::{Finding, Severity};
use crate::db::{Database, DbError};
use crate::ipc::jsonrpc::RpcError;

/// Most files read from `.veltrix/`; more is reported, not read.
pub const MAX_FILES: usize = 500;
/// Bytes read from one file: one more than the largest allowed (G004), so it is still refused.
const READ_LIMIT: u64 = super::strict_json::MAX_SIZE as u64 + 1;

/// Hex of SHA-256.
fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Whether `path` (from the project folder, `/` between names) counts for the hash: under
/// `.veltrix/`, not under `.veltrix/ui/`.
pub fn hashed(path: &str) -> bool {
    path.starts_with(".veltrix/") && !path.starts_with(".veltrix/ui/")
}

/// The configuration hash of `files` (path → bytes), lowercase hex.
pub fn config_hash(files: &BTreeMap<String, Vec<u8>>) -> String {
    let mut text = Vec::new();
    // A BTreeMap of Strings is in byte order.
    for (path, bytes) in files.iter().filter(|(p, _)| hashed(p)) {
        text.extend_from_slice(path.as_bytes());
        text.push(0);
        text.extend_from_slice(hex(bytes).as_bytes());
        text.push(b'\n');
    }
    hex(&text)
}

/// A `.veltrix/` folder as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    /// Path (`.veltrix/pipeline.json`) → bytes.
    pub files: BTreeMap<String, Vec<u8>>,
    /// Whether there were more than [`MAX_FILES`] files.
    pub more: bool,
}

/// The files of `.veltrix/` in the project folder `dir`, except `ui/`, by path
/// (`.veltrix/pipeline.json`), and whether there were more than [`MAX_FILES`]. `None` if there
/// is no `.veltrix/` folder. Symbolic links aren't followed: like Git, a link's content is its
/// target, which then fails to read as JSON. Each file is read up to the size limit plus one.
pub fn read_folder(dir: &Path) -> std::io::Result<Option<Folder>> {
    let top = dir.join(".veltrix");
    match top.symlink_metadata() {
        Ok(m) if m.is_dir() => {}
        Ok(_) => return Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    }
    let mut files = BTreeMap::new();
    let mut more = false;
    let mut todo = vec![(top, ".veltrix".to_owned())];
    while let Some((d, rel)) = todo.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(&d)?.collect::<Result<_, _>>()?;
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = format!("{rel}/{name}");
            let kind = e.file_type()?;
            if kind.is_dir() {
                if path != ".veltrix/ui" {
                    todo.push((e.path(), path));
                }
                continue;
            }
            if files.len() >= MAX_FILES {
                more = true;
                continue;
            }
            let bytes = if kind.is_symlink() {
                std::fs::read_link(e.path())?
                    .to_string_lossy()
                    .into_owned()
                    .into_bytes()
            } else {
                let mut b = Vec::new();
                std::fs::File::open(e.path())?
                    .take(READ_LIMIT)
                    .read_to_end(&mut b)?;
                b
            };
            files.insert(path, bytes);
        }
    }
    Ok(Some(Folder { files, more }))
}

/// The result of checking a project's configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub hash: String,
    pub findings: Vec<Finding>,
    pub not_checked: Vec<NotChecked>,
    /// The parsed files, upgraded to the current versions, when every file reads (path →
    /// value), with each file's own `schema_version`: what the snapshot cache keeps.
    pub snapshot: Option<(BTreeMap<String, Value>, BTreeMap<String, u64>)>,
}

impl Status {
    pub fn errors(&self) -> usize {
        self.findings.iter().filter(|f| f.is_error()).count()
    }

    pub fn warnings(&self) -> usize {
        self.findings.len() - self.errors()
    }

    /// Whether runs may start: no errors.
    pub fn valid(&self) -> bool {
        self.errors() == 0
    }

    /// As `project.get` returns it.
    pub fn json(&self) -> Value {
        json!({
            "state": if self.valid() { "valid" } else { "invalid" },
            "hash": self.hash,
            "errors": self.errors(),
            "warnings": self.warnings(),
            "findings": self.findings.iter().map(Finding::json).collect::<Vec<_>>(),
            "not_checked": self.not_checked.iter()
                .map(|n| json!({ "rule": n.rule, "reason": n.reason }))
                .collect::<Vec<_>>(),
        })
    }
}

/// Checks a folder read by [`read_folder`].
pub fn check(folder: &Folder, ctx: &Context<'_>) -> Status {
    let files = &folder.files;
    let Report {
        mut findings,
        not_checked,
    } = super::rules::check(files, ctx);
    if folder.more {
        findings.insert(
            0,
            Finding::error(
                ".veltrix/",
                "",
                "S:file",
                "config.too_many_files",
                format!("`.veltrix/` has more than {MAX_FILES} files. VELTRIX reads only the first {MAX_FILES}, so the rest aren't checked."),
            ),
        );
    }
    let structural = findings
        .iter()
        .any(|f| f.rule.starts_with("S:") || matches!(f.rule.as_str(), "G002" | "G003" | "G004"));
    let snapshot = (!structural)
        .then(|| {
            let registry = Registry::production();
            let mut parsed = BTreeMap::new();
            let mut versions = BTreeMap::new();
            for (path, bytes) in files {
                if !hashed(path) || Kind::of(path).is_none() {
                    continue;
                }
                let raw: Value = serde_json::from_slice(bytes).ok()?;
                versions.insert(path.clone(), raw["schema_version"].as_u64().unwrap_or(1));
                parsed.insert(path.clone(), registry.read(path, bytes).ok()?);
            }
            Some((parsed, versions))
        })
        .flatten();
    Status {
        hash: config_hash(files),
        findings,
        not_checked,
        snapshot,
    }
}

/// Keeps `status` for project `project_id`: the snapshot (once per hash), the latest findings
/// for the working folder, and the project's cached hash and validity.
pub async fn record(
    database: &Database,
    project_id: [u8; 16],
    status: &Status,
    now: String,
) -> Result<(), DbError> {
    let id = crate::ipc::secret::uuid_v7_bytes().map_err(DbError::Io)?;
    let hash = status.hash.clone();
    let snapshot = status
        .snapshot
        .as_ref()
        .map(|(parsed, versions)| (json!(parsed).to_string(), json!(versions).to_string()));
    let findings = Value::Array(status.findings.iter().map(Finding::json).collect()).to_string();
    let errors = status.errors() as i64;
    let warnings = status.warnings() as i64;
    let valid = i64::from(status.valid());
    database
        .write(move |tx| {
            if let Some((parsed, versions)) = snapshot {
                tx.execute(
                    "INSERT OR IGNORE INTO config_snapshots (config_hash, schema_versions, parsed, created_at)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![hash, versions, parsed, now],
                )?;
            }
            tx.execute(
                "DELETE FROM config_validations WHERE project_id = ?1 AND commit_sha IS NULL",
                [project_id.as_slice()],
            )?;
            tx.execute(
                "INSERT INTO config_validations
                   (id, project_id, commit_sha, config_hash, findings, error_count, warning_count, created_at)
                 VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?6, ?7)",
                params![id.as_slice(), project_id.as_slice(), hash, findings, errors, warnings, now],
            )?;
            tx.execute(
                "UPDATE projects SET last_config_hash = ?2, config_valid = ?3 WHERE id = ?1",
                params![project_id.as_slice(), hash, valid],
            )?;
            Ok(())
        })
        .await
}

/// Keeps `status`'s parsed files as the snapshot of its hash (once per hash), without the
/// working folder's findings: for configuration read from a commit (runs, E20-02), so a later
/// review can compare with it once it's approved.
pub async fn keep_snapshot(
    database: &Database,
    status: &Status,
    now: String,
) -> Result<(), DbError> {
    let Some((parsed, versions)) = status.snapshot.as_ref() else {
        return Ok(());
    };
    let (hash, parsed, versions) = (
        status.hash.clone(),
        json!(parsed).to_string(),
        json!(versions).to_string(),
    );
    database
        .write(move |tx| {
            tx.execute(
                "INSERT OR IGNORE INTO config_snapshots (config_hash, schema_versions, parsed, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![hash, versions, parsed, now],
            )
            .map(drop)
        })
        .await
}

/// The parsed files cached for `hash`, if any (path → value, upgraded to current versions).
pub async fn snapshot(
    database: &Database,
    hash: &str,
) -> Result<Option<BTreeMap<String, Value>>, DbError> {
    let hash = hash.to_owned();
    database
        .read(move |c| {
            let text: Option<String> = c
                .query_row(
                    "SELECT parsed FROM config_snapshots WHERE config_hash = ?1",
                    [hash],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(text.and_then(|t| serde_json::from_str(&t).ok()))
        })
        .await
}

/// Refuses to start a run on configuration with errors (Engine Spec §9.2): `VALIDATION_CONFIG_INVALID`,
/// with the errors in `data.details.findings`.
pub fn require_valid(status: &Status) -> Result<(), RpcError> {
    if status.valid() {
        return Ok(());
    }
    let errors: Vec<Value> = status
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .map(Finding::json)
        .collect();
    Err(RpcError::veltrix(
        "VALIDATION_CONFIG_INVALID",
        format!(
            "The configuration has {} error{}; runs are blocked until it's fixed.",
            errors.len(),
            if errors.len() == 1 { "" } else { "s" }
        ),
        json!({ "config_hash": status.hash, "findings": errors }),
    ))
}

#[cfg(test)]
mod tests;
