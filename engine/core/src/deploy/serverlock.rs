//! The server-side lock (Deployment Spec §9; backlog E29-02, owner decisions 2026-12-30).
//!
//! `<app_root>/.veltrix/deploy.lock`, a JSON file (mode 0600) naming the deployment, its
//! project and environment, the machine holding it, its current step and three server times:
//! `acquired_at`, `refreshed_at`, `expires_at`. It's handled only through the `lock.*` remote
//! actions, as the deploy user:
//!
//! - **Acquire**: written to a temporary file, then hard-linked into place. `ln` fails when the
//!   lock exists, so exactly one acquirer wins.
//! - **Refresh** every 2 minutes and before each step: checked ours, replaced by rename, read
//!   back. When it's no longer ours, the deployment stops at its next safe point with
//!   `LOCK_LOST`.
//! - **Release**: removes the lock only when it's ours.
//! - **Take over** a stale lock (server time past `expires_at`): renamed aside as evidence (the
//!   last 5 are kept), only if it's still the lock that was seen.
//!
//! Refresh, release and take over hold `flock` on `deploy.lock.guard` from their check to their
//! change, so two machines can't both take a lock over, nor move aside the winner's new one.
//!
//! A lock held by another deployment that's still fresh is waited for, looking every 30
//! seconds for up to 15 minutes (`LOCK_HELD`). A stale one pauses the deployment: its job
//! waits like an approval does, the engine lock is kept, and `deployment.lock.takeover`
//! (high-risk, native dialog N-3) lets it proceed. Cancelling ends it with `LOCK_STALE`.
//! While it waits, the lock seen is kept on the engine lock's row (`locks.server_lock_holder`,
//! `locks.takeover`), so `deployment.get` can show who holds it.
//!
//! The holder is named by this computer's host name, the OS user, and `machine_id`, a hash of
//! the engine's random install ID (not a hardware identifier). A device-name setting can
//! replace the host name later.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tokio::sync::Mutex;

use super::{Deployment, db_error, internal};
use crate::audit::{self, AuditEvent};
use crate::cancel::{CancelToken, Cancelled};
use crate::db::Database;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::uuid_string;
use crate::remote::{self, Authority, Context};
use crate::ssh::{Connection, HostKeys, Target};

/// The lock file, relative to the app root.
pub const FILE: &str = ".veltrix/deploy.lock";

/// A logger that can outlive the call (the refresher uses it).
pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

/// The lock's timings (§9.2, §9.3). Tests shorten them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// Seconds a lock lasts without a refresh.
    pub ttl: u64,
    /// How often it's refreshed while held.
    pub refresh: Duration,
    /// How often a lock held by someone else is looked at again.
    pub poll: Duration,
    /// How long a fresh lock held by someone else is waited for.
    pub wait: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            ttl: 600,
            refresh: Duration::from_secs(120),
            poll: Duration::from_secs(30),
            wait: Duration::from_secs(15 * 60),
        }
    }
}

/// Who holds a lock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holder {
    pub machine_label: String,
    pub machine_id: String,
    pub os_user: String,
}

/// The lock file (§9.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockFile {
    pub version: u32,
    pub deployment_id: String,
    pub project: String,
    pub environment: String,
    pub holder: Holder,
    pub veltrix_version: String,
    pub step: String,
    pub acquired_at: i64,
    pub refreshed_at: i64,
    pub expires_at: i64,
}

/// This machine, as a lock names it.
pub async fn holder(db: &Database) -> Holder {
    let label = tokio::process::Command::new("hostname")
        .output()
        .await
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".into());
    let os_user = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "unknown".into());
    let machine_id = crate::runtime::sweep::install_label(db)
        .await
        .map(|l| format!("sha256:{l}"))
        .unwrap_or_else(|_| "unknown".into());
    Holder {
        machine_label: label,
        machine_id,
        os_user,
    }
}

/// The lock's content without its times and closing brace: the actions append the server
/// times, so `expires_at` is always last.
pub fn content(d: &Deployment, holder: &Holder, step: &str) -> String {
    let mut s = json!({
        "version": 1,
        "deployment_id": uuid_string(&d.id),
        "project": d.slug,
        "environment": d.environment,
        "holder": holder,
        "veltrix_version": crate::ENGINE_VERSION,
        "step": step,
    })
    .to_string();
    s.pop();
    s
}

