//! Engine operations served so far: `engine.status`, `engine.shutdown` (Engine Spec §3.4,
//! §4.12), `engine.debug_logging` (§15.1), `audit.list`, `audit.verify`, `audit.export` (§14),
//! `events.subscribe`, `events.unsubscribe` (§4.7), `repository.inspect`, `repository.trust`
//! (§10.1, E07-04), `runtime.detect`, `runtime.select`, `runtime.check` (§10.2, E08-01/02), and
//! `settings.get`, `settings.set` (E09-05), `settings.security.set` (E09-06), `settings.project.set` (E09-07). The operation registry with schemas (E04-04, E04-05) replaces this dispatcher.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::ENGINE_VERSION;
use crate::audit::{self, AuditEvent};
use crate::confirm::{self, Requirement};
use crate::db::Database;
use crate::events::{EventBus, valid_topic};
use crate::git::GitState;
use crate::git::cli::GitCli;
use crate::git::trust;
use crate::idempotency::Idempotency;
use crate::ipc::connection::Handler;
use crate::ipc::handshake::Session;
use crate::ipc::jsonrpc::{RpcError, code};
use crate::ipc::secret::hex;
use crate::jobs::{ListFilter, Scheduler, job_id_of};
use crate::lifecycle::{Lifecycle, ShutdownMode, State, not_accepting};
use crate::logging::Logging;
use crate::reconcile::Reconciliation;
use crate::registry::{Call, OperationClass};
use crate::runtime::{self, RuntimeState};
use crate::vault::VaultState;

/// Dispatches the engine's own operations.
#[derive(Debug, Clone)]
pub struct EngineOps {
    lifecycle: Arc<Lifecycle>,
    logging: Option<Arc<Logging>>,
    database: Option<Arc<Database>>,
    vault: Option<Arc<VaultState>>,
    git: Option<Arc<GitState>>,
    runtime: Option<Arc<RuntimeState>>,
    reconciliation: Option<Reconciliation>,
    events: Option<Arc<EventBus>>,
    idempotency: Option<Arc<Idempotency>>,
    jobs: Option<Arc<Scheduler>>,
    pipelines: Option<Arc<crate::pipeline::run::Shared>>,
    /// Remote-branch polling (E23-03).
    poller: Option<Arc<crate::pipeline::poll::Poller>>,
    /// Change plans' sudo passwords, in memory for their apply job only (E26-02).
    plan_passwords: Arc<crate::plans::Passwords>,
    /// `<data>`, for paths the runtime guide names.
    data: Option<std::path::PathBuf>,
}

/// Most records `audit.list` returns at once.
pub const AUDIT_LIST_MAX: u32 = 500;

/// The commit messages VELTRIX suggests for its files (E17-04).
const ADD_MESSAGE: &str = "Add VELTRIX configuration";
const UPDATE_MESSAGE: &str = "Update VELTRIX configuration";

/// The project in `id`, archived or not.
async fn project_row(db: &Database, id: [u8; 16]) -> Result<Value, RpcError> {
    crate::projects::get_one(db, id)
        .await
        .map_err(db_error)?
        .ok_or_else(|| project_error(crate::settings::ProjectProblem::NotFound))
}

fn invalid_params(message: &str) -> RpcError {
    RpcError::protocol(code::INVALID_PARAMS, "PROTOCOL_INVALID_PARAMS", message)
}

/// Whether `.veltrix/templates.lock` records a template at another version than this engine's,
/// so regenerating would change the Dockerfile (Laravel 1.1.0 builds the frontend with PHP).
fn template_outdated(veltrix: &std::path::Path) -> bool {
    let Ok(bytes) = std::fs::read(veltrix.join("templates.lock")) else {
        return false;
    };
    let Ok(lock) = serde_json::from_slice::<Value>(&bytes) else {
        return false;
    };
    let current = |id: &str| match id {
        crate::templates::laravel::TEMPLATE => Some(crate::templates::laravel::VERSION),
        crate::templates::node::TEMPLATE => Some(crate::templates::node::VERSION),
        _ => None,
    };
    lock["templates"].as_array().into_iter().flatten().any(|t| {
        match (t["id"].as_str().and_then(current), t["version"].as_str()) {
            // Only if its files are as VELTRIX wrote them: hand-edited ones are left alone, so
            // offering the files step again would change nothing.
            (Some(now), Some(was)) => now != was && unedited(veltrix, &t["files"]),
            _ => false,
        }
    })
}

/// Whether each `{path, sha256}` in a templates.lock entry still has that hash on disk.
fn unedited(veltrix: &std::path::Path, files: &Value) -> bool {
    use sha2::{Digest, Sha256};
    let Some(root) = veltrix.parent() else {
        return false;
    };
    files.as_array().into_iter().flatten().all(|f| {
        let (Some(path), Some(want)) = (f["path"].as_str(), f["sha256"].as_str()) else {
            return false;
        };
        if path
            .split('/')
            .any(|c| c.is_empty() || c == "." || c == "..")
        {
            return false;
        }
        std::fs::read(root.join(path)).is_ok_and(|b| {
            let hex: String = Sha256::digest(&b)
                .iter()
                .map(|x| format!("{x:02x}"))
                .collect();
            want == format!("sha256:{hex}")
        })
    })
}

