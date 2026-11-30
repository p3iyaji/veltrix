//! Start-up reconciliation of `vault.db` with the secret metadata in `engine.db` (SQLite spec
//! §7 "Two-database consistency"; backlog E05-06).
//!
//! A secret write touches two databases: the vault row first, then `secret_refs` (or
//! `credentials`). A crash between the two leaves them out of step, so at every start:
//!
//! | Found | Done |
//! |---|---|
//! | Vault has a newer version than `secret_refs.current_version` | Adopt it: only the engine writes the vault |
//! | `secret_refs` row (not deleted) or `credentials` row (not revoked) with no vault value for its version | Flag *missing value*: readiness reports it, the user re-enters it |
//! | `secret_refs` row marked deleted, vault still has versions | Finish the deletion |
//! | Vault values that no metadata refers to | Keep and report: never deleted automatically |
//!
//! The *missing* flags are kept in memory for this run (`engine.status`); nothing in the
//! schema changes.

use std::collections::HashSet;

use crate::db::{Database, DbError};
use crate::instance::now_utc_millis;
use crate::vault::{Vault, VaultError};

/// What reconciliation found and did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reconciliation {
    /// Secrets whose newer vault version was adopted: `(id, from, to)`.
    pub adopted: Vec<([u8; 16], u32, u32)>,
    /// Secrets and credentials whose current value isn't in the vault.
    pub missing: Vec<[u8; 16]>,
    /// Deleted secrets whose vault versions were removed now.
    pub finished_deletions: usize,
    /// Vault ids no metadata refers to (kept).
    pub orphans: usize,
}

/// Reconciliation errors.
#[derive(Debug)]
pub enum ReconcileError {
    /// The engine database failed.
    Db(DbError),
    /// The vault failed.
    Vault(VaultError),
}

impl std::fmt::Display for ReconcileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Db(e) => write!(f, "secret reconciliation failed: {e}"),
            Self::Vault(e) => write!(f, "secret reconciliation failed: {e}"),
        }
    }
}

impl std::error::Error for ReconcileError {}

fn id16(v: Vec<u8>) -> Option<[u8; 16]> {
    v.try_into().ok()
}

/// One metadata row that expects a vault value.
struct Expected {
    id: [u8; 16],
    /// `Some(version)` for `secret_refs`; `None` for credentials (any version will do).
    version: Option<u32>,
    deleted: bool,
}

/// Brings `secret_refs` and the vault back in step (see the module docs).
pub async fn reconcile(db: &Database, vault: &Vault) -> Result<Reconciliation, ReconcileError> {
    let in_vault = vault.latest_versions().map_err(ReconcileError::Vault)?;
    let expected = db
        .read(|c| {
            let mut out = Vec::new();
            let mut stmt =
                c.prepare("SELECT id, current_version, deleted_at IS NOT NULL FROM secret_refs")?;
            for row in stmt.query_map([], |r| {
                Ok((
                    r.get::<_, Vec<u8>>(0)?,
                    r.get::<_, u32>(1)?,
                    r.get::<_, bool>(2)?,
                ))
            })? {
                let (id, version, deleted) = row?;
                if let Some(id) = id16(id) {
                    out.push(Expected {
                        id,
                        version: Some(version),
                        deleted,
                    });
                }
            }
            let mut stmt = c.prepare("SELECT vault_id, revoked_at IS NOT NULL FROM credentials")?;
            for row in
                stmt.query_map([], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, bool>(1)?)))?
            {
                let (id, revoked) = row?;
                if let Some(id) = id16(id) {
                    out.push(Expected {
                        id,
                        version: None,
                        deleted: revoked,
                    });
                }
            }
            Ok(out)
        })
        .await
        .map_err(ReconcileError::Db)?;

    let mut report = Reconciliation::default();
    let mut adopt: Vec<([u8; 16], u32)> = Vec::new();
    let referenced: HashSet<[u8; 16]> = expected.iter().map(|e| e.id).collect();
    for e in &expected {
        let latest = in_vault.get(&e.id).copied();
        match (e.deleted, e.version, latest) {
            // A recorded deletion the vault didn't finish (secret_refs only; a revoked
            // credential's key is kept until the credential is removed).
            (true, Some(_), Some(_)) => {
                vault.delete(e.id).map_err(ReconcileError::Vault)?;
                report.finished_deletions += 1;
            }
            (true, _, _) => {}
            (false, Some(current), Some(latest)) if latest > current => {
                adopt.push((e.id, latest));
                report.adopted.push((e.id, current, latest));
            }
            (false, Some(current), Some(latest)) if latest < current => report.missing.push(e.id),
            (false, _, None) => report.missing.push(e.id),
            (false, _, Some(_)) => {}
        }
    }
    report.orphans = in_vault
        .keys()
        .filter(|id| !referenced.contains(*id))
        .count();

    if !adopt.is_empty() {
        db.write(move |tx| {
            let now = now_utc_millis();
            for (id, version) in &adopt {
                tx.execute(
                    "UPDATE secret_refs SET current_version = ?1, updated_at = ?2 WHERE id = ?3",
                    rusqlite::params![version, now, id.as_slice()],
                )?;
            }
            Ok(())
        })
        .await
        .map_err(ReconcileError::Db)?;
    }

    if report != Reconciliation::default() {
        tracing::warn!(
            adopted = report.adopted.len(),
            missing = report.missing.len(),
            finished_deletions = report.finished_deletions,
            orphans = report.orphans,
            "vault and secret metadata were out of step; reconciled"
        );
    }
    Ok(report)
}