/// What `lock.read` found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    Free,
    /// Ours (a resumed deployment).
    Ours(LockFile),
    /// Another deployment's, not yet expired.
    Fresh(LockFile),
    /// Another deployment's, expired by server time.
    Stale(LockFile),
    /// A lock file VELTRIX can't read (its raw content).
    Unreadable(String),
}

/// `lock.read`'s output: the server time, then the lock's content when there is one.
pub fn parse_read(out: &str) -> Result<(i64, Option<String>), RpcError> {
    let out = out.trim();
    let (first, rest) = out.split_once('\n').unwrap_or((out, ""));
    let now = first
        .trim()
        .parse()
        .map_err(|_| internal(format!("the server's time can't be read: {first:?}")))?;
    let rest = rest.trim();
    Ok((now, (!rest.is_empty()).then(|| rest.to_owned())))
}

/// Which case a lock is, for deployment `ours` at server time `now`.
pub fn classify(now: i64, lock: Option<&str>, ours: &str) -> Seen {
    let Some(raw) = lock else {
        return Seen::Free;
    };
    match serde_json::from_str::<LockFile>(raw) {
        Err(_) => Seen::Unreadable(raw.chars().take(2000).collect()),
        Ok(l) if l.deployment_id == ours => Seen::Ours(l),
        Ok(l) if now > l.expires_at => Seen::Stale(l),
        Ok(l) => Seen::Fresh(l),
    }
}

/// An action's `<result> <server time>`.
fn result_of(out: &str) -> Result<(String, i64), RpcError> {
    let mut parts = out.split_whitespace();
    match (parts.next(), parts.next().and_then(|t| t.parse().ok())) {
        (Some(word), Some(now)) => Ok((word.to_owned(), now)),
        _ => Err(internal(format!("unexpected lock output: {out:?}"))),
    }
}

/// The lock actions on one server, reconnecting once when the connection was lost.
pub struct Remote {
    target: Target,
    pinned: HostKeys,
    key: Arc<russh::keys::PrivateKey>,
    conn: Option<Connection>,
    ctx: Context,
    root: String,
}

impl std::fmt::Debug for Remote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Remote")
            .field("target", &self.target)
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

fn param(pairs: &[(&str, Value)]) -> Map<String, Value> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

impl Remote {
    /// For deployment `job` at `root` on `target`.
    pub fn new(
        target: Target,
        pinned: HostKeys,
        key: Arc<russh::keys::PrivateKey>,
        root: String,
        job: [u8; 16],
    ) -> Self {
        let mut ctx = Context::new(vec![root.clone()]);
        ctx.authority = Some(Authority::Deployment(job));
        Self {
            target,
            pinned,
            key,
            conn: None,
            ctx,
            root,
        }
    }

    /// For deployment `d`, as its server's deploy user with the deploy key from the vault.
    pub async fn open(
        db: &Database,
        vault: Option<&crate::vault::VaultState>,
        d: &Deployment,
    ) -> Result<Self, RpcError> {
        let server_id = d
            .server
            .ok_or_else(|| internal("this deployment has no server"))?;
        let Some(crate::vault::VaultState::Ready(v)) = vault else {
            return Err(RpcError::veltrix(
                "VAULT_NOT_OPENED",
                "the vault isn't available, and the deploy key lives there",
                json!({}),
            ));
        };
        let server = crate::hostkeys::server(db, server_id).await?;
        let key = crate::serverkeys::load_for(
            db,
            v,
            server_id,
            "lock the server for a deployment",
            crate::serverkeys::Role::Deploy,
        )
        .await?;
        let pinned = crate::hostkeys::pinned(db, server_id).await?;
        Ok(Self::new(
            server.target(),
            pinned,
            key,
            d.app_root.clone(),
            d.id,
        ))
    }