/// Whether `.veltrix/pipeline.json` has a deployment stage whose environment has no file in
/// `.veltrix/environments/` (rule P012).
fn deploys_to_missing_environment(veltrix: &std::path::Path) -> bool {
    let Ok(bytes) = std::fs::read(veltrix.join("pipeline.json")) else {
        return false;
    };
    let Ok(pipeline) = serde_json::from_slice::<Value>(&bytes) else {
        return false;
    };
    pipeline["stages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["type"] == "deployment")
        .filter_map(|s| s["environment"].as_str())
        .any(|env| {
            !env.contains(['/', '\\', '.'])
                && !veltrix
                    .join("environments")
                    .join(format!("{env}.json"))
                    .is_file()
        })
}

fn db_error(e: crate::db::DbError) -> RpcError {
    RpcError::veltrix(e.code(), e.to_string(), json!({}))
}

/// What `pipeline.save` would write (E21-06).
struct SavePlan {
    project_id: [u8; 16],
    name: String,
    path: std::path::PathBuf,
    previous: Option<Vec<u8>>,
    written: crate::config::versions::Written,
    status: crate::config::drift::Status,
    review: Option<crate::config::sensitive::Review>,
}

impl EngineOps {
    /// Operations bound to `lifecycle`.
    pub fn new(lifecycle: Arc<Lifecycle>) -> Self {
        Self {
            lifecycle,
            logging: None,
            database: None,
            vault: None,
            git: None,
            pipelines: None,
            poller: None,
            plan_passwords: Arc::default(),
            runtime: None,
            reconciliation: None,
            events: None,
            idempotency: None,
            jobs: None,
            data: None,
        }
    }

    /// Adds the data folder (`runtime.guide` names `<data>/worktrees`).
    /// The store change-plan apply jobs take their sudo password from (E26-02).
    pub fn with_plan_passwords(mut self, p: Arc<crate::plans::Passwords>) -> Self {
        self.plan_passwords = p;
        self
    }

    /// Remote-branch polling (E23-03), for `trigger.status` and `trigger.check`.
    pub fn with_poller(mut self, poller: Arc<crate::pipeline::poll::Poller>) -> Self {
        self.poller = Some(poller);
        self
    }

    pub fn with_data(mut self, data: std::path::PathBuf) -> Self {
        self.data = Some(data);
        self
    }

    /// Adds the job scheduler (`job.get`, `job.list`, `job.cancel`, `job.resume`).
    /// Adds pipeline runs (`pipeline.run.start`, E20-02).
    pub fn with_pipelines(mut self, pipelines: Arc<crate::pipeline::run::Shared>) -> Self {
        self.pipelines = Some(pipelines);
        self
    }

    pub fn with_jobs(mut self, jobs: Arc<Scheduler>) -> Self {
        self.jobs = Some(jobs);
        self
    }

    fn jobs(&self) -> Result<&Arc<Scheduler>, RpcError> {
        self.jobs.as_ref().ok_or_else(|| {
            RpcError::veltrix(
                "DB_UNAVAILABLE",
                "the job scheduler isn't running",
                json!({}),
            )
        })
    }

    async fn job_get(&self, call: &Call) -> Result<Value, RpcError> {
        let id = job_id_of(&call.input)?;
        match self.jobs()?.get(id).await? {
            Some(job) => Ok(json!({ "job": job })),
            None => Err(crate::state::StateError::NotFound(crate::state::Entity::Job, id).into()),
        }
    }

    async fn job_list(&self, call: &Call) -> Result<Value, RpcError> {
        let i = &call.input;
        let uuid = |k: &str| {
            i.get(k)
                .and_then(Value::as_str)
                .and_then(crate::ipc::secret::parse_uuid)
        };
        let filter = ListFilter {
            states: i
                .get("states")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            kind: i.get("kind").and_then(Value::as_str).map(str::to_owned),
            project_id: uuid("project_id"),
            before: uuid("before_job_id"),
            limit: i.get("limit").and_then(Value::as_u64).unwrap_or(50) as u32,
        };
        let (jobs, next) = self.jobs()?.list(filter).await?;
        Ok(json!({ "jobs": jobs, "next_before_job_id": next }))
    }

    async fn job_cancel(&self, call: &Call) -> Result<Value, RpcError> {
        let id = job_id_of(&call.input)?;
        let corr = crate::ipc::secret::parse_uuid(&call.correlation_id).unwrap_or(id);
        let state = self.jobs()?.cancel(id, corr).await?;
        Ok(json!({ "state": state }))
    }

    async fn job_resume(&self, call: &Call) -> Result<Value, RpcError> {
        let id = job_id_of(&call.input)?;
        let corr = crate::ipc::secret::parse_uuid(&call.correlation_id).unwrap_or(id);
        let state = self.jobs()?.resume(id, corr).await?;
        Ok(json!({ "state": state }))
    }

    /// `logs.read {job_id, from_seq?, limit?}`: a page of the job's log (§9.3).
    async fn logs_read(&self, call: &Call) -> Result<Value, RpcError> {
        let id = job_id_of(&call.input)?;
        let jobs = self.jobs()?;
        if jobs.get(id).await?.is_none() {
            return Err(RpcError::from(crate::state::StateError::NotFound(
                crate::state::Entity::Job,
                id,
            )));
        }
        let from = call
            .input
            .get("from_seq")
            .and_then(Value::as_u64)
            .unwrap_or(1);
        let limit = call
            .input
            .get("limit")
            .and_then(Value::as_u64)
            .map_or(1000, |n| usize::try_from(n).unwrap_or(1000));
        let Some(logs) = jobs.logs().cloned() else {
            return Ok(json!({ "lines": [], "next_seq": null, "truncated": false }));
        };
        let page = tokio::task::spawn_blocking(move || logs.read(&id, from, limit))
            .await
            .map_err(|e| RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({})))?
            .map_err(|e| RpcError::veltrix("JOB_LOG_UNAVAILABLE", e.to_string(), json!({})))?;
        Ok(json!({ "lines": page.lines, "next_seq": page.next_seq, "truncated": page.truncated }))
    }

    /// `logs.export {job_id, path}` (E22-03, owner decisions 2026-12-20): writes the job's whole
    /// stored log as plain text to a new file at `path`, which the core got from the system Save
    /// dialog. Lines were masked when written; they go through the job's masking once more on
    /// the way out (it still knows the secrets of a job that's running). Audited.
    async fn logs_export(&self, call: &Call) -> Result<Value, RpcError> {
        let id = job_id_of(&call.input)?;
        let path = match call.input.get("path").and_then(Value::as_str) {
            Some(p) if std::path::Path::new(p).is_absolute() => std::path::PathBuf::from(p),
            _ => return Err(invalid_params("path must be an absolute path")),
        };
        let jobs = self.jobs()?;
        let job = jobs.get(id).await?.ok_or_else(|| {
            RpcError::from(crate::state::StateError::NotFound(
                crate::state::Entity::Job,
                id,
            ))
        })?;
        let Some(logs) = jobs.logs().cloned() else {
            return Err(RpcError::veltrix(
                "JOB_LOG_UNAVAILABLE",
                "job logs aren't available",
                json!({}),
            ));
        };
        let target = path.clone();
        let (lines, truncated) =
            tokio::task::spawn_blocking(move || -> Result<(u64, bool), String> {
                use std::io::Write;
                let file = new_private_file(&target).map_err(|e| e.to_string())?;
                let mut out = std::io::BufWriter::new(file);
                let (mut from, mut count, mut truncated) = (1u64, 0u64, false);
                loop {
                    let page = logs.read(&id, from, 5_000).map_err(|e| e.to_string())?;
                    truncated |= page.truncated;
                    for l in &page.lines {
                        let step = l["step"]
                            .as_str()
                            .map(|s| format!(" [{s}]"))
                            .unwrap_or_default();
                        let line = logs.masker().mask(&id, l["line"].as_str().unwrap_or(""));
                        writeln!(
                            out,
                            "{} {}{} {}",
                            l["ts"].as_str().unwrap_or(""),
                            l["stream"].as_str().unwrap_or(""),
                            step,
                            line
                        )
                        .map_err(|e| e.to_string())?;
                        count += 1;
                    }
                    match page.next_seq {
                        Some(n) if n > from => from = n,
                        _ => break,
                    }
                }
                out.flush().map_err(|e| e.to_string())?;
                Ok((count, truncated))
            })
            .await
            .map_err(|e| RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({})))?
            .map_err(|e| {
                RpcError::veltrix(
                    "JOB_LOG_UNAVAILABLE",
                    format!("the log couldn't be exported: {e}"),
                    json!({}),
                )
            })?;
        let mut event = AuditEvent::new(
            "logs.export",
            json!({ "job_id": crate::ipc::secret::uuid_string(&id), "lines": lines, "kind": job["kind"] }),
        );
        event.project_id = job["project_id"]
            .as_str()
            .and_then(crate::ipc::secret::parse_uuid);
        self.database()?
            .write(move |tx| audit::record(tx, &event))
            .await
            .map_err(db_error)?;
        Ok(json!({ "path": path.to_string_lossy(), "lines": lines, "truncated": truncated }))
    }

    /// Adds the event bus (`events.subscribe`, `events.unsubscribe`).
    pub fn with_events(mut self, bus: Arc<EventBus>) -> Self {
        self.events = Some(bus);
        self
    }

    fn bus(&self) -> Result<&Arc<EventBus>, RpcError> {
        self.events.as_ref().ok_or_else(|| {
            RpcError::veltrix("ENGINE_INTERNAL", "events aren't available", json!({}))
        })
    }

    /// `{"topics": [{"topic", "after_seq"?, "epoch"?}]}` → `{"epoch", "topics": [...]}`.
    /// Replayed events follow the result. An `after_seq` from an earlier epoch resumes a topic
    /// held only in memory from this run's start ([`EventBus::resume_after`]).
    fn events_subscribe(&self, session: &Session, call: &Call) -> Result<Value, RpcError> {
        let mut wanted = Vec::new();
        let mut bad = Vec::new();
        for (i, t) in call
            .input
            .get("topics")
            .unwrap_or(&Value::Null)
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let topic = t["topic"].as_str().unwrap_or_default();
            if !valid_topic(topic) {
                bad.push((
                    format!("/input/topics/{i}/topic"),
                    "isn't a topic: engine, or job/, run/, deployment/, project/ and a UUID".into(),
                ));
            }
            wanted.push((
                topic.to_owned(),
                t["after_seq"].as_u64(),
                t["epoch"].as_str().map(str::to_owned),
            ));
        }
        if !bad.is_empty() {
            return Err(RpcError::invalid_params(
                "events.subscribe isn't valid",
                &bad,
            ));
        }
        let bus = self.bus()?;
        let wanted: Vec<(String, Option<u64>)> = wanted
            .into_iter()
            .map(|(topic, after, epoch)| {
                let after = bus.resume_after(&topic, after, epoch.as_deref());
                (topic, after)
            })
            .collect();
        let replays = bus
            .subscribe(&session.connection_id, &wanted)
            .map_err(|why| RpcError::invalid_params(why, &[]))?;
        Ok(json!({
            "epoch": bus.epoch(),
            "topics": replays.iter().map(|r| json!({
                "topic": r.topic,
                "replayed": r.replayed,
                "complete": r.complete,
                "last_seq": r.last_seq,
            })).collect::<Vec<_>>(),
        }))
    }

    fn events_unsubscribe(&self, session: &Session, call: &Call) -> Result<Value, RpcError> {
        let topics: Vec<String> = call
            .input
            .get("topics")
            .unwrap_or(&Value::Null)
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t.as_str().map(str::to_owned))
            .collect();
        self.bus()?.unsubscribe(&session.connection_id, &topics);
        Ok(json!({}))
    }

    /// Adds the start-up reconciliation result (missing values in `engine.status`).
    pub fn with_reconciliation(mut self, r: Reconciliation) -> Self {
        self.reconciliation = Some(r);
        self
    }

    /// Adds the vault (its state in `engine.status`; secret operations later).
    pub fn with_vault(mut self, vault: Arc<VaultState>) -> Self {
        self.vault = Some(vault);
        self
    }

    /// Adds Git detection (its result in `engine.status`; E07-01).
    pub fn with_git(mut self, git: Arc<GitState>) -> Self {
        self.git = Some(git);
        self
    }

    /// Adds container runtime detection (`runtime.detect`, `runtime.select`, E08-01).
    pub fn with_runtime(mut self, runtime: Arc<RuntimeState>) -> Self {
        self.runtime = Some(runtime);
        self
    }

    fn runtime(&self) -> Result<&Arc<RuntimeState>, RpcError> {
        self.runtime.as_ref().ok_or_else(|| {
            RpcError::veltrix(
                "ENGINE_INTERNAL",
                "runtime detection isn't set up",
                json!({}),
            )
        })
    }

    /// Detects again and announces the result (`runtime` event on the `engine` topic), with
    /// the runtime's cached capability report (E08-02).
    async fn runtime_refresh(&self) -> Result<Value, RpcError> {
        let runtime = self.runtime()?;
        let detected = runtime.refresh(self.database.as_deref()).await;
        if let Some(bus) = &self.events {
            bus.publish("engine", "runtime", runtime.json());
        }
        let mut out = detected.detect_json();
        let cached = match (runtime.selected(), &self.database) {
            (Some((_, info, _)), Some(db)) => {
                runtime::check::cached(db, &runtime::check::identity(&info))
                    .await
                    .map_err(db_error)?
            }
            _ => None,
        };
        out["capabilities"] = cached.unwrap_or(Value::Null);
        Ok(out)
    }

    /// `runtime.guide` (UX S-01, E08-07): detects again and builds setup guidance from what
    /// was found and the cached capability report.
    async fn runtime_guide(&self) -> Result<Value, RpcError> {
        let runtime = self.runtime()?;
        runtime.refresh(self.database.as_deref()).await;
        let (selected, too_old, installed_not_running) = runtime.found();
        let report = match (&selected, &self.database) {
            (Some((_, info)), Some(db)) => {
                runtime::check::cached(db, &runtime::check::identity(info))
                    .await
                    .map_err(db_error)?
            }
            _ => None,
        };
        let folder = self
            .data
            .as_ref()
            .map(|d| d.join("worktrees").display().to_string())
            .unwrap_or_default();
        let os = match std::env::consts::OS {
            "macos" => "macos",
            "windows" => "windows",
            _ => "linux",
        };
        fn found(x: &Option<runtime::FoundRuntime>) -> Option<runtime::guide::Found<'_>> {
            x.as_ref().map(|(source, info)| runtime::guide::Found {
                source: source.as_str(),
                info,
            })
        }
        Ok(runtime::guide::guide(&runtime::guide::Facts {
            os,
            selected: found(&selected),
            too_old: found(&too_old),
            installed_not_running,
            report: report.as_ref(),
            folder: &folder,
        }))
    }

    /// `runtime.check` (§10.2, E08-02): starts the capability check as a job.
    async fn runtime_check(&self, call: &Call) -> Result<Value, RpcError> {
        let mut submission = runtime::check::submission()?;
        if let Some(id) = call
            .meta
            .operation_id
            .as_deref()
            .and_then(crate::ipc::secret::parse_uuid)
        {
            submission.id = id;
            submission.correlation_id = id;
        }
        let (job_id, state) = self.jobs()?.submit(submission).await?;
        Ok(json!({ "job_id": job_id, "state": state, "stream": format!("job/{job_id}") }))
    }

    /// Where the project's discovery stands (Discovery Spec §16; E14-07, owner decision
    /// 2026-12-10): `none` (never run), `current`, `running`, or `rerunning` when its input files
    /// changed since the last run and a run was started now (`stale` if jobs aren't running).
    async fn discovery_state(
        &self,
        id: [u8; 16],
        project: &Value,
        path: &std::path::Path,
    ) -> Value {
        use crate::discovery::run;
        let Ok(db) = self.database() else {
            return json!({ "state": "none" });
        };
        if run::running(db, id).await.unwrap_or(false) {
            return json!({ "state": "running" });
        }
        let top = std::path::PathBuf::from(project["repository"].as_str().unwrap_or_default());
        match run::stale(db, id, top, path.to_path_buf()).await {
            Ok(None) | Err(_) => json!({ "state": "none" }),
            Ok(Some(false)) => json!({ "state": "current" }),
            Ok(Some(true)) => {
                let Some(jobs) = &self.jobs else {
                    return json!({ "state": "stale" });
                };
                match run::submission(id) {
                    Ok(sub) => match jobs.submit(sub).await {
                        Ok((job_id, _)) => json!({ "state": "rerunning", "job_id": job_id }),
                        Err(_) => json!({ "state": "stale" }),
                    },
                    Err(_) => json!({ "state": "stale" }),
                }
            }
        }
    }

    /// `discovery.change.dismiss {field, value, evidence_hash}` (Discovery Spec §16; E14-07):
    /// the proposal doesn't come back until its evidence changes.
    async fn discovery_change_dismiss(&self, call: &Call) -> Result<Value, RpcError> {
        let project = required_project(call)?;
        let field = call
            .input
            .get("field")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let evidence = call
            .input
            .get("evidence_hash")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let value = call.input.get("value").cloned().unwrap_or(Value::Null);
        crate::discovery::run::dismiss(
            self.database()?,
            project,
            field,
            &value,
            evidence,
            crate::catalogue::now(),
        )
        .await
        .map_err(db_error)?;
        Ok(json!({ "dismissed": true }))
    }

    /// `discovery.answers.save {run_id, answers}` (Discovery Spec §15; E17-01): the user's
    /// answers to a run's questions, kept as a new profile version.
    async fn discovery_answers_save(&self, call: &Call) -> Result<Value, RpcError> {
        let project = required_project(call)?;
        let run = call
            .input
            .get("run_id")
            .and_then(Value::as_str)
            .and_then(crate::ipc::secret::parse_uuid)
            .ok_or_else(|| invalid_params("run_id must be a UUID"))?;
        let answers = call
            .input
            .get("answers")
            .and_then(Value::as_object)
            .cloned()
            .ok_or_else(|| invalid_params("answers must be an object"))?;
        let id = crate::ipc::secret::uuid_v7_bytes()
            .map_err(|e| RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({})))?;
        use crate::discovery::run::AnswerError;
        match crate::discovery::run::save_answers(
            self.database()?,
            project,
            run,
            answers,
            id,
            crate::catalogue::now(),
        )
        .await
        {
            Ok(v) => Ok(v),
            Err(AnswerError::NotFound) => Err(RpcError::veltrix(
                "DISCOVERY_NOT_RUN",
                "there's no such discovery run for this project",
                json!({}),
            )),
            Err(AnswerError::UnknownField(f)) => {
                Err(invalid_params(&format!("`{f}` isn't a field of this run")))
            }
            Err(AnswerError::Missing(fields)) => Err(RpcError::veltrix(
                "DISCOVERY_ANSWERS_INCOMPLETE",
                format!("{} question(s) aren't answered", fields.len()),
                json!({ "fields": fields }),
            )),
            Err(AnswerError::Db(e)) => Err(db_error(e)),
        }
    }

    /// The project's folder, name and slug, its latest answered discovery result, and the plan
    /// for its files (E17-03).
    async fn generation_plan(
        &self,
        project_id: [u8; 16],
    ) -> Result<(std::path::PathBuf, Value, crate::generate::Plan), RpcError> {
        let db = self.database()?;
        let project = crate::projects::get_one(db, project_id)
            .await
            .map_err(db_error)?
            .ok_or_else(|| project_error(crate::settings::ProjectProblem::NotFound))?;
        let result = crate::discovery::run::latest(db, project_id, None)
            .await
            .map_err(db_error)?
            .ok_or_else(|| {
                RpcError::veltrix(
                    "DISCOVERY_NOT_RUN",
                    "discovery hasn't run for this project yet",
                    json!({}),
                )
            })?;
        let asked: Vec<Value> = result["requires_confirmation"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if !asked.is_empty() {
            return Err(RpcError::veltrix(
                "DISCOVERY_ANSWERS_INCOMPLETE",
                format!("{} question(s) aren't answered", asked.len()),
                json!({ "fields": asked }),
            ));
        }
        let dir = std::path::PathBuf::from(project["path"].as_str().unwrap_or_default());
        let catalogue = crate::catalogue::head(db)
            .await
            .map_err(db_error)?
            .and_then(|h| crate::generate::Catalogue::load(&h.path, &h.version));
        let lock: Option<Value> = std::fs::read(dir.join(".veltrix/templates.lock"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        let name = project["name"].as_str().unwrap_or_default().to_owned();
        let slug = project["slug"].as_str().unwrap_or_default().to_owned();
        let plan = crate::generate::plan(
            &dir,
            &name,
            &slug,
            &result,
            catalogue.as_ref(),
            lock.as_ref(),
        );
        Ok((dir, result, plan))
    }

    /// `generate.preview` (Discovery Spec §14; FR-25; E17-03): what confirming the project's
    /// latest answered discovery result would write, as diffs.
    async fn generate_preview(&self, call: &Call) -> Result<Value, RpcError> {
        let project = required_project(call)?;
        let (_, result, plan) = self.generation_plan(project).await?;
        Ok(json!({
            "run_id": result["run_id"],
            "ready": plan.findings.is_empty(),
            "findings": plan.findings,
            "files": plan.items.iter().map(crate::generate::Item::json).collect::<Vec<_>>(),
        }))
    }

    /// `generate.apply {run_id, skip_changes}` (E17-03): writes the files, then confirms the
    /// discovery result with the configuration hash of what's now in `.veltrix/`.
    async fn generate_apply(&self, call: &Call) -> Result<Value, RpcError> {
        let project = required_project(call)?;
        let run = call
            .input
            .get("run_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let skip: Vec<String> = call
            .input
            .get("skip_changes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect();
        let (dir, result, plan) = self.generation_plan(project).await?;
        if result["run_id"] != run {
            return Err(RpcError::veltrix(
                "DISCOVERY_RESULT_CHANGED",
                "discovery's result changed since the preview",
                json!({}),
            ));
        }
        if !plan.findings.is_empty() {
            return Err(RpcError::veltrix(
                "VALIDATION_CONFIG_INVALID",
                "the files to write aren't valid yet",
                json!({ "findings": plan.findings }),
            ));
        }
        let (written, skipped) = crate::generate::apply(&dir, &plan, &skip).map_err(|e| {
            RpcError::veltrix(
                "PROJECT_FOLDER_NOT_FOUND",
                format!("the files couldn't be written: {e}"),
                json!({}),
            )
        })?;
        let hash = crate::config::drift::read_folder(&dir)
            .ok()
            .flatten()
            .map(|f| crate::config::drift::config_hash(&f.files))
            .unwrap_or_default();
        let run_bytes = crate::ipc::secret::parse_uuid(&run)
            .ok_or_else(|| invalid_params("run_id must be a UUID"))?;
        let db = self.database()?;
        crate::discovery::run::confirm(
            db,
            project,
            run_bytes,
            hash.clone(),
            crate::catalogue::now(),
        )
        .await
        .map_err(db_error)?;
        let skipped: Vec<Value> = skipped
            .into_iter()
            .map(|(path, reason)| json!({ "path": path, "reason": reason }))
            .collect();
        let mut event = AuditEvent::new(
            "generate.apply",
            json!({ "written": written, "skipped": skipped.len(), "config_hash": hash }),
        );
        event.project_id = Some(project);
        db.write(move |tx| audit::record(tx, &event))
            .await
            .map_err(db_error)?;
        let commit_offer = self.commit_offer(&project_row(db, project).await?).await;
        Ok(json!({
            "written": written,
            "skipped": skipped,
            "config_hash": hash,
            "commit_offer": commit_offer,
        }))
    }

    /// Whether the files just written can be committed from VELTRIX (E17-04, owner decisions
    /// 2026-12-14): `ready` in a trusted repository, `untrusted` otherwise (the user commits
    /// them, or trusts the repository), `unavailable` when Git can't read it. The message
    /// suggested is *Add* before `.veltrix/` was ever committed, *Update* after.
    async fn commit_offer(&self, project: &Value) -> Value {
        use crate::git::cli::{RepoPath, Rev, Trust};
        let unavailable = json!({ "state": "unavailable", "message": ADD_MESSAGE });
        let Ok(cli) = self.git_cli() else {
            return unavailable;
        };
        let Ok(db) = self.database() else {
            return unavailable;
        };
        let repository =
            std::path::PathBuf::from(project["repository"].as_str().unwrap_or_default());
        let Ok((repo, _)) = trust::open(&cli, db, &repository).await else {
            return unavailable;
        };
        let root = project["root"].as_str().unwrap_or(".");
        let folder = if root == "." {
            ".veltrix".to_owned()
        } else {
            format!("{root}/.veltrix")
        };
        let token = crate::cancel::CancelToken::new();
        let committed = match RepoPath::new(&folder) {
            Ok(folder) => cli
                .log(&repo, &Rev::Head, Some(&folder), 1, &token)
                .await
                .map(|c| !c.is_empty())
                .unwrap_or(false),
            Err(_) => false,
        };
        json!({
            "state": if *repo.trust() == Trust::Full { "ready" } else { "untrusted" },
            "message": if committed { UPDATE_MESSAGE } else { ADD_MESSAGE },
        })
    }

    /// `project.caches.clear` (Engine Spec §11.4; E18-03, owner decisions 2026-12-14): the
    /// project's cache volumes and every derived job image; refused while a container uses one
    /// of the volumes (`CACHE_IN_USE`).
    async fn project_caches_clear(&self, call: &Call) -> Result<Value, RpcError> {
        let id = required_project(call)?;
        let db = self.database()?;
        project_row(db, id).await?;
        let Some((docker, _, _)) = self.runtime()?.selected() else {
            return Err(RpcError::veltrix(
                "RUNTIME_NOT_FOUND",
                "no container runtime is running, so there are no caches to clear",
                json!({}),
            ));
        };
        let install = crate::runtime::sweep::install_label(db)
            .await
            .map_err(db_error)?;
        let cleared = crate::runtime::cache::clear(&docker, &install, &id).await?;
        let mut event = AuditEvent::new(
            "project.caches.clear",
            json!({ "volumes": cleared.volumes.len(), "images": cleared.images.len() }),
        );
        event.project_id = Some(id);
        db.write(move |tx| audit::record(tx, &event))
            .await
            .map_err(db_error)?;
        Ok(json!({ "volumes": cleared.volumes.len(), "images": cleared.images.len() }))
    }

    /// `git.commit {message, paths}` (PRD §13.8 rule 2; E17-04, owner decisions 2026-12-14):
    /// commits only `paths` (relative to the project's folder) in the project's repository,
    /// with the user's message and the `Veltrix-Generated: true` trailer. The repository's
    /// hooks run; an untrusted repository is refused.
    /// `git.hooks.status`, `git.hooks.install` (`change: Some(true)`) and `git.hooks.remove`
    /// (`Some(false)`) (Engine Spec §13; E23-02).
    async fn git_hooks(&self, call: &Call, change: Option<bool>) -> Result<Value, RpcError> {
        use crate::git::hooks;
        let id = required_project(call)?;
        let db = self.database()?;
        let project = project_row(db, id).await?;
        let data = self.data.as_ref().ok_or_else(|| {
            RpcError::veltrix("ENGINE_INTERNAL", "the data folder isn't known", json!({}))
        })?;
        let launcher = hooks::launcher_path(data);
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(std::path::PathBuf::from);
        let cli = self.git_cli()?;
        let top = std::path::PathBuf::from(project["repository"].as_str().unwrap_or_default());
        let (repo, _) = trust::open(&cli, db, &top).await?;
        let trusted = *repo.trust() == crate::git::cli::Trust::Full;
        let layout = hooks::layout(&cli, &repo, &top, true).await?;
        let events: Vec<String> = match change {
            None => hooks::EVENTS.iter().map(|e| (*e).to_owned()).collect(),
            Some(_) => call
                .input
                .get("events")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|e| hooks::EVENTS.contains(e))
                .map(str::to_owned)
                .collect(),
        };
        if change == Some(true) && !trusted {
            return Err(crate::git::cli::GitError::Untrusted(
                "Git hooks run code, so they can only be installed in a trusted repository".into(),
            )
            .into());
        }
        let io = |e: std::io::Error| {
            RpcError::veltrix(
                "ENGINE_INTERNAL",
                format!("can't change the Git hook: {e}"),
                json!({}),
            )
        };
        if let Some(install) = change {
            let mut changed = Vec::new();
            for e in &events {
                let st = if install {
                    hooks::install(&layout, &launcher, home.as_deref(), e).map_err(io)?
                } else {
                    hooks::remove(&layout, &launcher, home.as_deref(), e).map_err(io)?
                };
                changed.push(json!({ "event": e, "state": st["state"] }));
            }
            let mut event = AuditEvent::new(
                if install {
                    "git.hooks.install"
                } else {
                    "git.hooks.remove"
                },
                json!({ "hooks": changed }),
            );
            event.project_id = Some(id);
            db.write(move |tx| audit::record(tx, &event))
                .await
                .map_err(db_error)?;
        }
        let statuses: Vec<Value> = hooks::EVENTS
            .iter()
            .map(|e| hooks::event_status(&layout, &launcher, home.as_deref(), e))
            .collect();
        Ok(json!({
            "hooks_dir": layout.dir.to_string_lossy(),
            "launcher": launcher.to_string_lossy(),
            "trusted": trusted,
            "events": statuses,
        }))
    }

    /// `trigger.fire {repo, event}` (Engine Spec §13; E23-02): from `veltrix-engine trigger`.
    async fn trigger_fire(&self, call: &Call) -> Result<Value, RpcError> {
        let repo = call
            .input
            .get("repo")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid_params("repo is required"))?;
        let event = call
            .input
            .get("event")
            .and_then(Value::as_str)
            .filter(|e| crate::git::hooks::EVENTS.contains(e))
            .ok_or_else(|| invalid_params("event must be a Git hook trigger event"))?;
        crate::pipeline::triggers::fire(self.pipelines()?, repo, event).await
    }

    /// `trigger.status`, and `trigger.check` (`check`: the project's polling triggers checked
    /// now first) (Engine Spec §13; E23-03).
    async fn trigger_status(&self, call: &Call, check: bool) -> Result<Value, RpcError> {
        let id = required_project(call)?;
        let project = project_row(self.database()?, id).await?;
        let poller = self.poller.as_ref().ok_or_else(|| {
            RpcError::veltrix("ENGINE_INTERNAL", "polling isn't available", json!({}))
        })?;
        if check {
            poller.tick(Some(id)).await?;
        }
        poller
            .status(
                id,
                project["repository"].as_str().unwrap_or_default(),
                project["root"].as_str().unwrap_or("."),
            )
            .await
    }

    /// The server in `input.server_id` (E25-02).
    async fn server_of(&self, call: &Call) -> Result<crate::hostkeys::Server, RpcError> {
        let id = call
            .input
            .get("server_id")
            .and_then(Value::as_str)
            .and_then(crate::ipc::secret::parse_uuid)
            .ok_or_else(|| invalid_params("server_id must be a UUID"))?;
        crate::hostkeys::server(self.database()?, id).await
    }

    /// `server.hostkey.probe` (Engine Spec §10.3; E25-02): the presented key against the pinned
    /// one and the expected fingerprint; an expected fingerprint that matches pins it.
    async fn hostkey_probe(&self, call: &Call) -> Result<Value, RpcError> {
        use crate::hostkeys::{self, How, State};
        let db = self.database()?;
        let server = self.server_of(call).await?;
        let probe = crate::ssh::probe(&server.host, server.port).await?;
        let mut pinned = hostkeys::current(db, server.id).await?;
        let state = hostkeys::check(&server, pinned.as_ref(), &probe)?;
        if state == State::Expected {
            let op = call
                .meta
                .operation_id
                .as_deref()
                .and_then(crate::ipc::secret::parse_uuid)
                .unwrap_or(server.id);
            pinned = Some(hostkeys::pin(db, server.id, &probe, op, How::Expected).await?);
        }
        let shared = hostkeys::shared_with(db, server.id, &probe.key.fingerprint).await?;
        let mut presented = probe.key.json();
        presented["host_key_algorithm"] = json!(probe.negotiated.host_key);
        Ok(json!({
            "presented": presented,
            "state": state.as_str(),
            "pinned": pinned.as_ref().map(crate::hostkeys::Pinned::json),
            "expected_fingerprint": server.expected_fingerprint,
            "shared_with": shared.iter().map(|(id, label)| json!({ "server_id": crate::ipc::secret::uuid_string(id), "label": label })).collect::<Vec<_>>(),
        }))
    }

    /// Probes the server for `server.hostkey.trust`: its key must still be the one the user
    /// chose, and an expected fingerprint must match.
    async fn hostkey_trust_probe(
        &self,
        call: &Call,
    ) -> Result<(crate::hostkeys::Server, crate::ssh::Probe), RpcError> {
        let db = self.database()?;
        let server = self.server_of(call).await?;
        let wanted = call
            .input
            .get("fingerprint")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let probe = crate::ssh::probe(&server.host, server.port).await?;
        if !crate::hostkeys::fingerprints_equal(&wanted, &probe.key.fingerprint) {
            return Err(crate::ssh::SshError::HostKeyChanged {
                presented: probe.key,
                pinned: vec![wanted],
            }
            .into());
        }
        let pinned = crate::hostkeys::current(db, server.id).await?;
        crate::hostkeys::check(&server, pinned.as_ref(), &probe)?;
        Ok((server, probe))
    }

    /// What trusting a host key asks the user to confirm (§10.3): the engine's dialog text,
    /// bound to the server and the fingerprint.
    async fn hostkey_trust_requirement(&self, call: &Call) -> Result<Requirement, RpcError> {
        let db = self.database()?;
        let (server, probe) = self.hostkey_trust_probe(call).await?;
        let pinned = crate::hostkeys::current(db, server.id).await?;
        let shared = crate::hostkeys::shared_with(db, server.id, &probe.key.fingerprint).await?;
        let previous = pinned.filter(|p| p.fingerprint != probe.key.fingerprint);
        Ok(Requirement::new(crate::hostkeys::dialog(
            &server,
            &probe,
            previous.as_ref(),
            &shared,
        ))
        .bind(
            "server_id",
            json!(crate::ipc::secret::uuid_string(&server.id)),
        )
        .bind("fingerprint", json!(probe.key.fingerprint)))
    }

    /// `server.hostkey.trust` (high-risk; the core has confirmed it): pins the presented key.
    async fn hostkey_trust(&self, call: &Call) -> Result<Value, RpcError> {
        let db = self.database()?;
        let (server, probe) = self.hostkey_trust_probe(call).await?;
        let op = call
            .meta
            .operation_id
            .as_deref()
            .and_then(crate::ipc::secret::parse_uuid)
            .unwrap_or(server.id);
        let key = crate::hostkeys::pin(db, server.id, &probe, op, crate::hostkeys::How::Confirmed)
            .await?;
        Ok(json!({ "key": key.json() }))
    }

    /// The open vault, or why it can't be used.
    fn vault(&self) -> Result<&crate::vault::Vault, RpcError> {
        match self.vault.as_deref() {
            Some(VaultState::Ready(v)) => Ok(v),
            Some(VaultState::Unavailable(e)) => {
                Err(RpcError::veltrix(e.code(), e.to_string(), json!({})))
            }
            None => Err(RpcError::veltrix(
                "VAULT_NOT_OPENED",
                "the vault isn't open",
                json!({}),
            )),
        }
    }

    fn plan_of(call: &Call) -> Result<[u8; 16], RpcError> {
        call.input
            .get("plan_id")
            .and_then(Value::as_str)
            .and_then(crate::ipc::secret::parse_uuid)
            .ok_or_else(|| invalid_params("plan_id must be a UUID"))
    }

    fn operation_id(call: &Call, fallback: [u8; 16]) -> [u8; 16] {
        call.meta
            .operation_id
            .as_deref()
            .and_then(crate::ipc::secret::parse_uuid)
            .unwrap_or(fallback)
    }

    /// `server.key.get` (E25-03): the server's key, public part only, if it has one.
    async fn server_key_get(&self, call: &Call) -> Result<Value, RpcError> {
        let server = self.server_of(call).await?;
        let key = crate::serverkeys::current(self.database()?, server.id).await?;
        Ok(
            json!({ "key": key.as_ref().map(crate::serverkeys::Stored::json), "login_user": server.admin_user }),
        )
    }

    /// `server.key.generate` (`text: None`) and `server.key.import` (the core passes the file
    /// the user picked): stores the server's key in the vault.
    async fn server_key_new(&self, call: &Call, text: Option<String>) -> Result<Value, RpcError> {
        use secrecy::SecretString;
        let db = self.database()?;
        let vault = self.vault()?;
        let server = self.server_of(call).await?;
        let replace = call.input.get("replace").and_then(Value::as_bool) == Some(true);
        let (key, action) = match text {
            None => (crate::serverkeys::generate()?, "server.key.generate"),
            Some(text) => {
                let passphrase = call
                    .input
                    .get("passphrase")
                    .and_then(Value::as_str)
                    .filter(|p| !p.is_empty())
                    .map(|p| SecretString::from(p.to_owned()));
                (
                    crate::serverkeys::parse(&text, passphrase.as_ref())?,
                    "server.key.import",
                )
            }
        };
        let op = Self::operation_id(call, server.id);
        let stored =
            crate::serverkeys::store(db, vault, &server, &key, action, replace, op).await?;
        Ok(json!({ "key": stored.json() }))
    }

    /// `server.key.install {server_id, password}` (E25-03): installs the server's key for its
    /// login user with a one-time password, then proves the key works.
    async fn server_key_install(&self, call: &Call) -> Result<Value, RpcError> {
        use secrecy::SecretString;
        let server = self.server_of(call).await?;
        let password = call
            .input
            .get("password")
            .and_then(Value::as_str)
            .filter(|p| !p.is_empty())
            .map(|p| SecretString::from(p.to_owned()))
            .ok_or_else(|| invalid_params("password is required"))?;
        crate::serverkeys::install(self.database()?, self.vault()?, &server, password).await
    }

    /// `server.hostkey.list`: the server's keys, newest first.
    async fn hostkey_list(&self, call: &Call) -> Result<Value, RpcError> {
        let server = self.server_of(call).await?;
        let keys = crate::hostkeys::history(self.database()?, server.id).await?;
        Ok(json!({ "keys": keys.iter().map(crate::hostkeys::Pinned::json).collect::<Vec<_>>() }))
    }

    async fn git_commit(&self, call: &Call) -> Result<Value, RpcError> {
        use crate::git::cli::RepoPath;
        use crate::git::commit::{self, CommitError};
        let id = required_project(call)?;
        let db = self.database()?;
        let project = project_row(db, id).await?;
        let message = call
            .input
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let root = project["root"].as_str().unwrap_or(".");
        let mut paths = Vec::new();
        for p in call
            .input
            .get("paths")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let p = p.as_str().unwrap_or_default();
            if p.split(['/', '\\'])
                .any(|part| part.eq_ignore_ascii_case(".git"))
            {
                return Err(crate::git::cli::GitError::InvalidPath(format!(
                    "{p:?} is inside Git's own folder"
                ))
                .into());
            }
            let full = if root == "." {
                p.to_owned()
            } else {
                format!("{root}/{p}")
            };
            paths.push(RepoPath::new(&full)?);
        }
        let cli = self.git_cli()?;
        let repository =
            std::path::PathBuf::from(project["repository"].as_str().unwrap_or_default());
        let (repo, _) = trust::open(&cli, db, &repository).await?;
        let token = crate::cancel::CancelToken::new();
        // Generated content (the default) gets the trailer; editor saves don't (E21-06).
        let generated = call
            .input
            .get("generated")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let sha = match commit::commit(&cli, &repo, &paths, message, generated, &token).await {
            Ok(sha) => sha,
            Err(CommitError::Git(e)) => return Err(e.into()),
            Err(CommitError::Identity(m)) => {
                return Err(RpcError::veltrix("GIT_IDENTITY_MISSING", m, json!({})));
            }
            Err(CommitError::Message(m)) => return Err(invalid_params(&m)),
        };
        let sha = sha.map(|s| s.as_str().to_owned());
        if let Some(sha) = &sha {
            let mut event = AuditEvent::new(
                "git.commit",
                json!({ "sha": sha, "files": paths.len(), "generated": generated }),
            );
            event.project_id = Some(id);
            db.write(move |tx| audit::record(tx, &event))
                .await
                .map_err(db_error)?;
        }
        Ok(json!({ "sha": sha }))
    }

    /// `discovery.run` (Discovery Spec §3; E14-05): a discovery job for the project in
    /// `meta.project_id`.
    async fn discovery_run(&self, call: &Call) -> Result<Value, RpcError> {
        let project = required_project(call)?;
        crate::projects::get_one(self.database()?, project)
            .await
            .map_err(db_error)?
            .ok_or_else(|| project_error(crate::settings::ProjectProblem::NotFound))?;
        let mut submission = crate::discovery::run::submission(project)?;
        if let Some(id) = call
            .meta
            .operation_id
            .as_deref()
            .and_then(crate::ipc::secret::parse_uuid)
        {
            submission.id = id;
            submission.correlation_id = id;
        }
        let (job_id, state) = self.jobs()?.submit(submission).await?;
        Ok(json!({ "job_id": job_id, "state": state, "stream": format!("job/{job_id}") }))
    }

    /// `discovery.profile.get {run_id?}` (Discovery Spec §17; E14-05): the project's latest
    /// discovery result, or the run named.
    async fn discovery_profile_get(&self, call: &Call) -> Result<Value, RpcError> {
        let project = required_project(call)?;
        let run = match call.input.get("run_id").and_then(Value::as_str) {
            Some(r) => Some(
                crate::ipc::secret::parse_uuid(r)
                    .ok_or_else(|| invalid_params("run_id must be a UUID"))?,
            ),
            None => None,
        };
        crate::discovery::run::latest(self.database()?, project, run)
            .await
            .map_err(db_error)?
            .ok_or_else(|| {
                RpcError::veltrix(
                    "DISCOVERY_NOT_RUN",
                    "discovery hasn't run for this project yet",
                    json!({}),
                )
            })
    }

    /// `runtime.select {endpoint}` (§10.2, E08-01): a local endpoint that answers, or `null`
    /// for automatic detection.
    async fn runtime_select(&self, call: &Call) -> Result<Value, RpcError> {
        let url = match call.input.get("endpoint") {
            Some(Value::String(u)) => {
                let endpoint =
                    runtime::Endpoint::parse(u).map_err(|why| runtime::unsupported(u, &why))?;
                if let Err((_, why)) = runtime::probe(&endpoint).await {
                    return Err(RpcError::veltrix(
                        "RUNTIME_NOT_FOUND",
                        format!("{u} isn't answering: {why}"),
                        json!({ "endpoint": u }),
                    ));
                }
                Some(endpoint.url())
            }
            _ => None,
        };
        runtime::set_chosen(self.database()?, url)
            .await
            .map_err(db_error)?;
        self.runtime_refresh().await
    }

    /// `settings.get` (E09-05): every app setting, defaults filled in, and with
    /// `meta.project_id` that project's own settings (E09-07).
    async fn settings_get(&self, call: &Call) -> Result<Value, RpcError> {
        let db = self.database()?;
        let settings = crate::settings::get(db).await.map_err(db_error)?;
        let Some(id) = project_of(call)? else {
            return Ok(json!({ "settings": settings }));
        };
        let project = crate::settings::project_get(db, id)
            .await
            .map_err(db_error)?
            .map_err(project_error)?;
        Ok(json!({ "settings": settings, "project": project }))
    }

    /// `settings.project.set {mode}` (E09-07): the project in `meta.project_id` (required)
    /// gets its own mode, or follows the global one again with `null`.
    async fn settings_project_set(&self, call: &Call) -> Result<Value, RpcError> {
        let id = required_project(call)?;
        let project = crate::settings::project_set(self.database()?, id, call.input.clone())
            .await
            .map_err(db_error)?
            .map_err(project_error)?;
        Ok(json!({ "project": project }))
    }

    /// `settings.set {values}` (E09-05): the schema has checked every key and value; an empty
    /// change is refused here, as the validator has no `minProperties`.
    async fn settings_set(&self, call: &Call) -> Result<Value, RpcError> {
        let values = call
            .input
            .get("values")
            .and_then(Value::as_object)
            .filter(|v| !v.is_empty())
            .cloned()
            .ok_or_else(|| invalid_params("values must name at least one setting"))?;
        let settings = crate::settings::set(self.database()?, values)
            .await
            .map_err(db_error)?;
        // New limits apply to jobs that start from now on (§6.2, E09-06).
        if let Some(jobs) = &self.jobs {
            jobs.set_limits(crate::settings::limits(&settings));
        }
        Ok(json!({ "settings": settings }))
    }

    /// `workspace.list {include_archived?}` (E11-01).
    async fn workspace_list(&self, call: &Call) -> Result<Value, RpcError> {
        let all = call.input.get("include_archived").and_then(Value::as_bool) == Some(true);
        let workspaces = crate::workspaces::list(self.database()?, all)
            .await
            .map_err(db_error)?;
        Ok(json!({ "workspaces": workspaces }))
    }

    /// `workspace.create {name}` (E11-01).
    async fn workspace_create(&self, call: &Call) -> Result<Value, RpcError> {
        let name = workspace_name(call)?;
        workspace_result(crate::workspaces::create(self.database()?, name).await)
    }

    /// `workspace.rename {workspace_id, name}` (E11-01).
    async fn workspace_rename(&self, call: &Call) -> Result<Value, RpcError> {
        let id = workspace_id(call)?;
        let name = workspace_name(call)?;
        workspace_result(crate::workspaces::rename(self.database()?, id, name).await)
    }

    /// `workspace.archive {workspace_id}` (E11-01).
    async fn workspace_archive(&self, call: &Call) -> Result<Value, RpcError> {
        let id = workspace_id(call)?;
        workspace_result(crate::workspaces::archive(self.database()?, id).await)
    }

    /// `workspace.restore {workspace_id}` (E11-01).
    async fn workspace_restore(&self, call: &Call) -> Result<Value, RpcError> {
        let id = workspace_id(call)?;
        workspace_result(crate::workspaces::restore(self.database()?, id).await)
    }

    /// `project.list {workspace_id?, include_archived?}` (E11-02).
    async fn project_list(&self, call: &Call) -> Result<Value, RpcError> {
        let workspace = match call.input.get("workspace_id") {
            None => None,
            Some(_) => Some(workspace_id(call)?),
        };
        let all = call.input.get("include_archived").and_then(Value::as_bool) == Some(true);
        let projects = crate::projects::list(self.database()?, workspace, all)
            .await
            .map_err(db_error)?;
        Ok(json!({ "projects": projects }))
    }

    /// `catalogue.get` (E12-02): the head catalogue, with whether it's out of date.
    async fn catalogue_get(&self) -> Result<Value, RpcError> {
        let head = crate::catalogue::head(self.database()?)
            .await
            .map_err(db_error)?;
        Ok(json!({ "head": head.map(|h| h.json(&crate::catalogue::now())) }))
    }

    /// `project.rename {name}`, `project.move {workspace_id}`, `project.archive` and
    /// `project.restore`, for the project in `meta.project_id` (E11-04; owner decisions
    /// 2026-12-09). Each answers `{project}`.
    async fn project_change(&self, call: &Call) -> Result<Value, RpcError> {
        use crate::projects::Change;
        let id = required_project(call)?;
        let change = match call.method() {
            "project.rename" => Change::Rename(workspace_name(call)?),
            "project.move" => Change::Move(workspace_id(call)?),
            "project.archive" => Change::Archive,
            _ => Change::Restore,
        };
        let corr = crate::ipc::secret::parse_uuid(&call.correlation_id);
        let project = crate::projects::change(self.database()?, id, change, corr)
            .await
            .map_err(db_error)?
            .map_err(project_problem)?;
        Ok(json!({ "project": project }))
    }

    /// `project.delete {confirm_name}` (owner decisions 2026-12-26): deletes the archived
    /// project in `meta.project_id` ([`crate::projects::delete`]), then removes what lives
    /// outside `engine.db`: its vault values, its job log files and, when a runtime is running,
    /// its build caches. Clean-up failures after the deletion are logged, not returned: the
    /// project is gone either way.
    async fn project_delete(&self, call: &Call) -> Result<Value, RpcError> {
        let id = required_project(call)?;
        let confirm = call
            .input
            .get("confirm_name")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid_params("confirm_name is required"))?
            .to_owned();
        let corr = crate::ipc::secret::parse_uuid(&call.correlation_id);
        let db = self.database()?;
        let deleted = crate::projects::delete(db, id, confirm, corr)
            .await
            .map_err(db_error)?
            .map_err(project_problem)?;
        let pid = crate::ipc::secret::uuid_string(&id);
        if !deleted.secrets.is_empty() {
            match self.vault() {
                Ok(vault) => {
                    for secret in &deleted.secrets {
                        if let Err(e) = vault.delete(*secret) {
                            tracing::warn!(project = %pid, error = %e, "a deleted project's secret stayed in the vault");
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!(project = %pid, error = %e.message, "the vault isn't open, so a deleted project's secrets stayed in it")
                }
            }
        }
        if let Some(data) = &self.data {
            let logs = data.join("logs");
            for rel in &deleted.logs {
                let path = std::path::Path::new(rel);
                if path.is_absolute()
                    || path
                        .components()
                        .any(|c| !matches!(c, std::path::Component::Normal(_)))
                {
                    continue;
                }
                let file = logs.join(path);
                if let Err(e) = std::fs::remove_file(&file)
                    && e.kind() != std::io::ErrorKind::NotFound
                {
                    tracing::warn!(project = %pid, error = %e, "a deleted project's log file stayed");
                }
                // The run's folder goes once it's empty.
                if let Some(parent) = file.parent()
                    && parent != logs
                {
                    let _ = std::fs::remove_dir(parent);
                }
            }
        }
        let mut caches_cleared = false;
        if let Ok(runtime) = self.runtime()
            && let Some((docker, _, _)) = runtime.selected()
        {
            match crate::runtime::sweep::install_label(db).await {
                Ok(install) => match crate::runtime::cache::clear(&docker, &install, &id).await {
                    Ok(_) => caches_cleared = true,
                    Err(e) => {
                        tracing::warn!(project = %pid, error = %e.message, "a deleted project's build caches stayed")
                    }
                },
                Err(e) => {
                    tracing::warn!(project = %pid, error = %e, "a deleted project's build caches stayed")
                }
            }
        }
        Ok(json!({
            "project_id": pid,
            "name": deleted.project["name"],
            "repository_forgotten": deleted.repository_forgotten,
            "removed": deleted.counts,
            "caches_cleared": caches_cleared,
        }))
    }

    /// `project.root.set {root}` (Discovery Spec §8.4; E14-06, owner decision 2026-12-10): the
    /// project becomes the app at `root` in its repository (a monorepo candidate), and
    /// discovery runs there.
    async fn project_root_set(&self, call: &Call) -> Result<Value, RpcError> {
        use crate::projects::{self, Change};
        let id = required_project(call)?;
        let db = self.database()?;
        let current = projects::get_one(db, id)
            .await
            .map_err(db_error)?
            .ok_or_else(|| project_error(crate::settings::ProjectProblem::NotFound))?;
        let top = std::path::PathBuf::from(current["repository"].as_str().unwrap_or_default());
        let root = call
            .input
            .get("root")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let root = projects::app_root(&top, root).map_err(project_problem)?;
        let corr = crate::ipc::secret::parse_uuid(&call.correlation_id);
        let project = projects::change(db, id, Change::Root(root), corr)
            .await
            .map_err(db_error)?
            .map_err(project_problem)?;
        // Discovery for the app, when jobs are running.
        let job = match &self.jobs {
            Some(jobs) => {
                let (job_id, state) = jobs.submit(crate::discovery::run::submission(id)?).await?;
                json!({ "job_id": job_id, "state": state, "stream": format!("job/{job_id}") })
            }
            None => Value::Null,
        };
        Ok(json!({ "project": project, "discovery": job }))
    }

    /// `project.get` with `meta.project_id` (E11-03; owner decisions 2026-12-09): the project,
    /// a Git summary, whether it has VELTRIX configuration, and its next action. Archived
    /// projects can be read too.
    async fn project_get(&self, call: &Call) -> Result<Value, RpcError> {
        let id = required_project(call)?;
        let db = self.database()?;
        let project = crate::projects::get_one(db, id)
            .await
            .map_err(db_error)?
            .ok_or_else(|| project_error(crate::settings::ProjectProblem::NotFound))?;
        let path = std::path::PathBuf::from(project["path"].as_str().unwrap_or_default());
        let (git, undecided, branches) = match self.git_summary(&project).await {
            Ok((git, decision, branches)) => (
                git,
                matches!(decision, trust::Decision::Undecided { .. }),
                Some(branches),
            ),
            Err(e) => (
                json!({
                    "state": "unavailable",
                    "code": e.data["code"].as_str().unwrap_or("GIT_FAILED"),
                    "message": e.message,
                }),
                false,
                None,
            ),
        };
        let config = self
            .config_status(id, &project, &path, branches.as_deref())
            .await?;
        let discovery = self.discovery_state(id, &project, &path).await;
        // The latest discovery result: questions left, and whether it's confirmed (E17-01/03).
        let questions = crate::discovery::run::state(db, id)
            .await
            .map_err(db_error)?
            .map(|(_, n, confirmed)| (n, confirmed));
        let veltrix = path.join(".veltrix");
        // The files step is offered again when a file is missing, when the pipeline deploys to
        // an environment that has no file (pipelines generated before 2026-12-26), or when a
        // generated Dockerfile comes from an older version of its template.
        let files_missing = veltrix.is_dir()
            && (["dependencies.json", "pipeline.json"]
                .iter()
                .any(|f| !veltrix.join(f).exists())
                || deploys_to_missing_environment(&veltrix)
                || template_outdated(&veltrix));
        let next = crate::projects::next_action(undecided, &project, questions, files_missing)
            .map(|(id, available)| json!({ "id": id, "available": available }));
        Ok(json!({
            "project": project,
            "git": git,
            "config": config,
            "discovery": discovery,
            "next_action": next,
        }))
    }

    /// Checks the project's `.veltrix/` folder as it is on disk (Engine Spec §9.2; E13-05) and
    /// records the result: `{state: "missing"}`, or `valid` / `invalid` with the findings and
    /// where it stands against the last approval (E13-06).
    async fn config_status(
        &self,
        id: [u8; 16],
        project: &Value,
        path: &std::path::Path,
        branches: Option<&[String]>,
    ) -> Result<Value, RpcError> {
        let status = match self.check_config(id, project, path, branches).await? {
            Ok(status) => status,
            Err(shown) => return Ok(shown),
        };
        let review = crate::config::sensitive::review(self.database()?, id, &status)
            .await
            .map_err(db_error)?;
        let mut out = status.json();
        out["review"] = review.map_or(
            Value::Null,
            |r| json!({ "needed": r.needed(), "first": r.first, "changes": r.changes.len() }),
        );
        Ok(out)
    }

    /// Checks and records the project's `.veltrix/` folder: its status, or (as `Err`) what to
    /// show when there's no folder or it can't be read.
    async fn check_config(
        &self,
        id: [u8; 16],
        project: &Value,
        path: &std::path::Path,
        branches: Option<&[String]>,
    ) -> Result<Result<crate::config::drift::Status, Value>, RpcError> {
        use crate::config::drift;
        let folder = match drift::read_folder(path) {
            Ok(Some(folder)) => folder,
            Ok(None) => return Ok(Err(json!({ "state": "missing" }))),
            Err(e) => {
                return Ok(Err(json!({
                    "state": "invalid",
                    "hash": null,
                    "errors": 1,
                    "warnings": 0,
                    "findings": [crate::config::Finding::error(
                        ".veltrix/",
                        "",
                        "S:file",
                        "config.unreadable",
                        format!("`.veltrix/` couldn't be read: {e}."),
                    ).json()],
                    "not_checked": [],
                    "review": null,
                })));
            }
        };
        let status = self.check_folder(project, &folder, branches).await?;
        drift::record(self.database()?, id, &status, crate::catalogue::now())
            .await
            .map_err(db_error)?;
        Ok(Ok(status))
    }

    /// Checks `folder` (the project's `.veltrix/` files, perhaps with a draft in place of one)
    /// against the catalogues and the repository, without recording anything.
    async fn check_folder(
        &self,
        project: &Value,
        folder: &crate::config::drift::Folder,
        branches: Option<&[String]>,
    ) -> Result<crate::config::drift::Status, RpcError> {
        use crate::config::drift;
        use crate::config::rules::{Bundle, Catalogue, Context, DirRepo};
        let db = self.database()?;
        // The catalogue: the newest this engine has, and the one dependencies.json names.
        let named_version = folder
            .files
            .get(crate::config::rules::DEPENDENCIES)
            .and_then(|b| serde_json::from_slice::<Value>(b).ok())
            .and_then(|d| d["catalogue_version"].as_str().map(str::to_owned));
        let catalogue = match crate::catalogue::head(db).await.map_err(db_error)? {
            None => None,
            Some(head) => {
                let dir = match &named_version {
                    Some(v) if *v == head.version => Some(head.path.clone()),
                    Some(v) => {
                        let v = v.clone();
                        db.read(move |c| {
                            use rusqlite::OptionalExtension;
                            c.query_row(
                                "SELECT local_path FROM catalogue_versions WHERE version = ?1",
                                [v],
                                |r| r.get::<_, String>(0),
                            )
                            .optional()
                        })
                        .await
                        .map_err(db_error)?
                        .map(std::path::PathBuf::from)
                    }
                    None => None,
                };
                Some(Catalogue {
                    newest: head.version.clone(),
                    named: dir.as_deref().and_then(Bundle::from_dir),
                })
            }
        };
        let repository = DirRepo::new(project["repository"].as_str().unwrap_or_default());
        let status = {
            let ctx = Context {
                repo: Some(&repository),
                catalogue: catalogue.as_ref(),
                branches,
                today: crate::catalogue::now().chars().take(10).collect(),
                for_run: false,
            };
            drift::check(folder, &ctx)
        };
        Ok(status)
    }

    /// The project in `meta.project_id`, its configuration checked and valid, and its review
    /// against the last approval (E13-06).
    async fn config_review_of(
        &self,
        call: &Call,
    ) -> Result<(Value, crate::config::sensitive::Review), RpcError> {
        use crate::config::{drift, sensitive};
        let id = required_project(call)?;
        let db = self.database()?;
        let project = crate::projects::get_one(db, id)
            .await
            .map_err(db_error)?
            .ok_or_else(|| project_error(crate::settings::ProjectProblem::NotFound))?;
        let path = std::path::PathBuf::from(project["path"].as_str().unwrap_or_default());
        let status = match self.check_config(id, &project, &path, None).await? {
            Ok(status) => status,
            Err(_) => {
                return Err(RpcError::veltrix(
                    "VALIDATION_SCHEMA",
                    "the project has no readable .veltrix/ folder",
                    json!({}),
                ));
            }
        };
        drift::require_valid(&status)?;
        let review = sensitive::review(db, id, &status)
            .await
            .map_err(db_error)?
            .ok_or_else(|| {
                RpcError::veltrix(
                    "VALIDATION_SCHEMA",
                    "the configuration files couldn't all be read",
                    json!({}),
                )
            })?;
        Ok((project, review))
    }

    /// `project.config.review` (E13-06): the sensitive changes since the last approval.
    async fn project_config_review(&self, call: &Call) -> Result<Value, RpcError> {
        Ok(self.config_review_of(call).await?.1.json())
    }

    /// The approval's review, if the configuration on disk is still the one named in the call.
    async fn config_approve_review(
        &self,
        call: &Call,
    ) -> Result<(Value, crate::config::sensitive::Review), RpcError> {
        let (project, review) = self.config_review_of(call).await?;
        let wanted = call.input.get("config_hash").and_then(Value::as_str);
        if wanted != Some(review.config_hash.as_str()) {
            return Err(RpcError::veltrix(
                "VALIDATION_CONFIG_DRIFT",
                "the configuration changed since it was reviewed",
                json!({ "config_hash": review.config_hash }),
            ));
        }
        Ok((project, review))
    }

    /// What approving needs confirmed: the sensitive changes, in a native dialog the engine
    /// writes (§6.5 step 4). Nothing when there are none.
    async fn config_approve_requirement(
        &self,
        call: &Call,
    ) -> Result<Option<Requirement>, RpcError> {
        let (project, review) = self.config_approve_review(call).await?;
        if !review.needed() {
            return Ok(None);
        }
        let name = project["name"].as_str().unwrap_or("this project");
        Ok(Some(
            Requirement::new(crate::config::sensitive::dialog(name, &review))
                .bind("project_id", json!(call.meta.project_id))
                .bind("config_hash", json!(review.config_hash)),
        ))
    }

    /// `project.config.approve {config_hash}` (E13-06).
    async fn project_config_approve(&self, call: &Call) -> Result<Value, RpcError> {
        let (_, review) = self.config_approve_review(call).await?;
        let id = required_project(call)?;
        crate::config::sensitive::approve(
            self.database()?,
            id,
            &review,
            crate::ipc::secret::parse_uuid(&call.correlation_id),
            crate::catalogue::now(),
        )
        .await
        .map_err(db_error)?;
        Ok(json!({ "approved_hash": review.config_hash, "changes": review.changes.len() }))
    }

    /// The branch, the last commit in the project's folder, and how many paths in it changed,
    /// read with the trust the repository has now (reduced until trusted).
    async fn git_summary(
        &self,
        project: &Value,
    ) -> Result<(Value, trust::Decision, Vec<String>), RpcError> {
        use crate::git::cli::{RepoPath, Rev};
        let cli = self.git_cli()?;
        let repository =
            std::path::PathBuf::from(project["repository"].as_str().unwrap_or_default());
        let root = project["root"].as_str().unwrap_or(".").to_owned();
        let (repo, decision) = trust::open(&cli, self.database()?, &repository).await?;
        let token = crate::cancel::CancelToken::new();
        let status = cli.status(&repo, &token).await?;
        let changes = status
            .entries
            .iter()
            .filter_map(|e| {
                use crate::git::cli::StatusEntry as E;
                match e {
                    E::Changed { path, .. }
                    | E::Renamed { path, .. }
                    | E::Unmerged { path, .. }
                    | E::Untracked { path } => Some(path),
                    E::Ignored { .. } => None,
                }
            })
            .filter(|p| crate::projects::in_root(&root, p))
            .count();
        let commit = if status.branch.oid.is_some() {
            let folder = if root == "." {
                None
            } else {
                Some(RepoPath::new(&root)?)
            };
            cli.log(&repo, &Rev::Head, folder.as_ref(), 1, &token)
                .await?
                .into_iter()
                .next()
                .map(|c| {
                    json!({
                        "sha": c.oid,
                        "subject": c.subject,
                        "author": c.author_name,
                        "committed_at": c.author_date,
                    })
                })
        } else {
            None
        };
        // Branch names as filters see them: `main`, and remote ones without the remote's name.
        let branches = cli
            .branches(&repo, &token)
            .await?
            .into_iter()
            .filter_map(|b| {
                if let Some(local) = b.name.strip_prefix("refs/heads/") {
                    return Some(local.to_owned());
                }
                let remote = b.name.strip_prefix("refs/remotes/")?;
                let (_, name) = remote.split_once('/')?;
                (name != "HEAD").then(|| name.to_owned())
            })
            .collect();
        Ok((
            json!({
                "state": "ready",
                "branch": status.branch.head,
                "commit": commit,
                "changes": changes,
                "upstream": status.branch.upstream,
                "ahead": status.branch.ahead,
                "behind": status.branch.behind,
            }),
            decision,
            branches,
        ))
    }

    /// `project.add {path, workspace_id, name?, init_git?}` (E11-02; owner decisions
    /// 2026-12-09): finds the repository's top folder, initialises Git if asked, scans its
    /// configuration for trust and adds the project.
    async fn project_add(&self, call: &Call) -> Result<Value, RpcError> {
        use crate::projects::{self, Problem};
        let workspace = workspace_id(call)?;
        let path = call
            .input
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let name = match call.input.get("name") {
            None => None,
            Some(_) => Some(workspace_name(call)?),
        };
        let init_git = call.input.get("init_git").and_then(Value::as_bool) == Some(true);
        let db = self.database()?;
        let folder = projects::folder(path).map_err(project_problem)?;
        let (top, initialised_git) = match projects::find_top(&folder) {
            Some(top) => (top, false),
            None => {
                let at = folder.to_string_lossy().into_owned();
                projects::check(db, workspace, Some(at), Some(".".into()))
                    .await
                    .map_err(db_error)?
                    .map_err(project_problem)?;
                if !init_git {
                    return Err(project_problem(Problem::NotInRepository));
                }
                let repo = crate::git::cli::Repo::new(&folder, crate::git::cli::Trust::Full);
                self.git_cli()?
                    .command(&repo, "init")
                    .flag("-q")
                    .writes()
                    .run(&crate::cancel::CancelToken::new())
                    .await?;
                (folder.clone(), true)
            }
        };
        let root = projects::root_of(&top, &folder).ok_or_else(|| {
            project_problem(Problem::FolderNotFound(format!(
                "{path} has a name that isn't valid Unicode"
            )))
        })?;
        let repository = top.to_string_lossy().into_owned();
        projects::check(db, workspace, Some(repository.clone()), Some(root.clone()))
            .await
            .map_err(db_error)?
            .map_err(project_problem)?;
        let scan = trust::scan(&self.git_cli()?, &top).await?;
        let decision = trust::decide(
            &scan,
            trust::stored(db, &scan.path_text())
                .await
                .map_err(db_error)?
                .as_ref(),
        );
        let new = projects::NewProject {
            workspace,
            repository: scan.path_text(),
            root,
            name: name.unwrap_or_else(|| projects::default_name(&folder)),
            undecided: matches!(decision, trust::Decision::Undecided { .. }),
            initialised_git,
        };
        let corr = crate::ipc::secret::parse_uuid(&call.correlation_id);
        let project = projects::add(db, new, corr)
            .await
            .map_err(db_error)?
            .map_err(project_problem)?;
        Ok(json!({ "project": project, "trust": trust::inspect_json(&scan, decision) }))
    }

    /// `settings.security.set {device_auth}` (E09-06): confirmed natively with device
    /// authentication before it gets here; audited as `settings.security_changed`.
    async fn settings_security_set(&self, call: &Call) -> Result<Value, RpcError> {
        let on = call
            .input
            .get("device_auth")
            .and_then(Value::as_bool)
            .ok_or_else(|| invalid_params("device_auth must be true or false"))?;
        let corr = crate::ipc::secret::parse_uuid(&call.correlation_id);
        let settings = crate::settings::set_security(self.database()?, on, corr)
            .await
            .map_err(db_error)?;
        Ok(json!({ "settings": settings }))
    }

    fn vault_json(&self) -> Value {
        match self.vault.as_deref() {
            Some(VaultState::Ready(_)) => json!({
                "state": "ready",
                "missing_values": self.reconciliation.as_ref().map_or(0, |r| r.missing.len()),
            }),
            Some(VaultState::Unavailable(e)) => json!({
                "state": "unavailable",
                "code": e.code(),
                "message": e.to_string(),
            }),
            None => json!({ "state": "unavailable", "code": "VAULT_NOT_OPENED" }),
        }
    }

    /// Adds the engine database (the `audit.*` operations).
    pub fn with_database(mut self, database: Arc<Database>) -> Self {
        self.idempotency = Some(Arc::new(Idempotency::new(Arc::clone(&database))));
        self.database = Some(database);
        self
    }

    fn database(&self) -> Result<&Arc<Database>, RpcError> {
        self.database.as_ref().ok_or_else(|| {
            RpcError::veltrix(
                "DB_UNAVAILABLE",
                "the engine database isn't open",
                json!({}),
            )
        })
    }

    /// `{"after_seq"?: n, "limit"?: 1..500}` → `{"records": [...], "next_after_seq"}`.
    async fn audit_list(&self, call: &Call) -> Result<Value, RpcError> {
        let p = &call.input;
        const KEYS: &[&str] = &[
            "after_seq",
            "before_seq",
            "order",
            "action",
            "project_id",
            "correlation_id",
            "from",
            "to",
            "limit",
        ];
        if let Some(k) = p.keys().find(|k| !KEYS.contains(&k.as_str())) {
            return Err(invalid_params(&format!("{k} isn't an audit.list param")));
        }
        let newest_first = match p.get("order").and_then(Value::as_str) {
            None | Some("asc") => false,
            Some("desc") => true,
            Some(_) => return Err(invalid_params("order must be asc or desc")),
        };
        let seq = |k: &str, min: i64| -> Result<Option<i64>, RpcError> {
            p.get(k)
                .map(|v| {
                    v.as_i64().filter(|n| *n >= min).ok_or_else(|| {
                        invalid_params(&format!("{k} must be a whole number ≥ {min}"))
                    })
                })
                .transpose()
        };
        let after_seq = seq("after_seq", 0)?;
        let before_seq = seq("before_seq", 1)?;
        // Typed clients send the default after_seq 0 whatever the order.
        if newest_first && after_seq.is_some_and(|n| n > 0) {
            return Err(invalid_params(
                "after_seq pages oldest first; use before_seq with order desc",
            ));
        }
        if !newest_first && before_seq.is_some() {
            return Err(invalid_params(
                "before_seq pages newest first; add order desc",
            ));
        }
        let limit = match p.get("limit") {
            None => 100,
            Some(v) => v
                .as_u64()
                .filter(|n| (1..=u64::from(AUDIT_LIST_MAX)).contains(n))
                .map(|n| n as u32)
                .ok_or_else(|| invalid_params("limit must be 1 to 500"))?,
        };
        let uuid = |k: &str| -> Result<Option<[u8; 16]>, RpcError> {
            p.get(k)
                .and_then(Value::as_str)
                .map(|s| {
                    crate::ipc::secret::parse_uuid(s)
                        .ok_or_else(|| invalid_params(&format!("{k} must be a UUID")))
                })
                .transpose()
        };
        let time = |k: &str| -> Result<Option<String>, RpcError> {
            p.get(k)
                .and_then(Value::as_str)
                .map(|s| {
                    audit::stored_time(s).ok_or_else(|| {
                        invalid_params(&format!(
                            "{k} must be a UTC time such as 2026-12-04T09:00:00.000Z"
                        ))
                    })
                })
                .transpose()
        };
        let q = audit::Query {
            newest_first,
            after_seq: if newest_first {
                None
            } else {
                Some(after_seq.unwrap_or(0))
            },
            before_seq,
            action_prefix: p.get("action").and_then(Value::as_str).map(str::to_owned),
            project_id: uuid("project_id")?,
            correlation_id: uuid("correlation_id")?,
            from: time("from")?,
            to: time("to")?,
            limit,
        };
        let records = self
            .database()?
            .read(move |c| audit::query(c, &q))
            .await
            .map_err(db_error)?;
        let last = records.last().map(|r| r.seq);
        Ok(json!({
            "records": records.iter().map(audit::AuditRecord::export_object).collect::<Vec<_>>(),
            "next_after_seq": if newest_first { None } else { last },
            "next_before_seq": if newest_first { last } else { None },
        }))
    }

    /// `{}` → the verification report (§14).
    async fn audit_verify(&self, call: &Call) -> Result<Value, RpcError> {
        if !call.input.is_empty() {
            return Err(invalid_params("audit.verify takes no params"));
        }
        let v = self
            .database()?
            .read(|c| {
                let tx = c.unchecked_transaction()?; // one snapshot for the whole walk
                audit::verify(&tx)
            })
            .await
            .map_err(db_error)?;
        Ok(verification_json(&v))
    }

    /// `{"path": absolute path of a new file}` → `{"path", "records", "last_hash"}`. Writes the
    /// chain as JSON Lines, then records `audit.export`. An existing file is never overwritten.
    async fn audit_export(&self, call: &Call) -> Result<Value, RpcError> {
        let path = match (call.input.get("path"), call.input.len()) {
            (Some(Value::String(p)), 1) if std::path::Path::new(p).is_absolute() => {
                std::path::PathBuf::from(p)
            }
            _ => return Err(invalid_params("params must be {\"path\": absolute path}")),
        };
        let db = self.database()?;
        let target = path.clone();
        let written = db
            .read(move |c| {
                let tx = c.unchecked_transaction()?;
                let file = new_private_file(&target).map_err(to_sql_error)?;
                let mut out = std::io::BufWriter::new(file);
                audit::export(&tx, &mut out).map_err(to_sql_error)
            })
            .await
            .map_err(|e| {
                RpcError::veltrix(
                    "AUDIT_EXPORT_FAILED",
                    format!("the audit log couldn't be exported: {e}"),
                    json!({}),
                )
            })?;
        let (records, last_hash) = written;
        let last_hex = last_hash.map(|h| hex(&h));
        let event = AuditEvent::new(
            "audit.export",
            json!({ "records": records, "last_hash": last_hex }),
        );
        db.write(move |tx| audit::record(tx, &event))
            .await
            .map_err(db_error)?;
        Ok(json!({
            "path": path.to_string_lossy(),
            "records": records,
            "last_hash": last_hex,
        }))
    }

    /// Adds control of the engine log (`engine.debug_logging`).
    pub fn with_logging(mut self, logging: Arc<Logging>) -> Self {
        self.logging = Some(logging);
        self
    }

    fn status(&self, session: &Session) -> Value {
        json!({
            "state": self.lifecycle.state().as_str(),
            "active_jobs": self.lifecycle.active_work(),
            "engine_version": ENGINE_VERSION,
            "protocol": session.protocol.to_string(),
            "log_level": self.logging.as_ref().map_or("info", |l| l.state().level),
            "vault": self.vault_json(),
            "git": self.git.as_ref().map_or_else(|| GitState::new().json(), |g| g.json()),
            "runtime": self
                .runtime
                .as_ref()
                .map_or_else(|| json!({ "state": "checking" }), |r| r.json()),
        })
    }

    /// `{"enabled": bool}` → `{"level", "debug_until"}`. Debug ends by itself after an hour.
    fn debug_logging(&self, call: &Call) -> Result<Value, RpcError> {
        let enabled = match (call.input.get("enabled"), call.input.len()) {
            (Some(Value::Bool(b)), 1) => *b,
            _ => {
                return Err(RpcError::protocol(
                    code::INVALID_PARAMS,
                    "PROTOCOL_INVALID_PARAMS",
                    "params must be {\"enabled\": true | false}",
                ));
            }
        };
        let Some(logging) = &self.logging else {
            return Err(RpcError::veltrix(
                "ENGINE_LOG_UNAVAILABLE",
                "the engine log couldn't be opened at start-up",
                json!({}),
            ));
        };
        let state = logging.set_debug(enabled);
        Ok(json!({ "level": state.level, "debug_until": state.debug_until }))
    }

    fn shutdown(&self, call: &Call) -> Result<Value, RpcError> {
        let mode = match (call.input.get("mode"), call.input.len()) {
            (Some(Value::String(m)), 1) => ShutdownMode::parse(m),
            _ => None,
        }
        .ok_or_else(|| {
            RpcError::protocol(
                code::INVALID_PARAMS,
                "PROTOCOL_INVALID_PARAMS",
                "params must be {\"mode\": \"drain\" | \"cancel\"}",
            )
        })?;
        let state = self.lifecycle.request_shutdown(mode);
        Ok(json!({ "state": state.as_str() }))
    }
}

/// The `audit.verify` result.
pub fn verification_json(v: &audit::Verification) -> Value {
    json!({
        "ok": v.first_broken.is_none(),
        "checked": v.checked,
        "last_good_seq": v.last_good_seq,
        "from_checkpoint": v.from_checkpoint,
        "first_broken": v.first_broken.as_ref().map(|b| json!({
            "seq": b.seq,
            "reason": b.reason.as_str(),
        })),
    })
}

fn to_sql_error(e: std::io::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(e))
}

/// Creates `path` for writing: it must not exist; owner-only on Unix.
fn new_private_file(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)
}

