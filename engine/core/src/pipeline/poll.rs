//! Remote-branch polling (Engine Spec §13; E23-03, owner decisions 2026-12-23).
//!
//! While the engine runs, every active project's `git_poll` triggers (read from the pipeline at
//! the repository's HEAD) are checked on their interval (default 5 min, at least 1 min) with
//! `git ls-remote --heads <remote>`. For each remote branch a trigger's `branches` match:
//!
//! - **The first commit seen** is recorded as the baseline (`trigger_state`, key
//!   `git_poll:<remote>:<branch>`); nothing runs, so adding a trigger or restarting never starts
//!   a run of what's already there.
//! - **A new commit** is fetched into the branch's remote-tracking ref only (local branches and
//!   the working folder are never touched) and run (trigger `git_poll`, detail `{remote,
//!   branch}`), planned for that branch's name. A commit with the `Veltrix-Generated: true`
//!   trailer starts nothing (E23-05). Concurrency and the configuration-review hold apply as
//!   for any run.
//!
//! The user's own Git credentials and SSH agent are used, as in a terminal. After a failure the
//! trigger's interval doubles, up to an hour, and is back to normal after the next success. The
//! last check, the next one and the last error are kept in memory for `trigger.status`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::branch_matches;
use super::run::{Rerun, Shared, start_with};
use crate::cancel::CancelToken;
use crate::git::cli::{GitCli, RefName, Repo, RepoPath, Rev};
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::uuid_string;

/// How often the poller looks for due triggers.
pub const TICK: Duration = Duration::from_secs(15);
/// A trigger's interval when it sets none, and the least it may set.
pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(300);
pub const MIN_INTERVAL: Duration = Duration::from_secs(60);
/// The longest wait after failures.
pub const MAX_BACKOFF: Duration = Duration::from_secs(3600);
/// The longest one `ls-remote` or fetch may take; Git is killed when its future is dropped.
const NETWORK_LIMIT: Duration = Duration::from_secs(120);

/// One `git_poll` trigger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollTrigger {
    /// `git_poll:<remote>:<branches joined by ,>`.
    pub key: String,
    pub remote: String,
    pub branches: Vec<String>,
    pub interval: Duration,
}

/// The `git_poll` triggers of `pipeline`.
pub fn poll_triggers(pipeline: &Value) -> Vec<PollTrigger> {
    let mut out: Vec<PollTrigger> = Vec::new();
    for t in pipeline["triggers"].as_array().into_iter().flatten() {
        if t["type"] != "git_poll" {
            continue;
        }
        let remote = t["remote"].as_str().unwrap_or("origin").to_owned();
        let branches: Vec<String> = t["branches"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        if branches.is_empty() {
            continue;
        }
        let interval = t["interval"]
            .as_str()
            .and_then(super::parse_duration)
            .unwrap_or(DEFAULT_INTERVAL)
            .max(MIN_INTERVAL);
        let key = format!("git_poll:{remote}:{}", branches.join(","));
        if !out.iter().any(|p| p.key == key) {
            out.push(PollTrigger {
                key,
                remote,
                branches,
                interval,
            });
        }
    }
    out
}

/// The wait before the next check after `failures` failures in a row.
pub fn backoff(interval: Duration, failures: u32) -> Duration {
    let factor = 1u32.checked_shl(failures.min(16)).unwrap_or(u32::MAX);
    interval
        .saturating_mul(factor)
        .min(MAX_BACKOFF.max(interval))
}

/// What the poller remembers about a trigger between checks.
#[derive(Debug, Clone, Default)]
struct Status {
    failures: u32,
    last_error: Option<String>,
    last_checked_at: Option<String>,
    next_check_at: Option<String>,
    due: Option<tokio::time::Instant>,
}

fn iso_in(d: Duration) -> String {
    let at = SystemTime::now()
        .checked_add(d)
        .unwrap_or_else(SystemTime::now)
        .duration_since(UNIX_EPOCH)
        .map_or(0, |x| x.as_secs());
    crate::instance::rfc3339_utc(at)
}

/// The poller: one per engine.
pub struct Poller {
    shared: Arc<Shared>,
    status: Mutex<HashMap<([u8; 16], String), Status>>,
    /// One check at a time, so a "Check now" and the timer never start the same run twice.
    busy: tokio::sync::Mutex<()>,
}

impl std::fmt::Debug for Poller {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Poller").finish_non_exhaustive()
    }
}

impl Poller {
    pub fn new(shared: Arc<Shared>) -> Arc<Self> {
        Arc::new(Self {
            shared,
            status: Mutex::new(HashMap::new()),
            busy: tokio::sync::Mutex::new(()),
        })
    }

