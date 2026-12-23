//! Pipeline runs: starting them and executing their DAG (Engine Spec §6.1–6.5, §7.1–7.2;
//! Config Spec §5.4; E20-02, owner decisions 2026-12-18).
//!
//! - [`start`] (`pipeline.run.start {ref?}`) plans the run as `pipeline.plan` does, refuses an
//!   invalid configuration, then submits the `pipeline.run` job and records its
//!   `pipeline_runs` row (the next number, the commit, the configuration hash, the pipeline's
//!   name) in state `queued`.
//! - [`RunRunner`] (`pipeline.run`, one per project at a time, 4 h):
//!   1. `preparing`: the configuration at the commit is checked again and goes through the
//!      sensitive-change gate (§6.5). When it's held, the run (and its job) wait in
//!      `waiting_approval` (reason `config_review`) until that configuration hash is approved,
//!      which releases every run held for it, or until cancelled. Time spent waiting for
//!      approval doesn't count against the run's 4 hours (owner decision, 2026-12-18).
//!   2. The run's worktree at the commit, never used by a stage, the run's networks, a volume
//!      for its named artefacts, and the helper image that copies them.
//!   3. The DAG: a stage starts once its dependencies have finished and its conditions hold.
//!      `when.branches` and `when.events` were decided by the plan; `when.status` (default
//!      `on_success`) and `when.paths_changed` are decided now. `on_success` needs every
//!      dependency to have succeeded (a failure with `allow_failure` counts); a dependency
//!      skipped or not run skips it too. `on_failure` needs a dependency that failed without
//!      `allow_failure`. `always` only waits. `paths_changed` compares the commit with the one
//!      this stage last succeeded on in the project; with none, it runs.
//!   4. Each stage that runs is a `pipeline.step` job under the run (owner decision), holding a
//!      container-step slot, with the stage's timeout (else `defaults.timeout`, else 60 min) and
//!      retries (`retry.max`; `on: infrastructure` retries only retryable errors, the default;
//!      `on: failure` any failure). `deployment` stages aren't executable yet (E20-08): they
//!      are *not run* (owner decision), and the run result lists them under `incomplete`, so
//!      it's never shown as fully passed. A `manual_approval` stage is a
//!      `pipeline.gate` job instead ([`gate`], E20-06): while any gate waits, the run waits in
//!      `waiting_approval` (reason `pipeline_gate`).
//!   5. **Workspaces** (E20-03, owner decisions 2026-12-18): every workspace is a copy of the
//!      checkout (`<run>.ws-<n>` next to it, with its own dependency volumes). A stage that
//!      consumes `workspace` takes the one its nearest producing ancestor left; with no
//!      `consumes` at all, its nearest dependency's (so pipelines that don't declare artefacts
//!      keep working); with `consumes` but not `workspace`, a clean copy. A stage that produces
//!      a workspace works on its own copy of what it takes, so the producer's stays as it was;
//!      one that doesn't uses it directly.
//!   6. **Named artefacts** (`{name, path}`): after the producing stage succeeds its path is
//!      copied into the run's artefacts volume (nothing there fails the stage); a stage that
//!      consumes it gets it restored at the same path before it starts (not produced in this
//!      run fails it). They go with the run.
//!   7. The run succeeds when every stage succeeded, was skipped by a condition, or failed with
//!      `allow_failure` (listed under `warnings`). A cancel cancels the running steps.
//!      Everything the run made (containers, networks, volumes, the worktree) goes at the end.
//! - [`StepRunner`] (`pipeline.step`): command stages (`dependency_install`,
//!   `static_analysis`, `test`, `vulnerability_audit`, `custom`) run their commands with
//!   `sh -c` and `set -e` in the stage's image (the derived job images for the catalogue's PHP
//!   CLI and Node.js images), with the §11.2 profile, the package caches, the stage's services
//!   and the pipeline-scope secrets it declares (E18-04). A non-zero exit is
//!   `PIPELINE_STEP_FAILED`. `static_build` runs its commands the same way, then archives its
//!   `output` deterministically (E18-10) into the artefact store; the step's result has the
//!   digest. `image_build` builds the release image. Either one creates the run's release
//!   ([`release`], E20-07); a stage that succeeds with a warning (its image's smoke test
//!   failed or couldn't run) is listed under the run's `warnings`. `compatibility_check` runs Level 1 on the worktree, or Level 2
//!   (with the stage's `targets` and `commands`) on a worktree of its own, so its changes never
//!   reach the run's workspace; a failed check fails the step.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use serde_json::{Map, Value, json};

use super::{branch_matches, checked, plan};
use crate::cancel::{CancelReason, CancelToken};
use crate::compat::{self, level2};
use crate::db::{Database, DbError};
use crate::events::EventBus;
use crate::git::GitState;
use crate::git::cli::{Oid, Repo};
use crate::git::worktree::Worktrees;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::uuid_string;
use crate::joblogs::Stream;
use crate::jobs::{JobContext, JobFuture, JobRunner, Resource, Scheduler, Submission};
use crate::runtime::RuntimeState;
use crate::runtime::build::Tool;
use crate::runtime::container::{
    self, Exit, Host, Labels, RunNetworks, create_run_networks, remove_labelled,
};
use crate::runtime::profile::{self, Job, JobType, NetworkKind};
use crate::runtime::{cache, services, workspace};
use crate::state::{Entity, StateMachines};
use crate::vault::VaultState;

pub const RUN_KIND: &str = "pipeline.run";
pub const STEP_KIND: &str = "pipeline.step";
/// A run's time limit (§6.3).
pub const RUN_TIME: Duration = Duration::from_secs(4 * 60 * 60);
/// A step's default time limit (§6.3).
pub const STEP_TIME: Duration = Duration::from_secs(60 * 60);
/// How often the run looks at its steps and, when held, at approvals.
const POLL: Duration = Duration::from_millis(300);

/// Stage types not executable yet, and the story that brings each.
pub const NOT_YET: &[(&str, &str)] = &[("deployment", "E20-08")];

fn internal(e: impl std::fmt::Display) -> RpcError {
    RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({}))
}

fn db_error(e: DbError) -> RpcError {
    RpcError::veltrix(e.code(), e.to_string(), json!({}))
}

fn now() -> String {
    crate::instance::rfc3339_utc_millis(crate::idempotency::now_millis())
}

/// What one run's steps share while it runs.
struct RunContext {
    project: [u8; 16],
    /// The project's slug (release image tags).
    slug: String,
    commit: Oid,
    /// The commit's author, `Name <email>` (a release's author; owner decision 2026-12-18).
    author: String,
    /// The configuration's hash, and its files as read at the commit (path → parsed value).
    config_hash: String,
    files: BTreeMap<String, Value>,
    /// The run's checkout of the commit, never used by a stage: every workspace is a copy.
    worktree: PathBuf,
    /// The app's root inside the worktree (`""` for the top).
    root: String,
    pipeline: Value,
    catalogue: compat::Catalogue,
    extensions: Vec<String>,
    networks: RunNetworks,
    docker: bollard::Docker,
    host: Host,
    tool: Tool,
    endpoint: String,
    platform: String,
    labels: Labels,
    /// The stages' dependency directories (`vendor`, `node_modules`), from the worktree top.
    dependency_dirs: Vec<String>,
    /// The workspaces made so far; a step names its own by index.
    workspaces: Mutex<Vec<Arc<Ws>>>,
    /// The run's named artefacts: one volume, `/artefacts/<name>/content` in it.
    artefacts: String,
    /// The image the copying helpers run in (the pinned busybox probe).
    helper: String,
}

/// One workspace: a copy of the run's checkout at `dir`, with its dependency volumes.
#[derive(Debug)]
struct Ws {
    dir: PathBuf,
    prepared: workspace::Prepared,
}

impl RunContext {
    fn ws(&self, n: usize) -> Option<Arc<Ws>> {
        self.workspaces.lock().ok()?.get(n).cloned()
    }

    fn all_ws(&self) -> Vec<Arc<Ws>> {
        self.workspaces
            .lock()
            .map(|w| w.clone())
            .unwrap_or_default()
    }

    /// Where workspace `n` goes: next to the checkout, `<run>.ws-<n>`, so the worktree sweep
    /// keeps it while the run is active.
    fn ws_dir(&self, n: usize) -> PathBuf {
        let name = self
            .worktree
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.worktree.with_file_name(format!("{name}.ws-{n}"))
    }

    /// Runs `script` in the helper image with `mounts`, no network; its exit code.
    async fn helper(
        &self,
        worktrees: &std::path::Path,
        mounts: Vec<container::Mount>,
        script: &str,
        token: &CancelToken,
    ) -> Result<i64, RpcError> {
        let spec = container::Spec {
            image: self.helper.clone(),
            cmd: vec!["sh".into(), "-c".into(), script.to_owned()],
            env: Vec::new(),
            workdir: None,
            mounts,
            network: container::Network::None,
            // Root in the helper reads and keeps every owner's files (VM runtimes); on native
            // Linux it runs as the user, whose files they are.
            extra_caps: if self.host.native_linux {
                Vec::new()
            } else {
                container::EXTRA_CAPS
                    .iter()
                    .map(|c| (*c).to_owned())
                    .collect()
            },
            memory: None,
            nano_cpus: None,
            labels: self.labels.clone(),
            dns: None,
        };
        let name = format!(
            "veltrix-{}-copy-{}",
            uuid_string(&self.labels.run.unwrap_or(self.labels.job)),
            uuid_string(&crate::ipc::secret::uuid_v7_bytes().map_err(internal)?)
        );
        match container::run(
            &self.docker,
            &spec,
            &self.host,
            worktrees,
            &name,
            token,
            &|_, _| {},
        )
        .await?
        {
            Exit::Code(c) => Ok(c),
            Exit::Cancelled(_) => Err(RpcError::veltrix(
                "JOB_CANCELLED",
                "the run was cancelled",
                json!({}),
            )),
        }
    }

