//! Projects (FR-01; E11-02): a folder in a Git repository, added to a workspace.
//!
//! Owner decisions 2026-12-09:
//! - **A folder anywhere in a repository.** The repository's top folder is found by looking
//!   for `.git` in the folder and its parents ([`find_top`]), without running anything from the
//!   repository; the project's `root` is the folder relative to it (`.` for the top folder).
//!   Trust is always checked on the top folder (Engine Spec §10.1).
//! - **Not a repository →** `PROJECT_NOT_IN_REPOSITORY`; the page offers *Initialise Git*, which
//!   adds again with `init_git` (`git init` in that folder).
//! - **Trust on add.** `project.add` answers with the repository's inspection (as
//!   `repository.inspect`); when it is `undecided`, the page asks through `repository.trust`.
//!   Declining still adds the project: it is used with reduced trust.
//! - **Stack and environments** come from discovery (E14); until then they are empty.
//!
//! Adding a project is audited as `project.add`.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use crate::audit::{self, AuditEvent};
use crate::db::{Database, DbError};
use crate::idempotency::now_millis;
use crate::instance::rfc3339_utc_millis;
use crate::ipc::secret::{uuid_string, uuid_v7_bytes};

mod delete;
pub use delete::{Deleted, delete};

/// Why a project couldn't be added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// The folder doesn't exist, isn't a folder or its path isn't usable
    /// (`PROJECT_FOLDER_NOT_FOUND`).
    FolderNotFound(String),
    /// Neither the folder nor a parent has `.git` (`PROJECT_NOT_IN_REPOSITORY`).
    NotInRepository,
    /// The folder is already a project (`PROJECT_EXISTS`).
    Exists { project_id: String, archived: bool },
    /// The workspace doesn't exist or is archived (`WORKSPACE_NOT_FOUND`).
    WorkspaceNotFound,
    /// No project has that ID (`PROJECT_NOT_FOUND`).
    NotFound,
    /// The project is archived, so it can't be changed (`PROJECT_ARCHIVED`).
    Archived,
    /// Restoring needs the project's workspace to be active (`PROJECT_WORKSPACE_ARCHIVED`).
    WorkspaceArchived,
    /// Only an archived project can be deleted (`PROJECT_NOT_ARCHIVED`).
    NotArchived,
    /// The name typed to confirm a deletion isn't the project's (`PROJECT_NAME_MISMATCH`).
    NameMismatch,
    /// The project has jobs still queued or running (`PROJECT_BUSY`).
    Busy { jobs: i64 },
    /// The project has history that must stay: releases, deployments, servers assigned to its
    /// environments (`PROJECT_HAS_HISTORY`); the kinds found.
    HasHistory(Vec<&'static str>),
}

impl Problem {
    /// The catalogue code.
    pub fn code(&self) -> &'static str {
        match self {
            Self::FolderNotFound(_) => "PROJECT_FOLDER_NOT_FOUND",
            Self::NotInRepository => "PROJECT_NOT_IN_REPOSITORY",
            Self::Exists { .. } => "PROJECT_EXISTS",
            Self::WorkspaceNotFound => "WORKSPACE_NOT_FOUND",
            Self::NotFound => "PROJECT_NOT_FOUND",
            Self::Archived => "PROJECT_ARCHIVED",
            Self::WorkspaceArchived => "PROJECT_WORKSPACE_ARCHIVED",
            Self::NotArchived => "PROJECT_NOT_ARCHIVED",
            Self::NameMismatch => "PROJECT_NAME_MISMATCH",
            Self::Busy { .. } => "PROJECT_BUSY",
            Self::HasHistory(_) => "PROJECT_HAS_HISTORY",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::FolderNotFound(why) => why.clone(),
            Self::NotInRepository => "the folder isn't in a Git repository".into(),
            Self::Exists { archived: true, .. } => {
                "the folder is already a project, which is archived".into()
            }
            Self::Exists { .. } => "the folder is already a project".into(),
            Self::WorkspaceNotFound => "no active workspace has that ID".into(),
            Self::NotFound => "no project has that ID".into(),
            Self::Archived => "the project is archived".into(),
            Self::WorkspaceArchived => "the project's workspace is archived".into(),
            Self::NotArchived => "only an archived project can be deleted".into(),
            Self::NameMismatch => "the name typed isn't the project's name".into(),
            Self::Busy { jobs } => format!("the project has {jobs} job(s) still queued or running"),
            Self::HasHistory(kinds) => {
                format!("the project has {} that must be kept", kinds.join(", "))
            }
        }
    }

    /// The error's data.
    pub fn data(&self) -> Value {
        match self {
            Self::Exists {
                project_id,
                archived,
            } => json!({ "project_id": project_id, "archived": archived }),
            Self::Busy { jobs } => json!({ "jobs": jobs }),
            Self::HasHistory(kinds) => json!({ "kinds": kinds }),
            _ => json!({}),
        }
    }
}

