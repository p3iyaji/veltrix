//! App settings: `settings.get`, `settings.set` (E09-05) and `settings.security.set` (E09-06;
//! owner decisions 2026-12-04).
//!
//! The settings in `common.json#/$defs/Settings` live in the `settings` table, scope `global`,
//! each under `app.<name>` so they can't collide with the engine's own keys (such as
//! `runtime.endpoint`). The schema is the allowlist: the registry refuses any other key or
//! value before an operation runs, and a stored value the schema wouldn't allow (written by a
//! later version, say) reads as the default. A key that was never set reads as its default, so
//! `settings.get` always returns every key.
//!
//! **Security settings** ([`SECURITY_KEYS`]: device authentication) aren't in
//! `SettingsChange`, so `settings.set` can't touch them. `settings.security.set` changes them:
//! it is high-risk, so the Tauri core's native dialog confirms it with device authentication
//! whatever the current setting, and it is audited as `settings.security_changed`.
//!
//! **Job limits** (`limit_*`, Engine Spec §6.2) are read by the scheduler at start-up and
//! after every change; they apply to jobs that start from then on.
//!
//! **Project settings** (`common.json#/$defs/ProjectSettings`; E09-07) live in the scope
//! `project:<id as 32 hex digits>`, under the same `app.<name>` keys. Each overrides the global
//! setting of the same name; `null` (no row) follows the global one. Only `mode` exists so far
//! (FR-15 rule 3). The project must exist and not be archived (Engine Spec §4.4).

use rusqlite::OptionalExtension;
use serde_json::{Map, Value, json};

use crate::audit::{self, AuditEvent};
use crate::db::{Database, DbError};
use crate::idempotency::now_millis;
use crate::instance::rfc3339_utc_millis;
use crate::jobs::Limits;

/// Every setting with its default: NFR-16 (telemetry is opt-in), UX §2 (guided for new
/// installs), UX S-01 (onboarding until it's finished), SR-07 (device authentication on where
/// supported), Engine Spec §6.2 (job limits; `null` container steps: half the logical CPUs),
/// FR-26 (update checks on, stable channel; E10-04).
pub fn defaults() -> Vec<(&'static str, Value)> {
    vec![
        ("telemetry", json!(false)),
        ("mode", json!("guided")),
        ("onboarding_completed", json!(false)),
        ("theme", json!("system")),
        ("device_auth", json!(true)),
        ("limit_container_steps", Value::Null),
        ("limit_pipeline_runs", json!(1)),
        ("limit_ssh_per_server", json!(2)),
        ("limit_git_network", json!(4)),
        ("limit_discovery", json!(2)),
        ("updates_enabled", json!(true)),
        ("update_channel", json!("stable")),
        ("current_workspace", Value::Null),
    ]
}

/// Settings only `settings.security.set` changes.
pub const SECURITY_KEYS: &[&str] = &["device_auth"];

/// The `settings` key a setting is stored under.
fn stored_key(name: &str) -> String {
    format!("app.{name}")
}

/// Every setting: the stored value, or the default.
pub async fn get(database: &Database) -> Result<Value, DbError> {
    database.read(read_all).await
}

fn read_all(c: &rusqlite::Connection) -> rusqlite::Result<Value> {
    let all = defaults();
    let mut out: Map<String, Value> = all
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect();
    for (name, _) in &all {
        let stored: Option<String> = c
            .query_row(
                "SELECT value FROM settings WHERE scope = 'global' AND key = ?1",
                [stored_key(name)],
                |r| r.get(0),
            )
            .optional()?;
        let Some(value) = stored.and_then(|s| serde_json::from_str::<Value>(&s).ok()) else {
            continue;
        };
        // Checked against the schema with every other key at its default.
        let mut candidate = out.clone();
        candidate.insert((*name).to_owned(), value.clone());
        if crate::validate::validate_ipc("Settings", &Value::Object(candidate)).is_empty() {
            out.insert((*name).to_owned(), value);
        }
    }
    Ok(Value::Object(out))
}

fn upsert(
    tx: &rusqlite::Transaction<'_>,
    name: &str,
    value: &Value,
    at: &str,
) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO settings (scope, key, value, updated_at)
         VALUES ('global', ?1, ?2, ?3)
         ON CONFLICT (scope, key) DO UPDATE SET
           value = excluded.value, updated_at = excluded.updated_at",
        rusqlite::params![stored_key(name), value.to_string(), at],
    )?;
    Ok(())
}