    /// A new workspace: a copy of the checkout (`from: None`) or of workspace `from`, with
    /// its dependency volumes' contents. Returns its index.
    async fn new_ws(
        &self,
        worktrees: &std::path::Path,
        from: Option<usize>,
        token: &CancelToken,
        log: &(dyn Fn(&str) + Send + Sync),
    ) -> Result<usize, RpcError> {
        let n = self.workspaces.lock().map(|w| w.len()).unwrap_or(0);
        let dir = self.ws_dir(n);
        let source = match from {
            Some(f) => self.ws(f).ok_or_else(|| internal("no such workspace"))?,
            None => Arc::new(Ws {
                dir: self.worktree.clone(),
                prepared: workspace::Prepared::default(),
            }),
        };
        let (src, dst) = (source.dir.clone(), dir.clone());
        tokio::task::spawn_blocking(move || copy_tree(&src, &dst))
            .await
            .map_err(internal)?
            .map_err(|e| internal(format!("the workspace couldn't be copied: {e}")))?;
        let dirs: Vec<&str> = self.dependency_dirs.iter().map(String::as_str).collect();
        let prepared = workspace::prepare(
            &self.docker,
            &self.host,
            &workspace::Request {
                run: crate::ipc::secret::uuid_v7_bytes().map_err(internal)?,
                worktree: &dir,
                dependency_dirs: &dirs,
                layout: workspace::Layout::Bind,
                image: "",
                owner: None,
                labels: &self.labels,
            },
            token,
            log,
        )
        .await?;
        // Dependency volumes: their contents, from the source's volume at the same place.
        for to in prepared.mounts.iter().skip(1) {
            let Some(from) = source.prepared.mounts.iter().find(|m| {
                m.target == to.target && matches!(m.source, container::Source::Volume(_))
            }) else {
                continue;
            };
            let mounts = vec![
                container::Mount {
                    source: from.source.clone(),
                    target: "/from".into(),
                    read_only: true,
                },
                container::Mount {
                    source: to.source.clone(),
                    target: "/to".into(),
                    read_only: false,
                },
            ];
            let code = self
                .helper(worktrees, mounts, "cp -a /from/. /to/", token)
                .await?;
            if code != 0 {
                return Err(internal(format!(
                    "copying {} into the new workspace exited with {code}",
                    to.target
                )));
            }
        }
        if let Ok(mut w) = self.workspaces.lock() {
            w.push(Arc::new(Ws { dir, prepared }));
            return Ok(w.len() - 1);
        }
        Err(internal("the workspaces are unavailable"))
    }

    /// The path of a named artefact inside a workspace container.
    fn in_workspace(&self, path: &str) -> String {
        let mut p = workspace::WORKSPACE.to_owned();
        if !self.root.is_empty() {
            p = format!("{p}/{}", self.root);
        }
        format!("{p}/{}", super::clean(path))
    }

    fn artefact_mounts(
        &self,
        ws: &Ws,
        workspace_read_only: bool,
        artefacts_read_only: bool,
    ) -> Vec<container::Mount> {
        let mut mounts: Vec<container::Mount> = ws
            .prepared
            .mounts
            .iter()
            .map(|m| container::Mount {
                read_only: workspace_read_only || m.read_only,
                ..m.clone()
            })
            .collect();
        mounts.push(container::Mount {
            source: container::Source::Volume(self.artefacts.clone()),
            target: "/artefacts".into(),
            read_only: artefacts_read_only,
        });
        mounts
    }
}

/// Copies `from` to the new folder `to`: folders, files (with their permissions) and links.
fn copy_tree(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let (src, dst) = (e.path(), to.join(e.file_name()));
        let kind = e.file_type()?;
        if kind.is_symlink() {
            #[cfg(unix)]
            std::os::unix::fs::symlink(std::fs::read_link(&src)?, &dst)?;
            #[cfg(not(unix))]
            {
                let target = std::fs::read_link(&src)?;
                let _ = std::fs::write(&dst, target.to_string_lossy().as_bytes());
            }
        } else if kind.is_dir() {
            copy_tree(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

/// A shell word: `'…'` with any `'` inside escaped.
fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// What the run and step runners share.
pub struct Shared {
    pub database: Arc<Database>,
    pub git: Arc<GitState>,
    pub runtime: Arc<RuntimeState>,
    pub vault: Arc<VaultState>,
    /// `<data>`: worktrees and derived images' build contexts.
    pub data: PathBuf,
    pub install: String,
    machines: StateMachines,
    scheduler: OnceLock<Weak<Scheduler>>,
    runs: Mutex<HashMap<[u8; 16], Arc<RunContext>>>,
    /// Runs being cancelled by a newer one (`cancel_previous`): why, for their record.
    replaced: Mutex<HashMap<[u8; 16], String>>,
    /// Run state changes also go to the project's topic, for the runs list (E22-01).
    bus: Option<Arc<EventBus>>,
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("pipeline::run::Shared")
    }
}

impl Shared {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        database: Arc<Database>,
        git: Arc<GitState>,
        runtime: Arc<RuntimeState>,
        vault: Arc<VaultState>,
        data: PathBuf,
        install: String,
        bus: Option<Arc<EventBus>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            machines: StateMachines::new(Arc::clone(&database), bus.clone()),
            bus,
            database,
            git,
            runtime,
            vault,
            data,
            install,
            scheduler: OnceLock::new(),
            runs: Mutex::new(HashMap::new()),
            replaced: Mutex::new(HashMap::new()),
        })
    }

    /// The scheduler the runners submit steps to, once it exists.
    pub fn attach(&self, scheduler: &Arc<Scheduler>) {
        let _ = self.scheduler.set(Arc::downgrade(scheduler));
    }

    fn scheduler(&self) -> Result<Arc<Scheduler>, RpcError> {
        self.scheduler
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| internal("the job scheduler isn't running"))
    }

    fn context(&self, run: &[u8; 16]) -> Option<Arc<RunContext>> {
        self.runs.lock().ok()?.get(run).cloned()
    }

    async fn run_state(
        &self,
        run: [u8; 16],
        to: &str,
        reason: Option<&str>,
        corr: [u8; 16],
    ) -> Result<(), RpcError> {
        let finished = matches!(to, "succeeded" | "failed" | "cancelled");
        let at = now();
        self.machines
            .transition(
                Entity::PipelineRun,
                run,
                to,
                reason.map(str::to_owned),
                corr,
                move |tx| {
                    if finished {
                        tx.execute(
                            "UPDATE pipeline_runs SET finished_at = ?1 WHERE id = ?2",
                            rusqlite::params![at, run.as_slice()],
                        )?;
                    }
                    Ok(())
                },
            )
            .await
            .map(drop)
            .map_err(RpcError::from)?;
        self.announce(run, to).await;
        Ok(())
    }

    /// Tells the run's project topic (`project/<id>`, kind `run`) that it is now `state`.
    /// The state machines runs and approvals change through (the approval sweep, E24-01).
    pub fn machines(&self) -> &StateMachines {
        &self.machines
    }

    /// Publishes `kind` with `data` on `topic`, when there's an event bus (schedules' missed
    /// runs, E23-04).
    pub fn publish(&self, topic: &str, kind: &str, data: Value) {
        if let Some(bus) = &self.bus {
            bus.publish(topic, kind, data);
        }
    }

    async fn announce(&self, run: [u8; 16], state: &str) {
        let Some(bus) = &self.bus else {
            return;
        };
        let row: Option<(Vec<u8>, i64)> = self
            .database
            .read(move |c| {
                use rusqlite::OptionalExtension;
                c.query_row(
                    "SELECT project_id, number FROM pipeline_runs WHERE id = ?1",
                    [run.as_slice()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
            })
            .await
            .ok()
            .flatten();
        if let Some((project, number)) = row
            && let Ok(project) = <[u8; 16]>::try_from(project)
        {
            bus.publish(
                &format!("project/{}", uuid_string(&project)),
                "run",
                json!({ "run_id": uuid_string(&run), "number": number, "state": state }),
            );
        }
    }
}

/// `pipeline.run.list` (E22-01): `project`'s runs, newest first, filtered by state, branch and
/// trigger, `limit` at a time (at most 100) before run number `before`.
pub async fn list(
    db: &Database,
    project: [u8; 16],
    states: Vec<String>,
    branch: Option<String>,
    trigger: Option<String>,
    before: Option<i64>,
    limit: i64,
) -> Result<Value, RpcError> {
    let limit = limit.clamp(1, 100);
    let rows: Vec<Value> = db
        .read(move |c| {
            let mut sql = String::from(
                "SELECT r.id, r.number, r.trigger_type, r.ref_name, r.commit_sha, r.pipeline_name,
                        r.state, r.created_at, j.started_at, r.finished_at, rel.rid
                   FROM pipeline_runs r
                   JOIN jobs j ON j.id = r.id
                   LEFT JOIN releases rel ON rel.id = r.release_id
                  WHERE r.project_id = ?1",
            );
            let mut params: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(project.to_vec())];
            if !states.is_empty() {
                let marks: Vec<String> = states
                    .iter()
                    .map(|st| {
                        params.push(Box::new(st.clone()));
                        format!("?{}", params.len())
                    })
                    .collect();
                sql.push_str(&format!(" AND r.state IN ({})", marks.join(", ")));
            }
            if let Some(b) = branch {
                params.push(Box::new(b));
                sql.push_str(&format!(" AND r.ref_name = ?{}", params.len()));
            }
            if let Some(t) = trigger {
                params.push(Box::new(t));
                sql.push_str(&format!(" AND r.trigger_type = ?{}", params.len()));
            }
            if let Some(n) = before {
                params.push(Box::new(n));
                sql.push_str(&format!(" AND r.number < ?{}", params.len()));
            }
            params.push(Box::new(limit + 1));
            sql.push_str(&format!(" ORDER BY r.number DESC LIMIT ?{}", params.len()));
            let mut stmt = c.prepare(&sql)?;
            stmt.query_map(rusqlite::params_from_iter(params.iter()), |r| {
                let id: Vec<u8> = r.get(0)?;
                Ok(json!({
                    "run_id": uuid_string(&<[u8; 16]>::try_from(id).unwrap_or([0; 16])),
                    "number": r.get::<_, i64>(1)?,
                    "trigger": r.get::<_, String>(2)?,
                    "branch": r.get::<_, Option<String>>(3)?,
                    "commit": r.get::<_, String>(4)?,
                    "pipeline_name": r.get::<_, String>(5)?,
                    "state": r.get::<_, String>(6)?,
                    "created_at": r.get::<_, String>(7)?,
                    "started_at": r.get::<_, Option<String>>(8)?,
                    "finished_at": r.get::<_, Option<String>>(9)?,
                    "release": r.get::<_, Option<String>>(10)?,
                }))
            })?
            .collect()
        })
        .await
        .map_err(db_error)?;
    let more = rows.len() as i64 > limit;
    let runs: Vec<Value> = rows.into_iter().take(limit as usize).collect();
    let next = if more {
        runs.last().and_then(|r| r["number"].as_i64())
    } else {
        None
    };
    Ok(json!({ "runs": runs, "next_before": next }))
}

/// `pipeline.run.start {ref?}` for `project`: the run's ID, number and state.
pub async fn start(
    shared: &Shared,
    project: [u8; 16],
    reference: Option<&str>,
    operation_id: Option<[u8; 16]>,
) -> Result<Value, RpcError> {
    start_with(shared, project, reference, operation_id, Rerun::default()).await
}

