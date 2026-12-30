//! Server keys (PRD §18.4; Engine Spec §10.3; E25-03, owner decisions 2026-12-23).
//!
//! - **One key per server**, for the user VELTRIX logs in as (`servers.admin_user`; the
//!   dedicated deploy user comes later through a change plan, E26). Generated keys are Ed25519.
//!   Imported keys must be Ed25519, ECDSA P-256 or RSA of at least 3072 bits ([`check`]):
//!   servers accept 2048-bit RSA, so the engine enforces the floor itself (§10.3).
//! - **Storage.** The private key, in OpenSSH format, is a vault secret (scope
//!   `server-key`); `credentials` keeps only its public key and fingerprint, and
//!   `servers.admin_credential_id` points at it. A replaced key's credential is revoked.
//!   Every decryption is audited (`secret.access`, with the purpose; never the value).
//! - **Importing** reaches the engine only from the desktop core, which reads the file the
//!   user picked in the system Open dialog: the page never holds the private key. An encrypted
//!   key needs its passphrase, which is used once and never stored.
//! - **Installing** uses a one-time password (never stored, logged or audited) over a
//!   connection whose host key is pinned: the public key is appended to
//!   `~/.ssh/authorized_keys` if it isn't there yet, with `umask 077`; then VELTRIX
//!   reconnects with the key and runs `true` to prove it works.

use std::sync::Arc;
#[cfg(test)]
use std::time::Duration;

use russh::keys::{Algorithm, EcdsaCurve, HashAlg, PrivateKey};
use secrecy::{ExposeSecret, SecretString};
use serde_json::{Value, json};

use crate::audit::{self, AuditEvent};
use crate::db::Database;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::uuid_string;
use crate::vault::Vault;

/// The vault scope of server keys.
pub const SCOPE: &str = "server-key";
/// The longest key file the core passes on.
pub const MAX_KEY_FILE: usize = 64 * 1024;
/// The smallest RSA key accepted (§10.3).
pub const RSA_MIN_BITS: usize = 3072;

/// Appends the public key on stdin to `~/.ssh/authorized_keys` unless it's there already;
/// prints `added` or `present`. A fixed script: nothing from a user is put into it.
pub const INSTALL_SCRIPT: &str = "umask 077 && mkdir -p \"$HOME/.ssh\" && k=$(cat) && \
    touch \"$HOME/.ssh/authorized_keys\" && \
    if grep -qxF -- \"$k\" \"$HOME/.ssh/authorized_keys\"; then echo present; \
    else printf '%s\\n' \"$k\" >> \"$HOME/.ssh/authorized_keys\" && echo added; fi";

fn db_error(e: crate::db::DbError) -> RpcError {
    RpcError::veltrix(e.code(), e.to_string(), json!({}))
}

fn key_error(message: impl Into<String>) -> RpcError {
    RpcError::veltrix("SSH_KEY_REFUSED", message, json!({}))
}

/// Whether `key` is allowed (§10.3): Ed25519, ECDSA P-256, or RSA of at least 3072 bits.
pub fn check(key: &PrivateKey) -> Result<(), RpcError> {
    match key.algorithm() {
        Algorithm::Ed25519 => Ok(()),
        Algorithm::Ecdsa {
            curve: EcdsaCurve::NistP256,
        } => Ok(()),
        Algorithm::Ecdsa { curve } => Err(key_error(format!(
            "ECDSA keys must use the P-256 curve; this one uses {curve}. Use an Ed25519 key instead."
        ))),
        Algorithm::Rsa { .. } => {
            let bits = key
                .public_key()
                .key_data()
                .rsa()
                .map_or(0, |k| k.key_size() as usize);
            if bits >= RSA_MIN_BITS {
                Ok(())
            } else {
                Err(key_error(format!(
                    "RSA keys must be at least {RSA_MIN_BITS} bits; this one has {bits}. Use an Ed25519 key, or a longer RSA key."
                )))
            }
        }
        other => Err(key_error(format!(
            "{} keys aren't accepted; use an Ed25519 key.",
            other.as_str()
        ))),
    }
}