impl Handler for EngineOps {
    fn events(&self, session: &Session) -> Option<crate::events::EventStream> {
        self.events
            .as_ref()
            .map(|b| b.connect(&session.connection_id))
    }

    async fn handle(&self, session: &Session, call: &Call) -> Result<Value, RpcError> {
        // While starting, only engine.status is answered (§3.4; engine.hello is the handshake).
        if self.lifecycle.state() == State::Starting && call.method() != "engine.status" {
            return Err(not_accepting(State::Starting));
        }
        // Idempotent operations run once per key and input (§4.9).
        if call.operation.idempotent {
            let key = call.meta.idempotency_key.as_deref().unwrap_or_default();
            let store = self.idempotency.as_ref().ok_or_else(|| {
                RpcError::veltrix(
                    "DB_UNAVAILABLE",
                    "the engine database isn't open",
                    json!({}),
                )
            })?;
            return store
                .run(call.method(), key, &call.input, || {
                    self.confirmed(session, call)
                })
                .await;
        }
        self.confirmed(session, call).await
    }
}

impl EngineOps {
    /// What `call` needs the user to confirm (§4.11), if anything. Every `high-risk`
    /// operation does, except the confirmation operations themselves. Operations replace the
    /// generic summary and add their bindings in their own stories (`secret-write` decides per
    /// call: production secrets only).
    ///
    /// Device authentication follows the user's setting (E09-06), except for changing that
    /// setting, which always asks for it; if the setting can't be read, it asks.
    async fn requirement(&self, call: &Call) -> Result<Option<Requirement>, RpcError> {
        let req = match call.method() {
            "repository.trust" => self.repository_trust_requirement(call).await?,
            "project.config.approve" => self.config_approve_requirement(call).await?,
            "pipeline.gate.approve" => Some(self.gate_approve_requirement(call).await?),
            "server.hostkey.trust" => Some(self.hostkey_trust_requirement(call).await?),
            "deployment.approve" => Some(
                crate::deploy::approve_requirement(
                    self.database()?,
                    required_project(call)?,
                    Self::deployment_of(call)?,
                )
                .await?,
            ),
            "deployment.lock.takeover" => Some(
                crate::deploy::serverlock::takeover_requirement(
                    self.database()?,
                    required_project(call)?,
                    Self::deployment_of(call)?,
                )
                .await?,
            ),
            "changeplan.approve" => Some(
                crate::plans::approve_requirement(self.database()?, Self::plan_of(call)?).await?,
            ),
            "pipeline.save" => self.pipeline_save_requirement(call).await?,
            "environment.save" => self.environment_save_requirement(call).await?,
            "secret.set" | "secret.delete" => self.secret_requirement(call).await?,
            "environment.target.bind" => Some(self.environment_bind_requirement(call).await?),
            "settings.security.set" => Some(Self::security_requirement(call)),
            m => match call.operation.class {
                OperationClass::HighRisk if !m.starts_with("approval.") => {
                    Some(Requirement::new(format!("Run {m}")))
                }
                _ => None,
            },
        };
        let Some(mut req) = req else {
            return Ok(None);
        };
        if call.method() != "settings.security.set"
            && let Some(db) = &self.database
        {
            req.device_auth = crate::settings::device_auth(db).await.unwrap_or(true);
        }
        Ok(Some(req))
    }

    /// What turning device authentication on or off asks the user to confirm.
    fn security_requirement(call: &Call) -> Requirement {
        let on = call.input.get("device_auth").and_then(Value::as_bool) == Some(true);
        let summary = if on {
            "Turn device authentication on: risky actions will ask you to prove it's you."
        } else {
            "Turn device authentication off: risky actions will no longer ask you to prove it's you, only to confirm."
        };
        Requirement::new(summary).bind("device_auth", json!(on))
    }

    /// Runs `call` once any confirmation it needs is given.
    async fn confirmed(&self, session: &Session, call: &Call) -> Result<Value, RpcError> {
        if let Some(req) = self.requirement(call).await? {
            confirm::check(self.database()?, call, &req).await?;
        }
        self.dispatch(session, call).await
    }

    /// `pipeline.run.start {ref?}` (Engine Spec §6.4; E20-02): a manual run.
    fn pipelines(&self) -> Result<&Arc<crate::pipeline::run::Shared>, RpcError> {
        self.pipelines.as_ref().ok_or_else(|| {
            RpcError::veltrix(
                "ENGINE_INTERNAL",
                "pipeline runs aren't available",
                json!({}),
            )
        })
    }

