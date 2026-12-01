//! Jobs: persisted, scheduled, cancellable (Engine Spec §6.1–6.2, §4.8; backlog E06-01).
//!
//! - **Row before work:** [`Scheduler::submit`] writes the `jobs` row (state `queued`, through
//!   the state machines, E06-02) before anything runs. The job's ID is the request's
//!   `operation_id`; submitting the same ID again returns the existing job, and reusing it for
//!   different work is refused (`VALIDATION_SCHEMA`, `details.reason =
//!   "operation_id_reused"`).
//! - **Limits (§6.2):** each job kind names the [`Resource`]s it holds while running. The
//!   scheduler starts a queued job only when every one of them has a free slot. Within each
//!   resource it is first come, first served: a job waiting for a resource isn't overtaken by
//!   later jobs that need it. Deployments and recovery are *urgent* and go ahead of the rest.
//!   The limits are the §6.2 defaults until Settings can change them (E09-06).
//! - **Lifecycle:** a job holds a unit of lifecycle work from submission, so *Finish jobs then
//!   quit* waits for queued jobs too. Submissions are refused unless the engine is `ready`.
//!   At `stopping`, queued jobs stay `queued` in the database (restart recovery, E06-04, picks
//!   them up) and running jobs are asked to cancel safely; a job stopped that way becomes
//!   `interrupted`, so the user can resume it.
//! - **Cancellation (§4.8):** [`Scheduler::cancel`] answers at once with the job's state. A
//!   queued job is cancelled immediately; a running one goes to `cancelling` and its
//!   [`CancelToken`] is cancelled; the runner stops at its next safe point and the job ends
//!   `cancelled`. The final state arrives as an event on `job/<id>`.
//!
//! No real job kind exists yet: the first ones (discovery, pipeline runs) register their
//! [`JobRunner`]s in their own stories. Timeouts and retries come with E06-03.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, Weak};

use serde_json::{Map, Value, json};

use crate::cancel::{CancelReason, CancelToken};
use crate::canonical::canonical_json;
use crate::db::{Database, DbError};
use crate::events::EventBus;
use crate::idempotency::input_hash;
use crate::instance::now_utc_millis;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::{parse_uuid, uuid_string};
use crate::lifecycle::{Lifecycle, State as EngineState, WorkGuard};
use crate::state::{Entity, StateError, StateMachines};

/// Something a running job holds a slot of (§6.2).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Resource {
    /// Container steps, across all projects.
    ContainerSteps,
    /// Pipeline runs of one project.
    PipelineRuns([u8; 16]),
    /// Deployments to one environment.
    Deployments([u8; 16]),
    /// SSH connections to one server.
    SshConnections([u8; 16]),
    /// Git network operations.
    GitNetwork,
    /// Discovery runs.
    Discovery,
}

/// Slots per resource (§6.2 defaults).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    /// Container steps across all projects: `max(1, logical CPUs / 2)`.
    pub container_steps: usize,
    /// Pipeline runs per project.
    pub pipeline_runs_per_project: usize,
    /// Deployments per environment.
    pub deployments_per_environment: usize,
    /// SSH connections per server.
    pub ssh_per_server: usize,
    /// Git network operations.
    pub git_network: usize,
    /// Discovery runs.
    pub discovery: usize,
}

impl Default for Limits {
    fn default() -> Self {
        let cpus = std::thread::available_parallelism().map_or(1, usize::from);
        Self {
            container_steps: (cpus / 2).max(1),
            pipeline_runs_per_project: 1,
            deployments_per_environment: 1,
            ssh_per_server: 2,
            git_network: 4,
            discovery: 2,
        }
    }
}

impl Limits {
    /// Slots of `r`.
    pub fn of(&self, r: &Resource) -> usize {
        match r {
            Resource::ContainerSteps => self.container_steps,
            Resource::PipelineRuns(_) => self.pipeline_runs_per_project,
            Resource::Deployments(_) => self.deployments_per_environment,
            Resource::SshConnections(_) => self.ssh_per_server,
            Resource::GitNetwork => self.git_network,
            Resource::Discovery => self.discovery,
        }
    }
}

/// A job to start.
#[derive(Debug, Clone)]
pub struct Submission {
    /// The job ID: the request's `operation_id`.
    pub id: [u8; 16],
    /// Job kind (a registered [`JobRunner`]).
    pub kind: String,
    /// Validated input; never secrets.
    pub input: Map<String, Value>,
    /// The project, if any.
    pub project_id: Option<[u8; 16]>,
    /// The environment, if any.
    pub environment_id: Option<[u8; 16]>,
    /// The parent job (steps of a run).
    pub parent_id: Option<[u8; 16]>,
    /// The request's correlation ID.
    pub correlation_id: [u8; 16],
}

