//! Loading and planning a pipeline (Engine Spec §6.4 steps 1–2, §6.5; Config Spec §5.4;
//! E20-01, owner decisions 2026-12-18).
//!
//! - [`load`] reads a commit's `.veltrix/` from its Git objects (`ls-tree`, `cat-file`), so
//!   the bytes are exactly the committed ones whatever `.gitattributes` would do to a checkout,
//!   and an invalid configuration never gets a worktree. The configuration rules see the
//!   commit through [`CommitRepo`]: which paths exist, the constraint sources they read
//!   (D008) and where its symbolic links lead (G001).
//! - [`plan`] orders the stages as the DAG of their `depends_on` (Kahn's algorithm: a stage's
//!   layer is one more than its deepest dependency; file order within a layer). Conditions
//!   known before the run starts are decided there (owner decision): `when.branches` against
//!   the run's branch (globs: `*` within a name part, `**` across parts) and `when.events`
//!   against the trigger. A stage they exclude is `skipped`, with the reason. `when.status`
//!   and `when.paths_changed` depend on earlier results and are left to the executor (E20-02),
//!   listed as `deferred`.
//! - [`preview`] is `pipeline.plan {ref?, trigger?}`: the ref resolved to a commit, the
//!   configuration loaded and checked as for a run (`pipeline.json` required, G005), its hash,
//!   the sensitive-change gate as a review without approving anything (§6.5), and the plan.
//!   Starting runs is E20-02's.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::{Value, json};

use crate::cancel::CancelToken;
use crate::config::drift::{self, Folder};
use crate::config::rules::{Bundle, Catalogue, Context, Repo as RulesRepo};
use crate::db::{Database, DbError};
use crate::git::GitState;
use crate::git::cli::{GitCli, GitError, Oid, RefName, Repo, Rev, TreeEntry};
use crate::ipc::jsonrpc::RpcError;

/// Most files a commit's tree may have for the rules to see it.
pub const TREE_LIMIT: usize = 200_000;
/// Most symbolic links whose targets are read.
const LINK_LIMIT: usize = 1_000;
/// `.veltrix/` files read, as in the project folder (drift).
const MAX_FILES: usize = 200;
/// Largest `.veltrix/` file read.
const READ_LIMIT: usize = 1024 * 1024 + 1;

fn git_error(e: GitError) -> RpcError {
    RpcError::veltrix(e.code(), e.to_string(), json!({}))
}

fn db_error(e: DbError) -> RpcError {
    RpcError::veltrix(e.code(), e.to_string(), json!({}))
}

/// A commit as the configuration rules see it.
#[derive(Debug, Clone, Default)]
pub struct CommitRepo {
    files: BTreeMap<String, bool>,
    dirs: BTreeSet<String>,
    /// Constraint sources' and links' contents.
    blobs: HashMap<String, Vec<u8>>,
}

fn clean(path: &str) -> String {
    path.split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect::<Vec<_>>()
        .join("/")
}

impl CommitRepo {
    fn new(entries: &[TreeEntry]) -> Self {
        let mut files = BTreeMap::new();
        let mut dirs = BTreeSet::new();
        for e in entries {
            files.insert(e.path.clone(), e.symlink);
            let mut p = e.path.as_str();
            while let Some((parent, _)) = p.rsplit_once('/') {
                dirs.insert(parent.to_owned());
                p = parent;
            }
        }
        Self {
            files,
            dirs,
            blobs: HashMap::new(),
        }
    }
}

impl RulesRepo for CommitRepo {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let p = clean(path);
        match self.files.get(&p) {
            Some(false) => self.blobs.get(&p).cloned(),
            _ => None,
        }
    }

    fn exists(&self, path: &str) -> bool {
        let p = clean(path);
        p.is_empty() || self.files.contains_key(&p) || self.dirs.contains(&p)
    }

    fn outside(&self, path: &str) -> bool {
        // Resolve links part by part, lexically: a target that is absolute, or climbs above the
        // root, is outside.
        let mut todo: Vec<String> = clean(path)
            .split('/')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        todo.reverse();
        let mut done: Vec<String> = Vec::new();
        let mut hops = 0;
        while let Some(part) = todo.pop() {
            if part == ".." {
                if done.pop().is_none() {
                    return true;
                }
                continue;
            }
            done.push(part);
            let here = done.join("/");
            if self.files.get(&here) == Some(&true) {
                hops += 1;
                if hops > 40 {
                    return true;
                }
                let Some(target) = self.blobs.get(&here) else {
                    return false;
                };
                let target = String::from_utf8_lossy(target).into_owned();
                if target.starts_with('/')
                    || target.starts_with('\\')
                    || target.as_bytes().get(1) == Some(&b':')
                {
                    return true;
                }
                done.pop();
                for t in target
                    .split('/')
                    .rev()
                    .filter(|s| !s.is_empty() && *s != ".")
                {
                    todo.push(t.to_owned());
                }
            }
        }
        false
    }
}