/// Stores `values` (already checked against `SettingsChange`) in one transaction and returns
/// every setting. Unknown keys and security keys are ignored here: the schema has refused
/// them already, and security settings change only through [`set_security`].
pub async fn set(database: &Database, values: Map<String, Value>) -> Result<Value, DbError> {
    let at = rfc3339_utc_millis(now_millis());
    database
        .write(move |tx| {
            for (name, _) in defaults() {
                if SECURITY_KEYS.contains(&name) {
                    continue;
                }
                if let Some(value) = values.get(name) {
                    upsert(tx, name, value, &at)?;
                }
            }
            read_all(tx)
        })
        .await
}

/// Turns device authentication on or off and records `settings.security_changed` in the same
/// transaction (§14). Returns every setting.
pub async fn set_security(
    database: &Database,
    device_auth: bool,
    correlation_id: Option<[u8; 16]>,
) -> Result<Value, DbError> {
    let at = rfc3339_utc_millis(now_millis());
    database
        .write(move |tx| {
            let before = read_all(tx)?["device_auth"].clone();
            upsert(tx, "device_auth", &json!(device_auth), &at)?;
            let mut event = AuditEvent::new(
                "settings.security_changed",
                json!({ "setting": "device_auth", "from": before, "to": device_auth }),
            );
            event.correlation_id = correlation_id;
            audit::record(tx, &event)?;
            read_all(tx)
        })
        .await
}

/// Why a project's settings can't be read or changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectProblem {
    /// No project has that ID.
    NotFound,
    /// The project is archived.
    Archived,
}

/// Settings a project may override.
const PROJECT_KEYS: &[&str] = &["mode"];

fn project_scope(id: &[u8; 16]) -> String {
    format!("project:{}", crate::ipc::secret::hex(id))
}

fn project_problem(
    c: &rusqlite::Connection,
    id: &[u8; 16],
) -> rusqlite::Result<Option<ProjectProblem>> {
    let status: Option<String> = c
        .query_row(
            "SELECT status FROM projects WHERE id = ?1",
            [id.as_slice()],
            |r| r.get(0),
        )
        .optional()?;
    Ok(match status.as_deref() {
        None => Some(ProjectProblem::NotFound),
        Some("active") => None,
        Some(_) => Some(ProjectProblem::Archived),
    })
}

fn read_project(c: &rusqlite::Connection, id: &[u8; 16]) -> rusqlite::Result<Value> {
    let scope = project_scope(id);
    let mut out = Map::new();
    for name in PROJECT_KEYS {
        out.insert((*name).to_owned(), Value::Null);
        let stored: Option<String> = c
            .query_row(
                "SELECT value FROM settings WHERE scope = ?1 AND key = ?2",
                [scope.as_str(), stored_key(name).as_str()],
                |r| r.get(0),
            )
            .optional()?;
        let Some(value) = stored.and_then(|s| serde_json::from_str::<Value>(&s).ok()) else {
            continue;
        };
        let mut candidate = out.clone();
        candidate.insert((*name).to_owned(), value.clone());
        if crate::validate::validate_ipc("ProjectSettings", &Value::Object(candidate)).is_empty() {
            out.insert((*name).to_owned(), value);
        }
    }
    Ok(Value::Object(out))
}

/// A project's own settings, `null` where it follows the global setting.
pub async fn project_get(
    database: &Database,
    id: [u8; 16],
) -> Result<Result<Value, ProjectProblem>, DbError> {
    database
        .read(move |c| match project_problem(c, &id)? {
            Some(problem) => Ok(Err(problem)),
            None => read_project(c, &id).map(Ok),
        })
        .await
}

/// Stores a project's settings (already checked against the schema): a value overrides the
/// global setting, `null` removes the override. Returns the project's settings.
pub async fn project_set(
    database: &Database,
    id: [u8; 16],
    values: Map<String, Value>,
) -> Result<Result<Value, ProjectProblem>, DbError> {
    let at = rfc3339_utc_millis(now_millis());
    database
        .write(move |tx| {
            if let Some(problem) = project_problem(tx, &id)? {
                return Ok(Err(problem));
            }
            let scope = project_scope(&id);
            for name in PROJECT_KEYS {
                match values.get(*name) {
                    None => {}
                    Some(Value::Null) => {
                        tx.execute(
                            "DELETE FROM settings WHERE scope = ?1 AND key = ?2",
                            [scope.as_str(), stored_key(name).as_str()],
                        )?;
                    }
                    Some(value) => {
                        tx.execute(
                            "INSERT INTO settings (scope, key, value, updated_at)
                             VALUES (?1, ?2, ?3, ?4)
                             ON CONFLICT (scope, key) DO UPDATE SET
                               value = excluded.value, updated_at = excluded.updated_at",
                            rusqlite::params![scope, stored_key(name), value.to_string(), at],
                        )?;
                    }
                }
            }
            read_project(tx, &id).map(Ok)
        })
        .await
}

