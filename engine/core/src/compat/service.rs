//! Compatibility checks for a project: Level 1 on demand and the Level 2 job (Catalogue Spec
//! §12, §13, §15; E19-04, owner decisions 2026-12-17).
//!
//! - [`check`] (`compat.check`) runs Level 1 on the **project folder as it is**, uncommitted
//!   edits included, so the Dependencies screen shows a version change before it's committed.
//!   The report records `HEAD` only when the folder has no uncommitted changes. L1-013's
//!   earlier service versions are `dependencies.json` at `HEAD`. The catalogue is the version
//!   `dependencies.json` names when it's installed, else the newest. The targets' platforms
//!   are those of the project's servers (assumed `linux/amd64` without one). A report equal to
//!   the project's latest Level 1 report (same commit, configuration, catalogue and checks) is
//!   that report again, so opening the screen repeatedly doesn't pile up rows.
//! - [`Level2Runner`] is the `compat.level2` job (`compat.test`): a worktree of the commit
//!   (`HEAD` by default) owned by the job (`<data>/worktrees/<project>/<job>`, kept by the
//!   sweep while the job is active), then [`super::level2::run_cached`] on the runtime in use,
//!   and the worktree removed. Earlier service versions are the commit's own selections, so
//!   L1-013 judges the change the targets make. On a runtime whose internal networks leak DNS
//!   the job refuses (`RUNTIME_DNS_LEAK`): Level 2 doesn't start the refusing resolver yet, and
//!   tests never run with a known leak.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Map, Value, json};

use super::level2::{self, Env, Request};
use super::{Catalogue, Inputs, Previous, Targets, level1, store};
use crate::cancel::CancelToken;
use crate::db::{Database, DbError};
use crate::git::GitState;
use crate::git::cli::{GitCli, Oid, Repo, RepoPath, Rev};
use crate::ipc::jsonrpc::RpcError;
use crate::joblogs::Stream;
use crate::jobs::{JobContext, JobFuture, JobRunner, Resource, Submission};
use crate::runtime::RuntimeState;
use crate::runtime::container::{Host, Labels};

/// The Level 2 job's kind.
pub const KIND: &str = "compat.level2";
/// The Level 2 job's time limit: installs, tests and an image build.
pub const LEVEL2_TIME: Duration = Duration::from_secs(60 * 60);

fn db_error(e: DbError) -> RpcError {
    RpcError::veltrix(e.code(), e.to_string(), json!({}))
}

fn not_configured(why: String) -> RpcError {
    RpcError::veltrix("COMPAT_NOT_CONFIGURED", why, json!({}))
}

/// The project's row, or `PROJECT_NOT_FOUND`.
async fn project_row(db: &Database, id: [u8; 16]) -> Result<Value, RpcError> {
    crate::projects::get_one(db, id)
        .await
        .map_err(db_error)?
        .ok_or_else(|| {
            RpcError::veltrix("PROJECT_NOT_FOUND", "that project doesn't exist", json!({}))
        })
}

