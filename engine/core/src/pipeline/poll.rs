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

use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::branch_matches;
use super::cron::Cron;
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

/// One `schedule` trigger (E23-04).
#[derive(Debug, Clone)]
pub struct ScheduleTrigger {
    /// `schedule:<cron>`, with ` @<ref>` when it doesn't run HEAD.
    pub key: String,
    pub cron_text: String,
    pub cron: Cron,
    pub reference: String,
    /// `catch_up: once`.
    pub catch_up: bool,
}

/// The `schedule` triggers of `pipeline` whose cron is valid (P023 reports the others).
pub fn schedule_triggers(pipeline: &Value) -> Vec<ScheduleTrigger> {
    let mut out: Vec<ScheduleTrigger> = Vec::new();
    for t in pipeline["triggers"].as_array().into_iter().flatten() {
        if t["type"] != "schedule" {
            continue;
        }
        let Some(text) = t["cron"].as_str() else {
            continue;
        };
        let Ok(cron) = Cron::parse(text) else {
            continue;
        };
        let cron_text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let reference = t["ref"].as_str().unwrap_or("HEAD").to_owned();
        let key = if reference == "HEAD" {
            format!("schedule:{cron_text}")
        } else {
            format!("schedule:{cron_text} @{reference}")
        };
        if !out.iter().any(|s| s.key == key) {
            out.push(ScheduleTrigger {
                key,
                cron_text,
                cron,
                reference,
                catch_up: t["catch_up"] == "once",
            });
        }
    }
    out
}