/// Whether high-risk confirmations ask for device authentication (on unless turned off).
pub async fn device_auth(database: &Database) -> Result<bool, DbError> {
    Ok(get(database).await?["device_auth"].as_bool() != Some(false))
}

/// The job limits `settings` asks for: [`Limits::default`] where a value is the default.
pub fn limits(settings: &Value) -> Limits {
    let mut limits = Limits::default();
    let read = |key: &str| {
        settings
            .get(key)
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .filter(|n| *n > 0)
    };
    if let Some(n) = read("limit_container_steps") {
        limits.container_steps = n;
    }
    if let Some(n) = read("limit_pipeline_runs") {
        limits.pipeline_runs_per_project = n;
    }
    if let Some(n) = read("limit_ssh_per_server") {
        limits.ssh_per_server = n;
    }
    if let Some(n) = read("limit_git_network") {
        limits.git_network = n;
    }
    if let Some(n) = read("limit_discovery") {
        limits.discovery = n;
    }
    limits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> (crate::test_support::TempDir, Database) {
        let t = crate::test_support::TempDir::new("settings");
        let d = Database::open(t.path()).unwrap();
        (t, d)
    }

    fn change(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    #[tokio::test]
    async fn unset_settings_read_as_their_defaults() {
        let (_t, d) = db();
        assert_eq!(
            get(&d).await.unwrap(),
            json!({
                "telemetry": false, "mode": "guided", "onboarding_completed": false,
                "theme": "system", "device_auth": true, "limit_container_steps": null,
                "limit_pipeline_runs": 1, "limit_ssh_per_server": 2, "limit_git_network": 4,
                "limit_discovery": 2, "updates_enabled": true, "update_channel": "stable",
                "current_workspace": null,
            })
        );
        assert!(device_auth(&d).await.unwrap());
        assert_eq!(limits(&get(&d).await.unwrap()), Limits::default());
    }

    #[tokio::test]
    async fn set_changes_only_what_it_names() {
        let (_t, d) = db();
        let after = set(&d, change(json!({"mode": "advanced", "telemetry": true})))
            .await
            .unwrap();
        assert_eq!(
            (&after["telemetry"], &after["mode"]),
            (&json!(true), &json!("advanced"))
        );
        assert_eq!(after["onboarding_completed"], false);
        let after = set(
            &d,
            change(json!({"onboarding_completed": true, "theme": "dark"})),
        )
        .await
        .unwrap();
        assert_eq!(after["mode"], "advanced");
        assert_eq!(after["theme"], "dark");
        assert_eq!(get(&d).await.unwrap(), after);
        // Stored under app.<name>, apart from the engine's own keys.
        let keys = d
            .read(|c| {
                let mut s = c.prepare("SELECT key FROM settings ORDER BY key")?;
                s.query_map([], |r| r.get::<_, String>(0))?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .await
            .unwrap();
        assert_eq!(
            keys,
            [
                "app.mode",
                "app.onboarding_completed",
                "app.telemetry",
                "app.theme"
            ]
        );
    }

    #[tokio::test]
    async fn set_never_changes_a_security_setting() {
        let (_t, d) = db();
        let after = set(&d, change(json!({"device_auth": false})))
            .await
            .unwrap();
        assert_eq!(after["device_auth"], true);
    }

    #[tokio::test]
    async fn security_changes_are_audited() {
        let (_t, d) = db();
        let after = set_security(&d, false, None).await.unwrap();
        assert_eq!(after["device_auth"], false);
        assert!(!device_auth(&d).await.unwrap());
        let (action, data): (String, String) = d
            .read(|c| {
                c.query_row(
                    "SELECT action, data FROM audit_logs ORDER BY seq DESC LIMIT 1",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
            })
            .await
            .unwrap();
        assert_eq!(action, "settings.security_changed");
        assert_eq!(
            serde_json::from_str::<Value>(&data).unwrap(),
            json!({"setting": "device_auth", "from": true, "to": false})
        );
    }

    #[tokio::test]
    async fn limits_follow_the_settings() {
        let (_t, d) = db();
        let after = set(
            &d,
            change(json!({"limit_container_steps": 3, "limit_ssh_per_server": 1})),
        )
        .await
        .unwrap();
        let l = limits(&after);
        assert_eq!((l.container_steps, l.ssh_per_server), (3, 1));
        assert_eq!(l.git_network, Limits::default().git_network);
        // null: back to automatic.
        let after = set(&d, change(json!({"limit_container_steps": null})))
            .await
            .unwrap();
        assert_eq!(
            limits(&after).container_steps,
            Limits::default().container_steps
        );
    }

    const PROJECT: [u8; 16] = [3; 16];

    async fn with_projects(d: &Database) {
        d.write(|tx| {
            tx.execute_batch(
                "INSERT INTO workspaces VALUES (X'01010101010101010101010101010101', 'W', 't', NULL);
                 INSERT INTO repositories (id, path, created_at)
                   VALUES (X'02020202020202020202020202020202', '/r', 't');
                 INSERT INTO projects (id, workspace_id, repository_id, name, slug, created_at)
                   VALUES (X'03030303030303030303030303030303', X'01010101010101010101010101010101',
                           X'02020202020202020202020202020202', 'App', 'app', 't');
                 INSERT INTO projects (id, workspace_id, repository_id, root, name, slug, status,
                                       created_at)
                   VALUES (X'04040404040404040404040404040404', X'01010101010101010101010101010101',
                           X'02020202020202020202020202020202', 'old', 'Old', 'old', 'archived', 't');",
            )
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_project_follows_the_global_mode_until_it_has_its_own() {
        let (_t, d) = db();
        with_projects(&d).await;
        assert_eq!(
            project_get(&d, PROJECT).await.unwrap(),
            Ok(json!({"mode": null}))
        );
        let after = project_set(&d, PROJECT, change(json!({"mode": "advanced"})))
            .await
            .unwrap();
        assert_eq!(after, Ok(json!({"mode": "advanced"})));
        assert_eq!(project_get(&d, PROJECT).await.unwrap(), after);
        // The global mode is untouched, and the override is in the project's scope.
        assert_eq!(get(&d).await.unwrap()["mode"], "guided");
        let rows = d
            .read(|c| {
                let mut s = c.prepare("SELECT scope, key FROM settings")?;
                s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .await
            .unwrap();
        assert_eq!(
            rows,
            [(
                "project:03030303030303030303030303030303".to_owned(),
                "app.mode".to_owned()
            )]
        );
        // null: follow the global mode again.
        let after = project_set(&d, PROJECT, change(json!({"mode": null})))
            .await
            .unwrap();
        assert_eq!(after, Ok(json!({"mode": null})));
        assert_eq!(
            d.read(|c| c.query_row("SELECT count(*) FROM settings", [], |r| r.get::<_, i64>(0)))
                .await
                .unwrap(),
            0
        );
    }

    #[tokio::test]
    async fn project_settings_need_an_active_project() {
        let (_t, d) = db();
        with_projects(&d).await;
        for (id, problem) in [
            ([9; 16], ProjectProblem::NotFound),
            ([4; 16], ProjectProblem::Archived),
        ] {
            assert_eq!(project_get(&d, id).await.unwrap(), Err(problem));
            assert_eq!(
                project_set(&d, id, change(json!({"mode": "advanced"})))
                    .await
                    .unwrap(),
                Err(problem)
            );
        }
        assert_eq!(
            d.read(|c| c.query_row("SELECT count(*) FROM settings", [], |r| r.get::<_, i64>(0)))
                .await
                .unwrap(),
            0
        );
    }

    #[tokio::test]
    async fn a_stored_project_value_the_schema_refuses_reads_as_null() {
        let (_t, d) = db();
        with_projects(&d).await;
        d.write(|tx| {
            tx.execute(
                "INSERT INTO settings VALUES
                   ('project:03030303030303030303030303030303', 'app.mode', '\"expert\"', 't')",
                [],
            )
        })
        .await
        .unwrap();
        assert_eq!(
            project_get(&d, PROJECT).await.unwrap(),
            Ok(json!({"mode": null}))
        );
    }

    #[tokio::test]
    async fn a_stored_value_the_schema_refuses_reads_as_the_default() {
        let (_t, d) = db();
        for (key, value) in [
            ("app.telemetry", "\"yes\""),
            ("app.mode", "\"expert\""),
            ("app.limit_git_network", "99"),
            ("app.device_auth", "0"),
        ] {
            d.write(move |tx| {
                tx.execute(
                    "INSERT INTO settings VALUES ('global', ?1, ?2, 't')",
                    [key, value],
                )
            })
            .await
            .unwrap();
        }
        let read = get(&d).await.unwrap();
        assert_eq!(read["telemetry"], false);
        assert_eq!(read["mode"], "guided");
        assert_eq!(read["limit_git_network"], 4);
        assert_eq!(read["device_auth"], true);
    }
}
