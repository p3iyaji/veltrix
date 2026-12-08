//! Workspaces (FR-01; E11-01): named groups of projects, in the `workspaces` table.
//!
//! Owner decisions 2026-12-08:
//! - **A default.** The first time the engine starts with none, it creates "My workspace"
//!   ([`ensure_default`]), so there is always one to add projects to.
//! - **Unique names** among active workspaces, ignoring case and surrounding spaces; an
//!   archived workspace's name can be reused.
//! - **Archiving hides, restoring brings back.** A workspace can be archived only when none of
//!   its projects is active, and never the last active one. Nothing is deleted.
//!
//! Workspace changes aren't audited: they change nothing that runs or deploys (Engine Spec
//! §14 lists the audited actions).

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use crate::db::{Database, DbError};
use crate::idempotency::now_millis;
use crate::instance::rfc3339_utc_millis;
use crate::ipc::secret::{uuid_string, uuid_v7_bytes};

/// The name of the workspace a new install starts with.
pub const DEFAULT_NAME: &str = "My workspace";

/// Why a workspace change was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// No workspace has that ID (`WORKSPACE_NOT_FOUND`).
    NotFound,
    /// Another active workspace has the name (`WORKSPACE_NAME_TAKEN`).
    NameTaken,
    /// It still has active projects (`WORKSPACE_NOT_EMPTY`).
    NotEmpty,
    /// It's the last active workspace (`WORKSPACE_LAST`).
    Last,
    /// It's archived, so it can't be renamed (`WORKSPACE_NOT_FOUND`, as for the user it's gone
    /// from the switcher).
    Archived,
}

impl Problem {
    /// The catalogue code.
    pub fn code(self) -> &'static str {
        match self {
            Self::NotFound | Self::Archived => "WORKSPACE_NOT_FOUND",
            Self::NameTaken => "WORKSPACE_NAME_TAKEN",
            Self::NotEmpty => "WORKSPACE_NOT_EMPTY",
            Self::Last => "WORKSPACE_LAST",
        }
    }
}

/// A workspace name as stored: trimmed, 1–100 characters, no control characters. `None` if
/// it isn't usable.
pub fn clean_name(name: &str) -> Option<String> {
    let name = name.trim();
    let chars = name.chars().count();
    ((1..=100).contains(&chars) && !name.chars().any(char::is_control)).then(|| name.to_owned())
}

const SELECT: &str = "SELECT w.id, w.name, w.created_at, w.archived_at,
       (SELECT count(*) FROM projects p WHERE p.workspace_id = w.id AND p.status = 'active')
     FROM workspaces w";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let id: Vec<u8> = r.get(0)?;
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&id[..16.min(id.len())]);
    Ok(json!({
        "workspace_id": uuid_string(&bytes),
        "name": r.get::<_, String>(1)?,
        "created_at": r.get::<_, String>(2)?,
        "archived_at": r.get::<_, Option<String>>(3)?,
        "active_projects": r.get::<_, i64>(4)?,
    }))
}

fn get(c: &Connection, id: &[u8; 16]) -> rusqlite::Result<Option<Value>> {
    c.query_row(&format!("{SELECT} WHERE w.id = ?1"), [id.as_slice()], row)
        .optional()
}