/// A commit's `.veltrix/` and what the rules need to see of it.
#[derive(Debug, Clone)]
pub struct Loaded {
    /// `.veltrix/…` (from the project folder) → bytes, as the drift check reads them.
    pub folder: Folder,
    pub repo: CommitRepo,
}

/// `.veltrix/` of the project at `root` (from the repository top; `""` for the top) in
/// `commit`, read from Git objects. `None` when the commit has no `.veltrix/` there.
pub async fn load(
    cli: &GitCli,
    repo: &Repo,
    commit: &Oid,
    root: &str,
    token: &CancelToken,
) -> Result<Option<Loaded>, RpcError> {
    let entries = cli
        .tree(repo, commit, TREE_LIMIT, token)
        .await
        .map_err(git_error)?
        .ok_or_else(|| {
            RpcError::veltrix(
                "VALIDATION_SCHEMA",
                format!(
                    "The commit has more than {TREE_LIMIT} files, which is more than VELTRIX reads."
                ),
                json!({}),
            )
        })?;
    let root = clean(root);
    let prefix = if root.is_empty() {
        ".veltrix/".to_owned()
    } else {
        format!("{root}/.veltrix/")
    };
    let mut commit_repo = CommitRepo::new(&entries);
    let mut files = BTreeMap::new();
    let mut more = false;
    let mut any = false;
    for e in entries.iter().filter(|e| e.path.starts_with(&prefix)) {
        let rel = format!(".veltrix/{}", &e.path[prefix.len()..]);
        if rel.starts_with(".veltrix/ui/") {
            continue;
        }
        any = true;
        if files.len() >= MAX_FILES {
            more = true;
            continue;
        }
        let Ok(p) = crate::git::cli::RepoPath::new(&e.path) else {
            continue;
        };
        let mut bytes = cli
            .file_at(repo, commit, &p, token)
            .await
            .unwrap_or_default();
        bytes.truncate(READ_LIMIT);
        files.insert(rel, bytes);
    }
    if !any {
        return Ok(None);
    }
    // What the rules read: the constraint sources (D008) and every link's target (G001).
    let mut wanted: Vec<String> = Vec::new();
    if let Some(deps) = files
        .get(".veltrix/dependencies.json")
        .and_then(|b| serde_json::from_slice::<Value>(b).ok())
    {
        for id in ["php", "node"] {
            if let Some(source) = deps["runtimes"][id]["constraint_source"].as_str() {
                let full = if root.is_empty() {
                    clean(source)
                } else {
                    clean(&format!("{root}/{source}"))
                };
                wanted.push(full);
            }
        }
    }
    wanted.extend(
        entries
            .iter()
            .filter(|e| e.symlink)
            .take(LINK_LIMIT)
            .map(|e| e.path.clone()),
    );
    for path in wanted {
        if let Ok(p) = crate::git::cli::RepoPath::new(&path)
            && let Some(bytes) = cli.file_at(repo, commit, &p, token).await
        {
            commit_repo.blobs.insert(path, bytes);
        }
    }
    Ok(Some(Loaded {
        folder: Folder { files, more },
        repo: commit_repo,
    }))
}

// ---- The plan ----

/// Whether `branch` matches the glob `pattern`: `*` within a name part, `**` across parts.
pub fn branch_matches(pattern: &str, branch: &str) -> bool {
    fn go(p: &[u8], s: &[u8]) -> bool {
        match p.first() {
            None => s.is_empty(),
            Some(b'*') if p.get(1) == Some(&b'*') => {
                let rest = &p[2..];
                (0..=s.len()).any(|i| go(rest, &s[i..]))
            }
            Some(b'*') => {
                let rest = &p[1..];
                let mut i = 0;
                loop {
                    if go(rest, &s[i..]) {
                        return true;
                    }
                    if i >= s.len() || s[i] == b'/' {
                        return false;
                    }
                    i += 1;
                }
            }
            Some(c) => s.first() == Some(c) && go(&p[1..], &s[1..]),
        }
    }
    go(pattern.as_bytes(), branch.as_bytes())
}

