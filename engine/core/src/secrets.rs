//! Secrets for jobs (Engine Spec §12.1; Config Spec §5.3 "Pipeline secrets versus environment
//! secrets"; E18-04, owner decisions 2026-12-14).
//!
//! - **Scopes.** A value is bound to `project:<id>/pipeline` or
//!   `project:<id>/environment:<name>` ([`vault_scope`]), part of its encryption's associated
//!   data, so it can't be moved to another project's or environment's secret. The variables
//!   and secrets editor (E27) writes with the same function.
//! - **Declared only.** A stage gets only the secrets it declares (`secrets: ["NAME" |
//!   {name, as}]`, [`declared`]), looked up in `secret_refs` for the scope and read from the
//!   vault at the version `secret_refs` records ([`release`]).
//! - **Missing means no start.** A secret with no metadata, a deleted one, or one whose
//!   current version isn't in the vault fails the job before anything is released:
//!   `VAULT_SECRET_MISSING`, naming the secrets, never a value.
//! - **Masked first.** Each value is registered for masking (`protect`) before it's returned.
//! - **Delivery** is the container's ([`crate::runtime::container::run_with_secrets`]): every
//!   value is written into a `tmpfs` at `/run/secrets` after the container starts, never into
//!   its configuration or onto disk. A small wrapper ([`WRAPPER`]) waits for them, exports the
//!   `as: env` ones and removes their files, then runs the stage's command. `as: file`
//!   secrets stay at `/run/secrets/<name>`, mode 0400, owned by the job's user.

use secrecy::SecretString;
use serde_json::{Value, json};

use crate::db::{Database, DbError};
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::uuid_string;
use crate::vault::Vault;

/// Where secrets are in a job container.
pub const MOUNT: &str = "/run/secrets";
/// The wrapper's own folder in [`MOUNT`]: `env/<NAME>` files, then `ready`.
pub const STAGING: &str = "/run/secrets/.veltrix";
/// `/run/secrets`: small, no executables, writable by the job's user (who it is isn't known
/// until the container runs).
pub const TMPFS_OPTIONS: &str = "rw,nosuid,nodev,noexec,size=16m,mode=1777";

/// Runs as `sh -c WRAPPER veltrix-secrets <command…>`: waits up to 60 s for the engine's
/// `ready` file, exports each `env/<NAME>` file as a variable, removes the staging folder, then
/// becomes the command. A value's trailing newlines are dropped, as `$(cat …)` does.
pub const WRAPPER: &str = r#"d=/run/secrets/.veltrix
i=0
while [ ! -e "$d/ready" ]; do
  i=$((i+1))
  if [ "$i" -gt 600 ]; then echo "VELTRIX: the secrets weren't delivered" >&2; exit 125; fi
  sleep 0.1
done
for f in "$d"/env/*; do
  [ -f "$f" ] || continue
  n="${f##*/}"
  v="$(cat "$f")"
  export "$n=$v"
done
rm -rf "$d"
unset d i f n v
exec "$@""#;

/// Which secrets a value belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// Test and build stages (the pipeline's top-level `secrets`).
    Pipeline,
    /// Deployment stages: the target environment's secrets.
    Environment(String),
}

impl Scope {
    fn kind(&self) -> &'static str {
        match self {
            Self::Pipeline => "pipeline",
            Self::Environment(_) => "environment",
        }
    }

    fn name(&self) -> &str {
        match self {
            Self::Pipeline => "",
            Self::Environment(n) => n,
        }
    }
}

/// `secret.list` (Engine Spec §12; E21-05): the project's secrets in `scope`, names only
/// (with description, version and times). It reads `secret_refs`, never the vault, so it works
/// with the vault locked and can't reveal a value.
pub async fn list(db: &Database, project: [u8; 16], scope: &Scope) -> Result<Vec<Value>, DbError> {
    let (kind, name) = (scope.kind(), scope.name().to_owned());
    db.read(move |c| {
        let mut stmt = c.prepare(
            "SELECT name, description, current_version, created_at, updated_at FROM secret_refs
             WHERE project_id = ?1 AND scope_kind = ?2 AND scope_name = ?3 AND deleted_at IS NULL
             ORDER BY name",
        )?;
        stmt.query_map(rusqlite::params![project.as_slice(), kind, name], |r| {
            Ok(json!({
                "name": r.get::<_, String>(0)?,
                "description": r.get::<_, Option<String>>(1)?,
                "version": r.get::<_, i64>(2)?,
                "created_at": r.get::<_, String>(3)?,
                "updated_at": r.get::<_, String>(4)?,
            }))
        })?
        .collect()
    })
    .await
}

/// The vault scope string for `project`'s secrets in `scope`.
pub fn vault_scope(project: &[u8; 16], scope: &Scope) -> String {
    match scope {
        Scope::Pipeline => format!("project:{}/pipeline", uuid_string(project)),
        Scope::Environment(e) => format!("project:{}/environment:{e}", uuid_string(project)),
    }
}

