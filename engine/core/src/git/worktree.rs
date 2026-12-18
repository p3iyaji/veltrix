//! Run worktrees (Engine Spec §6.4, decision E14; E07-07).
//!
//! Every pipeline run builds from a **detached worktree at the run's commit**,
//! `<data>/worktrees/<project-id>/<run-id>/`, never from the user's working copy. So
//! uncommitted changes are never built, and the user can keep working while a run goes on.
//!
//! - [`Worktrees::create`] runs `git worktree add --detach --quiet <path> <sha>` with hooks off
//!   and `core.autocrlf=false`, so files are as committed whatever the user's line-ending
//!   setting (`.gitattributes` still applies).
//!   A failed or cancelled checkout is discarded, as is a leftover from an earlier attempt.
//!   In a repository whose configuration isn't trusted (E07-04), it runs with reduced trust,
//!   unless that configuration defines filter drivers: the checkout would then hold, say, Git
//!   LFS pointers instead of the files, so it is refused (`GIT_REPO_UNTRUSTED`; owner
//!   decision 2026-12-02).
//! - [`Worktrees::finish`] removes it when the run ends (`git worktree remove --force`, then
//!   deleting what's left and `git worktree prune`), unless the run is pinned.
//! - [`pin`] keeps a run's worktree for [`PIN_FOR`] (24 h) for debugging, in
//!   `pipeline_runs.pinned_until` (migration V4; owner decision 2026-12-02). The pin operation
//!   comes with the pipeline-run stories.
//! - [`Worktrees::sweep`] runs at start-up and every [`SWEEP_EVERY`]: it removes worktrees of
//!   finished runs whose pin expired or that have none, and folders with no run. Runs that
//!   aren't finished (including `interrupted`, which may resume) keep theirs.
//!
//! The run's `pipeline_runs` row must exist before its worktree is created; otherwise a sweep
//! could take the folder for an orphan. A job may own a worktree too, named by its ID (Level 2,
//! E19-04): it's kept while the job is active. A run's workspace copies sit next to its
//! worktree as `<run>.ws-<n>` (E20-03) and are kept and swept with it.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::json;

use super::cli::{GitCli, GitError, Oid, Repo, Rev, Trust};
use crate::cancel::CancelToken;
use crate::db::{Database, DbError};
use crate::idempotency::now_millis;
use crate::instance::rfc3339_utc_millis;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::{parse_uuid, uuid_string};
use crate::state::{Entity, PIPELINE_RUN, StateError};

/// How long a pin keeps a worktree.
pub const PIN_FOR: Duration = Duration::from_secs(24 * 60 * 60);
/// How often the sweep runs after start-up.
pub const SWEEP_EVERY: Duration = Duration::from_secs(60 * 60);

/// The engine's run worktrees.
#[derive(Debug, Clone)]
pub struct Worktrees {
    root: PathBuf,
}

/// What a sweep did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Swept {
    pub removed: usize,
    pub kept: usize,
}

fn now() -> String {
    rfc3339_utc_millis(now_millis())
}

fn db_error(e: DbError) -> RpcError {
    RpcError::veltrix(e.code(), e.to_string(), json!({}))
}

/// The repository with nothing from its configuration allowed to run: enough to remove and
/// prune worktrees, which never need it.
fn bare_trust(path: &Path) -> Repo {
    Repo::new(
        path,
        Trust::Reduced {
            filters: Vec::new(),
            ssh_command: false,
        },
    )
}