/// How a run is started (`when.events`).
pub const TRIGGERS: &[&str] = &["manual", "git_poll", "git_hook", "schedule"];

/// The plan of `pipeline` for a run on `branch` (if the commit is on one) started by
/// `trigger`: each stage in order with its layer, and whether the conditions known now let it
/// run. `pipeline` has passed the configuration rules, so its `depends_on` form a DAG of known
/// stages.
pub fn plan(pipeline: &Value, branch: Option<&str>, trigger: &str) -> Value {
    let stages: Vec<&Value> = pipeline["stages"]
        .as_array()
        .map(|a| a.iter().collect())
        .unwrap_or_default();
    let ids: Vec<&str> = stages
        .iter()
        .map(|s| s["id"].as_str().unwrap_or(""))
        .collect();
    let deps = |s: &Value| -> Vec<String> {
        s["depends_on"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|d| d.as_str().map(str::to_owned))
            .collect()
    };
    // Layers: repeatedly take every stage whose dependencies are all placed.
    let mut layer_of: HashMap<&str, usize> = HashMap::new();
    let mut layers: Vec<Vec<&str>> = Vec::new();
    let mut left: Vec<usize> = (0..stages.len()).collect();
    while !left.is_empty() {
        let ready: Vec<usize> = left
            .iter()
            .copied()
            .filter(|&i| {
                deps(stages[i])
                    .iter()
                    .all(|d| layer_of.contains_key(d.as_str()))
            })
            .collect();
        if ready.is_empty() {
            // A cycle: the rules refuse these, so this only guards the loop.
            break;
        }
        let n = layers.len();
        for &i in &ready {
            layer_of.insert(ids[i], n);
        }
        layers.push(ready.iter().map(|&i| ids[i]).collect());
        left.retain(|i| !ready.contains(i));
    }
    let planned: Vec<Value> = stages
        .iter()
        .enumerate()
        .filter(|(i, _)| layer_of.contains_key(ids[*i]))
        .map(|(i, s)| {
            let when = &s["when"];
            let mut skip: Option<String> = None;
            if let Some(branches) = when["branches"].as_array() {
                let patterns: Vec<&str> = branches.iter().filter_map(Value::as_str).collect();
                match branch {
                    None => {
                        skip = Some(format!(
                            "runs only on branches {}, and this commit isn't on a branch",
                            patterns.join(", ")
                        ));
                    }
                    Some(b) if !patterns.iter().any(|p| branch_matches(p, b)) => {
                        skip = Some(format!(
                            "runs only on branches {}, not {b}",
                            patterns.join(", ")
                        ));
                    }
                    _ => {}
                }
            }
            if skip.is_none()
                && let Some(events) = when["events"].as_array()
                && !events.iter().any(|e| e == trigger)
            {
                let list: Vec<&str> = events.iter().filter_map(Value::as_str).collect();
                skip = Some(format!(
                    "runs only when started by {}, not {trigger}",
                    list.join(", ")
                ));
            }
            let mut deferred = Vec::new();
            if when["status"].is_string() {
                deferred.push("status");
            }
            if when["paths_changed"].is_array() {
                deferred.push("paths_changed");
            }
            json!({
                "id": ids[i],
                "name": s["name"],
                "type": s["type"],
                "depends_on": deps(s),
                "layer": layer_of[ids[i]],
                "decision": if skip.is_some() { "skipped" } else { "planned" },
                "reason": skip,
                "deferred": deferred,
                "allow_failure": s["allow_failure"] == true,
            })
        })
        .collect();
    json!({
        "stages": planned,
        "layers": layers,
    })
}

// ---- pipeline.plan ----

