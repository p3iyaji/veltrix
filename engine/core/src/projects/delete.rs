//! Deleting an archived project (`project.delete`; owner decisions 2026-12-26).
//!
//! - **What goes:** everything VELTRIX keeps only for the project, in one write transaction:
//!   its jobs (with their children), runs and their stages and test reports, discovery results
//!   and dismissals, configuration checks and approvals, compatibility reports, trigger state,
//!   approvals of its pipeline gates, notifications, secret references, environments without
//!   servers, its settings and the project itself. The folder can then be added again as new.
//! - **What stays:** the audit log (with a `project.delete` entry: name, folder, counts) and
//!   state transitions, which are append-only. The project's folder is never touched.
//! - **Refused:** a project that isn't archived (`PROJECT_NOT_ARCHIVED`), has jobs queued or
//!   running (`PROJECT_BUSY`), or has history that must be kept: releases, deployments,
//!   readiness reports, deployment diffs, servers assigned to its environments, or other
//!   environment records (`PROJECT_HAS_HISTORY`).
//! - **The repository** row (and with it the trust decision) is forgotten when no other project
//!   uses it, so re-adding asks about trust again.
//! - **Guards:** the history tables refuse deletes; the deletion sets `engine_flags('erasure')`
//!   for its own transaction only (migration 5), like the retention task. Foreign keys are
//!   deferred to the commit, so anything left pointing at a deleted row aborts the whole thing.
//!
//! The caller removes what lives outside `engine.db` afterwards: vault values ([`Deleted::secrets`]),
//! log files ([`Deleted::logs`]) and build caches.

use rusqlite::{OptionalExtension, Transaction};
use serde_json::{Value, json};

use super::{Problem, get};
use crate::audit::{self, AuditEvent};
use crate::db::{Database, DbError};

/// What a deletion removed, for the caller's clean-up outside the database and its answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deleted {
    /// The deleted project as it was.
    pub project: Value,
    /// Vault secret IDs to delete (every version).
    pub secrets: Vec<[u8; 16]>,
    /// Job log files, as `log_index` recorded them.
    pub logs: Vec<String>,
    /// Whether the repository's record (and its trust decision) was forgotten too.
    pub repository_forgotten: bool,
    /// Rows removed, by kind.
    pub counts: Value,
}

/// Tables whose rows mean the project has history that must be kept, with the kind reported.
const KEEP: &[(&str, &str)] = &[
    ("SELECT count(*) FROM releases WHERE project_id = ?1", "releases"),
    ("SELECT count(*) FROM deployments WHERE project_id = ?1", "deployments"),
    (
        "SELECT count(*) FROM readiness_reports WHERE project_id = ?1",
        "readiness reports",
    ),
    (
        "SELECT count(*) FROM deployment_diffs WHERE project_id = ?1",
        "deployment diffs",
    ),
    (
        "SELECT count(*) FROM deploy_targets WHERE project_id = ?1",
        "servers assigned to its environments",
    ),
    (
        "SELECT (SELECT count(*) FROM certificates WHERE environment_id IN (SELECT id FROM environments WHERE project_id = ?1))
              + (SELECT count(*) FROM domain_checks WHERE environment_id IN (SELECT id FROM environments WHERE project_id = ?1))
              + (SELECT count(*) FROM backups WHERE environment_id IN (SELECT id FROM environments WHERE project_id = ?1))
              + (SELECT count(*) FROM locks WHERE environment_id IN (SELECT id FROM environments WHERE project_id = ?1))
              + (SELECT count(*) FROM health_check_results WHERE environment_id IN (SELECT id FROM environments WHERE project_id = ?1))
              + (SELECT count(*) FROM migration_records WHERE environment_id IN (SELECT id FROM environments WHERE project_id = ?1))",
        "environment records",
    ),
];

/// The project's jobs and all their descendants.
const JOBS: &str = "WITH RECURSIVE j(id) AS (
       SELECT id FROM jobs WHERE project_id = ?1
       UNION SELECT jobs.id FROM jobs JOIN j ON jobs.parent_id = j.id)";

/// Deletes, in order, with the kind each count is reported under.
const DELETES: &[(&str, &str)] = &[
    (
        "DELETE FROM test_reports WHERE pipeline_job_id IN (SELECT pj.id FROM pipeline_jobs pj
           JOIN pipeline_runs r ON r.id = pj.run_id WHERE r.project_id = ?1)",
        "test_reports",
    ),
    (
        "DELETE FROM pipeline_jobs WHERE run_id IN (SELECT id FROM pipeline_runs WHERE project_id = ?1)",
        "stages",
    ),
    ("DELETE FROM pipeline_runs WHERE project_id = ?1", "runs"),
    (
        "DELETE FROM compatibility_checks WHERE report_id IN
           (SELECT id FROM compatibility_reports WHERE project_id = ?1)",
        "compatibility_checks",
    ),
    (
        "DELETE FROM compatibility_reports WHERE project_id = ?1",
        "compatibility_reports",
    ),
    (
        "{JOBS} DELETE FROM approvals WHERE subject_type = 'pipeline_gate' AND subject_id IN (SELECT id FROM j)",
        "approvals",
    ),
    (
        "{JOBS} DELETE FROM log_index WHERE job_id IN (SELECT id FROM j)",
        "logs",
    ),
    (
        "{JOBS} DELETE FROM jobs WHERE id IN (SELECT id FROM j)",
        "jobs",
    ),
    (
        "DELETE FROM project_profile_versions WHERE project_id = ?1",
        "discovery_results",
    ),
    (
        "DELETE FROM discovery_dismissals WHERE project_id = ?1",
        "discovery_dismissals",
    ),
    (
        "DELETE FROM config_validations WHERE project_id = ?1",
        "config_validations",
    ),
    (
        "DELETE FROM config_approvals WHERE project_id = ?1",
        "config_approvals",
    ),
    (
        "DELETE FROM trigger_state WHERE project_id = ?1",
        "triggers",
    ),
    (
        "DELETE FROM notifications WHERE project_id = ?1",
        "notifications",
    ),
    ("DELETE FROM secret_refs WHERE project_id = ?1", "secrets"),
    (
        "DELETE FROM environments WHERE project_id = ?1",
        "environments",
    ),
];