/// Reads a private key file's `text`, decrypting it with `passphrase` if it's encrypted, and
/// [`check`]s it.
pub fn parse(text: &str, passphrase: Option<&SecretString>) -> Result<PrivateKey, RpcError> {
    if text.len() > MAX_KEY_FILE {
        return Err(key_error("that file is too large to be a private key"));
    }
    let key = russh::keys::decode_secret_key(text, passphrase.map(|p| p.expose_secret())).map_err(
        |e| match e {
            russh::keys::Error::KeyIsEncrypted => RpcError::veltrix(
                "SSH_KEY_PASSPHRASE",
                "the key is protected by a passphrase; enter it to import the key",
                json!({ "passphrase_needed": true }),
            ),
            _ if passphrase.is_some() => RpcError::veltrix(
                "SSH_KEY_PASSPHRASE",
                "the passphrase is wrong, or the file isn't a private key",
                json!({ "passphrase_needed": true }),
            ),
            e => key_error(format!(
                "that file isn't a private key VELTRIX can read ({e})"
            )),
        },
    )?;
    check(&key)?;
    Ok(key)
}

/// A new Ed25519 key.
pub fn generate() -> Result<PrivateKey, RpcError> {
    let mut seed = zeroize::Zeroizing::new([0u8; 32]);
    crate::ipc::secret::os_random(seed.as_mut())
        .map_err(|e| key_error(format!("no OS randomness: {e}")))?;
    let pair = russh::keys::ssh_key::private::Ed25519Keypair::from_seed(&seed);
    Ok(PrivateKey::from(pair))
}

/// A server's key as recorded (no secret).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub credential: [u8; 16],
    pub vault_id: [u8; 16],
    pub public_key: String,
    pub fingerprint: String,
    pub key_type: String,
}

impl Stored {
    pub fn json(&self) -> Value {
        json!({
            "credential_id": uuid_string(&self.credential),
            "public_key": self.public_key,
            "fingerprint": self.fingerprint,
            "key_type": self.key_type,
        })
    }
}

/// The human key type of `key` ("Ed25519", "ECDSA P-256", "RSA 3072").
pub fn key_type(key: &PrivateKey) -> String {
    crate::ssh::ServerKey::of(key.public_key()).key_type
}

/// Which of a server's keys: the admin user's (change plans) or the deploy user's (E26-03,
/// owner decision 2026-12-27: separate keys, so either can be replaced alone and deployments
/// never hold the admin user's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Admin,
    Deploy,
}

impl Role {
    fn column(self) -> &'static str {
        match self {
            Role::Admin => "admin_credential_id",
            Role::Deploy => "deploy_credential_id",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Role::Admin => "key",
            Role::Deploy => "deploy key",
        }
    }
}

/// `server`'s current key, if it has one.
pub async fn current(db: &Database, server: [u8; 16]) -> Result<Option<Stored>, RpcError> {
    current_for(db, server, Role::Admin).await
}

/// `server`'s current key for `role`, if it has one.
pub async fn current_for(
    db: &Database,
    server: [u8; 16],
    role: Role,
) -> Result<Option<Stored>, RpcError> {
    db.read(move |c| {
        use rusqlite::OptionalExtension;
        c.query_row(
            &format!(
                "SELECT c.id, c.vault_id, c.public_part, c.fingerprint FROM servers s
                   JOIN credentials c ON c.id = s.{}
                  WHERE s.id = ?1 AND c.revoked_at IS NULL",
                role.column()
            ),
            [server.as_slice()],
            |r| {
                let (id, vault): (Vec<u8>, Vec<u8>) = (r.get(0)?, r.get(1)?);
                let public: String = r.get::<_, Option<String>>(2)?.unwrap_or_default();
                let key_type = russh::keys::PublicKey::from_openssh(&public)
                    .map(|k| crate::ssh::ServerKey::of(&k).key_type)
                    .unwrap_or_default();
                Ok(Stored {
                    credential: id.try_into().unwrap_or([0; 16]),
                    vault_id: vault.try_into().unwrap_or([0; 16]),
                    key_type,
                    public_key: public,
                    fingerprint: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                })
            },
        )
        .optional()
    })
    .await
    .map_err(db_error)
}

