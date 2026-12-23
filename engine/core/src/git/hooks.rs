//! Git hooks for triggers (Engine Spec §13; E23-02).
//!
//! - **The launcher.** At every start the engine writes `<data>/bin/veltrix-trigger`, a small
//!   `sh` script that runs the current engine binary's `trigger` subcommand. Hooks call the
//!   launcher, so moving or updating the app never breaks them; with VELTRIX uninstalled the
//!   launcher is gone and the hooks do nothing.
//! - **The block.** Installing adds a marked block to `<git common dir>/hooks/<event>`, right
//!   after the shebang so a hook that ends with `exit` still reaches it. The block runs the
//!   launcher in the background with every stream closed, so it never waits, never prints and
//!   never changes the hook's exit status: Git is never blocked. An existing hook is kept;
//!   removing deletes only the block (and the file, when nothing else is left in it).
//! - **Hook managers.** When `core.hooksPath` is set (Husky, or a shared hooks folder), or the
//!   event's hook was written by Husky, lefthook or pre-commit, nothing is written: those tools
//!   rewrite their hooks, so the user is shown the line to add to theirs instead. A lefthook
//!   configuration in the repository counts too, since `lefthook install` replaces hooks.
//! - **A disabled hook** (present but not executable) is left alone: making it executable
//!   would switch the user's own hook back on.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::cli::{GitCli, Repo};
use crate::cancel::CancelToken;

/// The hook events a trigger can use (Config Spec §5.5).
pub const EVENTS: &[&str] = &["post-commit", "post-merge", "pre-push"];

/// The block's first and last lines.
pub const BEGIN: &str = "# >>> VELTRIX trigger: added by VELTRIX, remove it from the app >>>";
pub const END: &str = "# <<< VELTRIX trigger <<<";

/// `<data>/bin/veltrix-trigger`.
pub fn launcher_path(data: &Path) -> PathBuf {
    data.join("bin").join("veltrix-trigger")
}

/// `s` in single quotes for `sh`.
pub fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// A path as `sh` (Git for Windows' too) reads it: forward slashes.
fn sh_path(p: &Path) -> String {
    let s = p.to_string_lossy().into_owned();
    if cfg!(windows) {
        s.replace('\\', "/")
    } else {
        s
    }
}

/// The launcher script for engine binary `exe`.
pub fn launcher_script(exe: &Path) -> String {
    format!(
        "#!/bin/sh\n# Written by VELTRIX at every engine start; Git hooks call it (Engine Spec §13).\n\
         exec {} trigger \"$@\"\n",
        sh_quote(&sh_path(exe))
    )
}

/// Writes the launcher for `exe` under `data` (replacing it), executable by its owner only.
pub fn write_launcher(data: &Path, exe: &Path) -> std::io::Result<PathBuf> {
    let path = launcher_path(data);
    let dir = path.parent().unwrap_or(data);
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(".veltrix-trigger.tmp");
    std::fs::write(&tmp, launcher_script(exe))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o700))?;
    }
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

/// The command a hook runs for `event`, with the launcher written as `launcher` (already
/// quoted for `sh`): only when the launcher exists, in the background, every stream closed.
pub fn call_line(launcher: &str, event: &str) -> String {
    format!(
        "if [ -x {launcher} ]; then {launcher} --repo \"$PWD\" --event {event} </dev/null >/dev/null 2>&1 & fi"
    )
}

/// The marked block for `event`.
pub fn block(launcher: &Path, event: &str) -> String {
    format!(
        "{BEGIN}\n{}\n{END}\n",
        call_line(&sh_quote(&sh_path(launcher)), event)
    )
}

/// The launcher for a line the user copies into a hook manager's file, which is often
/// committed: under the home folder it's written from `$HOME`, so it holds no user name and
/// works for anyone with VELTRIX (and does nothing for anyone without).
pub fn portable_launcher(launcher: &Path, home: Option<&Path>) -> String {
    let full = sh_path(launcher);
    if let Some(home) = home {
        let home = sh_path(home);
        if let Some(rest) = full.strip_prefix(home.trim_end_matches('/'))
            && rest.starts_with('/')
        {
            let esc: String = rest
                .chars()
                .flat_map(|c| match c {
                    '"' | '\\' | '$' | '`' => vec!['\\', c],
                    c => vec![c],
                })
                .collect();
            return format!("\"$HOME{esc}\"");
        }
    }
    sh_quote(&full)
}