/// What makes a run a re-run (E22-05): the run it re-runs, the trigger its conditions were
/// decided by, the branch it ran on, and the stages to run (`None`: all of them).
#[derive(Debug, Clone, Default)]
pub struct Rerun {
    pub of: Option<([u8; 16], i64)>,
    pub plan_trigger: Option<String>,
    pub branch: Option<String>,
    pub stages: Option<Vec<String>>,
    /// What started a triggered run (`{event}` for a Git hook; E23-02), kept as its
    /// `trigger_detail`.
    pub detail: Option<Value>,
}

/// [`start`], or a re-run of an earlier run's commit with `rerun`.
pub async fn start_with(
    shared: &Shared,
    project: [u8; 16],
    reference: Option<&str>,
    operation_id: Option<[u8; 16]>,
    rerun: Rerun,
) -> Result<Value, RpcError> {
    let db = &shared.database;
    let plan_trigger = rerun
        .plan_trigger
        .clone()
        .unwrap_or_else(|| "manual".into());
    let preview = super::preview_on(
        db,
        &shared.git,
        project,
        reference,
        &plan_trigger,
        rerun.branch.as_deref(),
    )
    .await?;
    if preview["valid"] != true {
        let errors = preview["findings"]
            .as_array()
            .map_or(0, |f| f.iter().filter(|x| x["severity"] == "error").count());
        return Err(RpcError::veltrix(
            "VALIDATION_CONFIG_INVALID",
            format!(
                "The configuration at this commit has {errors} error(s); fix them, then run again."
            ),
            json!({ "findings": preview["findings"] }),
        ));
    }
    let id = match operation_id {
        Some(i) => i,
        None => crate::ipc::secret::uuid_v7_bytes().map_err(internal)?,
    };
    // Concurrency (Config Spec §5.4; E20-04): what to do with the project's active runs.
    let concurrency = preview["concurrency"]
        .as_str()
        .unwrap_or("queue")
        .to_owned();
    let active = active_runs(db, project).await?;
    if concurrency == "skip"
        && let Some((other, number, _)) = active.first()
    {
        return skipped(shared, project, id, reference, &preview, *other, *number).await;
    }
    let mut cancelled = Vec::new();
    if concurrency == "cancel_previous" {
        let scheduler = shared.scheduler()?;
        for (other, number, state) in &active {
            let why = "replaced by a newer run (concurrency: cancel_previous)".to_owned();
            if let Ok(mut r) = shared.replaced.lock() {
                r.insert(*other, why.clone());
            }
            scheduler.cancel(*other, id).await?;
            if state == "queued" {
                // It never started, so no runner ends its record.
                let _ = shared.run_state(*other, "cancelled", Some(&why), id).await;
                if let Ok(mut r) = shared.replaced.lock() {
                    r.remove(other);
                }
            }
            cancelled.push(json!({ "run_id": uuid_string(other), "number": number }));
        }
    }
    let commit = preview["commit"].as_str().unwrap_or_default().to_owned();
    let hash = preview["config_hash"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let name = preview["pipeline_name"]
        .as_str()
        .unwrap_or("Pipeline")
        .to_owned();
    // A re-run keeps the branch its run had (its ref is a commit ID).
    let branch = rerun
        .branch
        .clone()
        .or_else(|| preview["branch"].as_str().map(str::to_owned));
    let mut input = Map::new();
    input.insert("commit".into(), json!(commit));
    input.insert("branch".into(), json!(branch));
    input.insert("ref".into(), json!(reference));
    input.insert("trigger".into(), json!(plan_trigger));
    input.insert("config_hash".into(), json!(hash));
    if let Some((_, number)) = rerun.of {
        input.insert("rerun_of".into(), json!(number));
    }
    if let Some(stages) = &rerun.stages {
        input.insert("stages".into(), json!(stages));
    }
    let mut s = Submission::new(id, RUN_KIND, input);
    s.project_id = Some(project);
    let scheduler = shared.scheduler()?;
    let (job_id, _) = scheduler.submit(s).await?;
    // The run's row, in the same state as its job; the runner waits for it. Its ref is the one
    // asked for, else the branch the commit was taken from (the runs list shows it); a
    // re-run's is its run's branch.
    // A polled commit (E23-03) is recorded on its branch too.
    let reference = if rerun.of.is_some() || rerun.branch.is_some() {
        branch.clone()
    } else {
        reference.map(str::to_owned).or(branch.clone())
    };
    // A triggered run records what started it (E23-02); its plan's trigger is its type.
    let trigger_type = if rerun.of.is_some() {
        "rerun".to_owned()
    } else {
        plan_trigger.clone()
    };
    let detail = match rerun.of {
        Some((of, number)) => Some(
            json!({ "rerun_of": uuid_string(&of), "number": number, "only": rerun.stages })
                .to_string(),
        ),
        None => rerun.detail.as_ref().map(Value::to_string),
    };
    shared
        .machines
        .create(Entity::PipelineRun, id, "queued", id, move |tx| {
            let number: i64 = tx.query_row(
                "SELECT COALESCE(MAX(number), 0) + 1 FROM pipeline_runs WHERE project_id = ?1",
                [project.as_slice()],
                |r| r.get(0),
            )?;
            tx.execute(
                "INSERT INTO pipeline_runs (id, project_id, number, trigger_type, trigger_detail,
                   ref_name, commit_sha, config_hash, pipeline_name, state, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'queued', ?10)",
                rusqlite::params![
                    id.as_slice(),
                    project.as_slice(),
                    number,
                    trigger_type,
                    detail,
                    reference,
                    commit,
                    hash,
                    name,
                    now()
                ],
            )?;
            Ok(())
        })
        .await
        .map_err(RpcError::from)?;
    let number: i64 = db
        .read(move |c| {
            c.query_row(
                "SELECT number FROM pipeline_runs WHERE id = ?1",
                [id.as_slice()],
                |r| r.get::<_, i64>(0),
            )
        })
        .await
        .map_err(db_error)?;
    shared.announce(id, "queued").await;
    Ok(json!({
        "job_id": job_id,
        "run_id": job_id,
        "number": number,
        "state": "queued",
        "stream": format!("run/{job_id}"),
        "skipped": false,
        "active_run": null,
        "cancelled": cancelled,
    }))
}

/// The project's runs that haven't finished: ID, number and state, oldest first.
async fn active_runs(
    db: &Database,
    project: [u8; 16],
) -> Result<Vec<([u8; 16], i64, String)>, RpcError> {
    db.read(move |c| {
        let mut stmt = c.prepare(
            "SELECT id, number, state FROM pipeline_runs
             WHERE project_id = ?1 AND state IN ('queued', 'preparing', 'running', 'waiting_approval', 'cancelling')
             ORDER BY number",
        )?;
        stmt.query_map([project.as_slice()], |r| {
            let id: Vec<u8> = r.get(0)?;
            let mut a = [0u8; 16];
            if id.len() == 16 {
                a.copy_from_slice(&id);
            }
            Ok((a, r.get(1)?, r.get(2)?))
        })?
        .collect()
    })
    .await
    .map_err(db_error)
}

/// `concurrency: skip` while `other` is active: the run's job, recorded as skipped at once
/// (no `pipeline_runs` row: a run that never started has no number).
async fn skipped(
    shared: &Shared,
    project: [u8; 16],
    id: [u8; 16],
    reference: Option<&str>,
    preview: &Value,
    other: [u8; 16],
    number: i64,
) -> Result<Value, RpcError> {
    let input = json!({
        "commit": preview["commit"],
        "branch": preview["branch"],
        "ref": reference,
        "trigger": "manual",
        "config_hash": preview["config_hash"],
    })
    .to_string();
    let hash = crate::canonical::canonical_json(
        &serde_json::from_str::<Value>(&input).unwrap_or(Value::Null),
    );
    let input_hash = {
        use sha2::Digest;
        sha2::Sha256::digest(hash.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    shared
        .machines
        .create(Entity::Job, id, "queued", id, move |tx| {
            tx.execute(
                "INSERT INTO jobs (id, kind, project_id, state, input_hash, input, correlation_id, created_at,
                   max_attempts, timeout_ms)
                 VALUES (?1, ?2, ?3, 'queued', ?4, ?5, ?1, ?6, 1, NULL)",
                rusqlite::params![id.as_slice(), RUN_KIND, project.as_slice(), input_hash, input, now()],
            )
            .map(drop)
        })
        .await
        .map_err(RpcError::from)?;
    let result = json!({
        "skipped": true,
        "reason": format!("run {number} is still active (concurrency: skip)"),
        "active_run": uuid_string(&other),
    })
    .to_string();
    let at = now();
    shared
        .machines
        .transition(
            Entity::Job,
            id,
            "skipped",
            Some("concurrency_skip".into()),
            id,
            move |tx| {
                tx.execute(
                    "UPDATE jobs SET finished_at = ?1, result = ?2 WHERE id = ?3",
                    rusqlite::params![at, result, id.as_slice()],
                )
                .map(drop)
            },
        )
        .await
        .map_err(RpcError::from)?;
    Ok(json!({
        "job_id": uuid_string(&id),
        "run_id": null,
        "number": null,
        "state": "skipped",
        "stream": format!("job/{}", uuid_string(&id)),
        "skipped": true,
        "active_run": uuid_string(&other),
        "cancelled": [],
    }))
}

/// A stage's outcome in the run.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Outcome {
    Running([u8; 16]),
    Succeeded,
    /// Succeeded, with a warning (a release whose smoke test failed or couldn't run).
    Warned(String),
    /// Not run in a re-run: it passed in the run re-run (E22-05), and counts as passed.
    Reused(String),
    Failed {
        allowed: bool,
        state: String,
    },
    Skipped(String),
    NotRun(String),
    Cancelled,
}

impl Outcome {
    fn finished(&self) -> bool {
        !matches!(self, Self::Running(_))
    }
}

/// Runs `pipeline.run` jobs.
pub struct RunRunner(pub Arc<Shared>);

impl std::fmt::Debug for RunRunner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RunRunner")
    }
}

impl JobRunner for RunRunner {
    fn kind(&self) -> &'static str {
        RUN_KIND
    }

    fn resources(&self, job: &Submission) -> Vec<Resource> {
        vec![Resource::PipelineRuns(job.project_id.unwrap_or([0; 16]))]
    }

    fn timeout(&self) -> Duration {
        RUN_TIME
    }

    fn retriable(&self, _job: &Submission) -> bool {
        false
    }

    fn run(&self, ctx: JobContext) -> JobFuture {
        let shared = Arc::clone(&self.0);
        Box::pin(async move { run(&shared, &ctx).await })
    }
}