    async fn run(
        &mut self,
        action: &str,
        params: &Map<String, Value>,
        stdin: Option<&[u8]>,
    ) -> Result<String, RpcError> {
        let mut tried = false;
        loop {
            let conn = match self.conn.take() {
                Some(c) => c,
                None => {
                    crate::ssh::connect(&self.target, &self.pinned, Arc::clone(&self.key)).await?
                }
            };
            match remote::run(&conn, &mut self.ctx, action, params, false, stdin).await {
                Ok(o) => {
                    self.conn = Some(conn);
                    return Ok(String::from_utf8_lossy(&o.stdout).trim().to_owned());
                }
                // A lost connection is opened again, once.
                Err(e) if !tried && e.data["code"] == "SSH_UNREACHABLE" => tried = true,
                Err(e) => {
                    self.conn = Some(conn);
                    return Err(e);
                }
            }
        }
    }

    /// The server time and the lock's content.
    pub async fn read(&mut self) -> Result<(i64, Option<String>), RpcError> {
        let p = param(&[("root", json!(self.root))]);
        parse_read(&self.run("lock.read", &p, None).await?)
    }

    /// Whether the lock was acquired, and the server time.
    pub async fn acquire(
        &mut self,
        content: &str,
        id: &str,
        ttl: u64,
    ) -> Result<(bool, i64), RpcError> {
        let p = param(&[
            ("root", json!(self.root)),
            ("id", json!(id)),
            ("ttl", json!(ttl)),
        ]);
        let (word, now) = result_of(
            &self
                .run("lock.acquire", &p, Some(content.as_bytes()))
                .await?,
        )?;
        Ok((word == "acquired", now))
    }

    /// Whether the lock is still ours after the refresh, and the server time.
    pub async fn refresh(
        &mut self,
        content: &str,
        id: &str,
        ttl: u64,
        acquired: i64,
    ) -> Result<(bool, i64), RpcError> {
        let p = param(&[
            ("root", json!(self.root)),
            ("id", json!(id)),
            ("ttl", json!(ttl)),
            ("acquired", json!(acquired)),
        ]);
        let (word, now) = result_of(
            &self
                .run("lock.refresh", &p, Some(content.as_bytes()))
                .await?,
        )?;
        Ok((word == "ok", now))
    }

    /// Whether our lock was removed (`false`: it wasn't ours, or there was none).
    pub async fn release(&mut self, id: &str) -> Result<bool, RpcError> {
        let p = param(&[("root", json!(self.root)), ("id", json!(id))]);
        let (word, _) = result_of(&self.run("lock.release", &p, None).await?)?;
        Ok(word == "released")
    }

    /// Moves the stale lock of deployment `holder` (expiring at `expires`) aside: `moved`, or
    /// `gone`, `changed` or `fresh` when it's no longer that stale lock.
    pub async fn take_over(&mut self, holder: &str, expires: i64) -> Result<String, RpcError> {
        let p = param(&[
            ("root", json!(self.root)),
            ("id", json!(holder)),
            ("expires", json!(expires)),
        ]);
        Ok(result_of(&self.run("lock.take_over", &p, None).await?)?.0)
    }
}

// ---------------------------------------------------------------- the engine lock's row

async fn note(
    db: &Database,
    d: &Deployment,
    holder: Option<&LockFile>,
    takeover: Option<&str>,
) -> Result<(), RpcError> {
    let (env, id) = (d.environment_id, d.id);
    let holder = holder.map(|h| json!(h).to_string());
    let takeover = takeover.map(str::to_owned);
    db.write(move |tx| {
        tx.execute(
            "UPDATE locks SET server_lock_holder = ?1, takeover = ?2 WHERE environment_id = ?3 AND deployment_id = ?4",
            rusqlite::params![holder, takeover, env.as_slice(), id.as_slice()],
        )
        .map(drop)
    })
    .await
    .map_err(db_error)
}

async fn set_server_lock(
    db: &Database,
    d: &Deployment,
    state: &str,
    expires: Option<i64>,
) -> Result<(), RpcError> {
    let (env, id, state) = (d.environment_id, d.id, state.to_owned());
    db.write(move |tx| {
        tx.execute(
            "UPDATE locks SET server_lock = ?1, server_lock_expires_at = ?2, server_lock_holder = NULL, takeover = NULL
             WHERE environment_id = ?3 AND deployment_id = ?4",
            rusqlite::params![state, expires, env.as_slice(), id.as_slice()],
        )
        .map(drop)
    })
    .await
    .map_err(db_error)
}

