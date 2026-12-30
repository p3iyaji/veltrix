//! Pinned SSH host keys (Engine Spec §10.3 "Host-key pinning"; SR-08; E25-02, owner decisions
//! 2026-12-23).
//!
//! - A server has at most one current key (`server_host_keys`, `superseded_at` NULL). Trusting
//!   a new key supersedes the current one in the same transaction; old keys stay as history
//!   (the table refuses deletes and changes to a key's identity).
//! - [`check`] compares what a server presents ([`crate::ssh::probe`]) with its pinned key and
//!   any expected fingerprint pasted when it was added (SR-08): pinned and matching; unknown;
//!   changed; or, with nothing pinned, the expected fingerprint matching (pinned without a
//!   prompt) or not (refused, `SSH_HOSTKEY_MISMATCH`).
//! - [`shared_with`] lists the other servers whose current key is the same: cloned VM images
//!   share keys, and such servers could impersonate each other (S3).

use serde_json::{Value, json};

use crate::audit::{self, AuditEvent};
use crate::db::Database;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::uuid_string;
use crate::ssh::{HostKeys, Probe, Target};

fn db_error(e: crate::db::DbError) -> RpcError {
    RpcError::veltrix(e.code(), e.to_string(), json!({}))
}

/// What the engine knows about a server for SSH.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub id: [u8; 16],
    pub label: String,
    pub host: String,
    pub port: u16,
    pub deploy_user: String,
    /// The user VELTRIX logs in as until the deploy user exists (E25-03).
    pub admin_user: Option<String>,
    pub expected_fingerprint: Option<String>,
}

impl Server {
    /// Where to connect as the login (admin) user; `None` when none was given.
    pub fn login(&self) -> Option<Target> {
        self.admin_user.as_ref().map(|u| Target {
            host: self.host.clone(),
            port: self.port,
            user: u.clone(),
        })
    }

    /// Where to connect as the deploy user.
    pub fn target(&self) -> Target {
        Target {
            host: self.host.clone(),
            port: self.port,
            user: self.deploy_user.clone(),
        }
    }
}

/// The server `id`, unless it was removed; `SERVER_NOT_FOUND` otherwise.
pub async fn server(db: &Database, id: [u8; 16]) -> Result<Server, RpcError> {
    let row = db
        .read(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row(
                "SELECT label, host, port, deploy_user, expected_fingerprint, admin_user FROM servers
                  WHERE id = ?1 AND removed_at IS NULL",
                [id.as_slice()],
                |r| {
                    Ok(Server {
                        id,
                        label: r.get(0)?,
                        host: r.get(1)?,
                        port: u16::try_from(r.get::<_, i64>(2)?).unwrap_or(22),
                        deploy_user: r.get(3)?,
                        expected_fingerprint: r.get(4)?,
                        admin_user: r.get(5)?,
                    })
                },
            )
            .optional()
        })
        .await
        .map_err(db_error)?;
    row.ok_or_else(|| {
        RpcError::veltrix(
            "SERVER_NOT_FOUND",
            "that server doesn't exist or was removed",
            json!({ "server_id": uuid_string(&id) }),
        )
    })
}

/// A pinned key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pinned {
    pub id: [u8; 16],
    pub key_type: String,
    pub fingerprint: String,
    pub public_key: String,
    pub trusted_at: String,
    pub superseded_at: Option<String>,
}

impl Pinned {
    pub fn json(&self) -> Value {
        json!({
            "fingerprint": self.fingerprint,
            "key_type": self.key_type,
            "trusted_at": self.trusted_at,
            "superseded_at": self.superseded_at,
            "current": self.superseded_at.is_none(),
        })
    }
}

