//! Servers (UX S-18, S-19, flow F-6; E25-06, owner decisions 2026-12-23).
//!
//! - **Adding** records a label, host, port, login user and an optional expected host-key
//!   fingerprint (SR-08). The label is what `.veltrix/environments` files name as their
//!   `target` (Config Spec identifier: `^[a-z][a-z0-9-]{0,62}$`, unique, `local` reserved); the
//!   host stays on this computer. Hosts are names or IP addresses, never URLs or `user@host`.
//! - **Listing** shows what's known: OS and architecture from the last check, whether a host
//!   key is trusted and a key is stored. Environments, inspection and locks join with their
//!   stories.
//! - **Checking** logs in with the server's key over its pinned host key and runs the
//!   `inspect.os_release` and `inspect.arch` actions; the OS, version and architecture are
//!   recorded on the server. Inspection (E26) takes over from there.
//! - **Removing** keeps the server for history (`removed_at`) and frees its label; refused
//!   while a project's target points at it (`SERVER_IN_USE`).

use serde_json::{Map, Value, json};

use crate::audit::{self, AuditEvent};
use crate::db::Database;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::uuid_string;

fn db_error(e: crate::db::DbError) -> RpcError {
    RpcError::veltrix(e.code(), e.to_string(), json!({}))
}

fn invalid(field: &str, why: &str) -> RpcError {
    RpcError::invalid_params(why, &[(format!("/input/{field}"), why.to_owned())])
}

/// Whether `label` can name a server (and so an environment's target).
pub fn label_ok(label: &str) -> bool {
    let b = label.as_bytes();
    !b.is_empty()
        && b.len() <= 63
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
        && label != "local"
}

/// Whether `host` is a host name or an IP address (no scheme, user, port or path).
pub fn host_ok(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 {
        return false;
    }
    if host.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }
    host.split('.').all(|part| {
        let b = part.as_bytes();
        !b.is_empty()
            && b.len() <= 63
            && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'-')
            && b[0] != b'-'
            && b[b.len() - 1] != b'-'
    })
}

/// Whether `user` is a Unix user name.
pub fn user_ok(user: &str) -> bool {
    let b = user.as_bytes();
    !b.is_empty()
        && b.len() <= 32
        && (b[0].is_ascii_lowercase() || b[0] == b'_')
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_-".contains(c))
}

/// `server.add {label, host, port?, login_user, expected_fingerprint?}`.
pub async fn add(db: &Database, input: &Map<String, Value>) -> Result<Value, RpcError> {
    let text = |k: &str| {
        input
            .get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_owned()
    };
    let (label, host, user) = (text("label"), text("host"), text("login_user"));
    if !label_ok(&label) {
        return Err(invalid(
            "label",
            "the label must be lower-case letters, digits and hyphens, starting with a letter (and not \"local\")",
        ));
    }
    if !host_ok(&host) {
        return Err(invalid(
            "host",
            "the host must be a host name or an IP address, without https:// or user@",
        ));
    }
    if !user_ok(&user) {
        return Err(invalid(
            "login_user",
            "the user must be a Unix user name such as root or ubuntu",
        ));
    }
    let port = input.get("port").and_then(Value::as_i64).unwrap_or(22);
    if !(1..=65535).contains(&port) {
        return Err(invalid("port", "the port must be from 1 to 65535"));
    }
    let expected = input
        .get("expected_fingerprint")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if let Some(f) = &expected {
        let body = f.strip_prefix("SHA256:").unwrap_or(f).trim_end_matches('=');
        let ok = body.len() == 43
            && body
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/');
        if !ok {
            return Err(invalid(
                "expected_fingerprint",
                "the fingerprint must be a SHA-256 fingerprint such as SHA256:abc…, as your hosting provider shows it",
            ));
        }
    }
    let id = crate::ipc::secret::uuid_v7_bytes()
        .map_err(|e| RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({})))?;
    let (l, h, u, e) = (label.clone(), host.clone(), user.clone(), expected.clone());
    let added = db
        .write(move |tx| {
            let taken: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM servers WHERE label = ?1)",
                [&l],
                |r| r.get(0),
            )?;
            if taken {
                return Ok(false);
            }
            tx.execute(
                "INSERT INTO servers (id, label, host, port, admin_user, expected_fingerprint, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![id.as_slice(), l, h, port, u, e, crate::approvals::now()],
            )?;
            let mut event = AuditEvent::new(
                "server.add",
                json!({ "label": l, "port": port, "login_user": u, "expected_fingerprint": e.is_some() }),
            );
            event.subject_type = Some("server".into());
            event.subject_id = Some(id);
            audit::record(tx, &event)?;
            Ok(true)
        })
        .await
        .map_err(db_error)?;
    if !added {
        return Err(RpcError::veltrix(
            "SERVER_LABEL_TAKEN",
            format!("another server is already called {label}"),
            json!({ "label": label }),
        ));
    }
    one(db, id).await
}

