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
//!   The limits are the §6.2 defaults, changed in Settings (E09-06): [`Scheduler::set_limits`]
//!   applies to jobs that start from then on.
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
//! - **Timeouts (§6.3):** each kind has a maximum time per attempt ([`JobRunner::timeout`]); a
//!   submission may ask for less. When it runs out, the job's token is cancelled with reason
//!   `timeout` and the job ends `timed_out` (`JOB_TIMEOUT`) once the runner stops. Timeouts are
//!   never retried.
//! - **Retries (§6.3):** a submission declares up to [`MAX_RETRIES`] retries (default none).
//!   Only errors marked `retryable` are retried: the job goes `failed` → `queued` with
//!   `attempt + 1` and waits out the backoff ([`BACKOFF`]) at the back of the queue, where it can
//!   still be cancelled. Kinds that change a server refuse retries unless the step is declared
//!   idempotent ([`JobRunner::retriable`]).
//! - **Stopping what a job started:** child processes through [`crate::cancel::run_child`]
//!   (process groups; job objects on Windows), anything else (containers, E08-03) through
//!   [`CancelToken::stop_on_cancel`].
//!
//! - **Restart recovery (§8.3, E06-04):** [`Scheduler::recover`] runs at start-up, before the
//!   engine is ready. Jobs and pipeline runs left `preparing`, `running` or `cancelling` become
//!   `interrupted` (reason `restart`), and what they left behind is cleared through
//!   [`Leftovers`]. Change plans left `applying` become `failed`. Each gets an audit event, and
//!   one `recovered` event on the `engine` topic sums it up. Queued jobs go back in line in the
//!   order they were submitted and start once the engine is ready.
//! - **Resume:** [`Scheduler::resume`] (`job.resume`) puts an `interrupted` job back in line,
//!   with its attempt number, retries and time limit; its runner gets the last checkpoint.
//!   `job.cancel` ends an interrupted job `cancelled`.
//!
//! No real job kind exists yet: the first ones (discovery, pipeline runs) register their
//! [`JobRunner`]s in their own stories.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use serde_json::{Map, Value, json};
use tokio::time::Instant;

use crate::audit::{self, AuditEvent};
use crate::cancel::{CancelReason, CancelToken};
use crate::canonical::canonical_json;
use crate::db::{Database, DbError};
use crate::events::EventBus;
use crate::idempotency::{input_hash, now_millis};
use crate::instance::{now_utc_millis, rfc3339_utc_millis};
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::{parse_uuid, uuid_string};
use crate::joblogs::{Accepted, JobLogs, Stream};
use crate::lifecycle::{Lifecycle, State as EngineState, WorkGuard};
use crate::state::{Entity, StateError, StateMachines};

/// The most retries a submission may declare (§6.3).
pub const MAX_RETRIES: u8 = 3;

/// The wait before retry 1, 2 and 3 (§6.3).
pub const BACKOFF: [Duration; MAX_RETRIES as usize] = [
    Duration::from_secs(5),
    Duration::from_secs(30),
    Duration::from_secs(120),
];

/// Maximum time per attempt for kinds that don't say (§6.3: a pipeline step's 60 minutes).
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60 * 60);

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
    /// Retries after a `retryable` error, at most [`MAX_RETRIES`] (§6.3).
    pub retries: u8,
    /// Time limit per attempt, if shorter than the kind's [`JobRunner::timeout`].
    pub timeout: Option<Duration>,
}

impl Submission {
    /// A submission with no retries and the kind's time limit.
    pub fn new(id: [u8; 16], kind: impl Into<String>, input: Map<String, Value>) -> Self {
        Self {
            id,
            kind: kind.into(),
            input,
            project_id: None,
            environment_id: None,
            parent_id: None,
            correlation_id: id,
            retries: 0,
            timeout: None,
        }
    }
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
    /// Which attempt this is (1 for the first run).
    pub attempt: u8,
    /// The last completed step (`jobs.checkpoint`, §8.1), when resuming: continue after it.
    pub checkpoint: Option<String>,
    /// Cancelled by `job.cancel` (reason `user`), at shutdown (`shutdown`) or when the attempt
    /// runs out of time (`timeout`). Check it at safe points ([`CancelToken::checkpoint`]).
    pub token: CancelToken,
    bus: Option<Arc<EventBus>>,
    logs: Option<Arc<JobLogs>>,
}

impl JobContext {
    /// The job's event topic.
    pub fn topic(&self) -> String {
        format!("job/{}", uuid_string(&self.id))
    }

    /// Logs one line of output (§9.3): masked, cut at 16 KiB, published on `job/<id>` and
    /// written to the job's log file. Past the job's 200 MB cap, lines are dropped and one
    /// `log_truncated` event says so.
    pub fn log(&self, stream: Stream, step: Option<&str>, line: &str) {
        let (Some(bus), Some(logs)) = (&self.bus, &self.logs) else {
            return;
        };
        match logs.accept(&self.id, stream, step, line) {
            Accepted::Line(line) => bus.log_line(&self.topic(), line),
            Accepted::CapReached => {
                bus.publish(
                    &self.topic(),
                    "log_truncated",
                    json!({ "limit_bytes": crate::joblogs::MAX_JOB_BYTES }),
                );
            }
            Accepted::Dropped => {}
        }
    }

    /// Publishes a `progress` event (`step`, `percent`, `message`, §4.7), masked.
    pub fn progress(&self, data: Value) {
        if let Some(bus) = &self.bus {
            let data = match &self.logs {
                Some(logs) => logs.masker().mask_value(&self.id, &data),
                None => data,
            };
            bus.publish(&self.topic(), "progress", data);
        }
    }

    /// Registers secret `name` for masking (§12.2). Call it **before** releasing the value to
    /// the job (an environment variable, a mounted file, a command). Returns whether it will
    /// be masked: values under 6 characters aren't, and readiness warns about them.
    pub fn protect(&self, name: &str, value: &secrecy::SecretString) -> bool {
        self.logs
            .as_ref()
            .is_some_and(|logs| logs.masker().protect(self.id, name, value))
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
    /// Maximum time per attempt (§6.3): pipeline step 60 min, pipeline run 4 h, deployment
    /// 2 h, change-plan apply 1 h, discovery 5 min.
    fn timeout(&self) -> Duration {
        DEFAULT_TIMEOUT
    }
    /// Whether `job` may be retried. `false` for remote steps that change a server, unless
    /// the step is declared idempotent in its pack (§6.3, §10.3).
    fn retriable(&self, _job: &Submission) -> bool {
        true
    }
    /// Does the work. Its `Ok` value is the job's result.
    fn run(&self, ctx: JobContext) -> JobFuture;
}

struct Queued {
    submission: Submission,
    resources: Vec<Resource>,
    urgent: bool,
    guard: WorkGuard,
    /// 1 for the first run.
    attempt: u8,
    /// Time limit per attempt.
    timeout: Duration,
    /// A retry waits for its backoff.
    not_before: Option<Instant>,
    /// Where a resumed job continues.
    checkpoint: Option<String>,
}

/// Clears what an interrupted job left behind: containers, networks and volumes labelled with
/// its ID (§8.3). The runtime adapter implements it (E08-03).
pub trait Leftovers: Send + Sync {
    /// Stops and removes job `id`'s labelled resources. Logs its own failures.
    fn clear(&self, id: [u8; 16]) -> crate::cancel::StopFuture<'_>;
}

/// What restart recovery did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Recovery {
    /// Jobs set to `interrupted`.
    pub interrupted_jobs: Vec<[u8; 16]>,
    /// Pipeline runs set to `interrupted`.
    pub interrupted_runs: Vec<[u8; 16]>,
    /// Change plans set to `failed` (partial).
    pub failed_change_plans: Vec<[u8; 16]>,
    /// Queued jobs back in line.
    pub requeued: usize,
    /// Queued jobs whose kind has no runner: left queued, not scheduled.
    pub unscheduled: Vec<[u8; 16]>,
}

impl Recovery {
    fn is_empty(&self) -> bool {
        self.interrupted_jobs.is_empty()
            && self.interrupted_runs.is_empty()
            && self.failed_change_plans.is_empty()
            && self.requeued == 0
            && self.unscheduled.is_empty()
    }

