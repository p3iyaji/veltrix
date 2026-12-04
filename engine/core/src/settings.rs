//! App settings: `settings.get` and `settings.set` (E09-05; owner decision 2026-12-04).
//!
//! The settings in `common.json#/$defs/Settings` live in the `settings` table, scope `global`,
//! each under `app.<name>` so they can't collide with the engine's own keys (such as
//! `runtime.endpoint`). The schema is the allowlist: the registry refuses any other key or
//! value before an operation runs. A key that was never set reads as its default, so
//! `settings.get` always returns every key.
//!
//! Security settings (device authentication) aren't here: changing them needs device
//! authentication, which is E09-06.

use rusqlite::OptionalExtension;
use serde_json::{Map, Value, json};

use crate::db::{Database, DbError};
use crate::idempotency::now_millis;
use crate::instance::rfc3339_utc_millis;

/// Every setting with its default (NFR-16: telemetry is opt-in; UX §2: guided for new
/// installs; UX S-01: onboarding until it's finished).
pub fn defaults() -> [(&'static str, Value); 3] {
    [
        ("telemetry", json!(false)),
        ("mode", json!("guided")),
        ("onboarding_completed", json!(false)),
    ]
}

/// The `settings` key a setting is stored under.
fn stored_key(name: &str) -> String {
    format!("app.{name}")
}

/// Every setting: the stored value, or the default.
pub async fn get(database: &Database) -> Result<Value, DbError> {
    database.read(read_all).await
}

fn read_all(c: &rusqlite::Connection) -> rusqlite::Result<Value> {
    let mut out = Map::new();
    for (name, default) in defaults() {
        let stored: Option<String> = c
            .query_row(
                "SELECT value FROM settings WHERE scope = 'global' AND key = ?1",
                [stored_key(name)],
                |r| r.get(0),
            )
            .optional()?;
        // A stored value of the wrong type (written by a later version, say) reads as the
        // default rather than breaking every client.
        let value = stored
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .filter(|v| valid(name, v, &default))
            .unwrap_or(default);
        out.insert(name.to_owned(), value);
    }
    Ok(Value::Object(out))
}

/// Whether a stored value is one the schema allows: the default's type, and for `mode` one
/// of its two values.
fn valid(name: &str, value: &Value, default: &Value) -> bool {
    match name {
        "mode" => matches!(value.as_str(), Some("guided" | "advanced")),
        _ => std::mem::discriminant(value) == std::mem::discriminant(default),
    }
}

/// Stores `values` (already checked against the schema) in one transaction and returns every
/// setting. Unknown keys are ignored here; the schema has refused them already.
pub async fn set(database: &Database, values: Map<String, Value>) -> Result<Value, DbError> {
    let at = rfc3339_utc_millis(now_millis());
    database
        .write(move |tx| {
            for (name, _) in defaults() {
                let Some(value) = values.get(name) else {
                    continue;
                };
                tx.execute(
                    "INSERT INTO settings (scope, key, value, updated_at)
                     VALUES ('global', ?1, ?2, ?3)
                     ON CONFLICT (scope, key) DO UPDATE SET
                       value = excluded.value, updated_at = excluded.updated_at",
                    rusqlite::params![stored_key(name), value.to_string(), at],
                )?;
            }
            read_all(tx)
        })
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> (crate::test_support::TempDir, Database) {
        let t = crate::test_support::TempDir::new("settings");
        let d = Database::open(t.path()).unwrap();
        (t, d)
    }

    #[tokio::test]
    async fn unset_settings_read_as_their_defaults() {
        let (_t, d) = db();
        assert_eq!(
            get(&d).await.unwrap(),
            json!({"telemetry": false, "mode": "guided", "onboarding_completed": false})
        );
    }

    #[tokio::test]
    async fn set_changes_only_what_it_names() {
        let (_t, d) = db();
        let change = |v: Value| v.as_object().cloned().unwrap();
        let after = set(&d, change(json!({"mode": "advanced", "telemetry": true})))
            .await
            .unwrap();
        assert_eq!(
            after,
            json!({"telemetry": true, "mode": "advanced", "onboarding_completed": false})
        );
        let after = set(&d, change(json!({"onboarding_completed": true})))
            .await
            .unwrap();
        assert_eq!(after["mode"], "advanced");
        assert_eq!(after["onboarding_completed"], true);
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
            ["app.mode", "app.onboarding_completed", "app.telemetry"]
        );
    }

    #[tokio::test]
    async fn a_stored_value_of_the_wrong_type_reads_as_the_default() {
        let (_t, d) = db();
        d.write(|tx| {
            tx.execute(
                "INSERT INTO settings VALUES ('global', 'app.telemetry', '\"yes\"', 't')",
                [],
            )
        })
        .await
        .unwrap();
        d.write(|tx| {
            tx.execute(
                "INSERT INTO settings VALUES ('global', 'app.mode', '\"expert\"', 't')",
                [],
            )
        })
        .await
        .unwrap();
        let read = get(&d).await.unwrap();
        assert_eq!(
            (&read["telemetry"], &read["mode"]),
            (&json!(false), &json!("guided"))
        );
    }
}