/// Whether `text` holds the block.
pub fn has_block(text: &str) -> bool {
    text.lines().any(|l| l == BEGIN)
}

/// `text` (a hook, or `None` for a new one) with `block` in it: replacing an earlier block,
/// else right after the shebang, else at the top under a new shebang.
pub fn with_block(text: Option<&str>, block: &str) -> String {
    let Some(text) = text else {
        return format!("#!/bin/sh\n{block}");
    };
    if has_block(text) {
        let rest = without_block_text(text);
        return with_block(Some(&rest), block);
    }
    match text.split_once('\n') {
        Some((first, rest)) if first.starts_with("#!") => format!("{first}\n{block}{rest}"),
        None if text.starts_with("#!") => format!("{text}\n{block}"),
        _ => format!("#!/bin/sh\n{block}{text}"),
    }
}

/// `text` without the block (every copy of it).
fn without_block_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    for line in text.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\n', '\r']);
        if !inside && bare == BEGIN {
            inside = true;
            continue;
        }
        if inside {
            if bare == END {
                inside = false;
            }
            continue;
        }
        out.push_str(line);
    }
    out
}

/// `text` without the block; `None` when nothing but a shebang and blank lines is left, so
/// the file can go.
pub fn without_block(text: &str) -> Option<String> {
    let rest = without_block_text(text);
    let mut lines = rest.lines();
    let empty = lines
        .next()
        .is_none_or(|f| f.trim().is_empty() || f.starts_with("#!"))
        && lines.all(|l| l.trim().is_empty());
    (!empty).then_some(rest)
}

/// What manages a repository's hooks instead of plain files in `.git/hooks`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Manager {
    Husky,
    Lefthook,
    PreCommit,
    /// `core.hooksPath` names another folder.
    HooksPath(String),
}

impl Manager {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Husky => "husky",
            Self::Lefthook => "lefthook",
            Self::PreCommit => "pre-commit",
            Self::HooksPath(_) => "hooks_path",
        }
    }

    /// What to add to the manager's configuration for `event`, calling `launcher` (as
    /// [`portable_launcher`] writes it).
    pub fn snippet(&self, launcher: &str, event: &str) -> String {
        let line = call_line(launcher, event);
        match self {
            Self::Husky => format!("# .husky/{event}\n{line}\n"),
            Self::Lefthook => format!(
                "# lefthook.yml\n{event}:\n  commands:\n    veltrix:\n      run: {}\n",
                yaml_single(&line)
            ),
            Self::PreCommit => format!(
                "# .pre-commit-config.yaml (and `pre-commit install --hook-type {event}`)\n\
                 repos:\n  - repo: local\n    hooks:\n      - id: veltrix-{event}\n        \
                 name: VELTRIX trigger\n        language: system\n        entry: sh -c {}\n        \
                 stages: [{event}]\n        always_run: true\n        pass_filenames: false\n",
                yaml_single(&line)
            ),
            Self::HooksPath(dir) => format!("# {dir}/{event}\n{line}\n"),
        }
    }
}