/// What a runner gets.
#[derive(Debug, Clone)]
pub struct JobContext {
    /// The job ID.
    pub id: [u8; 16],
    /// Its input.
    pub input: Map<String, Value>,
    /// Its project.
    pub project_id: Option<[u8; 16]>,
    /// Cancelled by `job.cancel` (reason `user`) or at shutdown (`shutdown`). Check it at
    /// safe points ([`CancelToken::checkpoint`]).
    pub token: CancelToken,
    bus: Option<Arc<EventBus>>,
}

impl JobContext {
    /// The job's event topic.
    pub fn topic(&self) -> String {
        format!("job/{}", uuid_string(&self.id))
    }

    /// Publishes a `progress` event (`step`, `percent`, `message`, §4.7).
    pub fn progress(&self, data: Value) {
        if let Some(bus) = &self.bus {
            bus.publish(&self.topic(), "progress", data);
        }
    }
}

/// A boxed job future.
pub type JobFuture = Pin<Box<dyn Future<Output = Result<Value, RpcError>> + Send>>;

/// Runs one kind of job.
pub trait JobRunner: Send + Sync + 'static {
    /// The kind it runs (`jobs.kind`).
    fn kind(&self) -> &'static str;
    /// What a job of this kind holds while running.
    fn resources(&self, job: &Submission) -> Vec<Resource>;
    /// Deployments and recovery go ahead of other work (§6.2).
    fn urgent(&self) -> bool {
        false
    }
    /// Does the work. Its `Ok` value is the job's result.
    fn run(&self, ctx: JobContext) -> JobFuture;
}

struct Queued {
    submission: Submission,
    resources: Vec<Resource>,
    urgent: bool,
    guard: WorkGuard,
}

struct Running {
    token: CancelToken,
}

#[derive(Default)]
struct Board {
    queue: Vec<Queued>,
    running: HashMap<[u8; 16], Running>,
    used: HashMap<Resource, usize>,
}

/// Persists and schedules jobs (see the module docs).
pub struct Scheduler {
    database: Arc<Database>,
    machines: StateMachines,
    lifecycle: Arc<Lifecycle>,
    bus: Option<Arc<EventBus>>,
    runners: HashMap<&'static str, Arc<dyn JobRunner>>,
    limits: Limits,
    board: Mutex<Board>,
    me: Weak<Scheduler>,
}

impl std::fmt::Debug for Scheduler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scheduler")
            .field("kinds", &self.runners.keys().collect::<Vec<_>>())
            .field("limits", &self.limits)
            .finish()
    }
}

fn db_error(e: DbError) -> RpcError {
    RpcError::veltrix(e.code(), e.to_string(), json!({}))
}

fn error_json(e: &RpcError) -> Value {
    json!({ "code": e.code, "message": e.message, "data": e.data })
}

impl Scheduler {
    /// A scheduler for `runners`. At `stopping` it lets go of queued jobs (they stay queued
    /// in the database); call it from inside the Tokio runtime.
    pub fn new(
        database: Arc<Database>,
        lifecycle: Arc<Lifecycle>,
        bus: Option<Arc<EventBus>>,
        runners: Vec<Arc<dyn JobRunner>>,
        limits: Limits,
    ) -> Arc<Self> {
        let scheduler = Arc::new_cyclic(|me| Self {
            machines: StateMachines::new(Arc::clone(&database), bus.clone()),
            database,
            lifecycle: Arc::clone(&lifecycle),
            bus,
            runners: runners.into_iter().map(|r| (r.kind(), r)).collect(),
            limits,
            board: Mutex::new(Board::default()),
            me: me.clone(),
        });
        let me = Arc::downgrade(&scheduler);
        let mut states = lifecycle.subscribe();
        tokio::spawn(async move {
            if states
                .wait_for(|s| *s == EngineState::Stopping)
                .await
                .is_ok()
                && let Some(s) = me.upgrade()
            {
                // Dropping them releases their lifecycle work; their rows stay `queued`.
                let left = std::mem::take(&mut s.board().queue);
                if !left.is_empty() {
                    tracing::info!(queued = left.len(), "stopping; queued jobs stay queued");
                }
            }
        });
        scheduler
    }