    fn json(&self) -> Value {
        let ids = |v: &[[u8; 16]]| v.iter().map(uuid_string).collect::<Vec<_>>();
        json!({
            "interrupted_jobs": ids(&self.interrupted_jobs),
            "interrupted_runs": ids(&self.interrupted_runs),
            "failed_change_plans": ids(&self.failed_change_plans),
            "requeued": self.requeued,
            "unscheduled": ids(&self.unscheduled),
        })
    }
}

/// A job as stored, enough to queue it again.
struct Stored {
    submission: Submission,
    state: String,
    attempt: u8,
    checkpoint: Option<String>,
}

struct Running {
    token: CancelToken,
    /// Its time limit, once it has started.
    clock: Option<Arc<Clock>>,
}

/// A running job's time limit (§6.3), which stops while the job waits for approval
/// ([`Scheduler::wait_for_approval`]): waiting for a person never uses up a job's time.
#[derive(Debug)]
struct Clock {
    state: Mutex<ClockState>,
    changed: tokio::sync::Notify,
}

#[derive(Debug, Clone, Copy)]
struct ClockState {
    deadline: Instant,
    /// The deadline as wall-clock milliseconds, for `jobs.timeout_at`.
    deadline_ms: u64,
    paused_at: Option<Instant>,
}

impl Clock {
    fn state(&self) -> std::sync::MutexGuard<'_, ClockState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Cancels `token` with reason `timeout` once the deadline passes while not paused.
    async fn run(self: Arc<Self>, token: CancelToken) {
        loop {
            let s = *self.state();
            if s.paused_at.is_some() {
                self.changed.notified().await;
                continue;
            }
            tokio::select! {
                () = tokio::time::sleep_until(s.deadline) => {
                    let s = *self.state();
                    if s.paused_at.is_none() && Instant::now() >= s.deadline {
                        token.cancel(CancelReason::Timeout);
                        return;
                    }
                }
                () = self.changed.notified() => {}
            }
        }
    }

    fn pause(&self) {
        let mut s = self.state();
        if s.paused_at.is_none() {
            s.paused_at = Some(Instant::now());
        }
        drop(s);
        self.changed.notify_one();
    }

    /// Continues, with the deadline moved on by the pause; answers the new wall-clock deadline.
    fn resume(&self) -> u64 {
        let mut s = self.state();
        if let Some(at) = s.paused_at.take() {
            let waited = at.elapsed();
            s.deadline += waited;
            s.deadline_ms = s
                .deadline_ms
                .saturating_add(u64::try_from(waited.as_millis()).unwrap_or(u64::MAX));
        }
        let ms = s.deadline_ms;
        drop(s);
        self.changed.notify_one();
        ms
    }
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
    limits: std::sync::Mutex<Limits>,
    backoff: [Duration; MAX_RETRIES as usize],
    logs: std::sync::OnceLock<Arc<JobLogs>>,
    board: Mutex<Board>,
    me: Weak<Scheduler>,
}