/// Deletes the archived project `id` (module docs). `confirm_name` must be the project's name,
/// as the user typed it.
pub async fn delete(
    database: &Database,
    id: [u8; 16],
    confirm_name: String,
    correlation_id: Option<[u8; 16]>,
) -> Result<Result<Deleted, Problem>, DbError> {
    database
        .write(move |tx| erase(tx, id, &confirm_name, correlation_id))
        .await
}

fn count(tx: &Transaction<'_>, sql: &str, id: &[u8; 16]) -> rusqlite::Result<i64> {
    tx.query_row(sql, [id.as_slice()], |r| r.get(0))
}

fn erase(
    tx: &Transaction<'_>,
    id: [u8; 16],
    confirm_name: &str,
    correlation_id: Option<[u8; 16]>,
) -> rusqlite::Result<Result<Deleted, Problem>> {
    let Some(project) = get(tx, &id)? else {
        return Ok(Err(Problem::NotFound));
    };
    if project["status"] != "archived" {
        return Ok(Err(Problem::NotArchived));
    }
    if project["name"].as_str() != Some(confirm_name) {
        return Ok(Err(Problem::NameMismatch));
    }
    let busy = count(
        tx,
        &format!(
            "{JOBS} SELECT count(*) FROM jobs WHERE id IN (SELECT id FROM j)
               AND state IN ('queued', 'preparing', 'running', 'waiting_approval', 'cancelling')"
        ),
        &id,
    )?;
    if busy > 0 {
        return Ok(Err(Problem::Busy { jobs: busy }));
    }
    let mut kept = Vec::new();
    for (sql, kind) in KEEP {
        if count(tx, sql, &id)? > 0 {
            kept.push(*kind);
        }
    }
    if !kept.is_empty() {
        return Ok(Err(Problem::HasHistory(kept)));
    }

    let secrets: Vec<[u8; 16]> = {
        let mut st = tx.prepare("SELECT id FROM secret_refs WHERE project_id = ?1")?;
        st.query_map([id.as_slice()], |r| r.get::<_, Vec<u8>>(0))?
            .filter_map(|b| b.ok().and_then(|b| b.try_into().ok()))
            .collect()
    };
    let logs: Vec<String> = {
        let mut st = tx.prepare(&format!(
            "{JOBS} SELECT path FROM log_index WHERE job_id IN (SELECT id FROM j)"
        ))?;
        st.query_map([id.as_slice()], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?
    };
    let repository: Vec<u8> = tx.query_row(
        "SELECT repository_id FROM projects WHERE id = ?1",
        [id.as_slice()],
        |r| r.get(0),
    )?;

    tx.execute_batch("PRAGMA defer_foreign_keys = ON;")?;
    tx.execute(
        "UPDATE engine_flags SET active = 1 WHERE name = 'erasure'",
        [],
    )?;
    let mut counts = serde_json::Map::new();
    for (sql, kind) in DELETES {
        let n = tx.execute(&sql.replace("{JOBS}", JOBS), [id.as_slice()])?;
        if n > 0 {
            counts.insert((*kind).to_owned(), json!(n));
        }
    }
    tx.execute(
        "DELETE FROM settings WHERE scope = ?1",
        [format!("project:{}", crate::ipc::secret::hex(&id))],
    )?;
    tx.execute("DELETE FROM projects WHERE id = ?1", [id.as_slice()])?;
    let others: Option<i64> = tx
        .query_row(
            "SELECT 1 FROM projects WHERE repository_id = ?1 LIMIT 1",
            [repository.as_slice()],
            |r| r.get(0),
        )
        .optional()?;
    let repository_forgotten = others.is_none();
    if repository_forgotten {
        tx.execute(
            "DELETE FROM repositories WHERE id = ?1",
            [repository.as_slice()],
        )?;
    }
    tx.execute(
        "UPDATE engine_flags SET active = 0 WHERE name = 'erasure'",
        [],
    )?;

    let counts = Value::Object(counts);
    let mut event = AuditEvent::new(
        "project.delete",
        json!({
            "name": project["name"],
            "path": project["path"],
            "repository": project["repository"],
            "repository_forgotten": repository_forgotten,
            "removed": counts,
        }),
    );
    event.project_id = Some(id);
    event.correlation_id = correlation_id;
    audit::record(tx, &event)?;
    Ok(Ok(Deleted {
        project,
        secrets,
        logs,
        repository_forgotten,
        counts,
    }))
}

#[cfg(test)]
mod tests;
