//! Approvals (Engine Spec §7.4; ADR-012; E24-01, owner decisions 2026-12-23).
//!
//! Every approval goes through this module, and every change through the state machine
//! (`state_transitions`) with an audit record in the same transaction:
//!
//! ```text
//! pending → approved | rejected | expired | invalidated
//! approved → invalidated   (a binding changed)
//! approved → consumed      (used by the operation it was bound to)
//! ```
//!
//! - [`request`] records a pending approval for a subject, bound to `bindings` (a JSON object)
//!   through their canonical SHA-256 (`binding_hash`), with an optional expiry. A subject has
//!   one approval: asking again returns it.
//! - [`decide`] approves or rejects it once. An approval past its expiry is expired instead.
//! - [`consume`] uses it once: it must be approved, and its bindings must still match what the
//!   operation is about to do; if they don't, it's invalidated, naming what changed.
//! - [`invalidate`] withdraws a pending approval whose subject went away (a cancelled run) or
//!   an approved one whose bindings changed.
//! - [`expire_overdue`] expires pending approvals past their expiry; [`spawn_sweep`] runs it at
//!   start and every minute, so nothing waits on a request nobody can answer any more.
//! - An approved approval doesn't expire: its bindings guard it (owner decision).
//! - Each change is announced as an `approval` event on the `engine` topic (`{approval_id,
//!   subject_type, state}`), so the Approvals badge and queue stay current (E24-02).

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::audit::{self, AuditEvent};
use crate::db::Database;
use crate::ipc::jsonrpc::RpcError;
use crate::state::{Entity, StateError, StateMachines};

/// How often [`spawn_sweep`] expires overdue requests.
pub const SWEEP_EVERY: Duration = Duration::from_secs(60);

/// Announces that approval `id` (of `subject_type`) is now `state`.
fn announce(machines: &StateMachines, id: [u8; 16], subject_type: &str, state: &str) {
    machines.publish(
        "engine",
        "approval",
        json!({
            "approval_id": crate::ipc::secret::uuid_string(&id),
            "subject_type": subject_type,
            "state": state,
        }),
    );
}

/// [`announce`], reading the approval's subject type.
async fn announce_any(machines: &StateMachines, db: &Database, id: [u8; 16], state: &str) {
    let kind = get(db, id)
        .await
        .ok()
        .flatten()
        .map(|a| a.subject_type)
        .unwrap_or_default();
    announce(machines, id, &kind, state);
}

/// The canonical SHA-256 of `bindings`, hex.
pub fn binding_hash(bindings: &Value) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(crate::canonical::canonical_json(bindings).as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// `YYYY-MM-DDTHH:MM:SS.sssZ` now, as the rest of the engine writes it.
pub fn now() -> String {
    crate::instance::rfc3339_utc_millis(crate::idempotency::now_millis())
}

/// What an approval is for, when it's asked for.
#[derive(Debug, Clone)]
pub struct NewApproval {
    pub subject_type: &'static str,
    pub subject_id: [u8; 16],
    /// A JSON object: what the decision applies to (digest, diff hash, run, stage…).
    pub bindings: Value,
    pub expires_at: Option<String>,
    pub project: Option<[u8; 16]>,
    /// The audit action for the request (`pipeline.gate.request`).
    pub action: &'static str,
    pub data: Value,
    pub correlation_id: [u8; 16],
}

/// An approval as stored.
#[derive(Debug, Clone, PartialEq)]
pub struct Approval {
    pub id: [u8; 16],
    pub subject_type: String,
    pub subject_id: [u8; 16],
    pub bindings: Value,
    pub binding_hash: String,
    pub state: String,
    pub requested_at: String,
    pub expires_at: Option<String>,
    pub decided_at: Option<String>,
    pub invalidated_reason: Option<String>,
}

impl Approval {
    /// Whether it's past its expiry at `now`.
    pub fn overdue(&self, now: &str) -> bool {
        self.expires_at.as_deref().is_some_and(|e| e <= now)
    }
}

/// Why an approval couldn't be decided or used.
#[derive(Debug)]
pub enum ApprovalError {
    NotFound,
    /// Already decided (its state now).
    AlreadyDecided(String),
    /// Past its expiry before a decision.
    Expired,
    /// Withdrawn, or its bindings changed (why).
    Invalidated(String),
    /// Not approved (its state).
    NotApproved(String),
    Rpc(RpcError),
}

impl From<RpcError> for ApprovalError {
    fn from(e: RpcError) -> Self {
        Self::Rpc(e)
    }
}

impl From<crate::db::DbError> for ApprovalError {
    fn from(e: crate::db::DbError) -> Self {
        Self::Rpc(RpcError::veltrix(e.code(), e.to_string(), json!({})))
    }
}

impl From<ApprovalError> for RpcError {
    fn from(e: ApprovalError) -> Self {
        match e {
            ApprovalError::NotFound => RpcError::veltrix(
                "APPROVAL_NOT_FOUND",
                "that approval doesn't exist",
                json!({}),
            ),
            ApprovalError::AlreadyDecided(state) => RpcError::veltrix(
                "APPROVAL_ALREADY_DECIDED",
                format!("that approval was already decided ({state})"),
                json!({ "state": state }),
            ),
            ApprovalError::Expired => RpcError::veltrix(
                "APPROVAL_EXPIRED",
                "nobody decided in time, so the approval expired",
                json!({}),
            ),
            ApprovalError::Invalidated(why) => RpcError::veltrix(
                "APPROVAL_INVALIDATED",
                format!("the approval no longer applies: {why}"),
                json!({ "reason": why }),
            ),
            ApprovalError::NotApproved(state) => RpcError::veltrix(
                "APPROVAL_NOT_APPROVED",
                format!("that approval isn't approved ({state})"),
                json!({ "state": state }),
            ),
            ApprovalError::Rpc(e) => e,
        }
    }
}

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Approval> {
    let id: Vec<u8> = r.get(0)?;
    let subject: Vec<u8> = r.get(2)?;
    let bindings: String = r.get(3)?;
    Ok(Approval {
        id: id.try_into().unwrap_or([0; 16]),
        subject_type: r.get(1)?,
        subject_id: subject.try_into().unwrap_or([0; 16]),
        bindings: serde_json::from_str(&bindings).unwrap_or(Value::Null),
        binding_hash: r.get(4)?,
        state: r.get(5)?,
        requested_at: r.get(6)?,
        expires_at: r.get(7)?,
        decided_at: r.get(8)?,
        invalidated_reason: r.get(9)?,
    })
}

const COLUMNS: &str = "id, subject_type, subject_id, bindings, binding_hash, state, requested_at, \
                       expires_at, decided_at, invalidated_reason";

/// The approval `id`.
pub async fn get(db: &Database, id: [u8; 16]) -> Result<Option<Approval>, ApprovalError> {
    Ok(db
        .read(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row(
                &format!("SELECT {COLUMNS} FROM approvals WHERE id = ?1"),
                [id.as_slice()],
                row,
            )
            .optional()
        })
        .await?)
}