/// The chosen folder, checked: absolute, an existing folder, canonical and valid Unicode.
pub fn folder(path: &str) -> Result<PathBuf, Problem> {
    let p = Path::new(path);
    if !p.is_absolute() {
        return Err(Problem::FolderNotFound(format!(
            "{path} isn't an absolute path"
        )));
    }
    let canonical = crate::git::trust::canonical_sync(p)
        .ok_or_else(|| Problem::FolderNotFound(format!("{path} doesn't exist")))?;
    if !canonical.is_dir() {
        return Err(Problem::FolderNotFound(format!("{path} isn't a folder")));
    }
    if canonical.to_str().is_none() {
        return Err(Problem::FolderNotFound(format!(
            "{path} has a name that isn't valid Unicode"
        )));
    }
    Ok(canonical)
}

/// The top folder of the repository holding `folder` (canonical): the nearest of it and its
/// parents with a `.git` entry (a folder, or a file for worktrees and submodules). Nothing
/// from the repository is run to find it.
pub fn find_top(folder: &Path) -> Option<PathBuf> {
    folder
        .ancestors()
        .find(|a| std::fs::symlink_metadata(a.join(".git")).is_ok())
        .map(Path::to_path_buf)
}

/// `folder` relative to `top`, with `/` between names; `.` when they are the same.
pub fn root_of(top: &Path, folder: &Path) -> Option<String> {
    let rel = folder.strip_prefix(top).ok()?;
    let parts: Option<Vec<&str>> = rel.components().map(|c| c.as_os_str().to_str()).collect();
    let parts = parts?;
    Some(if parts.is_empty() {
        ".".into()
    } else {
        parts.join("/")
    })
}

/// The project's name when none is given: the folder's own name.
pub fn default_name(folder: &Path) -> String {
    folder
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(crate::workspaces::clean_name)
        .unwrap_or_else(|| "Project".into())
}

/// A slug for `name`: lowercase ASCII letters, digits and single hyphens, starting with a
/// letter, at most 40 characters.
pub fn slug_of(name: &str) -> String {
    let mut s = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            s.push(c);
        } else if !s.ends_with('-') {
            s.push('-');
        }
    }
    let mut s = s.trim_matches('-').to_owned();
    if !s.starts_with(|c: char| c.is_ascii_lowercase()) {
        s = if s.is_empty() {
            "project".into()
        } else {
            format!("p-{s}")
        };
    }
    s.truncate(40);
    s.trim_end_matches('-').to_owned()
}

/// `slug`, or `slug-2`, `slug-3`… if a project already has it.
fn unique_slug(c: &Connection, slug: &str) -> rusqlite::Result<String> {
    let taken = |s: &str| -> rusqlite::Result<bool> {
        c.query_row("SELECT 1 FROM projects WHERE slug = ?1", [s], |_| Ok(()))
            .optional()
            .map(|r| r.is_some())
    };
    if !taken(slug)? {
        return Ok(slug.to_owned());
    }
    for n in 2.. {
        let suffix = format!("-{n}");
        let mut base = slug.to_owned();
        base.truncate(40 - suffix.len());
        let candidate = format!("{}{suffix}", base.trim_end_matches('-'));
        if !taken(&candidate)? {
            return Ok(candidate);
        }
    }
    Ok(slug.to_owned())
}

const SELECT: &str = "SELECT p.id, p.workspace_id, p.name, p.slug, r.path, p.root, p.language,
       p.framework, p.app_type, p.status, p.created_at, p.archived_at, r.git_config_trust
     FROM projects p JOIN repositories r ON r.id = p.repository_id";

fn uuid_of(bytes: &[u8]) -> String {
    let mut b = [0u8; 16];
    b.copy_from_slice(&bytes[..16.min(bytes.len())]);
    uuid_string(&b)
}

/// The project's folder: the repository's top folder joined with its root.
fn path_of(repository: &str, root: &str) -> String {
    if root == "." {
        return repository.to_owned();
    }
    let mut p = PathBuf::from(repository);
    p.extend(root.split('/'));
    p.to_string_lossy().into_owned()
}

