//! Deployments: the lifecycle and its checkpoints (Deployment Spec §8; Engine Spec §8.1;
//! E29-01, owner decisions 2026-12-30).
//!
//! A deployment is one `deployment` job (`deployments.id` is the job's ID). It runs the
//! phases of §8.1:
//!
//! - **Pre-flight, without a lock.** `readiness`: a readiness report ([`readiness`]) and a
//!   diff hash ([`interim_diff`]) are stored and attached. A blocking result fails the
//!   deployment (`DEPLOY_POLICY_BLOCKED`). `awaiting_approval` where the environment's policy
//!   requires it (production by default): an approval bound to the release's digest, the diff
//!   hash, the environment and the server, decided through `deployment.approve` (high-risk,
//!   native dialog) or `deployment.reject`, expiring after the policy's `approval_expires`.
//!   The job waits in `waiting_approval` without its clock running.
//! - **`locking`**: the engine-side environment lock (`locks`, one row per environment). A lock
//!   held by an active deployment is waited for, up to 15 minutes (`DEPLOY_ENVIRONMENT_BUSY`);
//!   one left by a finished deployment is taken over. Then, for a deployment to a server, the
//!   server-side lock ([`serverlock`], §9): waited for when another deployment holds it, paused
//!   for `deployment.lock.takeover` when it's stale, refreshed in the background while held,
//!   and released at the end whatever happened. Losing it to a takeover stops the deployment
//!   at its next step with `LOCK_LOST`, without undoing anything (another deployment owns the
//!   server now).
//! - **`verifying`**: the diff hash is computed again. If it changed, the approval is
//!   invalidated, the lock released, and the deployment goes back to `readiness`; otherwise the
//!   approval is used (`consumed`) and recorded on the deployment.
//! - **Steps** of the deployment method, each a checkpoint ([`Step`]): its `do`, then its
//!   read-only `verify`, then a `deployment_steps` row and `jobs.checkpoint` written in one
//!   transaction, before the next starts. The deployment's state follows each step's phase
//!   (`preparing` … `health_checking`). A step already recorded (a resumed job) is only
//!   verified again.
//! - **Endings.** `succeeded`, lock released. A failure or cancel before `activating` undoes the
//!   completed steps newest first (rows with outcome `undone`), then `failed` or `cancelled`.
//!   A failure during `activating` or `health_checking` ends `failed`; recovery is E29-04.
//!
//! Until readiness and the diff arrive (E30), [`readiness`] checks what can be checked now and
//! reports the rest *Not run*, which never counts as passed; [`interim_diff`] hashes the release
//! digest, the environment file's content and the server. Step lists are Rust code per method
//! ([`steps`]); none exists yet (Compose is E29-03), so `deployment.start` refuses every
//! method with `DEPLOY_METHOD_NOT_READY`. Environment rows (`environments`) are made the first
//! time a deployment needs one.

use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::approvals;
use crate::audit::{self, AuditEvent};
use crate::cancel::{CancelToken, Cancelled};
use crate::db::Database;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::{hex, parse_uuid, uuid_string};
use crate::joblogs::Stream;
use crate::jobs::{JobContext, JobFuture, JobRunner, Resource, Scheduler, Submission};
use crate::state::{Entity, StateMachines};

pub const KIND: &str = "deployment";
/// How long a lock held by another active deployment is waited for.
const LOCK_WAIT: Duration = Duration::from_secs(15 * 60);
/// How often a waiting deployment looks at its approval or the lock.
const LOOK: Duration = Duration::from_millis(500);

fn internal(e: impl std::fmt::Display) -> RpcError {
    RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({}))
}

fn db_error(e: crate::db::DbError) -> RpcError {
    internal(e)
}

fn now() -> String {
    approvals::now()
}

/// What a deployment is about (fixed when it starts).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deployment {
    pub id: [u8; 16],
    pub project: [u8; 16],
    pub slug: String,
    pub environment: String,
    pub environment_id: [u8; 16],
    /// The environment's kind (`production`, `staging`…).
    pub env_kind: String,
    pub server: Option<[u8; 16]>,
    pub release: [u8; 16],
    pub rid: String,
    pub digest: String,
    pub platform: String,
    pub method: String,
    pub app_root: String,
}

/// What a step's actions get.
#[derive(Clone)]
pub struct StepCtx {
    pub deployment: Arc<Deployment>,
    pub database: Arc<Database>,
    /// The environment file the deployment was verified (and approved) with.
    pub env_file: Arc<Vec<u8>>,
    pub vault: Option<Arc<crate::vault::VaultState>>,
    pub runtime: Arc<crate::runtime::RuntimeState>,
    /// The engine's data folder (the artefact store).
    pub data: std::path::PathBuf,
    /// How long managed services get to become healthy.
    pub health_wait: Duration,
    pub log: Arc<dyn Fn(&str) + Send + Sync>,
    pub progress: Arc<dyn Fn(Value) + Send + Sync>,
    /// Registers a secret for masking, before it's used.
    pub protect: Protect,
    pub token: CancelToken,
}

/// Registers secret `name` for masking; whether it will be masked.
pub type Protect = Arc<dyn Fn(&str, &secrecy::SecretString) -> bool + Send + Sync>;

impl std::fmt::Debug for StepCtx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StepCtx")
            .field("deployment", &self.deployment)
            .finish_non_exhaustive()
    }
}

/// A step action: `do`, `verify` or `undo`. Returns what to record (`verify` for `verify`).
pub type Action = Arc<dyn Fn(StepCtx) -> BoxFuture<'static, Result<Value, RpcError>> + Send + Sync>;

/// A checkpointed step (Engine Spec §8.1).
#[derive(Clone)]
pub struct Step {
    /// Stable name, such as `transfer.image`.
    pub key: &'static str,
    /// The deployment state while it runs (`preparing` … `health_checking`).
    pub phase: &'static str,
    pub run: Action,
    /// Read-only proof that `run` completed.
    pub verify: Action,
    /// How to reverse it before activation.
    pub undo: Option<Action>,
    /// Whether `undo` also cleans up a `run` that stopped half-way, or whose `verify` failed.
    pub undo_partial: bool,
    pub idempotent: bool,
    /// Whether the deployment may stop here.
    pub safe_point: bool,
}

impl std::fmt::Debug for Step {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Step")
            .field("key", &self.key)
            .field("phase", &self.phase)
            .finish_non_exhaustive()
    }
}

/// The steps of `method`; `None` when VELTRIX can't deploy that way yet. Compose arrives with
/// E29-03 part 4 ([`prepare::steps`] are its first ones), archives with E29/E28-04.
pub fn steps_for(method: &str) -> Option<Vec<Step>> {
    let _ = method;
    None
}

/// The steps of deployment `d` (the runner's default).
pub fn steps(d: &Deployment) -> Option<Vec<Step>> {
    steps_for(&d.method)
}

/// The phases a deployment passes through after `verifying`, in order.
const PHASES: &[&str] = &[
    "preparing",
    "transferring",
    "backing_up",
    "migrating",
    "activating",
    "health_checking",
];