/// The run's row's state, waiting briefly for `start` to have written it.
async fn run_row_state(db: &Database, id: [u8; 16]) -> Result<String, RpcError> {
    for _ in 0..100 {
        let state = db
            .read(move |c| {
                use rusqlite::OptionalExtension;
                c.query_row(
                    "SELECT state FROM pipeline_runs WHERE id = ?1",
                    [id.as_slice()],
                    |r| r.get::<_, String>(0),
                )
                .optional()
            })
            .await
            .map_err(db_error)?;
        if let Some(s) = state {
            return Ok(s);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err(internal("the run's record wasn't written"))
}

#[allow(clippy::too_many_lines)]
async fn run(shared: &Shared, ctx: &JobContext) -> Result<Value, RpcError> {
    let id = ctx.id;
    let corr = id;
    let db = &shared.database;
    let project = ctx
        .project_id
        .ok_or_else(|| internal("a run needs a project"))?;
    let commit = Oid::new(
        ctx.input
            .get("commit")
            .and_then(Value::as_str)
            .unwrap_or(""),
    )
    .map_err(|e| internal(e.to_string()))?;
    let branch = ctx
        .input
        .get("branch")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let trigger = ctx
        .input
        .get("trigger")
        .and_then(Value::as_str)
        .unwrap_or("manual")
        .to_owned();
    let hash = ctx
        .input
        .get("config_hash")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();

    let state = run_row_state(db, id).await?;
    if state == "queued" {
        shared.run_state(id, "preparing", None, corr).await?;
    }
    let token = ctx.token.clone();
    let fail = |e: RpcError| {
        let token = token.clone();
        async move {
            // Cancelled (a user, a newer run, shutdown): whatever failed on the way, it ends so.
            if token.reason().is_some() {
                return end_cancelled(shared, id, &token).await;
            }
            let _ = shared
                .run_state(
                    id,
                    "failed",
                    Some(e.data["code"].as_str().unwrap_or("error")),
                    corr,
                )
                .await;
            Err::<Value, RpcError>(e)
        }
    };

    // 1. The configuration at the commit, checked again, and the gate.
    let row = crate::projects::get_one(db, project)
        .await
        .map_err(db_error)?
        .ok_or_else(|| {
            RpcError::veltrix("PROJECT_NOT_FOUND", "that project doesn't exist", json!({}))
        })?;
    let top = PathBuf::from(row["repository"].as_str().unwrap_or_default());
    let root = super::clean(row["root"].as_str().unwrap_or("."));
    let cli = shared.git.cli()?;
    let (repo, _) = crate::git::trust::open(&cli, db, &top).await?;
    let (local, _) = super::local_branches(&cli, &repo, &ctx.token).await?;
    ctx.log(
        Stream::System,
        Some("prepare"),
        &format!("checking the configuration at {}", &commit.as_str()[..12]),
    );
    let (_, status) = match checked(db, &cli, &repo, &commit, &root, &local, &ctx.token).await {
        Ok(s) => s,
        Err(e) => return fail(e).await,
    };
    if let Err(e) = crate::config::drift::require_valid(&status) {
        return fail(e).await;
    }
    // The configuration's parsed form, for comparing later ones with it once approved (§6.5).
    crate::config::drift::keep_snapshot(db, &status, now())
        .await
        .map_err(db_error)?;
    if !hash.is_empty() && status.hash != hash {
        return fail(internal(
            "the configuration's hash changed for the same commit",
        ))
        .await;
    }
    shared.run_state(id, "running", None, corr).await?;
    match crate::config::sensitive::gate(db, project, &status, now())
        .await
        .map_err(db_error)?
    {
        crate::config::sensitive::Gate::Proceed => {}
        crate::config::sensitive::Gate::Held(review) => {
            ctx.log(
                Stream::System,
                Some("prepare"),
                &format!(
                    "held: the configuration has {} sensitive change(s) to approve (Configuration review)",
                    review.changes.len()
                ),
            );
            shared
                .run_state(id, "waiting_approval", Some("config_review"), corr)
                .await?;
            let _ = shared
                .scheduler()?
                .wait_for_approval(id, "config_review", corr)
                .await;
            let approved = loop {
                if ctx.token.reason().is_some() {
                    break false;
                }
                let now_approved = crate::config::sensitive::approved_hash(db, project)
                    .await
                    .map_err(db_error)?;
                if now_approved.as_deref() == Some(status.hash.as_str()) {
                    break true;
                }
                tokio::time::sleep(POLL * 4).await;
            };
            // Back to running whatever ended the wait (its clock continues): a job can't leave
            // waiting_approval for interrupted.
            let _ = shared.scheduler()?.end_wait(id, corr).await;
            if !approved {
                return end_cancelled(shared, id, &ctx.token).await;
            }
            shared.run_state(id, "running", None, corr).await?;
            ctx.log(
                Stream::System,
                Some("prepare"),
                "the configuration was approved",
            );
        }
    }
    let pipeline = status
        .snapshot
        .as_ref()
        .and_then(|(parsed, _)| parsed.get(".veltrix/pipeline.json"))
        .cloned()
        .unwrap_or(Value::Null);
    let dependencies = status
        .snapshot
        .as_ref()
        .and_then(|(parsed, _)| parsed.get(".veltrix/dependencies.json"))
        .cloned()
        .unwrap_or(Value::Null);

    // 2. The runtime, the worktree, the shared workspace and the networks.
    let Some((docker, info, endpoint)) = shared.runtime.selected() else {
        return fail(RpcError::veltrix(
            "RUNTIME_NOT_FOUND",
            "no container runtime is in use",
            json!({}),
        ))
        .await;
    };
    let report = crate::runtime::check::cached(db, &crate::runtime::check::identity(&info))
        .await
        .map_err(db_error)?;
    if report.as_ref().map(crate::runtime::dns::verdict)
        != Some(crate::runtime::dns::Verdict::Isolated)
    {
        return fail(crate::runtime::dns::leak(
            "its internal networks may let containers look up outside names, and runs can't contain that yet",
        ))
        .await;
    }
    let host = match Host::of(&docker, &info.product).await {
        Ok(h) => h,
        Err(e) => return fail(e).await,
    };
    let Some(tool) = Tool::find(&info.product, &endpoint).await else {
        return fail(RpcError::veltrix(
            "RUNTIME_CAPABILITY_MISSING",
            "the container runtime's command-line tool, which builds images, isn't installed",
            json!({ "capability": "build" }),
        ))
        .await;
    };
    let platform = crate::runtime::image::platform(&info.os, &info.arch);
    let catalogue = match crate::compat::service::catalogue_for(db, &dependencies).await {
        Ok(c) => c,
        Err(e) => return fail(e).await,
    };
    let worktrees = Worktrees::new(&shared.data);
    let worktree = match worktrees
        .create(&cli, &repo, &project, &id, &commit, &ctx.token)
        .await
    {
        Ok(w) => w,
        Err(e) => return fail(RpcError::veltrix(e.code(), e.to_string(), json!({}))).await,
    };
    let labels = Labels {
        install: shared.install.clone(),
        job: id,
        run: Some(id),
        project: Some(project),
    };
    let dirs: BTreeSet<String> = pipeline["stages"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|s| level2::strings(&s["cache"]))
        .map(|d| {
            if root.is_empty() {
                d
            } else {
                format!("{root}/{d}")
            }
        })
        .collect();
    let networks = match create_run_networks(&docker, &labels).await {
        Ok(n) => n,
        Err(e) => {
            let _ = worktrees.finish(db, &cli, &repo, &project, &id).await;
            return fail(e).await;
        }
    };
    // The run's artefacts volume, and the helper that copies workspaces and artefacts.
    let artefacts = format!("veltrix-run-{}-artefacts", uuid_string(&id));
    let setup = async {
        docker
            .create_volume(bollard::models::VolumeCreateRequest {
                name: Some(artefacts.clone()),
                labels: Some(labels.map()),
                ..Default::default()
            })
            .await
            .map_err(container::runtime_error)?;
        // On native Linux the helper runs as the user: the new volume must be theirs.
        if let (true, Some(owner)) = (host.native_linux, host.uid_gid) {
            cache::chown(
                &docker,
                &shared.install,
                &artefacts,
                owner,
                &platform,
                &ctx.token,
            )
            .await?;
        }
        let log = |l: &str| ctx.log(Stream::System, Some("prepare"), l);
        crate::runtime::image::ensure(
            &docker,
            &crate::runtime::check::probe_image(),
            &platform,
            &ctx.token,
            &log,
        )
        .await
        .map(|e| e.image_id)
    };
    let helper = match setup.await {
        Ok(h) => h,
        Err(e) => {
            remove_labelled(&docker, &shared.install, id).await;
            let _ = worktrees.finish(db, &cli, &repo, &project, &id).await;
            return fail(e).await;
        }
    };
    let author = match cli
        .log(
            &repo,
            &crate::git::cli::Rev::Commit(commit.clone()),
            None,
            1,
            &ctx.token,
        )
        .await
    {
        Ok(c) => c
            .first()
            .map(|c| format!("{} <{}>", c.author_name, c.author_email))
            .unwrap_or_else(|| "unknown".into()),
        Err(_) => "unknown".into(),
    };
    let context = Arc::new(RunContext {
        project,
        slug: row["slug"].as_str().unwrap_or("app").to_owned(),
        commit: commit.clone(),
        author,
        config_hash: status.hash.clone(),
        files: status
            .snapshot
            .as_ref()
            .map(|(parsed, _)| parsed.clone())
            .unwrap_or_default(),
        worktree: worktree.clone(),
        root: root.clone(),
        pipeline: pipeline.clone(),
        catalogue,
        extensions: level2::strings(&dependencies["php_extensions"]),
        networks,
        docker: docker.clone(),
        host,
        tool,
        endpoint,
        platform,
        labels: labels.clone(),
        dependency_dirs: dirs.into_iter().collect(),
        workspaces: Mutex::new(Vec::new()),
        artefacts,
        helper,
    });
    if let Ok(mut runs) = shared.runs.lock() {
        runs.insert(id, Arc::clone(&context));
    }

    // 3–4. The DAG.
    let result = execute(
        shared,
        ctx,
        &context,
        &cli,
        &repo,
        branch.as_deref(),
        &trigger,
    )
    .await;

    // 5. Nothing of the run stays.
    if let Ok(mut runs) = shared.runs.lock() {
        runs.remove(&id);
    }
    remove_labelled(&docker, &shared.install, id).await;
    for ws in context.all_ws() {
        let dir = ws.dir.clone();
        let _ = tokio::task::spawn_blocking(move || std::fs::remove_dir_all(dir)).await;
    }
    let _ = worktrees.finish(db, &cli, &repo, &project, &id).await;

    let outcomes = match result {
        Ok(o) => o,
        Err(e) => return fail(e).await,
    };
    let stages: Vec<Value> = outcomes
        .iter()
        .map(|(sid, o)| {
            let (state, reason, job) = match o {
                Outcome::Running(j) => ("running", None, Some(uuid_string(j))),
                Outcome::Succeeded => ("succeeded", None, None),
                Outcome::Warned(w) => ("succeeded", Some(w.clone()), None),
                Outcome::Reused(r) => ("reused", Some(r.clone()), None),
                Outcome::Failed { state, allowed } => (
                    state.as_str(),
                    allowed.then(|| "allowed to fail".to_owned()),
                    None,
                ),
                Outcome::Skipped(r) => ("skipped", Some(r.clone()), None),
                Outcome::NotRun(r) => ("not_run", Some(r.clone()), None),
                Outcome::Cancelled => ("cancelled", None, None),
            };
            json!({ "id": sid, "state": state, "reason": reason, "job_id": job })
        })
        .collect();
    let incomplete: Vec<&String> = outcomes
        .iter()
        .filter(|(_, o)| matches!(o, Outcome::NotRun(_)))
        .map(|(s, _)| s)
        .collect();
    let warnings: Vec<&String> = outcomes
        .iter()
        .filter(|(_, o)| {
            matches!(
                o,
                Outcome::Failed { allowed: true, .. } | Outcome::Warned(_)
            )
        })
        .map(|(s, _)| s)
        .collect();
    let failed: Vec<&String> = outcomes
        .iter()
        .filter(|(_, o)| matches!(o, Outcome::Failed { allowed: false, .. }))
        .map(|(s, _)| s)
        .collect();
    if ctx.token.reason().is_some() {
        return end_cancelled(shared, id, &ctx.token).await;
    }
    let result = json!({
        "run_id": uuid_string(&id),
        "commit": commit.as_str(),
        "config_hash": status.hash,
        "stages": stages,
        "incomplete": incomplete,
        "warnings": warnings,
        "failed": failed,
    });
    if failed.is_empty() {
        shared.run_state(id, "succeeded", None, corr).await?;
        Ok(result)
    } else {
        shared
            .run_state(id, "failed", Some("stage_failed"), corr)
            .await?;
        Err(RpcError::veltrix(
            "PIPELINE_RUN_FAILED",
            format!(
                "The run failed: {} didn't pass.",
                failed
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            result,
        ))
    }
}

/// Ends the run cancelled (or interrupted at shutdown); the scheduler ends its job.
async fn end_cancelled(
    shared: &Shared,
    id: [u8; 16],
    token: &CancelToken,
) -> Result<Value, RpcError> {
    let current = run_row_state(&shared.database, id)
        .await
        .unwrap_or_default();
    if token.reason() == Some(CancelReason::Shutdown) {
        let _ = shared
            .run_state(id, "interrupted", Some("shutdown"), id)
            .await;
    } else {
        let reason = shared.replaced.lock().ok().and_then(|mut r| r.remove(&id));
        if current != "cancelling" {
            let _ = shared
                .run_state(id, "cancelling", reason.as_deref(), id)
                .await;
        }
        let _ = shared
            .run_state(id, "cancelled", reason.as_deref(), id)
            .await;
    }
    Err(RpcError::veltrix(
        "JOB_CANCELLED",
        "the run was cancelled",
        json!({}),
    ))
}

fn deps_of(stage: &Value) -> Vec<String> {
    level2::strings(&stage["depends_on"])
}

/// Executes the DAG; each stage's outcome, in file order.
#[allow(clippy::too_many_lines)]
async fn execute(
    shared: &Shared,
    ctx: &JobContext,
    run: &RunContext,
    cli: &crate::git::cli::GitCli,
    repo: &Repo,
    branch: Option<&str>,
    trigger: &str,
) -> Result<Vec<(String, Outcome)>, RpcError> {
    let scheduler = shared.scheduler()?;
    let planned = plan(&run.pipeline, branch, trigger);
    let stages: Vec<Value> = run.pipeline["stages"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let order: Vec<String> = planned["stages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["id"].as_str().map(str::to_owned))
        .collect();
    let stage_of = |id: &str| {
        stages
            .iter()
            .find(|s| s["id"] == id)
            .cloned()
            .unwrap_or(Value::Null)
    };
    let plan_of = |id: &str| {
        planned["stages"]
            .as_array()
            .and_then(|a| a.iter().find(|s| s["id"] == id))
            .cloned()
            .unwrap_or(Value::Null)
    };
    let mut outcomes: BTreeMap<String, Outcome> = BTreeMap::new();
    // The workspace each stage that ran used (an index into the run's workspaces).
    let mut ws_of: HashMap<String, usize> = HashMap::new();
    let worktrees_root = shared.data.join("worktrees");
    let log = |l: &str| ctx.log(Stream::System, Some("workspace"), l);
    let defaults_timeout = run.pipeline["defaults"]["timeout"]
        .as_str()
        .map(str::to_owned);
    // Whether the run waits for a gate.
    let mut held = false;
    // A re-run of failed stages (E22-05): only these run; the others passed in the run re-run.
    let only: Option<BTreeSet<String>> =
        ctx.input.get("stages").and_then(Value::as_array).map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        });
    let reused = format!(
        "passed in run #{}",
        ctx.input
            .get("rerun_of")
            .and_then(Value::as_i64)
            .unwrap_or(0)
    );

    loop {
        // Cancelled: cancel what runs, and wait for it.
        if ctx.token.reason().is_some() {
            for o in outcomes.values() {
                if let Outcome::Running(j) = o {
                    let _ = scheduler.cancel(*j, ctx.id).await;
                }
            }
        }
        // Finished steps.
        let running: Vec<(String, [u8; 16])> = outcomes
            .iter()
            .filter_map(|(s, o)| match o {
                Outcome::Running(j) => Some((s.clone(), *j)),
                _ => None,
            })
            .collect();
        let mut gates_waiting = 0;
        for (sid, job) in &running {
            let Some(j) = scheduler.get(*job).await? else {
                continue;
            };
            let state = j["state"].as_str().unwrap_or("failed").to_owned();
            if state == "waiting_approval" {
                gates_waiting += 1;
            }
            if !j["finished_at"].is_string() {
                continue;
            }
            // A gate's rejection always stops what follows it.
            let allowed = stage_of(sid)["allow_failure"] == true
                && stage_of(sid)["type"] != "manual_approval";
            let exit = j["error"]["data"]["details"]["exit_code"]
                .as_i64()
                .or_else(|| j["result"]["exit_code"].as_i64());
            let outcome = match state.as_str() {
                "succeeded" => match j["result"]["warning"].as_str() {
                    Some(w) => Outcome::Warned(w.to_owned()),
                    None => Outcome::Succeeded,
                },
                "cancelled" => Outcome::Cancelled,
                other => Outcome::Failed {
                    allowed,
                    state: other.to_owned(),
                },
            };
            let (jid, st, at) = (*job, state.clone(), now());
            shared
                .database
                .write(move |tx| {
                    tx.execute(
                        "UPDATE pipeline_jobs SET state = ?1, finished_at = ?2, exit_code = ?3 WHERE id = ?4",
                        rusqlite::params![st, at, exit, jid.as_slice()],
                    )
                    .map(drop)
                })
                .await
                .map_err(db_error)?;
            ctx.log(Stream::System, Some(sid), &format!("{sid}: {state}"));
            outcomes.insert(sid.clone(), outcome);
        }
        // While a gate waits, so does the run (its clock stopped); back to running after.
        let hold = gates_waiting > 0 && ctx.token.reason().is_none();
        if hold != held {
            if hold {
                shared
                    .run_state(ctx.id, "waiting_approval", Some("pipeline_gate"), ctx.id)
                    .await?;
                scheduler
                    .wait_for_approval(ctx.id, "pipeline_gate", ctx.id)
                    .await?;
            } else {
                scheduler.end_wait(ctx.id, ctx.id).await?;
                if ctx.token.reason().is_none() {
                    shared.run_state(ctx.id, "running", None, ctx.id).await?;
                }
            }
            held = hold;
        }
        if ctx.token.reason().is_some() {
            if outcomes.values().all(Outcome::finished) {
                for sid in &order {
                    outcomes.entry(sid.clone()).or_insert(Outcome::Cancelled);
                }
                break;
            }
            tokio::time::sleep(POLL).await;
            continue;
        }

        // Stages whose dependencies have all finished.
        let mut started = false;
        for sid in &order {
            if outcomes.contains_key(sid) {
                continue;
            }
            let stage = stage_of(sid);
            let deps = deps_of(&stage);
            if !deps
                .iter()
                .all(|d| outcomes.get(d).is_some_and(Outcome::finished))
            {
                continue;
            }
            started = true;
            let p = plan_of(sid);
            if p["decision"] == "skipped" {
                let r = p["reason"].as_str().unwrap_or("skipped").to_owned();
                outcomes.insert(sid.clone(), Outcome::Skipped(r));
                continue;
            }
            if only.as_ref().is_some_and(|o| !o.contains(sid)) {
                outcomes.insert(sid.clone(), Outcome::Reused(reused.clone()));
                continue;
            }
            // when.status.
            let status = stage["when"]["status"].as_str().unwrap_or("on_success");
            let dep = |d: &String| outcomes.get(d).cloned();
            let hard_failed = deps.iter().any(|d| {
                matches!(
                    dep(d),
                    Some(Outcome::Failed { allowed: false, .. }) | Some(Outcome::Cancelled)
                )
            });
            let blocked = deps.iter().find_map(|d| match dep(d) {
                Some(Outcome::Skipped(_)) => Some(format!("{d} was skipped")),
                Some(Outcome::NotRun(_)) => Some(format!("{d} wasn't run")),
                _ => None,
            });
            let skip = match status {
                "always" => None,
                "on_failure" if hard_failed => None,
                "on_failure" => Some("runs only when an earlier stage fails".to_owned()),
                _ if hard_failed => Some("an earlier stage failed".to_owned()),
                _ => blocked.map(|b| format!("{b}, so this stage isn't run")),
            };
            if let Some(r) = skip {
                outcomes.insert(sid.clone(), Outcome::Skipped(r));
                continue;
            }
            let kind = stage["type"].as_str().unwrap_or("");
            if let Some((_, story)) = NOT_YET.iter().find(|(t, _)| *t == kind) {
                outcomes.insert(
                    sid.clone(),
                    Outcome::NotRun(format!("{kind} stages run with {story}")),
                );
                continue;
            }
            // when.paths_changed.
            if let Some(globs) = stage["when"]["paths_changed"].as_array() {
                let globs: Vec<&str> = globs.iter().filter_map(Value::as_str).collect();
                if let Some(r) = unchanged(shared, run, cli, repo, sid, &globs, &ctx.token).await? {
                    outcomes.insert(sid.clone(), Outcome::Skipped(r));
                    continue;
                }
            }
            // An approval gate: a job of its own, with no workspace or container.
            if kind == "manual_approval" {
                let job = crate::ipc::secret::uuid_v7_bytes().map_err(internal)?;
                let mut input = Map::new();
                input.insert("run_id".into(), json!(uuid_string(&ctx.id)));
                input.insert("stage_id".into(), json!(sid));
                let mut s = Submission::new(job, gate::GATE_KIND, input);
                s.project_id = Some(run.project);
                s.parent_id = Some(ctx.id);
                s.correlation_id = ctx.id;
                scheduler.submit(s).await?;
                let (run_id, stage_id, at) = (ctx.id, sid.clone(), now());
                shared
                    .database
                    .write(move |tx| {
                        tx.execute(
                            "INSERT INTO pipeline_jobs (id, run_id, stage_id, stage_type, state, started_at)
                             VALUES (?1, ?2, ?3, 'manual_approval', 'queued', ?4)",
                            rusqlite::params![job.as_slice(), run_id.as_slice(), stage_id, at],
                        )
                        .map(drop)
                    })
                    .await
                    .map_err(db_error)?;
                ctx.log(Stream::System, Some(sid), &format!("{sid}: started"));
                outcomes.insert(sid.clone(), Outcome::Running(job));
                continue;
            }
            // Its workspace: from the producer it consumes (or, with no `consumes`, its
            // nearest dependency's); its own copy when it produces a workspace too; a clean copy
            // of the checkout when it consumes none.
            let produces_ws = stage["artifacts"]["produces"]
                .as_array()
                .is_some_and(|a| a.iter().any(|p| p == "workspace"));
            let consumes: Option<Vec<String>> =
                stage["artifacts"]["consumes"].as_array().map(|a| {
                    a.iter()
                        .filter_map(|c| c.as_str().map(str::to_owned))
                        .collect()
                });
            let source = match &consumes {
                Some(c) if c.iter().any(|x| x == "workspace") => {
                    nearest(&deps, &stage_of, &ws_of, true)
                }
                Some(_) => None,
                None => nearest(&deps, &stage_of, &ws_of, false),
            };
            let ws = match (source, produces_ws) {
                (Some(src), false) => src,
                (from, _) => run.new_ws(&worktrees_root, from, &ctx.token, &log).await?,
            };
            ws_of.insert(sid.clone(), ws);
            // A step job.
            let step = crate::ipc::secret::uuid_v7_bytes().map_err(internal)?;
            let mut input = Map::new();
            input.insert("run_id".into(), json!(uuid_string(&ctx.id)));
            input.insert("stage_id".into(), json!(sid));
            input.insert("workspace".into(), json!(ws));
            let mut s = Submission::new(step, STEP_KIND, input);
            s.project_id = Some(run.project);
            s.parent_id = Some(ctx.id);
            s.correlation_id = ctx.id;
            s.retries =
                u8::try_from(stage["retry"]["max"].as_u64().unwrap_or(0).min(3)).unwrap_or(0);
            s.timeout = stage["timeout"]
                .as_str()
                .map(str::to_owned)
                .or_else(|| defaults_timeout.clone())
                .and_then(|t| super::parse_duration(&t))
                .or(Some(STEP_TIME));
            scheduler.submit(s).await?;
            let (run_id, stage_id, stage_type, image, network, at) = (
                ctx.id,
                sid.clone(),
                kind.to_owned(),
                stage["image"]
                    .as_str()
                    .or(run.pipeline["defaults"]["image"].as_str())
                    .map(str::to_owned),
                stage["network"].as_str().map(str::to_owned),
                now(),
            );
            shared
                .database
                .write(move |tx| {
                    tx.execute(
                        "INSERT INTO pipeline_jobs (id, run_id, stage_id, stage_type, image_ref, network, state, started_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'queued', ?7)",
                        rusqlite::params![step.as_slice(), run_id.as_slice(), stage_id, stage_type, image, network, at],
                    )
                    .map(drop)
                })
                .await
                .map_err(db_error)?;
            ctx.log(Stream::System, Some(sid), &format!("{sid}: started"));
            outcomes.insert(sid.clone(), Outcome::Running(step));
        }
        if !started && outcomes.values().all(Outcome::finished) {
            // Anything left can't start (a dependency cycle the rules refuse).
            for sid in &order {
                outcomes
                    .entry(sid.clone())
                    .or_insert_with(|| Outcome::Skipped("its dependencies never finished".into()));
            }
            break;
        }
        if !started {
            tokio::time::sleep(POLL).await;
        }
    }
    Ok(order
        .iter()
        .map(|s| {
            (
                s.clone(),
                outcomes.get(s).cloned().unwrap_or(Outcome::Cancelled),
            )
        })
        .collect())
}

/// The stage's workspace, with the named artefacts it consumes restored into it.
async fn stage_workspace(
    shared: &Shared,
    ctx: &JobContext,
    run: &RunContext,
    stage: &Value,
    sid: &str,
) -> Result<Arc<Ws>, RpcError> {
    let ws_index = ctx
        .input
        .get("workspace")
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    let ws = run
        .ws(ws_index)
        .ok_or_else(|| internal("the step's workspace is gone"))?;
    let worktrees_root = shared.data.join("worktrees");
    for (name, path) in consumed_artefacts(&run.pipeline, stage) {
        let script = format!(
            "test -e /artefacts/{name}/content || exit 3\ndst={dst}\nrm -rf \"$dst\"\nmkdir -p \"$(dirname \"$dst\")\"\ncp -a /artefacts/{name}/content \"$dst\"",
            dst = quoted(&run.in_workspace(&path)),
        );
        match run
            .helper(
                &worktrees_root,
                run.artefact_mounts(&ws, false, true),
                &script,
                &ctx.token,
            )
            .await?
        {
            0 => ctx.log(
                Stream::System,
                Some(sid),
                &format!("restored the artefact {name} at {path}"),
            ),
            3 => {
                return Err(step_failed(
                    stage,
                    format!(
                        "{sid} consumes the artefact {name}, which wasn't produced in this run."
                    ),
                    json!({ "stage": sid, "artefact": name }),
                ));
            }
            c => {
                return Err(internal(format!(
                    "restoring the artefact {name} exited with {c}"
                )));
            }
        }
    }
    Ok(ws)
}

/// The workspace a stage takes from its ancestors (breadth first from `deps`): the nearest
/// that produced one (`producers_only`), or the nearest that ran in one.
fn nearest(
    deps: &[String],
    stage_of: &dyn Fn(&str) -> Value,
    ws_of: &HashMap<String, usize>,
    producers_only: bool,
) -> Option<usize> {
    let mut queue: std::collections::VecDeque<String> = deps.iter().cloned().collect();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    while let Some(d) = queue.pop_front() {
        if !seen.insert(d.clone()) {
            continue;
        }
        let stage = stage_of(&d);
        let produced = stage["artifacts"]["produces"]
            .as_array()
            .is_some_and(|a| a.iter().any(|p| p == "workspace"));
        if let Some(ws) = ws_of.get(&d)
            && (produced || !producers_only)
        {
            return Some(*ws);
        }
        queue.extend(deps_of(&stage));
    }
    None
}

/// `when.paths_changed`: why the stage is skipped, when no file matching `globs` changed since
/// the commit it last succeeded on in this project; `None` to run it.
async fn unchanged(
    shared: &Shared,
    run: &RunContext,
    cli: &crate::git::cli::GitCli,
    repo: &Repo,
    stage: &str,
    globs: &[&str],
    token: &CancelToken,
) -> Result<Option<String>, RpcError> {
    let (project, stage_id) = (run.project, stage.to_owned());
    let last: Option<String> = shared
        .database
        .read(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row(
                "SELECT r.commit_sha FROM pipeline_jobs j JOIN pipeline_runs r ON r.id = j.run_id
                 WHERE r.project_id = ?1 AND j.stage_id = ?2 AND j.state = 'succeeded'
                 ORDER BY j.finished_at DESC LIMIT 1",
                rusqlite::params![project.as_slice(), stage_id],
                |r| r.get(0),
            )
            .optional()
        })
        .await
        .map_err(db_error)?;
    let Some(last) = last.and_then(|l| Oid::new(&l).ok()) else {
        return Ok(None);
    };
    let Ok(changed) = cli.changed_paths(repo, &last, &run.commit, token).await else {
        // The old commit is gone (history rewritten): run it.
        return Ok(None);
    };
    let prefix = if run.root.is_empty() {
        String::new()
    } else {
        format!("{}/", run.root)
    };
    let hit = changed.iter().any(|p| {
        let rel = p.strip_prefix(&prefix).unwrap_or(p);
        globs.iter().any(|g| branch_matches(g, rel))
    });
    Ok((!hit).then(|| {
        format!(
            "no file matching {} changed since {}",
            globs.join(", "),
            &last.as_str()[..12]
        )
    }))
}

/// Runs `pipeline.step` jobs.
pub struct StepRunner(pub Arc<Shared>);

impl std::fmt::Debug for StepRunner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StepRunner")
    }
}

