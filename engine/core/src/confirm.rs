//! Confirmation challenges (Engine Spec §4.11; backlog E04-08).
//!
//! An operation that needs confirmation (class `high-risk`; `secret-write` for production
//! secrets, decided by the operation) runs in three steps:
//!
//! 1. Called without a token, it returns `CONFIRM_REQUIRED` with a challenge:
//!    `details = {challenge_id, summary, binds, expires_at, device_auth}` (valid
//!    [`CHALLENGE_TTL`]).
//! 2. `approval.confirm {challenge_id}` returns a single-use `confirmation_token`. For high-risk
//!    operations only the Tauri core calls it, after its native dialog (E04-09).
//! 3. The original call is repeated with `meta.confirmation_token` (owner decision,
//!    2026-11-30). It runs only if the token is unused, unexpired, and its challenge was for this
//!    method with exactly the bindings the call has now.
//!
//! **Bindings** are what the user saw and agreed to: the operation's own (a release digest, a
//! diff hash…), plus, always, the method and the input hash (owner decision, 2026-11-30), so a
//! token confirmed for one request can't run another. They are computed again when the call is
//! repeated; anything different is `CONFIRM_MISMATCH`.
//!
//! A token is used up by its first attempt, whatever the outcome. Only its SHA-256 is stored.
//! Confirming and declining are audited (`approval.confirm`, `approval.reject`). Expired
//! challenges are deleted by [`prune`].

use std::time::Duration;

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::audit::{self, AuditEvent};
use crate::canonical::canonical_json;
use crate::db::{Database, DbError};
use crate::idempotency::{input_hash, now_millis};
use crate::instance::rfc3339_utc_millis;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::{base64url, hex, os_random, parse_uuid, uuid_string, uuid_v7_bytes};
use crate::registry::Call;

/// How long a challenge can be confirmed, and its token used.
pub const CHALLENGE_TTL: Duration = Duration::from_secs(10 * 60);

/// What an operation asks the user to confirm.
#[derive(Debug, Clone, PartialEq)]
pub struct Requirement {
    /// The text the confirmation dialog shows, supplied by the engine (never the client).
    pub summary: String,
    /// The operation's own bindings.
    pub binds: Map<String, Value>,
    /// Whether the Tauri core also asks for device authentication (SR-07): on unless the user
    /// turned it off in Settings, and always for changing that setting (E09-06). Sent in the
    /// challenge as `details.device_auth`.
    pub device_auth: bool,
}

impl Requirement {
    /// A requirement with `summary` and no bindings of its own.
    pub fn new(summary: impl Into<String>) -> Self {
        Self {
            summary: summary.into(),
            binds: Map::new(),
            device_auth: true,
        }
    }

    /// Adds a binding.
    pub fn bind(mut self, key: &str, value: Value) -> Self {
        self.binds.insert(key.to_owned(), value);
        self
    }
}

/// Inputs that carry a secret, left out of the input hash: an unsalted hash of a weak secret
/// stored with the challenge could be reversed (E27-02). The operation binds what the dialog
/// names instead (project, environment, secret name).
const SECRET_INPUTS: &[(&str, &str)] = &[("secret.set", "value")];

/// The full bindings of a call, in canonical JSON.
fn bindings(method: &str, input: &Map<String, Value>, req: &Requirement) -> String {
    let mut hashed = input.clone();
    for (m, field) in SECRET_INPUTS {
        if *m == method {
            hashed.remove(*field);
        }
    }
    canonical_json(&json!({
        "method": method,
        "input_hash": input_hash(&hashed),
        "binds": req.binds,
    }))
}

fn token_hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

fn now() -> String {
    rfc3339_utc_millis(now_millis())
}

fn db_error(e: DbError) -> RpcError {
    RpcError::veltrix(e.code(), e.to_string(), json!({}))
}

fn internal(e: std::io::Error) -> RpcError {
    RpcError::veltrix(
        "ENGINE_INTERNAL",
        format!("can't create a confirmation: {e}"),
        json!({}),
    )
}

fn mismatch(reason: &str, message: &str) -> RpcError {
    RpcError::veltrix("CONFIRM_MISMATCH", message, json!({ "reason": reason }))
}

fn closed(reason: &str, message: &str) -> RpcError {
    RpcError::veltrix("CONFIRM_EXPIRED", message, json!({ "reason": reason }))
}

/// Lets `call` run if it carries a valid token for `req`; otherwise the challenge or the
/// reason it can't run.
pub async fn check(database: &Database, call: &Call, req: &Requirement) -> Result<(), RpcError> {
    let bound = bindings(call.method(), &call.input, req);
    match call.meta.confirmation_token.as_deref() {
        None => Err(issue(database, call.method(), req, bound).await),
        Some(token) => redeem(database, call.method(), token, bound).await,
    }
}