/// The catalogue context the rules check against: the newest, and the bundle the files name.
async fn catalogue(
    db: &Database,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<Option<Catalogue>, RpcError> {
    let named_version = files
        .get(".veltrix/dependencies.json")
        .and_then(|b| serde_json::from_slice::<Value>(b).ok())
        .and_then(|d| d["catalogue_version"].as_str().map(str::to_owned));
    let Some(head) = crate::catalogue::head(db).await.map_err(db_error)? else {
        return Ok(None);
    };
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
    Ok(Some(Catalogue {
        newest: head.version.clone(),
        named: dir.as_deref().and_then(Bundle::from_dir),
    }))
}

/// The configuration of the project at `root` in `commit`, read from Git objects and checked as
/// for a run (`pipeline.json` required), with the repository's local branches for P021.
pub(crate) async fn checked(
    db: &Database,
    cli: &GitCli,
    repo: &Repo,
    commit: &Oid,
    root: &str,
    local: &[String],
    token: &CancelToken,
) -> Result<(Loaded, drift::Status), RpcError> {
    let Some(loaded) = load(cli, repo, commit, &clean(root), token).await? else {
        return Err(RpcError::veltrix(
            "VALIDATION_SCHEMA",
            "The commit has no .veltrix/ folder for this project.",
            json!({}),
        ));
    };
    let cat = catalogue(db, &loaded.folder.files).await?;
    let status = drift::check(
        &loaded.folder,
        &Context {
            repo: Some(&loaded.repo),
            catalogue: cat.as_ref(),
            branches: Some(local),
            today: crate::catalogue::now().chars().take(10).collect(),
            for_run: true,
        },
    );
    Ok((loaded, status))
}

/// The local branch names, and the branch HEAD is on.
pub(crate) async fn local_branches(
    cli: &GitCli,
    repo: &Repo,
    token: &CancelToken,
) -> Result<(Vec<String>, Option<String>), RpcError> {
    let branches = cli.branches(repo, token).await.map_err(git_error)?;
    let local = branches
        .iter()
        .filter_map(|b| b.name.strip_prefix("refs/heads/").map(str::to_owned))
        .collect();
    let current = branches
        .iter()
        .find(|b| b.current)
        .and_then(|b| b.name.strip_prefix("refs/heads/").map(str::to_owned));
    Ok((local, current))
}

/// A Config Spec duration (`30s`, `5m`, `1h`, `1m30s`); `None` when it isn't one.
pub fn parse_duration(s: &str) -> Option<std::time::Duration> {
    let mut total = 0u64;
    let mut n: Option<u64> = None;
    for c in s.chars() {
        match c {
            '0'..='9' => {
                n = Some(
                    n.unwrap_or(0)
                        .checked_mul(10)?
                        .checked_add(u64::from(c as u8 - b'0'))?,
                )
            }
            'h' | 'm' | 's' => {
                let unit = match c {
                    'h' => 3600,
                    'm' => 60,
                    _ => 1,
                };
                total = total.checked_add(n.take()?.checked_mul(unit)?)?;
            }
            _ => return None,
        }
    }
    (n.is_none() && total > 0).then(|| std::time::Duration::from_secs(total))
}

/// `pipeline.plan {ref?, trigger?}` for `project_id` (see the module documentation).
pub async fn preview(
    db: &Database,
    git: &GitState,
    project_id: [u8; 16],
    reference: Option<&str>,
    trigger: &str,
) -> Result<Value, RpcError> {
    preview_on(db, git, project_id, reference, trigger, None).await
}

/// [`preview`], with the branch the commit is planned for given (`on`) when `reference` is a
/// commit ID that came from a branch: a polled remote branch (E23-03) or a re-run (E22-05).
pub async fn preview_on(
    db: &Database,
    git: &GitState,
    project_id: [u8; 16],
    reference: Option<&str>,
    trigger: &str,
    on: Option<&str>,
) -> Result<Value, RpcError> {
    if !TRIGGERS.contains(&trigger) {
        return Err(RpcError::veltrix(
            "VALIDATION_SCHEMA",
            format!("{trigger:?} isn't a trigger"),
            json!({}),
        ));
    }
    let row = crate::projects::get_one(db, project_id)
        .await
        .map_err(db_error)?
        .ok_or_else(|| {
            RpcError::veltrix("PROJECT_NOT_FOUND", "that project doesn't exist", json!({}))
        })?;
    let top = std::path::PathBuf::from(row["repository"].as_str().unwrap_or_default());
    let root = row["root"].as_str().unwrap_or(".").to_owned();
    let cli = git.cli()?;
    let (repo, _) = crate::git::trust::open(&cli, db, &top).await?;
    let token = CancelToken::new();

    // The ref: a commit ID, a branch, a tag, or HEAD.
    let branches = cli.branches(&repo, &token).await.map_err(git_error)?;
    let local: Vec<String> = branches
        .iter()
        .filter_map(|b| b.name.strip_prefix("refs/heads/").map(str::to_owned))
        .collect();
    let (commit, branch) = match reference {
        None | Some("HEAD") => {
            let c = cli
                .resolve(&repo, &Rev::Head, &token)
                .await
                .map_err(git_error)?;
            let current = branches
                .iter()
                .find(|b| b.current)
                .and_then(|b| b.name.strip_prefix("refs/heads/").map(str::to_owned));
            (c, current)
        }
        Some(r) if Oid::new(r).is_ok() => {
            let c = Oid::new(r).map_err(git_error)?;
            let c = cli
                .resolve(&repo, &Rev::Commit(c), &token)
                .await
                .map_err(git_error)?;
            (c, None)
        }
        Some(r) => {
            let name = RefName::new(r).map_err(git_error)?;
            let c = cli
                .resolve(&repo, &Rev::Ref(name), &token)
                .await
                .map_err(git_error)?;
            (c, local.iter().any(|b| b == r).then(|| r.to_owned()))
        }
    };

    let branch = branch.or_else(|| on.map(str::to_owned));
    let status = checked(db, &cli, &repo, &commit, &root, &local, &token)
        .await?
        .1;
    let findings: Vec<Value> = status
        .findings
        .iter()
        .map(crate::config::Finding::json)
        .collect();
    let valid = drift::require_valid(&status).is_ok();
    let mut out = json!({
        "commit": commit.as_str(),
        "branch": branch,
        "trigger": trigger,
        "config_hash": status.hash,
        "valid": valid,
        "findings": findings,
        "gate": null,
        "pipeline_name": null,
        "stages": [],
        "layers": [],
        "concurrency": "queue",
    });
    if !valid {
        return Ok(out);
    }
    if let Some(review) = crate::config::sensitive::review(db, project_id, &status)
        .await
        .map_err(db_error)?
    {
        out["gate"] = json!({
            "needed": review.needed(),
            "first": review.first,
            "changes": review.changes.iter().map(crate::config::sensitive::Change::json).collect::<Vec<_>>(),
        });
    }
    let pipeline = status
        .snapshot
        .as_ref()
        .and_then(|(parsed, _)| parsed.get(".veltrix/pipeline.json"))
        .cloned()
        .unwrap_or(Value::Null);
    out["pipeline_name"] = pipeline["name"].clone();
    out["concurrency"] = json!(pipeline["concurrency"].as_str().unwrap_or("queue"));
    let p = plan(&pipeline, branch.as_deref(), trigger);
    out["stages"] = p["stages"].clone();
    out["layers"] = p["layers"].clone();
    Ok(out)
}

/// The editor's layout file (`.veltrix/ui/pipeline.layout.json`, Config Spec §8.3): node
/// positions `{schema_version: 1, nodes: {<stage>: {x, y}}}`, or `None` with why it's
/// ignored (absent: no note). It's never configuration: anything unexpected is ignored.
pub fn layout(path: &std::path::Path) -> (Option<Value>, Option<&'static str>) {
    const LIMIT: u64 = 1024 * 1024;
    match std::fs::metadata(path) {
        Err(_) => return (None, None),
        Ok(m) if !m.is_file() || m.len() > LIMIT => return (None, Some("unreadable")),
        Ok(_) => {}
    }
    let Some(v) = std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    else {
        return (None, Some("not_json"));
    };
    if v["schema_version"] != 1 {
        return (None, Some("unknown_version"));
    }
    let Some(nodes) = v["nodes"].as_object() else {
        return (None, Some("invalid"));
    };
    let mut out = serde_json::Map::new();
    for (id, p) in nodes {
        let (Some(x), Some(y)) = (p["x"].as_f64(), p["y"].as_f64()) else {
            return (None, Some("invalid"));
        };
        if !x.is_finite() || !y.is_finite() || id.len() > 64 {
            return (None, Some("invalid"));
        }
        out.insert(id.clone(), json!({ "x": x, "y": y }));
    }
    (Some(json!({ "nodes": out })), None)
}

pub mod cron;
pub mod poll;
pub mod reports;
pub mod run;
pub mod triggers;

#[cfg(test)]
mod tests;