    /// `pipeline.get` (E21-01): the project folder's `pipeline.json` as it is on disk, for the
    /// editor, with its findings and the editor's layout file (Config Spec §8.3; ignored when
    /// it isn't valid).
    async fn pipeline_get(&self, call: &Call) -> Result<Value, RpcError> {
        let id = required_project(call)?;
        let db = self.database()?;
        let project = crate::projects::get_one(db, id)
            .await
            .map_err(db_error)?
            .ok_or_else(|| project_error(crate::settings::ProjectProblem::NotFound))?;
        let path = std::path::PathBuf::from(project["path"].as_str().unwrap_or_default());
        let veltrix = path.join(".veltrix");
        let file = veltrix.join("pipeline.json");
        let bytes = match std::fs::read(&file) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(
                    json!({ "state": "missing", "pipeline": null, "layout": null,
                    "layout_note": null, "findings": [] }),
                );
            }
            Err(e) => {
                return Ok(
                    json!({ "state": "unreadable", "pipeline": null, "layout": null,
                    "layout_note": null, "findings": [crate::config::Finding::error(
                        "pipeline.json", "", "S:file", "config.unreadable",
                        format!("pipeline.json couldn't be read: {}.", e.kind()),
                    ).json()] }),
                );
            }
        };
        let Ok(pipeline) = serde_json::from_slice::<Value>(&bytes) else {
            return Ok(
                json!({ "state": "unreadable", "pipeline": null, "layout": null,
                "layout_note": null, "findings": [crate::config::Finding::error(
                    "pipeline.json", "", "S:json", "config.not_json",
                    "pipeline.json isn't valid JSON.",
                ).json()] }),
            );
        };
        // Its findings, from checking the whole folder as project.get does.
        let branches = self.git_summary(&project).await.ok().map(|(_, _, b)| b);
        let findings: Vec<Value> = match self
            .check_config(id, &project, &path, branches.as_deref())
            .await?
        {
            Ok(status) => status.json()["findings"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|f| {
                    f["file"]
                        .as_str()
                        .is_some_and(|p| p.trim_start_matches(".veltrix/") == "pipeline.json")
                })
                .cloned()
                .collect(),
            Err(shown) => shown["findings"].as_array().cloned().unwrap_or_default(),
        };
        let (layout, note) = crate::pipeline::layout(&veltrix.join("ui/pipeline.layout.json"));
        Ok(json!({
            "state": "present",
            "pipeline": pipeline,
            "layout": layout,
            "layout_note": note,
            "findings": findings,
        }))
    }

    /// The `scope` (and `environment`) of a secret operation.
    fn secret_scope(call: &Call) -> Result<crate::secrets::Scope, RpcError> {
        Ok(match call.input.get("scope").and_then(Value::as_str) {
            Some("environment") => crate::secrets::Scope::Environment(
                call.input
                    .get("environment")
                    .and_then(Value::as_str)
                    .filter(|e| crate::environments::name_ok(e))
                    .ok_or_else(|| {
                        invalid_params("an environment scope needs an environment name")
                    })?
                    .to_owned(),
            ),
            _ => crate::secrets::Scope::Pipeline,
        })
    }

    /// The checked `name` of a secret operation.
    fn secret_name(call: &Call) -> Result<String, RpcError> {
        call.input
            .get("name")
            .and_then(Value::as_str)
            .filter(|n| crate::secrets::valid_name(n))
            .map(str::to_owned)
            .ok_or_else(|| {
                invalid_params("name must be an upper-case secret name like DB_PASSWORD")
            })
    }

    /// Changing a production or staging environment's secret is confirmed natively (owner
    /// decision 2026-12-29): the dialog names the project, environment and secret, never the
    /// value. An environment whose file can't be read counts as production.
    async fn secret_requirement(&self, call: &Call) -> Result<Option<Requirement>, RpcError> {
        let crate::secrets::Scope::Environment(env) = Self::secret_scope(call)? else {
            return Ok(None);
        };
        let name = Self::secret_name(call)?;
        let id = required_project(call)?;
        let (project, path) = self.project_folder(id).await?;
        let kind = std::fs::read(path.join(crate::config::rules::environment_file(&env)))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| v["kind"].as_str().map(str::to_owned))
            .unwrap_or_else(|| "production".into());
        if kind != "production" && kind != "staging" {
            return Ok(None);
        }
        let pname = project["name"].as_str().unwrap_or("this project");
        let text = if call.method() == "secret.delete" {
            format!(
                "Delete the value of {name} in {pname}'s {kind} environment \"{env}\"?\n\nDeployments there will be missing it until it's set again."
            )
        } else {
            format!(
                "Set a new value for {name} in {pname}'s {kind} environment \"{env}\"?\n\nThe next deployment there uses it."
            )
        };
        Ok(Some(
            Requirement::new(text)
                .bind("project_id", json!(call.meta.project_id))
                .bind("environment", json!(env))
                .bind("name", json!(name)),
        ))
    }

    /// `secret.set {scope, environment?, name, value}` (E27-02; owner decisions 2026-12-29):
    /// stores a new version of the secret's value in the vault. The value is never returned,
    /// logged, audited or kept anywhere else. Audited as `secret.write` (name and version).
    async fn secret_set(&self, call: &Call) -> Result<Value, RpcError> {
        let id = required_project(call)?;
        let db = self.database()?;
        project_row(db, id).await?;
        let scope = Self::secret_scope(call)?;
        let name = Self::secret_name(call)?;
        let generate = call.input.get("generate").and_then(Value::as_bool) == Some(true);
        let value = match (generate, call.input.get("value").and_then(Value::as_str)) {
            (true, None) => crate::secrets::generate(&name)?,
            (false, Some(v)) if !v.is_empty() && v.len() <= crate::secrets::MAX_VALUE => {
                secrecy::SecretString::from(v.to_owned())
            }
            (true, Some(_)) => {
                return Err(invalid_params("give either value or generate, not both"));
            }
            _ => return Err(invalid_params("value must be 1 byte to 64 KiB of text")),
        };
        let op = crate::ipc::secret::parse_uuid(&call.correlation_id).unwrap_or([0; 16]);
        let changed = crate::secrets::set(db, self.vault()?, id, &scope, &name, &value, op).await?;
        self.secret_audit(call, id, "secret.write", &scope, &name, changed.version)
            .await?;
        Ok(
            json!({ "name": name, "version": changed.version, "replaced": changed.existed,
                   "generated": generate }),
        )
    }

    /// `secret.delete {scope, environment?, name}` (E27-02): removes the value, every version.
    /// Audited as `secret.delete`.
    async fn secret_delete(&self, call: &Call) -> Result<Value, RpcError> {
        let id = required_project(call)?;
        let db = self.database()?;
        project_row(db, id).await?;
        let scope = Self::secret_scope(call)?;
        let name = Self::secret_name(call)?;
        let changed = crate::secrets::delete(db, self.vault()?, id, &scope, &name).await?;
        if changed.existed {
            self.secret_audit(call, id, "secret.delete", &scope, &name, None)
                .await?;
        }
        Ok(json!({ "name": name, "deleted": changed.existed }))
    }

    async fn secret_audit(
        &self,
        call: &Call,
        project: [u8; 16],
        action: &str,
        scope: &crate::secrets::Scope,
        name: &str,
        version: Option<u32>,
    ) -> Result<(), RpcError> {
        let (kind, env) = match scope {
            crate::secrets::Scope::Pipeline => ("pipeline", None),
            crate::secrets::Scope::Environment(e) => ("environment", Some(e.clone())),
        };
        let mut event = AuditEvent::new(
            action,
            json!({ "scope": kind, "environment": env, "name": name, "version": version }),
        );
        event.subject_type = Some("project".into());
        event.subject_id = Some(project);
        event.project_id = Some(project);
        event.correlation_id = crate::ipc::secret::parse_uuid(&call.correlation_id);
        self.database()?
            .write(move |tx| audit::record(tx, &event))
            .await
            .map(drop)
            .map_err(db_error)
    }

    /// `secret.list {scope, environment?}` (Engine Spec §12; E21-05): the project's secret names
    /// in a scope, never their values.
    async fn secret_list(&self, call: &Call) -> Result<Value, RpcError> {
        let id = required_project(call)?;
        let db = self.database()?;
        project_row(db, id).await?;
        let scope = Self::secret_scope(call)?;
        let secrets = crate::secrets::list(db, id, &scope)
            .await
            .map_err(db_error)?;
        Ok(json!({ "secrets": secrets }))
    }

    /// What saving `pipeline` would write and mean: its canonical bytes, the folder checked with
    /// them, and the sensitive-change review against the approved configuration (E21-06).
    async fn pipeline_save_plan(&self, call: &Call) -> Result<SavePlan, RpcError> {
        let draft = call.input.get("pipeline").cloned().unwrap_or(Value::Null);
        self.config_save_plan(call, crate::config::rules::PIPELINE, draft)
            .await
    }

    /// What saving `draft` as the project's config file `rel` would write and mean: its
    /// canonical bytes, the folder checked with them, and the sensitive-change review against
    /// the approved configuration (E21-06; environments, E27-01).
    async fn config_save_plan(
        &self,
        call: &Call,
        rel: &str,
        draft: Value,
    ) -> Result<SavePlan, RpcError> {
        use crate::config::versions::{Registry, Upgrade, WriteError};
        let id = required_project(call)?;
        let db = self.database()?;
        let project = crate::projects::get_one(db, id)
            .await
            .map_err(db_error)?
            .ok_or_else(|| project_error(crate::settings::ProjectProblem::NotFound))?;
        let path = std::path::PathBuf::from(project["path"].as_str().unwrap_or_default());
        let previous = std::fs::read(path.join(rel)).ok();
        let file = rel.trim_start_matches(".veltrix/").to_owned();
        let invalid = |findings: Vec<Value>| {
            RpcError::veltrix(
                "VALIDATION_CONFIG_INVALID",
                format!("{file} wouldn't be valid, so it wasn't saved"),
                json!({ "findings": findings }),
            )
        };
        let written = Registry::production()
            .write(rel, previous.as_deref(), &draft, Upgrade::Keep)
            .map_err(|e| match e {
                WriteError::Invalid(findings) => {
                    invalid(findings.iter().map(crate::config::Finding::json).collect())
                }
                WriteError::NeedsUpgrade { message, .. } => {
                    RpcError::veltrix("VALIDATION_SCHEMA", message, json!({}))
                }
            })?;
        let mut folder = match crate::config::drift::read_folder(&path) {
            Ok(Some(f)) => f,
            _ => crate::config::drift::Folder {
                files: Default::default(),
                more: false,
            },
        };
        folder.files.insert(rel.to_owned(), written.bytes.clone());
        let branches = self.git_summary(&project).await.ok().map(|(_, _, b)| b);
        let status = self
            .check_folder(&project, &folder, branches.as_deref())
            .await?;
        if !status.valid() {
            return Err(invalid(
                status.json()["findings"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default(),
            ));
        }
        let review = crate::config::sensitive::review(db, id, &status)
            .await
            .map_err(db_error)?;
        Ok(SavePlan {
            project_id: id,
            name: project["name"]
                .as_str()
                .unwrap_or("this project")
                .to_owned(),
            path,
            previous,
            written,
            status,
            review,
        })
    }

    /// Saving with sensitive changes is confirmed natively (owner decision 2026-12-19): the
    /// engine-written dialog lists them, bound to the project and the configuration hash the
    /// save makes. Without any, nothing is asked.
    async fn pipeline_save_requirement(
        &self,
        call: &Call,
    ) -> Result<Option<Requirement>, RpcError> {
        let plan = match self.pipeline_save_plan(call).await {
            Ok(p) => p,
            // The handler reports why it can't save.
            Err(_) => return Ok(None),
        };
        let Some(review) = plan.review.filter(|r| r.needed()) else {
            return Ok(None);
        };
        Ok(Some(
            Requirement::new(crate::config::sensitive::dialog(&plan.name, &review))
                .bind("project_id", json!(call.meta.project_id))
                .bind("config_hash", json!(review.config_hash)),
        ))
    }

    /// `pipeline.save {pipeline, base, layout?, overwrite?}` (E21-06; Config Spec §8.4, owner
    /// decisions 2026-12-19): writes the draft as the project's pipeline.json in canonical form,
    /// never an invalid one, and the editor's layout file. If pipeline.json changed on disk since
    /// `base` (the pipeline the draft started from), it refuses unless `overwrite`. The saved
    /// configuration becomes the approved one: sensitive changes were confirmed natively.
    async fn pipeline_save(&self, call: &Call) -> Result<Value, RpcError> {
        let plan = self.pipeline_save_plan(call).await?;
        let db = self.database()?;
        let rel = crate::config::rules::PIPELINE;
        // Changed on disk since the draft started?
        let on_disk: Value = plan
            .previous
            .as_deref()
            .and_then(|b| serde_json::from_slice(b).ok())
            .unwrap_or(Value::Null);
        let base = call.input.get("base").cloned().unwrap_or(Value::Null);
        let overwrite = call.input.get("overwrite").and_then(Value::as_bool) == Some(true);
        if on_disk != base && !overwrite {
            return Err(RpcError::veltrix(
                "VALIDATION_CONFIG_DRIFT",
                "pipeline.json changed on disk since you started editing",
                json!({ "reason": "changed_on_disk" }),
            ));
        }
        let fail = |what: &str, e: std::io::Error| {
            RpcError::veltrix(
                "ENGINE_INTERNAL",
                format!("{what} couldn't be written: {e}"),
                json!({}),
            )
        };
        if plan.written.changed {
            crate::generate::write_in(&plan.path, rel, &plan.written.bytes)
                .map_err(|e| fail("pipeline.json", e))?;
        }
        let mut layout_written = false;
        if let Some(nodes) = call
            .input
            .get("layout")
            .and_then(|l| l.get("nodes"))
            .and_then(Value::as_object)
        {
            let mut sorted: Vec<(&String, &Value)> = nodes.iter().collect();
            sorted.sort_by(|a, b| a.0.cmp(b.0));
            let nodes: serde_json::Map<String, Value> = sorted
                .into_iter()
                .filter_map(|(k, v)| {
                    let (x, y) = (v["x"].as_f64()?, v["y"].as_f64()?);
                    // Whole pixels: positions needn't be finer, and diffs stay quiet.
                    Some((
                        k.clone(),
                        json!({ "x": x.round() as i64, "y": y.round() as i64 }),
                    ))
                })
                .collect();
            // `schema_version` first, as Config Spec §8.3 shows it; stages in ID order.
            let nodes_text = serde_json::to_string_pretty(&Value::Object(nodes))
                .map_err(|e| fail("the layout file", std::io::Error::other(e)))?;
            let bytes = format!(
                "{{\n  \"schema_version\": 1,\n  \"nodes\": {}\n}}\n",
                nodes_text.replace('\n', "\n  ")
            )
            .into_bytes();
            let layout = ".veltrix/ui/pipeline.layout.json";
            if std::fs::read(plan.path.join(layout)).ok().as_deref() != Some(bytes.as_slice()) {
                crate::generate::write_in(&plan.path, layout, &bytes)
                    .map_err(|e| fail("the layout file", e))?;
                layout_written = true;
            }
        }
        // The saved configuration is the approved one.
        let now = crate::catalogue::now();
        let changes =
            match crate::config::sensitive::gate(db, plan.project_id, &plan.status, now.clone())
                .await
                .map_err(db_error)?
            {
                crate::config::sensitive::Gate::Proceed => 0,
                crate::config::sensitive::Gate::Held(review) => {
                    crate::config::sensitive::approve(
                        db,
                        plan.project_id,
                        &review,
                        crate::ipc::secret::parse_uuid(&call.correlation_id),
                        now,
                    )
                    .await
                    .map_err(db_error)?;
                    review.changes.len()
                }
            };
        crate::config::drift::record(db, plan.project_id, &plan.status, crate::catalogue::now())
            .await
            .map_err(db_error)?;
        let mut event = AuditEvent::new(
            "pipeline.save",
            json!({ "config_hash": plan.status.hash, "changed": plan.written.changed,
                    "layout": layout_written, "sensitive_changes": changes, "overwrite": overwrite }),
        );
        event.subject_type = Some("project".into());
        event.subject_id = Some(plan.project_id);
        event.project_id = Some(plan.project_id);
        event.correlation_id = crate::ipc::secret::parse_uuid(&call.correlation_id);
        db.write(move |tx| audit::record(tx, &event))
            .await
            .map_err(db_error)?;
        let mut paths = Vec::new();
        if plan.written.changed {
            paths.push(rel);
        }
        if layout_written {
            paths.push(".veltrix/ui/pipeline.layout.json");
        }
        Ok(json!({
            "written": paths,
            "config_hash": plan.status.hash,
            "approved_changes": changes,
        }))
    }

    /// `pipeline.validate {pipeline}` (E21-03): the findings `pipeline` would have as the
    /// project's `pipeline.json`, checked with the folder's other files exactly as Save will
    /// check it (Config Spec §7, §8.4). Nothing is written or recorded.
    async fn pipeline_validate(&self, call: &Call) -> Result<Value, RpcError> {
        let draft = call.input.get("pipeline").cloned().unwrap_or(Value::Null);
        self.config_validate(call, crate::config::rules::PIPELINE, &draft)
            .await
    }

    /// The findings `draft` would have as the project's config file `rel`, checked with the
    /// folder's other files exactly as Save will check it. Nothing is written or recorded.
    async fn config_validate(
        &self,
        call: &Call,
        rel: &str,
        draft: &Value,
    ) -> Result<Value, RpcError> {
        let id = required_project(call)?;
        let db = self.database()?;
        let project = crate::projects::get_one(db, id)
            .await
            .map_err(db_error)?
            .ok_or_else(|| project_error(crate::settings::ProjectProblem::NotFound))?;
        let path = std::path::PathBuf::from(project["path"].as_str().unwrap_or_default());
        let mut folder = match crate::config::drift::read_folder(&path) {
            Ok(Some(f)) => f,
            Ok(None) => crate::config::drift::Folder {
                files: Default::default(),
                more: false,
            },
            Err(e) => {
                return Err(RpcError::veltrix(
                    "VALIDATION_CONFIG_INVALID",
                    format!("`.veltrix/` couldn't be read: {e}."),
                    json!({}),
                ));
            }
        };
        let bytes = serde_json::to_vec_pretty(draft).map_err(|e| {
            RpcError::invalid_params(
                "the draft must be JSON",
                &[("/input".into(), e.to_string())],
            )
        })?;
        folder.files.insert(rel.to_owned(), bytes);
        let branches = self.git_summary(&project).await.ok().map(|(_, _, b)| b);
        let status = self
            .check_folder(&project, &folder, branches.as_deref())
            .await?;
        let file = rel.trim_start_matches(".veltrix/");
        let findings: Vec<Value> = status.json()["findings"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|f| {
                f["file"]
                    .as_str()
                    .is_some_and(|p| p.trim_start_matches(".veltrix/") == file)
            })
            .cloned()
            .collect();
        let errors = findings.iter().filter(|f| f["severity"] == "error").count();
        Ok(json!({ "valid": errors == 0, "findings": findings }))
    }

    /// `environment.compare {a, b}` (E27-04; owner decisions 2026-12-29): two environments
    /// side by side: variables, secret names with whether each has a value, the settings that
    /// differ, and the secrets `b` is missing.
    async fn environment_compare(&self, call: &Call) -> Result<Value, RpcError> {
        let id = required_project(call)?;
        let db = self.database()?;
        let (_, path) = self.project_folder(id).await?;
        let pick = |k: &str| -> Result<String, RpcError> {
            call.input
                .get(k)
                .and_then(Value::as_str)
                .filter(|n| crate::environments::name_ok(n))
                .map(str::to_owned)
                .ok_or_else(|| invalid_params("a and b must be environment names"))
        };
        let (a, b) = (pick("a")?, pick("b")?);
        let read = |name: &str| -> Result<Value, RpcError> {
            std::fs::read(path.join(crate::config::rules::environment_file(name)))
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .filter(Value::is_object)
                .ok_or_else(|| {
                    invalid_params(&format!("there's no readable environment called {name}"))
                })
        };
        let (av, bv) = (read(&a)?, read(&b)?);
        let stored = |name: String| async move {
            crate::secrets::list(db, id, &crate::secrets::Scope::Environment(name))
                .await
                .map(|l| {
                    l.iter()
                        .filter_map(|s| s["name"].as_str().map(str::to_owned))
                        .collect::<std::collections::BTreeSet<String>>()
                })
                .map_err(db_error)
        };
        let (a_stored, b_stored) = (stored(a.clone()).await?, stored(b.clone()).await?);
        Ok(crate::environments::compare(
            (&a, &av),
            (&b, &bv),
            &a_stored,
            &b_stored,
        ))
    }

    /// The `name` input of an environment operation, checked as an identifier.
    fn environment_name(call: &Call) -> Result<String, RpcError> {
        call.input
            .get("name")
            .and_then(Value::as_str)
            .filter(|n| crate::environments::name_ok(n))
            .map(str::to_owned)
            .ok_or_else(|| invalid_params("name must be a lower-case environment name"))
    }

    /// The project folder of the call's project.
    async fn project_folder(&self, id: [u8; 16]) -> Result<(Value, std::path::PathBuf), RpcError> {
        let project = crate::projects::get_one(self.database()?, id)
            .await
            .map_err(db_error)?
            .ok_or_else(|| project_error(crate::settings::ProjectProblem::NotFound))?;
        let path = std::path::PathBuf::from(project["path"].as_str().unwrap_or_default());
        Ok((project, path))
    }

    /// `environment.list` (E27-01): the project's environment files, each with its kind,
    /// target, domains, how many errors it has, and the server its target means here.
    async fn environment_list(&self, call: &Call) -> Result<Value, RpcError> {
        let id = required_project(call)?;
        let db = self.database()?;
        let (project, path) = self.project_folder(id).await?;
        let branches = self.git_summary(&project).await.ok().map(|(_, _, b)| b);
        let findings: Vec<Value> = match self
            .check_config(id, &project, &path, branches.as_deref())
            .await?
        {
            Ok(status) => status.json()["findings"]
                .as_array()
                .cloned()
                .unwrap_or_default(),
            Err(shown) => shown["findings"].as_array().cloned().unwrap_or_default(),
        };
        let mut out = Vec::new();
        let files = crate::environments::read_all(&path);
        // Rows of environments whose file is gone are marked removed (E29-01).
        crate::deploy::mark_removed(db, id, files.iter().map(|(n, _)| n.clone()).collect()).await?;
        for (name, parsed) in files {
            let file = format!("environments/{name}.json");
            let errors = findings
                .iter()
                .filter(|f| {
                    f["severity"] == "error"
                        && f["file"]
                            .as_str()
                            .map(|p| p.trim_start_matches(".veltrix/"))
                            == Some(file.as_str())
                })
                .count();
            match parsed {
                Ok(env) => {
                    let target = env["target"].as_str().unwrap_or_default().to_owned();
                    let server = match crate::environments::binding(db, id, &target)
                        .await
                        .map_err(db_error)?
                    {
                        Some(b) => crate::environments::server_state(db, &b).await,
                        None => Value::Null,
                    };
                    let domains: Vec<Value> = env["domains"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|d| d["host"].as_str().map(|h| json!(h)))
                        .collect();
                    out.push(json!({
                        "name": name, "state": "present", "kind": env["kind"], "target": target,
                        "local": target == "local", "domains": domains, "errors": errors,
                        "server": server, "reason": null,
                    }));
                }
                Err(why) => out.push(json!({
                    "name": name, "state": "unreadable", "kind": null, "target": null,
                    "local": false, "domains": [], "errors": errors.max(1), "server": null,
                    "reason": why,
                })),
            }
        }
        Ok(json!({ "environments": out }))
    }

    /// `environment.get {name}` (E27-01): the file as it is on disk, its findings, the default
    /// policies for its kind, and the server its target means here.
    async fn environment_get(&self, call: &Call) -> Result<Value, RpcError> {
        let id = required_project(call)?;
        let db = self.database()?;
        let name = Self::environment_name(call)?;
        let (project, path) = self.project_folder(id).await?;
        let rel = crate::config::rules::environment_file(&name);
        let env = match std::fs::read(path.join(&rel)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(
                    json!({ "state": "missing", "environment": null, "findings": [],
                    "defaults": null, "server": null }),
                );
            }
            Err(e) => {
                return Ok(
                    json!({ "state": "unreadable", "environment": null, "findings": [
                    crate::config::Finding::error(&rel, "", "S:file", "config.unreadable",
                        format!("{name}.json couldn't be read: {}.", e.kind())).json()],
                    "defaults": null, "server": null }),
                );
            }
            Ok(b) => match serde_json::from_slice::<Value>(&b) {
                Ok(v) => v,
                Err(_) => {
                    return Ok(
                        json!({ "state": "unreadable", "environment": null, "findings": [
                        crate::config::Finding::error(&rel, "", "S:json", "config.not_json",
                            format!("{name}.json isn't valid JSON.")).json()],
                        "defaults": null, "server": null }),
                    );
                }
            },
        };
        let branches = self.git_summary(&project).await.ok().map(|(_, _, b)| b);
        let file = rel.trim_start_matches(".veltrix/").to_owned();
        let findings: Vec<Value> = match self
            .check_config(id, &project, &path, branches.as_deref())
            .await?
        {
            Ok(status) => status.json()["findings"]
                .as_array()
                .cloned()
                .unwrap_or_default(),
            Err(shown) => shown["findings"].as_array().cloned().unwrap_or_default(),
        }
        .into_iter()
        .filter(|f| {
            f["file"]
                .as_str()
                .map(|p| p.trim_start_matches(".veltrix/"))
                == Some(file.as_str())
        })
        .collect();
        let target = env["target"].as_str().unwrap_or_default().to_owned();
        let server = match crate::environments::binding(db, id, &target)
            .await
            .map_err(db_error)?
        {
            Some(b) => crate::environments::server_state(db, &b).await,
            None => Value::Null,
        };
        Ok(json!({
            "state": "present",
            "environment": env,
            "findings": findings,
            "defaults": crate::environments::defaults(env["kind"].as_str().unwrap_or("production")),
            "server": server,
        }))
    }

    /// `environment.validate {name, environment}` (E27-01): the draft's findings, as Save checks.
    async fn environment_validate(&self, call: &Call) -> Result<Value, RpcError> {
        let name = Self::environment_name(call)?;
        let draft = call
            .input
            .get("environment")
            .cloned()
            .unwrap_or(Value::Null);
        self.config_validate(call, &crate::config::rules::environment_file(&name), &draft)
            .await
    }

    async fn environment_save_plan(&self, call: &Call) -> Result<SavePlan, RpcError> {
        let name = Self::environment_name(call)?;
        let draft = call
            .input
            .get("environment")
            .cloned()
            .unwrap_or(Value::Null);
        self.config_save_plan(call, &crate::config::rules::environment_file(&name), draft)
            .await
    }

    /// Saving with sensitive changes is confirmed natively, as for the pipeline (E27-01).
    async fn environment_save_requirement(
        &self,
        call: &Call,
    ) -> Result<Option<Requirement>, RpcError> {
        let plan = match self.environment_save_plan(call).await {
            Ok(p) => p,
            Err(_) => return Ok(None),
        };
        let Some(review) = plan.review.filter(|r| r.needed()) else {
            return Ok(None);
        };
        Ok(Some(
            Requirement::new(crate::config::sensitive::dialog(&plan.name, &review))
                .bind("project_id", json!(call.meta.project_id))
                .bind("config_hash", json!(review.config_hash)),
        ))
    }

    /// `environment.save {name, environment, base, overwrite?}` (E27-01; owner decisions
    /// 2026-12-29): writes the draft as `.veltrix/environments/<name>.json` in canonical form,
    /// never an invalid one. `base` is the file the draft started from (null for a new one); if
    /// the file changed on disk since, it refuses unless `overwrite`. The saved configuration
    /// becomes the approved one: sensitive changes were confirmed natively.
    async fn environment_save(&self, call: &Call) -> Result<Value, RpcError> {
        let plan = self.environment_save_plan(call).await?;
        let db = self.database()?;
        let name = Self::environment_name(call)?;
        let rel = crate::config::rules::environment_file(&name);
        let on_disk: Value = plan
            .previous
            .as_deref()
            .and_then(|b| serde_json::from_slice(b).ok())
            .unwrap_or(Value::Null);
        let base = call.input.get("base").cloned().unwrap_or(Value::Null);
        let overwrite = call.input.get("overwrite").and_then(Value::as_bool) == Some(true);
        if on_disk != base && !overwrite {
            return Err(RpcError::veltrix(
                "VALIDATION_CONFIG_DRIFT",
                format!("{name}.json changed on disk since you started editing"),
                json!({ "reason": "changed_on_disk" }),
            ));
        }
        if plan.written.changed {
            crate::generate::write_in(&plan.path, &rel, &plan.written.bytes).map_err(|e| {
                RpcError::veltrix(
                    "ENGINE_INTERNAL",
                    format!("{name}.json couldn't be written: {e}"),
                    json!({}),
                )
            })?;
        }
        let now = crate::catalogue::now();
        let changes =
            match crate::config::sensitive::gate(db, plan.project_id, &plan.status, now.clone())
                .await
                .map_err(db_error)?
            {
                crate::config::sensitive::Gate::Proceed => 0,
                crate::config::sensitive::Gate::Held(review) => {
                    crate::config::sensitive::approve(
                        db,
                        plan.project_id,
                        &review,
                        crate::ipc::secret::parse_uuid(&call.correlation_id),
                        now,
                    )
                    .await
                    .map_err(db_error)?;
                    review.changes.len()
                }
            };
        crate::config::drift::record(db, plan.project_id, &plan.status, crate::catalogue::now())
            .await
            .map_err(db_error)?;
        let mut event = AuditEvent::new(
            "environment.save",
            json!({ "environment": name, "config_hash": plan.status.hash, "changed": plan.written.changed,
                    "created": plan.previous.is_none(), "sensitive_changes": changes, "overwrite": overwrite }),
        );
        event.subject_type = Some("project".into());
        event.subject_id = Some(plan.project_id);
        event.project_id = Some(plan.project_id);
        event.correlation_id = crate::ipc::secret::parse_uuid(&call.correlation_id);
        db.write(move |tx| audit::record(tx, &event))
            .await
            .map_err(db_error)?;
        Ok(json!({
            "written": if plan.written.changed { vec![rel] } else { Vec::new() },
            "config_hash": plan.status.hash,
            "approved_changes": changes,
        }))
    }

    /// The target and server an `environment.target.bind` call names, checked.
    async fn environment_bind_input(
        &self,
        call: &Call,
    ) -> Result<([u8; 16], String, Option<crate::hostkeys::Server>), RpcError> {
        let id = required_project(call)?;
        let db = self.database()?;
        project_row(db, id).await?;
        let target = call
            .input
            .get("target")
            .and_then(Value::as_str)
            .filter(|t| crate::environments::name_ok(t) && *t != "local")
            .ok_or_else(|| invalid_params("target must be a target name other than local"))?
            .to_owned();
        let server = match call.input.get("server_id").and_then(Value::as_str) {
            Some(s) => {
                let sid = crate::ipc::secret::parse_uuid(s)
                    .ok_or_else(|| invalid_params("server_id must be a UUID"))?;
                Some(crate::hostkeys::server(db, sid).await?)
            }
            None => None,
        };
        Ok((id, target, server))
    }

    /// Binding a target decides where deployments go, so it's confirmed natively (E27-03).
    async fn environment_bind_requirement(&self, call: &Call) -> Result<Requirement, RpcError> {
        let (id, target, server) = self.environment_bind_input(call).await?;
        let project = project_row(self.database()?, id).await?;
        let name = project["name"].as_str().unwrap_or("this project");
        let text = match &server {
            Some(s) => format!(
                "Deploy {name}'s target \"{target}\" to server {} ({}) on this computer?\n\nEvery environment of {name} with target \"{target}\" will deploy there.",
                s.label, s.host
            ),
            None => format!(
                "Remove the binding of {name}'s target \"{target}\" on this computer?\n\nIt will mean the server labelled \"{target}\", if there is one."
            ),
        };
        Ok(Requirement::new(text)
            .bind("project_id", json!(call.meta.project_id))
            .bind("target", json!(target))
            .bind(
                "server_id",
                call.input.get("server_id").cloned().unwrap_or(Value::Null),
            ))
    }

    /// `environment.target.bind {target, server_id?}` (E27-03; owner decisions 2026-12-29):
    /// binds a target name to a registered server for this project on this computer, or with
    /// no `server_id` removes the binding. Audited.
    async fn environment_bind(&self, call: &Call) -> Result<Value, RpcError> {
        let (id, target, server) = self.environment_bind_input(call).await?;
        let db = self.database()?;
        crate::environments::bind(
            db,
            id,
            &target,
            server.as_ref().map(|s| s.id),
            crate::catalogue::now(),
        )
        .await
        .map_err(db_error)?;
        let mut event = AuditEvent::new(
            "environment.target.bind",
            json!({ "target": target, "server": server.as_ref().map(|s| &s.label) }),
        );
        event.subject_type = Some("project".into());
        event.subject_id = Some(id);
        event.project_id = Some(id);
        event.correlation_id = crate::ipc::secret::parse_uuid(&call.correlation_id);
        db.write(move |tx| audit::record(tx, &event))
            .await
            .map_err(db_error)?;
        let server = match crate::environments::binding(db, id, &target)
            .await
            .map_err(db_error)?
        {
            Some(b) => crate::environments::server_state(db, &b).await,
            None => Value::Null,
        };
        Ok(json!({ "target": target, "server": server }))
    }

    /// The commits from `sha` back to (not including) `until`, newest first, at most `max`;
    /// best effort: empty when the repository can't be read or `sha` isn't in it.
    async fn commits_from(
        &self,
        project: &Value,
        sha: &str,
        until: Option<&str>,
        max: u32,
    ) -> Vec<Value> {
        use crate::git::cli::{Oid, Rev};
        let Ok(cli) = self.git_cli() else {
            return Vec::new();
        };
        let Ok(db) = self.database() else {
            return Vec::new();
        };
        let repository =
            std::path::PathBuf::from(project["repository"].as_str().unwrap_or_default());
        let Ok((repo, _)) = trust::open(&cli, db, &repository).await else {
            return Vec::new();
        };
        let Ok(oid) = Oid::new(sha) else {
            return Vec::new();
        };
        let token = crate::cancel::CancelToken::new();
        let Ok(log) = cli.log(&repo, &Rev::Commit(oid), None, max, &token).await else {
            return Vec::new();
        };
        log.into_iter()
            .take_while(|c| Some(c.oid.as_str()) != until)
            .map(|c| json!({ "sha": c.oid, "subject": c.subject, "author": c.author_name, "committed_at": c.author_date }))
            .collect()
    }

    /// `release.list` (E28-01; UX S-15): the project's releases, newest first, each with its
    /// commit's subject and where it's live (none until deployments, E29).
    async fn release_list(&self, call: &Call) -> Result<Value, RpcError> {
        let id = required_project(call)?;
        let db = self.database()?;
        let project = project_row(db, id).await?;
        let mut releases = crate::releases::list(db, id).await.map_err(db_error)?;
        for r in &mut releases {
            let sha = r["commit_sha"].as_str().unwrap_or_default().to_owned();
            let subject = self
                .commits_from(&project, &sha, None, 1)
                .await
                .first()
                .map(|c| c["subject"].clone())
                .unwrap_or(Value::Null);
            r["subject"] = subject;
            r["live"] = json!([]);
        }
        Ok(json!({ "releases": releases }))
    }

    /// `release.get {rid}` (E28-01; FR-10; owner decisions 2026-12-29): one release's record:
    /// what was recorded at build time, the dependency versions from its configuration
    /// snapshot, the run that built it with its test reports, and the previous build on the same
    /// branch with the commits between them. Deployments (environments, readiness, diff,
    /// migrations, backup, logs) come with E29.
    /// `release.transfer {rid, environment}` (E28-02): starts a job that sends the release's
    /// image to the server the environment's target means on this computer.
    async fn release_transfer(&self, call: &Call) -> Result<Value, RpcError> {
        let id = required_project(call)?;
        let db = self.database()?;
        let rid = call
            .input
            .get("rid")
            .and_then(Value::as_str)
            .filter(|r| crate::releases::rid_ok(r))
            .ok_or_else(|| {
                invalid_params("rid must be a release ID like 20261229-101500-3f2a91c0")
            })?
            .to_owned();
        let environment = call
            .input
            .get("environment")
            .and_then(Value::as_str)
            .filter(|n| crate::environments::name_ok(n))
            .ok_or_else(|| invalid_params("environment must be a lower-case environment name"))?
            .to_owned();
        let (project, path) = self.project_folder(id).await?;
        let r2 = rid.clone();
        let release: Option<Vec<u8>> = db
            .read(move |c| {
                use rusqlite::OptionalExtension;
                c.query_row(
                    "SELECT id FROM releases WHERE project_id = ?1 AND rid = ?2",
                    rusqlite::params![id.as_slice(), r2],
                    |r| r.get(0),
                )
                .optional()
            })
            .await
            .map_err(db_error)?;
        let release: [u8; 16] = release.and_then(|r| r.try_into().ok()).ok_or_else(|| {
            RpcError::veltrix(
                "RELEASE_NOT_FOUND",
                format!("there's no release {rid} in this project"),
                json!({ "rid": rid }),
            )
        })?;
        let rel = crate::config::rules::environment_file(&environment);
        let env: Value = std::fs::read(path.join(&rel))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .ok_or_else(|| {
                RpcError::veltrix(
                    "VALIDATION_CONFIG_INVALID",
                    format!("{rel} is missing or isn't valid JSON"),
                    json!({ "environment": environment }),
                )
            })?;
        if env["deploy"]["method"].as_str().unwrap_or("compose") != "compose" {
            return Err(RpcError::veltrix(
                "TRANSFER_UNSUPPORTED",
                format!(
                    "{environment} deploys with {}, which sends an archive; only images can be sent yet",
                    env["deploy"]["method"]
                ),
                json!({ "environment": environment }),
            ));
        }
        let target = env["target"].as_str().unwrap_or_default().to_owned();
        let binding = crate::environments::binding(db, id, &target)
            .await
            .map_err(db_error)?
            .ok_or_else(|| {
                RpcError::veltrix(
                    "ENVIRONMENT_TARGET_UNBOUND",
                    format!(
                        "{environment}'s target {target:?} isn't a server on this computer: add one with that label, or choose one in the environment's Server tab"
                    ),
                    json!({ "environment": environment, "target": target }),
                )
            })?;
        let slug = project["slug"].as_str().unwrap_or_default();
        let app_root = env["deploy"]["app_root"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("/srv/veltrix/{slug}/{environment}"));
        let target = crate::transfer::Target {
            release,
            server: binding.server_id,
            environment,
            app_root,
        };
        crate::transfer::check(db, &target).await?;
        let job = Self::operation_id(
            call,
            crate::ipc::secret::uuid_v7_bytes()
                .map_err(|e| RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({})))?,
        );
        let mut s = crate::transfer::submission(&target, job);
        s.correlation_id = job;
        s.project_id = Some(id);
        let (job_id, state) = self.jobs()?.submit(s).await?;
        Ok(json!({
            "job_id": job_id, "state": state, "stream": format!("job/{job_id}"),
            "server": binding.json(), "app_root": target.app_root,
        }))
    }

    fn deployment_of(call: &Call) -> Result<[u8; 16], RpcError> {
        call.input
            .get("deployment_id")
            .and_then(Value::as_str)
            .and_then(crate::ipc::secret::parse_uuid)
            .ok_or_else(|| invalid_params("deployment_id must be a UUID"))
    }

    /// `deployment.start {rid, environment}` (E29-01): a deployment job for the release to the
    /// environment, through pre-flight, approval, the lock and the method's steps.
    async fn deployment_start(&self, call: &Call) -> Result<Value, RpcError> {
        let id = required_project(call)?;
        let db = self.database()?;
        let rid = call
            .input
            .get("rid")
            .and_then(Value::as_str)
            .filter(|r| crate::releases::rid_ok(r))
            .ok_or_else(|| {
                invalid_params("rid must be a release ID like 20261229-101500-3f2a91c0")
            })?
            .to_owned();
        let environment = call
            .input
            .get("environment")
            .and_then(Value::as_str)
            .filter(|n| crate::environments::name_ok(n))
            .ok_or_else(|| invalid_params("environment must be a lower-case environment name"))?
            .to_owned();
        let (project, path) = self.project_folder(id).await?;
        let r2 = rid.clone();
        let release: Option<(Vec<u8>, String, String)> = db
            .read(move |c| {
                use rusqlite::OptionalExtension;
                c.query_row(
                    "SELECT id, digest, platform FROM releases WHERE project_id = ?1 AND rid = ?2",
                    rusqlite::params![id.as_slice(), r2],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
            })
            .await
            .map_err(db_error)?;
        let (release, digest, platform) = release
            .and_then(|(r, d, p)| <[u8; 16]>::try_from(r).ok().map(|r| (r, d, p)))
            .ok_or_else(|| {
                RpcError::veltrix(
                    "RELEASE_NOT_FOUND",
                    format!("there's no release {rid} in this project"),
                    json!({ "rid": rid }),
                )
            })?;
        let rel = crate::config::rules::environment_file(&environment);
        let bytes = std::fs::read(path.join(&rel)).map_err(|_| {
            RpcError::veltrix(
                "VALIDATION_CONFIG_INVALID",
                format!("{rel} is missing"),
                json!({ "environment": environment }),
            )
        })?;
        let env: Value = serde_json::from_slice(&bytes).map_err(|_| {
            RpcError::veltrix(
                "VALIDATION_CONFIG_INVALID",
                format!("{rel} isn't valid JSON"),
                json!({ "environment": environment }),
            )
        })?;
        let env_kind = env["kind"].as_str().unwrap_or("production").to_owned();
        let method = env["deploy"]["method"]
            .as_str()
            .unwrap_or("compose")
            .to_owned();
        if crate::deploy::steps_for(&method).is_none() {
            return Err(RpcError::veltrix(
                "DEPLOY_METHOD_NOT_READY",
                format!(
                    "VELTRIX can't deploy with {method} yet: the deployment steps come in a later version"
                ),
                json!({ "method": method, "environment": environment }),
            ));
        }
        let target = env["target"].as_str().unwrap_or_default().to_owned();
        let server = if target == "local" {
            None
        } else {
            Some(
                crate::environments::binding(db, id, &target)
                    .await
                    .map_err(db_error)?
                    .ok_or_else(|| {
                        RpcError::veltrix(
                            "ENVIRONMENT_TARGET_UNBOUND",
                            format!(
                                "{environment}'s target {target:?} isn't a server on this computer"
                            ),
                            json!({ "environment": environment, "target": target }),
                        )
                    })?
                    .server_id,
            )
        };
        let slug = project["slug"].as_str().unwrap_or_default().to_owned();
        let app_root = env["deploy"]["app_root"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("/srv/veltrix/{slug}/{environment}"));
        let environment_id =
            crate::deploy::environment_row(db, id, &environment, &env_kind).await?;
        let job = Self::operation_id(
            call,
            crate::ipc::secret::uuid_v7_bytes()
                .map_err(|e| RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({})))?,
        );
        let d = crate::deploy::Deployment {
            id: job,
            project: id,
            slug,
            environment,
            environment_id,
            env_kind,
            server,
            release,
            rid,
            digest,
            platform,
            method,
            app_root,
        };
        let s = crate::deploy::submission(&d, &String::from_utf8_lossy(&bytes));
        let (job_id, state) = self.jobs()?.submit(s).await?;
        Ok(json!({
            "deployment_id": job_id, "job_id": job_id, "state": state,
            "stream": format!("job/{job_id}"),
        }))
    }

    async fn release_get(&self, call: &Call) -> Result<Value, RpcError> {
        let id = required_project(call)?;
        let db = self.database()?;
        let project = project_row(db, id).await?;
        let rid = call
            .input
            .get("rid")
            .and_then(Value::as_str)
            .filter(|r| crate::releases::rid_ok(r))
            .ok_or_else(|| {
                invalid_params("rid must be a release ID like 20261229-101500-3f2a91c0")
            })?;
        let Some(mut release) = crate::releases::one(db, id, rid).await.map_err(db_error)? else {
            return Err(RpcError::veltrix(
                "RELEASE_NOT_FOUND",
                format!("there's no release {rid} in this project"),
                json!({ "rid": rid }),
            ));
        };
        let sha = release["commit_sha"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let previous = crate::releases::previous(db, id, &release)
            .await
            .map_err(db_error)?;
        let until = previous
            .as_ref()
            .and_then(|p| p["commit_sha"].as_str())
            .map(str::to_owned);
        let commits = self
            .commits_from(&project, &sha, until.as_deref(), 50)
            .await;
        release["subject"] = commits
            .first()
            .map(|c| c["subject"].clone())
            .unwrap_or(Value::Null);
        release["previous"] = previous.unwrap_or(Value::Null);
        release["commits_since_previous"] = if until.is_some() {
            json!(commits)
        } else {
            json!([])
        };
        release["dependencies"] = json!(
            crate::releases::dependencies(db, release["config_hash"].as_str().unwrap_or_default())
                .await
                .map_err(db_error)?
        );
        let run = crate::ipc::secret::parse_uuid(release["run_id"].as_str().unwrap_or_default())
            .unwrap_or([0; 16]);
        release["tests"] = json!(crate::pipeline::run::detail::reports(db, run).await?);
        release["live"] = json!([]);
        release["deployments"] = json!([]);
        Ok(json!({ "release": release }))
    }

    /// `release.sbom.export {rid, path}` (E28-01; owner decision 2026-12-29): copies the
    /// release's SBOM (CycloneDX JSON) from the artefact store to a new file at `path`, which
    /// the desktop core got from the system Save dialog. Never overwrites. Audited.
    async fn release_sbom_export(&self, call: &Call) -> Result<Value, RpcError> {
        let id = required_project(call)?;
        let db = self.database()?;
        project_row(db, id).await?;
        let rid = call
            .input
            .get("rid")
            .and_then(Value::as_str)
            .filter(|r| crate::releases::rid_ok(r))
            .ok_or_else(|| invalid_params("rid must be a release ID"))?
            .to_owned();
        let path = match call.input.get("path").and_then(Value::as_str) {
            Some(p) if std::path::Path::new(p).is_absolute() => std::path::PathBuf::from(p),
            _ => return Err(invalid_params("path must be an absolute path")),
        };
        let source = crate::releases::sbom_path(db, id, &rid)
            .await
            .map_err(db_error)?
            .ok_or_else(|| {
                RpcError::veltrix(
                    "RELEASE_SBOM_UNAVAILABLE",
                    format!("release {rid} has no SBOM in the local store"),
                    json!({ "rid": rid }),
                )
            })?;
        let target = path.clone();
        let bytes = tokio::task::spawn_blocking(move || -> Result<u64, String> {
            use std::io::Write;
            let data = std::fs::read(&source).map_err(|e| e.to_string())?;
            let mut file = new_private_file(&target).map_err(|e| e.to_string())?;
            file.write_all(&data).map_err(|e| e.to_string())?;
            file.sync_all().map_err(|e| e.to_string())?;
            Ok(data.len() as u64)
        })
        .await
        .map_err(|e| RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({})))?
        .map_err(|e| {
            RpcError::veltrix(
                "ENGINE_INTERNAL",
                format!("the SBOM couldn't be exported: {e}"),
                json!({}),
            )
        })?;
        let mut event =
            AuditEvent::new("release.sbom.export", json!({ "rid": rid, "bytes": bytes }));
        event.subject_type = Some("project".into());
        event.subject_id = Some(id);
        event.project_id = Some(id);
        event.correlation_id = crate::ipc::secret::parse_uuid(&call.correlation_id);
        db.write(move |tx| audit::record(tx, &event))
            .await
            .map_err(db_error)?;
        Ok(json!({ "path": path.to_string_lossy(), "bytes": bytes }))
    }

    /// `pipeline.gate.list` (E20-06): the project's gates waiting for a decision.
    async fn pipeline_gate_list(&self, call: &Call) -> Result<Value, RpcError> {
        let project = required_project(call)?;
        project_row(self.database()?, project).await?;
        crate::pipeline::run::gate::list(self.pipelines()?, project).await
    }

    /// What approving a gate asks the user to confirm in the native dialog.
    async fn gate_approve_requirement(&self, call: &Call) -> Result<Requirement, RpcError> {
        let project = required_project(call)?;
        crate::pipeline::run::gate::approve_requirement(self.pipelines()?, project, &call.input)
            .await
    }

    /// `pipeline.gate.approve {run_id, stage_id}` (E20-06; high-risk, confirmed natively).
    async fn pipeline_gate_approve(&self, call: &Call) -> Result<Value, RpcError> {
        let project = required_project(call)?;
        let device_auth = crate::settings::device_auth(self.database()?).await.ok();
        crate::pipeline::run::gate::approve(
            self.pipelines()?,
            project,
            &call.input,
            device_auth,
            crate::ipc::secret::parse_uuid(&call.correlation_id),
        )
        .await
    }

    /// `pipeline.gate.reject {run_id, stage_id}` (E20-06).
    async fn pipeline_gate_reject(&self, call: &Call) -> Result<Value, RpcError> {
        let project = required_project(call)?;
        crate::pipeline::run::gate::reject(
            self.pipelines()?,
            project,
            &call.input,
            crate::ipc::secret::parse_uuid(&call.correlation_id),
        )
        .await
    }

    /// The pipeline as run `run_row` had it: the stored snapshot for its configuration hash,
    /// else `pipeline.json` at its commit from Git; null when neither can be read.
    async fn run_pipeline(&self, project_row: &Value, run_row: &Value) -> Result<Value, RpcError> {
        let db = self.database()?;
        let hash = run_row["config_hash"].as_str().unwrap_or("").to_owned();
        let mut pipeline = crate::config::drift::snapshot(db, &hash)
            .await
            .map_err(db_error)?
            .and_then(|files| files.get(crate::config::rules::PIPELINE).cloned());
        if pipeline.is_none()
            && let Ok(cli) = self.git_cli()
        {
            let repository =
                std::path::PathBuf::from(project_row["repository"].as_str().unwrap_or_default());
            if let Ok((repo, _)) = trust::open(&cli, db, &repository).await
                && let Ok(commit) =
                    crate::git::cli::Oid::new(run_row["commit"].as_str().unwrap_or(""))
            {
                let root = project_row["root"].as_str().unwrap_or(".");
                let rel = if root == "." {
                    crate::config::rules::PIPELINE.to_owned()
                } else {
                    format!("{root}/{}", crate::config::rules::PIPELINE)
                };
                if let Ok(path) = crate::git::cli::RepoPath::new(&rel) {
                    pipeline = cli
                        .file_at(&repo, &commit, &path, &crate::cancel::CancelToken::new())
                        .await
                        .and_then(|b| serde_json::from_slice(&b).ok());
                }
            }
        }
        Ok(pipeline.unwrap_or(Value::Null))
    }

    /// `pipeline.run.rerun {run_id, only_failed?}` (E22-05; owner decisions 2026-12-22): a new
    /// run of the same commit and configuration, trigger `rerun`. With `only_failed`, only the
    /// failed stages, those after them and what feeds them run (`pipeline::run::rerun`); the
    /// others count as passed.
    async fn pipeline_run_rerun(&self, call: &Call) -> Result<Value, RpcError> {
        use crate::pipeline::run::{Rerun, detail, rerun, start_with};
        let project = required_project(call)?;
        let db = self.database()?;
        let row = project_row(db, project).await?;
        let pipelines = self.pipelines()?;
        let run = call
            .input
            .get("run_id")
            .and_then(Value::as_str)
            .and_then(crate::ipc::secret::parse_uuid)
            .ok_or_else(|| invalid_params("run_id must be a UUID"))?;
        let not_found = || {
            RpcError::veltrix(
                "PIPELINE_RUN_NOT_FOUND",
                "that run doesn't exist in this project",
                json!({}),
            )
        };
        let run_row = detail::run_row(db, project, run)
            .await?
            .ok_or_else(not_found)?;
        if [
            "queued",
            "preparing",
            "running",
            "waiting_approval",
            "cancelling",
        ]
        .contains(&run_row["state"].as_str().unwrap_or(""))
        {
            return Err(RpcError::veltrix(
                "PIPELINE_RUN_ACTIVE",
                "that run hasn't finished; cancel it first or wait",
                json!({ "state": run_row["state"] }),
            ));
        }
        let only_failed = call.input.get("only_failed").and_then(Value::as_bool) == Some(true);
        let stages = if only_failed {
            let pipeline = self.run_pipeline(&row, &run_row).await?;
            let verdict = detail::stages(db, &run_row, &pipeline).await?;
            let picked = rerun::stages(&pipeline, &verdict);
            if picked.is_empty() {
                return Err(RpcError::veltrix(
                    "PIPELINE_RERUN_NOTHING_FAILED",
                    "no stage of that run failed, so there's nothing to run again",
                    json!({}),
                ));
            }
            Some(picked)
        } else {
            None
        };
        // The conditions are decided by what started the first run, not by "rerun".
        let plan_trigger: String = db
            .read(move |c| {
                c.query_row(
                    "SELECT input FROM jobs WHERE id = ?1",
                    [run.as_slice()],
                    |r| r.get::<_, String>(0),
                )
            })
            .await
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v["trigger"].as_str().map(str::to_owned))
            .unwrap_or_else(|| "manual".into());
        let op = call
            .meta
            .operation_id
            .as_deref()
            .and_then(crate::ipc::secret::parse_uuid);
        let commit = run_row["commit"].as_str().unwrap_or("").to_owned();
        let mut r = start_with(
            pipelines,
            project,
            Some(&commit),
            op,
            Rerun {
                of: Some((run, run_row["number"].as_i64().unwrap_or(0))),
                plan_trigger: Some(plan_trigger),
                branch: run_row["branch"].as_str().map(str::to_owned),
                stages: stages.clone(),
                detail: None,
            },
        )
        .await?;
        r["stages"] = json!(stages);
        Ok(r)
    }

    /// `pipeline.run.get {run_id | number}` (E22-02): one run of the project in detail, with
    /// the pipeline as it was and every stage's state.
    async fn pipeline_run_get(&self, call: &Call) -> Result<Value, RpcError> {
        use crate::pipeline::run::detail;
        let project = required_project(call)?;
        let db = self.database()?;
        let row = project_row(db, project).await?;
        let run = match (
            call.input
                .get("run_id")
                .and_then(Value::as_str)
                .and_then(crate::ipc::secret::parse_uuid),
            call.input.get("number").and_then(Value::as_i64),
        ) {
            (Some(id), _) => Some(id),
            (None, Some(n)) => db
                .read(move |c| {
                    use rusqlite::OptionalExtension;
                    c.query_row(
                        "SELECT id FROM pipeline_runs WHERE project_id = ?1 AND number = ?2",
                        rusqlite::params![project.as_slice(), n],
                        |r| r.get::<_, Vec<u8>>(0),
                    )
                    .optional()
                })
                .await
                .map_err(db_error)?
                .and_then(|v| <[u8; 16]>::try_from(v).ok()),
            _ => return Err(invalid_params("give run_id or number")),
        };
        let not_found = || {
            RpcError::veltrix(
                "PIPELINE_RUN_NOT_FOUND",
                "that run doesn't exist in this project",
                json!({}),
            )
        };
        let run = run.ok_or_else(not_found)?;
        let mut run_row = detail::run_row(db, project, run)
            .await?
            .ok_or_else(not_found)?;
        let pipeline = self.run_pipeline(&row, &run_row).await?;
        let stages = detail::stages(db, &run_row, &pipeline).await?;
        // Its test reports, and the previous finished run's on the same branch (E22-04).
        let this_reports = detail::reports(db, run).await?;
        let previous = match detail::previous(
            db,
            project,
            run_row["number"].as_i64().unwrap_or(0),
            run_row["branch"].as_str().map(str::to_owned),
        )
        .await?
        {
            Some(mut p) => {
                let id = crate::ipc::secret::parse_uuid(p["run_id"].as_str().unwrap_or(""))
                    .unwrap_or([0; 16]);
                p["reports"] = json!(detail::reports(db, id).await?);
                p
            }
            None => Value::Null,
        };
        // The run's own outcome, without the stage list repeated.
        let message = run_row["error"]["message"].clone();
        if let Some(o) = run_row.as_object_mut() {
            o.remove("result");
            o.remove("error");
            o.insert("message".into(), message);
        }
        Ok(json!({
            "run": run_row,
            "pipeline": pipeline,
            "stages": stages,
            "tests": { "reports": this_reports, "previous": previous },
        }))
    }

    /// `pipeline.run.list {states?, branch?, trigger?, before?, limit?}` (E22-01): the
    /// project's runs, newest first.
    async fn pipeline_run_list(&self, call: &Call) -> Result<Value, RpcError> {
        let project = required_project(call)?;
        let db = self.database()?;
        project_row(db, project).await?;
        let text = |k: &str| {
            call.input
                .get(k)
                .and_then(Value::as_str)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        };
        let states = call
            .input
            .get("states")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        crate::pipeline::run::list(
            db,
            project,
            states,
            text("branch"),
            text("trigger"),
            call.input.get("before").and_then(Value::as_i64),
            call.input
                .get("limit")
                .and_then(Value::as_i64)
                .unwrap_or(50),
        )
        .await
    }

    async fn pipeline_run_start(&self, call: &Call) -> Result<Value, RpcError> {
        let project = required_project(call)?;
        project_row(self.database()?, project).await?;
        let pipelines = self.pipelines.as_ref().ok_or_else(|| {
            RpcError::veltrix(
                "ENGINE_INTERNAL",
                "pipeline runs aren't available",
                json!({}),
            )
        })?;
        let op = call
            .meta
            .operation_id
            .as_deref()
            .and_then(crate::ipc::secret::parse_uuid);
        crate::pipeline::run::start(
            pipelines,
            project,
            call.input.get("ref").and_then(Value::as_str),
            op,
        )
        .await
    }

    /// `pipeline.plan {ref?, trigger?}` (Engine Spec §6.4–6.5; E20-01): what a run would do.
    async fn pipeline_plan(&self, call: &Call) -> Result<Value, RpcError> {
        let project = required_project(call)?;
        let db = self.database()?;
        project_row(db, project).await?;
        let git = self
            .git
            .clone()
            .unwrap_or_else(|| Arc::new(GitState::new()));
        let reference = call.input.get("ref").and_then(Value::as_str);
        let trigger = call
            .input
            .get("trigger")
            .and_then(Value::as_str)
            .unwrap_or("manual");
        crate::pipeline::preview(db, &git, project, reference, trigger).await
    }

    /// `dependencies.get {check?}` (UX S-16; E19-05): the project's versions, choices and
    /// update proposals.
    async fn dependencies_get(&self, call: &Call) -> Result<Value, RpcError> {
        let project = required_project(call)?;
        let db = self.database()?;
        let row = project_row(db, project).await?;
        let dir = std::path::PathBuf::from(row["path"].as_str().unwrap_or_default());
        let check = call.input.get("check") == Some(&Value::Bool(true));
        crate::compat::deps::get(db, &dir, check).await
    }

    /// `dependencies.set {runtimes?, services?, update_policy?, catalogue_version?}` (E19-05):
    /// writes `.veltrix/dependencies.json`; committing is `git.commit`'s.
    async fn dependencies_set(&self, call: &Call) -> Result<Value, RpcError> {
        let project = required_project(call)?;
        let db = self.database()?;
        let row = project_row(db, project).await?;
        let dir = std::path::PathBuf::from(row["path"].as_str().unwrap_or_default());
        let changes = crate::compat::deps::Changes::from_input(&call.input);
        crate::compat::deps::set(db, &dir, &changes).await
    }

    /// `compat.check` (Catalogue Spec §12; E19-04): Level 1 on the project folder, stored.
    async fn compat_check(&self, call: &Call) -> Result<Value, RpcError> {
        let project = required_project(call)?;
        let db = self.database()?;
        project_row(db, project).await?;
        let git = self
            .git
            .clone()
            .unwrap_or_else(|| Arc::new(GitState::new()));
        let report = crate::compat::service::check(db, &git, project).await?;
        Ok(json!({ "report": report }))
    }

    /// `compat.test {commit?, targets?, force?}` (Catalogue Spec §13; E19-04): the Level 2 job.
    async fn compat_test(&self, call: &Call) -> Result<Value, RpcError> {
        let project = required_project(call)?;
        project_row(self.database()?, project).await?;
        let input = call.input.clone();
        let mut submission = crate::compat::service::submission(project, input)?;
        if let Some(id) = call
            .meta
            .operation_id
            .as_deref()
            .and_then(crate::ipc::secret::parse_uuid)
        {
            submission.id = id;
            submission.correlation_id = id;
        }
        let (job_id, state) = self.jobs()?.submit(submission).await?;
        Ok(json!({ "job_id": job_id, "state": state, "stream": format!("job/{job_id}") }))
    }

    /// `compat.report.get {report_id?, level?}` (Catalogue Spec §15; E19-04).
    async fn compat_report_get(&self, call: &Call) -> Result<Value, RpcError> {
        let project = required_project(call)?;
        let db = self.database()?;
        let found = match call.input.get("report_id").and_then(Value::as_str) {
            Some(r) => {
                let id = crate::ipc::secret::parse_uuid(r)
                    .ok_or_else(|| invalid_params("report_id must be a UUID"))?;
                crate::compat::store::get(db, project, id).await
            }
            None => {
                let level = call.input.get("level").and_then(Value::as_u64).unwrap_or(1);
                crate::compat::store::latest(db, project, u8::try_from(level).unwrap_or(1)).await
            }
        }
        .map_err(db_error)?;
        let stored = found.ok_or_else(|| {
            RpcError::veltrix(
                "COMPAT_REPORT_NOT_FOUND",
                "there's no such compatibility report for this project",
                json!({}),
            )
        })?;
        Ok(json!({ "report": stored.json() }))
    }

    /// `compat.report.list {level?, limit?}` (E19-04): the newest reports, without checks.
    async fn compat_report_list(&self, call: &Call) -> Result<Value, RpcError> {
        let project = required_project(call)?;
        let level = call
            .input
            .get("level")
            .and_then(Value::as_u64)
            .and_then(|l| u8::try_from(l).ok());
        let limit = call
            .input
            .get("limit")
            .and_then(Value::as_u64)
            .map_or(20, |l| {
                u32::try_from(l).unwrap_or(crate::compat::store::LIST_MAX)
            });
        let reports = crate::compat::store::list(self.database()?, project, level, limit)
            .await
            .map_err(db_error)?;
        Ok(
            json!({ "reports": reports.iter().map(crate::compat::store::Stored::summary_json).collect::<Vec<_>>() }),
        )
    }

    fn git_cli(&self) -> Result<GitCli, RpcError> {
        match &self.git {
            Some(g) => g.cli(),
            None => GitState::new().cli(),
        }
    }

    /// Scans the repository named by `input.path`.
    async fn repository_scan(&self, call: &Call) -> Result<trust::Scan, RpcError> {
        let path = call
            .input
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or_default();
        Ok(trust::scan(&self.git_cli()?, std::path::Path::new(path)).await?)
    }

    /// A scan whose hash is still the `config_hash` the user decided on.
    async fn repository_scan_at_hash(&self, call: &Call) -> Result<trust::Scan, RpcError> {
        let scan = self.repository_scan(call).await?;
        let expected = call.input.get("config_hash").and_then(Value::as_str);
        if scan.hash().as_deref() != expected {
            return Err(RpcError::veltrix(
                "GIT_CONFIG_CHANGED",
                "the repository's Git configuration changed since it was inspected",
                json!({ "config_hash": scan.hash() }),
            ));
        }
        Ok(scan)
    }

    /// Trusting needs the native dialog, listing what will be allowed to run, bound to the
    /// hash; declining doesn't.
    async fn repository_trust_requirement(
        &self,
        call: &Call,
    ) -> Result<Option<Requirement>, RpcError> {
        if call.input.get("decision").and_then(Value::as_str) != Some("trust") {
            return Ok(None);
        }
        let scan = self.repository_scan_at_hash(call).await?;
        Ok(Some(
            Requirement::new(scan.summary())
                .bind("repository", Value::String(scan.path_text()))
                .bind("config_hash", json!(scan.hash())),
        ))
    }

    /// `repository.inspect {path}` (§10.1, E07-04).
    async fn repository_inspect(&self, call: &Call) -> Result<Value, RpcError> {
        let scan = self.repository_scan(call).await?;
        let stored = trust::stored(self.database()?, &scan.path_text())
            .await
            .map_err(db_error)?;
        Ok(trust::inspect_json(
            &scan,
            trust::decide(&scan, stored.as_ref()),
        ))
    }

    /// `repository.trust {path, config_hash, decision}` (§10.1, E07-04).
    async fn repository_trust(&self, call: &Call) -> Result<Value, RpcError> {
        let scan = self.repository_scan_at_hash(call).await?;
        let trusted = call.input.get("decision").and_then(Value::as_str) == Some("trust");
        let corr = crate::ipc::secret::parse_uuid(&call.correlation_id);
        trust::record(self.database()?, &scan, trusted, corr)
            .await
            .map_err(db_error)?;
        Ok(json!({
            "repository": scan.path_text(),
            "trust": if trusted { "trusted" } else { "declined" },
        }))
    }

    async fn dispatch(&self, session: &Session, call: &Call) -> Result<Value, RpcError> {
        match call.method() {
            "engine.status" => Ok(self.status(session)),
            "engine.shutdown" => self.shutdown(call),
            "engine.debug_logging" => self.debug_logging(call),
            "audit.list" => self.audit_list(call).await,
            "audit.verify" => self.audit_verify(call).await,
            "audit.export" => self.audit_export(call).await,
            "events.subscribe" => self.events_subscribe(session, call),
            "events.unsubscribe" => self.events_unsubscribe(session, call),
            "job.get" => self.job_get(call).await,
            "job.list" => self.job_list(call).await,
            "job.cancel" => self.job_cancel(call).await,
            "job.resume" => self.job_resume(call).await,
            "logs.read" => self.logs_read(call).await,
            "logs.export" => self.logs_export(call).await,
            "repository.inspect" => self.repository_inspect(call).await,
            "runtime.detect" => self.runtime_refresh().await,
            "runtime.select" => self.runtime_select(call).await,
            "runtime.check" => self.runtime_check(call).await,
            "runtime.guide" => self.runtime_guide().await,
            "settings.get" => self.settings_get(call).await,
            "settings.project.set" => self.settings_project_set(call).await,
            "catalogue.get" => self.catalogue_get().await,
            "project.list" => self.project_list(call).await,
            "project.get" => self.project_get(call).await,
            "project.rename" | "project.move" | "project.archive" | "project.restore" => {
                self.project_change(call).await
            }
            "project.add" => self.project_add(call).await,
            "project.delete" => self.project_delete(call).await,
            "discovery.run" => self.discovery_run(call).await,
            "discovery.change.dismiss" => self.discovery_change_dismiss(call).await,
            "discovery.answers.save" => self.discovery_answers_save(call).await,
            "generate.preview" => self.generate_preview(call).await,
            "generate.apply" => self.generate_apply(call).await,
            "git.commit" => self.git_commit(call).await,
            "project.caches.clear" => self.project_caches_clear(call).await,
            "compat.check" => self.compat_check(call).await,
            "compat.test" => self.compat_test(call).await,
            "compat.report.get" => self.compat_report_get(call).await,
            "compat.report.list" => self.compat_report_list(call).await,
            "dependencies.get" => self.dependencies_get(call).await,
            "pipeline.plan" => self.pipeline_plan(call).await,
            "pipeline.run.start" => self.pipeline_run_start(call).await,
            "pipeline.run.list" => self.pipeline_run_list(call).await,
            "pipeline.run.get" => self.pipeline_run_get(call).await,
            "pipeline.run.rerun" => self.pipeline_run_rerun(call).await,
            "pipeline.gate.list" => self.pipeline_gate_list(call).await,
            "pipeline.get" => self.pipeline_get(call).await,
            "environment.list" => self.environment_list(call).await,
            "environment.get" => self.environment_get(call).await,
            "environment.compare" => self.environment_compare(call).await,
            "release.list" => self.release_list(call).await,
            "release.get" => self.release_get(call).await,
            "release.sbom.export" => self.release_sbom_export(call).await,
            "release.transfer" => self.release_transfer(call).await,
            "deployment.start" => self.deployment_start(call).await,
            "deployment.get" => {
                let project = required_project(call)?;
                crate::deploy::get(self.database()?, project, Self::deployment_of(call)?).await
            }
            "deployment.list" => {
                let project = required_project(call)?;
                let env = call
                    .input
                    .get("environment")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                crate::deploy::list(self.database()?, project, env).await
            }
            "deployment.cancel" => {
                let project = required_project(call)?;
                let id = Self::deployment_of(call)?;
                crate::deploy::get(self.database()?, project, id).await?;
                let corr = crate::ipc::secret::parse_uuid(&call.correlation_id).unwrap_or(id);
                let state = self.jobs()?.cancel(id, corr).await?;
                Ok(json!({ "state": state }))
            }
            "deployment.approve" | "deployment.reject" => {
                let project = required_project(call)?;
                // An unknown deployment is refused before anything else.
                crate::deploy::get(self.database()?, project, Self::deployment_of(call)?).await?;
                let approve = call.operation.method == "deployment.approve";
                let device_auth = if approve {
                    crate::settings::device_auth(self.database()?).await.ok()
                } else {
                    None
                };
                crate::deploy::decide(
                    self.pipelines()?.machines(),
                    self.database()?,
                    project,
                    Self::deployment_of(call)?,
                    approve,
                    device_auth,
                    crate::ipc::secret::parse_uuid(&call.correlation_id),
                )
                .await
            }
            "deployment.lock.takeover" => {
                let project = required_project(call)?;
                crate::deploy::serverlock::approve_takeover(
                    self.database()?,
                    project,
                    Self::deployment_of(call)?,
                    crate::ipc::secret::parse_uuid(&call.correlation_id),
                )
                .await
            }
            "secret.list" => self.secret_list(call).await,
            "git.hooks.status" => self.git_hooks(call, None).await,
            "git.hooks.install" => self.git_hooks(call, Some(true)).await,
            "git.hooks.remove" => self.git_hooks(call, Some(false)).await,
            "trigger.fire" => self.trigger_fire(call).await,
            "server.hostkey.probe" => self.hostkey_probe(call).await,
            "server.hostkey.trust" => self.hostkey_trust(call).await,
            "server.hostkey.list" => self.hostkey_list(call).await,
            "server.add" => crate::servers::add(self.database()?, &call.input).await,
            "server.list" => crate::servers::list(self.database()?).await,
            "server.check" => {
                let server = self.server_of(call).await?;
                crate::servers::check(self.database()?, self.vault()?, server.id).await
            }
            "server.remove" => {
                let server = self.server_of(call).await?;
                crate::servers::remove(self.database()?, server.id).await
            }
            "server.inspect" => {
                let server = self.server_of(call).await?;
                let id = Self::operation_id(
                    call,
                    crate::ipc::secret::uuid_v7_bytes().map_err(|e| {
                        RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({}))
                    })?,
                );
                let mut s = crate::inspect::submission(server.id, id);
                s.correlation_id = id;
                let (job_id, state) = self.jobs()?.submit(s).await?;
                Ok(json!({ "job_id": job_id, "state": state, "stream": format!("job/{job_id}") }))
            }
            "server.inspection.get" => {
                let server = self.server_of(call).await?;
                crate::inspect::latest(self.database()?, server.id).await
            }
            "changeplan.create" => {
                let server = self.server_of(call).await?;
                let template = call
                    .input
                    .get("template")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let params = call
                    .input
                    .get("params")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                crate::plans::create(
                    self.pipelines()?.machines(),
                    self.database()?,
                    self.vault().ok(),
                    server.id,
                    &template,
                    &params,
                )
                .await
            }
            "changeplan.get" => {
                crate::plans::get(
                    self.pipelines()?.machines(),
                    self.database()?,
                    Self::plan_of(call)?,
                )
                .await
            }
            "changeplan.templates" => {
                let server = self.server_of(call).await?;
                crate::plans::templates(self.database()?, server.id).await
            }
            "changeplan.list" => {
                let server = self.server_of(call).await?;
                crate::plans::list(self.pipelines()?.machines(), self.database()?, server.id).await
            }
            "changeplan.approve" | "changeplan.reject" => {
                let approve = call.method() == "changeplan.approve";
                let device_auth = if approve {
                    crate::settings::device_auth(self.database()?).await.ok()
                } else {
                    None
                };
                crate::plans::decide(
                    self.pipelines()?.machines(),
                    self.database()?,
                    Self::plan_of(call)?,
                    approve,
                    device_auth,
                )
                .await
            }
            "changeplan.apply" => {
                let plan = Self::plan_of(call)?;
                let p = crate::plans::ready(self.pipelines()?.machines(), self.database()?, plan)
                    .await?;
                let id = Self::operation_id(
                    call,
                    crate::ipc::secret::uuid_v7_bytes().map_err(|e| {
                        RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({}))
                    })?,
                );
                if let Some(pw) = call
                    .input
                    .get("sudo_password")
                    .and_then(Value::as_str)
                    .filter(|p| !p.is_empty())
                {
                    self.plan_passwords
                        .put(id, secrecy::SecretString::from(pw.to_owned()));
                }
                let mut s = crate::plans::submission(plan, p.server, id);
                s.correlation_id = id;
                let submitted = match self.jobs() {
                    Ok(jobs) => jobs.submit(s).await,
                    Err(e) => Err(e),
                };
                let (job_id, state) = submitted.inspect_err(|_| {
                    // No job will take the password: drop it now.
                    self.plan_passwords.take(&id);
                })?;
                Ok(json!({ "job_id": job_id, "state": state, "stream": format!("job/{job_id}") }))
            }
            "server.key.get" => self.server_key_get(call).await,
            "server.key.generate" => self.server_key_new(call, None).await,
            "server.key.import" => {
                let text = call
                    .input
                    .get("private_key")
                    .and_then(Value::as_str)
                    .ok_or_else(|| invalid_params("private_key is required"))?
                    .to_owned();
                self.server_key_new(call, Some(text)).await
            }
            "server.key.install" => self.server_key_install(call).await,
            "trigger.status" => self.trigger_status(call, false).await,
            "trigger.check" => self.trigger_status(call, true).await,
            "pipeline.validate" => self.pipeline_validate(call).await,
            "environment.validate" => self.environment_validate(call).await,
            "secret.set" => self.secret_set(call).await,
            "secret.delete" => self.secret_delete(call).await,
            "environment.save" => self.environment_save(call).await,
            "environment.target.bind" => self.environment_bind(call).await,
            "pipeline.save" => self.pipeline_save(call).await,
            "pipeline.gate.approve" => self.pipeline_gate_approve(call).await,
            "pipeline.gate.reject" => self.pipeline_gate_reject(call).await,
            "dependencies.set" => self.dependencies_set(call).await,
            "project.root.set" => self.project_root_set(call).await,
            "discovery.profile.get" => self.discovery_profile_get(call).await,
            "project.config.review" => self.project_config_review(call).await,
            "project.config.approve" => self.project_config_approve(call).await,
            "workspace.list" => self.workspace_list(call).await,
            "workspace.create" => self.workspace_create(call).await,
            "workspace.rename" => self.workspace_rename(call).await,
            "workspace.archive" => self.workspace_archive(call).await,
            "workspace.restore" => self.workspace_restore(call).await,
            "settings.set" => self.settings_set(call).await,
            "settings.security.set" => self.settings_security_set(call).await,
            "repository.trust" => self.repository_trust(call).await,
            "approval.list" => crate::pipeline::run::gate::queue(self.pipelines()?).await,
            "approval.confirm" => confirm::confirm(self.database()?, call).await,
            "approval.reject" => confirm::reject(self.database()?, call).await,
            // Registered (it has a schema) but its story hasn't implemented it yet.
            other => Err(RpcError::unknown_method(other)),
        }
    }
}