async fn takeover_state(db: &Database, d: &Deployment) -> Result<Option<String>, RpcError> {
    let (env, id) = (d.environment_id, d.id);
    db.read(move |c| {
        use rusqlite::OptionalExtension;
        c.query_row(
            "SELECT takeover FROM locks WHERE environment_id = ?1 AND deployment_id = ?2",
            rusqlite::params![env.as_slice(), id.as_slice()],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()
        .map(Option::flatten)
    })
    .await
    .map_err(db_error)
}

fn when(server_time: i64) -> String {
    u64::try_from(server_time)
        .ok()
        .map(|s| crate::instance::rfc3339_utc_millis(s.saturating_mul(1000)))
        .unwrap_or_default()
}

fn holder_details(l: &LockFile) -> Value {
    json!({
        "deployment_id": l.deployment_id,
        "machine_label": l.holder.machine_label,
        "os_user": l.holder.os_user,
        "step": l.step,
        "acquired_at": when(l.acquired_at),
        "expires_at": when(l.expires_at),
    })
}

fn held_error(d: &Deployment, l: &LockFile) -> RpcError {
    RpcError::veltrix(
        "LOCK_HELD",
        format!(
            "{} has been locked by a deployment from {} for 15 minutes (step: {})",
            d.environment, l.holder.machine_label, l.step
        ),
        holder_details(l),
    )
}

fn unreadable(d: &Deployment, raw: &str) -> RpcError {
    RpcError::veltrix(
        "LOCK_HELD",
        format!(
            "{}'s server has a lock file VELTRIX can't read ({}/{FILE}); if nothing is deploying there, remove it on the server",
            d.environment, d.app_root
        ),
        json!({ "content": raw }),
    )
}

/// `LOCK_LOST` for deployment `d`.
pub fn lost_error(d: &Deployment) -> RpcError {
    RpcError::veltrix(
        "LOCK_LOST",
        format!(
            "another machine took over {}'s server lock during this deployment",
            d.environment
        ),
        json!({ "deployment_id": uuid_string(&d.id) }),
    )
}

/// The server lock, held. Refreshed in the background until [`Held::release`].
pub struct Held {
    remote: Arc<Mutex<Remote>>,
    deployment: Deployment,
    holder: Holder,
    db: Arc<Database>,
    step: Arc<StdMutex<String>>,
    acquired: i64,
    ttl: u64,
    lost: Arc<AtomicBool>,
    refresher: tokio::task::JoinHandle<()>,
    /// The stale lock this deployment took over, when it did: the previous deployment
    /// ended uncleanly.
    pub took_over: Option<LockFile>,
}

impl std::fmt::Debug for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Held")
            .field("deployment", &uuid_string(&self.deployment.id))
            .field("lost", &self.lost())
            .finish_non_exhaustive()
    }
}

struct Refresh {
    remote: Arc<Mutex<Remote>>,
    deployment: Deployment,
    holder: Holder,
    db: Arc<Database>,
    step: Arc<StdMutex<String>>,
    acquired: i64,
    ttl: u64,
}

impl Refresh {
    /// One refresh: `Ok(false)` when the lock is no longer ours.
    async fn once(&self) -> Result<bool, RpcError> {
        let step = self
            .step
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let body = content(&self.deployment, &self.holder, &step);
        let id = uuid_string(&self.deployment.id);
        let (ok, now) = self
            .remote
            .lock()
            .await
            .refresh(&body, &id, self.ttl, self.acquired)
            .await?;
        if ok {
            let expires = now.saturating_add(i64::try_from(self.ttl).unwrap_or(i64::MAX));
            set_server_lock(&self.db, &self.deployment, "held", Some(expires)).await?;
        }
        Ok(ok)
    }
}

impl Held {
    fn refresh(&self) -> Refresh {
        Refresh {
            remote: Arc::clone(&self.remote),
            deployment: self.deployment.clone(),
            holder: self.holder.clone(),
            db: Arc::clone(&self.db),
            step: Arc::clone(&self.step),
            acquired: self.acquired,
            ttl: self.ttl,
        }
    }

    /// Whether another machine took the lock over.
    pub fn lost(&self) -> bool {
        self.lost.load(Ordering::SeqCst)
    }