fn before_activation(phase: &str) -> bool {
    matches!(
        phase,
        "queued"
            | "readiness"
            | "awaiting_approval"
            | "locking"
            | "verifying"
            | "preparing"
            | "transferring"
            | "backing_up"
            | "migrating"
    )
}

// ---------------------------------------------------------------- environments

/// The `environments` row for `name` in `project`: made the first time, its kind updated when
/// the file's changed, `removed_at` cleared if the file came back.
pub async fn environment_row(
    db: &Database,
    project: [u8; 16],
    name: &str,
    kind: &str,
) -> Result<[u8; 16], RpcError> {
    let (name, kind) = (name.to_owned(), kind.to_owned());
    let fresh = crate::ipc::secret::uuid_v7_bytes().map_err(internal)?;
    let at = now();
    db.write(move |tx| {
        tx.execute(
            "INSERT INTO environments (id, project_id, name, kind, created_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (project_id, name) DO UPDATE SET kind = excluded.kind, removed_at = NULL",
            rusqlite::params![fresh.as_slice(), project.as_slice(), name, kind, at],
        )?;
        let id: Vec<u8> = tx.query_row(
            "SELECT id FROM environments WHERE project_id = ?1 AND name = ?2",
            rusqlite::params![project.as_slice(), name],
            |r| r.get(0),
        )?;
        Ok(id.try_into().unwrap_or(fresh))
    })
    .await
    .map_err(db_error)
}