/// `meta.project_id` as bytes, if the call names a project (the registry has checked it is
/// a UUID).
fn project_of(call: &Call) -> Result<Option<[u8; 16]>, RpcError> {
    call.meta
        .project_id
        .as_deref()
        .map(|id| {
            crate::ipc::secret::parse_uuid(id)
                .ok_or_else(|| invalid_params("meta.project_id must be a UUID"))
        })
        .transpose()
}

/// `meta.project_id` for an operation that needs one.
fn required_project(call: &Call) -> Result<[u8; 16], RpcError> {
    project_of(call)?.ok_or_else(|| {
        RpcError::invalid_params(
            "meta.project_id is required",
            &[(
                "/meta/project_id".into(),
                "is required for this operation".into(),
            )],
        )
    })
}

fn project_error(problem: crate::settings::ProjectProblem) -> RpcError {
    use crate::settings::ProjectProblem;
    match problem {
        ProjectProblem::NotFound => {
            RpcError::veltrix("PROJECT_NOT_FOUND", "no project has that ID", json!({}))
        }
        ProjectProblem::Archived => {
            RpcError::veltrix("PROJECT_ARCHIVED", "the project is archived", json!({}))
        }
    }
}

fn project_problem(problem: crate::projects::Problem) -> RpcError {
    RpcError::veltrix(problem.code(), problem.message(), problem.data())
}

fn workspace_id(call: &Call) -> Result<[u8; 16], RpcError> {
    call.input
        .get("workspace_id")
        .and_then(Value::as_str)
        .and_then(crate::ipc::secret::parse_uuid)
        .ok_or_else(|| invalid_params("workspace_id must be a UUID"))
}

fn workspace_name(call: &Call) -> Result<String, RpcError> {
    call.input
        .get("name")
        .and_then(Value::as_str)
        .and_then(crate::workspaces::clean_name)
        .ok_or_else(|| {
            invalid_params("name must be 1 to 100 characters, without control characters")
        })
}

