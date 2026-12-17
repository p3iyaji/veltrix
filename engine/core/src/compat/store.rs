//! Stored compatibility reports (Catalogue Spec §15; SQLite Schema Specification §4; E19-04,
//! owner decisions 2026-12-17).
//!
//! Reports go to `compatibility_reports` and their checks to `compatibility_checks`, both
//! append-only. A stored report is served in §15's shape, with what identifies it:
//! `id`, `level`, `commit` (`null` when Level 1 judged a folder with uncommitted changes),
//! `config_hash`, `job_id`, `created_at`, and for Level 2 [`super::level2::LIMITS`].

use std::collections::BTreeMap;

use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

use super::{Check, Report, Status, summarise};
use crate::db::{Database, DbError};
use crate::ipc::secret::uuid_string;

/// Reports [`list`] returns at most.
pub const LIST_MAX: u32 = 100;

/// A stored report and what identifies it.
#[derive(Debug, Clone, PartialEq)]
pub struct Stored {
    pub id: [u8; 16],
    pub commit: Option<String>,
    pub config_hash: String,
    pub job_id: Option<[u8; 16]>,
    pub created_at: String,
    pub report: Report,
}

impl Stored {
    /// §15's shape.
    pub fn json(&self) -> Value {
        let mut v = self.report.json();
        v["id"] = json!(uuid_string(&self.id));
        v["commit"] = json!(self.commit);
        v["config_hash"] = json!(self.config_hash);
        v["job_id"] = json!(self.job_id.as_ref().map(uuid_string));
        v["created_at"] = json!(self.created_at);
        if self.report.level == 2 {
            v["limits"] = json!(super::level2::LIMITS);
        }
        v
    }

    /// The summary row [`list`] gives.
    pub fn summary_json(&self) -> Value {
        json!({
            "id": uuid_string(&self.id),
            "level": self.report.level,
            "commit": self.commit,
            "catalogue_version": self.report.catalogue_version,
            "targets": self.report.targets,
            "summary": self.report.summary,
            "created_at": self.created_at,
        })
    }
}

fn parse_status(s: &str) -> Status {
    match s {
        "passed" => Status::Passed,
        "failed" => Status::Failed,
        "warning" => Status::Warning,
        "not_run" => Status::NotRun,
        _ => Status::Unknown,
    }
}

fn status_text(s: Status) -> &'static str {
    match s {
        Status::Passed => "passed",
        Status::Failed => "failed",
        Status::Warning => "warning",
        Status::NotRun => "not_run",
        Status::Unknown => "unknown",
    }
}

fn id16(v: Vec<u8>) -> [u8; 16] {
    let mut id = [0u8; 16];
    if v.len() == 16 {
        id.copy_from_slice(&v);
    }
    id
}

const COLUMNS: &str =
    "id, level, commit_sha, config_hash, job_id, created_at, catalogue_version, targets";

type Row = (
    [u8; 16],
    u8,
    Option<String>,
    String,
    Option<[u8; 16]>,
    String,
    String,
    String,
);

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    Ok((
        id16(r.get(0)?),
        r.get(1)?,
        r.get(2)?,
        r.get(3)?,
        r.get::<_, Option<Vec<u8>>>(4)?.map(id16),
        r.get(5)?,
        r.get(6)?,
        r.get(7)?,
    ))
}

fn checks(conn: &rusqlite::Connection, id: &[u8; 16]) -> rusqlite::Result<Vec<Check>> {
    let mut stmt = conn.prepare(
        "SELECT check_id, status, message, evidence, explanation_id, fix
         FROM compatibility_checks WHERE report_id = ?1 ORDER BY rowid",
    )?;
    stmt.query_map(params![id.as_slice()], |r| {
        let json_of = |s: Option<String>| s.and_then(|s| serde_json::from_str::<Value>(&s).ok());
        Ok(Check {
            id: r.get(0)?,
            status: parse_status(&r.get::<_, String>(1)?),
            message: r.get(2)?,
            evidence: json_of(r.get(3)?).unwrap_or(Value::Null),
            explanation_id: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
            fix: json_of(r.get(5)?),
        })
    })?
    .collect()
}

fn assemble(row: Row, checks: Vec<Check>) -> Stored {
    let (id, level, commit, config_hash, job_id, created_at, catalogue_version, targets) = row;
    let targets: BTreeMap<String, String> = serde_json::from_str(&targets).unwrap_or_default();
    Stored {
        id,
        commit,
        config_hash,
        job_id,
        created_at,
        report: Report {
            level,
            catalogue_version,
            targets,
            summary: summarise(&checks),
            checks,
        },
    }
}