    fn board(&self) -> std::sync::MutexGuard<'_, Board> {
        self.board
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Persists and queues a job; returns its ID and state. The same `id` again returns the
    /// existing job.
    pub async fn submit(&self, s: Submission) -> Result<(String, String), RpcError> {
        let runner = self.runners.get(s.kind.as_str()).cloned().ok_or_else(|| {
            RpcError::veltrix(
                "ENGINE_INTERNAL",
                format!("no runner for job kind {}", s.kind),
                json!({}),
            )
        })?;
        let hash = input_hash(&s.input);
        if let Some(existing) = self.existing(&s, &hash).await? {
            return Ok(existing);
        }
        let guard = self.lifecycle.begin_work()?;
        let (id, kind, input, parent, project, env, corr) = (
            s.id,
            s.kind.clone(),
            canonical_json(&Value::Object(s.input.clone())),
            s.parent_id,
            s.project_id,
            s.environment_id,
            s.correlation_id,
        );
        let created = self
            .machines
            .create(Entity::Job, s.id, "queued", s.correlation_id, move |tx| {
                tx.execute(
                    "INSERT INTO jobs (id, kind, parent_id, project_id, environment_id, state,
                       input_hash, input, correlation_id, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, 'queued', ?6, ?7, ?8, ?9)",
                    rusqlite::params![
                        id.as_slice(),
                        kind,
                        parent.as_ref().map(|p| p.as_slice()),
                        project.as_ref().map(|p| p.as_slice()),
                        env.as_ref().map(|p| p.as_slice()),
                        hash,
                        input,
                        corr.as_slice(),
                        now_utc_millis(),
                    ],
                )
                .map(drop)
            })
            .await;
        if let Err(e) = created {
            // Submitted twice at the same moment: the other one won.
            if let Some(existing) = self.existing(&s, &input_hash(&s.input)).await? {
                return Ok(existing);
            }
            return Err(e.into());
        }
        let resources = runner.resources(&s);
        self.board().queue.push(Queued {
            submission: s.clone(),
            resources,
            urgent: runner.urgent(),
            guard,
        });
        self.dispatch();
        let state = self.get(s.id).await?.map_or_else(
            || "queued".to_owned(),
            |j| j["state"].as_str().unwrap_or("queued").to_owned(),
        );
        Ok((uuid_string(&s.id), state))
    }

    /// The job with `s.id`, if it exists: refused if it was submitted for other work.
    async fn existing(
        &self,
        s: &Submission,
        hash: &str,
    ) -> Result<Option<(String, String)>, RpcError> {
        let id = s.id;
        let row: Option<(String, String, String)> = self
            .database
            .read(move |c| {
                use rusqlite::OptionalExtension;
                c.query_row(
                    "SELECT kind, input_hash, state FROM jobs WHERE id = ?1",
                    [id.as_slice()],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
            })
            .await
            .map_err(db_error)?;
        match row {
            None => Ok(None),
            Some((kind, h, state)) if kind == s.kind && h == hash => {
                Ok(Some((uuid_string(&s.id), state)))
            }
            Some(_) => Err(RpcError::veltrix(
                "VALIDATION_SCHEMA",
                "this operation_id was already used for different work",
                json!({ "reason": "operation_id_reused" }),
            )),
        }
    }

    /// Starts every queued job that can run now.
    fn dispatch(&self) {
        // Nothing new starts once the engine is stopping: queued jobs stay queued.
        if self.lifecycle.state() == EngineState::Stopping {
            return;
        }
        let mut starts = Vec::new();
        {
            let mut board = self.board();
            // Urgent first, then in submission order (a stable sort keeps the order).
            board.queue.sort_by_key(|q| !q.urgent);
            let mut waiting_for: Vec<Resource> = Vec::new();
            let mut i = 0;
            while i < board.queue.len() {
                let q = &board.queue[i];
                let blocked = q.resources.iter().any(|r| waiting_for.contains(r));
                let free = q
                    .resources
                    .iter()
                    .all(|r| board.used.get(r).copied().unwrap_or(0) < self.limits.of(r));
                if !blocked && free {
                    let q = board.queue.remove(i);
                    for r in &q.resources {
                        *board.used.entry(r.clone()).or_default() += 1;
                    }
                    let token = q.guard.token().child();
                    board.running.insert(
                        q.submission.id,
                        Running {
                            token: token.clone(),
                        },
                    );
                    starts.push((q, token));
                } else {
                    // First come, first served within each resource.
                    waiting_for.extend(q.resources.iter().cloned());
                    i += 1;
                }
            }
        }
        for (q, token) in starts {
            if let Some(me) = self.me.upgrade() {
                tokio::spawn(async move { me.run(q, token).await });
            }
        }
    }

    async fn run(self: Arc<Self>, q: Queued, token: CancelToken) {
        let id = q.submission.id;
        let corr = q.submission.correlation_id;
        let runner = self.runners.get(q.submission.kind.as_str()).cloned();
        let started = if token.is_cancelled() {
            Err(())
        } else {
            let now = now_utc_millis();
            self.machines
                .transition(Entity::Job, id, "running", None, corr, move |tx| {
                    tx.execute(
                        "UPDATE jobs SET started_at = ?1 WHERE id = ?2",
                        rusqlite::params![now, id.as_slice()],
                    )
                    .map(drop)
                })
                .await
                .map(drop)
                .map_err(|e| tracing::warn!(job = %uuid_string(&id), "can't start job: {e}"))
        };
        let outcome = match (started, runner) {
            (Ok(()), Some(runner)) => Some(
                runner
                    .run(JobContext {
                        id,
                        input: q.submission.input.clone(),
                        project_id: q.submission.project_id,
                        token: token.clone(),
                        bus: self.bus.clone(),
                    })
                    .await,
            ),
            _ => None,
        };
        self.finish(id, corr, &token, outcome).await;

        {
            let mut board = self.board();
            board.running.remove(&id);
            for r in &q.resources {
                if let Some(n) = board.used.get_mut(r) {
                    *n = n.saturating_sub(1);
                }
            }
        }
        drop(q.guard);
        self.dispatch();
    }

    /// Records how a job ended.
    async fn finish(
        &self,
        id: [u8; 16],
        corr: [u8; 16],
        token: &CancelToken,
        outcome: Option<Result<Value, RpcError>>,
    ) {
        let now = now_utc_millis();
        let finished = move |result: Option<String>, error: Option<String>| {
            let now = now.clone();
            move |tx: &rusqlite::Transaction<'_>| {
                tx.execute(
                    "UPDATE jobs SET finished_at = ?1, result = ?2, error = ?3 WHERE id = ?4",
                    rusqlite::params![now, result, error, id.as_slice()],
                )
                .map(drop)
            }
        };
        let current = self.state_of(id).await;
        let done = match (token.reason(), outcome) {
            // Never started because the engine is stopping: it stays queued for restart
            // recovery.
            (Some(CancelReason::Shutdown), None) if current.as_deref() == Some("queued") => {
                return;
            }
            // Cancelled before it started.
            (Some(_), None) if current.as_deref() == Some("queued") => {
                self.machines
                    .transition(
                        Entity::Job,
                        id,
                        "cancelled",
                        None,
                        corr,
                        finished(None, None),
                    )
                    .await
            }
            // Stopped at shutdown: resumable.
            (Some(CancelReason::Shutdown), _) => {
                self.machines
                    .transition(
                        Entity::Job,
                        id,
                        "interrupted",
                        Some("shutdown".into()),
                        corr,
                        |_| Ok(()),
                    )
                    .await
            }
            (Some(CancelReason::Timeout), _) => {
                self.machines
                    .transition(
                        Entity::Job,
                        id,
                        "timed_out",
                        None,
                        corr,
                        finished(None, None),
                    )
                    .await
            }
            (Some(CancelReason::User), _) => {
                if current.as_deref() == Some("running") {
                    let _ = self
                        .machines
                        .transition(Entity::Job, id, "cancelling", None, corr, |_| Ok(()))
                        .await;
                }
                self.machines
                    .transition(
                        Entity::Job,
                        id,
                        "cancelled",
                        None,
                        corr,
                        finished(None, None),
                    )
                    .await
            }
            (None, Some(Ok(result))) => {
                self.machines
                    .transition(
                        Entity::Job,
                        id,
                        "succeeded",
                        None,
                        corr,
                        finished(Some(result.to_string()), None),
                    )
                    .await
            }
            (None, Some(Err(e))) => {
                self.machines
                    .transition(
                        Entity::Job,
                        id,
                        "failed",
                        Some(e.data["code"].as_str().unwrap_or_default().to_owned()),
                        corr,
                        finished(None, Some(error_json(&e).to_string())),
                    )
                    .await
            }
            // Couldn't start (logged above), or no runner: fail it.
            (None, None) => {
                let e = RpcError::veltrix("ENGINE_INTERNAL", "the job couldn't start", json!({}));
                let to = if current.as_deref() == Some("queued") {
                    "cancelled"
                } else {
                    "failed"
                };
                self.machines
                    .transition(
                        Entity::Job,
                        id,
                        to,
                        None,
                        corr,
                        finished(None, Some(error_json(&e).to_string())),
                    )
                    .await
            }
        };
        if let Err(e) = done {
            tracing::error!(job = %uuid_string(&id), "can't record how the job ended: {e}");
        }
    }

    async fn state_of(&self, id: [u8; 16]) -> Option<String> {
        self.database
            .read(move |c| {
                use rusqlite::OptionalExtension;
                c.query_row(
                    "SELECT state FROM jobs WHERE id = ?1",
                    [id.as_slice()],
                    |r| r.get(0),
                )
                .optional()
            })
            .await
            .ok()
            .flatten()
    }

    /// `job.cancel`: asks the job to cancel and answers with its state at once.
    pub async fn cancel(&self, id: [u8; 16], corr: [u8; 16]) -> Result<String, RpcError> {
        let queued = {
            let mut board = self.board();
            if let Some(r) = board.running.get(&id) {
                r.token.cancel(CancelReason::User);
                None
            } else {
                board
                    .queue
                    .iter()
                    .position(|q| q.submission.id == id)
                    .map(|i| board.queue.remove(i))
            }
        };
        if let Some(q) = queued {
            let now = now_utc_millis();
            let t = self
                .machines
                .transition(Entity::Job, id, "cancelled", None, corr, move |tx| {
                    tx.execute(
                        "UPDATE jobs SET finished_at = ?1 WHERE id = ?2",
                        rusqlite::params![now, id.as_slice()],
                    )
                    .map(drop)
                })
                .await;
            drop(q.guard);
            return Ok(t?.to);
        }
        let state = self
            .state_of(id)
            .await
            .ok_or_else(|| RpcError::from(StateError::NotFound(Entity::Job, id)))?;
        if state == "running" {
            // The runner may finish first; then the job keeps its final state.
            if let Ok(t) = self
                .machines
                .transition(Entity::Job, id, "cancelling", None, corr, |_| Ok(()))
                .await
            {
                return Ok(t.to);
            }
            return Ok(self.state_of(id).await.unwrap_or(state));
        }
        Ok(state)
    }

    /// `job.get`: the job's record, or `None`.
    pub async fn get(&self, id: [u8; 16]) -> Result<Option<Value>, RpcError> {
        self.database
            .read(move |c| {
                use rusqlite::OptionalExtension;
                c.query_row(
                    &format!("SELECT {JOB_COLUMNS} FROM jobs WHERE id = ?1"),
                    [id.as_slice()],
                    job_json,
                )
                .optional()
            })
            .await
            .map_err(db_error)
    }

    /// `job.list`: jobs newest first, with the next page's `before_job_id`.
    pub async fn list(&self, filter: ListFilter) -> Result<(Vec<Value>, Option<String>), RpcError> {
        let limit = filter.limit.clamp(1, 200);
        let rows = self
            .database
            .read(move |c| {
                let mut sql = format!("SELECT {JOB_COLUMNS} FROM jobs WHERE 1 = 1");
                let mut args: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
                if !filter.states.is_empty() {
                    let marks = vec!["?"; filter.states.len()].join(", ");
                    sql.push_str(&format!(" AND state IN ({marks})"));
                    for s in filter.states {
                        args.push(Box::new(s));
                    }
                }
                if let Some(k) = filter.kind {
                    sql.push_str(" AND kind = ?");
                    args.push(Box::new(k));
                }
                if let Some(p) = filter.project_id {
                    sql.push_str(" AND project_id = ?");
                    args.push(Box::new(p.to_vec()));
                }
                // IDs are UUIDv7: ordering by ID is ordering by creation.
                if let Some(b) = filter.before {
                    sql.push_str(" AND id < ?");
                    args.push(Box::new(b.to_vec()));
                }
                sql.push_str(" ORDER BY id DESC LIMIT ?");
                args.push(Box::new(limit as i64 + 1));
                let params: Vec<&dyn rusqlite::ToSql> = args.iter().map(|a| a.as_ref()).collect();
                c.prepare(&sql)?
                    .query_map(params.as_slice(), job_json)?
                    .collect::<Result<Vec<_>, _>>()
            })
            .await
            .map_err(db_error)?;
        let mut rows = rows;
        let next = if rows.len() > limit as usize {
            rows.truncate(limit as usize);
            rows.last()
                .and_then(|j| j["job_id"].as_str())
                .map(str::to_owned)
        } else {
            None
        };
        Ok((rows, next))
    }
}