impl Worktrees {
    /// Worktrees under `<data>/worktrees`.
    pub fn new(data: &Path) -> Self {
        Self {
            root: data.join("worktrees"),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `<data>/worktrees/<project>/<run>`.
    pub fn path(&self, project: &[u8; 16], run: &[u8; 16]) -> PathBuf {
        self.root.join(uuid_string(project)).join(uuid_string(run))
    }

    /// Checks out `commit` from `repo` into the run's worktree and returns its path.
    pub async fn create(
        &self,
        cli: &GitCli,
        repo: &Repo,
        project: &[u8; 16],
        run: &[u8; 16],
        commit: &Oid,
        token: &CancelToken,
    ) -> Result<PathBuf, GitError> {
        if let Trust::Reduced { filters, .. } = repo.trust()
            && !filters.is_empty()
        {
            return Err(GitError::Untrusted(format!(
                "the repository's Git configuration defines filters ({}) that aren't trusted, \
                 so a checkout wouldn't have the real file contents",
                filters.join(", ")
            )));
        }
        let path = self.path(project, run);
        if exists(&path).await {
            discard(cli, repo, &path).await;
        }
        let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
        blocking(move || std::fs::create_dir_all(parent))
            .await
            .map_err(|e| GitError::Failed(format!("can't create the worktrees folder: {e}")))?;
        // Files as committed: a Windows `core.autocrlf=true` would give Linux build
        // containers CRLF scripts. The repository's own `.gitattributes` still apply.
        let added = cli
            .command(repo, "worktree")
            .config("core.autocrlf=false")
            .flag("add")
            .flag("--detach")
            .flag("--quiet")
            .engine_path(&path)
            .revs(&[Rev::Commit(commit.clone())])
            .writes()
            .run(token)
            .await;
        match added {
            Ok(_) => Ok(path),
            Err(e) => {
                discard(cli, repo, &path).await;
                Err(e)
            }
        }
    }

    /// Removes the run's worktree, whatever its state.
    pub async fn remove(&self, cli: &GitCli, repo: &Repo, project: &[u8; 16], run: &[u8; 16]) {
        discard(cli, repo, &self.path(project, run)).await;
    }

    /// At the end of a run: removes its worktree unless the run is pinned. True if removed.
    pub async fn finish(
        &self,
        database: &Database,
        cli: &GitCli,
        repo: &Repo,
        project: &[u8; 16],
        run: &[u8; 16],
    ) -> Result<bool, RpcError> {
        let until = pinned_until(database, run).await.map_err(db_error)?;
        if until.is_some_and(|u| u > now()) {
            return Ok(false);
        }
        self.remove(cli, repo, project, run).await;
        Ok(true)
    }

    /// Removes worktrees nothing needs any more (see the module docs).
    pub async fn sweep(&self, database: &Database, cli: &GitCli) -> Result<Swept, DbError> {
        let root = self.root.clone();
        let found = blocking(move || Ok(listing(&root)))
            .await
            .unwrap_or_default();
        let mut swept = Swept::default();
        for (project_dir, runs) in found {
            let project = parse_uuid(&file_name(&project_dir));
            let repository = match project {
                Some(p) => repository_of(database, p).await?,
                None => None,
            };
            for run_dir in runs {
                // A run's workspace copies (`<run>.ws-<n>`, E20-03) live and go with the run.
                let name = file_name(&run_dir);
                let run = parse_uuid(name.split_once(".ws-").map_or(name.as_str(), |(r, _)| r));
                let keep = match (project, run) {
                    (Some(_), Some(run)) => needed(database, run).await?,
                    _ => false,
                };
                if keep {
                    swept.kept += 1;
                    continue;
                }
                match &repository {
                    Some(r) => discard(cli, &bare_trust(Path::new(r)), &run_dir).await,
                    None => remove_tree(run_dir.clone()).await,
                }
                swept.removed += 1;
            }
            // Gone once its last worktree is; fails harmlessly if any are left.
            let _ = blocking(move || std::fs::remove_dir(project_dir)).await;
        }
        Ok(swept)
    }
}

/// `(project folder, its run folders)` under `root`. Symlinks are listed as runs, so they are
/// removed (never followed).
fn listing(root: &Path) -> Vec<(PathBuf, Vec<PathBuf>)> {
    let Ok(projects) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    projects
        .flatten()
        .filter(|p| p.file_type().is_ok_and(|t| t.is_dir()))
        .map(|p| {
            let runs = std::fs::read_dir(p.path())
                .map(|rs| rs.flatten().map(|r| r.path()).collect())
                .unwrap_or_default();
            (p.path(), runs)
        })
        .collect()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Whether the run still needs its worktree: not finished, or pinned; or, for a job's own
/// worktree, the job is active.
async fn needed(database: &Database, run: [u8; 16]) -> Result<bool, DbError> {
    let row = database
        .read(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row(
                "SELECT state, pinned_until FROM pipeline_runs WHERE id = ?1",
                [run.as_slice()],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)),
            )
            .optional()
        })
        .await?;
    if let Some((state, until)) = row {
        return Ok(!PIPELINE_RUN.is_terminal(&state) || until.is_some_and(|u| u > now()));
    }
    // A job that owns a worktree outside a pipeline run (Compatibility Level 2, E19-04): kept
    // while the job is active. Each attempt checks its worktree out again, so a failed or
    // interrupted job that may be retried doesn't need the old one.
    let job = database
        .read(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row(
                "SELECT state FROM jobs WHERE id = ?1",
                [run.as_slice()],
                |r| r.get::<_, String>(0),
            )
            .optional()
        })
        .await?;
    Ok(job.is_some_and(|state| {
        matches!(
            state.as_str(),
            "queued" | "preparing" | "running" | "waiting_approval" | "cancelling"
        )
    }))
}

