//! `veltrix-engine serve` start-up (Engine Spec §3.3).
//!
//! Implemented so far: directories and the single-instance lock (E03-01), the IPC endpoint
//! (E04-01), framing and the handshake (E04-02, E04-03), `engine.json`, and lifecycle states with
//! shutdown (E03-02), and refusing elevated runs with core dumps off (E03-06). Still to come:
//! the database and restart recovery (E05, E06).

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use tokio::task::JoinSet;

use crate::ExitCode;
use crate::db::Database;
use crate::events::{self, EventBus};
use crate::git::{Detection, GitState};
use crate::hardening;
use crate::instance::{EngineInfo, InstanceLock, LockError};
use crate::ipc::connection;
use crate::ipc::handshake::Handshake;
use crate::ipc::secret::SessionToken;
use crate::ipc::{Incoming, IpcListener};
use crate::lifecycle::{Lifecycle, SAFE_CANCEL_BUDGET, ShutdownMode};
use crate::logging::{self, Logging};
use crate::ops::EngineOps;
use crate::os_signals;
use crate::paths::EnginePaths;
use crate::reconcile;
use crate::secure_fs;
use crate::vault::{self, Vault, VaultState};

/// A start-up failure, with the exit code the process should end with.
#[derive(Debug)]
pub struct StartError {
    /// Process exit code.
    pub code: ExitCode,
    /// Message for stderr.
    pub message: String,
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for StartError {}

fn failed(message: String) -> StartError {
    StartError {
        code: ExitCode::StartupFailed,
        message,
    }
}

/// A started engine: directories ready and the single-instance lock held. Dropping it releases
/// the lock.
#[derive(Debug)]
pub struct Started {
    /// Resolved directories.
    pub paths: EnginePaths,
    _lock: InstanceLock,
}

impl Started {
    /// Writes `engine.json` (§3.3 step 4). Only the lock holder can call this, so a losing second
    /// instance never touches the file.
    pub fn publish(&self, endpoint: &str, token: &SessionToken) -> Result<EngineInfo, StartError> {
        let mut info = EngineInfo::current();
        info.endpoint = Some(endpoint.to_owned());
        info.token = Some(token.clone());
        info.write(&self.paths)
            .map_err(|e| failed(format!("can't write engine.json: {e}")))?;
        Ok(info)
    }
}

/// Runs start-up step 1 of §3.3: directories and the single-instance lock.
pub fn start(paths: EnginePaths) -> Result<Started, StartError> {
    secure_fs::ensure_private_dir(&paths.data)
        .map_err(|e| failed(format!("can't prepare the data directory: {e}")))?;
    let paths = choose_run_dir(paths);
    secure_fs::ensure_private_dir(&paths.run)
        .map_err(|e| failed(format!("can't prepare the runtime directory: {e}")))?;

    let lock = match InstanceLock::acquire(&paths) {
        Ok(lock) => lock,
        Err(LockError::AlreadyRunning) => {
            return Err(StartError {
                code: ExitCode::AlreadyRunning,
                message: "another VELTRIX engine is already running for this user".into(),
            });
        }
        Err(LockError::Io(e)) => {
            return Err(failed(format!("can't take the engine lock: {e}")));
        }
    };
    Ok(Started { paths, _lock: lock })
}

/// On Linux, `$XDG_RUNTIME_DIR` is used only if it is a directory private to this user, as the
/// XDG specification promises; otherwise `<data>/run` is used. Clients call this too, so they
/// look for `engine.json` where the engine put it.
pub fn choose_run_dir(paths: EnginePaths) -> EnginePaths {
    #[cfg(unix)]
    if let Some(xdg) = paths.xdg_runtime_dir()
        && !secure_fs::is_private_user_dir(xdg)
    {
        return paths.with_run_fallback();
    }
    paths
}

/// `serve`: start, then serve connections until the process is terminated.
pub fn run() -> ExitCode {
    // Step 0 (§3.3): before anything touches the filesystem, so a root run creates nothing.
    if let Err(e) = hardening::refuse_elevated() {
        eprintln!("veltrix-engine: {e}");
        return ExitCode::Elevated;
    }
    if let Err(e) = hardening::disable_core_dumps() {
        eprintln!("veltrix-engine: can't disable core dumps: {e}");
        return ExitCode::StartupFailed;
    }
    let paths = match EnginePaths::from_env() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("veltrix-engine: {e}");
            return ExitCode::StartupFailed;
        }
    };
    let started = match start(paths) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("veltrix-engine: {e}");
            return e.code;
        }
    };
    // Only the lock holder logs, so a losing second instance never writes to the engine log.
    // Without a log the engine still runs: diagnostics then rely on stderr.
    let logging = match logging::init(&started.paths.logs) {
        Ok(l) => Some(l),
        Err(e) => {
            eprintln!("veltrix-engine: can't open the engine log: {e}");
            None
        }
    };
    // Step 2 (§3.3): open and migrate the database. Restart recovery (E06) follows.
    let database = match Database::open(&started.paths.data) {
        Ok(db) => Arc::new(db),
        Err(e) => {
            tracing::error!(code = e.code(), "{e}");
            eprintln!("veltrix-engine: {e}");
            return ExitCode::StartupFailed;
        }
    };
    // The vault (§10.4). Without its key the engine still runs; operations that need secrets
    // fail with the reason, and engine.status reports it.
    let keys = vault::key_store_for(&started.paths.data);
    let vault = Arc::new(match Vault::open(&started.paths.data, keys.as_ref()) {
        Ok(v) => VaultState::Ready(v),
        Err(e) => {
            tracing::warn!(code = e.code(), "{e}");
            VaultState::Unavailable(e)
        }
    });
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("veltrix-engine: can't start the async runtime: {e}");
            return ExitCode::StartupFailed;
        }
    };
    match runtime.block_on(serve(&started, logging, database, vault)) {
        Ok(()) => {
            tracing::info!("engine stopped");
            ExitCode::Ok
        }
        Err(e) => {
            tracing::error!("start-up failed: {e}");
            eprintln!("veltrix-engine: {e}");
            e.code
        }
    }
}