/// `server`'s keys, newest first (the current one, then history).
pub async fn history(db: &Database, server: [u8; 16]) -> Result<Vec<Pinned>, RpcError> {
    db.read(move |c| {
        let mut st = c.prepare(
            "SELECT id, key_type, fingerprint_sha256, public_key, trusted_at, superseded_at
               FROM server_host_keys WHERE server_id = ?1
              ORDER BY trusted_at DESC, rowid DESC",
        )?;
        let rows = st
            .query_map([server.as_slice()], |r| {
                let id: Vec<u8> = r.get(0)?;
                Ok(Pinned {
                    id: id.try_into().unwrap_or([0; 16]),
                    key_type: r.get(1)?,
                    fingerprint: r.get(2)?,
                    public_key: r.get(3)?,
                    trusted_at: r.get(4)?,
                    superseded_at: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    })
    .await
    .map_err(db_error)
}

/// `server`'s current key, if one is pinned.
pub async fn current(db: &Database, server: [u8; 16]) -> Result<Option<Pinned>, RpcError> {
    Ok(history(db, server)
        .await?
        .into_iter()
        .find(|k| k.superseded_at.is_none()))
}

/// The fingerprints [`crate::ssh::connect`] accepts for `server`: its current key only.
pub async fn pinned(db: &Database, server: [u8; 16]) -> Result<HostKeys, RpcError> {
    Ok(HostKeys(
        current(db, server)
            .await?
            .map(|k| vec![k.fingerprint])
            .unwrap_or_default(),
    ))
}

/// The other servers (not removed) whose current key has `fingerprint`: `(id, label)`.
pub async fn shared_with(
    db: &Database,
    server: [u8; 16],
    fingerprint: &str,
) -> Result<Vec<([u8; 16], String)>, RpcError> {
    let f = fingerprint.to_owned();
    db.read(move |c| {
        let mut st = c.prepare(
            "SELECT s.id, s.label FROM server_host_keys k JOIN servers s ON s.id = k.server_id
              WHERE k.fingerprint_sha256 = ?1 AND k.superseded_at IS NULL
                AND s.removed_at IS NULL AND s.id != ?2
              ORDER BY s.label",
        )?;
        let rows = st
            .query_map(rusqlite::params![f, server.as_slice()], |r| {
                let id: Vec<u8> = r.get(0)?;
                Ok((id.try_into().unwrap_or([0; 16]), r.get(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    })
    .await
    .map_err(db_error)
}

/// How a presented key compares with what's pinned or expected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The pinned key: nothing to do.
    Pinned,
    /// Nothing pinned and nothing expected: the user decides (`server.hostkey.trust`).
    Unknown,
    /// Another key is pinned: refused when connecting; the user may re-trust.
    Changed,
    /// Nothing pinned, and the expected fingerprint matches: pinned without a prompt.
    Expected,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pinned => "pinned",
            Self::Unknown => "unknown",
            Self::Changed => "changed",
            Self::Expected => "pinned_from_expected",
        }
    }
}

/// Compares `probe` with `server`'s pinned key and expected fingerprint. An expected
/// fingerprint that doesn't match (with nothing pinned) is `SSH_HOSTKEY_MISMATCH`.
pub fn check(server: &Server, pinned: Option<&Pinned>, probe: &Probe) -> Result<State, RpcError> {
    let presented = &probe.key.fingerprint;
    if let Some(p) = pinned {
        return Ok(if &p.fingerprint == presented {
            State::Pinned
        } else {
            State::Changed
        });
    }
    match &server.expected_fingerprint {
        Some(expected) if fingerprints_equal(expected, presented) => Ok(State::Expected),
        Some(expected) => Err(RpcError::veltrix(
            "SSH_HOSTKEY_MISMATCH",
            format!(
                "the server presented {presented}, not the fingerprint {expected} given when it was added"
            ),
            json!({ "expected": expected, "presented": probe.key.json() }),
        )),
        None => Ok(State::Unknown),
    }
}

/// Whether two SHA-256 fingerprints are the same, with or without the `SHA256:` prefix and
/// base64 padding, as hosting consoles show them.
pub fn fingerprints_equal(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        s.trim()
            .strip_prefix("SHA256:")
            .unwrap_or(s.trim())
            .trim_end_matches('=')
            .to_owned()
    };
    norm(a) == norm(b)
}

/// How a key came to be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// Confirmed by the user in the native dialog.
    Confirmed,
    /// The expected fingerprint matched (SR-08).
    Expected,
}

/// Pins `probe`'s key for `server`, superseding its current key; audited
/// (`server.hostkey.trust`). Returns the new key.
pub async fn pin(
    db: &Database,
    server: [u8; 16],
    probe: &Probe,
    operation: [u8; 16],
    how: How,
) -> Result<Pinned, RpcError> {
    let id = crate::ipc::secret::uuid_v7_bytes()
        .map_err(|e| RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({})))?;
    let at = crate::approvals::now();
    let (key, at2) = (probe.clone(), at.clone());
    db.write(move |tx| {
        let previous: Option<String> = {
            use rusqlite::OptionalExtension;
            tx.query_row(
                "SELECT fingerprint_sha256 FROM server_host_keys WHERE server_id = ?1 AND superseded_at IS NULL",
                [server.as_slice()],
                |r| r.get(0),
            )
            .optional()?
        };
        tx.execute(
            "UPDATE server_host_keys SET superseded_at = ?1 WHERE server_id = ?2 AND superseded_at IS NULL",
            rusqlite::params![at2, server.as_slice()],
        )?;
        tx.execute(
            "INSERT INTO server_host_keys (id, server_id, key_type, fingerprint_sha256, public_key, trusted_at, trusted_by_operation)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![
                id.as_slice(),
                server.as_slice(),
                key.key.key_type,
                key.key.fingerprint,
                key.openssh,
                at2,
                operation.as_slice()
            ],
        )?;
        let mut event = AuditEvent::new(
            "server.hostkey.trust",
            json!({
                "fingerprint": key.key.fingerprint,
                "key_type": key.key.key_type,
                "host_key_algorithm": key.negotiated.host_key,
                "previous": previous,
                "how": match how { How::Confirmed => "confirmed", How::Expected => "expected_fingerprint" },
            }),
        );
        event.subject_type = Some("server".into());
        event.subject_id = Some(server);
        audit::record(tx, &event)?;
        Ok(())
    })
    .await
    .map_err(db_error)?;
    Ok(Pinned {
        id,
        key_type: probe.key.key_type.clone(),
        fingerprint: probe.key.fingerprint.clone(),
        public_key: probe.openssh.clone(),
        trusted_at: at,
        superseded_at: None,
    })
}

/// The native dialog's text for trusting `probe`'s key on `server`: the key type, fingerprint
/// and negotiated algorithm on separate lines (§10.3), what it replaces, and a warning for
/// servers that share it.
pub fn dialog(
    server: &Server,
    probe: &Probe,
    previous: Option<&Pinned>,
    shared: &[([u8; 16], String)],
) -> String {
    let mut lines = vec![format!(
        "Trust the host key of {} ({}:{})?",
        server.label, server.host, server.port
    )];
    lines.push(format!("Key type: {}", probe.key.key_type));
    lines.push(format!("Fingerprint: {}", probe.key.fingerprint));
    if !probe.negotiated.host_key.is_empty() {
        lines.push(format!(
            "Signature algorithm: {}",
            probe.negotiated.host_key
        ));
    }
    if let Some(p) = previous {
        lines.push(format!(
            "This REPLACES the key trusted on {} ({} {}). A changed key can mean the server was reinstalled, or that someone is intercepting the connection: check with your hosting provider before trusting it.",
            p.trusted_at, p.key_type, p.fingerprint
        ));
    } else {
        lines.push(
            "Compare the fingerprint with the one your hosting provider shows for this server."
                .into(),
        );
    }
    if !shared.is_empty() {
        let names: Vec<&str> = shared.iter().map(|(_, l)| l.as_str()).collect();
        let verb = if names.len() == 1 { "uses" } else { "use" };
        lines.push(format!(
            "Warning: {} already {verb} this key. Servers that share a host key (often cloned from one image) can impersonate each other.",
            names.join(", ")
        ));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests;
