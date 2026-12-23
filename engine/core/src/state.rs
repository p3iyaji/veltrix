//! State machines (Engine Spec §7; backlog E06-02).
//!
//! Every stateful entity (job, pipeline run, deployment, approval, change plan) changes state
//! only through [`StateMachines`]:
//!
//! - **Transition tables** ([`Machine`]) list every allowed `from → to`, including the restart
//!   recovery paths of §8.3. Anything else is refused and nothing is written.
//! - **One transaction:** the `state_transitions` row (append-only history), the entity's
//!   `state` column (a cache of the latest transition) and the caller's own changes (a
//!   `finished_at`, a result) commit together or not at all.
//! - **Events after commit:** for entities with a topic (`job/<id>`, `run/<id>`,
//!   `deployment/<id>`) a `state` event is published once the transaction has committed, in
//!   commit order. Its seq is reserved before the commit and stored in the row, so
//!   [`TransitionReplay`] replays state events from the database with the seq clients already
//!   saw, across engine restarts (owner decision, 2026-11-30).
//! - **Jobs on the `engine` topic:** every job transition, its creation included, is also
//!   announced as a `job` event on the `engine` topic (`job_id`, `kind`, `state`, `from`,
//!   `project_id`, `parent_id`), so a client learns about new and finished jobs without
//!   subscribing to each one (E09-04, owner decision 2026-12-03). Like other `engine` events
//!   it isn't replayed after a restart: `job.list` has the jobs.
//!
//! Transitions of one entity are expected to be driven by one task at a time (its job runner);
//! a transition that finds the entity in another state than it read is refused.

use std::sync::{Arc, Mutex};

use rusqlite::{OptionalExtension, Transaction};
use serde_json::{Value, json};

use crate::db::{Database, DbError};
use crate::events::{Delivery, Event, EventBus, ReplaySource};
use crate::instance::now_utc_millis;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::{parse_uuid, uuid_string, uuid_v7_bytes};

/// A kind of stateful entity (`state_transitions.entity_type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Entity {
    /// A job or pipeline step (§7.2).
    Job,
    /// A pipeline run (§7.1).
    PipelineRun,
    /// A deployment (§7.3).
    Deployment,
    /// An approval (§7.4).
    Approval,
    /// A change plan (§7.5).
    ChangePlan,
}

impl Entity {
    /// Every entity kind.
    pub const ALL: [Entity; 5] = [
        Entity::Job,
        Entity::PipelineRun,
        Entity::Deployment,
        Entity::Approval,
        Entity::ChangePlan,
    ];

    /// The name in `state_transitions.entity_type`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Job => "job",
            Self::PipelineRun => "pipeline_run",
            Self::Deployment => "deployment",
            Self::Approval => "approval",
            Self::ChangePlan => "change_plan",
        }
    }

    /// The table whose `state` column caches the latest transition.
    pub fn table(self) -> &'static str {
        match self {
            Self::Job => "jobs",
            Self::PipelineRun => "pipeline_runs",
            Self::Deployment => "deployments",
            Self::Approval => "approvals",
            Self::ChangePlan => "change_plans",
        }
    }

    /// The event topic prefix, for entities with events (§4.7).
    pub fn topic_prefix(self) -> Option<&'static str> {
        match self {
            Self::Job => Some("job/"),
            Self::PipelineRun => Some("run/"),
            Self::Deployment => Some("deployment/"),
            Self::Approval | Self::ChangePlan => None,
        }
    }

    /// The topic of entity `id`, if it has one.
    pub fn topic(self, id: &[u8; 16]) -> Option<String> {
        self.topic_prefix()
            .map(|p| format!("{p}{}", uuid_string(id)))
    }

    /// Its transition table.
    pub fn machine(self) -> &'static Machine {
        match self {
            Self::Job => &JOB,
            Self::PipelineRun => &PIPELINE_RUN,
            Self::Deployment => &DEPLOYMENT,
            Self::Approval => &APPROVAL,
            Self::ChangePlan => &CHANGE_PLAN,
        }
    }
}

/// A transition table.
#[derive(Debug)]
pub struct Machine {
    /// Every state.
    pub states: &'static [&'static str],
    /// States a new entity may start in.
    pub initial: &'static [&'static str],
    /// States nothing leaves.
    pub terminal: &'static [&'static str],
    /// Allowed `(from, to)` pairs.
    pub transitions: &'static [(&'static str, &'static str)],
}