impl JobRunner for StepRunner {
    fn kind(&self) -> &'static str {
        STEP_KIND
    }

    fn resources(&self, _job: &Submission) -> Vec<Resource> {
        vec![Resource::ContainerSteps]
    }

    fn timeout(&self) -> Duration {
        STEP_TIME
    }

    fn run(&self, ctx: JobContext) -> JobFuture {
        let shared = Arc::clone(&self.0);
        Box::pin(async move { step(&shared, &ctx).await })
    }
}

fn step_failed(stage: &Value, message: String, details: Value) -> RpcError {
    let mut e = RpcError::veltrix("PIPELINE_STEP_FAILED", message, details);
    if stage["retry"]["on"] == "failure" {
        e.data["retryable"] = json!(true);
    }
    e
}

#[allow(clippy::too_many_lines)]
async fn step(shared: &Shared, ctx: &JobContext) -> Result<Value, RpcError> {
    let run_id = ctx
        .input
        .get("run_id")
        .and_then(Value::as_str)
        .and_then(crate::ipc::secret::parse_uuid)
        .ok_or_else(|| internal("a step needs its run"))?;
    let stage_id = ctx
        .input
        .get("stage_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let run = shared
        .context(&run_id)
        .ok_or_else(|| internal("the step's run isn't running"))?;
    let stage = run.pipeline["stages"]
        .as_array()
        .and_then(|a| a.iter().find(|s| s["id"] == stage_id.as_str()))
        .cloned()
        .ok_or_else(|| internal(format!("the run has no stage {stage_id}")))?;
    let (sid, step_id) = (stage_id.clone(), ctx.id);
    let _ = shared
        .database
        .write(move |tx| {
            tx.execute(
                "UPDATE pipeline_jobs SET state = 'running' WHERE id = ?1",
                [step_id.as_slice()],
            )
            .map(drop)
        })
        .await;
    let kind = stage["type"].as_str().unwrap_or("");
    let labels = Labels {
        install: shared.install.clone(),
        job: ctx.id,
        run: Some(run_id),
        project: Some(run.project),
    };
    let env = level2::Env {
        docker: &run.docker,
        host: &run.host,
        tool: &run.tool,
        endpoint: &run.endpoint,
        worktrees: &shared.data.join("worktrees"),
        derived: &shared.data.join("derived"),
        platform: &run.platform,
        dns: None,
        labels: &labels,
        token: &ctx.token,
        out: ctx,
    };
    if kind == "compatibility_check" {
        return compatibility(shared, ctx, &run, &stage, &env).await;
    }
    // The release image (E20-07).
    if kind == "image_build" {
        return release::image_build(shared, ctx, &run, &stage, &sid).await;
    }
    let Some(job) = JobType::of_stage(kind) else {
        return Err(internal(format!("{kind} stages don't run in a container")));
    };
    let Some(image) = stage["image"]
        .as_str()
        .or(run.pipeline["defaults"]["image"].as_str())
    else {
        return Err(step_failed(
            &stage,
            format!("{sid} names no image, and the pipeline has no default image."),
            json!({}),
        ));
    };
    let _ = std::fs::create_dir_all(shared.data.join("derived"));
    let resolved = level2::job_image(&env, &run.catalogue.images, &run.extensions, image).await?;
    let user = profile::image_user(&run.docker, &resolved).await?;
    let requested = stage["network"].as_str().and_then(NetworkKind::parse);
    let p = profile::profile(job, requested, user.as_deref(), &run.host);
    if let Some(n) = p.notice() {
        ctx.log(Stream::System, Some(&sid), &n);
    }
    let commands = level2::strings(&stage["commands"]);
    let stage_env = level2::env_map(&stage["env"]);
    let mut vars: Vec<String> = stage_env.iter().map(|(k, v)| format!("{k}={v}")).collect();
    let managers = level2::managers(&commands);
    let mut caches = Vec::new();
    if !managers.is_empty() {
        cache::ensure(
            &run.docker,
            &run.host,
            &shared.install,
            &run.project,
            &managers,
            &run.platform,
            &ctx.token,
        )
        .await?;
        let (mounts, cache_env) = cache::mounts(&run.project, &managers);
        caches = mounts;
        vars.extend(cache_env);
    }
    let ws = stage_workspace(shared, ctx, &run, &stage, &sid).await?;
    let worktrees_root = shared.data.join("worktrees");
    let workdir = {
        let mut w = workspace::WORKSPACE.to_owned();
        if !run.root.is_empty() {
            w = format!("{w}/{}", run.root);
        }
        if let Some(d) = stage["workdir"].as_str() {
            let d = super::clean(d);
            if !d.is_empty() {
                w = format!("{w}/{d}");
            }
        }
        w
    };
    let mut spec = p.spec(
        Job {
            image: resolved.clone(),
            cmd: vec![
                "sh".into(),
                "-c".into(),
                format!("set -e\n{}", commands.join("\n")),
            ],
            env: vars,
            workdir: Some(workdir),
            workspace: ws.prepared.mounts.clone(),
            caches,
            memory: None,
            nano_cpus: None,
            labels: labels.clone(),
        },
        &run.networks,
        None,
    );
    // Pipeline-scope secrets the stage declares, then its services' throw-away credentials.
    let declared = crate::secrets::declared(&stage["secrets"]);
    let mut released = Vec::new();
    if !declared.is_empty() {
        let crate::vault::VaultState::Ready(vault) = &*shared.vault else {
            return Err(RpcError::veltrix(
                "VAULT_LOCKED",
                "the stage needs secrets, and the vault can't be used",
                json!({}),
            ));
        };
        released = crate::secrets::release(
            &shared.database,
            vault,
            &run.project,
            &crate::secrets::Scope::Pipeline,
            &declared,
            &|n, v| ctx.protect(n, v),
        )
        .await?;
    }
    let requested_services = services::requested(&stage["services"]);
    let plan = services::plan(
        &requested_services,
        Some(&run.catalogue.images),
        &stage_env,
        &|n, v| ctx.protect(n, v),
    )?;
    released.extend(plan.stage.iter().cloned());
    let log = |l: &str| ctx.log(Stream::System, Some(&sid), l);
    let started = if plan.services.is_empty() {
        None
    } else {
        match services::start(
            &run.docker,
            &run.host,
            &shared.data.join("worktrees"),
            &plan,
            &run.networks,
            None,
            &labels,
            &run.platform,
            &ctx.token,
            &log,
        )
        .await
        {
            Ok(s) => Some(s),
            Err(e) if e.data["code"] == "RUNTIME_SERVICE_UNHEALTHY" => {
                return Err(step_failed(&stage, e.message, e.data["details"].clone()));
            }
            Err(e) => return Err(e),
        }
    };
    let name = format!(
        "veltrix-{}-step-{}",
        uuid_string(&run_id),
        uuid_string(&ctx.id)
    );
    // Every stage can write its reports, even over a read-only workspace (§11.2 note).
    let app_dir = if run.root.is_empty() {
        ws.dir.clone()
    } else {
        ws.dir.join(&run.root)
    };
    let reports_dir = app_dir.join("reports");
    if !reports_dir.exists() {
        let _ = std::fs::create_dir_all(&reports_dir);
    }
    if p.workspace == profile::Workspace::ReadOnly {
        spec.mounts.push(container::Mount {
            source: container::Source::Worktree(reports_dir.clone()),
            target: run.in_workspace("reports"),
            read_only: false,
        });
    }
    let started_at = std::time::SystemTime::now();
    let result = container::run_with_secrets(
        &run.docker,
        &spec,
        &run.host,
        &shared.data.join("worktrees"),
        &name,
        &released,
        &ctx.token,
        &|err, line| {
            ctx.log(
                if err { Stream::Stderr } else { Stream::Stdout },
                Some(&sid),
                line,
            )
        },
    )
    .await;
    if let Some(s) = &started {
        services::stop(&run.docker, s).await;
    }
    let (jid, digest) = (ctx.id, resolved);
    let _ = shared
        .database
        .write(move |tx| {
            tx.execute(
                "UPDATE pipeline_jobs SET image_digest = ?1 WHERE id = ?2",
                rusqlite::params![digest, jid.as_slice()],
            )
            .map(drop)
        })
        .await;
    let result = result?;
    // Its test reports, whether it passed or not (E20-05).
    let reports = collect_reports(shared, ctx, &stage, &app_dir, started_at).await;
    match result {
        Exit::Code(0) => {
            let mut out = json!({ "stage": sid, "exit_code": 0, "reports": reports });
            // The named artefacts it produces, into the run's artefacts volume.
            for (name, path) in produced_artefacts(&stage) {
                let script = format!(
                    "src={src}\ntest -e \"$src\" || exit 3\nrm -rf /artefacts/{name}\nmkdir -p /artefacts/{name}\ncp -a \"$src\" /artefacts/{name}/content",
                    src = quoted(&run.in_workspace(&path)),
                );
                match run
                    .helper(
                        &worktrees_root,
                        run.artefact_mounts(&ws, true, false),
                        &script,
                        &ctx.token,
                    )
                    .await?
                {
                    0 => ctx.log(
                        Stream::System,
                        Some(&sid),
                        &format!("kept the artefact {name} ({path})"),
                    ),
                    3 => {
                        return Err(step_failed(
                            &stage,
                            format!(
                                "{sid} produces the artefact {name} at {path}, but there's nothing there."
                            ),
                            json!({ "stage": sid, "artefact": name, "path": path }),
                        ));
                    }
                    c => {
                        return Err(internal(format!(
                            "keeping the artefact {name} exited with {c}"
                        )));
                    }
                }
            }
            // A static build: its output, archived into the artefact store with its digest.
            if kind == "static_build" {
                let archive = archive_output(shared, &run, &ws, &stage, &ctx.token).await?;
                out["archive"] = json!({
                    "digest": archive.digest,
                    "size": archive.size,
                    "files": archive.files,
                    "bytes": archive.bytes,
                    "output": super::clean(stage["output"].as_str().unwrap_or("")),
                });
                // The run's release (E20-07).
                out["release"] =
                    release::static_release(shared, ctx, &run, &ws, &sid, &archive).await?;
            }
            Ok(out)
        }
        Exit::Code(c) => Err(step_failed(
            &stage,
            match reports["summary"].as_str() {
                Some(t) => format!("{sid} exited with {c}: {t}."),
                None => format!("{sid} exited with {c}."),
            },
            json!({ "stage": sid, "exit_code": c, "reports": reports }),
        )),
        Exit::Cancelled(_) => Err(RpcError::veltrix(
            "JOB_CANCELLED",
            "the step was cancelled",
            json!({}),
        )),
    }
}

/// The named artefacts `stage` consumes, with the path their producer gave them.
fn consumed_artefacts(pipeline: &Value, stage: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for name in stage["artifacts"]["consumes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if name == "workspace" {
            continue;
        }
        let path = pipeline["stages"]
            .as_array()
            .into_iter()
            .flatten()
            .find_map(|s| {
                s["artifacts"]["produces"].as_array()?.iter().find_map(|p| {
                    (p["name"] == name)
                        .then(|| p["path"].as_str().map(str::to_owned))
                        .flatten()
                })
            });
        if let Some(path) = path {
            out.push((name.to_owned(), path));
        }
    }
    out
}