fn yaml_single(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// The manager written into an existing hook's text, if any.
pub fn manager_of_hook(text: &str) -> Option<Manager> {
    if text.contains("File generated by pre-commit") {
        Some(Manager::PreCommit)
    } else if text.contains("lefthook") {
        Some(Manager::Lefthook)
    } else if text.contains("husky") {
        Some(Manager::Husky)
    } else {
        None
    }
}

/// Where a repository's hooks are, and what manages them.
#[derive(Debug, Clone)]
pub struct Layout {
    /// `<git common dir>/hooks`.
    pub dir: PathBuf,
    /// A manager for the whole repository (`core.hooksPath`, a lefthook configuration).
    pub manager: Option<Manager>,
}

const LEFTHOOK_FILES: &[&str] = &[
    "lefthook.yml",
    "lefthook.yaml",
    ".lefthook.yml",
    ".lefthook.yaml",
];

async fn config_value(cli: &GitCli, repo: &Repo, scope: &'static str) -> Option<String> {
    let out = cli
        .command(repo, "config")
        .flag(scope)
        .flag("--get")
        .flag("core.hooksPath")
        .run(&CancelToken::new())
        .await
        .ok()?;
    let v = String::from_utf8_lossy(&out).trim().to_owned();
    (!v.is_empty()).then_some(v)
}

/// The hooks folder and manager of the repository at `top`. `core.hooksPath` is read from
/// the repository's and the user's own configuration (the engine's Git commands override it).
/// `global: false` skips the user's configuration (tests).
pub async fn layout(
    cli: &GitCli,
    repo: &Repo,
    top: &Path,
    global: bool,
) -> Result<Layout, super::cli::GitError> {
    let out = cli
        .command(repo, "rev-parse")
        .flag("--git-common-dir")
        .run(&CancelToken::new())
        .await?;
    let common = PathBuf::from(String::from_utf8_lossy(&out).trim());
    let common = if common.is_absolute() {
        common
    } else {
        top.join(common)
    };
    let hooks_path = match config_value(cli, repo, "--local").await {
        Some(v) => Some(v),
        None if global => config_value(cli, repo, "--global").await,
        None => None,
    };
    let manager = if let Some(p) = hooks_path {
        Some(if p.contains("husky") {
            Manager::Husky
        } else {
            Manager::HooksPath(p)
        })
    } else if LEFTHOOK_FILES.iter().any(|f| top.join(f).is_file()) {
        Some(Manager::Lefthook)
    } else {
        None
    };
    Ok(Layout {
        dir: common.join("hooks"),
        manager,
    })
}

#[cfg(unix)]
fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn executable(_: &Path) -> bool {
    true
}

/// One event's hook: `{event, state, manager?, snippet?, other_content}`. `state` is
/// `installed`, `not_installed`, `managed` (use the snippet) or `disabled` (a hook that
/// isn't executable).
pub fn event_status(layout: &Layout, launcher: &Path, home: Option<&Path>, event: &str) -> Value {
    let file = layout.dir.join(event);
    let text = std::fs::read_to_string(&file).ok();
    let ours = text.as_deref().is_some_and(has_block);
    let other = text.as_deref().is_some_and(|t| without_block(t).is_some());
    let manager = layout
        .manager
        .clone()
        .or_else(|| text.as_deref().and_then(manager_of_hook));
    let snippet = |m: &Manager| m.snippet(&portable_launcher(launcher, home), event);
    let (state, manager) = match (&manager, ours) {
        (_, true) => ("installed", None),
        (Some(m), false) => ("managed", Some(m.clone())),
        (None, false) if text.is_some() && !executable(&file) => ("disabled", None),
        (None, false) => ("not_installed", None),
    };
    json!({
        "event": event,
        "state": state,
        "manager": manager.as_ref().map(Manager::name),
        "hooks_path": match &manager { Some(Manager::HooksPath(p)) => Some(p.clone()), _ => None },
        "snippet": manager.as_ref().map(snippet),
        "other_content": other,
    })
}

/// Installs the block for `event`. Returns the event's status afterwards, or the reason it
/// wasn't written (`managed`, `disabled`).
pub fn install(
    layout: &Layout,
    launcher: &Path,
    home: Option<&Path>,
    event: &str,
) -> std::io::Result<Value> {
    let before = event_status(layout, launcher, home, event);
    if let Some("managed" | "disabled") = before["state"].as_str() {
        return Ok(before);
    }
    let file = layout.dir.join(event);
    std::fs::create_dir_all(&layout.dir)?;
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let new = with_block(text.as_deref(), &block(launcher, event));
    write_hook(&file, &new, text.is_none())?;
    Ok(event_status(layout, launcher, home, event))
}

/// Removes the block for `event` (and the file when nothing else is in it).
pub fn remove(
    layout: &Layout,
    launcher: &Path,
    home: Option<&Path>,
    event: &str,
) -> std::io::Result<Value> {
    let file = layout.dir.join(event);
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(event_status(layout, launcher, home, event));
        }
        Err(e) => return Err(e),
    };
    if has_block(&text) {
        match without_block(&text) {
            Some(rest) => write_hook(&file, &rest, false)?,
            None => std::fs::remove_file(&file)?,
        }
    }
    Ok(event_status(layout, launcher, home, event))
}

/// Writes `text` to the hook `file` through a temporary file in its folder. A new hook is made
/// executable; an existing one keeps its permissions.
fn write_hook(file: &Path, text: &str, new: bool) -> std::io::Result<()> {
    let dir = file.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(
        ".{}.veltrix-tmp",
        file.file_name().and_then(|n| n.to_str()).unwrap_or("hook")
    ));
    std::fs::write(&tmp, text)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if new {
            0o755
        } else {
            std::fs::metadata(file).map_or(0o755, |m| m.permissions().mode() & 0o7777)
        };
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = new;
    std::fs::rename(&tmp, file)
}

#[cfg(test)]
mod tests;