impl std::fmt::Debug for Scheduler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scheduler")
            .field("kinds", &self.runners.keys().collect::<Vec<_>>())
            .field("limits", &self.limits())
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
        Self::with_backoff(database, lifecycle, bus, runners, limits, BACKOFF)
    }

    /// [`Scheduler::new`] with other retry waits (tests).
    pub(crate) fn with_backoff(
        database: Arc<Database>,
        lifecycle: Arc<Lifecycle>,
        bus: Option<Arc<EventBus>>,
        runners: Vec<Arc<dyn JobRunner>>,
        limits: Limits,
        backoff: [Duration; MAX_RETRIES as usize],
    ) -> Arc<Self> {
        let scheduler = Arc::new_cyclic(|me| Self {
            machines: StateMachines::new(Arc::clone(&database), bus.clone()),
            database,
            lifecycle: Arc::clone(&lifecycle),
            bus,
            runners: runners.into_iter().map(|r| (r.kind(), r)).collect(),
            limits: std::sync::Mutex::new(limits),
            backoff,
            logs: std::sync::OnceLock::new(),
            board: Mutex::new(Board::default()),
            me: me.clone(),
        });
        // Recovered jobs wait for the engine to be ready.
        let me = Arc::downgrade(&scheduler);
        let mut states = lifecycle.subscribe();
        tokio::spawn(async move {
            if states
                .wait_for(|s| *s != EngineState::Starting)
                .await
                .is_ok()
                && let Some(s) = me.upgrade()
            {
                s.dispatch();
            }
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

    /// Writes job output to log files from now on (§9.3; once). Without it, `JobContext::log`
    /// does nothing.
    pub fn attach_logs(&self, logs: Arc<JobLogs>) {
        let _ = self.logs.set(logs);
    }

    /// The job log files, if attached.
    pub fn logs(&self) -> Option<&Arc<JobLogs>> {
        self.logs.get()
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
        let refuse = |reason: &str, message: &str| {
            Err(RpcError::veltrix(
                "VALIDATION_SCHEMA",
                message.to_owned(),
                json!({ "reason": reason }),
            ))
        };
        if s.retries > MAX_RETRIES {
            return refuse("too_many_retries", "a job may be retried at most 3 times");
        }
        if s.retries > 0 && !runner.retriable(&s) {
            return refuse(
                "not_retriable",
                "this step changes a server and isn't declared idempotent, so it can't be retried",
            );
        }
        if s.timeout.is_some_and(|t| t.is_zero()) {
            return refuse("timeout", "a job's time limit must be more than zero");
        }
        let timeout = s
            .timeout
            .map_or(runner.timeout(), |t| t.min(runner.timeout()));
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
        let max_attempts = i64::from(s.retries) + 1;
        let timeout_ms = i64::try_from(timeout.as_millis()).unwrap_or(i64::MAX);
        let created = self
            .machines
            .create(Entity::Job, s.id, "queued", s.correlation_id, move |tx| {
                tx.execute(
                    "INSERT INTO jobs (id, kind, parent_id, project_id, environment_id, state,
                       input_hash, input, correlation_id, created_at, max_attempts, timeout_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, 'queued', ?6, ?7, ?8, ?9, ?10, ?11)",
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
                        max_attempts,
                        timeout_ms,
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
            attempt: 1,
            timeout,
            not_before: None,
            checkpoint: None,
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

    /// The limits in force.
    pub fn limits(&self) -> Limits {
        self.limits
            .lock()
            .map_or_else(|p| p.into_inner().clone(), |l| l.clone())
    }

    /// Changes the limits (Settings, E09-06). Jobs already running keep their slots; queued
    /// jobs that now fit start at once, and lower limits apply as running jobs end.
    pub fn set_limits(&self, limits: Limits) {
        match self.limits.lock() {
            Ok(mut l) => *l = limits,
            Err(p) => *p.into_inner() = limits,
        }
        self.dispatch();
    }

    /// Starts every queued job that can run now.
    fn dispatch(&self) {
        // Jobs start once the engine is ready (recovered ones wait for that), and still while
        // draining; nothing new starts once it is stopping: queued jobs stay queued.
        if !matches!(
            self.lifecycle.state(),
            EngineState::Ready | EngineState::Draining
        ) {
            return;
        }
        let mut starts = Vec::new();
        let limits = self.limits();
        {
            let mut board = self.board();
            // Urgent first, then in submission order (a stable sort keeps the order).
            board.queue.sort_by_key(|q| !q.urgent);
            let mut waiting_for: Vec<Resource> = Vec::new();
            let now = Instant::now();
            let mut i = 0;
            while i < board.queue.len() {
                let q = &board.queue[i];
                // A retry waiting out its backoff holds no place in the line.
                if q.not_before.is_some_and(|t| t > now) {
                    i += 1;
                    continue;
                }
                let blocked = q.resources.iter().any(|r| waiting_for.contains(r));
                let free = q
                    .resources
                    .iter()
                    .all(|r| board.used.get(r).copied().unwrap_or(0) < limits.of(r));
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
                            clock: None,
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

    async fn run(self: Arc<Self>, mut q: Queued, token: CancelToken) {
        let id = q.submission.id;
        let corr = q.submission.correlation_id;
        let attempt = q.attempt;
        let runner = self.runners.get(q.submission.kind.as_str()).cloned();
        let limit = u64::try_from(q.timeout.as_millis()).unwrap_or(u64::MAX);
        let deadline_ms = now_millis().saturating_add(limit);
        let clock = Arc::new(Clock {
            state: Mutex::new(ClockState {
                deadline: Instant::now() + q.timeout,
                deadline_ms,
                paused_at: None,
            }),
            changed: tokio::sync::Notify::new(),
        });
        if let Some(r) = self.board().running.get_mut(&id) {
            r.clock = Some(Arc::clone(&clock));
        }
        let started = if token.is_cancelled() {
            Err(())
        } else {
            let now = now_utc_millis();
            let timeout_at = rfc3339_utc_millis(deadline_ms);
            self.machines
                .transition(Entity::Job, id, "running", None, corr, move |tx| {
                    tx.execute(
                        "UPDATE jobs SET started_at = COALESCE(started_at, ?1), timeout_at = ?2,
                           attempt = ?3 WHERE id = ?4",
                        rusqlite::params![now, timeout_at, attempt, id.as_slice()],
                    )
                    .map(drop)
                })
                .await
                .map(drop)
                .map_err(|e| tracing::warn!(job = %uuid_string(&id), "can't start job: {e}"))
        };
        let outcome = match (started, runner) {
            (Ok(()), Some(runner)) => {
                if let Some(logs) = self.logs.get() {
                    let run = q.submission.parent_id.unwrap_or(id);
                    if let Err(e) = logs.begin(id, run).await {
                        tracing::error!(job = %uuid_string(&id), "can't open the job log: {e}");
                    }
                }
                // Out of time: the runner is cancelled like any other cancel (§6.3). The clock
                // stops while the job waits for approval.
                let clock = tokio::spawn(Arc::clone(&clock).run(token.clone()));
                let outcome = runner
                    .run(JobContext {
                        id,
                        input: q.submission.input.clone(),
                        project_id: q.submission.project_id,
                        attempt,
                        checkpoint: q.checkpoint.clone(),
                        token: token.clone(),
                        bus: self.bus.clone(),
                        logs: self.logs.get().cloned(),
                    })
                    .await;
                clock.abort();
                // Results and errors are stored and sent: mask them too (§12.2).
                Some(self.masked(id, outcome))
            }
            _ => None,
        };
        let retry = self
            .finish(id, corr, &token, attempt, q.submission.retries, outcome)
            .await;
        // After the final state change, which sent the job's last log lines out (§9.3).
        if let Some(logs) = self.logs.get() {
            if let Err(e) = logs.finish(id).await {
                tracing::error!(job = %uuid_string(&id), "can't close the job log: {e}");
            }
            // The next attempt registers its secrets again.
            logs.masker().forget(&id);
        }

        let mut board = self.board();
        board.running.remove(&id);
        for r in &q.resources {
            if let Some(n) = board.used.get_mut(r) {
                *n = n.saturating_sub(1);
            }
        }
        // Back in line after its backoff, unless the engine is stopping: then its row stays
        // `queued` for restart recovery (the queue was let go of at `stopping`).
        if retry && self.lifecycle.state() != EngineState::Stopping {
            let wait = self.backoff[usize::from(attempt - 1).min(BACKOFF.len() - 1)];
            q.attempt += 1;
            q.not_before = Some(Instant::now() + wait);
            board.queue.push(q);
            drop(board);
            let me = Arc::downgrade(&self);
            tokio::spawn(async move {
                tokio::time::sleep(wait).await;
                if let Some(me) = me.upgrade() {
                    me.dispatch();
                }
            });
        } else {
            drop(board);
            drop(q.guard);
        }
        self.dispatch();
    }

    fn masked(&self, id: [u8; 16], outcome: Result<Value, RpcError>) -> Result<Value, RpcError> {
        let Some(m) = self.logs.get().map(|l| l.masker()) else {
            return outcome;
        };
        match outcome {
            Ok(v) => Ok(m.mask_value(&id, &v)),
            Err(mut e) => {
                e.message = m.mask(&id, &e.message);
                e.data = m.mask_value(&id, &e.data);
                Err(e)
            }
        }
    }

    /// Records how a job ended. Returns whether it goes back in line for a retry.
    async fn finish(
        &self,
        id: [u8; 16],
        corr: [u8; 16],
        token: &CancelToken,
        attempt: u8,
        retries: u8,
        outcome: Option<Result<Value, RpcError>>,
    ) -> bool {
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
                return false;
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
            // Out of time: final, never retried.
            (Some(CancelReason::Timeout), _) => {
                let e = RpcError::veltrix(
                    "JOB_TIMEOUT",
                    "the job ran past its time limit and was stopped",
                    json!({}),
                );
                self.machines
                    .transition(
                        Entity::Job,
                        id,
                        "timed_out",
                        None,
                        corr,
                        finished(None, Some(error_json(&e).to_string())),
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
            // A retryable error with retries left: `failed` (the error code is the reason; the
            // finish fields are kept for the last attempt), then `queued` for the next one.
            (None, Some(Err(e))) if e.data["retryable"] == true && attempt <= retries => {
                return self.retry(id, corr, attempt, retries, &e).await;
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
            // Cancelled while it was being put back in line: it has ended already.
            (None, None) if current.as_deref() == Some("cancelled") => return false,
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
        false
    }

    /// A retryable error with retries left: `failed` (the error code is the reason; the finish
    /// fields are left for the last attempt), then `queued` with the next attempt number.
    async fn retry(
        &self,
        id: [u8; 16],
        corr: [u8; 16],
        attempt: u8,
        retries: u8,
        e: &RpcError,
    ) -> bool {
        let code = e.data["code"].as_str().unwrap_or_default().to_owned();
        tracing::info!(job = %uuid_string(&id), attempt, %code, "job failed; retrying");
        let next = attempt + 1;
        let queued = match self
            .machines
            .transition(Entity::Job, id, "failed", Some(code), corr, |_| Ok(()))
            .await
        {
            Ok(_) => {
                self.machines
                    .transition(
                        Entity::Job,
                        id,
                        "queued",
                        Some(format!("retry {attempt} of {retries}")),
                        corr,
                        move |tx| {
                            tx.execute(
                                "UPDATE jobs SET attempt = ?1 WHERE id = ?2",
                                rusqlite::params![next, id.as_slice()],
                            )
                            .map(drop)
                        },
                    )
                    .await
            }
            Err(e) => Err(e),
        };
        queued
            .map_err(|e| tracing::error!(job = %uuid_string(&id), "can't queue the retry: {e}"))
            .is_ok()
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
            let t = self.end_cancelled(id, corr).await;
            drop(q.guard);
            return Ok(t?.to);
        }
        let state = self
            .state_of(id)
            .await
            .ok_or_else(|| RpcError::from(StateError::NotFound(Entity::Job, id)))?;
        match state.as_str() {
            "running" => {
                // The runner may finish first; then the job keeps its final state.
                if let Ok(t) = self
                    .machines
                    .transition(Entity::Job, id, "cancelling", None, corr, |_| Ok(()))
                    .await
                {
                    return Ok(t.to);
                }
                Ok(self.state_of(id).await.unwrap_or(state))
            }
            // Interrupted (§8.3), or queued but not in line (no runner for its kind): it ends
            // here. If it was resumed in the meantime, it keeps its new state.
            "interrupted" | "queued" => match self.end_cancelled(id, corr).await {
                Ok(t) => Ok(t.to),
                Err(_) => Ok(self.state_of(id).await.unwrap_or(state)),
            },
            _ => Ok(state),
        }
    }

    /// Moves a running job to `waiting_approval` (with `reason`) and stops its clock: time spent
    /// waiting for a person doesn't count against its limit (owner decision, 2026-12-18).
    ///
    /// A job that's already being cancelled stays `cancelling`, which isn't an error: the caller
    /// looks at its token next and ends the wait as for any cancel. The same goes for
    /// [`Self::end_wait`].
    pub async fn wait_for_approval(
        &self,
        id: [u8; 16],
        reason: &str,
        corr: [u8; 16],
    ) -> Result<(), RpcError> {
        if let Some(c) = self.clock_of(id) {
            c.pause();
        }
        self.machines
            .transition(
                Entity::Job,
                id,
                "waiting_approval",
                Some(reason.to_owned()),
                corr,
                |_| Ok(()),
            )
            .await
            .map(drop)
            .or_else(|e| self.unless_cancelled(id, e))
    }

    /// `e`, unless job `id` is being cancelled.
    fn unless_cancelled(&self, id: [u8; 16], e: StateError) -> Result<(), RpcError> {
        let cancelled = self
            .board()
            .running
            .get(&id)
            .is_some_and(|r| r.token.reason().is_some());
        if cancelled { Ok(()) } else { Err(e.into()) }
    }

    /// Back to `running` after [`Self::wait_for_approval`]: the clock continues, its deadline
    /// (and `jobs.timeout_at`) moved on by the time waited.
    pub async fn end_wait(&self, id: [u8; 16], corr: [u8; 16]) -> Result<(), RpcError> {
        let deadline = self.clock_of(id).map(|c| c.resume());
        self.machines
            .transition(Entity::Job, id, "running", None, corr, move |tx| {
                if let Some(ms) = deadline {
                    tx.execute(
                        "UPDATE jobs SET timeout_at = ?1 WHERE id = ?2",
                        rusqlite::params![rfc3339_utc_millis(ms), id.as_slice()],
                    )?;
                }
                Ok(())
            })
            .await
            .map(drop)
            .or_else(|e| self.unless_cancelled(id, e))
    }

    fn clock_of(&self, id: [u8; 16]) -> Option<Arc<Clock>> {
        self.board().running.get(&id).and_then(|r| r.clock.clone())
    }

    async fn end_cancelled(
        &self,
        id: [u8; 16],
        corr: [u8; 16],
    ) -> Result<crate::state::Transition, StateError> {
        let now = now_utc_millis();
        self.machines
            .transition(Entity::Job, id, "cancelled", None, corr, move |tx| {
                tx.execute(
                    "UPDATE jobs SET finished_at = ?1 WHERE id = ?2",
                    rusqlite::params![now, id.as_slice()],
                )
                .map(drop)
            })
            .await
    }

    /// `job.resume`: puts an `interrupted` job back in line (§8.3) and answers with its state.
    /// It keeps its attempt number, retries and time limit; its runner continues after the
    /// last checkpoint.
    pub async fn resume(&self, id: [u8; 16], corr: [u8; 16]) -> Result<String, RpcError> {
        let stored = self
            .load(id)
            .await?
            .ok_or_else(|| RpcError::from(StateError::NotFound(Entity::Job, id)))?;
        let not_resumable = |state: &str| {
            RpcError::veltrix(
                "STATE_INVALID_TRANSITION",
                format!("a job that is {state} can't be resumed"),
                json!({ "state": state }),
            )
        };
        if stored.state != "interrupted" {
            return Err(not_resumable(&stored.state));
        }
        if !self.runners.contains_key(stored.submission.kind.as_str()) {
            return Err(RpcError::veltrix(
                "ENGINE_INTERNAL",
                format!("no runner for job kind {}", stored.submission.kind),
                json!({}),
            ));
        }
        let guard = self.lifecycle.begin_work()?;
        let mut event = AuditEvent::new(
            "job.resumed",
            json!({ "kind": stored.submission.kind, "checkpoint": stored.checkpoint }),
        );
        event.subject_type = Some("job".into());
        event.subject_id = Some(id);
        event.project_id = stored.submission.project_id;
        event.correlation_id = Some(corr);
        let resumed = self
            .machines
            .transition(
                Entity::Job,
                id,
                "queued",
                Some("resume".into()),
                corr,
                move |tx| audit::record(tx, &event).map(drop),
            )
            .await;
        match resumed {
            Ok(_) => {}
            // Resumed or cancelled at the same moment.
            Err(StateError::Invalid { .. }) => {
                let now = self.state_of(id).await.unwrap_or_default();
                return Err(not_resumable(&now));
            }
            Err(e) => return Err(e.into()),
        }
        self.enqueue(stored, guard);
        self.dispatch();
        Ok(self.state_of(id).await.unwrap_or_else(|| "queued".into()))
    }

    /// Puts a stored job in line. `false` if its kind has no runner.
    fn enqueue(&self, stored: Stored, guard: WorkGuard) -> bool {
        let Some(runner) = self.runners.get(stored.submission.kind.as_str()) else {
            return false;
        };
        let timeout = stored
            .submission
            .timeout
            .map_or(runner.timeout(), |t| t.min(runner.timeout()));
        let queued = Queued {
            resources: runner.resources(&stored.submission),
            urgent: runner.urgent(),
            submission: stored.submission,
            guard,
            attempt: stored.attempt,
            timeout,
            not_before: None,
            checkpoint: stored.checkpoint,
        };
        self.board().queue.push(queued);
        true
    }

    /// Job `id` as stored.
    async fn load(&self, id: [u8; 16]) -> Result<Option<Stored>, RpcError> {
        self.database
            .read(move |c| {
                use rusqlite::OptionalExtension;
                c.query_row(
                    "SELECT kind, input, project_id, environment_id, parent_id, correlation_id,
                       max_attempts, timeout_ms, attempt, checkpoint, state
                     FROM jobs WHERE id = ?1",
                    [id.as_slice()],
                    |r| {
                        let uuid =
                            |b: Option<Vec<u8>>| b.and_then(|b| <[u8; 16]>::try_from(b).ok());
                        let input: String = r.get(1)?;
                        let input = match serde_json::from_str::<Value>(&input) {
                            Ok(Value::Object(m)) => m,
                            _ => Map::new(),
                        };
                        let retries = r.get::<_, i64>(6)?.saturating_sub(1);
                        let attempt = r.get::<_, i64>(8)?;
                        Ok(Stored {
                            submission: Submission {
                                id,
                                kind: r.get(0)?,
                                input,
                                project_id: uuid(r.get(2)?),
                                environment_id: uuid(r.get(3)?),
                                parent_id: uuid(r.get(4)?),
                                correlation_id: uuid(r.get(5)?).unwrap_or(id),
                                retries: u8::try_from(retries).unwrap_or(0),
                                timeout: r
                                    .get::<_, Option<i64>>(7)?
                                    .and_then(|ms| u64::try_from(ms).ok())
                                    .map(Duration::from_millis),
                            },
                            attempt: u8::try_from(attempt).unwrap_or(u8::MAX),
                            checkpoint: r.get(9)?,
                            state: r.get(10)?,
                        })
                    },
                )
                .optional()
            })
            .await
            .map_err(db_error)
    }

    /// IDs from `sql` (one blob column), in its order.
    async fn ids(&self, sql: &'static str) -> Result<Vec<[u8; 16]>, RpcError> {
        self.database
            .read(move |c| {
                let mut st = c.prepare(sql)?;
                st.query_map([], |r| r.get::<_, Vec<u8>>(0))?
                    .map(|b| b.map(|b| <[u8; 16]>::try_from(b).unwrap_or_default()))
                    .collect()
            })
            .await
            .map_err(db_error)
    }

    /// Restart recovery (§8.3; see the module docs). Run it at start-up, before the engine is
    /// ready; queued jobs start when it is.
    pub async fn recover(&self, leftovers: Option<&dyn Leftovers>) -> Result<Recovery, RpcError> {
        let corr = crate::ipc::secret::uuid_v7_bytes().unwrap_or_default();
        let mut rec = Recovery::default();
        let audited = |action: &'static str, kind: &'static str, id: [u8; 16]| {
            let mut event = AuditEvent::new(action, json!({ "reason": "restart" }));
            event.subject_type = Some(kind.into());
            event.subject_id = Some(id);
            event.correlation_id = Some(corr);
            move |tx: &rusqlite::Transaction<'_>| audit::record(tx, &event).map(drop)
        };
        let to = |s: &str| Some(s.to_owned());

        for id in self
            .ids("SELECT id FROM jobs WHERE state IN ('preparing', 'running', 'waiting_approval', 'cancelling') ORDER BY id")
            .await?
        {
            self.machines
                .transition(Entity::Job, id, "interrupted", to("restart"), corr, audited("job.interrupted", "job", id))
                .await?;
            rec.interrupted_jobs.push(id);
            if let Some(l) = leftovers {
                l.clear(id).await;
            }
        }
        for id in self
            .ids("SELECT id FROM pipeline_runs WHERE state IN ('preparing', 'running', 'waiting_approval', 'cancelling') ORDER BY id")
            .await?
        {
            self.machines
                .transition(Entity::PipelineRun, id, "interrupted", to("restart"), corr, audited("pipeline_run.interrupted", "pipeline_run", id))
                .await?;
            rec.interrupted_runs.push(id);
        }
        for id in self
            .ids("SELECT id FROM change_plans WHERE state = 'applying' ORDER BY id")
            .await?
        {
            self.machines
                .transition(
                    Entity::ChangePlan,
                    id,
                    "failed",
                    to("restart"),
                    corr,
                    audited("change_plan.failed", "change_plan", id),
                )
                .await?;
            rec.failed_change_plans.push(id);
        }
        // Back in line in submission order (UUIDv7 IDs sort by creation).
        for id in self
            .ids("SELECT id FROM jobs WHERE state = 'queued' ORDER BY id")
            .await?
        {
            // Already in line (recovery ran before in this engine run).
            let in_line = {
                let board = self.board();
                board.running.contains_key(&id) || board.queue.iter().any(|q| q.submission.id == id)
            };
            if in_line {
                continue;
            }
            let Some(stored) = self.load(id).await? else {
                continue;
            };
            if !self.runners.contains_key(stored.submission.kind.as_str()) {
                tracing::warn!(job = %uuid_string(&id), kind = %stored.submission.kind,
                    "queued job has no runner; left queued");
                rec.unscheduled.push(id);
                continue;
            }
            let guard = self.lifecycle.begin_recovered_work()?;
            self.enqueue(stored, guard);
            rec.requeued += 1;
        }
        if !rec.is_empty() {
            tracing::info!(
                interrupted_jobs = rec.interrupted_jobs.len(),
                interrupted_runs = rec.interrupted_runs.len(),
                failed_change_plans = rec.failed_change_plans.len(),
                requeued = rec.requeued,
                unscheduled = rec.unscheduled.len(),
                "restart recovery"
            );
            if let Some(bus) = &self.bus {
                bus.publish("engine", "recovered", rec.json());
            }
        }
        self.dispatch();
        Ok(rec)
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
                           created_at, started_at, finished_at, result, error, max_attempts, timeout_at";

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
        "max_attempts": r.get::<_, i64>(12)?,
        "timeout_at": r.get::<_, Option<String>>(13)?,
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
    use crate::events::EventBus;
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
            retries: 0,
            timeout: None,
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

    /// Waits for the scheduler to release a finished job's work. A job's final state is
    /// written just before its work is released, so asserting `active_work() == 0` straight
    /// after seeing the state races on a slow runner.
    async fn wait_idle(lifecycle: &crate::lifecycle::Lifecycle) {
        for _ in 0..500 {
            if lifecycle.active_work() == 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("{} work still active", lifecycle.active_work());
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
        wait_idle(&s.lifecycle).await;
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
    async fn a_raised_limit_starts_waiting_jobs_at_once() {
        let s = setup(
            "jobs-set-limits",
            &[("t.disc", vec![Resource::Discovery], false, false)],
            one_slot(),
        );
        s.scheduler.submit(sub(1, "t.disc", 1)).await.unwrap();
        s.scheduler.submit(sub(2, "t.disc", 2)).await.unwrap();
        wait_for(&s, 1, "running").await;
        assert_eq!(state(&s, 2).await, "queued");
        // Settings raises the limit (E09-06): the waiting job starts without waiting for 1.
        s.scheduler.set_limits(Limits {
            discovery: 2,
            ..Limits::default()
        });
        assert_eq!(s.scheduler.limits().discovery, 2);
        wait_for(&s, 2, "running").await;
        // Either may take a release first: release both, then wait for both.
        s.release["t.disc"].notify_one();
        s.release["t.disc"].notify_one();
        wait_for(&s, 1, "succeeded").await;
        wait_for(&s, 2, "succeeded").await;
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
        wait_idle(&s.lifecycle).await;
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

    /// Fails with the job's `codes[attempt - 1]` while there are codes left, then succeeds.
    /// With `sleep_ms` it first waits that long, stopping if cancelled.
    struct Flaky {
        runs: Arc<AtomicUsize>,
        timeout: Duration,
        retriable: bool,
    }

    impl JobRunner for Flaky {
        fn kind(&self) -> &'static str {
            "t.flaky"
        }
        fn resources(&self, _: &Submission) -> Vec<Resource> {
            vec![Resource::Discovery]
        }
        fn timeout(&self) -> Duration {
            self.timeout
        }
        fn retriable(&self, _: &Submission) -> bool {
            self.retriable
        }
        fn run(&self, ctx: JobContext) -> JobFuture {
            self.runs.fetch_add(1, Ordering::SeqCst);
            Box::pin(async move {
                if let Some(ms) = ctx.input.get("sleep_ms").and_then(Value::as_u64) {
                    ctx.token
                        .run(tokio::time::sleep(Duration::from_millis(ms)))
                        .await?;
                }
                let code = ctx.input.get("codes").and_then(|c| {
                    c.get(usize::from(ctx.attempt) - 1)
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                });
                match code {
                    Some(code) => Err(RpcError::veltrix(&code, "flaky", json!({}))),
                    None => Ok(json!({ "attempt": ctx.attempt, "checkpoint": ctx.checkpoint })),
                }
            })
        }
    }

    struct FlakySetup {
        s: Setup,
        db: Arc<Database>,
        runs: Arc<AtomicUsize>,
    }

    fn flaky(name: &str, timeout: Duration, retriable: bool, backoff: Duration) -> FlakySetup {
        let t = TempDir::new(name);
        let db = Arc::new(Database::open(t.path()).unwrap());
        let lifecycle = Lifecycle::new();
        lifecycle.mark_ready();
        let runs = Arc::new(AtomicUsize::new(0));
        let runner = Arc::new(Flaky {
            runs: Arc::clone(&runs),
            timeout,
            retriable,
        });
        let scheduler = Scheduler::with_backoff(
            Arc::clone(&db),
            Arc::clone(&lifecycle),
            None,
            vec![runner],
            Limits::default(),
            [backoff, backoff * 2, backoff * 3],
        );
        FlakySetup {
            s: Setup {
                _t: t,
                lifecycle,
                scheduler,
                release: HashMap::new(),
                started: Arc::default(),
            },
            db,
            runs,
        }
    }

    fn flaky_sub(id: u8, input: Value, retries: u8) -> Submission {
        Submission {
            retries,
            correlation_id: CORR,
            ..Submission::new([id; 16], "t.flaky", input.as_object().cloned().unwrap())
        }
    }

    async fn path(db: &Database, id: u8) -> Vec<String> {
        db.read(move |c| {
            let mut st = c.prepare(
                "SELECT to_state FROM state_transitions WHERE entity_id = ?1 ORDER BY seq",
            )?;
            st.query_map([[id; 16].as_slice()], |r| r.get(0))?.collect()
        })
        .await
        .unwrap()
    }

    /// The job once its last attempt has finished.
    async fn finished(s: &Setup, id: u8) -> Value {
        for _ in 0..500 {
            let job = s.scheduler.get([id; 16]).await.unwrap().unwrap();
            if job["finished_at"].is_string() {
                return job;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("job {id} didn't finish");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn retryable_errors_are_retried_after_a_backoff() {
        let f = flaky(
            "jobs-retry",
            DEFAULT_TIMEOUT,
            true,
            Duration::from_millis(20),
        );
        let codes = json!({ "codes": ["DB_BUSY", "SSH_UNREACHABLE"] });
        f.s.scheduler.submit(flaky_sub(1, codes, 3)).await.unwrap();
        wait_for(&f.s, 1, "succeeded").await;
        let job = f.s.scheduler.get([1; 16]).await.unwrap().unwrap();
        assert_eq!(job["attempt"], 3);
        assert_eq!(job["result"], json!({ "attempt": 3, "checkpoint": null }));
        assert!(
            job["error"].is_null(),
            "only the last attempt's outcome is kept"
        );
        assert_eq!(f.runs.load(Ordering::SeqCst), 3);
        assert_eq!(
            path(&f.db, 1).await,
            [
                "queued",
                "running",
                "failed",
                "queued",
                "running",
                "failed",
                "queued",
                "running",
                "succeeded"
            ]
        );
        wait_idle(&f.s.lifecycle).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn retries_run_out_and_other_errors_are_final() {
        let f = flaky(
            "jobs-retry-out",
            DEFAULT_TIMEOUT,
            true,
            Duration::from_millis(10),
        );
        // One retry declared, two retryable failures: it ends failed on attempt 2.
        let busy = json!({ "codes": ["DB_BUSY", "DB_BUSY"] });
        f.s.scheduler.submit(flaky_sub(1, busy, 1)).await.unwrap();
        // Attempt 1 passes through `failed` on its way back to `queued`: wait for the end.
        let job = finished(&f.s, 1).await;
        assert_eq!(job["state"], "failed");
        assert_eq!(job["attempt"], 2);
        assert_eq!(job["error"]["data"]["code"], "DB_BUSY");
        assert!(job["finished_at"].is_string());
        // An error that isn't retryable is final whatever was declared.
        let fatal = json!({ "codes": ["ENGINE_INTERNAL"] });
        f.s.scheduler.submit(flaky_sub(2, fatal, 3)).await.unwrap();
        wait_for(&f.s, 2, "failed").await;
        assert_eq!(f.runs.load(Ordering::SeqCst), 3);
        // No retries declared: final too.
        let busy = json!({ "codes": ["DB_BUSY"] });
        f.s.scheduler.submit(flaky_sub(3, busy, 0)).await.unwrap();
        wait_for(&f.s, 3, "failed").await;
        assert_eq!(f.runs.load(Ordering::SeqCst), 4);
        wait_idle(&f.s.lifecycle).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_job_that_runs_out_of_time_is_stopped_and_never_retried() {
        // The kind's limit (100 ms) caps the hour the submission asks for.
        let f = flaky(
            "jobs-timeout",
            Duration::from_millis(100),
            true,
            Duration::ZERO,
        );
        let slow = Submission {
            timeout: Some(Duration::from_secs(3600)),
            ..flaky_sub(1, json!({ "sleep_ms": 60_000 }), 3)
        };
        let started = std::time::Instant::now();
        f.s.scheduler.submit(slow).await.unwrap();
        wait_for(&f.s, 1, "timed_out").await;
        assert!(started.elapsed() < Duration::from_secs(5));
        let job = f.s.scheduler.get([1; 16]).await.unwrap().unwrap();
        assert_eq!(job["error"]["data"]["code"], "JOB_TIMEOUT");
        assert!(job["timeout_at"].is_string() && job["finished_at"].is_string());
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(f.runs.load(Ordering::SeqCst), 1, "not retried");
        assert_eq!(state(&f.s, 1).await, "timed_out");

        // A submission may ask for less than the kind's limit.
        let f = flaky("jobs-timeout-less", DEFAULT_TIMEOUT, true, Duration::ZERO);
        let slow = Submission {
            timeout: Some(Duration::from_millis(100)),
            ..flaky_sub(1, json!({ "sleep_ms": 60_000 }), 0)
        };
        f.s.scheduler.submit(slow).await.unwrap();
        wait_for(&f.s, 1, "timed_out").await;
        wait_idle(&f.s.lifecycle).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn waiting_for_approval_stops_the_clock() {
        let s = setup(
            "jobs-clock",
            &[("w", vec![], false, false)],
            Limits::default(),
        );
        let limit = Duration::from_millis(300);
        let at = |job: &Value| job["timeout_at"].as_str().unwrap().to_owned();

        // Waits 700 ms for approval, more than its 300 ms limit, and still finishes.
        s.scheduler
            .submit(Submission {
                timeout: Some(limit),
                ..sub(1, "w", 1)
            })
            .await
            .unwrap();
        wait_for(&s, 1, "running").await;
        let before = at(&s.scheduler.get([1; 16]).await.unwrap().unwrap());
        s.scheduler
            .wait_for_approval([1; 16], "pipeline_gate", CORR)
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(700)).await;
        assert_eq!(state(&s, 1).await, "waiting_approval");
        s.scheduler.end_wait([1; 16], CORR).await.unwrap();
        let after = at(&s.scheduler.get([1; 16]).await.unwrap().unwrap());
        assert!(after > before, "timeout_at moves on: {before} → {after}");
        s.release["w"].notify_one();
        wait_for(&s, 1, "succeeded").await;

        // The time left still runs out after the wait.
        s.scheduler
            .submit(Submission {
                timeout: Some(limit),
                ..sub(2, "w", 2)
            })
            .await
            .unwrap();
        wait_for(&s, 2, "running").await;
        let started = std::time::Instant::now();
        s.scheduler
            .wait_for_approval([2; 16], "pipeline_gate", CORR)
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(400)).await;
        s.scheduler.end_wait([2; 16], CORR).await.unwrap();
        wait_for(&s, 2, "timed_out").await;
        assert!(started.elapsed() >= Duration::from_millis(600));
        wait_idle(&s.lifecycle).await;
    }

    /// A cancel that lands just before the job starts waiting: the wait isn't an error, so the
    /// caller gets to handle the cancel.
    #[tokio::test(flavor = "multi_thread")]
    async fn waiting_for_approval_while_being_cancelled_is_no_error() {
        /// Reaches its safe point only when released, so the job stays `cancelling`.
        struct Slow(Arc<Notify>);
        impl JobRunner for Slow {
            fn kind(&self) -> &'static str {
                "slow"
            }
            fn resources(&self, _: &Submission) -> Vec<Resource> {
                Vec::new()
            }
            fn run(&self, ctx: JobContext) -> JobFuture {
                let release = Arc::clone(&self.0);
                Box::pin(async move {
                    release.notified().await;
                    ctx.token.checkpoint()?;
                    Ok(json!({}))
                })
            }
        }
        let t = TempDir::new("jobs-wait-cancel");
        let db = Arc::new(Database::open(t.path()).unwrap());
        let lifecycle = Lifecycle::new();
        lifecycle.mark_ready();
        let release = Arc::new(Notify::new());
        let s = Setup {
            scheduler: Scheduler::new(
                db,
                Arc::clone(&lifecycle),
                None,
                vec![Arc::new(Slow(Arc::clone(&release)))],
                Limits::default(),
            ),
            _t: t,
            lifecycle,
            release: HashMap::new(),
            started: Arc::default(),
        };
        s.scheduler.submit(sub(1, "slow", 0)).await.unwrap();
        wait_for(&s, 1, "running").await;
        // Not waiting, and not cancelled: still an error.
        assert!(s.scheduler.end_wait([1; 16], CORR).await.is_err());
        assert_eq!(
            s.scheduler.cancel([1; 16], CORR).await.unwrap(),
            "cancelling"
        );
        s.scheduler
            .wait_for_approval([1; 16], "deployment", CORR)
            .await
            .unwrap();
        assert_eq!(state(&s, 1).await, "cancelling");
        s.scheduler.end_wait([1; 16], CORR).await.unwrap();
        release.notify_one();
        wait_for(&s, 1, "cancelled").await;
        wait_idle(&s.lifecycle).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn retry_declarations_are_checked() {
        let f = flaky("jobs-retry-refused", DEFAULT_TIMEOUT, false, Duration::ZERO);
        let reason = |e: RpcError| e.data["details"]["reason"].as_str().map(str::to_owned);
        let e =
            f.s.scheduler
                .submit(flaky_sub(1, json!({}), 4))
                .await
                .unwrap_err();
        assert_eq!(reason(e).as_deref(), Some("too_many_retries"));
        // This kind changes a server and isn't idempotent: no retries.
        let e =
            f.s.scheduler
                .submit(flaky_sub(1, json!({}), 1))
                .await
                .unwrap_err();
        assert_eq!(reason(e).as_deref(), Some("not_retriable"));
        let zero = Submission {
            timeout: Some(Duration::ZERO),
            ..flaky_sub(1, json!({}), 0)
        };
        let e = f.s.scheduler.submit(zero).await.unwrap_err();
        assert_eq!(reason(e).as_deref(), Some("timeout"));
        // Nothing was written.
        assert!(f.s.scheduler.get([1; 16]).await.unwrap().is_none());
        f.s.scheduler
            .submit(flaky_sub(1, json!({}), 0))
            .await
            .unwrap();
        wait_for(&f.s, 1, "succeeded").await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_retry_waiting_out_its_backoff_can_be_cancelled_or_left_for_restart() {
        let f = flaky(
            "jobs-retry-wait",
            DEFAULT_TIMEOUT,
            true,
            Duration::from_secs(60),
        );
        let busy = || json!({ "codes": ["DB_BUSY"] });
        f.s.scheduler.submit(flaky_sub(1, busy(), 1)).await.unwrap();
        f.s.scheduler.submit(flaky_sub(2, busy(), 1)).await.unwrap();
        for id in [1, 2] {
            for _ in 0..500 {
                let job = f.s.scheduler.get([id; 16]).await.unwrap().unwrap();
                if job["state"] == "queued" && job["attempt"] == 2 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }
        assert_eq!(f.s.lifecycle.active_work(), 2, "waiting retries are work");
        assert_eq!(
            f.s.scheduler.cancel([1; 16], CORR).await.unwrap(),
            "cancelled"
        );
        // *Cancel safely and quit*: the other stays queued and doesn't hold the engine up.
        f.s.lifecycle
            .request_shutdown(crate::lifecycle::ShutdownMode::Cancel);
        let report = f.s.lifecycle.wait_for_exit(Duration::from_secs(5)).await;
        assert_eq!(report.unfinished, 0);
        assert_eq!(state(&f.s, 2).await, "queued");
        assert_eq!(f.runs.load(Ordering::SeqCst), 2);
    }

    /// Writes a job row as an earlier engine run left it: `path` from `queued`.
    async fn stored(db: &Arc<Database>, id: u8, kind: &'static str, path: &[&'static str]) {
        let sm = StateMachines::new(Arc::clone(db), None);
        let id = [id; 16];
        sm.create(Entity::Job, id, "queued", CORR, move |tx| {
            tx.execute(
                "INSERT INTO jobs (id, kind, state, input_hash, input, correlation_id, created_at,
                   max_attempts, timeout_ms)
                 VALUES (?1, ?2, 'queued', 'h', '{\"n\":1}', ?3, ?4, 3, 600000)",
                rusqlite::params![id.as_slice(), kind, CORR.as_slice(), now_utc_millis()],
            )
            .map(drop)
        })
        .await
        .unwrap();
        for to in path {
            sm.transition(Entity::Job, id, to, None, CORR, |_| Ok(()))
                .await
                .unwrap();
        }
    }

    /// Records which jobs' leftovers it cleared.
    #[derive(Default)]
    struct Cleared(Mutex<Vec<[u8; 16]>>);

    impl Leftovers for Cleared {
        fn clear(&self, id: [u8; 16]) -> crate::cancel::StopFuture<'_> {
            Box::pin(async move { self.0.lock().unwrap().push(id) })
        }
    }

    /// A scheduler over `db` with the `t.disc` test kind (one slot), not yet ready.
    fn restarted(t: TempDir, db: &Arc<Database>) -> Setup {
        let lifecycle = Lifecycle::new();
        let release = Arc::new(Notify::new());
        let started = Arc::new(Mutex::new(Vec::new()));
        let runner = Arc::new(Gated {
            kind: "t.disc",
            resources: vec![Resource::Discovery],
            urgent: false,
            release: Arc::clone(&release),
            started: Arc::clone(&started),
            fail: false,
        });
        let scheduler = Scheduler::new(
            Arc::clone(db),
            Arc::clone(&lifecycle),
            None,
            vec![runner],
            one_slot(),
        );
        Setup {
            _t: t,
            lifecycle,
            scheduler,
            release: HashMap::from([("t.disc", release)]),
            started,
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn restart_recovery_interrupts_running_work_and_requeues_queued_jobs() {
        let t = TempDir::new("jobs-recover");
        let db = Arc::new(Database::open(t.path()).unwrap());
        stored(&db, 1, "t.disc", &["running"]).await;
        stored(&db, 2, "t.disc", &["running", "succeeded"]).await;
        stored(&db, 3, "t.disc", &["running", "cancelling"]).await;
        stored(&db, 4, "t.disc", &[]).await;
        stored(&db, 5, "t.disc", &[]).await;
        stored(&db, 6, "t.gone", &[]).await;
        let s = restarted(t, &db);
        let cleared = Cleared::default();

        let rec = s.scheduler.recover(Some(&cleared)).await.unwrap();
        assert_eq!(rec.interrupted_jobs, [[1; 16], [3; 16]]);
        assert_eq!(rec.requeued, 2);
        assert_eq!(rec.unscheduled, [[6; 16]]);
        assert_eq!(*cleared.0.lock().unwrap(), [[1; 16], [3; 16]]);
        for (id, want) in [
            (1, "interrupted"),
            (2, "succeeded"),
            (3, "interrupted"),
            (6, "queued"),
        ] {
            assert_eq!(state(&s, id).await, want, "job {id}");
        }
        let audited: Vec<String> = db
            .read(|c| crate::audit::list(c, 0, 100))
            .await
            .unwrap()
            .into_iter()
            .map(|r| r.action)
            .collect();
        assert_eq!(audited, ["job.interrupted", "job.interrupted"]);
        let reason: String = db
            .read(|c| {
                c.query_row(
                    "SELECT reason FROM state_transitions WHERE entity_id = ?1 AND to_state = 'interrupted'",
                    [[1u8; 16].as_slice()],
                    |r| r.get(0),
                )
            })
            .await
            .unwrap();
        assert_eq!(reason, "restart");

        // Nothing starts before the engine is ready; then in submission order.
        assert_eq!(s.lifecycle.active_work(), 2, "requeued jobs are work");
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(s.started.lock().unwrap().is_empty());
        s.lifecycle.mark_ready();
        wait_for(&s, 4, "running").await;
        assert_eq!(state(&s, 5).await, "queued");
        s.release["t.disc"].notify_one();
        wait_for(&s, 4, "succeeded").await;
        wait_for(&s, 5, "running").await;
        s.release["t.disc"].notify_one();
        wait_for(&s, 5, "succeeded").await;
        assert_eq!(*s.started.lock().unwrap(), [[4; 16], [5; 16]]);
        wait_idle(&s.lifecycle).await;

        // Running it again changes nothing: only the job without a runner is reported.
        let again = s.scheduler.recover(None).await.unwrap();
        assert_eq!(
            again,
            Recovery {
                unscheduled: vec![[6; 16]],
                ..Recovery::default()
            }
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn interrupted_jobs_are_resumed_from_their_checkpoint_or_cancelled() {
        let f = flaky("jobs-resume", DEFAULT_TIMEOUT, true, Duration::ZERO);
        stored(&f.db, 1, "t.flaky", &["running", "interrupted"]).await;
        stored(&f.db, 2, "t.flaky", &["running", "interrupted"]).await;
        stored(&f.db, 3, "t.gone", &[]).await;
        f.db.write(|c| {
            c.execute(
                "UPDATE jobs SET attempt = 2, checkpoint = 'step-2' WHERE id = ?1",
                [[1u8; 16].as_slice()],
            )
        })
        .await
        .unwrap();

        let st = f.s.scheduler.resume([1; 16], CORR).await.unwrap();
        assert!(
            ["queued", "running", "succeeded"].contains(&st.as_str()),
            "{st}"
        );
        let job = finished(&f.s, 1).await;
        assert_eq!(job["state"], "succeeded");
        assert_eq!(
            job["result"],
            json!({ "attempt": 2, "checkpoint": "step-2" })
        );
        assert_eq!(job["max_attempts"], 3, "retries and time limit are kept");
        let audited: Vec<String> =
            f.db.read(|c| crate::audit::list(c, 0, 100))
                .await
                .unwrap()
                .into_iter()
                .map(|r| r.action)
                .collect();
        assert_eq!(audited, ["job.resumed"]);

        // Only interrupted jobs resume.
        let e = f.s.scheduler.resume([1; 16], CORR).await.unwrap_err();
        assert_eq!(e.data["code"], "STATE_INVALID_TRANSITION");
        let e = f.s.scheduler.resume([9; 16], CORR).await.unwrap_err();
        assert_eq!(e.data["code"], "JOB_NOT_FOUND");

        // Cancel ends an interrupted job, and a queued one that has no runner.
        for id in [2, 3] {
            assert_eq!(
                f.s.scheduler.cancel([id; 16], CORR).await.unwrap(),
                "cancelled"
            );
            let job = f.s.scheduler.get([id; 16]).await.unwrap().unwrap();
            assert!(job["finished_at"].is_string(), "job {id}");
        }
        wait_idle(&f.s.lifecycle).await;
    }

    /// Writes `lines` lines of output, then succeeds.
    struct Chatty;

    impl JobRunner for Chatty {
        fn kind(&self) -> &'static str {
            "t.chatty"
        }
        fn resources(&self, _: &Submission) -> Vec<Resource> {
            vec![]
        }
        fn run(&self, ctx: JobContext) -> JobFuture {
            Box::pin(async move {
                let n = ctx.input.get("lines").and_then(Value::as_u64).unwrap_or(0);
                for i in 0..n {
                    ctx.log(Stream::Stdout, Some("say"), &format!("line {i}"));
                }
                Ok(json!({}))
            })
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn job_output_is_logged_to_its_file_and_replays_with_its_state_events() {
        let t = TempDir::new("jobs-logs");
        let db = Arc::new(Database::open(t.path()).unwrap());
        let lifecycle = Lifecycle::new();
        lifecycle.mark_ready();
        let logs = JobLogs::new(
            t.path(),
            Arc::clone(&db),
            Arc::new(crate::joblogs::NoMasking),
        )
        .unwrap();
        let transitions = Arc::new(crate::state::TransitionReplay::new(&db).unwrap());
        let bus = EventBus::with_sources("e".into(), vec![transitions, Arc::clone(&logs) as _]);
        bus.set_log_sink(Arc::clone(&logs) as _);
        let scheduler = Scheduler::new(
            Arc::clone(&db),
            Arc::clone(&lifecycle),
            Some(Arc::clone(&bus)),
            vec![Arc::new(Chatty)],
            Limits::default(),
        );
        scheduler.attach_logs(Arc::clone(&logs));
        let s = Setup {
            _t: t,
            lifecycle,
            scheduler,
            release: HashMap::new(),
            started: Arc::default(),
        };
        let job = Submission {
            correlation_id: CORR,
            ..Submission::new(
                [1; 16],
                "t.chatty",
                json!({ "lines": 450 }).as_object().cloned().unwrap(),
            )
        };
        s.scheduler.submit(job).await.unwrap();
        wait_for(&s, 1, "succeeded").await;
        // The log is closed after the final state: everything is in the file and the index.
        for _ in 0..200 {
            let n: i64 = db
                .read(|c| {
                    c.query_row(
                        "SELECT line_count FROM log_index WHERE job_id = ?1",
                        [[1u8; 16].as_slice()],
                        |r| r.get(0),
                    )
                })
                .await
                .unwrap_or(0);
            if n == 450 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let page = logs.read(&[1; 16], 1, 10_000).unwrap();
        assert_eq!(page.lines.len(), 450);
        assert_eq!(page.lines[449]["line"], "line 449");

        // One topic, two durable sources: state events and log events in seq order.
        let topic = format!("job/{}", uuid_string(&[1; 16]));
        let mut seqs = Vec::new();
        let mut kinds = Vec::new();
        let mut stream = bus.connect("c");
        let replay = bus.subscribe("c", &[(topic.clone(), Some(0))]).unwrap();
        assert!(replay[0].complete);
        while let Ok(e) = tokio::time::timeout(Duration::from_millis(100), stream.next()).await {
            seqs.push(e.seq);
            kinds.push(e.kind.clone());
        }
        assert_eq!(
            seqs,
            (1..=seqs.len() as u64).collect::<Vec<_>>(),
            "{kinds:?}"
        );
        assert_eq!(kinds.first().map(String::as_str), Some("state"));
        assert_eq!(kinds.last().map(String::as_str), Some("state"));
        assert!(
            kinds.iter().filter(|k| *k == "log").count() >= 3,
            "{kinds:?}"
        );
    }

    /// Registers a secret, then leaks it every way a job can.
    struct Leaky;

    const TOKEN: &str = "tok_9f8e7d6c5b4a";

    impl JobRunner for Leaky {
        fn kind(&self) -> &'static str {
            "t.leaky"
        }
        fn resources(&self, _: &Submission) -> Vec<Resource> {
            vec![]
        }
        fn run(&self, ctx: JobContext) -> JobFuture {
            Box::pin(async move {
                assert!(ctx.protect("API_TOKEN", &secrecy::SecretString::from(TOKEN.to_owned())));
                ctx.log(
                    Stream::Stdout,
                    None,
                    &format!("curl -H 'Authorization: {TOKEN}'"),
                );
                ctx.progress(json!({ "message": format!("using {TOKEN}") }));
                if ctx.input.get("fail").is_some() {
                    return Err(RpcError::veltrix(
                        "ENGINE_INTERNAL",
                        format!("rejected {TOKEN}"),
                        json!({ "token": TOKEN }),
                    ));
                }
                Ok(json!({ "echo": TOKEN }))
            })
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_protected_secret_never_reaches_logs_events_or_stored_results() {
        let t = TempDir::new("jobs-mask");
        let db = Arc::new(Database::open(t.path()).unwrap());
        let lifecycle = Lifecycle::new();
        lifecycle.mark_ready();
        let masking = crate::masking::Masking::new();
        let logs = JobLogs::new(t.path(), Arc::clone(&db), Arc::clone(&masking) as _).unwrap();
        let bus = EventBus::with_sources("e".into(), vec![Arc::clone(&logs) as _]);
        bus.set_log_sink(Arc::clone(&logs) as _);
        let scheduler = Scheduler::new(
            Arc::clone(&db),
            Arc::clone(&lifecycle),
            Some(Arc::clone(&bus)),
            vec![Arc::new(Leaky)],
            Limits::default(),
        );
        scheduler.attach_logs(Arc::clone(&logs));
        let mut events = bus.connect("c");
        let topics: Vec<(String, Option<u64>)> = [1u8, 2]
            .iter()
            .map(|i| (format!("job/{}", uuid_string(&[*i; 16])), None))
            .collect();
        bus.subscribe("c", &topics).unwrap();
        let s = Setup {
            _t: t,
            lifecycle,
            scheduler,
            release: HashMap::new(),
            started: Arc::default(),
        };
        let sub = |id: u8, input: Value| Submission {
            correlation_id: CORR,
            ..Submission::new([id; 16], "t.leaky", input.as_object().cloned().unwrap())
        };
        s.scheduler.submit(sub(1, json!({}))).await.unwrap();
        s.scheduler
            .submit(sub(2, json!({ "fail": true })))
            .await
            .unwrap();
        let ok = finished(&s, 1).await;
        let failed = finished(&s, 2).await;
        assert_eq!(ok["result"], json!({ "echo": "•••[API_TOKEN]" }));
        assert_eq!(failed["error"]["message"], "rejected •••[API_TOKEN]");
        assert!(!failed.to_string().contains(TOKEN), "{failed}");

        let mut seen = String::new();
        while let Ok(e) = tokio::time::timeout(Duration::from_millis(100), events.next()).await {
            seen.push_str(&e.data.to_string());
        }
        assert!(seen.contains("•••[API_TOKEN]"), "{seen}");
        assert!(!seen.contains(TOKEN), "{seen}");
        for id in [1u8, 2] {
            let page = logs.read(&[id; 16], 1, 100).unwrap();
            let text = serde_json::to_string(&page.lines).unwrap();
            assert!(
                text.contains("•••[API_TOKEN]") && !text.contains(TOKEN),
                "{text}"
            );
        }
        // Secrets are dropped when the attempt ends (just after its end is recorded).
        for _ in 0..200 {
            if masking.set(&[1; 16]).is_none() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(masking.set(&[1; 16]).is_none());
    }
}