impl Machine {
    /// Whether `from → to` is allowed.
    pub fn allows(&self, from: &str, to: &str) -> bool {
        self.transitions.iter().any(|(f, t)| *f == from && *t == to)
    }

    /// Whether `state` is terminal.
    pub fn is_terminal(&self, state: &str) -> bool {
        self.terminal.contains(&state)
    }
}

/// §7.2, with cancelling a queued job, and the restart-recovery paths of §8.3.
pub static JOB: Machine = Machine {
    states: &[
        "queued",
        "preparing",
        "running",
        "waiting_approval",
        "cancelling",
        "succeeded",
        "failed",
        "timed_out",
        "cancelled",
        "skipped",
        "interrupted",
    ],
    initial: &["queued"],
    terminal: &["succeeded", "cancelled", "skipped"],
    transitions: &[
        ("queued", "preparing"),
        ("queued", "running"),
        ("queued", "skipped"),
        ("queued", "cancelled"),
        ("preparing", "running"),
        ("preparing", "failed"),
        ("preparing", "cancelling"),
        ("running", "succeeded"),
        ("running", "failed"),
        ("running", "timed_out"),
        ("running", "cancelling"),
        ("running", "waiting_approval"),
        ("waiting_approval", "running"),
        ("waiting_approval", "cancelled"),
        ("cancelling", "cancelled"),
        // Restart recovery (§8.3): resume re-queues, cancel abandons.
        ("preparing", "interrupted"),
        ("running", "interrupted"),
        ("waiting_approval", "interrupted"),
        ("cancelling", "interrupted"),
        ("interrupted", "queued"),
        ("interrupted", "cancelled"),
        // Retry of a retryable error (§6.3). Timeouts are never retried (owner decision,
        // 2026-12-01).
        ("failed", "queued"),
    ],
};

/// §7.1, with recovery (§8.3).
pub static PIPELINE_RUN: Machine = Machine {
    states: &[
        "queued",
        "preparing",
        "running",
        "waiting_approval",
        "cancelling",
        "succeeded",
        "failed",
        "cancelled",
        "interrupted",
    ],
    initial: &["queued"],
    terminal: &["succeeded", "failed", "cancelled"],
    transitions: &[
        ("queued", "preparing"),
        ("queued", "cancelled"),
        ("preparing", "running"),
        ("preparing", "failed"),
        ("preparing", "cancelling"),
        ("running", "succeeded"),
        ("running", "failed"),
        ("running", "cancelling"),
        ("running", "waiting_approval"),
        ("waiting_approval", "running"),
        ("waiting_approval", "cancelling"),
        ("cancelling", "cancelled"),
        ("queued", "interrupted"),
        ("preparing", "interrupted"),
        ("running", "interrupted"),
        ("waiting_approval", "interrupted"),
        ("cancelling", "interrupted"),
        ("interrupted", "queued"),
        ("interrupted", "cancelled"),
    ],
};

/// §7.3, with recovery (§8.3).
pub static DEPLOYMENT: Machine = Machine {
    states: &[
        "queued",
        "readiness",
        "awaiting_approval",
        "locking",
        "verifying",
        "preparing",
        "transferring",
        "backing_up",
        "migrating",
        "activating",
        "health_checking",
        "succeeded",
        "failed",
        "recovering",
        "recovered",
        "recovery_failed",
        "cancelled",
        "interrupted",
    ],
    initial: &["queued"],
    terminal: &["succeeded", "recovered", "recovery_failed", "cancelled"],
    transitions: &[
        // The main path.
        ("queued", "readiness"),
        ("readiness", "awaiting_approval"),
        ("readiness", "locking"),
        ("awaiting_approval", "locking"),
        ("locking", "verifying"),
        ("verifying", "preparing"),
        ("preparing", "transferring"),
        ("transferring", "backing_up"),
        ("transferring", "migrating"),
        ("transferring", "activating"),
        ("backing_up", "migrating"),
        ("backing_up", "activating"),
        ("migrating", "activating"),
        ("activating", "health_checking"),
        ("health_checking", "succeeded"),
        // The additional transitions table.
        ("queued", "cancelled"),
        ("readiness", "cancelled"),
        ("locking", "cancelled"),
        ("locking", "failed"),
        ("readiness", "failed"),
        ("verifying", "readiness"),
        ("verifying", "failed"),
        ("awaiting_approval", "cancelled"),
        ("awaiting_approval", "readiness"),
        ("preparing", "cancelled"),
        ("transferring", "cancelled"),
        ("backing_up", "cancelled"),
        ("migrating", "cancelled"),
        ("preparing", "failed"),
        ("transferring", "failed"),
        ("backing_up", "failed"),
        ("migrating", "failed"),
        ("activating", "failed"),
        ("health_checking", "failed"),
        ("failed", "recovering"),
        ("recovering", "recovered"),
        ("recovering", "recovery_failed"),
        // Restart recovery (§8.3). `awaiting_approval` survives restarts.
        ("queued", "interrupted"),
        ("readiness", "interrupted"),
        ("locking", "interrupted"),
        ("verifying", "interrupted"),
        ("preparing", "interrupted"),
        ("transferring", "interrupted"),
        ("backing_up", "interrupted"),
        ("migrating", "interrupted"),
        ("activating", "recovering"),
        ("health_checking", "recovering"),
        // Restart (from the start), Resume (from the interrupted step), Recover, Cancel.
        ("interrupted", "queued"),
        ("interrupted", "preparing"),
        ("interrupted", "transferring"),
        ("interrupted", "backing_up"),
        ("interrupted", "migrating"),
        ("interrupted", "recovering"),
        ("interrupted", "cancelled"),
    ],
};