/// Stores a new challenge; returns the `CONFIRM_REQUIRED` error that carries it.
async fn issue(database: &Database, method: &str, req: &Requirement, bound: String) -> RpcError {
    let id = match uuid_v7_bytes() {
        Ok(id) => id,
        Err(e) => return internal(e),
    };
    let created = now_millis();
    let expires_at = rfc3339_utc_millis(created + CHALLENGE_TTL.as_millis() as u64);
    let (m, summary, expires) = (method.to_owned(), req.summary.clone(), expires_at.clone());
    let stored = database
        .write(move |tx| {
            tx.execute(
                "INSERT INTO confirmation_challenges
                   (id, operation, summary, bindings, created_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![
                    id.as_slice(),
                    m,
                    summary,
                    bound,
                    rfc3339_utc_millis(created),
                    expires
                ],
            )
        })
        .await;
    if let Err(e) = stored {
        return db_error(e);
    }
    RpcError::veltrix(
        "CONFIRM_REQUIRED",
        format!("{method} needs confirmation"),
        json!({
            "challenge_id": uuid_string(&id),
            "summary": req.summary,
            "binds": req.binds,
            "expires_at": expires_at,
            "device_auth": req.device_auth,
        }),
    )
}

enum Redeemed {
    Ok,
    Unknown,
    Used,
    Expired,
    Changed,
}

/// Uses up `token` and checks it against the call's bindings.
async fn redeem(
    database: &Database,
    method: &str,
    token: &str,
    bound: String,
) -> Result<(), RpcError> {
    let (hash, m) = (token_hash(token), method.to_owned());
    let outcome = database
        .write(move |tx| {
            use rusqlite::OptionalExtension;
            let now = now();
            let row = tx
                .query_row(
                    "SELECT id, operation, bindings, expires_at, used_at IS NOT NULL
                     FROM confirmation_challenges WHERE token_hash = ?1",
                    [&hash],
                    |r| {
                        Ok((
                            r.get::<_, Vec<u8>>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, bool>(4)?,
                        ))
                    },
                )
                .optional()?;
            let Some((id, operation, stored, expires_at, used)) = row else {
                return Ok(Redeemed::Unknown);
            };
            if used {
                return Ok(Redeemed::Used);
            }
            // Single use: the first attempt spends it, whatever happens next.
            tx.execute(
                "UPDATE confirmation_challenges SET used_at = ?1 WHERE id = ?2",
                rusqlite::params![now, id],
            )?;
            Ok(if expires_at <= now {
                Redeemed::Expired
            } else if operation != m || stored != bound {
                Redeemed::Changed
            } else {
                Redeemed::Ok
            })
        })
        .await
        .map_err(db_error)?;
    match outcome {
        Redeemed::Ok => Ok(()),
        Redeemed::Unknown => Err(mismatch(
            "token_unknown",
            "the confirmation token isn't one the engine issued",
        )),
        Redeemed::Used => Err(mismatch(
            "token_used",
            "the confirmation token was already used",
        )),
        Redeemed::Expired => Err(closed("expired", "the confirmation expired")),
        Redeemed::Changed => Err(mismatch(
            "changed",
            "the request no longer matches what was confirmed",
        )),
    }
}

/// A challenge that can still be answered.
enum Open {
    Yes { operation: String, summary: String },
    Unknown,
    Closed,
    AlreadyConfirmed,
    Expired,
}

fn open_challenge(tx: &rusqlite::Transaction<'_>, id: &[u8; 16]) -> rusqlite::Result<Open> {
    use rusqlite::OptionalExtension;
    let row = tx
        .query_row(
            "SELECT operation, summary, expires_at, used_at IS NOT NULL, token_hash IS NOT NULL
             FROM confirmation_challenges WHERE id = ?1",
            [id.as_slice()],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, bool>(3)?,
                    r.get::<_, bool>(4)?,
                ))
            },
        )
        .optional()?;
    Ok(match row {
        None => Open::Unknown,
        Some((_, _, _, true, _)) => Open::Closed,
        Some((_, _, _, _, true)) => Open::AlreadyConfirmed,
        Some((_, _, expires_at, _, _)) if expires_at <= now() => Open::Expired,
        Some((operation, summary, ..)) => Open::Yes { operation, summary },
    })
}

fn not_open(state: Open) -> RpcError {
    match state {
        Open::Unknown => closed(
            "unknown_challenge",
            "there is no such confirmation; it may have expired",
        ),
        Open::Closed => closed("closed", "this confirmation was already answered"),
        Open::AlreadyConfirmed => closed(
            "already_confirmed",
            "this confirmation was already confirmed",
        ),
        Open::Expired | Open::Yes { .. } => closed("expired", "the confirmation expired"),
    }
}