/// The approval of `subject`, if one was asked for.
pub async fn of_subject(
    db: &Database,
    subject_type: &'static str,
    subject_id: [u8; 16],
) -> Result<Option<Approval>, ApprovalError> {
    Ok(db
        .read(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row(
                &format!(
                    "SELECT {COLUMNS} FROM approvals WHERE subject_type = ?1 AND subject_id = ?2
                      ORDER BY requested_at DESC LIMIT 1"
                ),
                rusqlite::params![subject_type, subject_id.as_slice()],
                row,
            )
            .optional()
        })
        .await?)
}

fn audited(
    tx: &rusqlite::Transaction<'_>,
    action: &str,
    approval: [u8; 16],
    project: Option<[u8; 16]>,
    correlation_id: Option<[u8; 16]>,
    data: Value,
) -> rusqlite::Result<()> {
    let mut event = AuditEvent::new(action, data);
    event.subject_type = Some("approval".into());
    event.subject_id = Some(approval);
    event.project_id = project;
    event.correlation_id = correlation_id;
    audit::record(tx, &event).map(drop)
}

/// The approval's project, for its audit records.
async fn project_of(db: &Database, id: [u8; 16]) -> Option<[u8; 16]> {
    db.read(move |c| {
        c.query_row(
            "SELECT project_id FROM audit_logs WHERE subject_type = 'approval' AND subject_id = ?1
              ORDER BY seq LIMIT 1",
            [id.as_slice()],
            |r| r.get::<_, Option<Vec<u8>>>(0),
        )
    })
    .await
    .ok()
    .flatten()
    .and_then(|v| v.try_into().ok())
}

/// Asks for an approval (`pending`), or returns the subject's existing one.
pub async fn request(
    machines: &StateMachines,
    db: &Database,
    n: NewApproval,
) -> Result<[u8; 16], ApprovalError> {
    if let Some(a) = of_subject(db, n.subject_type, n.subject_id).await? {
        return Ok(a.id);
    }
    let id = crate::ipc::secret::uuid_v7_bytes()
        .map_err(|e| RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({})))?;
    let hash = binding_hash(&n.bindings);
    let requested_at = now();
    let subject_type = n.subject_type;
    machines
        .create(Entity::Approval, id, "pending", n.correlation_id, move |tx| {
            tx.execute(
                "INSERT INTO approvals (id, subject_type, subject_id, bindings, binding_hash, state, requested_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'pending', ?6, ?7)",
                rusqlite::params![
                    id.as_slice(),
                    n.subject_type,
                    n.subject_id.as_slice(),
                    n.bindings.to_string(),
                    hash,
                    requested_at,
                    n.expires_at
                ],
            )?;
            audited(tx, n.action, id, n.project, Some(n.correlation_id), n.data)
        })
        .await
        .map_err(state_error)?;
    announce(machines, id, subject_type, "pending");
    Ok(id)
}