fn row(c: &Connection, r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let id: Vec<u8> = r.get(0)?;
    let repository: String = r.get(4)?;
    let root: String = r.get(5)?;
    let mut stmt =
        c.prepare_cached("SELECT name, kind FROM environments WHERE project_id = ?1 AND removed_at IS NULL ORDER BY created_at, name")?;
    let environments = stmt
        .query_map([id.as_slice()], |e| {
            Ok(json!({ "name": e.get::<_, String>(0)?, "kind": e.get::<_, String>(1)? }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({
        "project_id": uuid_of(&id),
        "workspace_id": uuid_of(&r.get::<_, Vec<u8>>(1)?),
        "name": r.get::<_, String>(2)?,
        "slug": r.get::<_, String>(3)?,
        "path": path_of(&repository, &root),
        "repository": repository,
        "root": root,
        "stack": {
            "language": r.get::<_, Option<String>>(6)?,
            "framework": r.get::<_, Option<String>>(7)?,
            "app_type": r.get::<_, Option<String>>(8)?,
        },
        "environments": environments,
        "status": r.get::<_, String>(9)?,
        "created_at": r.get::<_, String>(10)?,
        "archived_at": r.get::<_, Option<String>>(11)?,
        "git_trust": r.get::<_, String>(12)?,
    }))
}

fn get(c: &Connection, id: &[u8]) -> rusqlite::Result<Option<Value>> {
    let mut stmt = c.prepare(&format!("{SELECT} WHERE p.id = ?1"))?;
    let mut rows = stmt.query([id])?;
    match rows.next()? {
        Some(r) => row(c, r).map(Some),
        None => Ok(None),
    }
}

/// The project with `id`, archived or not.
pub async fn get_one(database: &Database, id: [u8; 16]) -> Result<Option<Value>, DbError> {
    database.read(move |c| get(c, &id)).await
}

/// The one suggested next step for a project (UX P1; E11-03, owner decisions 2026-12-09):
/// `(id, available)`. `available` is false when the story that does it isn't built yet, so
/// the page says what's next without offering a button. `discovery` is the latest discovery
/// result's questions left and whether it's confirmed, `None` if discovery has never run
/// (E17-01, E17-03). `files_missing` is whether `.veltrix/` lacks a file the files step writes
/// (`dependencies.json`, `pipeline.json`): files written before a catalogue was installed
/// leave those out, so a confirmed project offers the files step again.
pub fn next_action(
    undecided_trust: bool,
    project: &Value,
    discovery: Option<(usize, bool)>,
    files_missing: bool,
) -> Option<(&'static str, bool)> {
    // An archived project has nothing to do until it's restored.
    if project["status"] == "archived" {
        return None;
    }
    if undecided_trust {
        return Some(("review_trust", true));
    }
    match discovery {
        // Discovery (E14) analyses the project; the guided review asks what it couldn't tell
        // (E17-01); then the files are previewed and written (E17-03).
        None => Some(("analyse", true)),
        Some((n, _)) if n > 0 => Some(("review_discovery", true)),
        Some((_, false)) => Some(("write_files", true)),
        Some((_, true)) if files_missing => Some(("write_files", true)),
        Some((_, true)) => None,
    }
}

/// Whether a repository path (relative to the top folder, `/` between names) is inside the
/// project's `root`.
pub fn in_root(root: &str, path: &str) -> bool {
    root == "."
        || path == root
        || path
            .strip_prefix(root)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Projects, by name: in `workspace` if given, active only unless `include_archived`.
pub async fn list(
    database: &Database,
    workspace: Option<[u8; 16]>,
    include_archived: bool,
) -> Result<Vec<Value>, DbError> {
    database
        .read(move |c| {
            let mut sql = format!("{SELECT} WHERE (?1 IS NULL OR p.workspace_id = ?1)");
            if !include_archived {
                sql.push_str(" AND p.status = 'active'");
            }
            sql.push_str(" ORDER BY p.status, lower(p.name), p.created_at");
            let mut stmt = c.prepare(&sql)?;
            let mut rows = stmt.query([workspace.as_ref().map(|w| w.as_slice())])?;
            let mut out = Vec::new();
            while let Some(r) = rows.next()? {
                out.push(row(c, r)?);
            }
            Ok(out)
        })
        .await
}

/// What [`add`] stores.
#[derive(Debug, Clone)]
pub struct NewProject {
    pub workspace: [u8; 16],
    /// The repository's top folder, canonical.
    pub repository: String,
    /// The folder relative to it ([`root_of`]).
    pub root: String,
    pub name: String,
    /// The repository's trust as just scanned: `true` when its configuration needs a decision
    /// that hasn't been made (it is then recorded as `untrusted` until the user decides).
    pub undecided: bool,
    /// Git was initialised in the folder for this project.
    pub initialised_git: bool,
}

/// The project already at `repository` and `root`, if any: `(id, archived)`.
async fn existing(
    database: &Database,
    repository: String,
    root: String,
) -> Result<Option<(String, bool)>, DbError> {
    database
        .read(move |c| {
            c.query_row(
                "SELECT p.id, p.status FROM projects p JOIN repositories r ON r.id = p.repository_id
                 WHERE r.path = ?1 AND p.root = ?2",
                params![repository, root],
                |r| Ok((uuid_of(&r.get::<_, Vec<u8>>(0)?), r.get::<_, String>(1)? == "archived")),
            )
            .optional()
        })
        .await
}

/// Refuses an inactive workspace or a folder that's already a project, before anything is
/// written to the folder (`git init`).
pub async fn check(
    database: &Database,
    workspace: [u8; 16],
    repository: Option<String>,
    root: Option<String>,
) -> Result<Result<(), Problem>, DbError> {
    let active: bool = database
        .read(move |c| {
            c.query_row(
                "SELECT 1 FROM workspaces WHERE id = ?1 AND archived_at IS NULL",
                [workspace.as_slice()],
                |_| Ok(()),
            )
            .optional()
            .map(|r| r.is_some())
        })
        .await?;
    if !active {
        return Ok(Err(Problem::WorkspaceNotFound));
    }
    if let (Some(repository), Some(root)) = (repository, root)
        && let Some((project_id, archived)) = existing(database, repository, root).await?
    {
        return Ok(Err(Problem::Exists {
            project_id,
            archived,
        }));
    }
    Ok(Ok(()))
}

/// Adds the project, with its repository if it's new, and audits it (`project.add`).
pub async fn add(
    database: &Database,
    new: NewProject,
    correlation_id: Option<[u8; 16]>,
) -> Result<Result<Value, Problem>, DbError> {
    let repo_id = uuid_v7_bytes().map_err(to_sql)?;
    let project_id = uuid_v7_bytes().map_err(to_sql)?;
    database
        .write(move |tx| {
            let active: Option<()> = tx
                .query_row(
                    "SELECT 1 FROM workspaces WHERE id = ?1 AND archived_at IS NULL",
                    [new.workspace.as_slice()],
                    |_| Ok(()),
                )
                .optional()?;
            if active.is_none() {
                return Ok(Err(Problem::WorkspaceNotFound));
            }
            let now = rfc3339_utc_millis(now_millis());
            let repository_id: Vec<u8> = tx.query_row(
                "INSERT INTO repositories (id, path, git_config_trust, created_at)
                   VALUES (?1, ?2, 'none_needed', ?3)
                 ON CONFLICT (path) DO UPDATE SET path = excluded.path
                 RETURNING id",
                params![repo_id.as_slice(), new.repository, now],
                |r| r.get(0),
            )?;
            // Until the user decides, the repository is used with reduced trust: say so.
            if new.undecided {
                tx.execute(
                    "UPDATE repositories SET git_config_trust = 'untrusted', trusted_at = NULL
                     WHERE id = ?1",
                    [repository_id.as_slice()],
                )?;
            }
            if let Some((id, status)) = tx
                .query_row(
                    "SELECT id, status FROM projects WHERE repository_id = ?1 AND root = ?2",
                    params![repository_id.as_slice(), new.root],
                    |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, String>(1)?)),
                )
                .optional()?
            {
                return Ok(Err(Problem::Exists {
                    project_id: uuid_of(&id),
                    archived: status == "archived",
                }));
            }
            let slug = unique_slug(tx, &slug_of(&new.name))?;
            tx.execute(
                "INSERT INTO projects (id, workspace_id, repository_id, root, name, slug, created_at)
                   VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    project_id.as_slice(),
                    new.workspace.as_slice(),
                    repository_id.as_slice(),
                    new.root,
                    new.name,
                    slug,
                    now,
                ],
            )?;
            let mut event = AuditEvent::new(
                "project.add",
                json!({
                    "path": path_of(&new.repository, &new.root),
                    "repository": new.repository,
                    "root": new.root,
                    "name": new.name,
                    "initialised_git": new.initialised_git,
                }),
            );
            event.subject_type = Some("project".into());
            event.subject_id = Some(project_id);
            event.project_id = Some(project_id);
            event.correlation_id = correlation_id;
            audit::record(tx, &event)?;
            Ok(get(tx, &project_id)?.ok_or(Problem::WorkspaceNotFound))
        })
        .await
}

/// A change to a project from its settings (E11-04; owner decisions 2026-12-09).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// A new name (already cleaned); the slug stays, so names in containers and on servers
    /// don't change.
    Rename(String),
    /// Into another active workspace.
    Move([u8; 16]),
    /// Hidden from the list; nothing is deleted. Archiving twice changes nothing.
    Archive,
    /// Back in the list, if its workspace is active. Restoring an active project changes
    /// nothing.
    Restore,
    /// Another folder of the same repository becomes the project's root: the app chosen from
    /// a monorepo's candidates (Discovery Spec §8.4; E14-06). Checked with [`app_root`] first.
    Root(String),
}