fn workspace_result(
    r: Result<Result<Value, crate::workspaces::Problem>, crate::db::DbError>,
) -> Result<Value, RpcError> {
    match r.map_err(db_error)? {
        Ok(workspace) => Ok(json!({ "workspace": workspace })),
        Err(problem) => Err(RpcError::veltrix(
            problem.code(),
            format!("{problem:?}"),
            json!({}),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::handshake::{ClientKind, ProtocolVersion};
    use serde_json::Map;

    #[test]
    fn a_pipeline_deploying_to_a_missing_environment_offers_the_files_step_again() {
        let t = crate::test_support::TempDir::new("ops-missing-env");
        let veltrix = t.path().join(".veltrix");
        std::fs::create_dir_all(veltrix.join("environments")).unwrap();
        // No pipeline, or one without deployments: nothing to offer.
        assert!(!deploys_to_missing_environment(&veltrix));
        let write = |stages: Value| {
            std::fs::write(
                veltrix.join("pipeline.json"),
                serde_json::to_vec(&json!({ "stages": stages })).unwrap(),
            )
            .unwrap();
        };
        write(json!([{ "id": "build", "type": "image_build" }]));
        assert!(!deploys_to_missing_environment(&veltrix));
        // What pipelines generated before 2026-12-26 have.
        write(json!([
            { "id": "build", "type": "image_build" },
            { "id": "staging", "type": "deployment", "environment": "staging" },
        ]));
        assert!(deploys_to_missing_environment(&veltrix));
        // Once the environment has a file, the pipeline is fine.
        std::fs::write(veltrix.join("environments/staging.json"), b"{}").unwrap();
        assert!(!deploys_to_missing_environment(&veltrix));
        // Not JSON: left to the configuration checks.
        std::fs::write(veltrix.join("pipeline.json"), b"{").unwrap();
        assert!(!deploys_to_missing_environment(&veltrix));
    }

    #[test]
    fn a_dockerfile_from_an_older_template_offers_the_files_step_again() {
        let t = crate::test_support::TempDir::new("ops-old-template");
        let veltrix = t.path().join(".veltrix");
        std::fs::create_dir_all(&veltrix).unwrap();
        assert!(!template_outdated(&veltrix), "no lock");
        std::fs::write(t.path().join("Dockerfile"), b"FROM scratch\n").unwrap();
        let lock = |id: &str, version: &str| {
            let hash: String = {
                use sha2::{Digest, Sha256};
                Sha256::digest(b"FROM scratch\n")
                    .iter()
                    .map(|x| format!("{x:02x}"))
                    .collect()
            };
            std::fs::write(
                veltrix.join("templates.lock"),
                serde_json::to_vec(&json!({
                    "schema_version": 1,
                    "templates": [{ "id": id, "version": version,
                        "files": [{ "path": "Dockerfile", "sha256": format!("sha256:{hash}") }] }],
                }))
                .unwrap(),
            )
            .unwrap();
        };
        lock(crate::templates::laravel::TEMPLATE, "1.0.2");
        assert!(template_outdated(&veltrix));
        // Edited by hand: the files step would leave it, so it isn't offered for it.
        std::fs::write(t.path().join("Dockerfile"), b"FROM scratch\nRUN true\n").unwrap();
        assert!(!template_outdated(&veltrix));
        std::fs::write(t.path().join("Dockerfile"), b"FROM scratch\n").unwrap();
        lock(
            crate::templates::laravel::TEMPLATE,
            crate::templates::laravel::VERSION,
        );
        assert!(!template_outdated(&veltrix));
        lock(
            crate::templates::node::TEMPLATE,
            crate::templates::node::VERSION,
        );
        assert!(!template_outdated(&veltrix));
        lock("someone/else", "0.1");
        assert!(!template_outdated(&veltrix), "not one of ours");
    }

    fn session() -> Session {
        Session {
            client: ClientKind::Desktop,
            client_version: "t".into(),
            protocol: ProtocolVersion { major: 1, minor: 0 },
            connection_id: "c".into(),
        }
    }

    /// A call as the registry would hand it over (validation itself is tested in registry).
    fn req(method: &str, input: Value) -> Call {
        Call {
            operation: crate::registry::find(method).expect("registered"),
            meta: crate::registry::Meta::default(),
            input: input.as_object().cloned().unwrap_or_else(Map::new),
            correlation_id: "c".into(),
        }
    }

    #[tokio::test]
    async fn status_and_shutdown() {
        let l = Lifecycle::new();
        let ops = EngineOps::new(Arc::clone(&l));
        let s = session();

        let e = ops
            .handle(&s, &req("audit.list", json!({})))
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "ENGINE_STARTING");
        let st = ops
            .handle(&s, &req("engine.status", json!({})))
            .await
            .unwrap();
        assert_eq!(st["state"], "starting");

        l.mark_ready();
        let st = ops
            .handle(&s, &req("engine.status", json!({})))
            .await
            .unwrap();
        assert_eq!(
            st,
            json!({"state":"ready","active_jobs":0,"engine_version":ENGINE_VERSION,"protocol":"1.0","log_level":"info","vault":{"state":"unavailable","code":"VAULT_NOT_OPENED"},"git":{"state":"checking"},"runtime":{"state":"checking"}})
        );

        for bad in [
            json!({}),
            json!({"mode": "now"}),
            json!({"mode": "drain", "x": 1}),
        ] {
            let e = ops
                .handle(&s, &req("engine.shutdown", bad))
                .await
                .unwrap_err();
            assert_eq!(e.code, -32602);
        }
        let r = ops
            .handle(&s, &req("engine.shutdown", json!({"mode": "drain"})))
            .await
            .unwrap();
        assert_eq!(r["state"], "draining");
        let r = ops
            .handle(&s, &req("engine.shutdown", json!({"mode": "cancel"})))
            .await
            .unwrap();
        assert_eq!(r["state"], "stopping");
    }

    #[tokio::test]
    async fn debug_logging_checks_its_params() {
        let l = Lifecycle::new();
        l.mark_ready();
        let ops = EngineOps::new(l);
        let s = session();
        for bad in [
            json!({}),
            json!({"enabled": "yes"}),
            json!({"enabled": true, "x": 1}),
        ] {
            let e = ops
                .handle(&s, &req("engine.debug_logging", bad))
                .await
                .unwrap_err();
            assert_eq!(e.data["code"], "PROTOCOL_INVALID_PARAMS");
        }
        // Without a log (it couldn't be opened), switching is refused, not silently ignored.
        let e = ops
            .handle(&s, &req("engine.debug_logging", json!({"enabled": true})))
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "ENGINE_LOG_UNAVAILABLE");
    }

    #[tokio::test]
    async fn every_listed_method_is_dispatched() {
        let l = Lifecycle::new();
        l.mark_ready();
        let ops = EngineOps::new(l);
        let served = crate::ipc::operations::OPERATIONS
            .iter()
            .filter(|op| op.method != crate::ipc::handshake::HELLO);
        for m in served.map(|op| op.method) {
            // Bad input, no database: whatever the answer, it isn't "unknown method".
            let r = ops.handle(&session(), &req(m, json!({"bogus": 1}))).await;
            if let Err(e) = r {
                assert_ne!(e.data["code"], "PROTOCOL_UNKNOWN_METHOD", "{m}");
            }
        }
    }
    #[tokio::test(flavor = "multi_thread")]
    async fn idempotent_operations_go_through_the_store() {
        // No registered operation is idempotent yet: mark a copy of engine.shutdown as one.
        let op: &'static crate::registry::Operation =
            Box::leak(Box::new(crate::registry::Operation {
                idempotent: true,
                ..*crate::registry::find("engine.shutdown").unwrap()
            }));
        let t = crate::test_support::TempDir::new("ops-idem");
        let l = Lifecycle::new();
        l.mark_ready();
        let ops = EngineOps::new(Arc::clone(&l))
            .with_database(Arc::new(Database::open(t.path()).unwrap()));
        let call = |mode: &str| Call {
            operation: op,
            meta: crate::registry::Meta {
                idempotency_key: Some("0193a4b2-0000-7000-8000-0000000000bb".into()),
                ..Default::default()
            },
            input: json!({ "mode": mode }).as_object().cloned().unwrap(),
            correlation_id: "c".into(),
        };
        let first = ops.handle(&session(), &call("drain")).await.unwrap();
        assert_eq!(first, json!({"state": "draining"}));
        assert!(l.resume(), "back to ready");
        // A retry is answered from the store: the engine isn't drained again.
        let again = ops.handle(&session(), &call("drain")).await.unwrap();
        assert_eq!(again, first);
        assert_eq!(l.state(), State::Ready);
        // The same key with other input is refused without running.
        let e = ops.handle(&session(), &call("cancel")).await.unwrap_err();
        assert_eq!(e.data["details"]["reason"], "idempotency_key_reused");
        assert_eq!(l.state(), State::Ready);
    }

    /// A copy of engine.shutdown marked high-risk (none is registered yet), with a database.
    fn high_risk_setup(
        name: &str,
    ) -> (
        crate::test_support::TempDir,
        Arc<Lifecycle>,
        EngineOps,
        &'static crate::registry::Operation,
    ) {
        let op: &'static crate::registry::Operation =
            Box::leak(Box::new(crate::registry::Operation {
                class: OperationClass::HighRisk,
                ..*crate::registry::find("engine.shutdown").unwrap()
            }));
        let t = crate::test_support::TempDir::new(name);
        let l = Lifecycle::new();
        l.mark_ready();
        let ops = EngineOps::new(Arc::clone(&l))
            .with_database(Arc::new(Database::open(t.path()).unwrap()));
        (t, l, ops, op)
    }

    fn risky(op: &'static crate::registry::Operation, mode: &str, token: Option<&str>) -> Call {
        Call {
            operation: op,
            meta: crate::registry::Meta {
                confirmation_token: token.map(str::to_owned),
                ..Default::default()
            },
            input: json!({ "mode": mode }).as_object().cloned().unwrap(),
            correlation_id: "0193a4b2-0000-7000-8000-0000000000cc".into(),
        }
    }

    async fn challenge(ops: &EngineOps, call: &Call) -> String {
        let e = ops.handle(&session(), call).await.unwrap_err();
        assert_eq!(e.data["code"], "CONFIRM_REQUIRED", "{e:?}");
        assert_eq!(e.data["details"]["summary"], "Run engine.shutdown");
        assert!(e.data["details"]["expires_at"].is_string());
        e.data["details"]["challenge_id"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    async fn approve(ops: &EngineOps, method: &str, id: &str) -> Result<Value, RpcError> {
        ops.handle(&session(), &req(method, json!({ "challenge_id": id })))
            .await
    }

    /// Server keys through the operations (E25-03): none, generated, imported (as the core
    /// passes it), refused, replaced only when asked.
    #[tokio::test(flavor = "multi_thread")]
    async fn server_keys_through_the_operations() {
        let t = crate::test_support::TempDir::new("ops-serverkeys");
        let db = Arc::new(Database::open(t.path()).unwrap());
        let keys = crate::vault::FileKeyStore::new(t.path().join("test-vault.key"));
        let vault = Arc::new(VaultState::Ready(
            crate::vault::Vault::open(t.path(), &keys).unwrap(),
        ));
        let l = Lifecycle::new();
        l.mark_ready();
        let ops = EngineOps::new(l)
            .with_database(Arc::clone(&db))
            .with_vault(vault);
        db.write(|tx| {
            tx.execute(
                "INSERT INTO servers (id, label, host, admin_user, created_at) VALUES (?1, 'web-1', '203.0.113.10', 'ubuntu', 't')",
                [[1u8; 16].as_slice()],
            )
            .map(drop)
        })
        .await
        .unwrap();
        let id = crate::ipc::secret::uuid_string(&[1; 16]);
        let run = |method: &str, input: Value| {
            let c = req(method, input);
            let ops = &ops;
            async move { ops.handle(&session(), &c).await }
        };
        let valid = |name: &str, v: &Value| {
            let errors = crate::validate::validate_ipc(name, v);
            assert!(errors.is_empty(), "{name}: {errors:?}");
        };
        let r = run("server.key.get", json!({ "server_id": id }))
            .await
            .unwrap();
        valid("ServerKeyGetResult", &r);
        assert_eq!(
            (r["key"].clone(), r["login_user"].as_str()),
            (Value::Null, Some("ubuntu"))
        );
        let r = run("server.key.generate", json!({ "server_id": id }))
            .await
            .unwrap();
        valid("ServerKeyGenerateResult", &r);
        assert_eq!(r["key"]["key_type"], "Ed25519");
        let first = r["key"]["fingerprint"].clone();
        assert_eq!(
            run("server.key.get", json!({ "server_id": id }))
                .await
                .unwrap()["key"]["fingerprint"],
            first
        );
        // As the core passes a picked file: an existing key needs replace.
        let key = crate::serverkeys::generate().unwrap();
        let text = key
            .to_openssh(russh::keys::ssh_key::LineEnding::LF)
            .unwrap()
            .to_string();
        let e = run(
            "server.key.import",
            json!({ "server_id": id, "private_key": text }),
        )
        .await
        .unwrap_err();
        assert_eq!(e.data["code"], "SERVER_KEY_EXISTS");
        let r = run(
            "server.key.import",
            json!({ "server_id": id, "private_key": text, "replace": true }),
        )
        .await
        .unwrap();
        valid("ServerKeyImportResult", &r);
        assert_ne!(r["key"]["fingerprint"], first);
        assert!(!r.to_string().contains("PRIVATE KEY"));
        let e = run(
            "server.key.import",
            json!({ "server_id": id, "private_key": "not a key", "replace": true }),
        )
        .await
        .unwrap_err();
        assert_eq!(e.data["code"], "SSH_KEY_REFUSED");
        // Installing needs the password field.
        let e = run(
            "server.key.install",
            json!({ "server_id": id, "password": "" }),
        )
        .await
        .unwrap_err();
        assert_eq!(e.data["code"], "PROTOCOL_INVALID_PARAMS");
    }

    /// Host keys (E25-02): probed without credentials, trusted through the native dialog,
    /// pinned from an expected fingerprint, refused on a mismatch, re-trusted with history, and
    /// servers sharing a key warned about.
    #[tokio::test(flavor = "multi_thread")]
    async fn host_keys_are_probed_trusted_and_kept_as_history() {
        use crate::ssh::testing::{key, serve};
        use russh::keys::HashAlg;
        let t = crate::test_support::TempDir::new("ops-hostkeys");
        let db = Arc::new(Database::open(t.path()).unwrap());
        let l = Lifecycle::new();
        l.mark_ready();
        let ops = EngineOps::new(l).with_database(Arc::clone(&db));
        let (k1, k2, k3) = (key(), key(), key());
        let fp =
            |k: &russh::keys::PrivateKey| k.public_key().fingerprint(HashAlg::Sha256).to_string();
        let (f1, f2, f3) = (fp(&k1), fp(&k2), fp(&k3));
        let (p1, p2, p3) = (serve(k1).await, serve(k2).await, serve(k3).await);
        // Servers as the add-server flow (E25-06) will write them.
        let add = |n: u8, label: &'static str, port: u16, expected: Option<String>| {
            let db = Arc::clone(&db);
            async move {
                db.write(move |tx| {
                    tx.execute(
                        "INSERT INTO servers (id, label, host, port, expected_fingerprint, created_at)
                         VALUES (?1, ?2, '127.0.0.1', ?3, ?4, 't')",
                        rusqlite::params![[n; 16].as_slice(), label, port, expected],
                    )
                    .map(drop)
                })
                .await
                .unwrap();
                crate::ipc::secret::uuid_string(&[n; 16])
            }
        };
        let a = add(1, "web-1", p1, None).await;
        let b = add(2, "web-2", p1, None).await; // a clone of web-1: same key
        let c = add(
            3,
            "db-1",
            p2,
            Some(f2.trim_start_matches("SHA256:").to_owned()),
        )
        .await;
        let d = add(4, "db-2", p2, Some("SHA256:not-this-one".into())).await;
        let call = |method: &str, input: Value, token: Option<&str>| Call {
            meta: crate::registry::Meta {
                confirmation_token: token.map(str::to_owned),
                ..Default::default()
            },
            ..req(method, input)
        };
        let probe = |id: &str| {
            let c = call("server.hostkey.probe", json!({ "server_id": id }), None);
            let ops = &ops;
            async move { ops.handle(&session(), &c).await }
        };
        let valid = |name: &str, v: &Value| {
            let errors = crate::validate::validate_ipc(name, v);
            assert!(errors.is_empty(), "{name}: {errors:?}");
        };

        // First contact: unknown, with the key and the negotiated algorithm.
        let r = probe(&a).await.unwrap();
        valid("ServerHostkeyProbeResult", &r);
        assert_eq!(
            (r["state"].as_str(), r["presented"]["fingerprint"].as_str()),
            (Some("unknown"), Some(f1.as_str()))
        );
        assert_eq!(r["presented"]["key_type"], "Ed25519");
        assert_eq!(r["presented"]["host_key_algorithm"], "ssh-ed25519");
        assert_eq!(r["pinned"], Value::Null);

        // Trusting needs the native dialog, bound to the server and fingerprint.
        let trust = json!({ "server_id": a, "fingerprint": f1 });
        let e = ops
            .handle(
                &session(),
                &call("server.hostkey.trust", trust.clone(), None),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "CONFIRM_REQUIRED", "{e:?}");
        let summary = e.data["details"]["summary"].as_str().unwrap();
        assert!(
            summary.contains(&format!("Fingerprint: {f1}"))
                && summary.contains("Key type: Ed25519"),
            "{summary}"
        );
        assert_eq!(e.data["details"]["binds"]["fingerprint"], f1.as_str());
        let id = e.data["details"]["challenge_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let tok = approve(&ops, "approval.confirm", &id).await.unwrap()["confirmation_token"]
            .as_str()
            .unwrap()
            .to_owned();
        let r = ops
            .handle(&session(), &call("server.hostkey.trust", trust, Some(&tok)))
            .await
            .unwrap();
        valid("ServerHostkeyTrustResult", &r);
        assert_eq!(
            (
                r["key"]["fingerprint"].as_str(),
                r["key"]["current"].as_bool()
            ),
            (Some(f1.as_str()), Some(true))
        );
        assert_eq!(probe(&a).await.unwrap()["state"], "pinned");
        assert_eq!(
            crate::hostkeys::pinned(&db, [1; 16]).await.unwrap(),
            crate::ssh::HostKeys(vec![f1.clone()])
        );

        // A clone with the same key: shared_with names it, and the dialog warns.
        let r = probe(&b).await.unwrap();
        assert_eq!(
            r["shared_with"],
            json!([{ "server_id": a, "label": "web-1" }])
        );
        let e = ops
            .handle(
                &session(),
                &call(
                    "server.hostkey.trust",
                    json!({ "server_id": b, "fingerprint": f1 }),
                    None,
                ),
            )
            .await
            .unwrap_err();
        assert!(
            e.data["details"]["summary"]
                .as_str()
                .unwrap()
                .contains("Warning: web-1 already uses this key.")
        );

        // A stale fingerprint is refused before any dialog.
        let e = ops
            .handle(
                &session(),
                &call(
                    "server.hostkey.trust",
                    json!({ "server_id": b, "fingerprint": f3 }),
                    None,
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "SSH_HOSTKEY_CHANGED");

        // An expected fingerprint that matches pins without a prompt; one that doesn't is refused.
        let r = probe(&c).await.unwrap();
        assert_eq!(r["state"], "pinned_from_expected");
        assert_eq!(r["pinned"]["fingerprint"], f2.as_str());
        assert_eq!(
            probe(&d).await.unwrap_err().data["code"],
            "SSH_HOSTKEY_MISMATCH"
        );
        let e = ops
            .handle(
                &session(),
                &call(
                    "server.hostkey.trust",
                    json!({ "server_id": d, "fingerprint": f2 }),
                    None,
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "SSH_HOSTKEY_MISMATCH");

        // web-1 reinstalled with a new key: changed, re-trusted with a warning, history kept.
        db.write(move |tx| {
            tx.execute(
                "UPDATE servers SET port = ?1 WHERE id = ?2",
                rusqlite::params![p3, [1u8; 16].as_slice()],
            )
            .map(drop)
        })
        .await
        .unwrap();
        assert_eq!(probe(&a).await.unwrap()["state"], "changed");
        let trust = json!({ "server_id": a, "fingerprint": f3 });
        let e = ops
            .handle(
                &session(),
                &call("server.hostkey.trust", trust.clone(), None),
            )
            .await
            .unwrap_err();
        let summary = e.data["details"]["summary"].as_str().unwrap();
        assert!(
            summary.contains("This REPLACES the key trusted on") && summary.contains(&f1),
            "{summary}"
        );
        let id = e.data["details"]["challenge_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let tok = approve(&ops, "approval.confirm", &id).await.unwrap()["confirmation_token"]
            .as_str()
            .unwrap()
            .to_owned();
        ops.handle(&session(), &call("server.hostkey.trust", trust, Some(&tok)))
            .await
            .unwrap();
        let r = ops
            .handle(
                &session(),
                &call("server.hostkey.list", json!({ "server_id": a }), None),
            )
            .await
            .unwrap();
        valid("ServerHostkeyListResult", &r);
        let keys: Vec<(String, bool)> = r["keys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| {
                (
                    k["fingerprint"].as_str().unwrap().to_owned(),
                    k["current"].as_bool().unwrap(),
                )
            })
            .collect();
        assert_eq!(keys, [(f3.clone(), true), (f1.clone(), false)]);

        // Audited with how each key was trusted, never the address.
        let rows: Vec<String> = db
            .read(|c| {
                let mut st = c.prepare("SELECT data FROM audit_logs WHERE action = 'server.hostkey.trust' ORDER BY seq")?;
                let rows = st.query_map([], |r| r.get(0))?.filter_map(Result::ok).collect();
                Ok(rows)
            })
            .await
            .unwrap();
        assert_eq!(rows.len(), 3, "{rows:?}");
        assert!(rows[0].contains("\"how\":\"confirmed\""));
        assert!(rows[1].contains("\"how\":\"expected_fingerprint\""));
        assert!(rows[2].contains(&format!("\"previous\":\"{f1}\"")));
        assert!(rows.iter().all(|r| !r.contains("127.0.0.1")));
        // An unknown server.
        let e = probe(&crate::ipc::secret::uuid_string(&[9; 16]))
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "SERVER_NOT_FOUND");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn repository_trust_is_confirmed_natively_and_bound_to_the_config_hash() {
        use crate::git::cli::{Repo, Trust};
        let t = crate::test_support::TempDir::new("ops-repo-trust");
        let repo = t.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let git = match crate::git::detect(&crate::git::Search::system()).await {
            crate::git::Detection::Ready(g) => g,
            other => panic!("tests need Git 2.34+: {other:?}"),
        };
        let cli = GitCli::new(git.path.clone(), t.path().join("no-hooks")).unwrap();
        let state = Arc::new(GitState::new());
        state.set(crate::git::Detection::Ready(git));
        state.set_cli(cli.clone());
        let full = Repo::new(&repo, Trust::Full);
        let token = crate::cancel::CancelToken::new();
        cli.command(&full, "init")
            .flag("-q")
            .writes()
            .run(&token)
            .await
            .unwrap();
        let set_alias = |v: &'static str| {
            let (cli, full, token) = (cli.clone(), full.clone(), token.clone());
            async move {
                cli.command(&full, "config")
                    .flag("alias.st")
                    .flag(v)
                    .writes()
                    .run(&token)
                    .await
                    .unwrap();
            }
        };
        set_alias("status").await;

        let l = Lifecycle::new();
        l.mark_ready();
        let ops = EngineOps::new(l)
            .with_database(Arc::new(Database::open(t.path()).unwrap()))
            .with_git(state);
        let path = repo.to_string_lossy().into_owned();
        let call = |method: &str, input: Value, token: Option<&str>| Call {
            meta: crate::registry::Meta {
                confirmation_token: token.map(str::to_owned),
                ..Default::default()
            },
            ..req(method, input)
        };

        let seen = ops
            .handle(
                &session(),
                &call("repository.inspect", json!({"path": path}), None),
            )
            .await
            .unwrap();
        assert_eq!(seen["trust"], "undecided");
        assert_eq!(seen["changed"], false);
        assert_eq!(seen["keys"][0]["key"], "alias.st");
        assert_eq!(seen["keys"][0]["value"], "status");
        let hash = seen["config_hash"].as_str().unwrap().to_owned();

        // Declining needs no confirmation.
        let decline = json!({"path": path, "config_hash": hash, "decision": "decline"});
        let r = ops
            .handle(&session(), &call("repository.trust", decline, None))
            .await
            .unwrap();
        assert_eq!(r["trust"], "declined");

        // Trusting does: the dialog lists what will run.
        let trust = json!({"path": path, "config_hash": hash, "decision": "trust"});
        let e = ops
            .handle(&session(), &call("repository.trust", trust.clone(), None))
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "CONFIRM_REQUIRED", "{e:?}");
        let summary = e.data["details"]["summary"].as_str().unwrap();
        assert!(summary.contains("• alias.st = status"), "{summary}");
        assert_eq!(e.data["details"]["binds"]["config_hash"], hash.as_str());
        let id = e.data["details"]["challenge_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let confirmed = approve(&ops, "approval.confirm", &id).await.unwrap();
        let tok = confirmed["confirmation_token"].as_str().unwrap().to_owned();
        let r = ops
            .handle(
                &session(),
                &call("repository.trust", trust.clone(), Some(&tok)),
            )
            .await
            .unwrap();
        assert_eq!(r["trust"], "trusted");
        let seen = ops
            .handle(
                &session(),
                &call("repository.inspect", json!({"path": path}), None),
            )
            .await
            .unwrap();
        assert_eq!(seen["trust"], "trusted");

        // A changed command: asked again, and the old hash no longer works.
        set_alias("log").await;
        let seen = ops
            .handle(
                &session(),
                &call("repository.inspect", json!({"path": path}), None),
            )
            .await
            .unwrap();
        assert_eq!(
            (&seen["trust"], &seen["changed"]),
            (&json!("undecided"), &json!(true))
        );
        for decision in ["trust", "decline"] {
            let stale = json!({"path": path, "config_hash": hash, "decision": decision});
            let e = ops
                .handle(&session(), &call("repository.trust", stale, None))
                .await
                .unwrap_err();
            assert_eq!(e.data["code"], "GIT_CONFIG_CHANGED", "{decision}");
        }

        let e = ops
            .handle(
                &session(),
                &call(
                    "repository.inspect",
                    json!({"path": t.path().join("nope")}),
                    None,
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "GIT_NOT_A_REPOSITORY");
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn runtime_select_accepts_only_local_endpoints_that_answer() {
        use crate::test_support::{FakeDocker, TempDir, stale_socket};
        let t = TempDir::short("ops-rt");
        let good = t.path().join("good.sock");
        let stale = t.path().join("stale.sock");
        let _fake = FakeDocker::start(&good, "Fake Engine");
        stale_socket(&stale);
        let l = Lifecycle::new();
        l.mark_ready();
        // Automatic detection finds nothing here: only what is chosen can answer. (Windows'
        // candidates are named pipes, which a Unix machine can't reach.)
        let search = || crate::runtime::Search {
            env: Box::new(|_| None),
            os: "windows",
            podman_sockets: Some(vec![]),
        };
        let ops = EngineOps::new(l)
            .with_database(Arc::new(Database::open(t.path()).unwrap()))
            .with_runtime(Arc::new(RuntimeState::with_search(search)));
        let select = |endpoint: Value| req("runtime.select", json!({ "endpoint": endpoint }));

        for (bad, code) in [
            (
                json!("tcp://127.0.0.1:2375"),
                "RUNTIME_ENDPOINT_UNSUPPORTED",
            ),
            (json!("ssh://me@host"), "RUNTIME_ENDPOINT_UNSUPPORTED"),
            (
                json!(format!("unix://{}", stale.display())),
                "RUNTIME_NOT_FOUND",
            ),
        ] {
            let e = ops
                .handle(&session(), &select(bad.clone()))
                .await
                .unwrap_err();
            assert_eq!(e.data["code"], code, "{bad}");
        }
        let r = ops
            .handle(&session(), &req("runtime.detect", json!({})))
            .await
            .unwrap();
        assert_eq!(r["selected_endpoint"], Value::Null, "nothing was stored");

        let url = format!("unix://{}", good.display());
        let r = ops.handle(&session(), &select(json!(url))).await.unwrap();
        assert_eq!(r["selected_endpoint"], url.as_str());
        assert_eq!(r["endpoint"], url.as_str());
        assert_eq!(r["runtime"]["product"], "Fake Engine");
        assert_eq!(r["runtime"]["source"], "selected");
        let st = ops
            .handle(&session(), &req("engine.status", json!({})))
            .await
            .unwrap();
        assert_eq!(st["runtime"]["state"], "ready");
        assert!(!st["runtime"].to_string().contains(".sock"), "no paths");

        let r = ops.handle(&session(), &select(Value::Null)).await.unwrap();
        assert_eq!(r["selected_endpoint"], Value::Null);
        assert_eq!(r["runtime"]["state"], "unavailable");

        // The setup guide (E08-07): nothing answers now, so install options are offered.
        let ops = ops.with_data(t.path().to_path_buf());
        let g = ops
            .handle(&session(), &req("runtime.guide", json!({})))
            .await
            .unwrap();
        assert_eq!(g["state"], "missing");
        assert!(!g["options"].as_array().unwrap().is_empty());
        // With the fake chosen, it is in use but not checked yet.
        ops.handle(&session(), &select(json!(url))).await.unwrap();
        let g = ops
            .handle(&session(), &req("runtime.guide", json!({})))
            .await
            .unwrap();
        assert_eq!(g["state"], "unchecked", "{g}");
        assert_eq!(g["runtime"]["product"], "Fake Engine");
        assert_eq!(g["runtime"]["source"], "selected");
        let _: crate::ipc::types::RuntimeGuideResult = serde_json::from_value(g).unwrap();
    }

    #[tokio::test]
    async fn repository_operations_wait_for_git() {
        let l = Lifecycle::new();
        l.mark_ready();
        let ops = EngineOps::new(l).with_git(Arc::new(GitState::new()));
        let e = ops
            .handle(
                &session(),
                &req("repository.inspect", json!({"path": "/x"})),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "ENGINE_STARTING");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn high_risk_operations_run_only_with_a_matching_single_use_token() {
        let (_t, l, ops, op) = high_risk_setup("ops-confirm");
        let id = challenge(&ops, &risky(op, "drain", None)).await;
        assert_eq!(l.state(), State::Ready, "nothing ran");

        let confirmed = approve(&ops, "approval.confirm", &id).await.unwrap();
        let token = confirmed["confirmation_token"].as_str().unwrap().to_owned();
        assert!(token.len() >= 43, "256 random bits");
        // A challenge is confirmed once.
        let e = approve(&ops, "approval.confirm", &id).await.unwrap_err();
        assert_eq!(e.data["details"]["reason"], "already_confirmed");

        let r = ops
            .handle(&session(), &risky(op, "drain", Some(&token)))
            .await
            .unwrap();
        assert_eq!(r, json!({"state": "draining"}));
        assert!(l.resume());
        // Single use.
        let e = ops
            .handle(&session(), &risky(op, "drain", Some(&token)))
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "CONFIRM_MISMATCH");
        assert_eq!(e.data["details"]["reason"], "token_used");
        let e = ops
            .handle(&session(), &risky(op, "drain", Some("made-up")))
            .await
            .unwrap_err();
        assert_eq!(e.data["details"]["reason"], "token_unknown");
        assert_eq!(l.state(), State::Ready);

        // The token is only stored as a hash, and the confirmation is audited.
        let db = ops.database().unwrap();
        let (hash, actions) = db
            .read(move |c| {
                let hash: String =
                    c.query_row("SELECT token_hash FROM confirmation_challenges", [], |r| {
                        r.get(0)
                    })?;
                let actions: Vec<String> = c
                    .prepare("SELECT action FROM audit_logs ORDER BY seq")?
                    .query_map([], |r| r.get(0))?
                    .collect::<Result<_, _>>()?;
                Ok((hash, actions))
            })
            .await
            .unwrap();
        assert_ne!(hash, token);
        assert_eq!(hash.len(), 64);
        assert_eq!(actions, ["approval.confirm"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_token_for_other_input_is_spent_and_refused() {
        let (_t, l, ops, op) = high_risk_setup("ops-confirm-mismatch");
        let id = challenge(&ops, &risky(op, "drain", None)).await;
        let token = approve(&ops, "approval.confirm", &id).await.unwrap()["confirmation_token"]
            .as_str()
            .unwrap()
            .to_owned();
        let e = ops
            .handle(&session(), &risky(op, "cancel", Some(&token)))
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "CONFIRM_MISMATCH");
        assert_eq!(e.data["details"]["reason"], "changed");
        assert_eq!(l.state(), State::Ready);
        // Spent by the failed attempt, even for the input it was confirmed for.
        let e = ops
            .handle(&session(), &risky(op, "drain", Some(&token)))
            .await
            .unwrap_err();
        assert_eq!(e.data["details"]["reason"], "token_used");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn rejected_and_expired_challenges_cant_be_used() {
        let (_t, l, ops, op) = high_risk_setup("ops-confirm-closed");
        let id = challenge(&ops, &risky(op, "drain", None)).await;
        assert_eq!(
            approve(&ops, "approval.reject", &id).await.unwrap(),
            json!({ "challenge_id": id })
        );
        let e = approve(&ops, "approval.confirm", &id).await.unwrap_err();
        assert_eq!(e.data["code"], "CONFIRM_EXPIRED");
        assert_eq!(e.data["details"]["reason"], "closed");
        let e = approve(
            &ops,
            "approval.confirm",
            "0193a4b2-0000-7000-8000-0000000000ff",
        )
        .await
        .unwrap_err();
        assert_eq!(e.data["details"]["reason"], "unknown_challenge");

        // Expired before it was confirmed.
        let id = challenge(&ops, &risky(op, "drain", None)).await;
        let db = Arc::clone(ops.database().unwrap());
        let age = |db: Arc<Database>| async move {
            db.write(|tx| {
                tx.execute(
                    "UPDATE confirmation_challenges SET expires_at = '2000-01-01T00:00:00.000Z'",
                    [],
                )
            })
            .await
            .unwrap();
        };
        age(Arc::clone(&db)).await;
        let e = approve(&ops, "approval.confirm", &id).await.unwrap_err();
        assert_eq!(e.data["details"]["reason"], "expired");

        // Expired after it was confirmed.
        let id = challenge(&ops, &risky(op, "drain", None)).await;
        let token = approve(&ops, "approval.confirm", &id).await.unwrap()["confirmation_token"]
            .as_str()
            .unwrap()
            .to_owned();
        age(Arc::clone(&db)).await;
        let e = ops
            .handle(&session(), &risky(op, "drain", Some(&token)))
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "CONFIRM_EXPIRED");
        assert_eq!(l.state(), State::Ready);

        assert_eq!(confirm::prune(&db).await.unwrap(), 3);
        let actions: Vec<String> = db
            .read(|c| {
                c.prepare("SELECT action FROM audit_logs ORDER BY seq")?
                    .query_map([], |r| r.get(0))?
                    .collect()
            })
            .await
            .unwrap();
        assert_eq!(actions, ["approval.reject", "approval.confirm"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn idempotent_retries_still_need_their_confirmation() {
        // CONFIRM_REQUIRED isn't stored, so the confirmed retry with the same key runs.
        let (_t, l, ops, op) = high_risk_setup("ops-confirm-idem");
        let op: &'static crate::registry::Operation =
            Box::leak(Box::new(crate::registry::Operation {
                idempotent: true,
                ..*op
            }));
        let keyed = |token: Option<&str>| {
            let mut c = risky(op, "drain", token);
            c.meta.idempotency_key = Some("k-1".into());
            c
        };
        let id = challenge(&ops, &keyed(None)).await;
        let token = approve(&ops, "approval.confirm", &id).await.unwrap()["confirmation_token"]
            .as_str()
            .unwrap()
            .to_owned();
        let r = ops.handle(&session(), &keyed(Some(&token))).await.unwrap();
        assert_eq!(r, json!({"state": "draining"}));
        assert_eq!(l.state(), State::Draining);
    }

    #[tokio::test]
    async fn settings_are_read_with_defaults_and_changed_by_name() {
        let t = crate::test_support::TempDir::new("ops-settings");
        let ops = EngineOps::new(Lifecycle::new())
            .with_database(Arc::new(Database::open(t.path()).unwrap()));
        let s = session();
        let got = ops
            .dispatch(&s, &req("settings.get", json!({})))
            .await
            .unwrap();
        assert_eq!(got["settings"]["telemetry"], false);
        assert_eq!(got["settings"]["mode"], "guided");
        assert_eq!(got["settings"]["device_auth"], true);
        let set = |values: Value| req("settings.set", json!({ "values": values }));
        let got = ops
            .dispatch(
                &s,
                &set(json!({"telemetry": true, "onboarding_completed": true})),
            )
            .await
            .unwrap();
        assert_eq!(got["settings"]["telemetry"], true);
        assert_eq!(got["settings"]["mode"], "guided");
        let e = ops.dispatch(&s, &set(json!({}))).await.unwrap_err();
        assert_eq!(e.code, code::INVALID_PARAMS);

        // The schema is the allowlist: unknown keys and wrong values never reach the handler.
        let op = crate::registry::find("settings.set").unwrap();
        let meta = json!({"operation_id": "0190f6a0-0000-7000-8000-000000000001"});
        for values in [
            json!({"device_auth": false}),
            json!({"mode": "expert"}),
            json!({"telemetry": "yes"}),
        ] {
            let params = json!({"meta": meta, "input": {"values": values}});
            let refused = crate::registry::prepare(op, params.as_object().unwrap(), "c".into());
            assert!(refused.is_err(), "{values}");
        }
    }

    #[tokio::test]
    async fn audit_list_pages_newest_first_and_refuses_mixed_paging() {
        let t = crate::test_support::TempDir::new("ops-audit-list");
        let db = Arc::new(Database::open(t.path()).unwrap());
        for action in ["a.one", "b.two", "a.three"] {
            db.write(move |tx| audit::record(tx, &AuditEvent::new(action, json!({}))).map(|_| ()))
                .await
                .unwrap();
        }
        let ops = EngineOps::new(Lifecycle::new()).with_database(db);
        let s = session();
        let got = ops
            .dispatch(&s, &req("audit.list", json!({"order": "desc", "limit": 2})))
            .await
            .unwrap();
        let seqs = |v: &Value| {
            v["records"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["seq"].as_i64().unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(seqs(&got), [3, 2]);
        assert_eq!(
            (&got["next_before_seq"], &got["next_after_seq"]),
            (&json!(2), &Value::Null)
        );
        let got = ops
            .dispatch(
                &s,
                &req(
                    "audit.list",
                    json!({"order": "desc", "before_seq": 2, "after_seq": 0}),
                ),
            )
            .await
            .unwrap();
        assert_eq!(seqs(&got), [1]);
        let got = ops
            .dispatch(
                &s,
                &req(
                    "audit.list",
                    json!({"action": "a.", "from": "2000-01-01T00:00:00Z"}),
                ),
            )
            .await
            .unwrap();
        assert_eq!(seqs(&got), [1, 3]);
        assert_eq!(got["next_after_seq"], 3);

        for bad in [
            json!({"order": "desc", "after_seq": 1}),
            json!({"before_seq": 2}),
            json!({"from": "2026-12-04T09:00:00+01:00"}),
        ] {
            let e = ops
                .dispatch(&s, &req("audit.list", bad.clone()))
                .await
                .unwrap_err();
            assert_eq!(e.code, code::INVALID_PARAMS, "{bad}");
        }
    }

    #[tokio::test]
    async fn catalogue_get_reports_the_head_and_whether_it_expired() {
        let t = crate::test_support::TempDir::new("ops-catalogue");
        let db = Arc::new(Database::open(t.path()).unwrap());
        let ops = EngineOps::new(Lifecycle::new()).with_database(Arc::clone(&db));
        let s = session();
        let got = ops
            .dispatch(&s, &req("catalogue.get", json!({})))
            .await
            .unwrap();
        assert_eq!(got, json!({ "head": null }));
        db.write(|tx| {
            tx.execute_batch(
                "INSERT INTO catalogue_versions (version, sequence, published_at, expires_at, key_id,
                   manifest_sha256, local_path, is_head, source, fetched_at)
                 VALUES ('2020.1.1', 3, '2020-01-01T00:00:00.000Z', '2020-03-31T00:00:00.000Z',
                   'k', 'x', '/c', 1, 'baseline', '2020-01-01T00:00:00.000Z');",
            )
        })
        .await
        .unwrap();
        let got = ops
            .dispatch(&s, &req("catalogue.get", json!({})))
            .await
            .unwrap();
        assert_eq!(got["head"]["version"], "2020.1.1");
        assert_eq!(got["head"]["sequence"], 3);
        assert_eq!(got["head"]["expired"], true);
        assert_eq!(got["head"]["source"], "baseline");
    }

    /// `git.hooks.*` (E23-02): status, install and remove through the operations, audited;
    /// installing is refused in an untrusted repository.
    #[tokio::test(flavor = "multi_thread")]
    async fn git_hooks_install_and_remove_through_the_operations() {
        use crate::git::cli::{Repo, Trust};
        let t = crate::test_support::TempDir::new("ops-hooks");
        let git = match crate::git::detect(&crate::git::Search::system()).await {
            crate::git::Detection::Ready(g) => g,
            other => panic!("tests need Git 2.34+: {other:?}"),
        };
        let cli = GitCli::new(git.path.clone(), t.path().join("no-hooks")).unwrap();
        let state = Arc::new(GitState::new());
        state.set(crate::git::Detection::Ready(git));
        state.set_cli(cli.clone());
        let db = Arc::new(Database::open(t.path()).unwrap());
        crate::workspaces::ensure_default(&db).await.unwrap();
        let data = t.path().join("data");
        let ops = EngineOps::new(Lifecycle::new())
            .with_database(db.clone())
            .with_git(state)
            .with_data(data.clone());
        let s = session();
        let ws = ops
            .dispatch(&s, &req("workspace.list", json!({})))
            .await
            .unwrap()["workspaces"][0]["workspace_id"]
            .as_str()
            .unwrap()
            .to_owned();
        #[cfg(unix)]
        let base = t.path().canonicalize().unwrap();
        #[cfg(not(unix))]
        let base = t.path().to_path_buf();
        let repo = base.join("app");
        std::fs::create_dir_all(&repo).unwrap();
        cli.command(&Repo::new(&repo, Trust::Full), "init")
            .flag("-q")
            .writes()
            .run(&crate::cancel::CancelToken::new())
            .await
            .unwrap();
        let added = ops
            .dispatch(
                &s,
                &req(
                    "project.add",
                    json!({ "path": repo.to_string_lossy(), "workspace_id": ws }),
                ),
            )
            .await
            .unwrap();
        let id = added["project"]["project_id"].as_str().unwrap().to_owned();
        let in_project = |method: &str, input: Value| Call {
            meta: crate::registry::Meta {
                project_id: Some(id.clone()),
                ..Default::default()
            },
            ..req(method, input)
        };
        let valid = |v: &Value| {
            let errors = crate::validate::validate_ipc("GitHooksStatusResult", v);
            assert!(errors.is_empty(), "{errors:?}");
        };
        let state_of = |v: &Value, e: &str| {
            v["events"]
                .as_array()
                .unwrap()
                .iter()
                .find(|x| x["event"] == e)
                .unwrap()["state"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let st = ops
            .dispatch(&s, &in_project("git.hooks.status", json!({})))
            .await
            .unwrap();
        valid(&st);
        assert_eq!(st["trusted"], true);
        assert_eq!(state_of(&st, "post-commit"), "not_installed");
        assert_eq!(
            st["launcher"],
            crate::git::hooks::launcher_path(&data)
                .to_string_lossy()
                .as_ref()
        );

        let st = ops
            .dispatch(
                &s,
                &in_project(
                    "git.hooks.install",
                    json!({ "events": ["post-commit", "pre-push"] }),
                ),
            )
            .await
            .unwrap();
        valid(&st);
        assert_eq!(state_of(&st, "post-commit"), "installed");
        assert_eq!(state_of(&st, "pre-push"), "installed");
        assert_eq!(state_of(&st, "post-merge"), "not_installed");
        let hook = std::fs::read_to_string(repo.join(".git/hooks/post-commit")).unwrap();
        assert!(hook.contains("--event post-commit"));

        let st = ops
            .dispatch(
                &s,
                &in_project("git.hooks.remove", json!({ "events": ["pre-push"] })),
            )
            .await
            .unwrap();
        assert_eq!(state_of(&st, "pre-push"), "not_installed");
        assert!(!repo.join(".git/hooks/pre-push").exists());
        let actions: Vec<String> = db
            .read(|c| {
                let mut st = c.prepare("SELECT action FROM audit_logs ORDER BY seq")?;
                let rows = st
                    .query_map([], |r| r.get::<_, String>(0))?
                    .filter_map(Result::ok)
                    .filter(|a| a.starts_with("git.hooks."))
                    .collect();
                Ok(rows)
            })
            .await
            .unwrap();
        assert_eq!(actions, ["git.hooks.install", "git.hooks.remove"]);

        // An untrusted repository: status works, installing is refused.
        let ok = std::process::Command::new("git")
            .current_dir(&repo)
            .args(["config", "core.fsmonitor", "touch FSMONITOR-RAN"])
            .status()
            .unwrap();
        assert!(ok.success());
        let st = ops
            .dispatch(&s, &in_project("git.hooks.status", json!({})))
            .await
            .unwrap();
        assert_eq!(st["trusted"], false);
        let err = ops
            .dispatch(
                &s,
                &in_project("git.hooks.install", json!({ "events": ["post-merge"] })),
            )
            .await
            .unwrap_err();
        assert_eq!(err.data["code"], "GIT_REPO_UNTRUSTED");
        assert!(!repo.join(".git/hooks/post-merge").exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn git_commit_commits_the_written_files_and_offers_add_then_update() {
        use crate::git::cli::{Repo, Trust};
        let t = crate::test_support::TempDir::new("ops-commit");
        let git = match crate::git::detect(&crate::git::Search::system()).await {
            crate::git::Detection::Ready(g) => g,
            other => panic!("tests need Git 2.34+: {other:?}"),
        };
        let cli = GitCli::new(git.path.clone(), t.path().join("no-hooks")).unwrap();
        let state = Arc::new(GitState::new());
        state.set(crate::git::Detection::Ready(git));
        state.set_cli(cli.clone());
        let db = Arc::new(Database::open(t.path()).unwrap());
        crate::workspaces::ensure_default(&db).await.unwrap();
        let ops = EngineOps::new(Lifecycle::new())
            .with_database(db.clone())
            .with_git(state);
        let s = session();
        let ws = ops
            .dispatch(&s, &req("workspace.list", json!({})))
            .await
            .unwrap()["workspaces"][0]["workspace_id"]
            .as_str()
            .unwrap()
            .to_owned();
        #[cfg(unix)]
        let base = t.path().canonicalize().unwrap();
        #[cfg(not(unix))]
        let base = t.path().to_path_buf();
        let repo = base.join("app");
        std::fs::create_dir_all(&repo).unwrap();
        let token = crate::cancel::CancelToken::new();
        let full = Repo::new(&repo, Trust::Full);
        cli.command(&full, "init")
            .flag("-q")
            .writes()
            .run(&token)
            .await
            .unwrap();
        for (k, v) in [
            ("user.name", "Test"),
            ("user.email", "test@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            let ok = tokio::process::Command::new("git")
                .current_dir(&repo)
                .args(["config", k, v])
                .status()
                .await
                .unwrap();
            assert!(ok.success());
        }
        let added = ops
            .dispatch(
                &s,
                &req(
                    "project.add",
                    json!({ "path": repo.to_string_lossy(), "workspace_id": ws }),
                ),
            )
            .await
            .unwrap();
        let id = added["project"]["project_id"].as_str().unwrap().to_owned();
        let in_project = |method: &str, input: Value| Call {
            meta: crate::registry::Meta {
                project_id: Some(id.clone()),
                ..Default::default()
            },
            ..req(method, input)
        };
        let project = added["project"].clone();
        let project = project_row(&db, crate::ipc::secret::parse_uuid(&id).unwrap())
            .await
            .unwrap_or(project);

        let offer = ops.commit_offer(&project).await;
        assert_eq!(offer, json!({ "state": "ready", "message": ADD_MESSAGE }));

        std::fs::create_dir_all(repo.join(".veltrix")).unwrap();
        std::fs::write(repo.join(".veltrix/project.json"), "{}\n").unwrap();
        let r = ops
            .dispatch(
                &s,
                &in_project(
                    "git.commit",
                    json!({ "message": "Add VELTRIX configuration", "paths": [".veltrix/project.json"] }),
                ),
            )
            .await
            .unwrap();
        let sha = r["sha"].as_str().expect("a commit").to_owned();
        let head = cli
            .resolve(&full, &crate::git::cli::Rev::Head, &token)
            .await
            .unwrap();
        assert_eq!(head.as_str(), sha);
        assert_eq!(ops.commit_offer(&project).await["message"], UPDATE_MESSAGE);

        // Committing again: nothing changed, no commit.
        let r = ops
            .dispatch(
                &s,
                &in_project(
                    "git.commit",
                    json!({ "message": "Again", "paths": [".veltrix/project.json"] }),
                ),
            )
            .await
            .unwrap();
        assert_eq!(r["sha"], Value::Null);

        // Git's own folder is never a path to commit.
        let e = ops
            .dispatch(
                &s,
                &in_project(
                    "git.commit",
                    json!({ "message": "x", "paths": [".git/config"] }),
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "GIT_INVALID_PATH");
        let e = ops
            .dispatch(
                &s,
                &in_project(
                    "git.commit",
                    json!({ "message": "x", "paths": ["../out.txt"] }),
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "GIT_INVALID_PATH");

        // Audited once, for the one commit.
        let q = audit::Query {
            action_prefix: Some("git.commit".into()),
            limit: 10,
            ..Default::default()
        };
        let commits = db.read(move |c| audit::query(c, &q)).await.unwrap();
        assert_eq!(commits.len(), 1);
    }

    /// A job that writes a few lines, one of them holding a secret it protected.
    struct Talker;

    impl crate::jobs::JobRunner for Talker {
        fn kind(&self) -> &'static str {
            "t.talker"
        }
        fn resources(&self, _: &crate::jobs::Submission) -> Vec<crate::jobs::Resource> {
            vec![]
        }
        fn run(&self, ctx: crate::jobs::JobContext) -> crate::jobs::JobFuture {
            Box::pin(async move {
                use crate::joblogs::Stream;
                ctx.protect(
                    "API_TOKEN",
                    &secrecy::SecretString::from("tok_9f8e7d6c5b4a".to_owned()),
                );
                ctx.log(Stream::System, Some("build"), "build: started");
                ctx.log(
                    Stream::Stdout,
                    Some("build"),
                    "\u{1b}[32mok\u{1b}[0m using tok_9f8e7d6c5b4a",
                );
                ctx.log(Stream::Stderr, Some("build"), "warning: careful");
                Ok(json!({}))
            })
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn logs_export_writes_a_masked_text_file_once() {
        let t = crate::test_support::TempDir::new("ops-logs-export");
        let db = Arc::new(Database::open(t.path()).unwrap());
        let l = Lifecycle::new();
        l.mark_ready();
        let masking = crate::masking::Masking::new();
        let logs =
            crate::joblogs::JobLogs::new(t.path(), Arc::clone(&db), Arc::clone(&masking) as _)
                .unwrap();
        let bus = EventBus::with_sources("e".into(), vec![Arc::clone(&logs) as _]);
        bus.set_log_sink(Arc::clone(&logs) as _);
        let jobs = crate::jobs::Scheduler::new(
            Arc::clone(&db),
            Arc::clone(&l),
            Some(Arc::clone(&bus)),
            vec![Arc::new(Talker)],
            crate::jobs::Limits::default(),
        );
        jobs.attach_logs(Arc::clone(&logs));
        let ops = EngineOps::new(l)
            .with_database(db.clone())
            .with_events(Arc::clone(&bus))
            .with_jobs(Arc::clone(&jobs));
        let id = [7u8; 16];
        jobs.submit(crate::jobs::Submission::new(id, "t.talker", Map::new()))
            .await
            .unwrap();
        for _ in 0..200 {
            if jobs.get(id).await.unwrap().unwrap()["finished_at"].is_string() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        bus.flush_logs();
        let path = t.path().join("out").join("build.log");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let input = json!({ "job_id": crate::ipc::secret::uuid_string(&id), "path": path.to_string_lossy() });
        let r = ops
            .dispatch(&session(), &req("logs.export", input.clone()))
            .await
            .unwrap();
        assert!(
            crate::validate::validate_ipc("LogsExportResult", &r).is_empty(),
            "{r:#}"
        );
        assert_eq!(r["lines"], 3);
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text}");
        assert!(
            lines[0].ends_with(" system [build] build: started"),
            "{text}"
        );
        assert!(
            lines[2].ends_with(" stderr [build] warning: careful"),
            "{text}"
        );
        assert!(!text.contains("tok_9f8e7d6c5b4a"), "{text}");
        // Never over an existing file; only absolute paths.
        let again = ops.dispatch(&session(), &req("logs.export", input)).await;
        assert!(again.is_err());
        let e = ops
            .dispatch(
                &session(),
                &req(
                    "logs.export",
                    json!({ "job_id": crate::ipc::secret::uuid_string(&id), "path": "rel.log" }),
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(e.code, -32602);
    }

    /// Releases through the operations (E28-01): list, one record, and its SBOM exported to a
    /// new file once; unknown releases and missing SBOMs are refused.
    #[tokio::test]
    async fn releases_through_the_operations() {
        let t = crate::test_support::TempDir::new("ops-releases");
        let db = Arc::new(Database::open(t.path()).unwrap());
        let sbom = t.path().join("sbom.cdx.json");
        std::fs::write(&sbom, br#"{"bomFormat":"CycloneDX"}"#).unwrap();
        crate::releases::tests::seed(&db, Some(&sbom)).await;
        let l = Lifecycle::new();
        l.mark_ready();
        let ops = EngineOps::new(l).with_database(Arc::clone(&db));
        let s = session();
        let id = crate::ipc::secret::uuid_string(&[9u8; 16]);
        let call = |method: &str, input: Value| Call {
            meta: crate::registry::Meta {
                project_id: Some(id.clone()),
                ..Default::default()
            },
            ..req(method, input)
        };
        let list = ops
            .handle(&s, &call("release.list", json!({})))
            .await
            .unwrap();
        assert!(
            crate::validate::validate_ipc("ReleaseListResult", &list).is_empty(),
            "{list:#}"
        );
        assert_eq!(list["releases"].as_array().unwrap().len(), 3);
        assert_eq!(list["releases"][0]["live"], json!([]));

        let got = ops
            .handle(
                &s,
                &call("release.get", json!({ "rid": "20261229-100000-cccccccc" })),
            )
            .await
            .unwrap();
        assert!(
            crate::validate::validate_ipc("ReleaseGetResult", &got).is_empty(),
            "{got:#}"
        );
        let r = &got["release"];
        assert_eq!(r["previous"]["rid"], "20261229-090000-aaaaaaaa");
        assert_eq!(r["dependencies"].as_array().unwrap().len(), 4);
        assert_eq!(r["deployments"], json!([]));
        let e = ops
            .handle(
                &s,
                &call("release.get", json!({ "rid": "20261229-000000-00000000" })),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "RELEASE_NOT_FOUND", "{e:?}");
        let e = ops
            .handle(&s, &call("release.get", json!({ "rid": "../x" })))
            .await
            .unwrap_err();
        assert_eq!(e.code, -32602);

        // The SBOM, to a new file only.
        let out = t.path().join("out.cdx.json");
        let input = json!({ "rid": "20261229-100000-cccccccc", "path": out.to_string_lossy() });
        let r = ops
            .handle(&s, &call("release.sbom.export", input.clone()))
            .await
            .unwrap();
        assert!(
            crate::validate::validate_ipc("ReleaseSbomExportResult", &r).is_empty(),
            "{r:#}"
        );
        assert_eq!(std::fs::read(&out).unwrap(), std::fs::read(&sbom).unwrap());
        assert!(
            ops.handle(&s, &call("release.sbom.export", input))
                .await
                .is_err(),
            "never overwritten"
        );
        let e = ops
            .handle(
                &s,
                &call(
                    "release.sbom.export",
                    json!({ "rid": "20261229-090000-aaaaaaaa", "path": t.path().join("o2").to_string_lossy() }),
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "RELEASE_SBOM_UNAVAILABLE", "{e:?}");
    }

    /// E29-01: `deployment.*` through the operations, before any method has steps.
    #[tokio::test]
    async fn deployments_through_the_operations() {
        let t = crate::test_support::TempDir::new("ops-deploy");
        let db = Arc::new(Database::open(t.path()).unwrap());
        crate::releases::tests::seed(&db, None).await;
        let repo = t.path().join("repo");
        std::fs::create_dir_all(repo.join(".veltrix/environments")).unwrap();
        std::fs::write(
            repo.join(".veltrix/environments/staging.json"),
            json!({ "schema_version": 1, "name": "staging", "kind": "staging", "target": "web-1", "deploy": { "method": "compose" } }).to_string(),
        )
        .unwrap();
        let path = repo.to_string_lossy().into_owned();
        db.write(move |tx| {
            tx.execute("UPDATE repositories SET path = ?1", [&path])
                .map(drop)
        })
        .await
        .unwrap();
        let l = Lifecycle::new();
        l.mark_ready();
        let ops = EngineOps::new(l).with_database(Arc::clone(&db));
        let s = session();
        let id = crate::ipc::secret::uuid_string(&[9u8; 16]);
        let call = |method: &str, input: Value| Call {
            meta: crate::registry::Meta {
                project_id: Some(id.clone()),
                ..Default::default()
            },
            ..req(method, input)
        };
        let rid = "20261229-100000-cccccccc";
        let e = ops
            .handle(
                &s,
                &call(
                    "deployment.start",
                    json!({ "rid": rid, "environment": "staging" }),
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "DEPLOY_METHOD_NOT_READY", "{e:?}");
        let e = ops
            .handle(
                &s,
                &call(
                    "deployment.start",
                    json!({ "rid": "20261229-000000-00000000", "environment": "staging" }),
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "RELEASE_NOT_FOUND");
        let list = ops
            .handle(&s, &call("deployment.list", json!({})))
            .await
            .unwrap();
        assert!(
            crate::validate::validate_ipc("DeploymentListResult", &list).is_empty(),
            "{list:#}"
        );
        assert_eq!(list["deployments"], json!([]));
        let missing = crate::ipc::secret::uuid_string(&[1u8; 16]);
        let e = ops
            .handle(
                &s,
                &call("deployment.get", json!({ "deployment_id": missing })),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "DEPLOY_NOT_FOUND");
        let e = ops
            .handle(
                &s,
                &call("deployment.reject", json!({ "deployment_id": missing })),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "DEPLOY_NOT_FOUND");
        // Taking over a stale lock: refused for an unknown deployment (before any dialog).
        let e = ops
            .handle(
                &s,
                &call(
                    "deployment.lock.takeover",
                    json!({ "deployment_id": missing }),
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "DEPLOY_NOT_FOUND");
        // environment.list marks rows of files that are gone.
        crate::deploy::environment_row(&db, [9u8; 16], "old", "testing")
            .await
            .unwrap();
        ops.handle(&s, &call("environment.list", json!({})))
            .await
            .unwrap();
        let removed: bool = db
            .read(|c| {
                c.query_row(
                    "SELECT removed_at IS NOT NULL FROM environments WHERE name = 'old'",
                    [],
                    |r| r.get(0),
                )
            })
            .await
            .unwrap();
        assert!(removed);
    }

    /// E28-02: what `release.transfer` refuses before it starts a job.
    #[tokio::test]
    async fn a_transfer_is_refused_when_it_cant_work() {
        let t = crate::test_support::TempDir::new("ops-transfer");
        let db = Arc::new(Database::open(t.path()).unwrap());
        crate::releases::tests::seed(&db, None).await;
        let repo = t.path().join("repo");
        let envs = repo.join(".veltrix/environments");
        std::fs::create_dir_all(&envs).unwrap();
        for (name, target, method) in [
            ("staging", "web-1", "compose"),
            ("qa", "web-2", "compose"),
            ("site", "web-2", "static"),
            ("ghost", "nowhere", "compose"),
        ] {
            std::fs::write(
                envs.join(format!("{name}.json")),
                json!({ "schema_version": 1, "name": name, "kind": "staging", "target": target, "deploy": { "method": method } }).to_string(),
            )
            .unwrap();
        }
        let path = repo.to_string_lossy().into_owned();
        db.write(move |tx| {
            tx.execute("UPDATE repositories SET path = ?1", [&path])?;
            tx.execute("INSERT INTO servers (id, label, host, port, arch, created_at) VALUES (?1, 'web-1', '203.0.113.5', 22, 'arm64', 't')", [[1u8; 16].as_slice()])?;
            tx.execute("INSERT INTO servers (id, label, host, port, arch, created_at) VALUES (?1, 'web-2', '203.0.113.6', 22, 'x86_64', 't')", [[2u8; 16].as_slice()])?;
            Ok(())
        })
        .await
        .unwrap();
        let l = Lifecycle::new();
        l.mark_ready();
        let ops = EngineOps::new(l).with_database(Arc::clone(&db));
        let s = session();
        let id = crate::ipc::secret::uuid_string(&[9u8; 16]);
        let refused = |rid: &str, env: &str| {
            let call = Call {
                meta: crate::registry::Meta {
                    project_id: Some(id.clone()),
                    ..Default::default()
                },
                ..req(
                    "release.transfer",
                    json!({ "rid": rid, "environment": env }),
                )
            };
            let (ops, s) = (&ops, &s);
            async move { ops.handle(s, &call).await.unwrap_err() }
        };
        let rid = "20261229-100000-cccccccc";
        assert_eq!(
            refused("20261229-000000-00000000", "staging").await.data["code"],
            "RELEASE_NOT_FOUND"
        );
        assert_eq!(
            refused(rid, "site").await.data["code"],
            "TRANSFER_UNSUPPORTED"
        );
        assert_eq!(
            refused(rid, "ghost").await.data["code"],
            "ENVIRONMENT_TARGET_UNBOUND"
        );
        // Built for linux/amd64; web-1 is arm64.
        let e = refused(rid, "staging").await;
        assert_eq!(e.data["code"], "TRANSFER_PLATFORM_MISMATCH", "{e:?}");
        // web-2 matches, but has no deploy key yet.
        assert_eq!(refused(rid, "qa").await.data["code"], "SERVER_KEY_MISSING");
        assert_eq!(
            refused(rid, "missing").await.data["code"],
            "VALIDATION_CONFIG_INVALID"
        );
        assert_eq!(refused(rid, "Bad Name").await.code, -32602);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn environments_are_listed_saved_and_their_targets_bound() {
        use crate::git::cli::{Repo, Trust};
        let t = crate::test_support::TempDir::new("ops-environments");
        let git = match crate::git::detect(&crate::git::Search::system()).await {
            crate::git::Detection::Ready(g) => g,
            other => panic!("tests need Git 2.34+: {other:?}"),
        };
        let cli = GitCli::new(git.path.clone(), t.path().join("no-hooks")).unwrap();
        let state = Arc::new(GitState::new());
        state.set(crate::git::Detection::Ready(git));
        state.set_cli(cli.clone());
        let db = Arc::new(Database::open(t.path()).unwrap());
        crate::workspaces::ensure_default(&db).await.unwrap();
        let l = Lifecycle::new();
        l.mark_ready();
        let keys = crate::vault::FileKeyStore::new(t.path().join("test-vault.key"));
        let vault = Arc::new(VaultState::Ready(
            crate::vault::Vault::open(t.path(), &keys).unwrap(),
        ));
        let ops = EngineOps::new(l)
            .with_database(db.clone())
            .with_git(state)
            .with_vault(vault);
        let s = session();
        let ws = ops
            .dispatch(&s, &req("workspace.list", json!({})))
            .await
            .unwrap()["workspaces"][0]["workspace_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let repo = t.path().join("app");
        std::fs::create_dir_all(&repo).unwrap();
        cli.command(&Repo::new(&repo, Trust::Full), "init")
            .flag("-q")
            .writes()
            .run(&crate::cancel::CancelToken::new())
            .await
            .unwrap();
        let examples = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../schemas/veltrix/v1/examples/laravel");
        std::fs::create_dir_all(repo.join(".veltrix/environments")).unwrap();
        for f in [
            "project.json",
            "dependencies.json",
            "pipeline.json",
            "templates.lock",
        ] {
            std::fs::copy(examples.join(f), repo.join(".veltrix").join(f)).unwrap();
        }
        for f in ["staging.json", "production.json"] {
            std::fs::copy(
                examples.join("environments").join(f),
                repo.join(".veltrix/environments").join(f),
            )
            .unwrap();
        }
        let added = ops
            .dispatch(
                &s,
                &req(
                    "project.add",
                    json!({ "path": repo.to_string_lossy(), "workspace_id": ws }),
                ),
            )
            .await
            .unwrap();
        let id = added["project"]["project_id"].as_str().unwrap().to_owned();
        let pid = crate::ipc::secret::parse_uuid(&id).unwrap();
        let call = |method: &str, input: Value, token: Option<&str>| Call {
            meta: crate::registry::Meta {
                project_id: Some(id.clone()),
                confirmation_token: token.map(str::to_owned),
                ..Default::default()
            },
            ..req(method, input)
        };
        let project = crate::projects::get_one(&db, pid).await.unwrap().unwrap();
        let status = ops
            .check_config(pid, &project, &repo, None)
            .await
            .unwrap()
            .unwrap();
        let review = crate::config::sensitive::review(&db, pid, &status)
            .await
            .unwrap()
            .unwrap();
        crate::config::sensitive::approve(&db, pid, &review, None, crate::catalogue::now())
            .await
            .unwrap();

        // Listed by kind: production first; no server has their target labels here.
        let list = ops
            .handle(&s, &call("environment.list", json!({}), None))
            .await
            .unwrap();
        assert!(
            crate::validate::validate_ipc("EnvironmentListResult", &list).is_empty(),
            "{list:#}"
        );
        let names: Vec<_> = list["environments"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["production", "staging"]);
        assert_eq!(list["environments"][1]["target"], "staging-vps");
        assert_eq!(
            list["environments"][1]["domains"],
            json!(["staging.example.com"])
        );
        assert_eq!(list["environments"][1]["server"], Value::Null);

        // One file, with its kind's default policies.
        let get = ops
            .handle(
                &s,
                &call("environment.get", json!({ "name": "staging" }), None),
            )
            .await
            .unwrap();
        assert!(
            crate::validate::validate_ipc("EnvironmentGetResult", &get).is_empty(),
            "{get:#}"
        );
        assert_eq!(get["state"], "present");
        assert_eq!(get["defaults"]["tests_not_run"], "warn");
        let missing = ops
            .handle(&s, &call("environment.get", json!({ "name": "qa" }), None))
            .await
            .unwrap();
        assert_eq!(missing["state"], "missing");
        let e = ops
            .handle(
                &s,
                &call("environment.get", json!({ "name": "../x" }), None),
            )
            .await
            .unwrap_err();
        assert_eq!(e.code, -32602, "{e:?}");

        // A new environment (base null); its name must match the file's.
        let qa = json!({ "schema_version": 1, "name": "qa", "kind": "testing", "target": "qa-box",
                         "deploy": { "method": "compose" } });
        let v = ops
            .handle(
                &s,
                &call(
                    "environment.validate",
                    json!({ "name": "qa", "environment": qa }),
                    None,
                ),
            )
            .await
            .unwrap();
        assert_eq!(v["valid"], true, "{v:#}");
        let mut wrong = qa.clone();
        wrong["name"] = json!("other");
        let v = ops
            .handle(
                &s,
                &call(
                    "environment.validate",
                    json!({ "name": "qa", "environment": wrong }),
                    None,
                ),
            )
            .await
            .unwrap();
        assert_eq!(v["valid"], false);
        let input = json!({ "name": "qa", "environment": qa, "base": null });
        let r = match ops
            .handle(&s, &call("environment.save", input.clone(), None))
            .await
        {
            Ok(r) => r,
            Err(e) => {
                assert_eq!(e.data["code"], "CONFIRM_REQUIRED", "{e:?}");
                let challenge = e.data["details"]["challenge_id"]
                    .as_str()
                    .unwrap()
                    .to_owned();
                let token = approve(&ops, "approval.confirm", &challenge).await.unwrap()
                    ["confirmation_token"]
                    .as_str()
                    .unwrap()
                    .to_owned();
                ops.handle(&s, &call("environment.save", input, Some(&token)))
                    .await
                    .unwrap()
            }
        };
        assert!(
            crate::validate::validate_ipc("EnvironmentSaveResult", &r).is_empty(),
            "{r:#}"
        );
        assert_eq!(r["written"], json!([".veltrix/environments/qa.json"]));
        assert!(repo.join(".veltrix/environments/qa.json").exists());
        // Saving it as new again: it exists now, so the draft's base is stale.
        let e = ops
            .handle(
                &s,
                &call(
                    "environment.save",
                    json!({ "name": "qa", "environment": qa, "base": null }),
                    None,
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "VALIDATION_CONFIG_DRIFT", "{e:?}");
        // Never an invalid one.
        let e = ops
            .handle(
                &s,
                &call(
                    "environment.save",
                    json!({ "name": "qa", "environment": wrong, "base": qa }),
                    None,
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "VALIDATION_CONFIG_INVALID", "{e:?}");

        // Binding the staging target to a server: confirmed natively, naming the server.
        db.write(|tx| {
            tx.execute(
                "INSERT INTO servers (id, label, host, admin_user, created_at) VALUES (?1, 'web-9', '203.0.113.9', 'root', 't')",
                [[5u8; 16].as_slice()],
            )
            .map(drop)
        })
        .await
        .unwrap();
        let server = crate::ipc::secret::uuid_string(&[5u8; 16]);
        let input = json!({ "target": "staging-vps", "server_id": server });
        let e = ops
            .handle(&s, &call("environment.target.bind", input.clone(), None))
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "CONFIRM_REQUIRED", "{e:?}");
        let summary = e.data["details"]["summary"].as_str().unwrap();
        assert!(
            summary.contains("web-9") && summary.contains("203.0.113.9"),
            "{summary}"
        );
        let challenge = e.data["details"]["challenge_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let token =
            approve(&ops, "approval.confirm", &challenge).await.unwrap()["confirmation_token"]
                .as_str()
                .unwrap()
                .to_owned();
        let r = ops
            .handle(&s, &call("environment.target.bind", input, Some(&token)))
            .await
            .unwrap();
        assert!(
            crate::validate::validate_ipc("EnvironmentTargetBindResult", &r).is_empty(),
            "{r:#}"
        );
        assert_eq!(r["server"]["label"], "web-9");
        assert_eq!(r["server"]["how"], "bound");
        let list = ops
            .handle(&s, &call("environment.list", json!({}), None))
            .await
            .unwrap();
        let staging = list["environments"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["name"] == "staging")
            .unwrap()
            .clone();
        assert_eq!(staging["server"]["label"], "web-9");
        assert_eq!(staging["server"]["ready"], Value::Null, "not inspected");
        // `local` is this computer: it can't be bound.
        let e = ops
            .handle(
                &s,
                &call(
                    "environment.target.bind",
                    json!({ "target": "local", "server_id": server }),
                    None,
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(e.code, -32602, "{e:?}");

        // Secrets (E27-02). Pipeline and testing environments: no dialog.
        let set = |input: Value, token: Option<&str>| call("secret.set", input, token);
        let r = ops
            .handle(
                &s,
                &set(
                    json!({ "scope": "pipeline", "name": "API_TOKEN", "value": "tok-1" }),
                    None,
                ),
            )
            .await
            .unwrap();
        assert!(
            crate::validate::validate_ipc("SecretSetResult", &r).is_empty(),
            "{r:#}"
        );
        assert_eq!(
            r,
            json!({ "name": "API_TOKEN", "version": 1, "replaced": false, "generated": false })
        );
        let r = ops
            .handle(
                &s,
                &set(
                    json!({ "scope": "pipeline", "name": "API_TOKEN", "value": "tok-2" }),
                    None,
                ),
            )
            .await
            .unwrap();
        assert_eq!(
            (r["version"].clone(), r["replaced"].clone()),
            (json!(2), json!(true))
        );
        ops.handle(
            &s,
            &set(json!({ "scope": "environment", "environment": "qa", "name": "MAIL_PASSWORD", "value": "m" }), None),
        )
        .await
        .unwrap();
        let listed = ops
            .handle(
                &s,
                &call("secret.list", json!({ "scope": "pipeline" }), None),
            )
            .await
            .unwrap();
        assert_eq!(listed["secrets"][0]["name"], "API_TOKEN");
        assert_eq!(listed["secrets"][0]["version"], 2);
        assert!(!listed.to_string().contains("tok-"), "never a value");
        // Generated in the engine (E27-06): never returned.
        let r = ops
            .handle(
                &s,
                &set(
                    json!({ "scope": "pipeline", "name": "WEBHOOK_SECRET", "generate": true }),
                    None,
                ),
            )
            .await
            .unwrap();
        assert!(
            crate::validate::validate_ipc("SecretSetResult", &r).is_empty(),
            "{r:#}"
        );
        assert_eq!(
            r,
            json!({ "name": "WEBHOOK_SECRET", "version": 1, "replaced": false, "generated": true })
        );
        let e = ops
            .handle(
                &s,
                &set(
                    json!({ "scope": "pipeline", "name": "X", "value": "v", "generate": true }),
                    None,
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(e.code, -32602, "{e:?}");
        // Bad names and empty values are refused before anything is stored.
        for bad in [
            json!({ "scope": "pipeline", "name": "lower", "value": "x" }),
            json!({ "scope": "pipeline", "name": "OK", "value": "" }),
            json!({ "scope": "environment", "name": "OK", "value": "x" }),
        ] {
            let e = ops.handle(&s, &set(bad.clone(), None)).await.unwrap_err();
            assert_eq!(e.code, -32602, "{bad}: {e:?}");
        }

        // Staging: confirmed natively, naming the secret and environment, never the value.
        let input = json!({ "scope": "environment", "environment": "staging", "name": "DB_PASSWORD", "value": "s3cr3t-value" });
        let e = ops.handle(&s, &set(input.clone(), None)).await.unwrap_err();
        assert_eq!(e.data["code"], "CONFIRM_REQUIRED", "{e:?}");
        let summary = e.data["details"]["summary"].as_str().unwrap();
        assert!(
            summary.contains("DB_PASSWORD") && summary.contains("staging"),
            "{summary}"
        );
        assert!(!format!("{e:?}").contains("s3cr3t-value"));
        let challenge = e.data["details"]["challenge_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let token =
            approve(&ops, "approval.confirm", &challenge).await.unwrap()["confirmation_token"]
                .as_str()
                .unwrap()
                .to_owned();
        ops.handle(&s, &set(input, Some(&token))).await.unwrap();
        // Deleting there asks too; deleting a pipeline secret doesn't.
        let del =
            json!({ "scope": "environment", "environment": "staging", "name": "DB_PASSWORD" });
        let e = ops
            .handle(&s, &call("secret.delete", del, None))
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "CONFIRM_REQUIRED", "{e:?}");
        let r = ops
            .handle(
                &s,
                &call(
                    "secret.delete",
                    json!({ "scope": "pipeline", "name": "API_TOKEN" }),
                    None,
                ),
            )
            .await
            .unwrap();
        assert!(
            crate::validate::validate_ipc("SecretDeleteResult", &r).is_empty(),
            "{r:#}"
        );
        assert_eq!(r["deleted"], true);
        let listed = ops
            .handle(
                &s,
                &call("secret.list", json!({ "scope": "pipeline" }), None),
            )
            .await
            .unwrap();
        let names: Vec<_> = listed["secrets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["name"].clone())
            .collect();
        assert_eq!(names, [json!("WEBHOOK_SECRET")]);
        // Audited by name and version; no value anywhere in the audit log or the database.
        let audit: Vec<String> = db
            .read(|c| {
                let mut st = c.prepare("SELECT action || ' ' || data FROM audit_logs WHERE action LIKE 'secret.%' ORDER BY seq")?;
                st.query_map([], |r| r.get::<_, String>(0))?.collect()
            })
            .await
            .unwrap();
        assert_eq!(audit.len(), 6, "{audit:#?}");
        assert!(audit[0].starts_with("secret.write"));
        assert!(
            audit
                .iter()
                .all(|a| !a.contains("tok-") && !a.contains("s3cr3t"))
        );
        // Compared (E27-04): staging against production, names only.
        let c = ops
            .handle(
                &s,
                &call(
                    "environment.compare",
                    json!({ "a": "staging", "b": "production" }),
                    None,
                ),
            )
            .await
            .unwrap();
        assert!(
            crate::validate::validate_ipc("EnvironmentCompareResult", &c).is_empty(),
            "{c:#}"
        );
        assert!(!c.to_string().contains("s3cr3t"));
        let e = ops
            .handle(
                &s,
                &call(
                    "environment.compare",
                    json!({ "a": "staging", "b": "nowhere" }),
                    None,
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(e.code, -32602, "{e:?}");
        // Nor in any file the engine wrote (the vault holds it encrypted).
        for f in std::fs::read_dir(t.path()).unwrap().flatten() {
            if f.file_type().unwrap().is_file() {
                let bytes = std::fs::read(f.path()).unwrap();
                assert!(
                    !bytes.windows(12).any(|w| w == b"s3cr3t-value"),
                    "{:?} holds the value",
                    f.path()
                );
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn pipeline_save_writes_confirms_sensitive_changes_and_refuses_drift() {
        use crate::git::cli::{Repo, Trust};
        let t = crate::test_support::TempDir::new("ops-pipeline-save");
        let git = match crate::git::detect(&crate::git::Search::system()).await {
            crate::git::Detection::Ready(g) => g,
            other => panic!("tests need Git 2.34+: {other:?}"),
        };
        let cli = GitCli::new(git.path.clone(), t.path().join("no-hooks")).unwrap();
        let state = Arc::new(GitState::new());
        state.set(crate::git::Detection::Ready(git));
        state.set_cli(cli.clone());
        let db = Arc::new(Database::open(t.path()).unwrap());
        crate::workspaces::ensure_default(&db).await.unwrap();
        let l = Lifecycle::new();
        l.mark_ready();
        let ops = EngineOps::new(l).with_database(db.clone()).with_git(state);
        let s = session();
        let ws = ops
            .dispatch(&s, &req("workspace.list", json!({})))
            .await
            .unwrap()["workspaces"][0]["workspace_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let repo = t.path().join("app");
        std::fs::create_dir_all(&repo).unwrap();
        cli.command(&Repo::new(&repo, Trust::Full), "init")
            .flag("-q")
            .writes()
            .run(&crate::cancel::CancelToken::new())
            .await
            .unwrap();
        let examples = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../schemas/veltrix/v1/examples/laravel");
        std::fs::create_dir_all(repo.join(".veltrix/environments")).unwrap();
        for f in [
            "project.json",
            "dependencies.json",
            "pipeline.json",
            "templates.lock",
        ] {
            std::fs::copy(examples.join(f), repo.join(".veltrix").join(f)).unwrap();
        }
        for f in ["staging.json", "production.json"] {
            std::fs::copy(
                examples.join("environments").join(f),
                repo.join(".veltrix/environments").join(f),
            )
            .unwrap();
        }
        let added = ops
            .dispatch(
                &s,
                &req(
                    "project.add",
                    json!({ "path": repo.to_string_lossy(), "workspace_id": ws }),
                ),
            )
            .await
            .unwrap();
        let id = added["project"]["project_id"].as_str().unwrap().to_owned();
        let pid = crate::ipc::secret::parse_uuid(&id).unwrap();
        let call = |method: &str, input: Value, token: Option<&str>| Call {
            meta: crate::registry::Meta {
                project_id: Some(id.clone()),
                confirmation_token: token.map(str::to_owned),
                ..Default::default()
            },
            ..req(method, input)
        };
        // The example as the approved configuration.
        let project = crate::projects::get_one(&db, pid).await.unwrap().unwrap();
        let status = ops
            .check_config(pid, &project, &repo, None)
            .await
            .unwrap()
            .unwrap();
        let review = crate::config::sensitive::review(&db, pid, &status)
            .await
            .unwrap()
            .unwrap();
        crate::config::sensitive::approve(&db, pid, &review, None, crate::catalogue::now())
            .await
            .unwrap();
        let file = || -> Value {
            serde_json::from_slice(&std::fs::read(repo.join(".veltrix/pipeline.json")).unwrap())
                .unwrap()
        };
        let base = file();

        // Not sensitive: saved without a dialog, with the layout file; approved.
        let mut edited = base.clone();
        edited["stages"][0]["name"] = json!("Install everything");
        let r = ops
            .handle(
                &s,
                &call(
                    "pipeline.save",
                    json!({ "pipeline": edited, "base": base,
                            "layout": { "nodes": { "install": { "x": 0.4, "y": 10 } } } }),
                    None,
                ),
            )
            .await
            .unwrap();
        assert!(
            crate::validate::validate_ipc("PipelineSaveResult", &r).is_empty(),
            "{r:#}"
        );
        assert_eq!(
            r["written"],
            json!([".veltrix/pipeline.json", ".veltrix/ui/pipeline.layout.json"])
        );
        assert_eq!(r["approved_changes"], 0);
        assert_eq!(file()["stages"][0]["name"], "Install everything");
        let text = std::fs::read_to_string(repo.join(".veltrix/pipeline.json")).unwrap();
        assert!(text.ends_with("}\n"), "canonical text");
        assert_eq!(
            std::fs::read_to_string(repo.join(".veltrix/ui/pipeline.layout.json")).unwrap(),
            "{\n  \"schema_version\": 1,\n  \"nodes\": {\n    \"install\": {\n      \"x\": 0,\n      \"y\": 10\n    }\n  }\n}\n"
        );
        assert_eq!(
            crate::config::sensitive::approved_hash(&db, pid)
                .await
                .unwrap()
                .as_deref(),
            r["config_hash"].as_str()
        );
        // Again: nothing to write.
        let again = ops
            .handle(
                &s,
                &call(
                    "pipeline.save",
                    json!({ "pipeline": edited, "base": edited }),
                    None,
                ),
            )
            .await
            .unwrap();
        assert_eq!(again["written"], json!([]));

        // Changed on disk since the draft started: refused unless overwritten.
        let mut mine = edited.clone();
        mine["stages"][0]["name"] = json!("Mine");
        let e = ops
            .handle(
                &s,
                &call(
                    "pipeline.save",
                    json!({ "pipeline": mine, "base": base }),
                    None,
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "VALIDATION_CONFIG_DRIFT", "{e:?}");
        assert_eq!(e.data["details"]["reason"], "changed_on_disk");
        assert_eq!(file()["stages"][0]["name"], "Install everything");
        ops.handle(
            &s,
            &call(
                "pipeline.save",
                json!({ "pipeline": mine, "base": base, "overwrite": true }),
                None,
            ),
        )
        .await
        .unwrap();
        assert_eq!(file()["stages"][0]["name"], "Mine");

        // Never an invalid one.
        let mut bad = mine.clone();
        bad["stages"][1]["depends_on"] = json!(["nowhere"]);
        let e = ops
            .handle(
                &s,
                &call(
                    "pipeline.save",
                    json!({ "pipeline": bad, "base": mine }),
                    None,
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "VALIDATION_CONFIG_INVALID", "{e:?}");
        assert!(!e.data["details"]["findings"].as_array().unwrap().is_empty());
        assert_eq!(file(), mine);

        // Sensitive: a new pipeline secret is confirmed natively, then approved.
        let mut secret = mine.clone();
        let mut list = secret["secrets"].as_array().cloned().unwrap_or_default();
        list.push(json!({ "name": "NEW_TOKEN" }));
        secret["secrets"] = json!(list);
        let input = json!({ "pipeline": secret, "base": mine });
        let e = ops
            .handle(&s, &call("pipeline.save", input.clone(), None))
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "CONFIRM_REQUIRED", "{e:?}");
        let summary = e.data["details"]["summary"].as_str().unwrap();
        assert!(summary.contains("NEW_TOKEN"), "{summary}");
        assert_eq!(file(), mine, "nothing written before the confirmation");
        let challenge = e.data["details"]["challenge_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let token =
            approve(&ops, "approval.confirm", &challenge).await.unwrap()["confirmation_token"]
                .as_str()
                .unwrap()
                .to_owned();
        let r = ops
            .handle(&s, &call("pipeline.save", input, Some(&token)))
            .await
            .unwrap();
        assert!(r["approved_changes"].as_u64().unwrap() >= 1, "{r:#}");
        assert_eq!(
            crate::config::sensitive::approved_hash(&db, pid)
                .await
                .unwrap()
                .as_deref(),
            r["config_hash"].as_str()
        );
        assert!(file()["secrets"].to_string().contains("NEW_TOKEN"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn pipeline_get_reads_the_working_pipeline() {
        use crate::git::cli::{Repo, Trust};
        let t = crate::test_support::TempDir::new("ops-pipeline-get");
        let git = match crate::git::detect(&crate::git::Search::system()).await {
            crate::git::Detection::Ready(g) => g,
            other => panic!("tests need Git 2.34+: {other:?}"),
        };
        let cli = GitCli::new(git.path.clone(), t.path().join("no-hooks")).unwrap();
        let state = Arc::new(GitState::new());
        state.set(crate::git::Detection::Ready(git));
        state.set_cli(cli.clone());
        let db = Arc::new(Database::open(t.path()).unwrap());
        crate::workspaces::ensure_default(&db).await.unwrap();
        let ops = EngineOps::new(Lifecycle::new())
            .with_database(db.clone())
            .with_git(state);
        let s = session();
        let ws = ops
            .dispatch(&s, &req("workspace.list", json!({})))
            .await
            .unwrap()["workspaces"][0]["workspace_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let repo = t.path().join("app");
        std::fs::create_dir_all(&repo).unwrap();
        cli.command(&Repo::new(&repo, Trust::Full), "init")
            .flag("-q")
            .writes()
            .run(&crate::cancel::CancelToken::new())
            .await
            .unwrap();
        let added = ops
            .dispatch(
                &s,
                &req(
                    "project.add",
                    json!({ "path": repo.to_string_lossy(), "workspace_id": ws }),
                ),
            )
            .await
            .unwrap();
        let id = added["project"]["project_id"].as_str().unwrap().to_owned();
        let get = || async {
            let r = ops
                .dispatch(
                    &s,
                    &Call {
                        meta: crate::registry::Meta {
                            project_id: Some(id.clone()),
                            ..Default::default()
                        },
                        ..req("pipeline.get", json!({}))
                    },
                )
                .await
                .unwrap();
            assert!(
                crate::validate::validate_ipc("PipelineGetResult", &r).is_empty(),
                "{r:#}"
            );
            r
        };
        assert_eq!(get().await["state"], "missing");

        // The Laravel example.
        let examples = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../schemas/veltrix/v1/examples/laravel");
        std::fs::create_dir_all(repo.join(".veltrix/environments")).unwrap();
        for f in [
            "project.json",
            "dependencies.json",
            "pipeline.json",
            "templates.lock",
        ] {
            std::fs::copy(examples.join(f), repo.join(".veltrix").join(f)).unwrap();
        }
        for f in ["staging.json", "production.json"] {
            std::fs::copy(
                examples.join("environments").join(f),
                repo.join(".veltrix/environments").join(f),
            )
            .unwrap();
        }
        let ok = get().await;
        assert_eq!(ok["state"], "present");
        assert!(ok["pipeline"]["stages"].as_array().unwrap().len() > 3);
        // Only the warning that `main` doesn't exist yet in this empty repository.
        assert!(
            ok["findings"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| f["severity"] == "warning"),
            "{:#}",
            ok["findings"]
        );
        assert_eq!(
            (ok["layout"].clone(), ok["layout_note"].clone()),
            (Value::Null, Value::Null)
        );

        // A layout file is used; a broken one is ignored, with why.
        std::fs::create_dir_all(repo.join(".veltrix/ui")).unwrap();
        let layout = repo.join(".veltrix/ui/pipeline.layout.json");
        std::fs::write(
            &layout,
            r#"{ "schema_version": 1, "nodes": { "install": { "x": 0, "y": 0 }, "tests": { "x": 240, "y": 80.5 } } }"#,
        )
        .unwrap();
        assert_eq!(get().await["layout"]["nodes"]["tests"]["y"], 80.5);
        std::fs::write(
            &layout,
            r#"{ "schema_version": 1, "nodes": { "a": { "x": "0" } } }"#,
        )
        .unwrap();
        let r = get().await;
        assert_eq!(
            (r["layout"].clone(), r["layout_note"].clone()),
            (Value::Null, json!("invalid"))
        );
        std::fs::write(&layout, "nope").unwrap();
        assert_eq!(get().await["layout_note"], "not_json");

        // Findings are the pipeline's own.
        let mut p = ok["pipeline"].clone();
        p["stages"][1]["depends_on"] = json!(["nowhere"]);
        std::fs::write(repo.join(".veltrix/pipeline.json"), p.to_string()).unwrap();
        let bad = get().await;
        assert_eq!(bad["state"], "present");
        let findings = bad["findings"].as_array().unwrap();
        assert!(!findings.is_empty());
        assert!(
            findings
                .iter()
                .all(|f| f["file"].as_str().unwrap().ends_with("pipeline.json"))
        );

        // pipeline.validate (E21-03) checks a draft the same way, writing nothing.
        let validate = |pipeline: Value| {
            let id = id.clone();
            let ops = &ops;
            let s = &s;
            async move {
                let r = ops
                    .dispatch(
                        s,
                        &Call {
                            meta: crate::registry::Meta {
                                project_id: Some(id),
                                ..Default::default()
                            },
                            ..req("pipeline.validate", json!({ "pipeline": pipeline }))
                        },
                    )
                    .await
                    .unwrap();
                assert!(
                    crate::validate::validate_ipc("PipelineValidateResult", &r).is_empty(),
                    "{r:#}"
                );
                r
            }
        };
        let good = validate(ok["pipeline"].clone()).await;
        assert_eq!(good["valid"], true, "{good:#}");
        let draft = validate(p.clone()).await;
        assert_eq!(draft["valid"], false);
        assert_eq!(draft["findings"], bad["findings"]);
        let mut typo = ok["pipeline"].clone();
        typo["stages"][0]["timeout"] = json!("soon");
        let t = validate(typo).await;
        assert!(
            t["findings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["pointer"] == "/stages/0/timeout"),
            "{t:#}"
        );
        // The file on disk is untouched.
        assert_eq!(
            serde_json::from_slice::<Value>(
                &std::fs::read(repo.join(".veltrix/pipeline.json")).unwrap()
            )
            .unwrap(),
            p
        );

        // secret.list (E21-05): names only; none yet.
        let listed = ops
            .dispatch(
                &s,
                &Call {
                    meta: crate::registry::Meta {
                        project_id: Some(id.clone()),
                        ..Default::default()
                    },
                    ..req("secret.list", json!({ "scope": "pipeline" }))
                },
            )
            .await
            .unwrap();
        assert_eq!(listed, json!({ "secrets": [] }));
        assert!(crate::validate::validate_ipc("SecretListResult", &listed).is_empty());

        std::fs::write(repo.join(".veltrix/pipeline.json"), "{").unwrap();
        let broken = get().await;
        assert_eq!(broken["state"], "unreadable");
        assert_eq!(broken["findings"][0]["rule"], "S:json");
    }

    #[tokio::test]
    async fn project_get_checks_the_configuration_and_sees_outside_edits() {
        use crate::git::cli::{Repo, Trust};
        let t = crate::test_support::TempDir::new("ops-config");
        let git = match crate::git::detect(&crate::git::Search::system()).await {
            crate::git::Detection::Ready(g) => g,
            other => panic!("tests need Git 2.34+: {other:?}"),
        };
        let cli = GitCli::new(git.path.clone(), t.path().join("no-hooks")).unwrap();
        let state = Arc::new(GitState::new());
        state.set(crate::git::Detection::Ready(git));
        state.set_cli(cli.clone());
        let db = Arc::new(Database::open(t.path()).unwrap());
        crate::workspaces::ensure_default(&db).await.unwrap();
        let ops = EngineOps::new(Lifecycle::new())
            .with_database(db.clone())
            .with_git(state);
        let s = session();
        let ws = ops
            .dispatch(&s, &req("workspace.list", json!({})))
            .await
            .unwrap()["workspaces"][0]["workspace_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let repo = t.path().join("app");
        std::fs::create_dir_all(&repo).unwrap();
        cli.command(&Repo::new(&repo, Trust::Full), "init")
            .flag("-q")
            .writes()
            .run(&crate::cancel::CancelToken::new())
            .await
            .unwrap();
        let added = ops
            .dispatch(
                &s,
                &req(
                    "project.add",
                    json!({ "path": repo.to_string_lossy(), "workspace_id": ws }),
                ),
            )
            .await
            .unwrap();
        let id = added["project"]["project_id"].as_str().unwrap().to_owned();
        let get = || Call {
            meta: crate::registry::Meta {
                project_id: Some(id.clone()),
                ..Default::default()
            },
            ..req("project.get", json!({}))
        };

        // The Laravel example, as if written by VELTRIX.
        let examples = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../schemas/veltrix/v1/examples/laravel");
        for f in [
            "project.json",
            "dependencies.json",
            "pipeline.json",
            "templates.lock",
        ] {
            std::fs::create_dir_all(repo.join(".veltrix/environments")).unwrap();
            std::fs::copy(examples.join(f), repo.join(".veltrix").join(f)).unwrap();
        }
        for f in ["staging.json", "production.json"] {
            std::fs::copy(
                examples.join("environments").join(f),
                repo.join(".veltrix/environments").join(f),
            )
            .unwrap();
        }
        let ok = ops.dispatch(&s, &get()).await.unwrap();
        assert_eq!(ok["config"]["state"], "valid", "{}", ok["config"]);
        assert_eq!(ok["config"]["errors"], 0);
        let hash = ok["config"]["hash"].as_str().unwrap().to_owned();
        assert_eq!(hash.len(), 64);
        assert!(crate::validate::validate_ipc("ProjectGetResult", &ok).is_empty());
        // No catalogue is installed, so its rules are listed as not checked.
        let skipped: Vec<&str> = ok["config"]["not_checked"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|n| n["rule"].as_str())
            .collect();
        assert!(skipped.contains(&"D002"), "{skipped:?}");

        // Edited outside VELTRIX so that it no longer validates: invalid, and cached as such.
        let pipeline = repo.join(".veltrix/pipeline.json");
        let original = std::fs::read(&pipeline).unwrap();
        let edited = String::from_utf8(original.clone())
            .unwrap()
            .replace(r#""environment": "staging""#, r#""environment": "qa""#);
        std::fs::write(&pipeline, edited).unwrap();
        let bad = ops.dispatch(&s, &get()).await.unwrap();
        assert_eq!(bad["config"]["state"], "invalid");
        assert_eq!(bad["config"]["errors"], 1);
        assert!(
            bad["config"]["findings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["rule"] == "P012" && f["severity"] == "error")
        );
        assert_ne!(bad["config"]["hash"], hash.as_str());
        let key = crate::ipc::secret::parse_uuid(&id).unwrap();
        let cached = db
            .read(move |c| {
                c.query_row(
                    "SELECT config_valid, last_config_hash FROM projects WHERE id = ?1",
                    [key.as_slice()],
                    |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
                )
            })
            .await
            .unwrap();
        assert_eq!(cached.0, 0);
        assert_eq!(cached.1, bad["config"]["hash"].as_str().unwrap());

        // Fixed: valid again, with the same hash as before.
        std::fs::write(&pipeline, original).unwrap();
        let fixed = ops.dispatch(&s, &get()).await.unwrap();
        assert_eq!(fixed["config"]["state"], "valid");
        assert_eq!(fixed["config"]["hash"], hash.as_str());

        // Discovery hasn't run for it yet (E14-05).
        let e = ops
            .dispatch(
                &s,
                &Call {
                    meta: crate::registry::Meta {
                        project_id: Some(id.clone()),
                        ..Default::default()
                    },
                    ..req("discovery.profile.get", json!({}))
                },
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "DISCOVERY_NOT_RUN");

        // Choosing a monorepo app (E14-06): a folder of the repository, or nothing changes.
        std::fs::create_dir_all(repo.join("apps/web")).unwrap();
        let root = |r: &str| Call {
            meta: crate::registry::Meta {
                project_id: Some(id.clone()),
                ..Default::default()
            },
            ..req("project.root.set", json!({ "root": r }))
        };
        let set = ops.dispatch(&s, &root("apps/web")).await.unwrap();
        assert_eq!(set["project"]["root"], "apps/web");
        assert_eq!(set["discovery"], Value::Null, "no jobs in this test");
        assert!(crate::validate::validate_ipc("ProjectRootSetResult", &set).is_empty());
        let e = ops.dispatch(&s, &root("../elsewhere")).await.unwrap_err();
        assert_eq!(e.data["code"], "PROJECT_FOLDER_NOT_FOUND");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn sensitive_configuration_is_reviewed_and_approved_natively() {
        use crate::git::cli::{Repo, Trust};
        let t = crate::test_support::TempDir::new("ops-config-review");
        let git = match crate::git::detect(&crate::git::Search::system()).await {
            crate::git::Detection::Ready(g) => g,
            other => panic!("tests need Git 2.34+: {other:?}"),
        };
        let cli = GitCli::new(git.path.clone(), t.path().join("no-hooks")).unwrap();
        let state = Arc::new(GitState::new());
        state.set(crate::git::Detection::Ready(git));
        state.set_cli(cli.clone());
        let db = Arc::new(Database::open(t.path()).unwrap());
        crate::workspaces::ensure_default(&db).await.unwrap();
        let l = Lifecycle::new();
        l.mark_ready();
        let ops = EngineOps::new(l).with_database(db).with_git(state);
        let ws = ops
            .handle(&session(), &req("workspace.list", json!({})))
            .await
            .unwrap()["workspaces"][0]["workspace_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let repo = t.path().join("shop");
        std::fs::create_dir_all(&repo).unwrap();
        cli.command(&Repo::new(&repo, Trust::Full), "init")
            .flag("-q")
            .writes()
            .run(&crate::cancel::CancelToken::new())
            .await
            .unwrap();
        let added = ops
            .handle(
                &session(),
                &req(
                    "project.add",
                    json!({ "path": repo.to_string_lossy(), "workspace_id": ws }),
                ),
            )
            .await
            .unwrap();
        let id = added["project"]["project_id"].as_str().unwrap().to_owned();
        let call = |method: &str, input: Value, token: Option<&str>| Call {
            meta: crate::registry::Meta {
                project_id: Some(id.clone()),
                confirmation_token: token.map(str::to_owned),
                ..Default::default()
            },
            ..req(method, input)
        };
        let code = |e: &RpcError| e.data["code"].as_str().unwrap_or_default().to_owned();

        // No configuration yet: nothing to review.
        let e = ops
            .handle(&session(), &call("project.config.review", json!({}), None))
            .await
            .unwrap_err();
        assert_eq!(code(&e), "VALIDATION_SCHEMA");

        let examples = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../schemas/veltrix/v1/examples/laravel");
        std::fs::create_dir_all(repo.join(".veltrix/environments")).unwrap();
        for f in ["project.json", "dependencies.json", "pipeline.json"] {
            std::fs::copy(examples.join(f), repo.join(".veltrix").join(f)).unwrap();
        }
        for f in ["staging.json", "production.json"] {
            let to = repo.join(".veltrix/environments").join(f);
            std::fs::copy(examples.join("environments").join(f), to).unwrap();
        }

        // The first review lists the sensitive parts; project.get says a review is needed.
        let got = ops
            .handle(&session(), &call("project.get", json!({}), None))
            .await
            .unwrap();
        assert_eq!(got["config"]["review"]["needed"], true);
        assert_eq!(got["config"]["review"]["first"], true);
        assert!(crate::validate::validate_ipc("ProjectGetResult", &got).is_empty());
        let review = ops
            .handle(&session(), &call("project.config.review", json!({}), None))
            .await
            .unwrap();
        assert!(crate::validate::validate_ipc("ProjectConfigReviewResult", &review).is_empty());
        assert_eq!(review["first"], true);
        assert_eq!(review["approved_hash"], Value::Null);
        let hash = review["config_hash"].as_str().unwrap().to_owned();
        let n = review["changes"].as_array().unwrap().len();
        assert!(n > 0);

        // Approving needs a native confirmation whose text the engine writes.
        let approve_input = json!({ "config_hash": hash });
        let e = ops
            .handle(
                &session(),
                &call("project.config.approve", approve_input.clone(), None),
            )
            .await
            .unwrap_err();
        assert_eq!(code(&e), "CONFIRM_REQUIRED", "{e:?}");
        let summary = e.data["details"]["summary"].as_str().unwrap();
        assert!(
            summary.starts_with("Approve the configuration of shop?"),
            "{summary}"
        );
        assert!(summary.contains("• Stage 'tests' now receives secret TEST_API_KEY."));
        assert_eq!(e.data["details"]["binds"]["config_hash"], hash.as_str());
        let challenge = e.data["details"]["challenge_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let token =
            approve(&ops, "approval.confirm", &challenge).await.unwrap()["confirmation_token"]
                .as_str()
                .unwrap()
                .to_owned();

        // Edited in between: the token is for the reviewed hash, which is no longer on disk.
        let pipeline = repo.join(".veltrix/pipeline.json");
        let original = std::fs::read(&pipeline).unwrap();
        let mut edited: Value = serde_json::from_slice(&original).unwrap();
        edited["stages"][3]["network"] = json!("egress");
        std::fs::write(&pipeline, serde_json::to_vec_pretty(&edited).unwrap()).unwrap();
        let e = ops
            .handle(
                &session(),
                &call(
                    "project.config.approve",
                    approve_input.clone(),
                    Some(&token),
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(code(&e), "VALIDATION_CONFIG_DRIFT");
        std::fs::write(&pipeline, &original).unwrap();
        let approved = ops
            .handle(
                &session(),
                &call("project.config.approve", approve_input, Some(&token)),
            )
            .await
            .unwrap();
        assert_eq!(approved, json!({ "approved_hash": hash, "changes": n }));
        let got = ops
            .handle(&session(), &call("project.get", json!({}), None))
            .await
            .unwrap();
        assert_eq!(
            got["config"]["review"],
            json!({ "needed": false, "first": false, "changes": 0 })
        );

        // A sensitive edit needs review again, listing only what changed.
        std::fs::write(&pipeline, serde_json::to_vec_pretty(&edited).unwrap()).unwrap();
        let review = ops
            .handle(&session(), &call("project.config.review", json!({}), None))
            .await
            .unwrap();
        assert_eq!(review["first"], false);
        assert_eq!(review["approved_hash"], hash.as_str());
        assert_eq!(review["changes"][0]["kind"], "egress_with_secrets");
        assert_eq!(review["changes"].as_array().unwrap().len(), 1);

        // Configuration with errors can't be approved.
        edited["stages"][5]["environment"] = json!("qa");
        std::fs::write(&pipeline, serde_json::to_vec_pretty(&edited).unwrap()).unwrap();
        let e = ops
            .handle(&session(), &call("project.config.review", json!({}), None))
            .await
            .unwrap_err();
        assert_eq!(code(&e), "VALIDATION_CONFIG_INVALID");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn projects_are_added_from_folders_with_trust_and_git_init() {
        use crate::git::cli::{Repo, Trust};
        let t = crate::test_support::TempDir::new("ops-projects");
        let git = match crate::git::detect(&crate::git::Search::system()).await {
            crate::git::Detection::Ready(g) => g,
            other => panic!("tests need Git 2.34+: {other:?}"),
        };
        let cli = GitCli::new(git.path.clone(), t.path().join("no-hooks")).unwrap();
        let state = Arc::new(GitState::new());
        state.set(crate::git::Detection::Ready(git));
        state.set_cli(cli.clone());
        let db = Arc::new(Database::open(t.path()).unwrap());
        crate::workspaces::ensure_default(&db).await.unwrap();
        let ops = EngineOps::new(Lifecycle::new())
            .with_database(db)
            .with_git(state);
        let s = session();
        let code = |e: RpcError| e.data["code"].as_str().unwrap_or_default().to_owned();
        let ws = ops
            .dispatch(&s, &req("workspace.list", json!({})))
            .await
            .unwrap()["workspaces"][0]["workspace_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let add = |input: Value| {
            let mut input = input;
            input["workspace_id"] = json!(ws);
            req("project.add", input)
        };

        // A repository whose configuration can run something, with an app in a subfolder.
        let repo = t.path().join("shop");
        let app = repo.join("apps").join("web");
        std::fs::create_dir_all(&app).unwrap();
        let full = Repo::new(&repo, Trust::Full);
        let token = crate::cancel::CancelToken::new();
        cli.command(&full, "init")
            .flag("-q")
            .writes()
            .run(&token)
            .await
            .unwrap();
        cli.command(&full, "config")
            .flag("alias.st")
            .flag("status")
            .writes()
            .run(&token)
            .await
            .unwrap();

        let got = ops
            .dispatch(&s, &add(json!({ "path": app.to_string_lossy() })))
            .await
            .unwrap();
        let p = &got["project"];
        assert_eq!(p["name"], "web");
        assert_eq!(p["root"], "apps/web");
        assert_eq!(p["git_trust"], "untrusted");
        assert_eq!(got["trust"]["trust"], "undecided");
        assert_eq!(got["trust"]["keys"][0]["key"], "alias.st");
        let top = got["trust"]["repository"].as_str().unwrap().to_owned();
        assert_eq!(p["repository"], top);

        // The same folder again is refused; its top folder is another project.
        let e = ops
            .dispatch(&s, &add(json!({ "path": app.to_string_lossy() })))
            .await
            .unwrap_err();
        assert_eq!(code(e), "PROJECT_EXISTS");
        let named = ops
            .dispatch(
                &s,
                &add(json!({ "path": repo.to_string_lossy(), "name": " Shop " })),
            )
            .await
            .unwrap();
        assert_eq!(named["project"]["name"], "Shop");
        assert_eq!(named["project"]["root"], ".");

        // Not in a repository: refused, and nothing written, until Git is initialised.
        let plain = t.path().join("notes");
        std::fs::create_dir_all(&plain).unwrap();
        let e = ops
            .dispatch(&s, &add(json!({ "path": plain.to_string_lossy() })))
            .await
            .unwrap_err();
        assert_eq!(code(e), "PROJECT_NOT_IN_REPOSITORY");
        assert!(!plain.join(".git").exists());
        let made = ops
            .dispatch(
                &s,
                &add(json!({ "path": plain.to_string_lossy(), "init_git": true })),
            )
            .await
            .unwrap();
        assert!(plain.join(".git").is_dir());
        assert_eq!(made["trust"]["trust"], "none_needed");
        assert_eq!(made["project"]["git_trust"], "none_needed");

        for (input, expected) in [
            (
                json!({ "path": t.path().join("gone").to_string_lossy() }),
                "PROJECT_FOLDER_NOT_FOUND",
            ),
            (
                json!({ "path": "relative/path" }),
                "PROJECT_FOLDER_NOT_FOUND",
            ),
        ] {
            let e = ops.dispatch(&s, &add(input)).await.unwrap_err();
            assert_eq!(code(e), expected);
        }
        let e = ops
            .dispatch(
                &s,
                &req(
                    "project.add",
                    json!({ "path": repo.to_string_lossy(), "workspace_id": "0190f6a0-0000-7000-8000-000000000999" }),
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(code(e), "WORKSPACE_NOT_FOUND");

        let listed = ops
            .dispatch(&s, &req("project.list", json!({ "workspace_id": ws })))
            .await
            .unwrap();
        let names: Vec<_> = listed["projects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(names, ["notes", "Shop", "web"]);

        // project.get (E11-03): the Git summary is for the project's folder only.
        let get = |id: &str| Call {
            meta: crate::registry::Meta {
                project_id: Some(id.to_owned()),
                ..Default::default()
            },
            ..req("project.get", json!({}))
        };
        let web_id = got["project"]["project_id"].as_str().unwrap().to_owned();
        std::fs::write(app.join("index.php"), "<?php").unwrap();
        std::fs::write(repo.join("README.md"), "shop").unwrap();
        let web = ops.dispatch(&s, &get(&web_id)).await.unwrap();
        assert_eq!(web["git"]["state"], "ready");
        assert_eq!(web["git"]["commit"], Value::Null);
        assert_eq!(web["git"]["changes"], 1);
        assert_eq!(web["config"]["state"], "missing");
        // Trust is still undecided, so that comes first.
        assert_eq!(
            web["next_action"],
            json!({ "id": "review_trust", "available": true })
        );
        let shop_id = named["project"]["project_id"].as_str().unwrap().to_owned();
        let user = |args: &[&'static str]| {
            let (cli, full, token) = (cli.clone(), full.clone(), token.clone());
            let args = args.to_vec();
            async move {
                let mut c = cli
                    .command(&full, args[0])
                    .config("user.name=Test")
                    .config("user.email=test@example.com")
                    .writes();
                for a in &args[1..] {
                    c = c.flag(a);
                }
                c.run(&token).await.unwrap();
            }
        };
        user(&["add", "-A"]).await;
        user(&["commit", "-q", "-m", "First"]).await;
        std::fs::create_dir(repo.join(".veltrix")).unwrap();
        let shop = ops.dispatch(&s, &get(&shop_id)).await.unwrap();
        assert_eq!(shop["git"]["commit"]["subject"], "First");
        assert_eq!(shop["git"]["changes"], 0);
        assert!(shop["git"]["branch"].is_string());
        // An empty .veltrix/ is checked (E13-05): the required files are missing.
        assert_eq!(shop["config"]["state"], "invalid");
        let rules: Vec<&str> = shop["config"]["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|f| f["rule"].as_str())
            .collect();
        assert_eq!(rules, ["G005", "G005"]);
        assert!(
            crate::validate::validate_ipc("ProjectGetResult", &shop).is_empty(),
            "{:?}",
            crate::validate::validate_ipc("ProjectGetResult", &shop)
        );
        // Declining settles trust; analysing is next, but discovery isn't built yet.
        let tr = ops
            .dispatch(
                &s,
                &req(
                    "repository.trust",
                    json!({ "path": top, "config_hash": got["trust"]["config_hash"], "decision": "decline" }),
                ),
            )
            .await
            .unwrap();
        assert_eq!(tr["trust"], "declined");
        let shop = ops.dispatch(&s, &get(&shop_id)).await.unwrap();
        assert_eq!(
            shop["next_action"],
            json!({ "id": "analyse", "available": true })
        );
        let e = ops
            .dispatch(&s, &get("0190f6a0-0000-7000-8000-000000000999"))
            .await
            .unwrap_err();
        assert_eq!(code(e), "PROJECT_NOT_FOUND");

        // Project settings (E11-04): the project comes from meta.project_id.
        let with = |method: &str, input: Value| Call {
            meta: crate::registry::Meta {
                project_id: Some(shop_id.clone()),
                ..Default::default()
            },
            ..req(method, input)
        };
        let r = ops
            .dispatch(&s, &with("project.rename", json!({ "name": " Store " })))
            .await
            .unwrap();
        assert_eq!(r["project"]["name"], "Store");
        let r = ops
            .dispatch(&s, &with("project.archive", json!({})))
            .await
            .unwrap();
        assert_eq!(r["project"]["status"], "archived");
        let e = ops
            .dispatch(&s, &with("project.move", json!({ "workspace_id": ws })))
            .await
            .unwrap_err();
        assert_eq!(code(e), "PROJECT_ARCHIVED");
        let r = ops
            .dispatch(&s, &with("project.restore", json!({})))
            .await
            .unwrap();
        assert_eq!(r["project"]["status"], "active");

        // Deleting (owner decisions 2026-12-26): archived first, then the exact name.
        let e = ops
            .dispatch(
                &s,
                &with("project.delete", json!({ "confirm_name": "Store" })),
            )
            .await
            .unwrap_err();
        assert_eq!(code(e), "PROJECT_NOT_ARCHIVED");
        ops.dispatch(&s, &with("project.archive", json!({})))
            .await
            .unwrap();
        let e = ops
            .dispatch(
                &s,
                &with("project.delete", json!({ "confirm_name": "store" })),
            )
            .await
            .unwrap_err();
        assert_eq!(code(e), "PROJECT_NAME_MISMATCH");
        let gone = ops
            .dispatch(
                &s,
                &with("project.delete", json!({ "confirm_name": "Store" })),
            )
            .await
            .unwrap();
        assert!(
            crate::validate::validate_ipc("ProjectDeleteResult", &gone).is_empty(),
            "{:?}",
            crate::validate::validate_ipc("ProjectDeleteResult", &gone)
        );
        assert_eq!(gone["name"], "Store");
        // apps/web in the same repository is still a project, so the repository's record stays.
        assert_eq!(gone["repository_forgotten"], false);
        assert_eq!(gone["caches_cleared"], false);
        let e = ops.dispatch(&s, &get(&shop_id)).await.unwrap_err();
        assert_eq!(code(e), "PROJECT_NOT_FOUND");
        // The folder can be added again.
        let again = ops
            .dispatch(&s, &add(json!({ "path": repo.to_string_lossy() })))
            .await
            .unwrap();
        assert_ne!(again["project"]["project_id"], json!(shop_id));
    }

    #[tokio::test]
    async fn workspaces_are_created_renamed_archived_and_restored() {
        let t = crate::test_support::TempDir::new("ops-workspaces");
        let db = Arc::new(Database::open(t.path()).unwrap());
        crate::workspaces::ensure_default(&db).await.unwrap();
        let ops = EngineOps::new(Lifecycle::new()).with_database(db);
        let s = session();
        let call = |m: &str, input: Value| req(m, input);

        let got = ops
            .dispatch(&s, &call("workspace.list", json!({})))
            .await
            .unwrap();
        assert_eq!(got["workspaces"][0]["name"], "My workspace");
        let mine = got["workspaces"][0]["workspace_id"]
            .as_str()
            .unwrap()
            .to_owned();

        let made = ops
            .dispatch(&s, &call("workspace.create", json!({"name": "  Clients "})))
            .await
            .unwrap();
        assert_eq!(made["workspace"]["name"], "Clients");
        let clients = made["workspace"]["workspace_id"]
            .as_str()
            .unwrap()
            .to_owned();

        let code = |e: RpcError| e.data["code"].as_str().unwrap_or_default().to_owned();
        let e = ops
            .dispatch(&s, &call("workspace.create", json!({"name": "CLIENTS"})))
            .await
            .unwrap_err();
        assert_eq!(code(e), "WORKSPACE_NAME_TAKEN");
        let e = ops
            .dispatch(
                &s,
                &call(
                    "workspace.rename",
                    json!({"workspace_id": clients, "name": "   "}),
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(e.code, code::INVALID_PARAMS);

        ops.dispatch(
            &s,
            &call("workspace.archive", json!({"workspace_id": clients})),
        )
        .await
        .unwrap();
        let e = ops
            .dispatch(
                &s,
                &call("workspace.archive", json!({"workspace_id": mine})),
            )
            .await
            .unwrap_err();
        assert_eq!(code(e), "WORKSPACE_LAST");
        let all = ops
            .dispatch(
                &s,
                &call("workspace.list", json!({"include_archived": true})),
            )
            .await
            .unwrap();
        assert_eq!(all["workspaces"].as_array().unwrap().len(), 2);
        let back = ops
            .dispatch(
                &s,
                &call("workspace.restore", json!({"workspace_id": clients})),
            )
            .await
            .unwrap();
        assert!(back["workspace"]["archived_at"].is_null());
        let e = ops
            .dispatch(
                &s,
                &call(
                    "workspace.restore",
                    json!({"workspace_id": "09090909-0909-0909-0909-090909090909"}),
                ),
            )
            .await
            .unwrap_err();
        assert_eq!(code(e), "WORKSPACE_NOT_FOUND");
    }

    #[tokio::test]
    async fn a_project_gets_its_own_mode_through_meta_project_id() {
        let t = crate::test_support::TempDir::new("ops-project-settings");
        let db = Arc::new(Database::open(t.path()).unwrap());
        db.write(|tx| {
            tx.execute_batch(
                "INSERT INTO workspaces VALUES (X'01010101010101010101010101010101', 'W', 't', NULL);
                 INSERT INTO repositories (id, path, created_at)
                   VALUES (X'02020202020202020202020202020202', '/r', 't');
                 INSERT INTO projects (id, workspace_id, repository_id, name, slug, created_at)
                   VALUES (X'03030303030303030303030303030303', X'01010101010101010101010101010101',
                           X'02020202020202020202020202020202', 'App', 'app', 't');",
            )
        })
        .await
        .unwrap();
        let ops = EngineOps::new(Lifecycle::new()).with_database(db);
        let s = session();
        let project = "03030303-0303-0303-0303-030303030303";
        let on = |method: &str, input: Value, id: Option<&str>| {
            let mut call = req(method, input);
            call.meta.project_id = id.map(str::to_owned);
            call
        };

        // Without a project: no `project` in the result.
        let got = ops
            .dispatch(&s, &on("settings.get", json!({}), None))
            .await
            .unwrap();
        assert!(got.get("project").is_none());
        let got = ops
            .dispatch(&s, &on("settings.get", json!({}), Some(project)))
            .await
            .unwrap();
        assert_eq!(got["project"], json!({"mode": null}));

        let got = ops
            .dispatch(
                &s,
                &on(
                    "settings.project.set",
                    json!({"mode": "advanced"}),
                    Some(project),
                ),
            )
            .await
            .unwrap();
        assert_eq!(got, json!({"project": {"mode": "advanced"}}));
        let got = ops
            .dispatch(&s, &on("settings.get", json!({}), Some(project)))
            .await
            .unwrap();
        assert_eq!(
            (&got["settings"]["mode"], &got["project"]["mode"]),
            (&json!("guided"), &json!("advanced"))
        );

        // The project is required, and must exist.
        let e = ops
            .dispatch(&s, &on("settings.project.set", json!({"mode": null}), None))
            .await
            .unwrap_err();
        assert_eq!(e.code, code::INVALID_PARAMS);
        let missing = "09090909-0909-0909-0909-090909090909";
        for call in [
            on("settings.get", json!({}), Some(missing)),
            on("settings.project.set", json!({"mode": null}), Some(missing)),
        ] {
            let e = ops.dispatch(&s, &call).await.unwrap_err();
            assert_eq!(e.data["code"], "PROJECT_NOT_FOUND");
        }

        // Only `mode`, and only its two values or null, reach the handler.
        let op = crate::registry::find("settings.project.set").unwrap();
        let meta =
            json!({"operation_id": "0190f6a0-0000-7000-8000-000000000001", "project_id": project});
        for input in [
            json!({"mode": "expert"}),
            json!({"telemetry": true, "mode": null}),
            json!({}),
        ] {
            let params = json!({"meta": meta, "input": input});
            let refused = crate::registry::prepare(op, params.as_object().unwrap(), "c".into());
            assert!(refused.is_err(), "{input}");
        }
    }

    #[tokio::test]
    async fn device_authentication_follows_the_setting_except_for_changing_it() {
        let (_t, _l, ops, op) = high_risk_setup("ops-device-auth");
        let flag = |e: RpcError| {
            assert_eq!(e.data["code"], "CONFIRM_REQUIRED", "{e:?}");
            e.data["details"]["device_auth"].clone()
        };
        // On by default.
        let e = ops
            .handle(&session(), &risky(op, "drain", None))
            .await
            .unwrap_err();
        assert_eq!(flag(e), true);

        // Turning it off is itself confirmed, with device authentication, and audited.
        let off = |token: Option<&str>| Call {
            meta: crate::registry::Meta {
                confirmation_token: token.map(str::to_owned),
                ..Default::default()
            },
            ..req("settings.security.set", json!({"device_auth": false}))
        };
        let e = ops.handle(&session(), &off(None)).await.unwrap_err();
        let summary = e.data["details"]["summary"].as_str().unwrap().to_owned();
        assert!(
            summary.starts_with("Turn device authentication off"),
            "{summary}"
        );
        let id = e.data["details"]["challenge_id"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(flag(e), true);
        let tok = approve(&ops, "approval.confirm", &id).await.unwrap()["confirmation_token"]
            .as_str()
            .unwrap()
            .to_owned();
        let r = ops.handle(&session(), &off(Some(&tok))).await.unwrap();
        assert_eq!(r["settings"]["device_auth"], false);

        // Now other high-risk confirmations skip it, but turning it back on still asks.
        let e = ops
            .handle(&session(), &risky(op, "drain", None))
            .await
            .unwrap_err();
        assert_eq!(flag(e), false);
        let on = req("settings.security.set", json!({"device_auth": true}));
        let e = ops.handle(&session(), &on).await.unwrap_err();
        assert_eq!(flag(e), true);
        // settings.set can't change it.
        let set = req("settings.set", json!({"values": {"device_auth": true}}));
        let op = crate::registry::find("settings.set").unwrap();
        let params = json!({"meta": {"operation_id": "0190f6a0-0000-7000-8000-000000000001"},
                            "input": set.input});
        assert!(crate::registry::prepare(op, params.as_object().unwrap(), "c".into()).is_err());
    }

    /// `compat.check`, `compat.report.get` and `compat.report.list` on a real repository
    /// (E19-04): Level 1 judges the folder as it is, records HEAD only when it's clean, reuses
    /// an equal report, and reads earlier service versions from HEAD.
    #[tokio::test(flavor = "multi_thread")]
    async fn compat_reports_are_checked_stored_and_served() {
        use crate::git::cli::{Repo, Rev, Trust};
        let t = crate::test_support::TempDir::new("ops-compat");
        let git = match crate::git::detect(&crate::git::Search::system()).await {
            crate::git::Detection::Ready(g) => g,
            other => panic!("tests need Git 2.34+: {other:?}"),
        };
        let cli = GitCli::new(git.path.clone(), t.path().join("no-hooks")).unwrap();
        let state = Arc::new(GitState::new());
        state.set(crate::git::Detection::Ready(git));
        state.set_cli(cli.clone());
        let db = Arc::new(Database::open(t.path()).unwrap());
        crate::workspaces::ensure_default(&db).await.unwrap();
        let bundle = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../schemas/catalogue/v1/examples/bundle");
        let path = bundle.to_string_lossy().into_owned();
        db.write(move |tx| {
            tx.execute(
                "INSERT INTO catalogue_versions (version, sequence, published_at, expires_at, key_id,
                   manifest_sha256, local_path, is_head, source, fetched_at)
                 VALUES ('2026.12.1', 1, 't', 't', 'k', 'h', ?1, 1, 'baseline', 't')",
                [path],
            )
        })
        .await
        .unwrap();
        let l = Lifecycle::new();
        l.mark_ready();
        let ops = EngineOps::new(l)
            .with_database(Arc::clone(&db))
            .with_git(state);
        let ws = ops
            .handle(&session(), &req("workspace.list", json!({})))
            .await
            .unwrap()["workspaces"][0]["workspace_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let repo = t.path().join("shop");
        let write = |rel: &str, text: &str| {
            let p = repo.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        let manifest = r#"{ "require": { "php": "^8.2" } }"#;
        write("composer.json", manifest);
        write(
            "composer.lock",
            &json!({
                "content-hash": crate::compat::hash::content_hash(manifest.as_bytes()).unwrap(),
                "packages": [], "packages-dev": [],
            })
            .to_string(),
        );
        write(
            ".veltrix/project.json",
            r#"{ "schema_version": 1, "app": { "language": "php", "framework": "laravel", "type": "server" } }"#,
        );
        let deps = |mysql: &str| {
            json!({
                "schema_version": 1, "catalogue_version": "2026.12.1",
                "runtimes": { "php": { "selected": "8.4" } },
                "php_extensions": ["pdo_mysql"],
                "services": [{ "name": "mysql", "engine": "mysql", "version": mysql, "role": "primary_database" }],
            })
            .to_string()
        };
        write(".veltrix/dependencies.json", &deps("8.4"));
        let full = Repo::new(&repo, Trust::Full);
        let token = crate::cancel::CancelToken::new();
        for args in [
            &["init", "-q"][..],
            &["config", "user.name", "Test"],
            &["config", "user.email", "test@example.com"],
            &["config", "commit.gpgsign", "false"],
            &["add", "-A"],
            &["commit", "-q", "-m", "first"],
        ] {
            let mut c = cli.command(&full, args[0]).writes();
            for a in &args[1..] {
                c = c.flag(a);
            }
            c.run(&token).await.unwrap();
        }
        let head = cli.resolve(&full, &Rev::Head, &token).await.unwrap();
        let added = ops
            .handle(
                &session(),
                &req(
                    "project.add",
                    json!({ "path": repo.to_string_lossy(), "workspace_id": ws }),
                ),
            )
            .await
            .unwrap();
        let id = added["project"]["project_id"].as_str().unwrap().to_owned();
        let call = |method: &str, input: Value| Call {
            meta: crate::registry::Meta {
                project_id: Some(id.clone()),
                ..Default::default()
            },
            ..req(method, input)
        };

        // Nothing stored yet.
        let e = ops
            .handle(&session(), &call("compat.report.get", json!({})))
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "COMPAT_REPORT_NOT_FOUND");

        // A clean folder: HEAD is recorded; checking again gives the same report.
        let first = ops
            .handle(&session(), &call("compat.check", json!({})))
            .await
            .unwrap();
        assert!(
            crate::validate::validate_ipc("CompatCheckResult", &first).is_empty(),
            "{:?}",
            crate::validate::validate_ipc("CompatCheckResult", &first)
        );
        let r1 = &first["report"];
        assert_eq!(
            (r1["level"].clone(), r1["commit"].clone()),
            (json!(1), json!(head.as_str()))
        );
        assert_eq!(r1["catalogue_version"], "2026.12.1");
        assert_eq!(r1["targets"]["mysql"], "8.4");
        let ids: Vec<&str> = r1["checks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap())
            .collect();
        assert!(
            ids.contains(&"L1-001") && ids.contains(&"L1-013"),
            "{ids:?}"
        );
        let again = ops
            .handle(&session(), &call("compat.check", json!({})))
            .await
            .unwrap();
        assert_eq!(
            again["report"]["id"], r1["id"],
            "an equal report isn't stored twice"
        );

        // An uncommitted downgrade: no commit, judged against HEAD's 8.4.
        write(".veltrix/dependencies.json", &deps("8.0"));
        let second = ops
            .handle(&session(), &call("compat.check", json!({})))
            .await
            .unwrap();
        let r2 = &second["report"];
        assert_ne!(r2["id"], r1["id"]);
        assert_eq!(r2["commit"], Value::Null);
        let upgrade = r2["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "L1-013")
            .unwrap();
        assert_eq!(upgrade["status"], "failed", "{upgrade}");
        assert_eq!(upgrade["evidence"]["from"]["version"], "8.4");
        assert_eq!(upgrade["evidence"]["from"]["source"], "the last commit");

        // Served: the latest, by ID, and listed newest first.
        let latest = ops
            .handle(
                &session(),
                &call("compat.report.get", json!({ "level": 1 })),
            )
            .await
            .unwrap();
        assert_eq!(latest["report"]["id"], r2["id"]);
        assert!(crate::validate::validate_ipc("CompatReportGetResult", &latest).is_empty());
        let by_id = ops
            .handle(
                &session(),
                &call("compat.report.get", json!({ "report_id": r1["id"] })),
            )
            .await
            .unwrap();
        assert_eq!(by_id["report"], *r1);
        let listed = ops
            .handle(&session(), &call("compat.report.list", json!({})))
            .await
            .unwrap();
        assert!(crate::validate::validate_ipc("CompatReportListResult", &listed).is_empty());
        let order: Vec<&Value> = listed["reports"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| &r["id"])
            .collect();
        assert_eq!(order, [&r2["id"], &r1["id"]]);
        assert!(listed["reports"][0].get("checks").is_none());
        let e = ops
            .handle(
                &session(),
                &call("compat.report.get", json!({ "level": 2 })),
            )
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "COMPAT_REPORT_NOT_FOUND");

        // Without dependencies.json: not configured.
        std::fs::remove_file(repo.join(".veltrix/dependencies.json")).unwrap();
        let e = ops
            .handle(&session(), &call("compat.check", json!({})))
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "COMPAT_NOT_CONFIGURED");
    }
}