    /// The step the lock file names from the next refresh on.
    pub fn set_step(&self, step: &str) {
        step.clone_into(
            &mut self
                .step
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
    }

    /// Refreshes now (before a step): `LOCK_LOST` when it's no longer ours. A server that
    /// can't be reached isn't an error here: the step that follows will find out.
    pub async fn refresh_now(&self) -> Result<(), RpcError> {
        if self.lost() {
            return Err(lost_error(&self.deployment));
        }
        match self.refresh().once().await {
            Ok(true) | Err(_) => Ok(()),
            Ok(false) => {
                self.lost.store(true, Ordering::SeqCst);
                Err(lost_error(&self.deployment))
            }
        }
    }

    /// Stops refreshing and removes the lock if it's still ours.
    pub async fn release(self, log: &(dyn Fn(&str) + Sync)) {
        let id = uuid_string(&self.deployment.id);
        let released = {
            // The refresher is stopped only between refreshes: one cut off half-way could still
            // run on the server and put the lock back after it's removed.
            let mut remote = self.remote.lock().await;
            self.refresher.abort();
            remote.release(&id).await
        };
        match &released {
            Ok(true) => log("Server lock released"),
            Ok(false) => log("The server lock was no longer this deployment's; left as it is"),
            Err(e) => log(&format!(
                "The server lock couldn't be released ({}); it expires on its own",
                e.message
            )),
        }
        let state = if matches!(released, Ok(true)) {
            "released"
        } else {
            "unknown"
        };
        let _ = set_server_lock(&self.db, &self.deployment, state, None).await;
    }
}

/// Takes deployment `d`'s server lock (§9.3): waits for a fresh lock held by another
/// deployment, pauses for `deployment.lock.takeover` on a stale one, and refreshes it in the
/// background once held. The engine lock must be held.
#[allow(clippy::too_many_arguments)]
pub async fn take(
    db: &Arc<Database>,
    vault: Option<&crate::vault::VaultState>,
    scheduler: &crate::jobs::Scheduler,
    d: &Deployment,
    job: [u8; 16],
    token: &CancelToken,
    timing: Timing,
    log: Log,
) -> Result<Held, RpcError> {
    let remote = Remote::open(db, vault, d).await?;
    take_with(db, remote, scheduler, d, job, token, timing, log).await
}

/// [`take`] with the remote given (tests).
#[allow(clippy::too_many_arguments)]
pub async fn take_with(
    db: &Arc<Database>,
    mut remote: Remote,
    scheduler: &crate::jobs::Scheduler,
    d: &Deployment,
    job: [u8; 16],
    token: &CancelToken,
    timing: Timing,
    log: Log,
) -> Result<Held, RpcError> {
    let me = holder(db).await;
    let id = uuid_string(&d.id);
    let body = content(d, &me, "locking");
    let start = Instant::now();
    let mut said: Option<String> = None;
    let mut took_over: Option<LockFile> = None;
    let sleep = |t: Duration| async move {
        tokio::select! {
            () = tokio::time::sleep(t) => Ok(()),
            reason = token.cancelled() => Err(RpcError::from(Cancelled { reason })),
        }
    };
    let (acquired, refreshed) = loop {
        token.checkpoint()?;
        let (now, raw) = remote.read().await?;
        match classify(now, raw.as_deref(), &id) {
            Seen::Free => {
                let (won, now) = remote.acquire(&body, &id, timing.ttl).await?;
                if won {
                    break (now, now);
                }
                // Someone else won the race: look again.
            }
            Seen::Ours(l) => {
                // A resumed deployment: ours already.
                let (ok, now) = remote
                    .refresh(&body, &id, timing.ttl, l.acquired_at)
                    .await?;
                if ok {
                    break (l.acquired_at, now);
                }
            }
            Seen::Unreadable(raw) => return Err(unreadable(d, &raw)),
            Seen::Fresh(l) => {
                if said.as_deref() != Some(l.deployment_id.as_str()) {
                    log(&format!(
                        "{} is being deployed from {} (since {}, step: {}). Waiting…",
                        d.environment,
                        l.holder.machine_label,
                        when(l.acquired_at),
                        l.step
                    ));
                    said = Some(l.deployment_id.clone());
                    note(db, d, Some(&l), None).await?;
                }
                if start.elapsed() >= timing.wait {
                    return Err(held_error(d, &l));
                }
                sleep(timing.poll).await?;
            }
            Seen::Stale(l) => {
                if decide_takeover(db, &mut remote, scheduler, d, job, token, timing, &l, &log)
                    .await?
                {
                    took_over = Some(l);
                }
                said = None;
            }
        }
    };
    let expires = refreshed.saturating_add(i64::try_from(timing.ttl).unwrap_or(i64::MAX));
    set_server_lock(db, d, "held", Some(expires)).await?;
    log("Server lock taken");
    let lost = Arc::new(AtomicBool::new(false));
    let step = Arc::new(StdMutex::new("locking".to_owned()));
    let remote = Arc::new(Mutex::new(remote));
    let refresh = Refresh {
        remote: Arc::clone(&remote),
        deployment: d.clone(),
        holder: me.clone(),
        db: Arc::clone(db),
        step: Arc::clone(&step),
        acquired,
        ttl: timing.ttl,
    };
    let refresher = {
        let lost = Arc::clone(&lost);
        let log = Arc::clone(&log);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(timing.refresh).await;
                match refresh.once().await {
                    Ok(true) => {}
                    Ok(false) => {
                        lost.store(true, Ordering::SeqCst);
                        log(
                            "Another machine took over the server lock: stopping at the next safe point",
                        );
                        break;
                    }
                    Err(e) => log(&format!(
                        "The server lock couldn't be refreshed ({}); trying again",
                        e.message
                    )),
                }
            }
        })
    };
    Ok(Held {
        remote,
        deployment: d.clone(),
        holder: me,
        db: Arc::clone(db),
        step,
        acquired,
        ttl: timing.ttl,
        lost,
        refresher,
        took_over,
    })
}