/// The ids flagged missing, for quick lookup by readiness checks.
pub fn missing_set(r: &Reconciliation) -> HashSet<[u8; 16]> {
    r.missing.iter().copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;
    use crate::vault::{KeyStore, Vault};
    use secrecy::SecretString;
    use std::sync::Mutex;
    use zeroize::Zeroizing;

    #[derive(Debug, Default)]
    struct MemoryKeys(Mutex<Option<Vec<u8>>>);

    impl KeyStore for MemoryKeys {
        fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
            Ok(self.0.lock().unwrap().clone().map(Zeroizing::new))
        }
        fn store(&self, key: &[u8]) -> Result<(), String> {
            *self.0.lock().unwrap() = Some(key.to_vec());
            Ok(())
        }
    }

    const PROJECT: [u8; 16] = [3; 16];
    const OP: [u8; 16] = [9; 16];

    fn s(v: &str) -> SecretString {
        SecretString::from(v.to_owned())
    }

    async fn setup(t: &TempDir) -> (Database, Vault) {
        let db = Database::open(t.path()).unwrap();
        db.write(|tx| {
            tx.execute_batch(
                "INSERT INTO workspaces VALUES (X'01010101010101010101010101010101', 'W', 't', NULL);
                 INSERT INTO repositories (id, path, created_at)
                   VALUES (X'02020202020202020202020202020202', '/r', 't');
                 INSERT INTO projects (id, workspace_id, repository_id, name, slug, created_at)
                   VALUES (X'03030303030303030303030303030303', X'01010101010101010101010101010101',
                           X'02020202020202020202020202020202', 'App', 'app', 't');",
            )
        })
        .await
        .unwrap();
        let vault = Vault::open(t.path(), &MemoryKeys::default()).unwrap();
        (db, vault)
    }

    async fn add_ref(db: &Database, id: [u8; 16], name: &str, version: u32, deleted: bool) {
        let name = name.to_owned();
        db.write(move |tx| {
            tx.execute(
                "INSERT INTO secret_refs (id, project_id, scope_kind, name, current_version,
                   created_at, updated_at, deleted_at)
                 VALUES (?1, ?2, 'pipeline', ?3, ?4, 't', 't', ?5)",
                rusqlite::params![
                    id.as_slice(),
                    PROJECT.as_slice(),
                    name,
                    version,
                    deleted.then_some("t")
                ],
            )
        })
        .await
        .unwrap();
    }

    async fn current_version(db: &Database, id: [u8; 16]) -> u32 {
        db.read(move |c| {
            c.query_row(
                "SELECT current_version FROM secret_refs WHERE id = ?1",
                [id.as_slice()],
                |r| r.get(0),
            )
        })
        .await
        .unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn in_step_databases_need_nothing() {
        let t = TempDir::new("rec-ok");
        let (db, vault) = setup(&t).await;
        vault.put([10; 16], "pipeline", &s("v"), OP).unwrap();
        add_ref(&db, [10; 16], "TOKEN", 1, false).await;
        assert_eq!(
            reconcile(&db, &vault).await.unwrap(),
            Reconciliation::default()
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_newer_vault_version_is_adopted() {
        let t = TempDir::new("rec-adopt");
        let (db, vault) = setup(&t).await;
        let id = [11; 16];
        vault.put(id, "pipeline", &s("v1"), OP).unwrap();
        add_ref(&db, id, "TOKEN", 1, false).await;
        // A rotation wrote version 2 to the vault, then the engine crashed.
        vault.put(id, "pipeline", &s("v2"), OP).unwrap();
        let r = reconcile(&db, &vault).await.unwrap();
        assert_eq!(r.adopted, vec![(id, 1, 2)]);
        assert_eq!(current_version(&db, id).await, 2);
        // Running again finds nothing left to do.
        assert_eq!(
            reconcile(&db, &vault).await.unwrap(),
            Reconciliation::default()
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn values_missing_from_the_vault_are_flagged() {
        let t = TempDir::new("rec-missing");
        let (db, vault) = setup(&t).await;
        add_ref(&db, [12; 16], "NO_VALUE", 1, false).await;
        // The current version is newer than anything the vault has.
        vault.put([13; 16], "pipeline", &s("old"), OP).unwrap();
        add_ref(&db, [13; 16], "BEHIND", 2, false).await;
        // A credential whose key is gone.
        db.write(|tx| {
            tx.execute(
                "INSERT INTO credentials (id, kind, label, vault_id, created_at)
                 VALUES (X'14141414141414141414141414141414', 'ssh_key', 'deploy',
                         X'15151515151515151515151515151515', 't')",
                [],
            )
        })
        .await
        .unwrap();
        let r = reconcile(&db, &vault).await.unwrap();
        let missing = missing_set(&r);
        assert_eq!(missing.len(), 3);
        assert!(missing.contains(&[12; 16]) && missing.contains(&[13; 16]));
        assert!(missing.contains(&[0x15; 16]));
        assert!(r.adopted.is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_unfinished_deletion_is_finished_and_orphans_are_kept() {
        let t = TempDir::new("rec-delete");
        let (db, vault) = setup(&t).await;
        vault.put([16; 16], "pipeline", &s("gone"), OP).unwrap();
        add_ref(&db, [16; 16], "DELETED", 1, true).await;
        // A new secret whose metadata never got written (crash mid-create).
        vault.put([17; 16], "pipeline", &s("orphan"), OP).unwrap();
        let r = reconcile(&db, &vault).await.unwrap();
        assert_eq!(r.finished_deletions, 1);
        assert_eq!(r.orphans, 1);
        let left = vault.latest_versions().unwrap();
        assert!(!left.contains_key(&[16; 16]));
        assert!(
            left.contains_key(&[17; 16]),
            "orphans are never deleted automatically"
        );
        assert!(r.missing.is_empty(), "a deleted secret isn't missing");
    }
}