/// A strong random value for secret `name` (E27-06, owner decision 2026-12-29), made in the
/// engine so it never reaches the page: 32 random bytes from the OS, as URL-safe base64
/// without padding; Laravel's `APP_KEY` as `base64:` and standard base64, what
/// `php artisan key:generate` writes.
pub fn generate(name: &str) -> Result<SecretString, RpcError> {
    let mut bytes = zeroize::Zeroizing::new([0u8; 32]);
    crate::ipc::secret::os_random(bytes.as_mut()).map_err(|e| {
        RpcError::veltrix(
            "ENGINE_INTERNAL",
            format!("no OS randomness: {e}"),
            json!({}),
        )
    })?;
    let value = if name == "APP_KEY" {
        format!(
            "base64:{}",
            crate::masking::base64(bytes.as_ref(), crate::masking::STANDARD, true)
        )
    } else {
        crate::masking::base64(bytes.as_ref(), crate::masking::URL_SAFE, false)
    };
    Ok(SecretString::from(value))
}

/// The largest value [`set`] stores (bytes): enough for keys and certificates.
pub const MAX_VALUE: usize = 64 * 1024;

/// What [`set`] and [`delete`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changed {
    pub version: Option<u32>,
    /// It existed before (set: a replacement; delete: something was deleted).
    pub existed: bool,
}

fn vault_err(e: crate::vault::VaultError) -> RpcError {
    RpcError::veltrix(e.code(), e.to_string(), json!({}))
}

fn db_err(e: DbError) -> RpcError {
    RpcError::veltrix(e.code(), e.to_string(), json!({}))
}

/// The `secret_refs` row of `name` in `scope`, deleted or not: its ID and whether it's live.
async fn existing(
    db: &Database,
    project: [u8; 16],
    scope: &Scope,
    name: &str,
) -> Result<Option<([u8; 16], bool)>, DbError> {
    let (kind, sname, name) = (scope.kind(), scope.name().to_owned(), name.to_owned());
    db.read(move |c| {
        use rusqlite::OptionalExtension;
        c.query_row(
            "SELECT id, deleted_at IS NULL FROM secret_refs
             WHERE project_id = ?1 AND scope_kind = ?2 AND scope_name = ?3 AND name = ?4",
            rusqlite::params![project.as_slice(), kind, sname, name],
            |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, bool>(1)?)),
        )
        .optional()
        .map(|o| o.map(|(id, live)| (id.try_into().unwrap_or([0; 16]), live)))
    })
    .await
}

/// `secret.set` (E27-02, owner decisions 2026-12-29): stores `value` as a new version of
/// `name` in `scope`, encrypted and bound to the project and scope (`vault_scope`), and records
/// its metadata in `secret_refs`. The value is never returned, logged or stored elsewhere.
pub async fn set(
    db: &Database,
    vault: &Vault,
    project: [u8; 16],
    scope: &Scope,
    name: &str,
    value: &SecretString,
    operation: [u8; 16],
) -> Result<Changed, RpcError> {
    let found = existing(db, project, scope, name).await.map_err(db_err)?;
    let id = match found {
        Some((id, _)) => id,
        None => crate::ipc::secret::uuid_v7_bytes()
            .map_err(|e| RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({})))?,
    };
    let version = vault
        .put(id, &vault_scope(&project, scope), value, operation)
        .map_err(vault_err)?;
    let (kind, sname, nm) = (scope.kind(), scope.name().to_owned(), name.to_owned());
    db.write(move |tx| {
        let now = crate::approvals::now();
        tx.execute(
            "INSERT INTO secret_refs (id, project_id, scope_kind, scope_name, name, current_version, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
             ON CONFLICT (project_id, scope_kind, scope_name, name) DO UPDATE SET
               current_version = excluded.current_version, updated_at = excluded.updated_at, deleted_at = NULL",
            rusqlite::params![id.as_slice(), project.as_slice(), kind, sname, nm, version, now],
        )?;
        Ok(())
    })
    .await
    .map_err(db_err)?;
    Ok(Changed {
        version: Some(version),
        existed: found.is_some_and(|(_, live)| live),
    })
}

/// `secret.delete` (E27-02): removes every version of `name` in `scope` from the vault and
/// marks its metadata deleted (kept for history).
pub async fn delete(
    db: &Database,
    vault: &Vault,
    project: [u8; 16],
    scope: &Scope,
    name: &str,
) -> Result<Changed, RpcError> {
    let Some((id, live)) = existing(db, project, scope, name).await.map_err(db_err)? else {
        return Ok(Changed {
            version: None,
            existed: false,
        });
    };
    vault.delete(id).map_err(vault_err)?;
    db.write(move |tx| {
        tx.execute(
            "UPDATE secret_refs SET deleted_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
            rusqlite::params![crate::approvals::now(), id.as_slice()],
        )?;
        Ok(())
    })
    .await
    .map_err(db_err)?;
    Ok(Changed {
        version: None,
        existed: live,
    })
}