/// Stores `key` as `server`'s key (revoking the one it replaces); audited as `action` with
/// `source`. Refused (`SERVER_KEY_EXISTS`) when the server has a key and `replace` isn't set.
#[allow(clippy::too_many_arguments)]
pub async fn store(
    db: &Database,
    vault: &Vault,
    server: &crate::hostkeys::Server,
    key: &PrivateKey,
    action: &'static str,
    replace: bool,
    operation: [u8; 16],
) -> Result<Stored, RpcError> {
    store_for(
        db,
        vault,
        server,
        key,
        action,
        replace,
        operation,
        Role::Admin,
    )
    .await
}

/// [`store`] for `role`'s key.
#[allow(clippy::too_many_arguments)]
pub async fn store_for(
    db: &Database,
    vault: &Vault,
    server: &crate::hostkeys::Server,
    key: &PrivateKey,
    action: &'static str,
    replace: bool,
    operation: [u8; 16],
    role: Role,
) -> Result<Stored, RpcError> {
    if !replace && current_for(db, server.id, role).await?.is_some() {
        return Err(RpcError::veltrix(
            "SERVER_KEY_EXISTS",
            format!("{} already has a key; replace it explicitly", server.label),
            json!({}),
        ));
    }
    let private = key
        .to_openssh(russh::keys::ssh_key::LineEnding::LF)
        .map_err(|e| key_error(e.to_string()))?;
    let public = key
        .public_key()
        .to_openssh()
        .map_err(|e| key_error(e.to_string()))?;
    let fingerprint = key.public_key().fingerprint(HashAlg::Sha256).to_string();
    let kind = key_type(key);
    let vault_id = crate::ipc::secret::uuid_v7_bytes()
        .map_err(|e| RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({})))?;
    let credential = crate::ipc::secret::uuid_v7_bytes()
        .map_err(|e| RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({})))?;
    vault
        .put(
            vault_id,
            SCOPE,
            &SecretString::from(private.to_string()),
            operation,
        )
        .map_err(|e| RpcError::veltrix(e.code(), e.to_string(), json!({})))?;
    let (sid, label) = (
        server.id,
        format!("{} {} · {kind}", server.label, role.label()),
    );
    let column = role.column();
    let (public2, fp2, kind2) = (public.clone(), fingerprint.clone(), kind.clone());
    db.write(move |tx| {
        let now = crate::approvals::now();
        tx.execute(
            &format!(
                "UPDATE credentials SET revoked_at = ?1 WHERE revoked_at IS NULL
                   AND id = (SELECT {column} FROM servers WHERE id = ?2)"
            ),
            rusqlite::params![now, sid.as_slice()],
        )?;
        tx.execute(
            "INSERT INTO credentials (id, kind, label, public_part, fingerprint, vault_id, created_at)
             VALUES (?1, 'ssh_key', ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![credential.as_slice(), label, public2, fp2, vault_id.as_slice(), now],
        )?;
        tx.execute(
            &format!("UPDATE servers SET {column} = ?1 WHERE id = ?2"),
            rusqlite::params![credential.as_slice(), sid.as_slice()],
        )?;
        let mut event = AuditEvent::new(
            action,
            json!({ "fingerprint": fp2, "key_type": kind2, "replaced": replace }),
        );
        event.subject_type = Some("server".into());
        event.subject_id = Some(sid);
        audit::record(tx, &event).map(drop)
    })
    .await
    .map_err(db_error)?;
    Ok(Stored {
        credential,
        vault_id,
        public_key: public,
        fingerprint,
        key_type: kind,
    })
}

/// `server`'s private key from the vault, for `purpose`; the decryption is audited.
pub async fn load(
    db: &Database,
    vault: &Vault,
    server: [u8; 16],
    purpose: &str,
) -> Result<Arc<PrivateKey>, RpcError> {
    load_for(db, vault, server, purpose, Role::Admin).await
}