/// One server as `server.list` shows it.
async fn row(db: &Database, id: [u8; 16]) -> Result<Option<Value>, RpcError> {
    Ok(list_where(db, Some(id)).await?.into_iter().next())
}

/// The server `id` as listed, or `SERVER_NOT_FOUND`.
pub async fn one(db: &Database, id: [u8; 16]) -> Result<Value, RpcError> {
    row(db, id).await?.ok_or_else(|| {
        RpcError::veltrix(
            "SERVER_NOT_FOUND",
            "that server doesn't exist or was removed",
            json!({ "server_id": uuid_string(&id) }),
        )
    })
}

async fn list_where(db: &Database, only: Option<[u8; 16]>) -> Result<Vec<Value>, RpcError> {
    db.read(move |c| {
        let mut st = c.prepare(
            "SELECT s.id, s.label, s.host, s.port, s.admin_user, s.expected_fingerprint,
                    s.os_id, s.os_version, s.arch, s.created_at,
                    k.fingerprint_sha256, k.key_type, k.trusted_at,
                    cr.fingerprint, cr.public_part
               FROM servers s
               LEFT JOIN server_host_keys k ON k.server_id = s.id AND k.superseded_at IS NULL
               LEFT JOIN credentials cr ON cr.id = s.admin_credential_id AND cr.revoked_at IS NULL
              WHERE s.removed_at IS NULL AND (?1 IS NULL OR s.id = ?1)
              ORDER BY s.label",
        )?;
        let only = only.map(|i| i.to_vec());
        let rows = st
            .query_map([only], |r| {
                let id: Vec<u8> = r.get(0)?;
                let host_key: Option<String> = r.get(10)?;
                let key: Option<String> = r.get(13)?;
                let public: Option<String> = r.get(14)?;
                Ok(json!({
                    "server_id": uuid_string(&<[u8; 16]>::try_from(id).unwrap_or([0; 16])),
                    "label": r.get::<_, String>(1)?,
                    "host": r.get::<_, String>(2)?,
                    "port": r.get::<_, i64>(3)?,
                    "login_user": r.get::<_, Option<String>>(4)?,
                    "expected_fingerprint": r.get::<_, Option<String>>(5)?,
                    "os_id": r.get::<_, Option<String>>(6)?,
                    "os_version": r.get::<_, Option<String>>(7)?,
                    "arch": r.get::<_, Option<String>>(8)?,
                    "created_at": r.get::<_, String>(9)?,
                    "host_key": host_key.map(|f| json!({ "fingerprint": f, "key_type": r.get::<_, String>(11).unwrap_or_default(), "trusted_at": r.get::<_, String>(12).unwrap_or_default() })),
                    "key": key.map(|f| {
                        let key_type = public
                            .as_deref()
                            .and_then(|p| russh::keys::PublicKey::from_openssh(p).ok())
                            .map(|k| crate::ssh::ServerKey::of(&k).key_type)
                            .unwrap_or_default();
                        json!({ "fingerprint": f, "key_type": key_type, "public_key": public })
                    }),
                }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    })
    .await
    .map_err(db_error)
}

/// `server.list`: the servers not removed, by label.
pub async fn list(db: &Database) -> Result<Value, RpcError> {
    Ok(json!({ "servers": list_where(db, None).await? }))
}

/// Reads `ID` and `VERSION_ID` from `/etc/os-release` text.
pub fn os_release(text: &str) -> (Option<String>, Option<String>, Option<String>) {
    let mut id = None;
    let mut version = None;
    let mut pretty = None;
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let v = v.trim().trim_matches('"').trim_matches('\'').to_owned();
        match k.trim() {
            "ID" => id = Some(v),
            "VERSION_ID" => version = Some(v),
            "PRETTY_NAME" => pretty = Some(v),
            _ => {}
        }
    }
    (id, version, pretty)
}

/// `uname -m` as the servers table records it (`x86_64` or `arm64`); `None` for others.
pub fn arch(uname: &str) -> Option<&'static str> {
    match uname.trim() {
        "x86_64" | "amd64" => Some("x86_64"),
        "aarch64" | "arm64" => Some("arm64"),
        _ => None,
    }
}

/// `server.check {server_id}`: logs in with the server's key and records its OS and
/// architecture.
pub async fn check(
    db: &Database,
    vault: &crate::vault::Vault,
    id: [u8; 16],
) -> Result<Value, RpcError> {
    use crate::remote::{Context, run};
    let server = crate::hostkeys::server(db, id).await?;
    let target = server.login().ok_or_else(|| {
        RpcError::veltrix(
            "SERVER_NO_LOGIN_USER",
            "the server has no user to log in as; set one first",
            json!({}),
        )
    })?;
    let pinned = crate::hostkeys::pinned(db, id).await?;
    let key = crate::serverkeys::load(db, vault, id, "check the connection").await?;
    let conn = crate::ssh::connect(&target, &pinned, key).await?;
    let mut ctx = Context::new(Vec::new());
    let os = run(
        &conn,
        &mut ctx,
        "inspect.os_release",
        &Map::new(),
        false,
        None,
    )
    .await;
    let machine = run(&conn, &mut ctx, "inspect.arch", &Map::new(), false, None).await;
    let negotiated = conn.negotiated.clone();
    conn.close().await;
    let (os_id, version, pretty) = os_release(&String::from_utf8_lossy(&os?.stdout));
    let uname = String::from_utf8_lossy(&machine?.stdout).trim().to_owned();
    let arch = arch(&uname);
    let (o, v) = (os_id.clone(), version.clone());
    db.write(move |tx| {
        tx.execute(
            "UPDATE servers SET os_id = ?1, os_version = ?2, arch = ?3 WHERE id = ?4",
            rusqlite::params![o, v, arch, id.as_slice()],
        )?;
        let mut event = AuditEvent::new(
            "server.check",
            json!({ "os_id": o, "os_version": v, "arch": arch }),
        );
        event.subject_type = Some("server".into());
        event.subject_id = Some(id);
        audit::record(tx, &event).map(drop)
    })
    .await
    .map_err(db_error)?;
    Ok(json!({
        "os_id": os_id,
        "os_version": version,
        "os_name": pretty,
        "arch": arch,
        "machine": uname,
        "kex": negotiated.kex,
        "server": one(db, id).await?,
    }))
}

/// `server.remove {server_id}`: kept for history, its label freed; refused while a project's
/// target points at it.
pub async fn remove(db: &Database, id: [u8; 16]) -> Result<Value, RpcError> {
    let server = crate::hostkeys::server(db, id).await?;
    let in_use: Vec<String> = db
        .read(move |c| {
            let mut st = c.prepare(
                "SELECT p.name || ' (' || t.target_name || ')' FROM deploy_targets t
                   JOIN projects p ON p.id = t.project_id WHERE t.server_id = ?1 ORDER BY p.name",
            )?;
            let rows = st
                .query_map([id.as_slice()], |r| r.get(0))?
                .filter_map(Result::ok)
                .collect();
            Ok(rows)
        })
        .await
        .map_err(db_error)?;
    if !in_use.is_empty() {
        return Err(RpcError::veltrix(
            "SERVER_IN_USE",
            format!(
                "{} is the target of {}; change those first",
                server.label,
                in_use.join(", ")
            ),
            json!({ "used_by": in_use }),
        ));
    }
    let label = server.label.clone();
    db.write(move |tx| {
        let now = crate::approvals::now();
        // The label is freed for a new server; the history keeps the old one in the audit log.
        let freed = format!("{label}~{}", &uuid_string(&id)[24..]);
        tx.execute(
            "UPDATE servers SET removed_at = ?1, label = ?2 WHERE id = ?3",
            rusqlite::params![now, freed, id.as_slice()],
        )?;
        let mut event = AuditEvent::new("server.remove", json!({ "label": label }));
        event.subject_type = Some("server".into());
        event.subject_id = Some(id);
        audit::record(tx, &event).map(drop)
    })
    .await
    .map_err(db_error)?;
    Ok(json!({ "removed": true }))
}

#[cfg(test)]
mod tests;