/// The named artefacts `stage` produces.
fn produced_artefacts(stage: &Value) -> Vec<(String, String)> {
    stage["artifacts"]["produces"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some((
                p["name"].as_str()?.to_owned(),
                p["path"].as_str()?.to_owned(),
            ))
        })
        .collect()
}

/// A `static_build`'s `output`, archived deterministically (E18-10) into the artefact store.
async fn archive_output(
    shared: &Shared,
    run: &RunContext,
    ws: &Ws,
    stage: &Value,
    token: &CancelToken,
) -> Result<crate::archive::Archive, RpcError> {
    let output = super::clean(stage["output"].as_str().unwrap_or(""));
    let mut dir = ws.dir.clone();
    if !run.root.is_empty() {
        dir = dir.join(&run.root);
    }
    let dir = dir.join(&output);
    if output.is_empty() || !dir.is_dir() {
        return Err(step_failed(
            stage,
            format!("The build's output folder {output} doesn't exist."),
            json!({ "output": output }),
        ));
    }
    let store = crate::artefacts::Store::open(&shared.data).map_err(|e| {
        RpcError::veltrix(
            "JOB_ARCHIVE_FAILED",
            format!("the artefact store couldn't be opened: {e}"),
            json!({}),
        )
    })?;
    let token = token.clone();
    tokio::task::spawn_blocking(move || crate::archive::from_dir(&store, &dir, &token))
        .await
        .map_err(internal)?
}