/// `job.list` filters.
#[derive(Debug, Clone, Default)]
pub struct ListFilter {
    /// Only these states.
    pub states: Vec<String>,
    /// Only this kind.
    pub kind: Option<String>,
    /// Only this project.
    pub project_id: Option<[u8; 16]>,
    /// Older than this job.
    pub before: Option<[u8; 16]>,
    /// At most this many (1–200).
    pub limit: u32,
}

const JOB_COLUMNS: &str = "id, kind, state, parent_id, project_id, attempt, correlation_id, \
                           created_at, started_at, finished_at, result, error";

fn job_json(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let uuid = |b: Option<Vec<u8>>| {
        b.and_then(|b| <[u8; 16]>::try_from(b).ok())
            .map(|b| uuid_string(&b))
    };
    let parsed = |t: Option<String>| {
        t.and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .unwrap_or(Value::Null)
    };
    Ok(json!({
        "job_id": uuid(r.get(0)?),
        "kind": r.get::<_, String>(1)?,
        "state": r.get::<_, String>(2)?,
        "parent_id": uuid(r.get(3)?),
        "project_id": uuid(r.get(4)?),
        "attempt": r.get::<_, i64>(5)?,
        "correlation_id": uuid(r.get(6)?),
        "created_at": r.get::<_, String>(7)?,
        "started_at": r.get::<_, Option<String>>(8)?,
        "finished_at": r.get::<_, Option<String>>(9)?,
        "result": parsed(r.get(10)?),
        "error": parsed(r.get(11)?),
    }))
}