    /// Checks due triggers every [`TICK`] until the task is aborted.
    pub fn spawn(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let me = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                if let Err(e) = me.tick(None).await {
                    tracing::debug!(error = %e.message, "polling skipped");
                }
                tokio::time::sleep(TICK).await;
            }
        })
    }

    /// The pipeline's `git_poll` triggers for `project`, read at the repository's HEAD.
    async fn triggers(
        &self,
        cli: &GitCli,
        path: &str,
        root: &str,
    ) -> Result<(Repo, Vec<PollTrigger>), RpcError> {
        let (repo, _) =
            crate::git::trust::open(cli, &self.shared.database, Path::new(path)).await?;
        let token = CancelToken::new();
        let head = cli.resolve(&repo, &Rev::Head, &token).await?;
        let file = if root == "." {
            ".veltrix/pipeline.json".to_owned()
        } else {
            format!("{}/.veltrix/pipeline.json", root.trim_end_matches('/'))
        };
        let pipeline = match RepoPath::new(&file) {
            Ok(p) => cli
                .file_at(&repo, &head, &p, &token)
                .await
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok()),
            Err(_) => None,
        };
        Ok((
            repo,
            pipeline.as_ref().map(poll_triggers).unwrap_or_default(),
        ))
    }

    /// Checks every due trigger, or every trigger of `force` now ("Check now").
    pub async fn tick(&self, force: Option<[u8; 16]>) -> Result<(), RpcError> {
        let cli = self.shared.git.cli()?;
        let _one = self.busy.lock().await;
        let projects = super::triggers::active_projects(&self.shared).await?;
        for (project, path, root) in projects {
            if force.is_some_and(|f| f != project) {
                continue;
            }
            let (repo, triggers) = match self.triggers(&cli, &path, &root).await {
                Ok(t) => t,
                Err(e) => {
                    tracing::debug!(error = %e.message, "can't read the pipeline for polling");
                    continue;
                }
            };
            let now = tokio::time::Instant::now();
            for t in triggers {
                let due = self
                    .status
                    .lock()
                    .map(|s| s.get(&(project, t.key.clone())).and_then(|x| x.due))
                    .unwrap_or(None);
                if force.is_none() && due.is_some_and(|d| d > now) {
                    continue;
                }
                let result = self.check(&cli, project, &repo, &t).await;
                let mut map = self.status.lock().unwrap_or_else(|e| e.into_inner());
                let st = map.entry((project, t.key.clone())).or_default();
                st.last_checked_at = Some(crate::instance::now_utc_millis());
                match result {
                    Ok(()) => {
                        st.failures = 0;
                        st.last_error = None;
                    }
                    Err(e) => {
                        st.failures = st.failures.saturating_add(1);
                        tracing::info!(trigger = t.key, failures = st.failures, error = %e, "polling failed");
                        st.last_error = Some(e);
                    }
                }
                let wait = backoff(t.interval, st.failures);
                st.due = Some(tokio::time::Instant::now() + wait);
                st.next_check_at = Some(iso_in(wait));
            }
        }
        Ok(())
    }

    /// One trigger: the remote's branches, a baseline or a run for each new commit.
    async fn check(
        &self,
        cli: &GitCli,
        project: [u8; 16],
        repo: &Repo,
        t: &PollTrigger,
    ) -> Result<(), String> {
        let token = CancelToken::new();
        let heads =
            match tokio::time::timeout(NETWORK_LIMIT, cli.ls_remote_heads(repo, &t.remote, &token))
                .await
            {
                Ok(r) => r.map_err(|e| e.to_string())?,
                Err(_) => {
                    return Err(format!("{} didn't answer in time", t.remote));
                }
            };
        let db = &self.shared.database;
        for (branch, sha) in heads {
            if !t.branches.iter().any(|p| branch_matches(p, &branch)) {
                continue;
            }
            let key = format!("git_poll:{}:{branch}", t.remote);
            let k = key.clone();
            let seen: Option<String> = db
                .read(move |c| {
                    c.query_row(
                        "SELECT last_seen_sha FROM trigger_state WHERE project_id = ?1 AND trigger_key = ?2",
                        rusqlite::params![project.as_slice(), k],
                        |r| r.get(0),
                    )
                    .or_else(|e| match e {
                        rusqlite::Error::QueryReturnedNoRows => Ok(None),
                        e => Err(e),
                    })
                })
                .await
                .map_err(|e| e.to_string())?;
            if seen.as_deref() == Some(sha.as_str()) {
                continue;
            }
            let mut fired = false;
            if seen.is_none() {
                tracing::info!(trigger = key, commit = sha, "polling: baseline recorded");
            } else {
                fired = self
                    .new_commit(cli, project, repo, t, &branch, &sha)
                    .await?;
            }
            let (k, s) = (key.clone(), sha.clone());
            db.write(move |tx| {
                tx.execute(
                    "INSERT INTO trigger_state (project_id, trigger_key, last_seen_sha, last_fired_at, updated_at)
                     VALUES (?1, ?2, ?3, CASE WHEN ?4 THEN ?5 END, ?5)
                     ON CONFLICT (project_id, trigger_key) DO UPDATE SET
                       last_seen_sha = excluded.last_seen_sha,
                       last_fired_at = COALESCE(excluded.last_fired_at, trigger_state.last_fired_at),
                       updated_at = excluded.updated_at",
                    rusqlite::params![project.as_slice(), k, s, fired, crate::instance::now_utc_millis()],
                )
                .map(drop)
            })
            .await
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// A new commit on `branch`: fetched, then run unless VELTRIX made it. Whether a run
    /// started (or was skipped by concurrency).
    async fn new_commit(
        &self,
        cli: &GitCli,
        project: [u8; 16],
        repo: &Repo,
        t: &PollTrigger,
        branch: &str,
        sha: &str,
    ) -> Result<bool, String> {
        let token = CancelToken::new();
        let name = RefName::new(branch).map_err(|e| e.to_string())?;
        match tokio::time::timeout(
            NETWORK_LIMIT,
            cli.fetch_branch(repo, &t.remote, &name, &token),
        )
        .await
        {
            Ok(r) => r.map_err(|e| e.to_string())?,
            Err(_) => {
                return Err(format!("fetching {branch} from {} took too long", t.remote));
            }
        }
        let commit = crate::git::cli::Oid::new(sha).map_err(|e| e.to_string())?;
        if cli.generated(repo, &commit, &token).await.unwrap_or(false) {
            tracing::info!(
                branch,
                commit = sha,
                "polling: a commit VELTRIX made, not run"
            );
            return Ok(false);
        }
        let started = start_with(
            &self.shared,
            project,
            Some(sha),
            None,
            Rerun {
                plan_trigger: Some("git_poll".into()),
                branch: Some(branch.to_owned()),
                detail: Some(json!({ "remote": t.remote, "branch": branch })),
                ..Rerun::default()
            },
        )
        .await;
        match started {
            Ok(v) => {
                tracing::info!(branch, commit = sha, number = %v["number"], skipped = %v["skipped"], "polling started a run");
                Ok(v["skipped"] != true)
            }
            Err(e) if e.data["code"] == "VALIDATION_CONFIG_INVALID" => {
                tracing::info!(
                    branch,
                    commit = sha,
                    "polling: the configuration at that commit isn't valid"
                );
                Ok(false)
            }
            Err(e) => Err(e.message),
        }
    }

    /// `trigger.status` for `project`: each polling trigger with its last and next check, its
    /// last error, and the commits seen on its branches.
    pub async fn status(
        &self,
        project: [u8; 16],
        path: &str,
        root: &str,
    ) -> Result<Value, RpcError> {
        let cli = self.shared.git.cli()?;
        let (_, triggers) = self.triggers(&cli, path, root).await?;
        let rows: Vec<(String, Option<String>, Option<String>)> = self
            .shared
            .database
            .read(move |c| {
                let mut st = c.prepare(
                    "SELECT trigger_key, last_seen_sha, last_fired_at FROM trigger_state
                      WHERE project_id = ?1 AND trigger_key LIKE 'git_poll:%' ORDER BY trigger_key",
                )?;
                let rows = st
                    .query_map([project.as_slice()], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                    })?
                    .filter_map(Result::ok)
                    .collect();
                Ok(rows)
            })
            .await
            .map_err(|e| RpcError::veltrix(e.code(), e.to_string(), json!({})))?;
        let map = self.status.lock().map(|m| m.clone()).unwrap_or_default();
        let out: Vec<Value> = triggers
            .iter()
            .map(|t| {
                let st = map
                    .get(&(project, t.key.clone()))
                    .cloned()
                    .unwrap_or_default();
                let prefix = format!("git_poll:{}:", t.remote);
                let seen: Vec<Value> =
                    rows.iter()
                        .filter_map(|(k, sha, fired)| {
                            let b = k.strip_prefix(&prefix)?;
                            t.branches.iter().any(|p| branch_matches(p, b)).then(
                                || json!({ "branch": b, "commit": sha, "last_run_at": fired }),
                            )
                        })
                        .collect();
                json!({
                    "key": t.key,
                    "remote": t.remote,
                    "branches": t.branches,
                    "interval_seconds": t.interval.as_secs(),
                    "last_checked_at": st.last_checked_at,
                    "next_check_at": st.next_check_at,
                    "failures": st.failures,
                    "last_error": st.last_error,
                    "seen": seen,
                })
            })
            .collect();
        Ok(json!({ "project_id": uuid_string(&project), "triggers": out }))
    }
}

#[cfg(test)]
mod tests;