/// [`load`] for `role`'s key.
pub async fn load_for(
    db: &Database,
    vault: &Vault,
    server: [u8; 16],
    purpose: &str,
    role: Role,
) -> Result<Arc<PrivateKey>, RpcError> {
    let stored = current_for(db, server, role).await?.ok_or_else(|| {
        RpcError::veltrix(
            "SERVER_KEY_MISSING",
            "this server has no key yet; generate or import one",
            json!({}),
        )
    })?;
    let (_, text) = vault
        .get(stored.vault_id, SCOPE)
        .map_err(|e| RpcError::veltrix(e.code(), e.to_string(), json!({})))?
        .ok_or_else(|| {
            RpcError::veltrix(
                "SERVER_KEY_MISSING",
                "the server's key isn't in the vault",
                json!({}),
            )
        })?;
    let key = PrivateKey::from_openssh(text.expose_secret())
        .map_err(|e| key_error(format!("the stored key can't be read: {e}")))?;
    let (purpose, fp) = (purpose.to_owned(), stored.fingerprint.clone());
    db.write(move |tx| {
        let mut event = AuditEvent::new(
            "secret.access",
            json!({ "secret": format!("server {}", role.label()), "fingerprint": fp, "purpose": purpose }),
        );
        event.subject_type = Some("server".into());
        event.subject_id = Some(server);
        audit::record(tx, &event).map(drop)
    })
    .await
    .map_err(db_error)?;
    Ok(Arc::new(key))
}

/// Installs `server`'s key for its login user with a one-time `password` (see the module
/// docs), then proves the key works; audited without the password. `{installed,
/// already_present, verified, user}`.
pub async fn install(
    db: &Database,
    vault: &Vault,
    server: &crate::hostkeys::Server,
    password: SecretString,
) -> Result<Value, RpcError> {
    use crate::ssh::{Auth, connect, connect_with};
    let target = server.login().ok_or_else(|| {
        RpcError::veltrix(
            "SERVER_NO_LOGIN_USER",
            "the server has no user to log in as; set one first",
            json!({}),
        )
    })?;
    let stored = current(db, server.id).await?.ok_or_else(|| {
        RpcError::veltrix(
            "SERVER_KEY_MISSING",
            "this server has no key yet; generate or import one",
            json!({}),
        )
    })?;
    // The host key must be pinned before a password is sent (§10.3).
    let pinned = crate::hostkeys::pinned(db, server.id).await?;
    let c = connect_with(&target, &pinned, Auth::Password(password)).await?;
    let out = c
        .exec(
            &["sh", "-c", INSTALL_SCRIPT],
            Some(format!("{}\n", stored.public_key).as_bytes()),
        )
        .await;
    c.close().await;
    let out = out?;
    if out.status != Some(0) {
        return Err(RpcError::veltrix(
            "SSH_PERMISSION_DENIED",
            format!(
                "the key couldn't be added to {}'s authorized keys (exit {})",
                target.user,
                out.status.map_or("none".to_owned(), |s| s.to_string())
            ),
            json!({}),
        ));
    }
    let already = String::from_utf8_lossy(&out.stdout).trim() == "present";
    // Proven with the key itself.
    let key = load(db, vault, server.id, "verify the installed key").await?;
    let c = connect(&target, &pinned, key).await?;
    let verified = c.exec(&["true"], None).await.map(|o| o.status == Some(0));
    c.close().await;
    let verified = verified?;
    let (sid, user, fp) = (server.id, target.user.clone(), stored.fingerprint.clone());
    db.write(move |tx| {
        let mut event = AuditEvent::new(
            "server.key.install",
            json!({ "user": user, "fingerprint": fp, "already_present": already, "verified": verified }),
        );
        event.subject_type = Some("server".into());
        event.subject_id = Some(sid);
        audit::record(tx, &event).map(drop)
    })
    .await
    .map_err(db_error)?;
    Ok(
        json!({ "installed": true, "already_present": already, "verified": verified, "user": target.user }),
    )
}

#[cfg(test)]
mod tests;