/// Like [`request`], but only the subject's pending or approved approval is reused: after one
/// was invalidated, rejected or expired, a new one is asked for (deployments sent back to
/// readiness, Deployment Spec §8.1).
pub async fn request_fresh(
    machines: &StateMachines,
    db: &Database,
    n: NewApproval,
) -> Result<[u8; 16], ApprovalError> {
    if let Some(a) = of_subject(db, n.subject_type, n.subject_id).await?
        && a.state != "pending"
        && a.state != "approved"
    {
        let id = crate::ipc::secret::uuid_v7_bytes()
            .map_err(|e| RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({})))?;
        let hash = binding_hash(&n.bindings);
        let requested_at = now();
        let subject_type = n.subject_type;
        machines
            .create(Entity::Approval, id, "pending", n.correlation_id, move |tx| {
                tx.execute(
                    "INSERT INTO approvals (id, subject_type, subject_id, bindings, binding_hash, state, requested_at, expires_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, 'pending', ?6, ?7)",
                    rusqlite::params![
                        id.as_slice(),
                        n.subject_type,
                        n.subject_id.as_slice(),
                        n.bindings.to_string(),
                        hash,
                        requested_at,
                        n.expires_at
                    ],
                )?;
                audited(tx, n.action, id, n.project, Some(n.correlation_id), n.data)
            })
            .await
            .map_err(state_error)?;
        announce(machines, id, subject_type, "pending");
        return Ok(id);
    }
    request(machines, db, n).await
}

fn state_error(e: StateError) -> ApprovalError {
    match e {
        StateError::NotFound(..) => ApprovalError::NotFound,
        StateError::Invalid { from, .. } => ApprovalError::AlreadyDecided(from),
        e => ApprovalError::Rpc(e.into()),
    }
}

/// How a decision was made, for the record.
#[derive(Debug, Clone)]
pub struct Decision {
    pub approve: bool,
    /// Confirmed in the core's native dialog.
    pub native_dialog: bool,
    pub device_auth: Option<bool>,
    /// The audit action (`pipeline.gate.approve`) and its data.
    pub action: &'static str,
    pub data: Value,
    pub project: Option<[u8; 16]>,
    pub correlation_id: [u8; 16],
}

/// Approves or rejects pending approval `id`, once. Past its expiry it's expired instead.
pub async fn decide(
    machines: &StateMachines,
    db: &Database,
    id: [u8; 16],
    d: Decision,
) -> Result<Approval, ApprovalError> {
    let a = get(db, id).await?.ok_or(ApprovalError::NotFound)?;
    if a.state != "pending" {
        return Err(ApprovalError::AlreadyDecided(a.state));
    }
    let at = now();
    if a.overdue(&at) {
        expire(machines, db, id, d.correlation_id).await?;
        return Err(ApprovalError::Expired);
    }
    let to = if d.approve { "approved" } else { "rejected" };
    let decided_at = at.clone();
    machines
        .transition(Entity::Approval, id, to, None, d.correlation_id, move |tx| {
            tx.execute(
                "UPDATE approvals SET decided_at = ?1, decided_by = 'local-user', native_dialog = ?2,
                   device_auth = ?3 WHERE id = ?4",
                rusqlite::params![
                    decided_at,
                    i64::from(d.native_dialog),
                    d.device_auth.map(i64::from),
                    id.as_slice()
                ],
            )?;
            audited(tx, d.action, id, d.project, Some(d.correlation_id), d.data)
        })
        .await
        .map_err(state_error)?;
    announce(machines, id, &a.subject_type, to);
    get(db, id).await?.ok_or(ApprovalError::NotFound)
}