/// Creates the endpoint (§3.3 step 3), publishes `engine.json` (step 4), enters `ready` (step 5)
/// and serves connections until a shutdown request or an OS signal has run its course (§3.4).
async fn serve(
    started: &Started,
    logging: Option<Arc<Logging>>,
    database: Arc<Database>,
    vault: Arc<VaultState>,
) -> Result<(), StartError> {
    let lifecycle = Lifecycle::new();
    let mut listener = IpcListener::bind(&started.paths)
        .map_err(|e| failed(format!("can't create the IPC endpoint: {e}")))?;
    // A new token every start (§4.2), so clients of an earlier engine can't reconnect.
    let token = SessionToken::generate()
        .map_err(|e| failed(format!("can't generate the session token: {e}")))?;
    let handshake = Arc::new(Handshake::new(token.clone()).with_lifecycle(Arc::clone(&lifecycle)));
    // Bring the vault and the secret metadata back in step (SQLite spec §7). Problems here are
    // reported, never fatal: the engine runs on and readiness shows the missing values.
    let reconciliation = match vault.as_ref() {
        VaultState::Ready(v) => match reconcile::reconcile(&database, v).await {
            Ok(r) => Some(r),
            Err(e) => {
                tracing::error!("{e}");
                None
            }
        },
        VaultState::Unavailable(_) => None,
    };
    // Events (§4.7): a new epoch per engine run; engine state changes go on the `engine` topic.
    let epoch = crate::ipc::secret::uuid_v7()
        .map_err(|e| failed(format!("can't create the event epoch: {e}")))?;
    // State events of jobs, runs and deployments replay from the database (§4.7, E06-02).
    let transitions = crate::state::TransitionReplay::new(&database)
        .map_err(|e| failed(format!("can't open the event replay reader: {e}")))?;
    // Job output goes to log files (§9.3, E06-06), masked first (§12.2, E06-07): jobs register
    // each secret before it is released to them.
    let job_logs = crate::joblogs::JobLogs::new(
        &started.paths.data,
        Arc::clone(&database),
        crate::masking::Masking::new(),
    )
    .map_err(|e| failed(format!("can't open the job log reader: {e}")))?;
    // Job topics replay from both: state events from the database, log events from the files.
    let bus = EventBus::with_sources(
        epoch,
        vec![Arc::new(transitions), Arc::clone(&job_logs) as _],
    );
    bus.set_log_sink(Arc::clone(&job_logs) as _);
    let batching = tokio::spawn(events::run_batching(Arc::clone(&bus)));
    {
        // Every transition, in order: the lifecycle reports each one as it happens.
        let bus = Arc::clone(&bus);
        bus.publish(
            "engine",
            "state",
            serde_json::json!({ "state": lifecycle.state().as_str() }),
        );
        lifecycle.observe(move |state| {
            bus.publish(
                "engine",
                "state",
                serde_json::json!({ "state": state.as_str() }),
            );
        });
    }
    // The container runtime (§10.2, E08-01), detected below; its capability check is a job.
    // Everything the engine creates in it carries this install's label (E06-05).
    let runtime = Arc::new(crate::runtime::RuntimeState::new());
    let install = crate::runtime::sweep::install_label(&database)
        .await
        .map_err(|e| failed(format!("can't read the install ID: {e}")))?;
    // Git (§10.1, E07-01): detected in the background below; discovery reads through it.
    let git = Arc::new(GitState::new());
    // Pipeline runs (E20-02): shared by the run and step runners and pipeline.run.start.
    let pipelines = crate::pipeline::run::Shared::new(
        Arc::clone(&database),
        Arc::clone(&git),
        Arc::clone(&runtime),
        Arc::clone(&vault),
        started.paths.data.clone(),
        install.clone(),
        Some(Arc::clone(&bus)),
    );
    // Change plans' sudo passwords: in memory, shared by changeplan.apply and its runner.
    let plan_passwords: Arc<crate::plans::Passwords> = Arc::default();
    // Jobs (§6, E06-01). Job kinds register their runners in their own stories.
    let deployments = Arc::new(crate::deploy::DeployRunner::new(
        Arc::clone(&database),
        pipelines.machines().clone(),
        Arc::clone(&vault),
        Arc::clone(&runtime),
        started.paths.data.clone(),
    ));
    let runners: Vec<Arc<dyn crate::jobs::JobRunner>> = vec![
        Arc::new(crate::runtime::check::CheckRunner {
            runtime: Arc::clone(&runtime),
            database: Arc::clone(&database),
            data: started.paths.data.clone(),
            install: install.clone(),
        }),
        // Change plans (E26-02).
        Arc::new(crate::plans::ApplyRunner {
            database: Arc::clone(&database),
            vault: Arc::clone(&vault),
            machines: pipelines.machines().clone(),
            passwords: Arc::clone(&plan_passwords),
        }),
        // Deployments (E29-01).
        Arc::clone(&deployments) as Arc<dyn crate::jobs::JobRunner>,
        // Release transfers (E28-02).
        Arc::new(crate::transfer::TransferRunner {
            database: Arc::clone(&database),
            vault: Arc::clone(&vault),
            runtime: Arc::clone(&runtime),
            data: started.paths.data.clone(),
        }),
        // Server inspection (E26-01).
        Arc::new(crate::inspect::InspectRunner {
            database: Arc::clone(&database),
            vault: Arc::clone(&vault),
        }),
        // Discovery (E14-05).
        Arc::new(crate::discovery::run::DiscoveryRunner {
            database: Arc::clone(&database),
            git: Arc::clone(&git),
        }),
        // Pipeline runs and their steps (E20-02).
        Arc::new(crate::pipeline::run::RunRunner(Arc::clone(&pipelines))),
        Arc::new(crate::pipeline::run::StepRunner(Arc::clone(&pipelines))),
        // Approval gates (E20-06).
        Arc::new(crate::pipeline::run::gate::GateRunner(Arc::clone(
            &pipelines,
        ))),
        // Compatibility Level 2 (E19-04).
        Arc::new(crate::compat::service::Level2Runner {
            database: Arc::clone(&database),
            git: Arc::clone(&git),
            runtime: Arc::clone(&runtime),
            data: started.paths.data.clone(),
            install: install.clone(),
        }),
    ];
    // A new install starts with one workspace (E11-01).
    match crate::workspaces::ensure_default(&database).await {
        Ok(true) => tracing::info!("created the default workspace"),
        Ok(false) => {}
        Err(e) => tracing::warn!(code = e.code(), "default workspace: {e}"),
    }
    // The limits chosen in Settings (E09-06); the §6.2 defaults if they can't be read.
    let limits = match crate::settings::get(&database).await {
        Ok(settings) => crate::settings::limits(&settings),
        Err(e) => {
            tracing::warn!(code = e.code(), "job limits: {e}; using the defaults");
            crate::jobs::Limits::default()
        }
    };
    let jobs = crate::jobs::Scheduler::new(
        Arc::clone(&database),
        Arc::clone(&lifecycle),
        Some(Arc::clone(&bus)),
        runners,
        limits,
    );
    jobs.attach_logs(job_logs);
    pipelines.attach(&jobs);
    deployments.attach(&jobs);
    // Restart recovery (§8.3, E06-04), before the engine is ready. Containers, networks and
    // volumes labelled with interrupted jobs are removed (E08-03): the runtime isn't detected
    // yet, so their IDs wait until it is.
    let leftovers = Arc::new(crate::runtime::container::RuntimeLeftovers::new(
        Arc::clone(&runtime),
        install.clone(),
    ));
    jobs.recover(Some(&*leftovers))
        .await
        .map_err(|e| failed(format!("restart recovery failed: {}", e.message)))?;
    // Git (§10.1, E07-01): detected in the background, so start-up never waits for it.
    // `engine.status` says "checking" until it's done; a `git` event on the `engine` topic
    // announces the result. Then run worktrees no run needs are swept now and every hour
    // (§6.4, E07-07); the task lives until shutdown.
    // The launcher Git hooks call (§13, E23-02), pointed at this binary at every start, so
    // moving or updating the app never breaks installed hooks.
    match std::env::current_exe() {
        Ok(exe) => {
            if let Err(e) = crate::git::hooks::write_launcher(&started.paths.data, &exe) {
                tracing::warn!(error = %e, "can't write the Git hook launcher");
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, "can't find the engine binary for the Git hook launcher")
        }
    }
    let git_detection = {
        let (git, bus, db) = (Arc::clone(&git), Arc::clone(&bus), Arc::clone(&database));
        let worktrees = crate::git::worktree::Worktrees::new(&started.paths.data);
        // Git's `core.hooksPath` when hooks are off (E07-02): emptied at every start.
        let no_hooks = started.paths.data.join("git").join("no-hooks");
        tokio::spawn(async move {
            let detection = crate::git::detect(&crate::git::Search::system()).await;
            match &detection {
                Detection::Ready(g) => {
                    tracing::info!(version = %g.version, "git found");
                    match crate::git::cli::GitCli::new(g.path.clone(), no_hooks) {
                        Ok(cli) => git.set_cli(cli),
                        Err(e) => tracing::error!(error = %e, "can't prepare the Git hooks folder"),
                    }
                }
                Detection::Unavailable { code, message, .. } => {
                    tracing::warn!(code, message = message.as_str(), "git unavailable")
                }
            }
            git.set(detection);
            bus.publish("engine", "git", git.json());
            let Ok(cli) = git.cli() else { return };
            loop {
                match worktrees.sweep(&db, &cli).await {
                    Ok(s) if s.removed > 0 => {
                        tracing::info!(removed = s.removed, kept = s.kept, "run worktrees swept")
                    }
                    Ok(_) => {}
                    Err(e) => tracing::warn!(error = %e, "run worktree sweep failed"),
                }
                tokio::time::sleep(crate::git::worktree::SWEEP_EVERY).await;
            }
        })
    };
    // Container runtime (§10.2, E08-01): detected in the background like Git; the `runtime`
    // field of `engine.status` says "checking" until a `runtime` event announces the result.
    // A runtime (or version) without a cached capability report is checked (E08-02). Then
    // this install's orphaned containers, networks and volumes are swept now and every hour
    // (§8.4, E06-05); the task lives until shutdown.
    // The built-in catalogue (Catalogue Spec §8), installed as the head unless a newer one is.
    if let Some(bundle) = crate::catalogue::BASELINE {
        let db = Arc::clone(&database);
        let dir = started.paths.data.join("catalogue");
        tokio::spawn(async move {
            match crate::catalogue::install_baseline(
                &db,
                &dir,
                bundle,
                crate::catalogue::TRUSTED_KEYS,
            )
            .await
            {
                Ok(Some(v)) => tracing::info!(version = %v.version, "built-in catalogue in use"),
                Ok(None) => tracing::info!("a newer catalogue than the built-in one is installed"),
                Err(e) => tracing::warn!(code = e.code(), error = %e, "built-in catalogue refused"),
            }
        });
    }
    let runtime_detection = {
        let (runtime, bus, db) = (
            Arc::clone(&runtime),
            Arc::clone(&bus),
            Arc::clone(&database),
        );
        let jobs = Arc::clone(&jobs);
        let leftovers = Arc::clone(&leftovers);
        tokio::spawn(async move {
            runtime.refresh(Some(&db)).await;
            let removed = leftovers.drain().await;
            if removed > 0 {
                tracing::info!(removed, "interrupted jobs' containers removed");
            }
            let status = runtime.json();
            match status["state"].as_str() {
                Some("ready") => tracing::info!(
                    product = status["product"].as_str().unwrap_or_default(),
                    api = status["api_version"].as_str().unwrap_or_default(),
                    "container runtime found"
                ),
                _ => tracing::warn!("no container runtime answered"),
            }
            bus.publish("engine", "runtime", status);
            if crate::runtime::check::auto_check_enabled() {
                check_if_new(&runtime, &db, &jobs).await;
            }
            loop {
                if let Some(docker) = runtime.docker() {
                    match crate::runtime::sweep::sweep(&docker, &db, &install).await {
                        Ok(s) if s.removed > 0 => {
                            tracing::info!(removed = s.removed, kept = s.kept, "orphans swept")
                        }
                        Ok(_) => {}
                        Err(e) => tracing::warn!(error = %e, "orphan sweep failed"),
                    }
                }
                tokio::time::sleep(crate::runtime::sweep::SWEEP_EVERY).await;
            }
        })
    };
    // Remote-branch polling (§13, E23-03): due triggers checked every 15 s until shutdown.
    let poller = crate::pipeline::poll::Poller::new(Arc::clone(&pipelines));
    let polling = poller.spawn();
    // Approvals past their expiry (§7.4, E24-01): expired at start and every minute.
    let approval_sweep =
        crate::approvals::spawn_sweep(pipelines.machines().clone(), Arc::clone(&database));
    let mut ops = EngineOps::new(Arc::clone(&lifecycle))
        .with_database(Arc::clone(&database))
        .with_jobs(jobs)
        .with_pipelines(Arc::clone(&pipelines))
        .with_poller(poller)
        .with_plan_passwords(plan_passwords)
        .with_vault(vault)
        .with_git(git)
        .with_runtime(runtime)
        .with_data(started.paths.data.clone())
        .with_events(Arc::clone(&bus));
    if let Some(r) = reconciliation {
        ops = ops.with_reconciliation(r);
    }
    if let Some(l) = logging {
        ops = ops.with_logging(l);
    }
    let ops = Arc::new(ops);
    // Listen for OS signals before clients can find the engine, so a signal is always a safe
    // cancel rather than an abrupt end.
    let signals =
        os_signals::listen().map_err(|e| failed(format!("can't listen for OS signals: {e}")))?;
    started.publish(listener.endpoint(), &token)?;
    lifecycle.mark_ready();
    tracing::info!(
        pid = std::process::id(),
        version = crate::ENGINE_VERSION,
        endpoint = listener.endpoint(),
        "engine ready"
    );

    let signals = {
        let lifecycle = Arc::clone(&lifecycle);
        tokio::spawn(async move {
            let name = signals.recv().await;
            tracing::info!(signal = name, "OS shutdown signal; cancelling safely");
            eprintln!("veltrix-engine: {name} received; cancelling safely");
            lifecycle.request_shutdown(ShutdownMode::Cancel);
        })
    };

    let audit_check = tokio::spawn(weekly_audit_verification(Arc::clone(&database)));
    let pruning = tokio::spawn(hourly_pruning(Arc::clone(&database)));

    let (closing_tx, _) = watch::channel(false);
    let mut connections = JoinSet::new();
    let accept_loop = async {
        loop {
            match listener.accept().await {
                Ok(Incoming::Accepted(conn)) => {
                    let mut closing = closing_tx.subscribe();
                    let (handshake, ops) = (Arc::clone(&handshake), Arc::clone(&ops));
                    connections.spawn(async move {
                        // Bind the whole connection: an async block captures only the fields it
                        // uses, and the connection's slot (E04-01 limit) must live as long as
                        // the connection does.
                        let conn = conn;
                        let closing = async move {
                            let _ = closing.wait_for(|c| *c).await;
                        };
                        connection::serve(conn.stream, &handshake, ops.as_ref(), closing).await;
                    });
                }
                Ok(Incoming::Rejected(why)) => tracing::warn!("{why}"),
                Err(e) => {
                    tracing::error!("accept failed: {e}");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
        }
    };
    let report = tokio::select! {
        never = accept_loop => match never {},
        report = lifecycle.wait_for_exit(SAFE_CANCEL_BUDGET) => report,
    };
    if report.unfinished > 0 {
        tracing::warn!(
            unfinished = report.unfinished,
            "jobs didn't reach a safe point in time; they will be marked interrupted at the next start"
        );
    }
    tracing::info!(state = %lifecycle.state(), "engine exiting");

    // Close connections between requests, letting replies in progress (such as the answer to
    // engine.shutdown) finish, then remove engine.json so clients don't find a dead engine.
    closing_tx.send_replace(true);
    let _ = tokio::time::timeout(CLOSE_GRACE, async {
        while connections.join_next().await.is_some() {}
    })
    .await;
    signals.abort();
    audit_check.abort();
    pruning.abort();
    git_detection.abort();
    polling.abort();
    approval_sweep.abort();
    runtime_detection.abort();
    batching.abort();
    let _ = std::fs::remove_file(started.paths.info_file());
    drop(listener); // removes the Unix socket
    // The writer finishes queued writes and checkpoints the WAL before the process exits.
    drop(database);
    os_signals::exit_complete();
    Ok(())
}

/// How often the audit chain is verified in the background (§14).
pub const AUDIT_VERIFY_INTERVAL: Duration = Duration::from_secs(7 * 24 * 3600);

/// Verifies the audit chain once a week while the engine runs and logs the outcome. A broken
/// chain is an error in the engine log; notifications follow with E06.
async fn weekly_audit_verification(database: Arc<Database>) {
    loop {
        tokio::time::sleep(AUDIT_VERIFY_INTERVAL).await;
        let result = database
            .read(|c| {
                let tx = c.unchecked_transaction()?;
                crate::audit::verify(&tx)
            })
            .await;
        match result {
            Ok(v) if v.first_broken.is_none() => {
                tracing::info!(checked = v.checked, "audit chain verified")
            }
            Ok(v) => tracing::error!(
                result = %crate::ops::verification_json(&v),
                "audit chain is broken"
            ),
            Err(e) => tracing::error!("audit verification failed: {e}"),
        }
    }
}

/// How often expired protocol state is deleted.
pub const PRUNE_INTERVAL: Duration = Duration::from_secs(3600);

/// Deletes expired idempotency keys (§4.9) and confirmation challenges (§4.11) every
/// [`PRUNE_INTERVAL`] while the engine runs (SQLite spec §6 retention).
async fn hourly_pruning(database: Arc<Database>) {
    loop {
        tokio::time::sleep(PRUNE_INTERVAL).await;
        for (what, pruned) in [
            (
                "idempotency keys",
                crate::idempotency::prune(&database).await,
            ),
            (
                "confirmation challenges",
                crate::confirm::prune(&database).await,
            ),
        ] {
            match pruned {
                Ok(0) => {}
                Ok(n) => tracing::debug!(deleted = n, "expired {what} deleted"),
                Err(e) => tracing::error!("can't delete expired {what}: {e}"),
            }
        }
    }
}

/// How long exiting waits for connections to finish the reply they are writing.
const CLOSE_GRACE: Duration = Duration::from_secs(2);

/// Starts the capability check when the runtime in use has no cached report (E08-02).
async fn check_if_new(
    runtime: &crate::runtime::RuntimeState,
    db: &Database,
    jobs: &crate::jobs::Scheduler,
) {
    let Some((_, info, _)) = runtime.selected() else {
        return;
    };
    let id = crate::runtime::check::identity(&info);
    if !matches!(crate::runtime::check::cached(db, &id).await, Ok(None)) {
        return;
    }
    let submitted = match crate::runtime::check::submission() {
        Ok(s) => jobs.submit(s).await,
        Err(e) => Err(e),
    };
    match submitted {
        Ok((job, _)) => tracing::info!(job = job.as_str(), "checking the container runtime"),
        Err(e) => tracing::warn!(error = e.message.as_str(), "can't start the runtime check"),
    }
}