/// `root` as a project root inside the repository whose top folder is `top`: `.` for the
/// top, or a relative path (`apps/web`) to a folder that is inside it once links are resolved.
pub fn app_root(top: &Path, root: &str) -> Result<String, Problem> {
    let clean = root.trim().trim_start_matches("./").trim_end_matches('/');
    let clean = if clean.is_empty() { "." } else { clean };
    let bad = || Problem::FolderNotFound(root.chars().take(200).collect());
    if clean != "."
        && (clean.starts_with('/')
            || clean.contains('\\')
            || clean
                .split('/')
                .any(|p| p.is_empty() || p == "." || p == ".."))
    {
        return Err(bad());
    }
    let (Ok(t), Ok(f)) = (top.canonicalize(), top.join(clean).canonicalize()) else {
        return Err(bad());
    };
    if !f.is_dir() || !f.starts_with(&t) {
        return Err(bad());
    }
    Ok(clean.to_owned())
}

impl Change {
    fn action(&self) -> &'static str {
        match self {
            Self::Rename(_) => "project.rename",
            Self::Move(_) => "project.move",
            Self::Archive => "project.archive",
            Self::Restore => "project.restore",
            Self::Root(_) => "project.root.set",
        }
    }
}

fn workspace_active(c: &Connection, id: &[u8]) -> rusqlite::Result<bool> {
    c.query_row(
        "SELECT 1 FROM workspaces WHERE id = ?1 AND archived_at IS NULL",
        [id],
        |_| Ok(()),
    )
    .optional()
    .map(|r| r.is_some())
}