/// §7.4.
pub static APPROVAL: Machine = Machine {
    states: &[
        "pending",
        "approved",
        "rejected",
        "expired",
        "invalidated",
        "consumed",
    ],
    initial: &["pending"],
    terminal: &["rejected", "expired", "invalidated", "consumed"],
    transitions: &[
        ("pending", "approved"),
        ("pending", "rejected"),
        ("pending", "expired"),
        // Withdrawn before a decision: its subject went away (E24-01, owner decision).
        ("pending", "invalidated"),
        ("approved", "invalidated"),
        ("approved", "consumed"),
    ],
};

/// §7.5, with an applying plan failing at restart (§8.3).
pub static CHANGE_PLAN: Machine = Machine {
    states: &[
        "draft",
        "proposed",
        "approved",
        "applying",
        "applied",
        "failed",
        "rejected",
        "expired",
        "invalidated",
    ],
    initial: &["draft"],
    terminal: &["applied", "failed", "rejected", "expired", "invalidated"],
    transitions: &[
        ("draft", "proposed"),
        ("proposed", "approved"),
        ("proposed", "rejected"),
        ("proposed", "expired"),
        ("approved", "applying"),
        ("approved", "invalidated"),
        ("applying", "applied"),
        ("applying", "failed"),
    ],
};

/// A recorded transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transition {
    /// What changed.
    pub entity: Entity,
    /// Its ID.
    pub id: [u8; 16],
    /// The state before (`None` when created).
    pub from: Option<String>,
    /// The new state.
    pub to: String,
    /// Why, if given.
    pub reason: Option<String>,
    /// The event's seq on the entity's topic (0 without a topic).
    pub seq: u64,
    /// When.
    pub at: String,
}

impl Transition {
    /// The `state` event's data.
    pub fn event_data(&self) -> Value {
        json!({ "state": self.to, "from": self.from, "reason": self.reason })
    }
}

/// Why a transition wasn't made.
#[derive(Debug)]
pub enum StateError {
    /// No such entity.
    NotFound(Entity, [u8; 16]),
    /// Not allowed from the current state.
    Invalid {
        /// Entity kind.
        entity: Entity,
        /// Its state.
        from: String,
        /// The state asked for.
        to: String,
    },
    /// The database failed.
    Db(DbError),
}

impl std::fmt::Display for StateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound(e, id) => write!(f, "no {} {}", e.as_str(), uuid_string(id)),
            Self::Invalid { entity, from, to } => {
                write!(f, "a {} can't go from {from} to {to}", entity.as_str())
            }
            Self::Db(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for StateError {}

impl From<StateError> for RpcError {
    fn from(e: StateError) -> Self {
        match &e {
            // A pipeline run is a job: same ID (`pipeline_runs.id` references `jobs.id`).
            StateError::NotFound(Entity::Job | Entity::PipelineRun, _) => {
                RpcError::veltrix("JOB_NOT_FOUND", e.to_string(), json!({}))
            }
            StateError::Invalid { from, to, .. } => RpcError::veltrix(
                "ENGINE_INTERNAL",
                e.to_string(),
                json!({ "from": from, "to": to }),
            ),
            StateError::Db(d) => RpcError::veltrix(d.code(), e.to_string(), json!({})),
            StateError::NotFound(..) => {
                RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({}))
            }
        }
    }
}