fn challenge_id(call: &Call) -> Result<[u8; 16], RpcError> {
    call.input
        .get("challenge_id")
        .and_then(Value::as_str)
        .and_then(parse_uuid)
        .ok_or_else(|| {
            RpcError::invalid_params(
                "challenge_id must be a UUID",
                &[(
                    "/input/challenge_id".into(),
                    "must be a lowercase UUID".into(),
                )],
            )
        })
}

fn audit_event(
    action: &str,
    id: &[u8; 16],
    call: &Call,
    operation: &str,
    summary: &str,
) -> AuditEvent {
    let mut e = AuditEvent::new(
        action,
        json!({ "challenge_id": uuid_string(id), "operation": operation, "summary": summary }),
    );
    e.subject_type = Some("confirmation".into());
    e.subject_id = Some(*id);
    e.correlation_id = parse_uuid(&call.correlation_id);
    e
}

/// `approval.confirm {challenge_id}`: a single-use token for the challenge.
pub async fn confirm(database: &Database, call: &Call) -> Result<Value, RpcError> {
    let id = challenge_id(call)?;
    let mut raw = [0u8; 32];
    os_random(&mut raw).map_err(internal)?;
    let token = base64url(&raw);
    let hash = token_hash(&token);
    let call = call.clone();
    let answered = database
        .write(move |tx| {
            let (operation, summary) = match open_challenge(tx, &id)? {
                Open::Yes { operation, summary } => (operation, summary),
                other => return Ok(Err(other)),
            };
            tx.execute(
                "UPDATE confirmation_challenges SET token_hash = ?1 WHERE id = ?2",
                rusqlite::params![hash, id.as_slice()],
            )?;
            let expires_at: String = tx.query_row(
                "SELECT expires_at FROM confirmation_challenges WHERE id = ?1",
                [id.as_slice()],
                |r| r.get(0),
            )?;
            audit::record(
                tx,
                &audit_event("approval.confirm", &id, &call, &operation, &summary),
            )?;
            Ok(Ok(expires_at))
        })
        .await
        .map_err(db_error)?;
    let expires_at = answered.map_err(not_open)?;
    Ok(json!({ "confirmation_token": token, "expires_at": expires_at }))
}

/// `approval.reject {challenge_id}`: declines the challenge.
pub async fn reject(database: &Database, call: &Call) -> Result<Value, RpcError> {
    let id = challenge_id(call)?;
    let call = call.clone();
    let answered = database
        .write(move |tx| {
            let (operation, summary) = match open_challenge(tx, &id)? {
                Open::Yes { operation, summary } => (operation, summary),
                other => return Ok(Err(other)),
            };
            tx.execute(
                "UPDATE confirmation_challenges SET used_at = ?1 WHERE id = ?2",
                rusqlite::params![now(), id.as_slice()],
            )?;
            audit::record(
                tx,
                &audit_event("approval.reject", &id, &call, &operation, &summary),
            )?;
            Ok(Ok(()))
        })
        .await
        .map_err(db_error)?;
    answered.map_err(not_open)?;
    Ok(json!({ "challenge_id": uuid_string(&id) }))
}

/// Deletes expired challenges; returns how many.
pub async fn prune(database: &Database) -> Result<usize, DbError> {
    let now = now();
    database
        .write(move |tx| {
            tx.execute(
                "DELETE FROM confirmation_challenges WHERE expires_at <= ?1",
                [now],
            )
        })
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A secret's value isn't part of what a confirmation stores (E27-02): two calls differing
    /// only in the value have the same bindings, so no hash of the value is kept.
    #[test]
    fn a_secret_value_is_left_out_of_the_bindings() {
        let req = Requirement::new("x").bind("name", json!("DB_PASSWORD"));
        let input = |v: &str| {
            json!({ "scope": "environment", "environment": "production", "name": "DB_PASSWORD", "value": v })
                .as_object()
                .cloned()
                .unwrap()
        };
        let a = bindings("secret.set", &input("hunter2"), &req);
        assert_eq!(a, bindings("secret.set", &input("correct horse"), &req));
        assert!(!a.contains(&input_hash(&input("hunter2"))));
        // Everything else still counts, and other methods hash their whole input.
        let mut other = input("hunter2");
        other.insert("name".into(), json!("MAIL_PASSWORD"));
        assert_ne!(a, bindings("secret.set", &other, &req));
        assert_ne!(
            bindings("x.y", &input("a"), &req),
            bindings("x.y", &input("b"), &req)
        );
    }
}