/// Folders never searched for reports.
const NOT_REPORTS: &[&str] = &[".git", "node_modules", "vendor"];
/// Most files looked at when searching for reports.
const REPORT_SCAN: usize = 50_000;

/// The files under `app` (relative, `/` between names) written since `since`, matching any of
/// `globs`, at most 20 per glob list.
fn report_files(
    app: &std::path::Path,
    globs: &[String],
    since: std::time::SystemTime,
) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let mut todo = vec![(app.to_path_buf(), String::new())];
    let mut seen = 0usize;
    // A minute's slack for file systems that round modification times.
    let since = since.checked_sub(Duration::from_secs(60)).unwrap_or(since);
    while let Some((dir, rel)) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            seen += 1;
            if seen > REPORT_SCAN || found.len() >= 20 {
                return found;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let path = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_dir() {
                if !NOT_REPORTS.contains(&name.as_str()) {
                    todo.push((e.path(), path));
                }
                continue;
            }
            if !kind.is_file()
                || !globs
                    .iter()
                    .any(|g| branch_matches(&super::clean(g), &path))
            {
                continue;
            }
            let fresh = e
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|m| m >= since);
            if fresh {
                found.push((path, e.path()));
            }
        }
    }
    found.sort();
    found
}

/// Reads the stage's `reports.junit` and `reports.coverage` files written during the step,
/// stores each in `test_reports`, logs its summary, and returns them all with one summary line.
async fn collect_reports(
    shared: &Shared,
    ctx: &JobContext,
    stage: &Value,
    app: &std::path::Path,
    since: std::time::SystemTime,
) -> Value {
    let sid = stage["id"].as_str().unwrap_or("stage").to_owned();
    let mut junits = Vec::new();
    let mut coverages = Vec::new();
    let mut unreadable = Vec::new();
    for (format, key) in [("junit", "junit"), ("coverage", "coverage")] {
        let globs = level2::strings(&stage["reports"][key]);
        if globs.is_empty() {
            continue;
        }
        let (app, globs2) = (app.to_path_buf(), globs.clone());
        let files = tokio::task::spawn_blocking(move || report_files(&app, &globs2, since))
            .await
            .unwrap_or_default();
        if files.is_empty() {
            unreadable.push(json!({ "format": format, "file": globs.join(", "), "reason": "no report was written" }));
        }
        for (rel, path) in files {
            let read = std::fs::metadata(&path)
                .ok()
                .filter(|m| m.len() <= super::reports::MAX_REPORT)
                .and_then(|_| std::fs::read(&path).ok());
            let Some(bytes) = read else {
                unreadable.push(
                    json!({ "format": format, "file": rel, "reason": "too large or unreadable" }),
                );
                continue;
            };
            let (row, summary) = if format == "junit" {
                match super::reports::junit(&bytes) {
                    Ok(j) => {
                        let text = j.text();
                        let mut v = json!(j);
                        v["file"] = json!(rel);
                        v["text"] = json!(text);
                        junits.push(v.clone());
                        (
                            (
                                Some(j.tests),
                                Some(j.failures),
                                Some(j.errors),
                                Some(j.skipped),
                                j.duration_ms,
                            ),
                            v,
                        )
                    }
                    Err(e) => {
                        unreadable.push(json!({ "format": format, "file": rel, "reason": e }));
                        continue;
                    }
                }
            } else {
                match super::reports::coverage(&bytes) {
                    Ok(c) => {
                        let mut v = json!(c);
                        v["file"] = json!(rel);
                        v["text"] = json!(c.text());
                        v["lines_percent"] = json!(c.lines_percent());
                        v["branches_percent"] = json!(c.branches_percent());
                        coverages.push(v.clone());
                        ((None, None, None, None, None), v)
                    }
                    Err(e) => {
                        unreadable.push(json!({ "format": format, "file": rel, "reason": e }));
                        continue;
                    }
                }
            };
            ctx.log(
                Stream::System,
                Some(&sid),
                &format!("{rel}: {}", summary["text"].as_str().unwrap_or("")),
            );
            let Ok(id) = crate::ipc::secret::uuid_v7_bytes() else {
                continue;
            };
            let (step, text, at) = (ctx.id, summary.to_string(), now());
            let (tests, failures, errors, skipped, duration) = row;
            let to_i = |v: Option<u64>| v.and_then(|n| i64::try_from(n).ok());
            let (tests, failures, errors, skipped, duration) = (
                to_i(tests),
                to_i(failures),
                to_i(errors),
                to_i(skipped),
                to_i(duration),
            );
            let _ = shared
                .database
                .write(move |tx| {
                    tx.execute(
                        "INSERT INTO test_reports (id, pipeline_job_id, format, tests, failures, errors, skipped, duration_ms, summary, created_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                        rusqlite::params![id.as_slice(), step.as_slice(), format, tests, failures, errors, skipped, duration, text, at],
                    )
                    .map(drop)
                })
                .await;
        }
    }
    for u in &unreadable {
        ctx.log(
            Stream::System,
            Some(&sid),
            &format!(
                "{} report {}: {}",
                u["format"].as_str().unwrap_or(""),
                u["file"].as_str().unwrap_or(""),
                u["reason"].as_str().unwrap_or("")
            ),
        );
    }
    // One line for the run screen: the tests, then the coverage.
    let mut parts: Vec<String> = Vec::new();
    if !junits.is_empty() {
        let sum = |k: &str| {
            junits
                .iter()
                .map(|j| j[k].as_u64().unwrap_or(0))
                .sum::<u64>()
        };
        let total = super::reports::Junit {
            passed: sum("passed"),
            failures: sum("failures"),
            errors: sum("errors"),
            skipped: sum("skipped"),
            assertions: junits
                .iter()
                .any(|j| j["assertions"].is_u64())
                .then(|| sum("assertions")),
            duration_ms: junits
                .iter()
                .any(|j| j["duration_ms"].is_u64())
                .then(|| sum("duration_ms")),
            ..Default::default()
        };
        parts.push(total.text());
    }
    if let Some(c) = coverages.first() {
        parts.push(c["text"].as_str().unwrap_or("").to_owned());
    }
    json!({
        "junit": junits,
        "coverage": coverages,
        "unreadable": unreadable,
        "summary": (!parts.is_empty()).then(|| parts.join(" · ")),
    })
}