/// What the writer found: made, or refused before anything was written.
enum Outcome {
    Made(Transition),
    Refused(StateError),
}

/// Changes states (see the module docs).
#[derive(Debug, Clone)]
pub struct StateMachines {
    database: Arc<Database>,
    bus: Option<Arc<EventBus>>,
}

impl StateMachines {
    /// State machines in `database`, publishing on `bus`.
    pub fn new(database: Arc<Database>, bus: Option<Arc<EventBus>>) -> Self {
        Self { database, bus }
    }

    /// Publishes `kind` with `data` on `topic`, when there's an event bus (approvals, which have
    /// no topic of their own, announce changes on `engine`; E24-02).
    pub fn publish(&self, topic: &str, kind: &str, data: serde_json::Value) {
        if let Some(bus) = &self.bus {
            bus.publish(topic, kind, data);
        }
    }

    /// Records a new entity's first state. `insert` creates its row, with `state = initial`,
    /// in the same transaction.
    pub async fn create<F>(
        &self,
        entity: Entity,
        id: [u8; 16],
        initial: &str,
        correlation_id: [u8; 16],
        insert: F,
    ) -> Result<Transition, StateError>
    where
        F: FnOnce(&Transaction<'_>) -> rusqlite::Result<()> + Send + 'static,
    {
        if !entity.machine().initial.contains(&initial) {
            return Err(StateError::Invalid {
                entity,
                from: "(new)".into(),
                to: initial.to_owned(),
            });
        }
        self.run(
            entity,
            id,
            None,
            initial.to_owned(),
            None,
            correlation_id,
            insert,
        )
        .await
    }

    /// Moves entity `id` to `to`, with `also` (the caller's own changes) in the same
    /// transaction. Refused, with nothing written, if `to` isn't allowed from its state.
    pub async fn transition<F>(
        &self,
        entity: Entity,
        id: [u8; 16],
        to: &str,
        reason: Option<String>,
        correlation_id: [u8; 16],
        also: F,
    ) -> Result<Transition, StateError>
    where
        F: FnOnce(&Transaction<'_>) -> rusqlite::Result<()> + Send + 'static,
    {
        self.run(
            entity,
            id,
            Some(()),
            to.to_owned(),
            reason,
            correlation_id,
            also,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn run<F>(
        &self,
        entity: Entity,
        id: [u8; 16],
        existing: Option<()>,
        to: String,
        reason: Option<String>,
        correlation_id: [u8; 16],
        changes: F,
    ) -> Result<Transition, StateError>
    where
        F: FnOnce(&Transaction<'_>) -> rusqlite::Result<()> + Send + 'static,
    {
        let row_id = uuid_v7_bytes().map_err(|e| StateError::Db(DbError::Io(e)))?;
        let topic = entity.topic(&id);
        let bus = self.bus.clone();
        // The seq reserved inside the transaction, for publishing or releasing afterwards.
        let reserved: Arc<Mutex<Option<u64>>> = Arc::new(Mutex::new(None));
        let (bus_f, topic_f, reserved_f) = (bus.clone(), topic.clone(), Arc::clone(&reserved));
        let (bus_t, topic_t, reserved_t) = (bus, topic, Arc::clone(&reserved));
        // A job's kind, project and parent, read in the transaction for the `job` event.
        let summary: Arc<Mutex<Option<Value>>> = Arc::new(Mutex::new(None));
        let (summary_f, summary_t) = (Arc::clone(&summary), summary);

        let outcome = self
            .database
            .write_then(
                move |tx| {
                    let table = entity.table();
                    // An approval's row is frozen once its state is final (`approvals_frozen`),
                    // so its own changes (`consumed_at`, `invalidated_reason`) go first (E24-01).
                    let mut changes = Some(changes);
                    let first = entity == Entity::Approval && existing.is_some();
                    let from = match existing {
                        None => None,
                        Some(()) => {
                            let current: Option<String> = tx
                                .query_row(
                                    &format!("SELECT state FROM {table} WHERE id = ?1"),
                                    [id.as_slice()],
                                    |r| r.get(0),
                                )
                                .optional()?;
                            let Some(current) = current else {
                                return Ok(Outcome::Refused(StateError::NotFound(entity, id)));
                            };
                            if !entity.machine().allows(&current, &to) {
                                return Ok(Outcome::Refused(StateError::Invalid {
                                    entity,
                                    from: current,
                                    to,
                                }));
                            }
                            if first && let Some(c) = changes.take() {
                                c(tx)?;
                            }
                            tx.execute(
                                &format!("UPDATE {table} SET state = ?1 WHERE id = ?2"),
                                rusqlite::params![to, id.as_slice()],
                            )?;
                            Some(current)
                        }
                    };
                    if let Some(c) = changes.take() {
                        c(tx)?;
                    }
                    if entity == Entity::Job && bus_f.is_some() {
                        *lock(&summary_f) = job_summary(tx, &id)?;
                    }
                    let seq = match (&bus_f, &topic_f) {
                        (Some(bus), Some(topic)) => {
                            let seq = bus.reserve(topic);
                            *lock(&reserved_f) = Some(seq);
                            seq
                        }
                        _ => 0,
                    };
                    let at = now_utc_millis();
                    tx.execute(
                        "INSERT INTO state_transitions
                           (id, entity_type, entity_id, from_state, to_state, reason,
                            correlation_id, at, seq)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                        rusqlite::params![
                            row_id.as_slice(),
                            entity.as_str(),
                            id.as_slice(),
                            from,
                            to,
                            reason,
                            correlation_id.as_slice(),
                            at,
                            seq as i64,
                        ],
                    )?;
                    Ok(Outcome::Made(Transition {
                        entity,
                        id,
                        from,
                        to,
                        reason,
                        seq,
                        at,
                    }))
                },
                move |result| {
                    let (Some(bus), Some(topic)) = (bus_t, topic_t) else {
                        return;
                    };
                    if lock(&reserved_t).take().is_none() {
                        return;
                    }
                    match result {
                        Ok(Outcome::Made(t)) => {
                            bus.publish_reserved(&topic, t.seq, "state", t.event_data());
                            if let Some(mut job) = lock(&summary_t).take() {
                                job["state"] = json!(t.to);
                                job["from"] = json!(t.from);
                                bus.publish("engine", "job", job);
                            }
                        }
                        _ => bus.release(&topic),
                    }
                },
            )
            .await
            .map_err(StateError::Db)?;
        match outcome {
            Outcome::Made(t) => Ok(t),
            Outcome::Refused(e) => Err(e),
        }
    }
}

/// `job_id`, `kind`, `project_id` and `parent_id` of a job, for the `engine` topic's `job`
/// event (`events.json#/$defs/JobData`).
fn job_summary(tx: &Transaction<'_>, id: &[u8; 16]) -> rusqlite::Result<Option<Value>> {
    let uuid = |b: Option<Vec<u8>>| {
        b.and_then(|b| <[u8; 16]>::try_from(b.as_slice()).ok())
            .map(|b| uuid_string(&b))
    };
    tx.query_row(
        "SELECT kind, project_id, parent_id FROM jobs WHERE id = ?1",
        [id.as_slice()],
        |r| {
            Ok(json!({
                "job_id": uuid_string(id),
                "kind": r.get::<_, String>(0)?,
                "project_id": uuid(r.get(1)?),
                "parent_id": uuid(r.get(2)?),
            }))
        },
    )
    .optional()
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Replays state events of `job/`, `run/` and `deployment/` topics from `state_transitions`
/// (§4.7), through its own read-only connection: replay runs synchronously under the event
/// bus's lock.
pub struct TransitionReplay {
    reader: Mutex<rusqlite::Connection>,
}

impl std::fmt::Debug for TransitionReplay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TransitionReplay")
    }
}

impl TransitionReplay {
    /// A replay source reading `database`.
    pub fn new(database: &Database) -> Result<Self, DbError> {
        Ok(Self {
            reader: Mutex::new(database.open_reader()?),
        })
    }

    fn parse(topic: &str) -> Option<(Entity, [u8; 16])> {
        Entity::ALL.iter().find_map(|e| {
            let id = topic.strip_prefix(e.topic_prefix()?)?;
            Some((*e, parse_uuid(id)?))
        })
    }
}

impl ReplaySource for TransitionReplay {
    fn owns(&self, topic: &str) -> bool {
        Self::parse(topic).is_some()
    }

    fn replay(&self, topic: &str, after_seq: u64, limit: usize) -> Vec<Event> {
        let Some((entity, id)) = Self::parse(topic) else {
            return Vec::new();
        };
        let conn = lock(&self.reader);
        let rows = conn
            .prepare_cached(
                "SELECT seq, at, from_state, to_state, reason FROM state_transitions
                 WHERE entity_type = ?1 AND entity_id = ?2 AND seq > ?3
                 ORDER BY seq LIMIT ?4",
            )
            .and_then(|mut stmt| {
                stmt.query_map(
                    rusqlite::params![
                        entity.as_str(),
                        id.as_slice(),
                        after_seq as i64,
                        limit as i64
                    ],
                    |r| {
                        Ok(Event {
                            topic: topic.to_owned(),
                            seq: r.get::<_, i64>(0)? as u64,
                            ts: r.get(1)?,
                            kind: "state".into(),
                            data: json!({
                                "state": r.get::<_, String>(3)?,
                                "from": r.get::<_, Option<String>>(2)?,
                                "reason": r.get::<_, Option<String>>(4)?,
                            }),
                            delivery: Delivery::State,
                        })
                    },
                )?
                .collect::<Result<Vec<_>, _>>()
            });
        match rows {
            Ok(events) => events,
            Err(e) => {
                tracing::error!(topic, "state replay failed: {e}");
                Vec::new()
            }
        }
    }

    fn last_seq(&self, topic: &str) -> u64 {
        let Some((entity, id)) = Self::parse(topic) else {
            return 0;
        };
        lock(&self.reader)
            .query_row(
                "SELECT COALESCE(MAX(seq), 0) FROM state_transitions
                 WHERE entity_type = ?1 AND entity_id = ?2",
                rusqlite::params![entity.as_str(), id.as_slice()],
                |r| r.get::<_, i64>(0),
            )
            .map_or(0, |n| n as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;
    use std::collections::BTreeSet;

    const CORR: [u8; 16] = [7; 16];

    #[test]
    fn every_transition_uses_known_states_and_leaves_no_terminal_state() {
        for e in Entity::ALL {
            let m = e.machine();
            for (from, to) in m.transitions {
                assert!(m.states.contains(from), "{}: {from}", e.as_str());
                assert!(m.states.contains(to), "{}: {to}", e.as_str());
                assert!(!m.is_terminal(from), "{}: {from} is terminal", e.as_str());
            }
            for s in m.initial.iter().chain(m.terminal) {
                assert!(m.states.contains(s), "{}: {s}", e.as_str());
            }
            // Every state is reachable from an initial state.
            let mut seen: BTreeSet<&str> = m.initial.iter().copied().collect();
            loop {
                let before = seen.len();
                for (f, t) in m.transitions {
                    if seen.contains(f) {
                        seen.insert(t);
                    }
                }
                if seen.len() == before {
                    break;
                }
            }
            let all: BTreeSet<&str> = m.states.iter().copied().collect();
            assert_eq!(seen, all, "{}: unreachable states", e.as_str());
        }
    }

    /// The `state IN (...)` list of `table` in the DDL.
    fn ddl_states(table: &str) -> Option<BTreeSet<String>> {
        let ddl = crate::db::MIGRATIONS[0].sql;
        let start = ddl.find(&format!("CREATE TABLE {table} ("))?;
        let body = &ddl[start..start + ddl[start..].find(") STRICT;")?];
        let check = body.find("state IN (").map(|i| &body[i + 10..])?;
        let list = &check[..check.find(')')?];
        Some(
            list.split(',')
                .map(|s| s.trim().trim_matches('\'').to_owned())
                .collect(),
        )
    }

    #[test]
    fn the_machines_match_the_schema() {
        for e in Entity::ALL {
            let ours: BTreeSet<String> =
                e.machine().states.iter().map(|s| (*s).to_owned()).collect();
            match ddl_states(e.table()) {
                Some(ddl) => assert_eq!(ours, ddl, "{}", e.table()),
                // pipeline_runs.state has no CHECK: the machine is the only rule.
                None => assert_eq!(e, Entity::PipelineRun),
            }
        }
    }

    #[test]
    fn some_spec_rules() {
        // A pending approval never holds a lock: approval comes before locking.
        assert!(DEPLOYMENT.allows("awaiting_approval", "locking"));
        assert!(!DEPLOYMENT.allows("locking", "awaiting_approval"));
        // Cancelling after activation isn't a clean cancel.
        assert!(!DEPLOYMENT.allows("activating", "cancelled"));
        assert!(DEPLOYMENT.allows("activating", "failed"));
        // A half-activated release is recovered, never left interrupted.
        assert!(!DEPLOYMENT.allows("activating", "interrupted"));
        assert!(DEPLOYMENT.allows("activating", "recovering"));
        // Jobs: retry only after a failure; timeouts and successes are final.
        assert!(JOB.allows("failed", "queued"));
        assert!(!JOB.allows("timed_out", "queued"));
        assert!(!JOB.allows("succeeded", "queued"));
        assert!(!APPROVAL.allows("consumed", "approved"));
    }

    fn job_row(id: [u8; 16]) -> impl FnOnce(&Transaction<'_>) -> rusqlite::Result<()> + Send {
        move |tx| {
            tx.execute(
                "INSERT INTO jobs (id, kind, state, input_hash, input, correlation_id, created_at)
                 VALUES (?1, 'test.job', 'queued', 'h', '{}', ?2, 't')",
                rusqlite::params![id.as_slice(), CORR.as_slice()],
            )
            .map(drop)
        }
    }

    async fn history(db: &Database, id: [u8; 16]) -> Vec<(Option<String>, String, i64)> {
        db.read(move |c| {
            c.prepare(
                "SELECT from_state, to_state, seq FROM state_transitions
                 WHERE entity_id = ?1 ORDER BY seq",
            )?
            .query_map([id.as_slice()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect()
        })
        .await
        .unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn transitions_are_checked_recorded_and_cached_together() {
        let t = TempDir::new("state-basic");
        let db = Arc::new(Database::open(t.path()).unwrap());
        let sm = StateMachines::new(Arc::clone(&db), None);
        let id = [1; 16];
        sm.create(Entity::Job, id, "queued", CORR, job_row(id))
            .await
            .unwrap();
        let t1 = sm
            .transition(Entity::Job, id, "running", None, CORR, |tx| {
                tx.execute(
                    "UPDATE jobs SET started_at = 's' WHERE id = X'01010101010101010101010101010101'",
                    [],
                )
                .map(drop)
            })
            .await
            .unwrap();
        assert_eq!(
            (t1.from.as_deref(), t1.to.as_str()),
            (Some("queued"), "running")
        );

        // Not allowed: nothing is written, not even the caller's changes.
        let e = sm
            .transition(Entity::Job, id, "queued", None, CORR, |tx| {
                tx.execute("UPDATE jobs SET checkpoint = 'x'", []).map(drop)
            })
            .await
            .unwrap_err();
        assert!(matches!(e, StateError::Invalid { .. }), "{e}");
        let (state, started, checkpoint): (String, Option<String>, Option<String>) = db
            .read(move |c| {
                c.query_row(
                    "SELECT state, started_at, checkpoint FROM jobs WHERE id = ?1",
                    [id.as_slice()],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
            })
            .await
            .unwrap();
        assert_eq!(
            (state.as_str(), started.as_deref(), checkpoint),
            ("running", Some("s"), None)
        );

        // A failing change rolls the transition back too.
        let e = sm
            .transition(Entity::Job, id, "succeeded", None, CORR, |tx| {
                tx.execute("UPDATE jobs SET result = 'not json'", [])
                    .map(drop)
            })
            .await
            .unwrap_err();
        assert!(matches!(e, StateError::Db(_)), "{e}");
        assert_eq!(history(&db, id).await.len(), 2);

        let e = sm
            .transition(Entity::Job, [9; 16], "running", None, CORR, |_| Ok(()))
            .await
            .unwrap_err();
        assert_eq!(RpcError::from(e).data["code"], "JOB_NOT_FOUND");
        assert!(
            sm.create(Entity::Job, [2; 16], "running", CORR, job_row([2; 16]))
                .await
                .is_err(),
            "jobs start queued"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn job_transitions_are_announced_on_the_engine_topic() {
        let t = TempDir::new("job-events");
        let db = Arc::new(Database::open(t.path()).unwrap());
        let bus = EventBus::with_sources("epoch-1".into(), vec![]);
        let mut live = bus.connect("c1");
        bus.subscribe("c1", &[("engine".to_owned(), None)]).unwrap();
        let sm = StateMachines::new(Arc::clone(&db), Some(Arc::clone(&bus)));
        let id = [4; 16];
        sm.create(Entity::Job, id, "queued", CORR, job_row(id))
            .await
            .unwrap();
        sm.transition(Entity::Job, id, "running", None, CORR, |_| Ok(()))
            .await
            .unwrap();
        // Refused: nothing announced.
        let _ = sm
            .transition(Entity::Job, id, "skipped", None, CORR, |_| Ok(()))
            .await;

        let job = uuid_string(&id);
        for (state, from) in [("queued", Value::Null), ("running", json!("queued"))] {
            let e = live.try_next().unwrap();
            assert_eq!((e.topic.as_str(), e.kind.as_str()), ("engine", "job"));
            assert_eq!(
                e.data,
                json!({
                    "job_id": job, "kind": "test.job", "state": state, "from": from,
                    "project_id": null, "parent_id": null,
                })
            );
        }
        assert!(live.try_next().is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn state_events_follow_the_commit_and_replay_after_a_restart() {
        let t = TempDir::new("state-events");
        let db = Arc::new(Database::open(t.path()).unwrap());
        let id = [3; 16];
        let topic = Entity::Job.topic(&id).unwrap();

        // First engine run.
        let bus = EventBus::with_sources(
            "epoch-1".into(),
            vec![Arc::new(TransitionReplay::new(&db).unwrap())],
        );
        let mut live = bus.connect("c1");
        bus.subscribe("c1", &[(topic.clone(), None)]).unwrap();
        let sm = StateMachines::new(Arc::clone(&db), Some(Arc::clone(&bus)));
        sm.create(Entity::Job, id, "queued", CORR, job_row(id))
            .await
            .unwrap();
        bus.log_line(&topic, json!("compiling"));
        bus.flush_logs();
        sm.transition(Entity::Job, id, "running", None, CORR, |_| Ok(()))
            .await
            .unwrap();
        // A refused transition publishes nothing and leaves a seq hole at most.
        let _ = sm
            .transition(Entity::Job, id, "skipped", None, CORR, |_| Ok(()))
            .await;
        let got: Vec<(u64, String)> = (0..3)
            .map(|_| {
                let e = live.try_next().unwrap();
                (e.seq, e.kind)
            })
            .collect();
        assert_eq!(
            got,
            [(1, "state".into()), (2, "log".into()), (3, "state".into())]
        );
        assert!(live.try_next().is_none());
        assert_eq!(
            history(&db, id).await,
            [
                (None, "queued".into(), 1),
                (Some("queued".into()), "running".into(), 3)
            ]
        );
        drop(live);
        drop(bus);

        // After a restart: a new epoch, the same seqs for state events, and new ones continue.
        let bus = EventBus::with_sources(
            "epoch-2".into(),
            vec![Arc::new(TransitionReplay::new(&db).unwrap())],
        );
        let mut s = bus.connect("c2");
        let r = bus.subscribe("c2", &[(topic.clone(), Some(0))]).unwrap();
        assert_eq!((r[0].replayed, r[0].last_seq, r[0].complete), (2, 3, true));
        let a = s.try_next().unwrap();
        let b = s.try_next().unwrap();
        assert_eq!((a.seq, a.data["state"].clone()), (1, json!("queued")));
        assert_eq!((b.seq, b.data["state"].clone()), (3, json!("running")));
        let sm = StateMachines::new(Arc::clone(&db), Some(Arc::clone(&bus)));
        let t4 = sm
            .transition(
                Entity::Job,
                id,
                "succeeded",
                Some("done".into()),
                CORR,
                |_| Ok(()),
            )
            .await
            .unwrap();
        assert_eq!(t4.seq, 4);
        let c = s.try_next().unwrap();
        assert_eq!((c.seq, c.data["reason"].clone()), (4, json!("done")));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn logs_wait_for_a_reserved_state_event() {
        let bus = EventBus::new("e".into());
        let mut s = bus.connect("c");
        bus.subscribe("c", &[("job/x".into(), None)]).unwrap();
        let seq = bus.reserve("job/x");
        for i in 0..300 {
            bus.log_line("job/x", json!(i));
        }
        bus.flush_logs();
        assert!(s.try_next().is_none(), "logs wait for the reserved event");
        bus.publish_reserved("job/x", seq, "state", json!({"state": "running"}));
        bus.flush_logs();
        let order: Vec<u64> = std::iter::from_fn(|| s.try_next()).map(|e| e.seq).collect();
        assert_eq!(order, [1, 2]);
        // A released reservation leaves a hole and lets logs go.
        let _ = bus.reserve("job/x");
        bus.log_line("job/x", json!("after"));
        bus.release("job/x");
        bus.flush_logs();
        assert_eq!(s.try_next().map(|e| e.seq), Some(4));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn approvals_and_change_plans_have_no_topic() {
        assert!(Entity::Approval.topic(&[1; 16]).is_none());
        assert!(Entity::ChangePlan.topic(&[1; 16]).is_none());
        assert_eq!(
            Entity::Deployment.topic(&[0; 16]).as_deref(),
            Some("deployment/00000000-0000-0000-0000-000000000000")
        );
    }
}
