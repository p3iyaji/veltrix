//! Environments for the desktop's screens (UX S-11, S-12; E27-01, E27-03, owner decisions
//! 2026-12-29).
//!
//! An environment is a file, `.veltrix/environments/<name>.json`, which names a deploy
//! **target**, never an address (PRD §13.8 rule 5). Which server that target means is decided
//! per computer (SQLite Spec §5.2):
//!
//! - an explicit binding in `deploy_targets` (`environment.target.bind`), else
//! - the registered server whose label is the target name (labels were made for this, E25-06),
//! - `local` is this computer.
//!
//! Binding a target is confirmed natively: it decides where deployments go.
//!
//! Policies the file omits take the defaults for the environment's kind (Config Spec §5.3.1);
//! [`defaults`] is that table, so the Policies tab shows what applies.

use crate::db::{Database, DbError};
use serde_json::{Value, json};

/// Kinds in the order the screens list them.
pub const KINDS: &[&str] = &["production", "staging", "testing", "development", "local"];

/// Whether `name` is an environment or target name (`common.schema.json` `identifier`).
pub fn name_ok(name: &str) -> bool {
    let b = name.as_bytes();
    !b.is_empty()
        && b.len() <= 63
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// The default policies for `kind` (Config Spec §5.3.1). `approval_expires` is null where the
/// table has none; per-service `backup.before_migrations` is under `backup_before_migrations`.
pub fn defaults(kind: &str) -> Value {
    let col = match kind {
        "local" => 0,
        "development" => 1,
        "testing" => 2,
        "staging" => 3,
        _ => 4,
    };
    let pick = |v: [&str; 5]| json!(v[col]);
    json!({
        "require_approval": col == 4,
        "approval_expires": if col >= 3 { json!("24h") } else { Value::Null },
        "tests_not_run": pick(["ignore", "warn", "warn", "warn", "block"]),
        "tests_failed": pick(["ignore", "warn", "block", "block", "block"]),
        "vulnerabilities": { "block_at": pick(["never", "never", "never", "never", "critical"]) },
        "audit_not_run": pick(["ignore", "ignore", "warn", "warn", "warn"]),
        "missing_secrets": pick(["warn", "block", "block", "block", "block"]),
        "key_drift": pick(["ignore", "ignore", "warn", "warn", "warn"]),
        "destructive_migrations": pick(["warn", "warn", "warn", "require_approval_and_backup", "require_approval_and_backup"]),
        "unknown_risk_migrations": pick(["warn", "warn", "warn", "warn", "require_approval"]),
        "unpinned_images": pick(["ignore", "warn", "warn", "warn", "block"]),
        "downtime_restart": pick(["ignore", "ignore", "ignore", "warn", "require_approval"]),
        "backup_before_migrations": col == 4,
    })
}

/// Which server a target means on this computer.
#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub server_id: [u8; 16],
    pub label: String,
    pub host: String,
    /// `bound` (an explicit binding) or `label` (a server with that label).
    pub how: &'static str,
}

impl Binding {
    pub fn json(&self) -> Value {
        json!({
            "server_id": crate::ipc::secret::uuid_string(&self.server_id),
            "label": self.label, "host": self.host, "how": self.how,
        })
    }
}

/// The server `target` means for `project` on this computer, if any (`local` has none).
pub async fn binding(
    db: &Database,
    project: [u8; 16],
    target: &str,
) -> Result<Option<Binding>, DbError> {
    let target = target.to_owned();
    db.read(move |c| {
        use rusqlite::OptionalExtension;
        if target == "local" {
            return Ok(None);
        }
        let bound = c
            .query_row(
                "SELECT s.id, s.label, s.host FROM deploy_targets d JOIN servers s ON s.id = d.server_id
                 WHERE d.project_id = ?1 AND d.target_name = ?2 AND s.removed_at IS NULL",
                rusqlite::params![project.as_slice(), target],
                |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
            )
            .optional()?;
        let (row, how) = match bound {
            Some(r) => (Some(r), "bound"),
            None => (
                c.query_row(
                    "SELECT id, label, host FROM servers WHERE label = ?1 AND removed_at IS NULL",
                    [&target],
                    |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
                )
                .optional()?,
                "label",
            ),
        };
        Ok(row.map(|(id, label, host)| Binding {
            server_id: id.try_into().unwrap_or([0; 16]),
            label,
            host,
            how,
        }))
    })
    .await
}

/// Binds `target` to `server` for `project` on this computer, or removes the explicit binding
/// (`None`: the target falls back to a server with that label).
pub async fn bind(
    db: &Database,
    project: [u8; 16],
    target: &str,
    server: Option<[u8; 16]>,
    now: String,
) -> Result<(), DbError> {
    let target = target.to_owned();
    db.write(move |tx| {
        match server {
            Some(s) => tx.execute(
                "INSERT INTO deploy_targets (project_id, target_name, server_id, bound_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (project_id, target_name) DO UPDATE SET server_id = excluded.server_id, bound_at = excluded.bound_at",
                rusqlite::params![project.as_slice(), target, s.as_slice(), now],
            )?,
            None => tx.execute(
                "DELETE FROM deploy_targets WHERE project_id = ?1 AND target_name = ?2",
                rusqlite::params![project.as_slice(), target],
            )?,
        };
        Ok(())
    })
    .await
}

/// The environment files in the project folder at `path`: name and parsed content (`Err` with
/// why when one can't be read), sorted by kind, then name.
pub fn read_all(path: &std::path::Path) -> Vec<(String, Result<Value, String>)> {
    let dir = path.join(".veltrix/environments");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<(String, Result<Value, String>)> = entries
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            let name = file.strip_suffix(".json")?.to_owned();
            if !name_ok(&name) || !e.file_type().ok()?.is_file() {
                return None;
            }
            let parsed = std::fs::read(e.path())
                .map_err(|e| format!("couldn't be read: {}", e.kind()))
                .and_then(|b| {
                    serde_json::from_slice::<Value>(&b).map_err(|_| "isn't valid JSON".to_owned())
                });
            Some((name, parsed))
        })
        .collect();
    let rank = |v: &Result<Value, String>| {
        v.as_ref()
            .ok()
            .and_then(|v| v["kind"].as_str())
            .and_then(|k| KINDS.iter().position(|x| *x == k))
            .unwrap_or(KINDS.len())
    };
    out.sort_by(|a, b| rank(&a.1).cmp(&rank(&b.1)).then_with(|| a.0.cmp(&b.0)));
    out
}

/// What the screens show about a bound server: its label and host, and whether the core plans
/// have prepared it (from its latest inspection; null when it hasn't been inspected).
pub async fn server_state(db: &Database, b: &Binding) -> Value {
    let ready = match crate::plans::templates(db, b.server_id).await {
        Ok(t) if t["inspected"] == true => json!(t["next"].is_null()),
        _ => Value::Null,
    };
    let mut v = b.json();
    v["ready"] = ready;
    v
}

#[cfg(test)]
mod tests;