/// A `compatibility_check` stage: Level 1 on the run's worktree, or Level 2 on a worktree of
/// its own.
async fn compatibility(
    shared: &Shared,
    ctx: &JobContext,
    run: &RunContext,
    stage: &Value,
    env: &level2::Env<'_>,
) -> Result<Value, RpcError> {
    let sid = stage["id"].as_str().unwrap_or("compatibility");
    let dir = if run.root.is_empty() {
        run.worktree.clone()
    } else {
        run.worktree.join(&run.root)
    };
    let (project_json, dependencies, pipeline) = crate::compat::service::config(&dir)?;
    let targets: BTreeMap<String, String> = stage["targets"]
        .as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                .collect()
        })
        .unwrap_or_default();
    let today: String = crate::catalogue::now().chars().take(10).collect();
    let previous = Vec::new();
    let report = if stage["level"] == 2 {
        let db = &shared.database;
        let cli = shared.git.cli()?;
        let row = crate::projects::get_one(db, run.project)
            .await
            .map_err(db_error)?
            .unwrap_or(Value::Null);
        let top = PathBuf::from(row["repository"].as_str().unwrap_or_default());
        let (repo, _) = crate::git::trust::open(&cli, db, &top).await?;
        let worktrees = Worktrees::new(&shared.data);
        let own = worktrees
            .create(&cli, &repo, &run.project, &ctx.id, &run.commit, &ctx.token)
            .await
            .map_err(|e| RpcError::veltrix(e.code(), e.to_string(), json!({})))?;
        let commands = level2::strings(&stage["commands"]);
        let labels = Labels {
            install: shared.install.clone(),
            job: ctx.id,
            run: Some(ctx.id),
            project: Some(run.project),
        };
        let own_env = level2::Env {
            labels: &labels,
            ..*env
        };
        let variables = BTreeMap::new();
        let r = level2::Request {
            worktree: &own,
            commit: run.commit.as_str(),
            project: &project_json,
            dependencies: &dependencies,
            pipeline: pipeline.as_ref(),
            catalogue: &run.catalogue,
            targets: &targets,
            test_commands: (!commands.is_empty()).then_some(commands.as_slice()),
            variables: &variables,
            force: false,
            previous: &previous,
            production: false,
            today: &today,
            project_id: Some(run.project),
        };
        let out = level2::run_cached(
            db,
            run.project,
            Some(ctx.id),
            &own_env,
            &r,
            crate::catalogue::now,
        )
        .await;
        let _ = worktrees
            .finish(db, &cli, &repo, &run.project, &ctx.id)
            .await;
        out?.0
    } else {
        let (deps, _) = level2::retarget(&dependencies, &targets, &run.catalogue)?;
        compat::level1(&compat::Inputs {
            top: &run.worktree,
            root: &dir,
            dependencies: &deps,
            catalogue: &run.catalogue,
            targets: &compat::Targets::from_server_arches(&[]),
            previous: &previous,
            production: false,
            today: &today,
            framework: project_json["app"]["framework"].as_str(),
            app_type: project_json["app"]["type"].as_str(),
        })
        .json()
    };
    let failed = report["summary"]["failed"].as_u64().unwrap_or(0);
    for c in report["checks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["status"] != "passed")
    {
        ctx.log(
            Stream::System,
            Some(sid),
            &format!(
                "{} {}: {}",
                c["id"].as_str().unwrap_or(""),
                c["status"].as_str().unwrap_or(""),
                c["message"].as_str().unwrap_or("")
            ),
        );
    }
    if failed > 0 {
        return Err(step_failed(
            stage,
            format!("{sid}: {failed} compatibility check(s) failed."),
            json!({ "stage": sid, "report": report }),
        ));
    }
    Ok(json!({ "stage": sid, "report": report }))
}

pub mod detail;
pub mod gate;
mod release;
pub mod rerun;

#[cfg(test)]
mod tests;