/// Applies `change` to the project `id` and audits it (`project.rename`, `project.move`,
/// `project.archive`, `project.restore`) when something changed.
pub async fn change(
    database: &Database,
    id: [u8; 16],
    change: Change,
    correlation_id: Option<[u8; 16]>,
) -> Result<Result<Value, Problem>, DbError> {
    database
        .write(move |tx| {
            let Some(current) = get(tx, &id)? else {
                return Ok(Err(Problem::NotFound));
            };
            let archived = current["status"] == "archived";
            let data = match &change {
                Change::Rename(name) => {
                    if archived {
                        return Ok(Err(Problem::Archived));
                    }
                    if current["name"] == name.as_str() {
                        return Ok(Ok(current));
                    }
                    tx.execute(
                        "UPDATE projects SET name = ?2 WHERE id = ?1",
                        params![id.as_slice(), name],
                    )?;
                    json!({ "from": current["name"], "to": name })
                }
                Change::Move(workspace) => {
                    if archived {
                        return Ok(Err(Problem::Archived));
                    }
                    if !workspace_active(tx, workspace)? {
                        return Ok(Err(Problem::WorkspaceNotFound));
                    }
                    let to = uuid_string(workspace);
                    if current["workspace_id"] == to.as_str() {
                        return Ok(Ok(current));
                    }
                    tx.execute(
                        "UPDATE projects SET workspace_id = ?2 WHERE id = ?1",
                        params![id.as_slice(), workspace.as_slice()],
                    )?;
                    json!({ "from": current["workspace_id"], "to": to })
                }
                Change::Archive => {
                    if archived {
                        return Ok(Ok(current));
                    }
                    tx.execute(
                        "UPDATE projects SET status = 'archived', archived_at = ?2 WHERE id = ?1",
                        params![id.as_slice(), rfc3339_utc_millis(now_millis())],
                    )?;
                    json!({})
                }
                Change::Root(root) => {
                    if archived {
                        return Ok(Err(Problem::Archived));
                    }
                    if current["root"] == root.as_str() {
                        return Ok(Ok(current));
                    }
                    // One project per folder (`repository_id` + `root`).
                    let other: Option<(Vec<u8>, String)> = tx
                        .query_row(
                            "SELECT id, status FROM projects WHERE root = ?2
                               AND repository_id = (SELECT repository_id FROM projects WHERE id = ?1)",
                            params![id.as_slice(), root],
                            |r| Ok((r.get(0)?, r.get(1)?)),
                        )
                        .optional()?;
                    if let Some((other, status)) = other {
                        return Ok(Err(Problem::Exists {
                            project_id: uuid_of(&other),
                            archived: status == "archived",
                        }));
                    }
                    tx.execute(
                        "UPDATE projects SET root = ?2 WHERE id = ?1",
                        params![id.as_slice(), root],
                    )?;
                    json!({ "from": current["root"], "to": root })
                }
                Change::Restore => {
                    if !archived {
                        return Ok(Ok(current));
                    }
                    let workspace: Vec<u8> = tx.query_row(
                        "SELECT workspace_id FROM projects WHERE id = ?1",
                        [id.as_slice()],
                        |r| r.get(0),
                    )?;
                    if !workspace_active(tx, &workspace)? {
                        return Ok(Err(Problem::WorkspaceArchived));
                    }
                    tx.execute(
                        "UPDATE projects SET status = 'active', archived_at = NULL WHERE id = ?1",
                        [id.as_slice()],
                    )?;
                    json!({})
                }
            };
            let mut event = AuditEvent::new(change.action(), data);
            event.subject_type = Some("project".into());
            event.subject_id = Some(id);
            event.project_id = Some(id);
            event.correlation_id = correlation_id;
            audit::record(tx, &event)?;
            Ok(get(tx, &id)?.ok_or(Problem::NotFound))
        })
        .await
}