/// Whether an active workspace other than `except` has `name`, ignoring case.
fn name_taken(c: &Connection, name: &str, except: Option<&[u8; 16]>) -> rusqlite::Result<bool> {
    let mut stmt = c.prepare("SELECT id, name FROM workspaces WHERE archived_at IS NULL")?;
    let wanted = name.to_lowercase();
    let rows = stmt.query_map([], |r| {
        Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, String>(1)?))
    })?;
    for r in rows {
        let (id, other) = r?;
        if except.is_some_and(|e| e.as_slice() == id.as_slice()) {
            continue;
        }
        if other.trim().to_lowercase() == wanted {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Active workspaces oldest first, then (with `include_archived`) archived ones.
pub async fn list(database: &Database, include_archived: bool) -> Result<Vec<Value>, DbError> {
    database
        .read(move |c| {
            let filter = if include_archived {
                ""
            } else {
                " WHERE w.archived_at IS NULL"
            };
            let mut stmt = c.prepare(&format!(
                "{SELECT}{filter} ORDER BY w.archived_at IS NOT NULL, w.created_at, w.name"
            ))?;
            stmt.query_map([], row)?.collect()
        })
        .await
}

fn insert(c: &Connection, name: &str) -> rusqlite::Result<[u8; 16]> {
    let id = uuid_v7_bytes().map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    c.execute(
        "INSERT INTO workspaces (id, name, created_at, archived_at) VALUES (?1, ?2, ?3, NULL)",
        params![id.as_slice(), name, rfc3339_utc_millis(now_millis())],
    )?;
    Ok(id)
}

/// Creates a workspace named `name` (already cleaned with [`clean_name`]).
pub async fn create(database: &Database, name: String) -> Result<Result<Value, Problem>, DbError> {
    database
        .write(move |tx| {
            if name_taken(tx, &name, None)? {
                return Ok(Err(Problem::NameTaken));
            }
            let id = insert(tx, &name)?;
            Ok(get(tx, &id)?.ok_or(Problem::NotFound))
        })
        .await
}

/// Renames an active workspace.
pub async fn rename(
    database: &Database,
    id: [u8; 16],
    name: String,
) -> Result<Result<Value, Problem>, DbError> {
    database
        .write(move |tx| {
            let Some(current) = get(tx, &id)? else {
                return Ok(Err(Problem::NotFound));
            };
            if !current["archived_at"].is_null() {
                return Ok(Err(Problem::Archived));
            }
            if name_taken(tx, &name, Some(&id))? {
                return Ok(Err(Problem::NameTaken));
            }
            tx.execute(
                "UPDATE workspaces SET name = ?2 WHERE id = ?1",
                params![id.as_slice(), name],
            )?;
            Ok(get(tx, &id)?.ok_or(Problem::NotFound))
        })
        .await
}

/// Archives a workspace with no active projects, unless it's the last active one. Archiving
/// an archived workspace changes nothing.
pub async fn archive(database: &Database, id: [u8; 16]) -> Result<Result<Value, Problem>, DbError> {
    database
        .write(move |tx| {
            let Some(current) = get(tx, &id)? else {
                return Ok(Err(Problem::NotFound));
            };
            if !current["archived_at"].is_null() {
                return Ok(Ok(current));
            }
            if current["active_projects"].as_i64() != Some(0) {
                return Ok(Err(Problem::NotEmpty));
            }
            let active: i64 = tx.query_row(
                "SELECT count(*) FROM workspaces WHERE archived_at IS NULL",
                [],
                |r| r.get(0),
            )?;
            if active <= 1 {
                return Ok(Err(Problem::Last));
            }
            tx.execute(
                "UPDATE workspaces SET archived_at = ?2 WHERE id = ?1",
                params![id.as_slice(), rfc3339_utc_millis(now_millis())],
            )?;
            Ok(get(tx, &id)?.ok_or(Problem::NotFound))
        })
        .await
}

/// Restores an archived workspace, unless an active one now has its name. Restoring an active
/// workspace changes nothing.
pub async fn restore(database: &Database, id: [u8; 16]) -> Result<Result<Value, Problem>, DbError> {
    database
        .write(move |tx| {
            let Some(current) = get(tx, &id)? else {
                return Ok(Err(Problem::NotFound));
            };
            if current["archived_at"].is_null() {
                return Ok(Ok(current));
            }
            let name = current["name"].as_str().unwrap_or_default().to_owned();
            if name_taken(tx, &name, Some(&id))? {
                return Ok(Err(Problem::NameTaken));
            }
            tx.execute(
                "UPDATE workspaces SET archived_at = NULL WHERE id = ?1",
                [id.as_slice()],
            )?;
            Ok(get(tx, &id)?.ok_or(Problem::NotFound))
        })
        .await
}

/// Creates "My workspace" if there is no workspace at all (a new install). `true` if it did.
pub async fn ensure_default(database: &Database) -> Result<bool, DbError> {
    database
        .write(|tx| {
            let any: i64 = tx.query_row("SELECT count(*) FROM workspaces", [], |r| r.get(0))?;
            if any > 0 {
                return Ok(false);
            }
            insert(tx, DEFAULT_NAME)?;
            Ok(true)
        })
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> (crate::test_support::TempDir, Database) {
        let t = crate::test_support::TempDir::new("workspaces");
        let d = Database::open(t.path()).unwrap();
        (t, d)
    }

    fn id_of(w: &Value) -> [u8; 16] {
        crate::ipc::secret::parse_uuid(w["workspace_id"].as_str().unwrap()).unwrap()
    }

    #[test]
    fn names_are_trimmed_and_checked() {
        assert_eq!(clean_name("  Client work "), Some("Client work".into()));
        assert_eq!(
            clean_name(&"é".repeat(100)).map(|n| n.chars().count()),
            Some(100)
        );
        for bad in ["", "   ", "tab\there", &"a".repeat(101)] {
            assert_eq!(clean_name(bad), None, "{bad:?}");
        }
    }

    #[tokio::test]
    async fn a_new_install_gets_one_default_workspace() {
        let (_t, d) = db();
        assert!(ensure_default(&d).await.unwrap());
        assert!(!ensure_default(&d).await.unwrap());
        let all = list(&d, true).await.unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0]["name"], DEFAULT_NAME);
        assert_eq!(all[0]["active_projects"], 0);
        assert!(all[0]["archived_at"].is_null());
    }

    #[tokio::test]
    async fn names_are_unique_among_active_workspaces_ignoring_case() {
        let (_t, d) = db();
        let a = create(&d, "Clients".into()).await.unwrap().unwrap();
        assert_eq!(
            create(&d, "clients".into()).await.unwrap(),
            Err(Problem::NameTaken)
        );
        let b = create(&d, "Personal".into()).await.unwrap().unwrap();
        assert_eq!(
            rename(&d, id_of(&b), "CLIENTS".into()).await.unwrap(),
            Err(Problem::NameTaken)
        );
        // Renaming to its own name in another case is fine.
        let a2 = rename(&d, id_of(&a), "CLIENTS".into())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(a2["name"], "CLIENTS");
        // An archived workspace's name can be reused, and restoring it then clashes.
        archive(&d, id_of(&a)).await.unwrap().unwrap();
        let c = create(&d, "Clients".into()).await.unwrap().unwrap();
        assert_eq!(
            restore(&d, id_of(&a)).await.unwrap(),
            Err(Problem::NameTaken)
        );
        rename(&d, id_of(&c), "Clients 2026".into())
            .await
            .unwrap()
            .unwrap();
        let back = restore(&d, id_of(&a)).await.unwrap().unwrap();
        assert!(back["archived_at"].is_null());
    }

    #[tokio::test]
    async fn archiving_needs_no_active_projects_and_another_active_workspace() {
        let (_t, d) = db();
        let a = create(&d, "A".into()).await.unwrap().unwrap();
        assert_eq!(archive(&d, id_of(&a)).await.unwrap(), Err(Problem::Last));
        let b = create(&d, "B".into()).await.unwrap().unwrap();
        let (aid, bid) = (id_of(&a), id_of(&b));
        d.write(move |tx| {
            tx.execute_batch(
                "INSERT INTO repositories (id, path, created_at)
                   VALUES (X'02020202020202020202020202020202', '/r', 't');",
            )?;
            tx.execute(
                "INSERT INTO projects (id, workspace_id, repository_id, name, slug, created_at)
                   VALUES (X'03030303030303030303030303030303', ?1,
                           X'02020202020202020202020202020202', 'App', 'app', 't')",
                [aid.as_slice()],
            )
        })
        .await
        .unwrap();
        assert_eq!(list(&d, false).await.unwrap()[0]["active_projects"], 1);
        assert_eq!(archive(&d, aid).await.unwrap(), Err(Problem::NotEmpty));
        let archived = archive(&d, bid).await.unwrap().unwrap();
        assert!(archived["archived_at"].is_string());
        // Archiving again changes nothing; an archived workspace can't be renamed.
        assert_eq!(archive(&d, bid).await.unwrap().unwrap(), archived);
        assert_eq!(
            rename(&d, bid, "C".into()).await.unwrap(),
            Err(Problem::Archived)
        );
        // Active first, archived after with include_archived.
        let names = |v: Vec<Value>| {
            v.iter()
                .map(|w| w["name"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(list(&d, false).await.unwrap()), ["A"]);
        assert_eq!(names(list(&d, true).await.unwrap()), ["A", "B"]);
    }

    #[tokio::test]
    async fn unknown_workspaces_are_reported() {
        let (_t, d) = db();
        for r in [
            rename(&d, [9; 16], "X".into()).await.unwrap(),
            archive(&d, [9; 16]).await.unwrap(),
            restore(&d, [9; 16]).await.unwrap(),
        ] {
            assert_eq!(r, Err(Problem::NotFound));
        }
    }
}