/// Marks rows whose environment file is gone as removed (`environment.list`).
pub async fn mark_removed(
    db: &Database,
    project: [u8; 16],
    present: Vec<String>,
) -> Result<(), RpcError> {
    let at = now();
    db.write(move |tx| {
        let mut stmt = tx.prepare(
            "SELECT id, name FROM environments WHERE project_id = ?1 AND removed_at IS NULL",
        )?;
        let rows: Vec<(Vec<u8>, String)> = stmt
            .query_map([project.as_slice()], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        drop(stmt);
        for (id, name) in rows {
            if !present.contains(&name) {
                tx.execute(
                    "UPDATE environments SET removed_at = ?1 WHERE id = ?2",
                    rusqlite::params![at, id],
                )?;
            }
        }
        Ok(())
    })
    .await
    .map_err(db_error)
}

// ---------------------------------------------------------------- readiness and diff

/// One readiness check's result (§10): `passed`, `failed`, `warning`, `not_run` or `unknown`.
fn check(id: &str, title: &str, result: &str, detail: impl Into<String>, blocks: bool) -> Value {
    json!({ "id": id, "title": title, "result": result, "detail": detail.into(), "blocks": blocks })
}

/// The interim readiness report (owner decision 2026-12-30): what can be checked before E30,
/// the rest `not_run`. `policies` are the environment's effective policies.
pub async fn readiness(
    db: &Database,
    d: &Deployment,
    env: &Value,
    policies: &Value,
) -> Result<Value, RpcError> {
    let production = d.env_kind == "production";
    let mut checks = Vec::new();
    // Architecture: always blocks.
    let (arch, ready, deploy_key) = match d.server {
        Some(server) => {
            let arch: Option<String> = db
                .read(move |c| {
                    c.query_row(
                        "SELECT arch FROM servers WHERE id = ?1",
                        [server.as_slice()],
                        |r| r.get(0),
                    )
                })
                .await
                .map_err(db_error)?;
            let ready = match crate::plans::templates(db, server).await {
                Ok(t) if t["inspected"] == true => Some(t["next"].is_null()),
                _ => None,
            };
            let key = crate::serverkeys::current_for(db, server, crate::serverkeys::Role::Deploy)
                .await?
                .is_some();
            (arch, ready, key)
        }
        None => (None, None, false),
    };
    let wanted = if d.platform == "linux/amd64" {
        "x86_64"
    } else {
        "arm64"
    };
    checks.push(match (&d.server, arch.as_deref()) {
        (None, _) => check(
            "architecture",
            "Architecture",
            "not_run",
            "no server",
            false,
        ),
        (_, Some(a)) if a == wanted => check(
            "architecture",
            "Architecture",
            "passed",
            format!("{} on {a}", d.platform),
            false,
        ),
        (_, Some(a)) => check(
            "architecture",
            "Architecture",
            "failed",
            format!("built for {}, the server is {a}", d.platform),
            true,
        ),
        (_, None) => check(
            "architecture",
            "Architecture",
            "unknown",
            "the server hasn't been inspected",
            production,
        ),
    });
    // Server prerequisites: prepared by the core plans, and a deploy key.
    checks.push(match (ready, deploy_key) {
        _ if d.server.is_none() => check(
            "server_prerequisites",
            "Server prerequisites",
            "not_run",
            "no server",
            false,
        ),
        (Some(true), true) => check(
            "server_prerequisites",
            "Server prerequisites",
            "passed",
            "prepared, with a deploy key",
            false,
        ),
        (Some(false), _) => check(
            "server_prerequisites",
            "Server prerequisites",
            "failed",
            "the server still needs a setup plan",
            true,
        ),
        (_, false) => check(
            "server_prerequisites",
            "Server prerequisites",
            "failed",
            "the server has no deploy key",
            true,
        ),
        (None, true) => check(
            "server_prerequisites",
            "Server prerequisites",
            "unknown",
            "the server hasn't been inspected",
            true,
        ),
    });
    // Environment completeness: required secrets have values.
    let stored: Vec<String> = crate::secrets::list(
        db,
        d.project,
        &crate::secrets::Scope::Environment(d.environment.clone()),
    )
    .await
    .map_err(db_error)?
    .iter()
    .filter_map(|s| s["name"].as_str().map(str::to_owned))
    .collect();
    let missing: Vec<String> = env["secrets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["required"].as_bool().unwrap_or(true))
        .filter_map(|s| s["name"].as_str())
        .filter(|n| !stored.iter().any(|x| x == n))
        .map(str::to_owned)
        .collect();
    let policy = policies["missing_secrets"].as_str().unwrap_or("block");
    checks.push(if missing.is_empty() {
        check(
            "environment_completeness",
            "Environment completeness",
            "passed",
            "every required secret has a value",
            false,
        )
    } else {
        check(
            "environment_completeness",
            "Environment completeness",
            if policy == "ignore" {
                "passed"
            } else if policy == "warn" {
                "warning"
            } else {
                "failed"
            },
            format!("no value for {}", missing.join(", ")),
            policy == "block",
        )
    });
    // Tests and the smoke test, from the run that built the release.
    let release = d.release;
    let (run_state, smoke): (String, String) = db
        .read(move |c| {
            c.query_row(
                "SELECT p.state, r.smoke_test FROM releases r JOIN pipeline_runs p ON p.id = r.run_id WHERE r.id = ?1",
                [release.as_slice()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
        })
        .await
        .map_err(db_error)?;
    let tests_failed = policies["tests_failed"].as_str().unwrap_or("block");
    checks.push(match run_state.as_str() {
        "succeeded" => check(
            "tests",
            "Tests",
            "passed",
            "the run that built it succeeded",
            false,
        ),
        "failed" => check(
            "tests",
            "Tests",
            if tests_failed == "block" {
                "failed"
            } else {
                "warning"
            },
            "the run that built it failed",
            tests_failed == "block",
        ),
        other => {
            let p = policies["tests_not_run"].as_str().unwrap_or("warn");
            check(
                "tests",
                "Tests",
                "not_run",
                format!("the run is {other}"),
                p == "block",
            )
        }
    });
    checks.push(match smoke.as_str() {
        "passed" => check("smoke_test", "Image smoke test", "passed", "", false),
        "failed" => check("smoke_test", "Image smoke test", "failed", "", production),
        _ => check("smoke_test", "Image smoke test", "not_run", "", production),
    });
    // Not run until E30.
    for (id, title) in [
        ("configuration", "Configuration valid"),
        ("dependencies", "Dependencies"),
        ("vulnerability_audit", "Vulnerability audit"),
        ("committed_secrets", "Committed secrets"),
        ("server_lock", "Server lock"),
        ("migrations", "Migrations"),
        ("service_changes", "Service changes"),
        ("backup", "Backup"),
        ("dns_tls", "DNS and TLS"),
        ("images_pinned", "Images pinned"),
        ("downtime", "Downtime"),
        ("previous_deployment", "Previous deployment"),
    ] {
        let blocks =
            id == "vulnerability_audit" && policies["audit_not_run"].as_str() == Some("block");
        checks.push(check(
            id,
            title,
            "not_run",
            "not checked before E30",
            blocks,
        ));
    }
    let count = |r: &str| checks.iter().filter(|c| c["result"] == r).count();
    let blocking = checks.iter().any(|c| c["blocks"] == true);
    Ok(json!({
        "interim": true,
        "checks": checks,
        "counts": {
            "passed": count("passed"), "failed": count("failed"), "warning": count("warning"),
            "not_run": count("not_run"), "unknown": count("unknown"),
        },
        "blocking": blocking,
    }))
}

/// The interim diff (owner decision 2026-12-30): the release digest, the environment file's
/// content hash and the server, hashed canonically. E30-02 replaces it.
pub fn interim_diff(d: &Deployment, env_file: &[u8]) -> (Value, String) {
    let diff = json!({
        "interim": true,
        "release_digest": d.digest,
        "environment_file_sha256": hex(&Sha256::digest(env_file)),
        "server_id": d.server.map(|s| uuid_string(&s)),
    });
    let hash = approvals::binding_hash(&diff);
    (diff, hash)
}

/// The approval's bindings (§8.1).
fn bindings(d: &Deployment, diff_hash: &str) -> Value {
    json!({
        "release_digest": d.digest,
        "diff_hash": diff_hash,
        "environment": d.environment,
        "environment_id": uuid_string(&d.environment_id),
        "server_id": d.server.map(|s| uuid_string(&s)),
    })
}

/// The environment's effective policies: the kind's defaults, then the file's.
pub fn policies(env: &Value, kind: &str) -> Value {
    let mut p = crate::environments::defaults(kind);
    if let (Some(base), Some(set)) = (p.as_object_mut(), env["policies"].as_object()) {
        for (k, v) in set {
            base.insert(k.clone(), v.clone());
        }
    }
    p
}

// ---------------------------------------------------------------- the job

/// What the job needs that isn't in its rows: where to read the environment file, and the
/// step lists (tests give their own).
pub struct DeployRunner {
    pub database: Arc<Database>,
    pub machines: StateMachines,
    pub scheduler: OnceLock<Weak<Scheduler>>,
    pub steps: fn(&Deployment) -> Option<Vec<Step>>,
    /// Where the deploy key is, for the server lock (and E29-03's steps).
    pub vault: Option<Arc<crate::vault::VaultState>>,
    pub runtime: Arc<crate::runtime::RuntimeState>,
    /// The engine's data folder.
    pub data: std::path::PathBuf,
    pub lock_timing: serverlock::Timing,
    pub health_wait: Duration,
}

impl std::fmt::Debug for DeployRunner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DeployRunner")
    }
}

impl DeployRunner {
    pub fn new(
        database: Arc<Database>,
        machines: StateMachines,
        vault: Arc<crate::vault::VaultState>,
        runtime: Arc<crate::runtime::RuntimeState>,
        data: std::path::PathBuf,
    ) -> Self {
        Self {
            database,
            machines,
            scheduler: OnceLock::new(),
            steps,
            vault: Some(vault),
            runtime,
            data,
            lock_timing: serverlock::Timing::default(),
            health_wait: prepare::health_wait(),
        }
    }

    /// Gives it the scheduler, for waiting on approvals.
    pub fn attach(&self, scheduler: &Arc<Scheduler>) {
        let _ = self.scheduler.set(Arc::downgrade(scheduler));
    }
}

/// A deployment job's input: everything fixed when it was asked for.
pub fn submission(d: &Deployment, env_file: &str) -> Submission {
    let mut input = Map::new();
    input.insert("project_id".into(), json!(uuid_string(&d.project)));
    input.insert("slug".into(), json!(d.slug));
    input.insert("environment".into(), json!(d.environment));
    input.insert(
        "environment_id".into(),
        json!(uuid_string(&d.environment_id)),
    );
    input.insert("env_kind".into(), json!(d.env_kind));
    input.insert("server_id".into(), json!(d.server.map(|s| uuid_string(&s))));
    input.insert("release_id".into(), json!(uuid_string(&d.release)));
    input.insert("rid".into(), json!(d.rid));
    input.insert("digest".into(), json!(d.digest));
    input.insert("platform".into(), json!(d.platform));
    input.insert("method".into(), json!(d.method));
    input.insert("app_root".into(), json!(d.app_root));
    input.insert("env_file".into(), json!(env_file));
    let mut s = Submission::new(d.id, KIND, input);
    s.project_id = Some(d.project);
    s.environment_id = Some(d.environment_id);
    s.correlation_id = d.id;
    s
}

fn from_input(id: [u8; 16], input: &Map<String, Value>) -> Option<(Deployment, String)> {
    let s = |k: &str| input.get(k).and_then(Value::as_str).map(str::to_owned);
    let u = |k: &str| input.get(k).and_then(Value::as_str).and_then(parse_uuid);
    Some((
        Deployment {
            id,
            project: u("project_id")?,
            slug: s("slug")?,
            environment: s("environment")?,
            environment_id: u("environment_id")?,
            env_kind: s("env_kind")?,
            server: u("server_id"),
            release: u("release_id")?,
            rid: s("rid")?,
            digest: s("digest")?,
            platform: s("platform")?,
            method: s("method")?,
            app_root: s("app_root")?,
        },
        s("env_file")?,
    ))
}

impl JobRunner for DeployRunner {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn resources(&self, _job: &Submission) -> Vec<Resource> {
        // The environment lock is taken in `locking`, after approval (§8.1), not at start.
        Vec::new()
    }

    fn timeout(&self) -> Duration {
        Duration::from_secs(4 * 60 * 60)
    }

    fn run(&self, ctx: JobContext) -> JobFuture {
        let (db, machines, steps) = (
            Arc::clone(&self.database),
            self.machines.clone(),
            self.steps,
        );
        let kit = Kit {
            vault: self.vault.clone(),
            runtime: Arc::clone(&self.runtime),
            data: self.data.clone(),
            timing: self.lock_timing,
            health_wait: self.health_wait,
        };
        let scheduler = self.scheduler.get().and_then(Weak::upgrade);
        Box::pin(async move {
            let (d, env_file) = from_input(ctx.id, &ctx.input).ok_or_else(|| {
                internal("a deployment needs its release, environment and server")
            })?;
            let scheduler = scheduler.ok_or_else(|| internal("the job scheduler isn't running"))?;
            let log = |line: &str| ctx.log(Stream::System, None, line);
            run(
                &db, &machines, &scheduler, &d, &env_file, steps, &kit, &ctx, &log,
            )
            .await
        })
    }
}

async fn state_of(db: &Database, id: [u8; 16]) -> Result<Option<String>, RpcError> {
    db.read(move |c| {
        use rusqlite::OptionalExtension;
        c.query_row(
            "SELECT state FROM deployments WHERE id = ?1",
            [id.as_slice()],
            |r| r.get(0),
        )
        .optional()
    })
    .await
    .map_err(db_error)
}

/// Moves the deployment to `to`, through the main path's intermediate phases when needed.
async fn go(
    machines: &StateMachines,
    db: &Database,
    id: [u8; 16],
    to: &str,
    reason: Option<String>,
) -> Result<(), RpcError> {
    let from = state_of(db, id).await?.unwrap_or_default();
    if from == to {
        return Ok(());
    }
    let m = Entity::Deployment.machine();
    let mut path = vec![to];
    if !m.allows(&from, to) {
        // Through the phases between them (preparing → … → to).
        let start = PHASES.iter().position(|p| m.allows(&from, p));
        let end = PHASES.iter().position(|p| *p == to);
        if let (Some(a), Some(b)) = (start, end)
            && a <= b
        {
            path = PHASES[a..=b].to_vec();
        }
    }
    for state in path {
        machines
            .transition(
                Entity::Deployment,
                id,
                state,
                reason.clone(),
                id,
                |_| Ok(()),
            )
            .await
            .map_err(RpcError::from)?;
    }
    Ok(())
}

async fn finish(
    machines: &StateMachines,
    db: &Database,
    d: &Deployment,
    to: &str,
    failure: Option<&RpcError>,
) -> Result<(), RpcError> {
    let code = failure.and_then(|e| e.data["code"].as_str().map(str::to_owned));
    let reason = failure.map(|e| e.message.clone());
    let (id, env, at) = (d.id, d.environment_id, now());
    machines
        .transition(Entity::Deployment, id, to, reason, id, move |tx| {
            tx.execute(
                "UPDATE deployments SET failure_code = ?1, finished_at = ?2 WHERE id = ?3",
                rusqlite::params![code, at, id.as_slice()],
            )?;
            tx.execute(
                "DELETE FROM locks WHERE environment_id = ?1 AND deployment_id = ?2",
                rusqlite::params![env.as_slice(), id.as_slice()],
            )
            .map(drop)
        })
        .await
        .map_err(RpcError::from)?;
    let data = json!({
        "rid": d.rid, "environment": d.environment, "state": to,
        "failure_code": failure.and_then(|e| e.data["code"].as_str()),
    });
    let (project, release) = (d.project, d.release);
    db.write(move |tx| {
        let mut event = AuditEvent::new("deployment.finish", data);
        event.project_id = Some(project);
        event.subject_type = Some("deployment".into());
        event.subject_id = Some(id);
        event.correlation_id = Some(id);
        event
            .data
            .insert("release_id".into(), json!(uuid_string(&release)));
        audit::record(tx, &event).map(drop)
    })
    .await
    .map_err(db_error)
}

/// Takes the engine-side environment lock, waiting for an active holder (§8.1 `locking`).
async fn lock(
    db: &Database,
    d: &Deployment,
    token: &CancelToken,
    log: &(dyn Fn(&str) + Sync),
) -> Result<(), RpcError> {
    let start = std::time::Instant::now();
    let mut said = false;
    loop {
        token.checkpoint()?;
        let (env, id, at) = (d.environment_id, d.id, now());
        let holder: Option<Vec<u8>> = db
            .write(move |tx| {
                use rusqlite::OptionalExtension;
                let held: Option<(Vec<u8>, String)> = tx
                    .query_row(
                        "SELECT l.deployment_id, d.state FROM locks l JOIN deployments d ON d.id = l.deployment_id
                         WHERE l.environment_id = ?1",
                        [env.as_slice()],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                if let Some((holder, state)) = &held {
                    let finished = Entity::Deployment.machine().terminal.contains(&state.as_str())
                        || state == "failed"
                        || state == "interrupted";
                    if holder.as_slice() != id.as_slice() && !finished {
                        return Ok(Some(holder.clone()));
                    }
                    tx.execute("DELETE FROM locks WHERE environment_id = ?1", [env.as_slice()])?;
                }
                tx.execute(
                    "INSERT INTO locks (environment_id, deployment_id, acquired_at, server_lock) VALUES (?1, ?2, ?3, 'not_taken')",
                    rusqlite::params![env.as_slice(), id.as_slice(), at],
                )?;
                Ok(None)
            })
            .await
            .map_err(db_error)?;
        let Some(holder) = holder else {
            return Ok(());
        };
        if start.elapsed() >= LOCK_WAIT {
            return Err(RpcError::veltrix(
                "DEPLOY_ENVIRONMENT_BUSY",
                format!(
                    "another deployment to {} has held it for 15 minutes",
                    d.environment
                ),
                json!({ "holder": holder.try_into().map(|h: [u8; 16]| uuid_string(&h)).unwrap_or_default() }),
            ));
        }
        if !said {
            log("Waiting for another deployment to this environment to finish");
            said = true;
        }
        tokio::select! {
            () = tokio::time::sleep(LOOK) => {}
            reason = token.cancelled() => return Err(Cancelled { reason }.into()),
        }
    }
}

async fn release_lock(db: &Database, d: &Deployment) -> Result<(), RpcError> {
    let (env, id) = (d.environment_id, d.id);
    db.write(move |tx| {
        tx.execute(
            "DELETE FROM locks WHERE environment_id = ?1 AND deployment_id = ?2",
            rusqlite::params![env.as_slice(), id.as_slice()],
        )
        .map(drop)
    })
    .await
    .map_err(db_error)
}

/// The environment file now (for `verifying`), from the project folder.
async fn env_file_now(db: &Database, d: &Deployment) -> Result<Vec<u8>, RpcError> {
    let project = crate::projects::get_one(db, d.project)
        .await
        .map_err(db_error)?
        .ok_or_else(|| internal("the project is gone"))?;
    let path = std::path::PathBuf::from(project["path"].as_str().unwrap_or_default())
        .join(crate::config::rules::environment_file(&d.environment));
    std::fs::read(path).map_err(|e| {
        RpcError::veltrix(
            "VALIDATION_CONFIG_INVALID",
            format!("{}.json can't be read: {}", d.environment, e.kind()),
            json!({ "environment": d.environment }),
        )
    })
}

/// Pre-flight (§8.1): readiness, the diff, and the approval when the policy requires one.
/// Returns the diff hash and the approval to use, or an error that ends the deployment.
#[allow(clippy::too_many_arguments)]
async fn preflight(
    db: &Database,
    machines: &StateMachines,
    scheduler: &Scheduler,
    d: &Deployment,
    env_file: &[u8],
    ctx: &JobContext,
    log: &(dyn Fn(&str) + Sync),
) -> Result<(String, Option<[u8; 16]>), RpcError> {
    go(machines, db, d.id, "readiness", None).await?;
    let env: Value = serde_json::from_slice(env_file).unwrap_or(Value::Null);
    let policies = policies(&env, &d.env_kind);
    let report = readiness(db, d, &env, &policies).await?;
    let (diff, diff_hash) = interim_diff(d, env_file);
    let (report_id, diff_id) = (
        crate::ipc::secret::uuid_v7_bytes().map_err(internal)?,
        crate::ipc::secret::uuid_v7_bytes().map_err(internal)?,
    );
    {
        let (r, df, h, at) = (report.clone(), diff.clone(), diff_hash.clone(), now());
        let d2 = d.clone();
        db.write(move |tx| {
            let c = &r["counts"];
            let n = |k: &str| c[k].as_i64().unwrap_or(0);
            tx.execute(
                "INSERT INTO readiness_reports (id, project_id, environment_id, release_id, server_id, report, report_hash,
                   passed, failed, warning, not_run, unknown, blocking, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                rusqlite::params![
                    report_id.as_slice(), d2.project.as_slice(), d2.environment_id.as_slice(), d2.release.as_slice(),
                    d2.server.map(|s| s.to_vec()), r.to_string(), approvals::binding_hash(&r),
                    n("passed"), n("failed"), n("warning"), n("not_run"), n("unknown"),
                    i64::from(r["blocking"] == true), at
                ],
            )?;
            tx.execute(
                "INSERT INTO deployment_diffs (id, project_id, environment_id, to_release_id, diff, diff_hash, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![diff_id.as_slice(), d2.project.as_slice(), d2.environment_id.as_slice(), d2.release.as_slice(), df.to_string(), h, at],
            )?;
            tx.execute(
                "UPDATE deployments SET readiness_report_id = ?1, diff_id = ?2 WHERE id = ?3",
                rusqlite::params![report_id.as_slice(), diff_id.as_slice(), d2.id.as_slice()],
            )
            .map(drop)
        })
        .await
        .map_err(db_error)?;
    }
    let c = &report["counts"];
    log(&format!(
        "Readiness: {} passed, {} failed, {} warnings, {} not run, {} unknown",
        c["passed"], c["failed"], c["warning"], c["not_run"], c["unknown"]
    ));
    if report["blocking"] == true {
        let blockers: Vec<&str> = report["checks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["blocks"] == true)
            .filter_map(|c| c["title"].as_str())
            .collect();
        return Err(RpcError::veltrix(
            "DEPLOY_POLICY_BLOCKED",
            format!(
                "{}'s policy blocks this deployment: {}",
                d.environment,
                blockers.join(", ")
            ),
            json!({ "blocking": blockers }),
        ));
    }
    if policies["require_approval"] != true {
        return Ok((diff_hash, None));
    }
    // Approval before the lock (DP8). The approval exists before the state says
    // it's awaited, so an Approve that sees `awaiting_approval` always finds it.
    let expires_at = policies["approval_expires"]
        .as_str()
        .and_then(crate::pipeline::parse_duration)
        .map(|w| {
            crate::instance::rfc3339_utc_millis(
                crate::idempotency::now_millis()
                    .saturating_add(u64::try_from(w.as_millis()).unwrap_or(u64::MAX)),
            )
        });
    let b = bindings(d, &diff_hash);
    let approval = approvals::request_fresh(
        machines,
        db,
        approvals::NewApproval {
            subject_type: "deployment",
            subject_id: d.id,
            bindings: b.clone(),
            expires_at,
            project: Some(d.project),
            action: "deployment.request",
            data: json!({ "rid": d.rid, "environment": d.environment, "diff_hash": diff_hash }),
            correlation_id: d.id,
        },
    )
    .await?;
    go(machines, db, d.id, "awaiting_approval", None).await?;
    log("Waiting for approval (Approve or Reject the deployment)");
    scheduler
        .wait_for_approval(ctx.id, "deployment", d.id)
        .await?;
    let outcome = loop {
        if let Some(reason) = ctx.token.reason() {
            approvals::invalidate(machines, db, approval, "the deployment was cancelled", d.id)
                .await?;
            break Err(Cancelled { reason }.into());
        }
        let a = approvals::get(db, approval)
            .await?
            .ok_or_else(|| internal("the deployment's approval is gone"))?;
        match a.state.as_str() {
            "approved" => break Ok(()),
            "rejected" => {
                break Err(RpcError::veltrix(
                    "DEPLOY_REJECTED",
                    "the deployment was rejected",
                    json!({ "approval_id": uuid_string(&approval) }),
                ));
            }
            "pending" if a.overdue(&now()) => {
                approvals::expire(machines, db, approval, d.id).await?;
                break Err(expired(approval));
            }
            "expired" => break Err(expired(approval)),
            "pending" => tokio::time::sleep(LOOK).await,
            other => break Err(internal(format!("the deployment's approval is {other}"))),
        }
    };
    scheduler.end_wait(ctx.id, d.id).await?;
    outcome.map(|()| (diff_hash, Some(approval)))
}

fn expired(approval: [u8; 16]) -> RpcError {
    RpcError::veltrix(
        "DEPLOY_APPROVAL_EXPIRED",
        "nobody approved the deployment before its approval expired",
        json!({ "approval_id": uuid_string(&approval) }),
    )
}

/// The steps already recorded as succeeded (a resumed job), by key.
async fn done_steps(db: &Database, id: [u8; 16]) -> Result<Vec<(i64, String)>, RpcError> {
    db.read(move |c| {
        let mut stmt = c.prepare(
            "SELECT seq, key FROM deployment_steps WHERE deployment_id = ?1 AND outcome = 'succeeded' ORDER BY seq",
        )?;
        stmt.query_map([id.as_slice()], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    })
    .await
    .map_err(db_error)
}

async fn record_step(
    db: &Database,
    id: [u8; 16],
    key: &str,
    outcome: &str,
    verify: Option<Value>,
    error: Option<Value>,
    started: String,
) -> Result<(), RpcError> {
    let (key, outcome, at) = (key.to_owned(), outcome.to_owned(), now());
    let row = crate::ipc::secret::uuid_v7_bytes().map_err(internal)?;
    db.write(move |tx| {
        let seq: i64 = tx.query_row(
            "SELECT COALESCE(MAX(seq), -1) + 1 FROM deployment_steps WHERE deployment_id = ?1",
            [id.as_slice()],
            |r| r.get(0),
        )?;
        tx.execute(
            "INSERT INTO deployment_steps (id, deployment_id, seq, key, outcome, verify, error, started_at, finished_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            rusqlite::params![
                row.as_slice(), id.as_slice(), seq, key, outcome,
                verify.map(|v| v.to_string()), error.map(|v| v.to_string()), started, at
            ],
        )?;
        if outcome == "succeeded" {
            // The job's checkpoint, in the same transaction (§8.1).
            tx.execute(
                "UPDATE jobs SET checkpoint = ?1 WHERE id = ?2",
                rusqlite::params![json!({ "step": key, "seq": seq }).to_string(), id.as_slice()],
            )?;
        }
        Ok(())
    })
    .await
    .map_err(db_error)
}

/// What the server lock and the steps need besides the deployment.
struct Kit {
    vault: Option<Arc<crate::vault::VaultState>>,
    runtime: Arc<crate::runtime::RuntimeState>,
    data: std::path::PathBuf,
    timing: serverlock::Timing,
    health_wait: Duration,
}

impl Kit {
    fn step_ctx(
        &self,
        db: &Arc<Database>,
        d: &Deployment,
        env_file: &[u8],
        ctx: &JobContext,
        token: CancelToken,
    ) -> StepCtx {
        let (log, progress, protect) = (ctx.clone(), ctx.clone(), ctx.clone());
        StepCtx {
            deployment: Arc::new(d.clone()),
            database: Arc::clone(db),
            env_file: Arc::new(env_file.to_vec()),
            vault: self.vault.clone(),
            runtime: Arc::clone(&self.runtime),
            data: self.data.clone(),
            health_wait: self.health_wait,
            log: Arc::new(move |line: &str| log.log(Stream::System, None, line)),
            progress: Arc::new(move |v: Value| progress.progress(v)),
            protect: Arc::new(move |name: &str, value: &secrecy::SecretString| {
                protect.protect(name, value)
            }),
            token,
        }
    }
}

/// The whole deployment (the job's work; see the module docs).
#[allow(clippy::too_many_arguments)]
async fn run(
    db: &Arc<Database>,
    machines: &StateMachines,
    scheduler: &Scheduler,
    d: &Deployment,
    env_file: &str,
    steps_of: fn(&Deployment) -> Option<Vec<Step>>,
    kit: &Kit,
    ctx: &JobContext,
    log: &(dyn Fn(&str) + Sync),
) -> Result<Value, RpcError> {
    // The row, the first time.
    if state_of(db, d.id).await?.is_none() {
        let d2 = d.clone();
        let at = now();
        machines
            .create(Entity::Deployment, d.id, "queued", d.id, move |tx| {
                tx.execute(
                    "INSERT INTO deployments (id, project_id, environment_id, server_id, release_id, kind, method, state, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, 'deploy', ?6, 'queued', ?7)",
                    rusqlite::params![
                        d2.id.as_slice(), d2.project.as_slice(), d2.environment_id.as_slice(),
                        d2.server.map(|s| s.to_vec()), d2.release.as_slice(), d2.method, at
                    ],
                )
                .map(drop)
            })
            .await
            .map_err(RpcError::from)?;
    }
    let steps = steps_of(d).ok_or_else(|| not_ready(&d.method))?;
    let env_bytes = env_file.as_bytes().to_vec();
    let mut held = None;
    let outcome = lifecycle(
        db, machines, scheduler, d, &env_bytes, &steps, kit, &mut held, ctx, log,
    )
    .await;
    match outcome {
        Ok(v) => {
            if let Some(h) = held.take() {
                h.release(log).await;
            }
            finish(machines, db, d, "succeeded", None).await?;
            log("Deployed");
            Ok(v)
        }
        Err((e, phase, done)) => {
            let cancelled = e.data["code"] == "JOB_CANCELLED" || ctx.token.reason().is_some();
            // Once the lock is lost another deployment owns the server: nothing is undone, also
            // when the step failed for a reason of its own.
            let lost = e.data["code"] == "LOCK_LOST"
                || match &held {
                    Some(h) if !done.is_empty() => h.refresh_now().await.is_err(),
                    _ => false,
                };
            if lost && before_activation(&phase) {
                log("Nothing was undone: another deployment holds the server lock now");
            } else if before_activation(&phase) {
                let sctx = kit.step_ctx(db, d, &env_bytes, ctx, CancelToken::new());
                undo(db, d, &steps, &done, sctx, log).await;
            }
            if let Some(h) = held.take() {
                h.release(log).await;
            }
            let to = if cancelled && before_activation(&phase) {
                "cancelled"
            } else {
                "failed"
            };
            // `awaiting_approval → failed` isn't a transition: a rejection or expiry cancels.
            let to = if phase == "awaiting_approval" {
                "cancelled"
            } else {
                to
            };
            finish(machines, db, d, to, Some(&e)).await?;
            Err(e)
        }
    }
}

fn not_ready(method: &str) -> RpcError {
    RpcError::veltrix(
        "DEPLOY_METHOD_NOT_READY",
        format!("VELTRIX can't deploy with {method} yet"),
        json!({ "method": method }),
    )
}

/// Pre-flight, lock, verify and the steps. On an error: the error, the phase it happened in,
/// and the steps that completed.
#[allow(clippy::too_many_arguments)]
async fn lifecycle(
    db: &Arc<Database>,
    machines: &StateMachines,
    scheduler: &Scheduler,
    d: &Deployment,
    env_file: &[u8],
    steps: &[Step],
    kit: &Kit,
    held: &mut Option<serverlock::Held>,
    ctx: &JobContext,
    log: &(dyn Fn(&str) + Sync),
) -> Result<Value, (RpcError, String, Vec<usize>)> {
    let phase = |db: &Arc<Database>| {
        let db = Arc::clone(db);
        let id = d.id;
        async move { state_of(&db, id).await.ok().flatten().unwrap_or_default() }
    };
    let fail = |e: RpcError, p: String| (e, p, Vec::new());
    // Pre-flight, then the lock; back to pre-flight when the diff changed under the lock.
    let mut file = env_file.to_vec();
    let approval = loop {
        let (hash, approval) = match preflight(db, machines, scheduler, d, &file, ctx, log).await {
            Ok(v) => v,
            Err(e) => return Err(fail(e, phase(db).await)),
        };
        if let Err(e) = go(machines, db, d.id, "locking", None).await {
            return Err(fail(e, phase(db).await));
        }
        if let Err(e) = lock(db, d, &ctx.token, log).await {
            return Err(fail(e, "locking".into()));
        }
        if d.server.is_some() && d.method != "local" {
            let job_log: serverlock::Log = {
                let c = ctx.clone();
                Arc::new(move |line: &str| c.log(Stream::System, None, line))
            };
            match serverlock::take(
                db,
                kit.vault.as_deref(),
                scheduler,
                d,
                ctx.id,
                &ctx.token,
                kit.timing,
                job_log,
            )
            .await
            {
                Ok(h) => *held = Some(h),
                Err(e) => return Err(fail(e, "locking".into())),
            }
        }
        if let Err(e) = go(machines, db, d.id, "verifying", None).await {
            return Err(fail(e, phase(db).await));
        }
        let now_file = match env_file_now(db, d).await {
            Ok(f) => f,
            Err(e) => return Err(fail(e, "verifying".into())),
        };
        let (_, now_hash) = interim_diff(d, &now_file);
        if now_hash == hash {
            break approval;
        }
        log("The environment changed after pre-flight: checking again");
        if let Some(a) = approval {
            let _ =
                approvals::invalidate(machines, db, a, "the deployment diff changed", d.id).await;
        }
        if let Some(h) = held.take() {
            h.release(log).await;
        }
        let _ = release_lock(db, d).await;
        file = now_file;
    };
    if let Some(a) = approval {
        let (_, hash) = interim_diff(d, &file);
        if let Err(e) = approvals::consume(machines, db, a, &bindings(d, &hash), d.id).await {
            return Err(fail(e.into(), "verifying".into()));
        }
        let id = d.id;
        if let Err(e) = db
            .write(move |tx| {
                tx.execute(
                    "UPDATE deployments SET approval_id = ?1 WHERE id = ?2",
                    rusqlite::params![a.as_slice(), id.as_slice()],
                )
                .map(drop)
            })
            .await
        {
            return Err(fail(db_error(e), "verifying".into()));
        }
    }

    // The steps.
    let recorded = done_steps(db, d.id)
        .await
        .map_err(|e| fail(e, "verifying".into()))?;
    let sctx = kit.step_ctx(db, d, &file, ctx, ctx.token.clone());
    let mut done = Vec::new();
    for (i, step) in steps.iter().enumerate() {
        if let Err(e) = ctx.token.checkpoint() {
            return Err((e.into(), phase(db).await, done));
        }
        if let Err(e) = go(machines, db, d.id, step.phase, None).await {
            return Err((e, phase(db).await, done));
        }
        // The server lock names the step, and is refreshed before each one.
        if let Some(h) = held.as_ref() {
            h.set_step(step.phase);
            if let Err(e) = h.refresh_now().await {
                return Err((e, step.phase.to_owned(), done));
            }
        }
        let started = now();
        let again = recorded.iter().any(|(_, k)| k == step.key);
        if !again {
            log(&format!("{}: running", step.key));
            if let Err(e) = (step.run)(sctx.clone()).await {
                let _ = record_step(
                    db,
                    d.id,
                    step.key,
                    "failed",
                    None,
                    Some(e.data.clone()),
                    started,
                )
                .await;
                if step.undo_partial {
                    done.push(i);
                }
                return Err((e, step.phase.to_owned(), done));
            }
        }
        match (step.verify)(sctx.clone()).await {
            Ok(v) => {
                if !again
                    && let Err(e) =
                        record_step(db, d.id, step.key, "succeeded", Some(v), None, started).await
                {
                    return Err((e, step.phase.to_owned(), done));
                }
                done.push(i);
                if held.as_ref().is_some_and(serverlock::Held::lost) {
                    return Err((serverlock::lost_error(d), step.phase.to_owned(), done));
                }
            }
            Err(e) => {
                let _ = record_step(
                    db,
                    d.id,
                    step.key,
                    "failed",
                    None,
                    Some(e.data.clone()),
                    started,
                )
                .await;
                if step.undo_partial {
                    done.push(i);
                }
                return Err((e, step.phase.to_owned(), done));
            }
        }
    }
    Ok(json!({ "deployment_id": uuid_string(&d.id), "steps": steps.len() }))
}

/// Undoes completed steps newest first (before activation), and one that stopped half-way when
/// its undo can ([`Step::undo_partial`]).
async fn undo(
    db: &Arc<Database>,
    d: &Deployment,
    steps: &[Step],
    done: &[usize],
    // Its token is new: undoing goes on after a cancel.
    sctx: StepCtx,
    log: &(dyn Fn(&str) + Sync),
) {
    for &i in done.iter().rev() {
        let step = &steps[i];
        let Some(u) = &step.undo else {
            continue;
        };
        let started = now();
        match u(sctx.clone()).await {
            Ok(_) => {
                log(&format!("{}: undone", step.key));
                let _ = record_step(db, d.id, step.key, "undone", None, None, started).await;
            }
            Err(e) => log(&format!("{}: couldn't be undone ({})", step.key, e.message)),
        }
    }
}

// ---------------------------------------------------------------- reading and deciding

fn row_json(c: &rusqlite::Connection, id: [u8; 16]) -> rusqlite::Result<Option<Value>> {
    use rusqlite::OptionalExtension;
    let base = c
        .query_row(
            "SELECT d.id, d.state, d.kind, d.method, d.failure_code, d.created_at, d.finished_at,
                    e.name, e.kind, r.rid, r.digest, d.server_id, s.label, rr.report, df.diff_hash, d.approval_id
             FROM deployments d JOIN environments e ON e.id = d.environment_id
             JOIN releases r ON r.id = d.release_id
             LEFT JOIN servers s ON s.id = d.server_id
             LEFT JOIN readiness_reports rr ON rr.id = d.readiness_report_id
             LEFT JOIN deployment_diffs df ON df.id = d.diff_id
             WHERE d.id = ?1",
            [id.as_slice()],
            |r| {
                let uuid = |b: Option<Vec<u8>>| {
                    b.and_then(|v| <[u8; 16]>::try_from(v).ok())
                        .map(|v| uuid_string(&v))
                };
                Ok(json!({
                    "deployment_id": uuid(r.get(0)?), "state": r.get::<_, String>(1)?,
                    "kind": r.get::<_, String>(2)?, "method": r.get::<_, String>(3)?,
                    "failure_code": r.get::<_, Option<String>>(4)?, "created_at": r.get::<_, String>(5)?,
                    "finished_at": r.get::<_, Option<String>>(6)?, "environment": r.get::<_, String>(7)?,
                    "environment_kind": r.get::<_, String>(8)?, "rid": r.get::<_, String>(9)?,
                    "digest": r.get::<_, String>(10)?, "server_id": uuid(r.get(11)?),
                    "server_label": r.get::<_, Option<String>>(12)?,
                    "readiness": r.get::<_, Option<String>>(13)?.and_then(|s| serde_json::from_str::<Value>(&s).ok()),
                    "diff_hash": r.get::<_, Option<String>>(14)?, "approval_id": uuid(r.get(15)?),
                }))
            },
        )
        .optional()?;
    let Some(mut v) = base else {
        return Ok(None);
    };
    let mut stmt = c.prepare(
        "SELECT seq, key, outcome, verify, error, started_at, finished_at FROM deployment_steps
         WHERE deployment_id = ?1 ORDER BY seq",
    )?;
    let steps: Vec<Value> = stmt
        .query_map([id.as_slice()], |r| {
            let parse = |s: Option<String>| s.and_then(|s| serde_json::from_str::<Value>(&s).ok());
            Ok(json!({
                "seq": r.get::<_, i64>(0)?, "key": r.get::<_, String>(1)?, "outcome": r.get::<_, String>(2)?,
                "verify": parse(r.get(3)?), "error": parse(r.get(4)?),
                "started_at": r.get::<_, String>(5)?, "finished_at": r.get::<_, String>(6)?,
            }))
        })?
        .collect::<Result<_, _>>()?;
    v["steps"] = json!(steps);
    Ok(Some(v))
}

/// `deployment.get`: the deployment with its readiness report, diff hash and steps.
pub async fn get(db: &Database, project: [u8; 16], id: [u8; 16]) -> Result<Value, RpcError> {
    let v = db
        .read(move |c| {
            let owned: Option<Vec<u8>> = {
                use rusqlite::OptionalExtension;
                c.query_row(
                    "SELECT project_id FROM deployments WHERE id = ?1",
                    [id.as_slice()],
                    |r| r.get(0),
                )
                .optional()?
            };
            if owned.as_deref() != Some(project.as_slice()) {
                return Ok(None);
            }
            row_json(c, id)
        })
        .await
        .map_err(db_error)?;
    let mut v = v.ok_or_else(|| not_found(id))?;
    v["lock"] = lock_json(db, id).await?;
    if let Some(a) = approvals::of_subject(db, "deployment", id).await? {
        v["approval"] = json!({
            "approval_id": uuid_string(&a.id), "state": a.state, "requested_at": a.requested_at,
            "expires_at": a.expires_at, "decided_at": a.decided_at,
        });
    } else {
        v["approval"] = Value::Null;
    }
    Ok(json!({ "deployment": v }))
}

/// The locks a deployment holds or waits on now: the engine lock, the server lock's state
/// and expiry (server time), the lock it found held by another deployment, and whether
/// taking over a stale one was asked for. `null` when it holds no engine lock.
async fn lock_json(db: &Database, id: [u8; 16]) -> Result<Value, RpcError> {
    db.read(move |c| {
        use rusqlite::OptionalExtension;
        c.query_row(
            "SELECT acquired_at, server_lock, server_lock_expires_at, server_lock_holder, takeover
             FROM locks WHERE deployment_id = ?1",
            [id.as_slice()],
            |r| {
                Ok(json!({
                    "acquired_at": r.get::<_, String>(0)?,
                    "server_lock": r.get::<_, String>(1)?,
                    "server_lock_expires_at": r.get::<_, Option<i64>>(2)?,
                    "held_by": r.get::<_, Option<String>>(3)?
                        .and_then(|s| serde_json::from_str::<Value>(&s).ok()),
                    "takeover": r.get::<_, Option<String>>(4)?,
                }))
            },
        )
        .optional()
        .map(|v| v.unwrap_or(Value::Null))
    })
    .await
    .map_err(db_error)
}

fn not_found(id: [u8; 16]) -> RpcError {
    RpcError::veltrix(
        "DEPLOY_NOT_FOUND",
        "there's no such deployment in this project",
        json!({ "deployment_id": uuid_string(&id) }),
    )
}

/// `deployment.list {environment?}`: the project's deployments, newest first (at most 100).
pub async fn list(
    db: &Database,
    project: [u8; 16],
    environment: Option<String>,
) -> Result<Value, RpcError> {
    let rows = db
        .read(move |c| {
            let mut stmt = c.prepare(
                "SELECT d.id FROM deployments d JOIN environments e ON e.id = d.environment_id
                 WHERE d.project_id = ?1 AND (?2 IS NULL OR e.name = ?2)
                 ORDER BY d.created_at DESC LIMIT 100",
            )?;
            let ids: Vec<Vec<u8>> = stmt
                .query_map(rusqlite::params![project.as_slice(), environment], |r| {
                    r.get(0)
                })?
                .collect::<Result<_, _>>()?;
            let mut out = Vec::new();
            for id in ids {
                if let Ok(id) = <[u8; 16]>::try_from(id)
                    && let Some(mut v) = row_json(c, id)?
                {
                    // The list leaves out the report and steps.
                    if let Some(o) = v.as_object_mut() {
                        o.remove("readiness");
                        o.remove("steps");
                    }
                    out.push(v);
                }
            }
            Ok(out)
        })
        .await
        .map_err(db_error)?;
    Ok(json!({ "deployments": rows }))
}

/// The deployment's pending approval, for `deployment.approve`/`reject`.
async fn pending_approval(
    db: &Database,
    project: [u8; 16],
    id: [u8; 16],
) -> Result<(approvals::Approval, Value), RpcError> {
    let d = get(db, project, id).await?["deployment"].clone();
    let a = approvals::of_subject(db, "deployment", id)
        .await?
        .filter(|a| a.state == "pending")
        .ok_or_else(|| {
            RpcError::veltrix(
                "DEPLOY_NOT_AWAITING_APPROVAL",
                "this deployment isn't waiting for approval",
                json!({ "deployment_id": uuid_string(&id), "state": d["state"] }),
            )
        })?;
    Ok((a, d))
}

/// What approving asks the user to confirm in the native dialog (high-risk).
pub async fn approve_requirement(
    db: &Database,
    project: [u8; 16],
    id: [u8; 16],
) -> Result<crate::confirm::Requirement, RpcError> {
    let (a, d) = pending_approval(db, project, id).await?;
    let text = format!(
        "Deploy release {} to {} ({}) on {}?\n\nDigest: {}\nReadiness: {} passed, {} not run.",
        d["rid"].as_str().unwrap_or_default(),
        d["environment"].as_str().unwrap_or_default(),
        d["environment_kind"].as_str().unwrap_or_default(),
        d["server_label"].as_str().unwrap_or("no server"),
        d["digest"].as_str().unwrap_or_default(),
        d["readiness"]["counts"]["passed"],
        d["readiness"]["counts"]["not_run"],
    );
    Ok(crate::confirm::Requirement::new(text)
        .bind("approval_id", json!(uuid_string(&a.id)))
        .bind("binding_hash", json!(a.binding_hash)))
}

/// `deployment.approve` / `deployment.reject`: decides the pending approval once (audited).
pub async fn decide(
    machines: &StateMachines,
    db: &Database,
    project: [u8; 16],
    id: [u8; 16],
    approve: bool,
    device_auth: Option<bool>,
    correlation_id: Option<[u8; 16]>,
) -> Result<Value, RpcError> {
    let (a, d) = pending_approval(db, project, id).await?;
    let decided = approvals::decide(
        machines,
        db,
        a.id,
        approvals::Decision {
            approve,
            native_dialog: approve,
            device_auth,
            action: if approve {
                "deployment.approve"
            } else {
                "deployment.reject"
            },
            data: json!({ "deployment_id": uuid_string(&id), "rid": d["rid"], "environment": d["environment"] }),
            project: Some(project),
            correlation_id: correlation_id.unwrap_or(a.id),
        },
    )
    .await
    .map_err(|e| match e {
        approvals::ApprovalError::AlreadyDecided(_) => RpcError::veltrix(
            "DEPLOY_NOT_AWAITING_APPROVAL",
            "the deployment was decided in the meantime",
            json!({ "deployment_id": uuid_string(&id) }),
        ),
        approvals::ApprovalError::Expired => expired(a.id),
        e => e.into(),
    })?;
    Ok(
        json!({ "approval_id": uuid_string(&a.id), "decision": decided.state, "decided_at": decided.decided_at }),
    )
}

pub mod envfile;
pub mod files;
pub mod prepare;
pub mod serverlock;
pub mod session;

#[cfg(test)]
mod tests;