fn to_sql(e: std::io::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> (crate::test_support::TempDir, Database) {
        let t = crate::test_support::TempDir::new("projects");
        let d = Database::open(t.path()).unwrap();
        (t, d)
    }

    async fn workspace(d: &Database) -> [u8; 16] {
        let w = crate::workspaces::create(d, "W".into())
            .await
            .unwrap()
            .unwrap();
        crate::ipc::secret::parse_uuid(w["workspace_id"].as_str().unwrap()).unwrap()
    }

    fn new(workspace: [u8; 16], root: &str, name: &str) -> NewProject {
        NewProject {
            workspace,
            repository: "/work/repo".into(),
            root: root.into(),
            name: name.into(),
            undecided: false,
            initialised_git: false,
        }
    }

    #[test]
    fn the_next_action_reviews_trust_then_analyses() {
        let bare = json!({ "stack": { "language": null, "framework": null, "app_type": null } });
        let known =
            json!({ "stack": { "language": "php", "framework": "laravel", "app_type": "server" } });
        assert_eq!(
            next_action(true, &bare, None, false),
            Some(("review_trust", true))
        );
        assert_eq!(
            next_action(false, &bare, None, false),
            Some(("analyse", true))
        );
        assert_eq!(
            next_action(false, &known, Some((0, false)), false),
            Some(("write_files", true))
        );
        assert_eq!(next_action(false, &known, Some((0, true)), false), None);
        // Files written before a catalogue existed: the files step is offered again.
        assert_eq!(
            next_action(false, &known, Some((0, true)), true),
            Some(("write_files", true))
        );
        // Missing files don't skip questions still to answer.
        assert_eq!(
            next_action(false, &known, Some((3, true)), true),
            Some(("review_discovery", true))
        );
        assert_eq!(
            next_action(false, &known, Some((3, false)), false),
            Some(("review_discovery", true))
        );
    }

    #[test]
    fn changes_count_inside_the_root_only() {
        assert!(in_root(".", "anything/at/all"));
        assert!(in_root("apps/web", "apps/web/src/main.ts"));
        assert!(in_root("apps/web", "apps/web"));
        assert!(!in_root("apps/web", "apps/website/x"));
        assert!(!in_root("apps/web", "README.md"));
    }

    #[test]
    fn slugs_are_lowercase_words_joined_by_hyphens() {
        assert_eq!(slug_of("My Shop"), "my-shop");
        assert_eq!(slug_of("  API (v2) "), "api-v2");
        assert_eq!(slug_of("2048"), "p-2048");
        assert_eq!(slug_of("Café"), "caf");
        assert_eq!(slug_of("日本"), "project");
        assert_eq!(slug_of(&"a ".repeat(40)).len(), 39);
        for s in ["my-shop", "p-2048", "project"] {
            assert!(s.starts_with(|c: char| c.is_ascii_lowercase()));
        }
    }

    #[test]
    fn the_top_folder_is_found_by_its_git_entry() {
        let t = crate::test_support::TempDir::new("projects-top");
        let top = t.path().join("repo");
        let app = top.join("apps").join("web");
        std::fs::create_dir_all(&app).unwrap();
        assert_eq!(find_top(&app), None);
        std::fs::create_dir(top.join(".git")).unwrap();
        assert_eq!(find_top(&app), Some(top.clone()));
        assert_eq!(root_of(&top, &app).as_deref(), Some("apps/web"));
        assert_eq!(root_of(&top, &top).as_deref(), Some("."));
        // A .git file (worktrees, submodules) counts too.
        std::fs::write(app.join(".git"), "gitdir: elsewhere").unwrap();
        assert_eq!(find_top(&app), Some(app.clone()));
        assert_eq!(default_name(&app), "web");
        assert!(matches!(
            folder("relative"),
            Err(Problem::FolderNotFound(_))
        ));
        assert!(matches!(
            folder(&app.join("missing").to_string_lossy()),
            Err(Problem::FolderNotFound(_))
        ));
        assert!(matches!(
            folder(&app.join(".git").to_string_lossy()),
            Err(Problem::FolderNotFound(_))
        ));
    }

    #[test]
    fn an_app_root_stays_inside_the_repository() {
        let t = crate::test_support::TempDir::new("app-root");
        let top = t.path().join("repo");
        std::fs::create_dir_all(top.join("apps/web")).unwrap();
        std::fs::write(top.join("README.md"), "x").unwrap();
        assert_eq!(app_root(&top, "apps/web").unwrap(), "apps/web");
        assert_eq!(app_root(&top, "./apps/web/").unwrap(), "apps/web");
        assert_eq!(app_root(&top, ".").unwrap(), ".");
        assert_eq!(app_root(&top, "./").unwrap(), ".");
        for bad in [
            "../other",
            "/etc",
            "apps/../../x",
            "apps//web",
            "README.md",
            "missing",
            "apps\\web",
        ] {
            assert!(app_root(&top, bad).is_err(), "{bad}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(t.path(), top.join("out")).unwrap();
            assert!(app_root(&top, "out").is_err(), "a link leading outside");
        }
    }

    #[tokio::test]
    async fn the_root_changes_to_the_chosen_app_once_per_folder() {
        let (_t, d) = db();
        let w = workspace(&d).await;
        let top = add(&d, new(w, ".", "Mono"), None).await.unwrap().unwrap();
        let other = add(&d, new(w, "apps/api", "API"), None)
            .await
            .unwrap()
            .unwrap();
        let id = crate::ipc::secret::parse_uuid(top["project_id"].as_str().unwrap()).unwrap();
        let web = change(&d, id, Change::Root("apps/web".into()), None)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(web["root"], "apps/web");
        assert_eq!(
            PathBuf::from(web["path"].as_str().unwrap()),
            PathBuf::from("/work/repo/apps/web")
        );
        // A folder another project has is refused, with that project.
        assert_eq!(
            change(&d, id, Change::Root("apps/api".into()), None)
                .await
                .unwrap(),
            Err(Problem::Exists {
                project_id: other["project_id"].as_str().unwrap().into(),
                archived: false
            })
        );
        let audited: i64 = d
            .read(|c| {
                c.query_row(
                    "SELECT count(*) FROM audit_logs WHERE action = 'project.root.set'",
                    [],
                    |r| r.get(0),
                )
            })
            .await
            .unwrap();
        assert_eq!(audited, 1);
        // Archived projects don't change.
        change(&d, id, Change::Archive, None)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            change(&d, id, Change::Root(".".into()), None)
                .await
                .unwrap(),
            Err(Problem::Archived)
        );
    }

    #[tokio::test]
    async fn projects_are_added_once_listed_and_audited() {
        let (_t, d) = db();
        let w = workspace(&d).await;
        let a = add(&d, new(w, ".", "Shop"), None).await.unwrap().unwrap();
        assert_eq!(a["path"], "/work/repo");
        assert_eq!(a["slug"], "shop");
        assert_eq!(a["status"], "active");
        assert_eq!(a["git_trust"], "none_needed");
        assert_eq!(
            a["stack"],
            json!({ "language": null, "framework": null, "app_type": null })
        );
        assert_eq!(a["environments"], json!([]));
        // A subfolder of the same repository is another project; the slug stays unique.
        let mut b = new(w, "apps/admin", "Shop");
        b.undecided = true;
        let b = add(&d, b, None).await.unwrap().unwrap();
        assert_eq!(b["slug"], "shop-2");
        assert_eq!(
            PathBuf::from(b["path"].as_str().unwrap()),
            PathBuf::from("/work/repo").join("apps").join("admin")
        );
        // Undecided: recorded as untrusted, for both (they share the repository).
        assert_eq!(b["git_trust"], "untrusted");
        // The same folder again is refused, with the existing project.
        let again = add(&d, new(w, ".", "Other"), None).await.unwrap();
        assert_eq!(
            again,
            Err(Problem::Exists {
                project_id: a["project_id"].as_str().unwrap().into(),
                archived: false
            })
        );
        assert_eq!(
            check(&d, w, Some("/work/repo".into()), Some("apps/admin".into()))
                .await
                .unwrap()
                .map_err(|p| p.code()),
            Err("PROJECT_EXISTS")
        );
        let names: Vec<_> = list(&d, Some(w), false)
            .await
            .unwrap()
            .iter()
            .map(|p| {
                (
                    p["root"].as_str().unwrap().to_owned(),
                    p["git_trust"].clone(),
                )
            })
            .collect();
        assert_eq!(
            names,
            [
                // Same name: oldest first.
                (".".to_owned(), json!("untrusted")),
                ("apps/admin".to_owned(), json!("untrusted"))
            ]
        );
        assert!(list(&d, Some([9; 16]), false).await.unwrap().is_empty());
        assert_eq!(list(&d, None, false).await.unwrap().len(), 2);
        // The workspace counts them, so it can't be archived now.
        assert_eq!(
            crate::workspaces::list(&d, false).await.unwrap()[0]["active_projects"],
            2
        );
        let audited: i64 = d
            .read(|c| {
                c.query_row(
                    "SELECT count(*) FROM audit_logs WHERE action = 'project.add'",
                    [],
                    |r| r.get(0),
                )
            })
            .await
            .unwrap();
        assert_eq!(audited, 2);
    }

    #[tokio::test]
    async fn projects_are_renamed_moved_archived_and_restored() {
        let (_t, d) = db();
        let w = workspace(&d).await;
        let other = crate::workspaces::create(&d, "Other".into())
            .await
            .unwrap()
            .unwrap();
        let o = crate::ipc::secret::parse_uuid(other["workspace_id"].as_str().unwrap()).unwrap();
        let p = add(&d, new(w, ".", "Shop"), None).await.unwrap().unwrap();
        let id = crate::ipc::secret::parse_uuid(p["project_id"].as_str().unwrap()).unwrap();

        let renamed = change(&d, id, Change::Rename("Store".into()), None)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(renamed["name"], "Store");
        assert_eq!(renamed["slug"], "shop", "the slug stays");
        let moved = change(&d, id, Change::Move(o), None)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(moved["workspace_id"], other["workspace_id"]);
        assert_eq!(
            change(&d, id, Change::Move([9; 16]), None).await.unwrap(),
            Err(Problem::WorkspaceNotFound)
        );
        // The old workspace can be archived now; the project's new one can't.
        assert_eq!(
            crate::workspaces::archive(&d, o).await.unwrap(),
            Err(crate::workspaces::Problem::NotEmpty)
        );

        let archived = change(&d, id, Change::Archive, None)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(archived["status"], "archived");
        assert!(archived["archived_at"].is_string());
        assert_eq!(
            change(&d, id, Change::Archive, None)
                .await
                .unwrap()
                .unwrap(),
            archived
        );
        assert!(list(&d, Some(o), false).await.unwrap().is_empty());
        assert_eq!(list(&d, Some(o), true).await.unwrap().len(), 1);
        assert_eq!(next_action(true, &archived, None, false), None);
        for c in [Change::Rename("X".into()), Change::Move(w)] {
            assert_eq!(
                change(&d, id, c, None).await.unwrap(),
                Err(Problem::Archived)
            );
        }
        // Its workspace archived meanwhile: restoring waits for the workspace.
        crate::workspaces::archive(&d, o).await.unwrap().unwrap();
        assert_eq!(
            change(&d, id, Change::Restore, None).await.unwrap(),
            Err(Problem::WorkspaceArchived)
        );
        crate::workspaces::restore(&d, o).await.unwrap().unwrap();
        let back = change(&d, id, Change::Restore, None)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(back["status"], "active");
        assert!(back["archived_at"].is_null());
        assert_eq!(
            change(&d, [9; 16], Change::Archive, None).await.unwrap(),
            Err(Problem::NotFound)
        );
        let actions: Vec<String> = d
            .read(|c| {
                let mut st = c.prepare(
                    "SELECT action FROM audit_logs WHERE action LIKE 'project.%' ORDER BY seq",
                )?;
                st.query_map([], |r| r.get(0))?.collect()
            })
            .await
            .unwrap();
        assert_eq!(
            actions,
            [
                "project.add",
                "project.rename",
                "project.move",
                "project.archive",
                "project.restore"
            ]
        );
    }

    #[tokio::test]
    async fn only_active_workspaces_take_projects() {
        let (_t, d) = db();
        assert_eq!(
            add(&d, new([9; 16], ".", "X"), None).await.unwrap(),
            Err(Problem::WorkspaceNotFound)
        );
        assert_eq!(
            check(&d, [9; 16], None, None).await.unwrap(),
            Err(Problem::WorkspaceNotFound)
        );
    }
}