/// One secret a stage declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    pub name: String,
    /// `as: "file"`; otherwise an environment variable.
    pub as_file: bool,
}

/// A secret or variable name (Config Spec §2: `^[A-Z_][A-Z0-9_]{0,127}$`).
pub fn valid_name(name: &str) -> bool {
    let b = name.as_bytes();
    !b.is_empty()
        && b.len() <= 128
        && (b[0].is_ascii_uppercase() || b[0] == b'_')
        && b.iter()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == b'_')
}

/// A stage's `secrets` list: names, or `{name, as}` objects. Invalid entries (which the schema
/// already refuses) are left out.
pub fn declared(stage_secrets: &Value) -> Vec<Declared> {
    let mut out: Vec<Declared> = Vec::new();
    for s in stage_secrets.as_array().into_iter().flatten() {
        let (name, as_file) = match s {
            Value::String(n) => (n.as_str(), false),
            Value::Object(o) => (
                o.get("name").and_then(Value::as_str).unwrap_or(""),
                o.get("as").and_then(Value::as_str) == Some("file"),
            ),
            _ => continue,
        };
        if valid_name(name) && !out.iter().any(|d| d.name == name) {
            out.push(Declared {
                name: name.to_owned(),
                as_file,
            });
        }
    }
    out
}

/// A secret released to one job.
#[derive(Debug, Clone)]
pub struct Released {
    pub name: String,
    pub version: u32,
    pub value: SecretString,
    pub as_file: bool,
}

fn missing(names: &[String]) -> RpcError {
    RpcError::veltrix(
        "VAULT_SECRET_MISSING",
        if names.len() == 1 {
            format!(
                "the secret {} has no value in the vault: set it, then run again",
                names[0]
            )
        } else {
            format!(
                "the secrets {} have no value in the vault: set them, then run again",
                names.join(", ")
            )
        },
        json!({ "secrets": names }),
    )
}

/// The `declared` secrets of `project` in `scope`, read from the vault after each is
/// registered with `protect` (masking, §12.2). Any that can't be read fails the whole call
/// with `VAULT_SECRET_MISSING` before a value is returned.
pub async fn release(
    db: &Database,
    vault: &Vault,
    project: &[u8; 16],
    scope: &Scope,
    declared: &[Declared],
    protect: &(dyn Fn(&str, &SecretString) -> bool + Send + Sync),
) -> Result<Vec<Released>, RpcError> {
    let (project_id, kind, scope_name) = (*project, scope.kind(), scope.name().to_owned());
    let refs: Vec<(String, [u8; 16], u32)> = db
        .read(move |c| {
            let mut stmt = c.prepare(
                "SELECT name, id, current_version FROM secret_refs
                 WHERE project_id = ?1 AND scope_kind = ?2 AND scope_name = ?3
                   AND deleted_at IS NULL",
            )?;
            let rows = stmt.query_map(
                rusqlite::params![project_id.as_slice(), kind, scope_name],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Vec<u8>>(1)?,
                        r.get::<_, u32>(2)?,
                    ))
                },
            )?;
            let mut out = Vec::new();
            for row in rows {
                let (name, id, version) = row?;
                if let Ok(id) = <[u8; 16]>::try_from(id) {
                    out.push((name, id, version));
                }
            }
            Ok(out)
        })
        .await
        .map_err(|e| RpcError::veltrix(e.code(), e.to_string(), json!({})))?;
    let vault_scope = vault_scope(project, scope);
    let mut read = Vec::new();
    let mut absent = Vec::new();
    for d in declared {
        let Some((_, id, current)) = refs.iter().find(|(n, _, _)| *n == d.name) else {
            absent.push(d.name.clone());
            continue;
        };
        match vault.get(*id, &vault_scope) {
            Ok(Some((version, value))) if version == *current => read.push(Released {
                name: d.name.clone(),
                version,
                value,
                as_file: d.as_file,
            }),
            Ok(_) => absent.push(d.name.clone()),
            Err(e) => {
                return Err(RpcError::veltrix(
                    e.code(),
                    format!("{} couldn't be read from the vault: {e}", d.name),
                    json!({ "secret": d.name }),
                ));
            }
        }
    }
    if !absent.is_empty() {
        drop(read);
        return Err(missing(&absent));
    }
    for r in &read {
        protect(&r.name, &r.value);
    }
    Ok(read)
}

/// An `image_build` stage's `build_secrets`, released from the pipeline scope, as BuildKit
/// secret mounts (E08-05): the value goes only into the build CLI's own environment, and the
/// version into `VELTRIX_SECRET_VERSIONS` so a rotation rebuilds.
pub fn build_secrets(released: Vec<Released>) -> Vec<crate::runtime::build::BuildSecret> {
    released
        .into_iter()
        .map(|r| crate::runtime::build::BuildSecret {
            name: r.name,
            version: r.version.to_string(),
            value: r.value,
        })
        .collect()
}

#[cfg(test)]
mod tests;