/// A stale lock: waits for `deployment.lock.takeover`, then moves the lock aside. `true` when
/// it was taken over; `false` when it changed meanwhile (look again).
#[allow(clippy::too_many_arguments)]
async fn decide_takeover(
    db: &Arc<Database>,
    remote: &mut Remote,
    scheduler: &crate::jobs::Scheduler,
    d: &Deployment,
    job: [u8; 16],
    token: &CancelToken,
    timing: Timing,
    l: &LockFile,
    log: &Log,
) -> Result<bool, RpcError> {
    note(db, d, Some(l), Some("asked")).await?;
    log(&format!(
        "{}'s server lock from {} (step: {}) expired at {}: it looks abandoned. Take it over, or cancel",
        d.environment,
        l.holder.machine_label,
        l.step,
        when(l.expires_at)
    ));
    scheduler.wait_for_approval(job, "stale_lock", d.id).await?;
    let mut looked = Instant::now();
    let mut unreachable = false;
    let decided = loop {
        if token.reason().is_some() {
            break Err(RpcError::veltrix(
                "LOCK_STALE",
                format!(
                    "{}'s server lock from {} looks abandoned and wasn't taken over",
                    d.environment, l.holder.machine_label
                ),
                holder_details(l),
            ));
        }
        match takeover_state(db, d).await {
            Ok(Some(t)) if t == "approved" => break Ok(true),
            Ok(_) => {}
            Err(e) => break Err(e),
        }
        if looked.elapsed() >= timing.poll {
            looked = Instant::now();
            match remote.read().await {
                Ok((now, raw)) => {
                    unreachable = false;
                    if classify(now, raw.as_deref(), &uuid_string(&d.id)) != Seen::Stale(l.clone())
                    {
                        log("The server lock changed while waiting: looking again");
                        break Ok(false);
                    }
                }
                // Waiting for a person can take hours: a lost connection doesn't end it.
                Err(e) if !unreachable => {
                    unreachable = true;
                    log(&format!(
                        "The server lock couldn't be read ({}); still waiting",
                        e.message
                    ));
                }
                Err(_) => {}
            }
        }
        tokio::time::sleep(super::LOOK).await;
    };
    let _ = scheduler.end_wait(job, d.id).await;
    if decided.is_err() {
        let _ = note(db, d, Some(l), None).await;
    }
    if !decided? {
        note(db, d, None, None).await?;
        return Ok(false);
    }
    let outcome = remote.take_over(&l.deployment_id, l.expires_at).await?;
    note(db, d, None, None).await?;
    if outcome != "moved" {
        log("The stale lock changed before it was taken over: looking again");
        return Ok(false);
    }
    log(&format!(
        "Took over the stale lock from {}: the previous deployment ({}) ended uncleanly at step {}",
        l.holder.machine_label, l.deployment_id, l.step
    ));
    let (project, id) = (d.project, d.id);
    let data = json!({ "environment": d.environment, "previous": holder_details(l) });
    db.write(move |tx| {
        let mut event = AuditEvent::new("deployment.lock.takeover", data);
        event.project_id = Some(project);
        event.subject_type = Some("deployment".into());
        event.subject_id = Some(id);
        event.correlation_id = Some(id);
        audit::record(tx, &event).map(drop)
    })
    .await
    .map_err(db_error)?;
    Ok(true)
}