/// `.veltrix/project.json`, `dependencies.json` and `pipeline.json` (if any) in `dir`.
pub(crate) fn config(dir: &Path) -> Result<(Value, Value, Option<Value>), RpcError> {
    let read = |name: &str| -> Result<Option<Value>, RpcError> {
        match std::fs::read(dir.join(".veltrix").join(name)) {
            Ok(b) => serde_json::from_slice(&b)
                .map(Some)
                .map_err(|e| not_configured(format!(".veltrix/{name} isn't valid JSON: {e}"))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(not_configured(format!(
                ".veltrix/{name} couldn't be read: {}",
                e.kind()
            ))),
        }
    };
    let Some(dependencies) = read("dependencies.json")? else {
        return Err(not_configured(
            "The project has no .veltrix/dependencies.json yet: confirm its setup first.".into(),
        ));
    };
    let project = read("project.json")?.unwrap_or_else(|| json!({}));
    Ok((project, dependencies, read("pipeline.json")?))
}

/// The catalogue `dependencies` names when it's installed, else the newest; `COMPAT_NO_CATALOGUE`
/// without one.
pub(crate) async fn catalogue_for(
    db: &Database,
    dependencies: &Value,
) -> Result<Catalogue, RpcError> {
    let head = crate::catalogue::head(db).await.map_err(db_error)?;
    let named = dependencies["catalogue_version"]
        .as_str()
        .map(str::to_owned);
    let dir: Option<PathBuf> = match (&head, named) {
        (Some(h), Some(v)) if v == h.version => Some(h.path.clone()),
        (_, Some(v)) => db
            .read(move |c| {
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
            .map(PathBuf::from)
            .or_else(|| head.as_ref().map(|h| h.path.clone())),
        (Some(h), None) => Some(h.path.clone()),
        (None, None) => None,
    };
    dir.as_deref().and_then(Catalogue::from_dir).ok_or_else(|| {
        RpcError::veltrix(
            "COMPAT_NO_CATALOGUE",
            "No catalogue is installed, so versions can't be judged.",
            json!({}),
        )
    })
}

/// The architectures of the servers the project deploys to.
async fn server_arches(db: &Database, project: [u8; 16]) -> Result<Vec<String>, RpcError> {
    db.read(move |c| {
        let mut stmt = c.prepare(
            "SELECT DISTINCT s.arch FROM deploy_targets t JOIN servers s ON s.id = t.server_id
             WHERE t.project_id = ?1 AND s.arch IS NOT NULL",
        )?;
        stmt.query_map([project.as_slice()], |r| r.get::<_, String>(0))?
            .collect()
    })
    .await
    .map_err(db_error)
}

/// The services of a `dependencies.json` as earlier versions, from `from`.
fn previous_of(dependencies: &Value, from: &str) -> Vec<Previous> {
    dependencies["services"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            Some(Previous {
                name: s["name"].as_str()?.to_owned(),
                engine: s["engine"].as_str()?.to_owned(),
                version: s["version"].as_str()?.to_owned(),
                from: from.to_owned(),
            })
        })
        .collect()
}

/// The repository, trusted as far as its settings allow.
async fn open_repo(git: &GitState, db: &Database, top: &Path) -> Result<(GitCli, Repo), RpcError> {
    let cli = git.cli()?;
    let (repo, _) = crate::git::trust::open(&cli, db, top).await?;
    Ok((cli, repo))
}

/// `<root>/.veltrix/dependencies.json`, as a repository path.
fn dependencies_path(root: &str) -> Option<RepoPath> {
    let root = root.trim_matches('/');
    let rel = if root.is_empty() || root == "." {
        ".veltrix/dependencies.json".to_owned()
    } else {
        format!("{root}/.veltrix/dependencies.json")
    };
    RepoPath::new(&rel).ok()
}

/// `compat.check`: Level 1 on the project folder, stored (see the module documentation).
pub async fn check(db: &Database, git: &GitState, project_id: [u8; 16]) -> Result<Value, RpcError> {
    let project_row = project_row(db, project_id).await?;
    let top = PathBuf::from(project_row["repository"].as_str().unwrap_or_default());
    let dir = PathBuf::from(project_row["path"].as_str().unwrap_or_default());
    let root = project_row["root"].as_str().unwrap_or(".").to_owned();
    let (project, dependencies, pipeline) = config(&dir)?;
    let catalogue = catalogue_for(db, &dependencies).await?;

    // HEAD, uncommitted changes, and dependencies.json at HEAD.
    let token = CancelToken::new();
    let mut head: Option<Oid> = None;
    let mut dirty = true;
    let mut previous = Vec::new();
    if let Ok((cli, repo)) = open_repo(git, db, &top).await
        && let Ok(status) = cli.status(&repo, &token).await
    {
        dirty = status.entries.iter().any(|e| {
            use crate::git::cli::StatusEntry as E;
            match e {
                E::Changed { path, .. }
                | E::Renamed { path, .. }
                | E::Unmerged { path, .. }
                | E::Untracked { path } => crate::projects::in_root(&root, path),
                E::Ignored { .. } => false,
            }
        });
        head = status.branch.oid.as_deref().and_then(|o| Oid::new(o).ok());
        if let (Some(h), Some(path)) = (&head, dependencies_path(&root))
            && let Some(bytes) = cli.file_at(&repo, h, &path, &token).await
            && let Ok(committed) = serde_json::from_slice::<Value>(&bytes)
        {
            previous = previous_of(&committed, "the last commit");
        }
    }
    let arches = server_arches(db, project_id).await?;
    let arch_refs: Vec<&str> = arches.iter().map(String::as_str).collect();
    let today: String = crate::catalogue::now().chars().take(10).collect();
    let report = level1(&Inputs {
        top: &top,
        root: &dir,
        dependencies: &dependencies,
        catalogue: &catalogue,
        targets: &Targets::from_server_arches(&arch_refs),
        previous: &previous,
        production: false,
        today: &today,
        framework: project["app"]["framework"].as_str(),
        app_type: project["app"]["type"].as_str(),
    });
    let commit = head.filter(|_| !dirty).map(|h| h.as_str().to_owned());
    let hash = level2::config_hash(&project, &dependencies, pipeline.as_ref());
    if let Some(last) = store::latest(db, project_id, 1).await.map_err(db_error)?
        && last.commit == commit
        && last.config_hash == hash
        && last.report.catalogue_version == report.catalogue_version
        && last.report.targets == report.targets
        && last.report.checks == report.checks
    {
        return Ok(last.json());
    }
    let id = store::put(
        db,
        project_id,
        commit.as_deref(),
        &hash,
        None,
        &report,
        crate::catalogue::now(),
    )
    .await
    .map_err(db_error)?;
    store::get(db, project_id, id)
        .await
        .map_err(db_error)?
        .map(|s| s.json())
        .ok_or_else(|| db_error(DbError::WriterGone))
}

/// A `compat.level2` job for `project` with `input` (`commit`, `targets`, `force`), already
/// validated against the operation's schema.
pub fn submission(project: [u8; 16], input: Map<String, Value>) -> Result<Submission, RpcError> {
    if let Some(c) = input.get("commit").and_then(Value::as_str) {
        Oid::new(c).map_err(|_| {
            RpcError::veltrix(
                "VALIDATION_SCHEMA",
                format!("{c:?} isn't a full commit ID"),
                json!({}),
            )
        })?;
    }
    let id = crate::ipc::secret::uuid_v7_bytes()
        .map_err(|e| RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({})))?;
    let mut s = Submission::new(id, KIND, input);
    s.project_id = Some(project);
    Ok(s)
}

/// Runs `compat.level2` jobs.
pub struct Level2Runner {
    pub database: Arc<Database>,
    pub git: Arc<GitState>,
    pub runtime: Arc<RuntimeState>,
    /// `<data>`: worktrees and derived images' build contexts go under it.
    pub data: PathBuf,
    /// This install's label (E06-05).
    pub install: String,
}

impl std::fmt::Debug for Level2Runner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Level2Runner")
    }
}