/// Stores `report` for `project`; returns its ID.
#[allow(clippy::too_many_arguments)]
pub async fn put(
    db: &Database,
    project: [u8; 16],
    commit: Option<&str>,
    config_hash: &str,
    job_id: Option<[u8; 16]>,
    report: &Report,
    now: String,
) -> Result<[u8; 16], DbError> {
    let id = crate::ipc::secret::uuid_v7_bytes().map_err(DbError::Io)?;
    let mut ids = Vec::with_capacity(report.checks.len());
    for _ in &report.checks {
        ids.push(crate::ipc::secret::uuid_v7_bytes().map_err(DbError::Io)?);
    }
    let commit = commit.map(str::to_owned);
    let hash = config_hash.to_owned();
    let report = report.clone();
    let targets = crate::canonical::canonical_json(&json!(report.targets));
    db.write(move |tx| {
        let s = report.summary;
        tx.execute(
            "INSERT INTO compatibility_reports (id, project_id, job_id, level, commit_sha, config_hash,
               catalogue_version, targets, passed, failed, warning, not_run, unknown, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                id.as_slice(),
                project.as_slice(),
                job_id.as_ref().map(|j| j.as_slice()),
                report.level,
                commit,
                hash,
                report.catalogue_version,
                targets,
                s.passed,
                s.failed,
                s.warning,
                s.not_run,
                s.unknown,
                now
            ],
        )?;
        for (c, cid) in report.checks.iter().zip(&ids) {
            tx.execute(
                "INSERT INTO compatibility_checks (id, report_id, check_id, status, message, evidence, explanation_id, fix)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    cid.as_slice(),
                    id.as_slice(),
                    c.id,
                    status_text(c.status),
                    c.message,
                    (!c.evidence.is_null()).then(|| c.evidence.to_string()),
                    c.explanation_id,
                    c.fix.as_ref().map(Value::to_string)
                ],
            )?;
        }
        Ok(())
    })
    .await?;
    Ok(id)
}

/// The report `id` of `project`.
pub async fn get(
    db: &Database,
    project: [u8; 16],
    id: [u8; 16],
) -> Result<Option<Stored>, DbError> {
    db.read(move |conn| {
        let found = conn
            .query_row(
                &format!(
                    "SELECT {COLUMNS} FROM compatibility_reports WHERE id = ?1 AND project_id = ?2"
                ),
                params![id.as_slice(), project.as_slice()],
                row,
            )
            .optional()?;
        match found {
            None => Ok(None),
            Some(r) => {
                let c = checks(conn, &r.0)?;
                Ok(Some(assemble(r, c)))
            }
        }
    })
    .await
}

/// The newest report of `project` at `level`, if any.
pub async fn latest(
    db: &Database,
    project: [u8; 16],
    level: u8,
) -> Result<Option<Stored>, DbError> {
    db.read(move |conn| {
        let found = conn
            .query_row(
                &format!(
                    "SELECT {COLUMNS} FROM compatibility_reports WHERE project_id = ?1 AND level = ?2
                     ORDER BY created_at DESC, id DESC LIMIT 1"
                ),
                params![project.as_slice(), level],
                row,
            )
            .optional()?;
        match found {
            None => Ok(None),
            Some(r) => {
                let c = checks(conn, &r.0)?;
                Ok(Some(assemble(r, c)))
            }
        }
    })
    .await
}

/// The newest Level 2 report for the same project, commit, targets (canonical JSON) and
/// catalogue version: the cache (Catalogue Spec §13.2).
pub async fn find_level2(
    db: &Database,
    project: [u8; 16],
    commit: &str,
    catalogue_version: &str,
    targets: &str,
) -> Result<Option<Stored>, DbError> {
    let (commit, catalogue_version, targets) = (
        commit.to_owned(),
        catalogue_version.to_owned(),
        targets.to_owned(),
    );
    db.read(move |conn| {
        let found = conn
            .query_row(
                &format!(
                    "SELECT {COLUMNS} FROM compatibility_reports
                     WHERE project_id = ?1 AND level = 2 AND commit_sha = ?2
                       AND catalogue_version = ?3 AND targets = ?4
                     ORDER BY created_at DESC, id DESC LIMIT 1"
                ),
                params![project.as_slice(), commit, catalogue_version, targets],
                row,
            )
            .optional()?;
        match found {
            None => Ok(None),
            Some(r) => {
                let c = checks(conn, &r.0)?;
                Ok(Some(assemble(r, c)))
            }
        }
    })
    .await
}

/// `project`'s newest reports (at `level`, if given), at most `limit` (capped at
/// [`LIST_MAX`]), newest first, without their checks.
pub async fn list(
    db: &Database,
    project: [u8; 16],
    level: Option<u8>,
    limit: u32,
) -> Result<Vec<Stored>, DbError> {
    let limit = limit.clamp(1, LIST_MAX);
    db.read(move |conn| {
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS}, passed, failed, warning, not_run, unknown FROM compatibility_reports
             WHERE project_id = ?1 AND (?2 IS NULL OR level = ?2)
             ORDER BY created_at DESC, id DESC LIMIT ?3"
        ))?;
        stmt.query_map(params![project.as_slice(), level, limit], |r| {
            let base = row(r)?;
            let summary = super::Summary {
                passed: r.get(8)?,
                failed: r.get(9)?,
                warning: r.get(10)?,
                not_run: r.get(11)?,
                unknown: r.get(12)?,
            };
            let mut s = assemble(base, Vec::new());
            s.report.summary = summary;
            Ok(s)
        })?
        .collect()
    })
    .await
}

#[cfg(test)]
pub(crate) mod tests;