/// The bindings that differ between `was` and `now` (keys of either object).
pub fn changed(was: &Value, now: &Value) -> Vec<String> {
    let empty = Map::new();
    let (a, b) = (
        was.as_object().unwrap_or(&empty),
        now.as_object().unwrap_or(&empty),
    );
    let mut keys: Vec<String> = a
        .keys()
        .chain(b.keys())
        .filter(|k| a.get(*k) != b.get(*k))
        .cloned()
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// Uses approved approval `id` for an operation whose bindings are `current`: `consumed`, once.
/// If the bindings changed since it was given, it's invalidated instead.
pub async fn consume(
    machines: &StateMachines,
    db: &Database,
    id: [u8; 16],
    current: &Value,
    correlation_id: [u8; 16],
) -> Result<(), ApprovalError> {
    let a = get(db, id).await?.ok_or(ApprovalError::NotFound)?;
    match a.state.as_str() {
        "approved" => {}
        "expired" => return Err(ApprovalError::Expired),
        "invalidated" => {
            return Err(ApprovalError::Invalidated(
                a.invalidated_reason.unwrap_or_default(),
            ));
        }
        other => return Err(ApprovalError::NotApproved(other.to_owned())),
    }
    if binding_hash(current) != a.binding_hash {
        let why = format!(
            "changed since it was approved: {}",
            changed(&a.bindings, current).join(", ")
        );
        invalidate(machines, db, id, &why, correlation_id).await?;
        return Err(ApprovalError::Invalidated(why));
    }
    let project = project_of(db, id).await;
    let at = now();
    machines
        .transition(
            Entity::Approval,
            id,
            "consumed",
            None,
            correlation_id,
            move |tx| {
                tx.execute(
                    "UPDATE approvals SET consumed_at = ?1 WHERE id = ?2",
                    rusqlite::params![at, id.as_slice()],
                )?;
                audited(
                    tx,
                    "approval.consume",
                    id,
                    project,
                    Some(correlation_id),
                    json!({}),
                )
            },
        )
        .await
        .map_err(state_error)?;
    announce(machines, id, &a.subject_type, "consumed");
    Ok(())
}

/// Withdraws a pending approval, or one approved whose bindings changed: `invalidated`, with
/// `reason`. `false` when it was already decided otherwise or used.
pub async fn invalidate(
    machines: &StateMachines,
    db: &Database,
    id: [u8; 16],
    reason: &str,
    correlation_id: [u8; 16],
) -> Result<bool, ApprovalError> {
    let project = project_of(db, id).await;
    let why = reason.to_owned();
    let r = machines
        .transition(
            Entity::Approval,
            id,
            "invalidated",
            Some(why.clone()),
            correlation_id,
            move |tx| {
                tx.execute(
                    "UPDATE approvals SET invalidated_reason = ?1 WHERE id = ?2",
                    rusqlite::params![why, id.as_slice()],
                )?;
                audited(
                    tx,
                    "approval.invalidate",
                    id,
                    project,
                    Some(correlation_id),
                    json!({ "reason": why }),
                )
            },
        )
        .await;
    match r {
        Ok(t) => {
            announce_any(machines, db, id, &t.to).await;
            Ok(true)
        }
        Err(StateError::Invalid { .. }) => Ok(false),
        Err(e) => Err(state_error(e)),
    }
}

/// Expires pending approval `id`. `false` when it was no longer pending.
pub async fn expire(
    machines: &StateMachines,
    db: &Database,
    id: [u8; 16],
    correlation_id: [u8; 16],
) -> Result<bool, ApprovalError> {
    let project = project_of(db, id).await;
    let r = machines
        .transition(
            Entity::Approval,
            id,
            "expired",
            None,
            correlation_id,
            move |tx| {
                audited(
                    tx,
                    "approval.expire",
                    id,
                    project,
                    Some(correlation_id),
                    json!({}),
                )
            },
        )
        .await;
    match r {
        Ok(t) => {
            announce_any(machines, db, id, &t.to).await;
            Ok(true)
        }
        Err(StateError::Invalid { .. }) => Ok(false),
        Err(e) => Err(state_error(e)),
    }
}

/// Expires every pending approval past its expiry at `at`. How many.
pub async fn expire_overdue(
    machines: &StateMachines,
    db: &Database,
    at: &str,
) -> Result<usize, ApprovalError> {
    let at = at.to_owned();
    let due: Vec<Vec<u8>> = db
        .read(move |c| {
            let mut st = c.prepare(
                "SELECT id FROM approvals WHERE state = 'pending' AND expires_at IS NOT NULL AND expires_at <= ?1",
            )?;
            let rows = st
                .query_map([at], |r| r.get(0))?
                .filter_map(Result::ok)
                .collect();
            Ok(rows)
        })
        .await?;
    let mut n = 0;
    for id in due {
        let Ok(id) = <[u8; 16]>::try_from(id) else {
            continue;
        };
        if expire(machines, db, id, id).await? {
            n += 1;
        }
    }
    Ok(n)
}

/// Expires overdue requests at start and every [`SWEEP_EVERY`] until aborted.
pub fn spawn_sweep(machines: StateMachines, db: Arc<Database>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            match expire_overdue(&machines, &db, &now()).await {
                Ok(0) => {}
                Ok(n) => tracing::info!(expired = n, "approvals expired"),
                Err(e) => {
                    tracing::warn!(error = %RpcError::from(e).message, "approval sweep failed")
                }
            }
            tokio::time::sleep(SWEEP_EVERY).await;
        }
    })
}

#[cfg(test)]
mod tests;