impl JobRunner for Level2Runner {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn resources(&self, _job: &Submission) -> Vec<Resource> {
        vec![Resource::ContainerSteps]
    }

    fn timeout(&self) -> Duration {
        LEVEL2_TIME
    }

    fn run(&self, ctx: JobContext) -> JobFuture {
        let (db, git, runtime, data, install) = (
            Arc::clone(&self.database),
            Arc::clone(&self.git),
            Arc::clone(&self.runtime),
            self.data.clone(),
            self.install.clone(),
        );
        Box::pin(async move { level2_job(&db, &git, &runtime, &data, &install, &ctx).await })
    }
}

async fn level2_job(
    db: &Database,
    git: &GitState,
    runtime: &RuntimeState,
    data: &Path,
    install: &str,
    ctx: &JobContext,
) -> Result<Value, RpcError> {
    let project_id = ctx.project_id.ok_or_else(|| {
        RpcError::veltrix(
            "ENGINE_INTERNAL",
            "a Level 2 job needs a project",
            json!({}),
        )
    })?;
    let row = project_row(db, project_id).await?;
    let top = PathBuf::from(row["repository"].as_str().unwrap_or_default());
    let root = row["root"]
        .as_str()
        .unwrap_or(".")
        .trim_matches('/')
        .to_owned();

    // The runtime first: no worktree for a job that can't run.
    let Some((docker, info, endpoint)) = runtime.selected() else {
        return Err(RpcError::veltrix(
            "RUNTIME_NOT_FOUND",
            "no container runtime is in use",
            json!({}),
        ));
    };
    let report = crate::runtime::check::cached(db, &crate::runtime::check::identity(&info))
        .await
        .map_err(db_error)?;
    match report.as_ref().map(crate::runtime::dns::verdict) {
        Some(crate::runtime::dns::Verdict::Isolated) => {}
        None => {
            return Err(crate::runtime::dns::leak(
                "its capability check hasn't run, so VELTRIX doesn't know whether its internal networks leak DNS",
            ));
        }
        Some(_) => {
            return Err(crate::runtime::dns::leak(
                "its internal networks let containers look up outside names, and Level 2 can't contain that yet",
            ));
        }
    }
    let host = Host::of(&docker, &info.product).await?;
    let tool = crate::runtime::build::Tool::find(&info.product, &endpoint)
        .await
        .ok_or_else(|| {
            RpcError::veltrix(
                "RUNTIME_CAPABILITY_MISSING",
                "the container runtime's command-line tool, which builds images, isn't installed",
                json!({ "capability": "build" }),
            )
        })?;
    let platform = crate::runtime::image::platform(&info.os, &info.arch);

    // The commit's worktree, owned by the job.
    let (cli, repo) = open_repo(git, db, &top).await?;
    let commit = match ctx.input.get("commit").and_then(Value::as_str) {
        Some(c) => {
            Oid::new(c).map_err(|e| RpcError::veltrix(e.code(), e.to_string(), json!({})))?
        }
        None => cli
            .resolve(&repo, &Rev::Head, &ctx.token)
            .await
            .map_err(|e| RpcError::veltrix(e.code(), e.to_string(), json!({})))?,
    };
    ctx.log(
        Stream::System,
        Some("prepare"),
        &format!("checking out {} for Level 2", &commit.as_str()[..12]),
    );
    let worktrees = crate::git::worktree::Worktrees::new(data);
    let worktree = worktrees
        .create(&cli, &repo, &project_id, &ctx.id, &commit, &ctx.token)
        .await
        .map_err(|e| RpcError::veltrix(e.code(), e.to_string(), json!({})))?;

    let result = async {
        let dir = if root.is_empty() || root == "." {
            worktree.clone()
        } else {
            worktree.join(&root)
        };
        let (project, dependencies, pipeline) = config(&dir)?;
        let catalogue = catalogue_for(db, &dependencies).await?;
        let previous = previous_of(&dependencies, "the commit tested");
        let targets: BTreeMap<String, String> = ctx
            .input
            .get("targets")
            .and_then(Value::as_object)
            .map(|o| {
                o.iter()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                    .collect()
            })
            .unwrap_or_default();
        let labels = Labels {
            install: install.to_owned(),
            job: ctx.id,
            run: Some(ctx.id),
            project: Some(project_id),
        };
        let derived = data.join("derived");
        std::fs::create_dir_all(&derived).map_err(|e| {
            RpcError::veltrix(
                "ENGINE_INTERNAL",
                format!("the derived images' folder couldn't be made: {}", e.kind()),
                json!({}),
            )
        })?;
        let today: String = crate::catalogue::now().chars().take(10).collect();
        let env = Env {
            docker: &docker,
            host: &host,
            tool: &tool,
            endpoint: &endpoint,
            worktrees: worktrees.root(),
            derived: &derived,
            platform: &platform,
            dns: None,
            labels: &labels,
            token: &ctx.token,
            out: ctx,
        };
        let variables = BTreeMap::new();
        let r = Request {
            worktree: &worktree,
            commit: commit.as_str(),
            project: &project,
            dependencies: &dependencies,
            pipeline: pipeline.as_ref(),
            catalogue: &catalogue,
            targets: &targets,
            test_commands: None,
            variables: &variables,
            force: ctx.input.get("force") == Some(&Value::Bool(true)),
            previous: &previous,
            production: false,
            today: &today,
            project_id: Some(project_id),
        };
        let (mut report, cached) = level2::run_cached(
            db,
            project_id,
            Some(ctx.id),
            &env,
            &r,
            crate::catalogue::now,
        )
        .await?;
        report["cached"] = json!(cached);
        report["commit"] = json!(commit.as_str());
        Ok(report)
    }
    .await;
    let _ = worktrees
        .finish(db, &cli, &repo, &project_id, &ctx.id)
        .await;
    result
}

#[cfg(test)]
mod tests;