// ---------------------------------------------------------------- deployment.lock.takeover

/// The stale lock deployment `id` is waiting on.
async fn asked(db: &Database, project: [u8; 16], id: [u8; 16]) -> Result<LockFile, RpcError> {
    let d = super::get(db, project, id).await?["deployment"].clone();
    let held: Option<(Option<String>, Option<String>)> = db
        .read(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row(
                "SELECT takeover, server_lock_holder FROM locks WHERE deployment_id = ?1",
                [id.as_slice()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
        })
        .await
        .map_err(db_error)?;
    match held {
        Some((Some(t), Some(holder))) if t == "asked" => {
            serde_json::from_str(&holder).map_err(internal)
        }
        _ => Err(RpcError::veltrix(
            "DEPLOY_NOT_AWAITING_TAKEOVER",
            "this deployment isn't waiting to take over a stale lock",
            json!({ "deployment_id": uuid_string(&id), "state": d["state"] }),
        )),
    }
}

/// What taking over asks the user to confirm in the native dialog (N-3, high-risk).
pub async fn takeover_requirement(
    db: &Database,
    project: [u8; 16],
    id: [u8; 16],
) -> Result<crate::confirm::Requirement, RpcError> {
    let l = asked(db, project, id).await?;
    let text = format!(
        "Take over {}'s server lock?\n\nHeld by {} ({}) for deployment {}, last step: {}. It expired at {}.\n\n\
         If that deployment is still running, both will change the server at once. The previous \
         deployment may have stopped half-way, so check the environment after this one.",
        l.environment,
        l.holder.machine_label,
        l.holder.os_user,
        l.deployment_id,
        l.step,
        when(l.expires_at),
    );
    Ok(crate::confirm::Requirement::new(text)
        .bind("deployment_id", json!(uuid_string(&id)))
        .bind("holder", json!(l.deployment_id))
        .bind("expires_at", json!(l.expires_at)))
}

/// `deployment.lock.takeover`: lets the paused deployment take the stale lock over (audited).
pub async fn approve_takeover(
    db: &Database,
    project: [u8; 16],
    id: [u8; 16],
    correlation_id: Option<[u8; 16]>,
) -> Result<Value, RpcError> {
    let l = asked(db, project, id).await?;
    let data = json!({ "deployment_id": uuid_string(&id), "previous": holder_details(&l) });
    let changed = db
        .write(move |tx| {
            let n = tx.execute(
                "UPDATE locks SET takeover = 'approved' WHERE deployment_id = ?1 AND takeover = 'asked'",
                [id.as_slice()],
            )?;
            if n == 1 {
                let mut event = AuditEvent::new("deployment.lock.takeover_approved", data);
                event.project_id = Some(project);
                event.subject_type = Some("deployment".into());
                event.subject_id = Some(id);
                event.correlation_id = Some(correlation_id.unwrap_or(id));
                audit::record(tx, &event)?;
            }
            Ok(n)
        })
        .await
        .map_err(db_error)?;
    if changed != 1 {
        return Err(RpcError::veltrix(
            "DEPLOY_NOT_AWAITING_TAKEOVER",
            "the deployment stopped waiting in the meantime",
            json!({ "deployment_id": uuid_string(&id) }),
        ));
    }
    Ok(json!({ "deployment_id": uuid_string(&id), "holder": l.deployment_id }))
}

#[cfg(test)]
pub(crate) mod tests;