/// The repository folder of `project`, if known.
async fn repository_of(database: &Database, project: [u8; 16]) -> Result<Option<String>, DbError> {
    database
        .read(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row(
                "SELECT r.path FROM projects p JOIN repositories r ON r.id = p.repository_id
                 WHERE p.id = ?1",
                [project.as_slice()],
                |r| r.get(0),
            )
            .optional()
        })
        .await
}

/// When the run's pin ends, if it has one.
pub async fn pinned_until(database: &Database, run: &[u8; 16]) -> Result<Option<String>, DbError> {
    let run = *run;
    database
        .read(move |c| {
            use rusqlite::OptionalExtension;
            Ok(c.query_row(
                "SELECT pinned_until FROM pipeline_runs WHERE id = ?1",
                [run.as_slice()],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten())
        })
        .await
}

/// Pins the run's worktree for [`PIN_FOR`] from now (`pin = true`) or unpins it. Returns the
/// new `pinned_until`, or `None` when unpinned.
pub async fn pin(
    database: &Database,
    run: &[u8; 16],
    pin: bool,
) -> Result<Option<String>, RpcError> {
    let run = *run;
    let until = pin.then(|| rfc3339_utc_millis(now_millis() + PIN_FOR.as_millis() as u64));
    let value = until.clone();
    let changed = database
        .write(move |tx| {
            tx.execute(
                "UPDATE pipeline_runs SET pinned_until = ?1 WHERE id = ?2",
                rusqlite::params![value, run.as_slice()],
            )
        })
        .await
        .map_err(db_error)?;
    if changed == 0 {
        return Err(StateError::NotFound(Entity::PipelineRun, run).into());
    }
    Ok(until)
}

/// Removes the worktree at `path` from `repo` and from disk. Best effort: a repository that
/// moved or vanished can't unregister it, so the folder is deleted anyway and `prune` tidies
/// up what it can. Never cancelled: half-removed worktrees help nobody.
async fn discard(cli: &GitCli, repo: &Repo, path: &Path) {
    let token = CancelToken::new();
    let removed = cli
        .command(repo, "worktree")
        .flag("remove")
        .flag("--force")
        .flag("--force")
        .engine_path(path)
        .writes()
        .run(&token)
        .await;
    if let Err(e) = removed {
        tracing::debug!(error = %e, path = %path.display(), "git worktree remove failed");
    }
    if exists(path).await {
        remove_tree(path.to_path_buf()).await;
    }
    if let Err(e) = cli
        .command(repo, "worktree")
        .flag("prune")
        .writes()
        .run(&token)
        .await
    {
        tracing::debug!(error = %e, "git worktree prune failed");
    }
}

/// Deletes `path` (a folder, or a stray file or symlink), logging failures.
async fn remove_tree(path: PathBuf) {
    let shown = path.display().to_string();
    let r = blocking(move || match std::fs::symlink_metadata(&path) {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(&path),
        Ok(_) => std::fs::remove_file(&path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    })
    .await;
    if let Err(e) = r {
        tracing::warn!(error = %e, path = shown.as_str(), "can't remove a run worktree");
    }
}

async fn exists(path: &Path) -> bool {
    let path = path.to_path_buf();
    blocking(move || Ok(std::fs::symlink_metadata(path).is_ok()))
        .await
        .unwrap_or(false)
}

/// Runs file-system work off the async threads.
async fn blocking<R: Send + 'static>(
    f: impl FnOnce() -> std::io::Result<R> + Send + 'static,
) -> std::io::Result<R> {
    tokio::task::spawn_blocking(f)
        .await
        .unwrap_or_else(|e| Err(std::io::Error::other(e)))
}

#[cfg(test)]
mod tests;