/// Parses a `job_id` from an operation's input.
pub fn job_id_of(input: &Map<String, Value>) -> Result<[u8; 16], RpcError> {
    input
        .get("job_id")
        .and_then(Value::as_str)
        .and_then(parse_uuid)
        .ok_or_else(|| {
            RpcError::invalid_params(
                "job_id must be a UUID",
                &[("/input/job_id".into(), "must be a lowercase UUID".into())],
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;
    use tokio::sync::Notify;

    const CORR: [u8; 16] = [0xc0; 16];

    /// A runner whose jobs wait to be released, record their start order, and stop when
    /// cancelled (a safe point).
    struct Gated {
        kind: &'static str,
        resources: Vec<Resource>,
        urgent: bool,
        release: Arc<Notify>,
        started: Arc<Mutex<Vec<[u8; 16]>>>,
        fail: bool,
    }

    impl JobRunner for Gated {
        fn kind(&self) -> &'static str {
            self.kind
        }
        fn resources(&self, _: &Submission) -> Vec<Resource> {
            self.resources.clone()
        }
        fn urgent(&self) -> bool {
            self.urgent
        }
        fn run(&self, ctx: JobContext) -> JobFuture {
            let (release, started, fail) = (
                Arc::clone(&self.release),
                Arc::clone(&self.started),
                self.fail,
            );
            Box::pin(async move {
                started.lock().unwrap().push(ctx.id);
                ctx.progress(json!({ "step": "work" }));
                tokio::select! {
                    _ = release.notified() => {}
                    reason = ctx.token.cancelled() => {
                        return Err(crate::cancel::Cancelled { reason }.into());
                    }
                }
                if fail {
                    return Err(RpcError::veltrix("JOB_TIMEOUT", "boom", json!({})));
                }
                Ok(json!({ "n": ctx.input.get("n").cloned().unwrap_or_default() }))
            })
        }
    }

    struct Setup {
        _t: TempDir,
        lifecycle: Arc<Lifecycle>,
        scheduler: Arc<Scheduler>,
        release: HashMap<&'static str, Arc<Notify>>,
        started: Arc<Mutex<Vec<[u8; 16]>>>,
    }

    fn setup(
        name: &str,
        kinds: &[(&'static str, Vec<Resource>, bool, bool)],
        limits: Limits,
    ) -> Setup {
        let t = TempDir::new(name);
        let db = Arc::new(Database::open(t.path()).unwrap());
        let lifecycle = Lifecycle::new();
        lifecycle.mark_ready();
        let started = Arc::new(Mutex::new(Vec::new()));
        let mut release = HashMap::new();
        let runners: Vec<Arc<dyn JobRunner>> = kinds
            .iter()
            .map(|(kind, resources, urgent, fail)| {
                let n = Arc::new(Notify::new());
                release.insert(*kind, Arc::clone(&n));
                Arc::new(Gated {
                    kind,
                    resources: resources.clone(),
                    urgent: *urgent,
                    release: n,
                    started: Arc::clone(&started),
                    fail: *fail,
                }) as Arc<dyn JobRunner>
            })
            .collect();
        let scheduler = Scheduler::new(db, Arc::clone(&lifecycle), None, runners, limits);
        Setup {
            _t: t,
            lifecycle,
            scheduler,
            release,
            started,
        }
    }

    fn sub(id: u8, kind: &str, n: i64) -> Submission {
        Submission {
            id: [id; 16],
            kind: kind.into(),
            input: json!({ "n": n }).as_object().cloned().unwrap(),
            project_id: None,
            environment_id: None,
            parent_id: None,
            correlation_id: CORR,
        }
    }

    async fn state(s: &Setup, id: u8) -> String {
        s.scheduler.get([id; 16]).await.unwrap().unwrap()["state"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    async fn wait_for(s: &Setup, id: u8, want: &str) {
        for _ in 0..500 {
            if state(s, id).await == want {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("job {id} is {}, not {want}", state(s, id).await);
    }

    fn one_slot() -> Limits {
        Limits {
            discovery: 1,
            ..Limits::default()
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_job_is_persisted_then_run_and_its_result_kept() {
        let s = setup(
            "jobs-run",
            &[("t.disc", vec![Resource::Discovery], false, false)],
            Limits::default(),
        );
        let (id, st) = s.scheduler.submit(sub(1, "t.disc", 7)).await.unwrap();
        assert_eq!(id, uuid_string(&[1; 16]));
        assert!(st == "queued" || st == "running", "{st}");
        wait_for(&s, 1, "running").await;
        assert_eq!(s.lifecycle.active_work(), 1, "a job is lifecycle work");
        s.release["t.disc"].notify_one();
        wait_for(&s, 1, "succeeded").await;
        let job = s.scheduler.get([1; 16]).await.unwrap().unwrap();
        assert_eq!(job["result"], json!({ "n": 7 }));
        assert!(job["started_at"].is_string() && job["finished_at"].is_string());
        assert_eq!(s.lifecycle.active_work(), 0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_same_operation_id_returns_the_existing_job() {
        let s = setup(
            "jobs-dup",
            &[("t.disc", vec![Resource::Discovery], false, false)],
            Limits::default(),
        );
        s.scheduler.submit(sub(1, "t.disc", 1)).await.unwrap();
        let (id, _) = s.scheduler.submit(sub(1, "t.disc", 1)).await.unwrap();
        assert_eq!(id, uuid_string(&[1; 16]));
        let e = s.scheduler.submit(sub(1, "t.disc", 2)).await.unwrap_err();
        assert_eq!(e.data["details"]["reason"], "operation_id_reused");
        s.release["t.disc"].notify_one();
        wait_for(&s, 1, "succeeded").await;
        assert_eq!(s.started.lock().unwrap().len(), 1, "ran once");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn limits_hold_and_each_resource_is_first_come_first_served() {
        let s = setup(
            "jobs-limits",
            &[
                ("t.disc", vec![Resource::Discovery], false, false),
                ("t.git", vec![Resource::GitNetwork], false, false),
            ],
            one_slot(),
        );
        for id in 1..=3 {
            s.scheduler
                .submit(sub(id, "t.disc", id.into()))
                .await
                .unwrap();
        }
        // A job for another resource isn't held up by the discovery queue.
        s.scheduler.submit(sub(9, "t.git", 0)).await.unwrap();
        wait_for(&s, 1, "running").await;
        wait_for(&s, 9, "running").await;
        assert_eq!(state(&s, 2).await, "queued");
        assert_eq!(state(&s, 3).await, "queued");
        for next in [2, 3] {
            s.release["t.disc"].notify_one();
            wait_for(&s, next, "running").await;
        }
        s.release["t.disc"].notify_one();
        s.release["t.git"].notify_one();
        wait_for(&s, 3, "succeeded").await;
        let order: Vec<u8> = s.started.lock().unwrap().iter().map(|id| id[0]).collect();
        let disc: Vec<u8> = order.into_iter().filter(|i| *i != 9).collect();
        assert_eq!(disc, [1, 2, 3]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_waiting_job_isnt_overtaken_on_its_resource() {
        // Job 2 needs discovery and git; job 3 needs only git. While 2 waits for discovery,
        // 3 must not take git ahead of it.
        let s = setup(
            "jobs-fifo",
            &[
                ("t.disc", vec![Resource::Discovery], false, false),
                (
                    "t.both",
                    vec![Resource::Discovery, Resource::GitNetwork],
                    false,
                    false,
                ),
                ("t.git", vec![Resource::GitNetwork], false, false),
            ],
            Limits {
                discovery: 1,
                git_network: 1,
                ..Limits::default()
            },
        );
        s.scheduler.submit(sub(1, "t.disc", 0)).await.unwrap();
        wait_for(&s, 1, "running").await;
        s.scheduler.submit(sub(2, "t.both", 0)).await.unwrap();
        s.scheduler.submit(sub(3, "t.git", 0)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(state(&s, 3).await, "queued", "3 waits behind 2 for git");
        s.release["t.disc"].notify_one();
        wait_for(&s, 2, "running").await;
        s.release["t.both"].notify_one();
        wait_for(&s, 3, "running").await;
        s.release["t.git"].notify_one();
        wait_for(&s, 3, "succeeded").await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn urgent_jobs_go_first() {
        let s = setup(
            "jobs-urgent",
            &[
                ("t.build", vec![Resource::ContainerSteps], false, false),
                ("t.deploy", vec![Resource::ContainerSteps], true, false),
            ],
            Limits {
                container_steps: 1,
                ..Limits::default()
            },
        );
        s.scheduler.submit(sub(1, "t.build", 0)).await.unwrap();
        wait_for(&s, 1, "running").await;
        s.scheduler.submit(sub(2, "t.build", 0)).await.unwrap();
        s.scheduler.submit(sub(3, "t.deploy", 0)).await.unwrap();
        s.release["t.build"].notify_one();
        wait_for(&s, 3, "running").await;
        assert_eq!(state(&s, 2).await, "queued");
        s.release["t.deploy"].notify_one();
        wait_for(&s, 2, "running").await;
        s.release["t.build"].notify_one();
        wait_for(&s, 2, "succeeded").await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cancelling_queued_and_running_jobs() {
        let s = setup(
            "jobs-cancel",
            &[("t.disc", vec![Resource::Discovery], false, false)],
            one_slot(),
        );
        s.scheduler.submit(sub(1, "t.disc", 0)).await.unwrap();
        s.scheduler.submit(sub(2, "t.disc", 0)).await.unwrap();
        wait_for(&s, 1, "running").await;
        // Queued: cancelled at once, and never runs.
        assert_eq!(
            s.scheduler.cancel([2; 16], CORR).await.unwrap(),
            "cancelled"
        );
        // Running: answers cancelling, ends cancelled at the runner's safe point.
        let st = s.scheduler.cancel([1; 16], CORR).await.unwrap();
        assert!(st == "cancelling" || st == "cancelled", "{st}");
        wait_for(&s, 1, "cancelled").await;
        assert_eq!(s.started.lock().unwrap().len(), 1);
        // Terminal: unchanged.
        assert_eq!(
            s.scheduler.cancel([1; 16], CORR).await.unwrap(),
            "cancelled"
        );
        let e = s.scheduler.cancel([7; 16], CORR).await.unwrap_err();
        assert_eq!(e.data["code"], "JOB_NOT_FOUND");
        assert_eq!(s.lifecycle.active_work(), 0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn failures_are_recorded_with_the_error() {
        let s = setup(
            "jobs-fail",
            &[("t.bad", vec![], false, true)],
            Limits::default(),
        );
        s.scheduler.submit(sub(1, "t.bad", 0)).await.unwrap();
        wait_for(&s, 1, "running").await;
        s.release["t.bad"].notify_one();
        wait_for(&s, 1, "failed").await;
        let job = s.scheduler.get([1; 16]).await.unwrap().unwrap();
        assert_eq!(job["error"]["data"]["code"], "JOB_TIMEOUT");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn shutdown_interrupts_running_jobs_and_leaves_queued_ones() {
        let s = setup(
            "jobs-stop",
            &[("t.disc", vec![Resource::Discovery], false, false)],
            one_slot(),
        );
        s.scheduler.submit(sub(1, "t.disc", 0)).await.unwrap();
        s.scheduler.submit(sub(2, "t.disc", 0)).await.unwrap();
        wait_for(&s, 1, "running").await;
        s.lifecycle
            .request_shutdown(crate::lifecycle::ShutdownMode::Cancel);
        let report = s.lifecycle.wait_for_exit(Duration::from_secs(5)).await;
        assert_eq!(report.unfinished, 0);
        wait_for(&s, 1, "interrupted").await;
        assert_eq!(state(&s, 2).await, "queued", "left for restart recovery");
        // No new work once stopping.
        let e = s.scheduler.submit(sub(3, "t.disc", 0)).await.unwrap_err();
        assert_eq!(e.data["code"], "ENGINE_STOPPING");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn draining_waits_for_queued_jobs_too() {
        let s = setup(
            "jobs-drain",
            &[("t.disc", vec![Resource::Discovery], false, false)],
            one_slot(),
        );
        s.scheduler.submit(sub(1, "t.disc", 0)).await.unwrap();
        s.scheduler.submit(sub(2, "t.disc", 0)).await.unwrap();
        s.lifecycle
            .request_shutdown(crate::lifecycle::ShutdownMode::Drain);
        let exit = {
            let l = Arc::clone(&s.lifecycle);
            tokio::spawn(async move { l.wait_for_exit(Duration::from_secs(5)).await })
        };
        let released = Arc::new(AtomicUsize::new(0));
        for id in [1, 2] {
            wait_for(&s, id, "running").await;
            assert!(!exit.is_finished());
            s.release["t.disc"].notify_one();
            released.fetch_add(1, Ordering::SeqCst);
        }
        assert_eq!(exit.await.unwrap().unfinished, 0);
        wait_for(&s, 2, "succeeded").await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn list_filters_and_pages_newest_first() {
        let s = setup(
            "jobs-list",
            &[
                ("t.disc", vec![], false, false),
                ("t.git", vec![], false, false),
            ],
            Limits::default(),
        );
        for id in 1..=5 {
            let kind = if id % 2 == 0 { "t.git" } else { "t.disc" };
            // IDs are UUIDv7 in real use; these increase too.
            s.scheduler.submit(sub(id, kind, 0)).await.unwrap();
        }
        let (all, next) = s
            .scheduler
            .list(ListFilter {
                limit: 2,
                ..ListFilter::default()
            })
            .await
            .unwrap();
        let ids: Vec<&str> = all.iter().map(|j| j["job_id"].as_str().unwrap()).collect();
        assert_eq!(ids, [uuid_string(&[5; 16]), uuid_string(&[4; 16])]);
        let (rest, _) = s
            .scheduler
            .list(ListFilter {
                limit: 10,
                before: next.as_deref().and_then(parse_uuid),
                ..ListFilter::default()
            })
            .await
            .unwrap();
        assert_eq!(rest.len(), 3);
        let (git, _) = s
            .scheduler
            .list(ListFilter {
                kind: Some("t.git".into()),
                limit: 10,
                ..ListFilter::default()
            })
            .await
            .unwrap();
        assert_eq!(git.len(), 2);
        for k in ["t.disc", "t.git"] {
            for _ in 0..3 {
                s.release[k].notify_one();
            }
        }
    }
}