/// How late a scheduled moment may be handled and still count as on time (the poller looks
/// every 15 s); later than this it was missed (the computer or VELTRIX was off or asleep).
pub const ON_TIME: std::time::Duration = std::time::Duration::from_secs(120);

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

    /// The pipeline of a project, read at the repository's HEAD.
    async fn pipeline(
        &self,
        cli: &GitCli,
        path: &str,
        root: &str,
    ) -> Result<(Repo, Option<Value>), RpcError> {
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
        Ok((repo, pipeline))
    }

    /// Checks every due trigger, or every polling trigger of `force` now ("Check now"), with
    /// the clock and the system time zone.
    pub async fn tick(&self, force: Option<[u8; 16]>) -> Result<(), RpcError> {
        self.tick_at(force, Timestamp::now(), &TimeZone::system())
            .await
    }

    /// [`Poller::tick`] at `now` in `tz` (schedules; tests pass their own).
    pub async fn tick_at(
        &self,
        force: Option<[u8; 16]>,
        now_ts: Timestamp,
        tz: &TimeZone,
    ) -> Result<(), RpcError> {
        let cli = self.shared.git.cli()?;
        let _one = self.busy.lock().await;
        let projects = super::triggers::active_projects(&self.shared).await?;
        for (project, path, root) in projects {
            if force.is_some_and(|f| f != project) {
                continue;
            }
            let (repo, pipeline) = match self.pipeline(&cli, &path, &root).await {
                Ok(t) => t,
                Err(e) => {
                    tracing::debug!(error = %e.message, "can't read the pipeline for polling");
                    continue;
                }
            };
            let Some(pipeline) = pipeline else {
                continue;
            };
            for s in schedule_triggers(&pipeline) {
                if let Err(e) = self.schedule(project, &pipeline, &s, now_ts, tz).await {
                    tracing::info!(trigger = s.key, error = %e, "schedule check failed");
                }
            }
            let now = tokio::time::Instant::now();
            for t in poll_triggers(&pipeline) {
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

    /// One schedule at `now`: a first look records the next moment; a moment due on time
    /// starts a run; moments that passed while VELTRIX or the computer was off are counted as
    /// missed and notified, and with `catch_up: once` start a single run.
    async fn schedule(
        &self,
        project: [u8; 16],
        pipeline: &Value,
        s: &ScheduleTrigger,
        now: Timestamp,
        tz: &TimeZone,
    ) -> Result<(), String> {
        let db = &self.shared.database;
        let k = s.key.clone();
        let row: Option<(Option<String>, i64)> = db
            .read(move |c| {
                c.query_row(
                    "SELECT next_due_at, missed_count FROM trigger_state WHERE project_id = ?1 AND trigger_key = ?2",
                    rusqlite::params![project.as_slice(), k],
                    |r| Ok(Some((r.get(0)?, r.get(1)?))),
                )
                .or_else(|e| match e {
                    rusqlite::Error::QueryReturnedNoRows => Ok(None),
                    e => Err(e),
                })
            })
            .await
            .map_err(|e| e.to_string())?;
        let due = row
            .as_ref()
            .and_then(|r| r.0.as_deref())
            .and_then(|d| d.parse::<Timestamp>().ok());
        let next = s.cron.next_after(now, tz).map(|t| t.to_string());
        let save = |fired: bool, missed: i64| {
            let (k, next) = (s.key.clone(), next.clone());
            let at = now.to_string();
            async move {
                db.write(move |tx| {
                    tx.execute(
                        "INSERT INTO trigger_state (project_id, trigger_key, next_due_at, last_fired_at, missed_count, updated_at)
                         VALUES (?1, ?2, ?3, CASE WHEN ?4 THEN ?5 END, ?6, ?5)
                         ON CONFLICT (project_id, trigger_key) DO UPDATE SET
                           next_due_at = excluded.next_due_at,
                           last_fired_at = COALESCE(excluded.last_fired_at, trigger_state.last_fired_at),
                           missed_count = trigger_state.missed_count + excluded.missed_count,
                           updated_at = excluded.updated_at",
                        rusqlite::params![project.as_slice(), k, next, fired, at, missed],
                    )
                    .map(drop)
                })
                .await
                .map_err(|e| e.to_string())
            }
        };
        let Some(due) = due else {
            // First seen (or never due): only the next moment is recorded.
            return save(false, 0).await;
        };
        if due > now {
            return Ok(());
        }
        // Every moment from `due` up to now (at most 1000).
        let mut moments = vec![due];
        while moments.len() < 1000
            && let Some(n) = moments.last().and_then(|t| s.cron.next_after(*t, tz))
            && n <= now
        {
            moments.push(n);
        }
        let last = moments.last().copied().unwrap_or(due);
        let late = now.duration_since(last).unsigned_abs();
        let on_time = late <= ON_TIME;
        let missed = moments.len() - usize::from(on_time);
        let catch_up = !on_time && missed > 0 && s.catch_up;
        let mut fired = false;
        if on_time || catch_up {
            fired = self.scheduled_run(project, s, last, catch_up).await?;
        }
        if missed > 0 {
            tracing::info!(
                trigger = s.key,
                missed,
                caught_up = catch_up,
                "schedule missed runs"
            );
            self.missed(project, pipeline, s, missed, catch_up).await;
        }
        save(fired, i64::try_from(missed).unwrap_or(i64::MAX)).await
    }

    /// Starts a scheduled run for the moment `at`. Whether it started.
    async fn scheduled_run(
        &self,
        project: [u8; 16],
        s: &ScheduleTrigger,
        at: Timestamp,
        catch_up: bool,
    ) -> Result<bool, String> {
        let reference = (s.reference != "HEAD").then_some(s.reference.as_str());
        let started = start_with(
            &self.shared,
            project,
            reference,
            None,
            Rerun {
                plan_trigger: Some("schedule".into()),
                detail: Some(json!({
                    "cron": s.cron_text,
                    "scheduled_for": at.to_string(),
                    "catch_up": catch_up,
                })),
                ..Rerun::default()
            },
        )
        .await;
        match started {
            Ok(v) => {
                tracing::info!(trigger = s.key, number = %v["number"], skipped = %v["skipped"], "schedule started a run");
                Ok(v["skipped"] != true)
            }
            Err(e) if e.data["code"] == "VALIDATION_CONFIG_INVALID" => {
                tracing::info!(trigger = s.key, "schedule: the configuration isn't valid");
                Ok(false)
            }
            Err(e) => Err(e.message),
        }
    }

    /// Notifies that `s` missed `missed` runs: a `schedule_missed` event on the `engine` topic
    /// and a row in `notifications`.
    async fn missed(
        &self,
        project: [u8; 16],
        pipeline: &Value,
        s: &ScheduleTrigger,
        missed: usize,
        caught_up: bool,
    ) {
        let name = pipeline["name"].as_str().unwrap_or("Pipeline").to_owned();
        let data = json!({
            "project_id": uuid_string(&project),
            "pipeline_name": name,
            "cron": s.cron_text,
            "missed": missed,
            "caught_up": caught_up,
        });
        self.shared
            .publish("engine", "schedule_missed", data.clone());
        let title = format!(
            "{name}: the schedule {} missed {missed} run(s)",
            s.cron_text
        );
        let body = if caught_up {
            "VELTRIX or the computer was off at the scheduled time; one run was started now (catch_up: once)."
        } else {
            "VELTRIX or the computer was off at the scheduled time."
        };
        let Ok(id) = crate::ipc::secret::uuid_v7_bytes() else {
            return;
        };
        let link = json!({ "project_id": uuid_string(&project) }).to_string();
        let r = self
            .shared
            .database
            .write(move |tx| {
                tx.execute(
                    "INSERT INTO notifications (id, project_id, kind, severity, title, body, link, created_at)
                     VALUES (?1, ?2, 'schedule_missed', 'warning', ?3, ?4, ?5, ?6)",
                    rusqlite::params![
                        id.as_slice(),
                        project.as_slice(),
                        title,
                        body,
                        link,
                        crate::instance::now_utc_millis()
                    ],
                )
                .map(drop)
            })
            .await;
        if let Err(e) = r {
            tracing::warn!(error = %e, "can't record the missed-schedule notification");
        }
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
        let (_, pipeline) = self.pipeline(&cli, path, root).await?;
        let triggers = pipeline.as_ref().map(poll_triggers).unwrap_or_default();
        let schedules = pipeline.as_ref().map(schedule_triggers).unwrap_or_default();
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
        let rows_s: Vec<(String, Option<String>, Option<String>, i64)> = self
            .shared
            .database
            .read(move |c| {
                let mut st = c.prepare(
                    "SELECT trigger_key, next_due_at, last_fired_at, missed_count FROM trigger_state
                      WHERE project_id = ?1 AND trigger_key LIKE 'schedule:%'",
                )?;
                let rows = st
                    .query_map([project.as_slice()], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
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
        let scheduled: Vec<Value> = schedules
            .iter()
            .map(|t| {
                let row = rows_s.iter().find(|r| r.0 == t.key);
                json!({
                    "key": t.key,
                    "cron": t.cron_text,
                    "ref": t.reference,
                    "catch_up": t.catch_up,
                    "next_run_at": row.and_then(|r| r.1.clone()),
                    "last_run_at": row.and_then(|r| r.2.clone()),
                    "missed": row.map_or(0, |r| r.3),
                })
            })
            .collect();
        Ok(json!({ "project_id": uuid_string(&project), "triggers": out, "schedules": scheduled }))
    }
}

#[cfg(test)]
mod tests;
