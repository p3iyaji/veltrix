//! The hardened Git CLI wrapper (Engine Spec §10.1, SR-03 / T-GIT-1; E07-02).
//!
//! Every Git command the engine runs goes through [`GitCli`]. It:
//! - **Hardens the configuration.** `-c` overrides switch off what a repository's own
//!   configuration could make Git run: `core.fsmonitor=false`, `core.pager=cat`,
//!   `core.editor=false`, `sequence.editor=false`, `core.askPass=`, `protocol.ext.allow=never`,
//!   `protocol.file.allow=user`, plus `core.quotepath=off` and `color.ui=never` for parsing.
//!   Hooks are off (`core.hooksPath` is an empty directory) except for user-initiated commits
//!   and pushes ([`GitCli::user_command`]). Diff-producing commands get `--no-ext-diff`
//!   (`-c diff.external=` makes Git fail instead).
//! - **Controls the environment.** Inherited `GIT_*` variables are removed: they could point
//!   Git at another repository, config or program. Then `LC_ALL=C`, `GIT_TERMINAL_PROMPT=0`
//!   and `GIT_LITERAL_PATHSPECS=1` are set. `GIT_PROXY_COMMAND` and `GIT_ASKPASS` are set
//!   empty: Git takes the first `core.gitProxy` it finds and prefers these variables to
//!   `core.askPass`, so only an empty variable stops a repository's value. Read-only commands
//!   also get `GIT_OPTIONAL_LOCKS=0`, so a status read never takes `index.lock`.
//!   `GIT_CEILING_DIRECTORIES` stops Git from looking above the repository for one.
//! - **Keeps user values out of option positions.** Options are `&'static str`, so only
//!   engine code can write them. Revisions go after `--end-of-options`, paths after `--`, and
//!   both are validated first ([`RefName`], [`Rev`], [`RepoPath`]).
//! - **Parses machine-readable output only** (`--porcelain=v2 -z`, `%x00`-separated formats).
//!
//! Repository-configured commands this wrapper leaves alone are the subject of trust-on-add
//! (E07-04): filters, textconv, merge drivers, `gpg.program`, `core.sshCommand`,
//! `credential.helper`, `remote.*.uploadpack` / `receivepack`, `alias.*`. Every command runs
//! in a [`Repo`] that carries the trust decision ([`super::trust`]). Under [`Trust::Reduced`]
//! those are switched off too:
//! - the scanned filter drivers get empty `clean`, `smudge` and `process` and
//!   `required=false`; `credential.helper` is reset; `core.sshCommand` becomes `ssh` when the
//!   repository sets it; `log.showSignature=false` keeps `gpg.program` from running. These go
//!   through `GIT_CONFIG_COUNT` / `GIT_CONFIG_KEY_<n>` / `GIT_CONFIG_VALUE_<n>`, not `-c`,
//!   because a driver name can contain `=`;
//! - diff-producing commands get `--no-textconv`;
//! - fetches get `--upload-pack=git-upload-pack` and pushes `--receive-pack=git-receive-pack`:
//!   Git keeps the *first* `remote.*.uploadpack` it reads, so `-c` can't replace a repository's;
//! - [`GitCli::user_command`] (commits, merges, pushes, which run hooks, merge drivers and
//!   `gpg.program`) is refused with `GIT_REPO_UNTRUSTED`.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;

use serde_json::json;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

use crate::cancel::{self, CHILD_GRACE, CancelToken, Cancelled, ChildOutcome};
use crate::ipc::jsonrpc::RpcError;

/// The `-c` overrides on every invocation.
pub const OVERRIDES: &[&str] = &[
    "core.quotepath=off",
    "color.ui=never",
    "core.fsmonitor=false",
    "core.pager=cat",
    "core.editor=false",
    "sequence.editor=false",
    "core.askPass=",
    "protocol.ext.allow=never",
    "protocol.file.allow=user",
];

/// Subcommands that can produce diffs, and so get `--no-ext-diff`.
const DIFFS: &[&str] = &["diff", "log", "show"];
/// Subcommands that run the remote's `git-upload-pack`.
const FETCHES: &[&str] = &["fetch", "pull", "ls-remote"];

/// Most standard output kept from one command.
const STDOUT_LIMIT: usize = 64 * 1024 * 1024;
/// Most standard error kept, for the error message.
const STDERR_LIMIT: usize = 16 * 1024;

/// Why a Git command didn't give a result.
#[derive(Debug)]
pub enum GitError {
    /// A branch or tag name isn't valid (`GIT_INVALID_REF`).
    InvalidRef(String),
    /// A path isn't a relative path inside the repository (`GIT_INVALID_PATH`).
    InvalidPath(String),
    /// Git couldn't start, failed, or printed something unexpected (`GIT_FAILED`).
    Failed(String),
    /// The folder isn't the top folder of a Git working tree (`GIT_NOT_A_REPOSITORY`).
    NotARepository(String),
    /// The command needs the repository's configuration to be trusted (`GIT_REPO_UNTRUSTED`).
    Untrusted(String),
    /// The work was cancelled while Git ran.
    Cancelled(Cancelled),
}

impl GitError {
    /// The catalogue code.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidRef(_) => "GIT_INVALID_REF",
            Self::InvalidPath(_) => "GIT_INVALID_PATH",
            Self::Failed(_) => "GIT_FAILED",
            Self::NotARepository(_) => "GIT_NOT_A_REPOSITORY",
            Self::Untrusted(_) => "GIT_REPO_UNTRUSTED",
            Self::Cancelled(_) => "JOB_CANCELLED",
        }
    }
}

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRef(m)
            | Self::InvalidPath(m)
            | Self::Failed(m)
            | Self::NotARepository(m)
            | Self::Untrusted(m) => f.write_str(m),
            Self::Cancelled(c) => c.fmt(f),
        }
    }
}

impl std::error::Error for GitError {}

impl From<GitError> for RpcError {
    fn from(e: GitError) -> Self {
        match e {
            GitError::Cancelled(c) => c.into(),
            e => RpcError::veltrix(e.code(), e.to_string(), json!({})),
        }
    }
}

/// A branch or tag name, checked by the rules of `git check-ref-format --allow-onelevel`, and
/// never starting with `-`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefName(String);

impl RefName {
    pub fn new(name: &str) -> Result<Self, GitError> {
        let bad = |why: &str| {
            Err(GitError::InvalidRef(format!(
                "{name:?} isn't a valid ref name: {why}"
            )))
        };
        if name.is_empty() {
            return bad("it's empty");
        }
        if name.starts_with('-') {
            return bad("it starts with '-'");
        }
        if name == "@" {
            return bad("it's '@'");
        }
        if name.starts_with('/') || name.ends_with('/') || name.contains("//") {
            return bad("empty path component");
        }
        if name.ends_with('.') {
            return bad("it ends with '.'");
        }
        if name.contains("..") {
            return bad("it contains '..'");
        }
        if name.contains("@{") {
            return bad("it contains '@{'");
        }
        if let Some(c) = name
            .chars()
            .find(|&c| c.is_ascii_control() || " ~^:?*[\\".contains(c))
        {
            return bad(&format!("it contains {c:?}"));
        }
        for part in name.split('/') {
            if part.starts_with('.') {
                return bad("a component starts with '.'");
            }
            if part.ends_with(".lock") {
                return bad("a component ends with '.lock'");
            }
        }
        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A commit ID: 40 (SHA-1) or 64 (SHA-256) lowercase hex digits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Oid(String);

impl Oid {
    pub fn new(hex: &str) -> Result<Self, GitError> {
        if matches!(hex.len(), 40 | 64)
            && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            Ok(Self(hex.to_owned()))
        } else {
            Err(GitError::InvalidRef(format!("{hex:?} isn't a commit ID")))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A revision a user can name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rev {
    Head,
    Ref(RefName),
    Commit(Oid),
}

impl Rev {
    fn text(&self) -> &str {
        match self {
            Self::Head => "HEAD",
            Self::Ref(r) => r.as_str(),
            Self::Commit(o) => o.as_str(),
        }
    }
}

/// A file in a commit's tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeEntry {
    /// From the repository root, `/` between names.
    pub path: String,
    /// A symbolic link (mode 120000): its content is the target.
    pub symlink: bool,
    /// The blob's object ID.
    pub oid: String,
}

/// A path relative to the repository root, never leaving it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoPath(String);

impl RepoPath {
    pub fn new(path: &str) -> Result<Self, GitError> {
        let bad = |why: &str| {
            Err(GitError::InvalidPath(format!(
                "{path:?} isn't a repository path: {why}"
            )))
        };
        if path.is_empty() {
            return bad("it's empty");
        }
        if path.contains('\0') {
            return bad("it contains NUL");
        }
        // Both separators count, whatever the OS: the same path must be refused everywhere.
        for part in path.split(['/', '\\']) {
            if part == ".." {
                return bad("it leaves the repository");
            }
        }
        let p = Path::new(path);
        if p.is_absolute()
            || path.starts_with(['/', '\\'])
            || p.components().any(|c| matches!(c, Component::Prefix(_)))
            || path.as_bytes().get(1) == Some(&b':')
        {
            return bad("it's absolute");
        }
        Ok(Self(path.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// How far a repository's own configuration is trusted (E07-04).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trust {
    /// No executable keys, or the user trusted the ones there are.
    Full,
    /// Executable keys the user hasn't trusted: reads only, with them switched off.
    Reduced {
        /// Filter drivers the configuration defines (`filter.<name>.*`).
        filters: Vec<String>,
        /// Whether it sets `core.sshCommand`.
        ssh_command: bool,
    },
}

/// A repository's top folder and how far its configuration is trusted. In the engine, only
/// [`super::trust::open`] decides the trust; tests build their own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repo {
    path: PathBuf,
    trust: Trust,
}

impl Repo {
    pub fn new(path: impl Into<PathBuf>, trust: Trust) -> Self {
        Self {
            path: path.into(),
            trust,
        }
    }

    /// The top folder.
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn trust(&self) -> &Trust {
        &self.trust
    }
}

/// A remote's name as `pipeline.json` allows it (Config Spec §5.5): letters, digits, `.`, `_`
/// and `-`, not starting with `-`.
fn remote_name(remote: &str) -> Result<String, GitError> {
    let ok = !remote.is_empty()
        && remote.len() <= 100
        && !remote.starts_with('-')
        && remote
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c));
    if ok {
        Ok(remote.to_owned())
    } else {
        Err(GitError::InvalidRef(format!(
            "{remote:?} isn't a remote's name"
        )))
    }
}

/// Runs Git for the engine. Cheap to clone.
#[derive(Debug, Clone)]
pub struct GitCli {
    git: PathBuf,
    no_hooks: PathBuf,
}

impl GitCli {
    /// `git` is the executable detection found (E07-01). `no_hooks` becomes an empty directory
    /// (anything in it is removed), used as `core.hooksPath` when hooks are off.
    pub fn new(git: PathBuf, no_hooks: PathBuf) -> std::io::Result<Self> {
        match std::fs::remove_dir_all(&no_hooks) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        std::fs::create_dir_all(&no_hooks)?;
        Ok(Self { git, no_hooks })
    }

    /// An engine-internal command in `repo`: hooks off.
    pub fn command(&self, repo: &Repo, subcommand: &'static str) -> GitCommand {
        GitCommand::new(self, repo, subcommand, false)
    }

    /// A user-initiated commit or push in `repo`: the repository's hooks run, as users expect.
    /// Refused (`GIT_REPO_UNTRUSTED`) unless the repository is trusted.
    pub fn user_command(
        &self,
        repo: &Repo,
        subcommand: &'static str,
    ) -> Result<GitCommand, GitError> {
        if repo.trust != Trust::Full {
            return Err(GitError::Untrusted(format!(
                "git {subcommand} would run commands from this repository's Git configuration, \
                 which isn't trusted"
            )));
        }
        Ok(GitCommand::new(self, repo, subcommand, true))
    }

    /// `git status --porcelain=v2 -z --branch --untracked-files=all`.
    pub async fn status(&self, repo: &Repo, token: &CancelToken) -> Result<Status, GitError> {
        let out = self
            .command(repo, "status")
            .flag("--porcelain=v2")
            .flag("-z")
            .flag("--branch")
            .flag("--untracked-files=all")
            .run(token)
            .await?;
        parse_status(&out)
    }

    /// Up to `max` commits from `rev`, newest first, optionally only those touching `path`.
    pub async fn log(
        &self,
        repo: &Repo,
        rev: &Rev,
        path: Option<&RepoPath>,
        max: u32,
        token: &CancelToken,
    ) -> Result<Vec<Commit>, GitError> {
        let mut cmd = self
            .command(repo, "log")
            .flag("-z")
            .flag(LOG_FORMAT)
            .count("--max-count", max)
            .revs(std::slice::from_ref(rev));
        if let Some(p) = path {
            cmd = cmd.paths(std::slice::from_ref(p));
        }
        parse_log(&cmd.run(token).await?)
    }

    /// Whether `commit`'s message has the `Veltrix-Generated: true` trailer (Config Spec §8.4):
    /// a commit VELTRIX made, which never triggers runs (Engine Spec §13, E23-05).
    pub async fn generated(
        &self,
        repo: &Repo,
        commit: &Oid,
        token: &CancelToken,
    ) -> Result<bool, GitError> {
        let out = self
            .command(repo, "log")
            .count("--max-count", 1)
            .flag("--format=%(trailers:key=Veltrix-Generated,valueonly)")
            .revs(&[Rev::Commit(commit.clone())])
            .run(token)
            .await?;
        Ok(String::from_utf8_lossy(&out)
            .lines()
            .any(|l| l.trim().eq_ignore_ascii_case("true")))
    }

    /// The branches of `remote` and their commits (`git ls-remote --heads`), as `(name without
    /// refs/heads/, commit)`. `remote` is a remote's name, never a URL or an option.
    pub async fn ls_remote_heads(
        &self,
        repo: &Repo,
        remote: &str,
        token: &CancelToken,
    ) -> Result<Vec<(String, String)>, GitError> {
        let remote = remote_name(remote)?;
        let mut cmd = self.command(repo, "ls-remote").flag("--heads");
        cmd.mark_end_of_options();
        cmd.args.push(remote.into());
        let out = cmd.run(token).await?;
        let mut heads = Vec::new();
        for line in String::from_utf8_lossy(&out).lines() {
            let Some((sha, name)) = line.split_once('\t') else {
                continue;
            };
            if let Some(b) = name.strip_prefix("refs/heads/")
                && Oid::new(sha).is_ok()
            {
                heads.push((b.to_owned(), sha.to_owned()));
            }
        }
        Ok(heads)
    }

    /// Fetches only `branch` of `remote` into its remote-tracking ref
    /// (`refs/remotes/<remote>/<branch>`), without tags or submodules. Local branches and the
    /// working tree aren't touched.
    pub async fn fetch_branch(
        &self,
        repo: &Repo,
        remote: &str,
        branch: &RefName,
        token: &CancelToken,
    ) -> Result<(), GitError> {
        let remote = remote_name(remote)?;
        let mut cmd = self
            .command(repo, "fetch")
            .flag("--no-tags")
            .flag("--no-recurse-submodules")
            .flag("--quiet")
            .writes();
        cmd.mark_end_of_options();
        cmd.args.push(remote.clone().into());
        cmd.args.push(
            format!(
                "+refs/heads/{b}:refs/remotes/{remote}/{b}",
                b = branch.as_str()
            )
            .into(),
        );
        cmd.run(token).await.map(drop)
    }

    /// Local and remote-tracking branches.
    pub async fn branches(
        &self,
        repo: &Repo,
        token: &CancelToken,
    ) -> Result<Vec<Branch>, GitError> {
        let out = self
            .command(repo, "for-each-ref")
            .flag("--format=%(refname)%00%(objectname)%00%(upstream)%00%(HEAD)")
            .flag("refs/heads")
            .flag("refs/remotes")
            .run(token)
            .await?;
        parse_branches(&out)
    }

    /// The commit `rev` names.
    /// Every file of `commit`'s tree (`git ls-tree -r -z --full-tree <commit>`), at most
    /// `limit` of them; `Ok(None)` when there are more.
    pub async fn tree(
        &self,
        repo: &Repo,
        commit: &Oid,
        limit: usize,
        token: &CancelToken,
    ) -> Result<Option<Vec<TreeEntry>>, GitError> {
        let mut cmd = self
            .command(repo, "ls-tree")
            .flag("-r")
            .flag("-z")
            .flag("--full-tree");
        cmd.mark_end_of_options();
        cmd.args.push(commit.as_str().into());
        let out = cmd.run(token).await?;
        let mut entries = Vec::new();
        for record in out.split(|b| *b == 0).filter(|r| !r.is_empty()) {
            if entries.len() >= limit {
                return Ok(None);
            }
            let Some(tab) = record.iter().position(|b| *b == b'\t') else {
                return Err(GitError::Failed(
                    "ls-tree printed an unexpected line".into(),
                ));
            };
            let meta = String::from_utf8_lossy(&record[..tab]);
            let mut parts = meta.split(' ');
            let (Some(mode), Some(kind), Some(oid)) = (parts.next(), parts.next(), parts.next())
            else {
                return Err(GitError::Failed(
                    "ls-tree printed an unexpected line".into(),
                ));
            };
            if kind != "blob" {
                continue;
            }
            entries.push(TreeEntry {
                path: String::from_utf8_lossy(&record[tab + 1..]).into_owned(),
                symlink: mode == "120000",
                oid: oid.to_owned(),
            });
        }
        Ok(Some(entries))
    }

    /// The files that differ between commits `from` and `to` (`git diff --name-only -z`),
    /// from the repository root.
    pub async fn changed_paths(
        &self,
        repo: &Repo,
        from: &Oid,
        to: &Oid,
        token: &CancelToken,
    ) -> Result<Vec<String>, GitError> {
        let mut cmd = self
            .command(repo, "diff")
            .flag("--name-only")
            .flag("-z")
            .flag("--no-renames");
        cmd.mark_end_of_options();
        cmd.args.push(from.as_str().into());
        cmd.args.push(to.as_str().into());
        let out = cmd.run(token).await?;
        Ok(out
            .split(|b| *b == 0)
            .filter(|p| !p.is_empty())
            .map(|p| String::from_utf8_lossy(p).into_owned())
            .collect())
    }

    /// The file at `path` in `commit` (`git cat-file blob <commit>:<path>`); `None` when the
    /// commit has no such file (or it can't be read).
    pub async fn file_at(
        &self,
        repo: &Repo,
        commit: &Oid,
        path: &RepoPath,
        token: &CancelToken,
    ) -> Option<Vec<u8>> {
        let mut cmd = self.command(repo, "cat-file").flag("blob");
        cmd.mark_end_of_options();
        cmd.args
            .push(format!("{}:{}", commit.as_str(), path.as_str()).into());
        cmd.run(token).await.ok()
    }

    pub async fn resolve(
        &self,
        repo: &Repo,
        rev: &Rev,
        token: &CancelToken,
    ) -> Result<Oid, GitError> {
        let out = self
            .command(repo, "rev-parse")
            .flag("--verify")
            .flag("--quiet")
            .commit_of(rev)
            .run(token)
            .await?;
        Oid::new(String::from_utf8_lossy(&out).trim())
            .map_err(|_| GitError::Failed("rev-parse printed an unexpected commit ID".into()))
    }
}

/// One Git invocation being built.
#[derive(Debug)]
pub struct GitCommand {
    git: PathBuf,
    repo: PathBuf,
    no_hooks: Option<PathBuf>,
    config: Vec<&'static str>,
    subcommand: &'static str,
    reduced: Option<(Vec<String>, bool)>,
    args: Vec<OsString>,
    end_of_options: bool,
    dashdash: bool,
    read_only: bool,
}

impl GitCommand {
    fn new(cli: &GitCli, repo: &Repo, subcommand: &'static str, hooks: bool) -> Self {
        let mut args = Vec::new();
        if DIFFS.contains(&subcommand) {
            args.push("--no-ext-diff".into());
        }
        let reduced = match &repo.trust {
            Trust::Full => None,
            Trust::Reduced {
                filters,
                ssh_command,
            } => {
                if DIFFS.contains(&subcommand) {
                    args.push("--no-textconv".into());
                }
                if FETCHES.contains(&subcommand) {
                    args.push("--upload-pack=git-upload-pack".into());
                }
                if subcommand == "push" {
                    args.push("--receive-pack=git-receive-pack".into());
                }
                Some((filters.clone(), *ssh_command))
            }
        };
        Self {
            git: cli.git.clone(),
            repo: repo.path.clone(),
            no_hooks: (!hooks).then(|| cli.no_hooks.clone()),
            subcommand,
            reduced,
            config: Vec::new(),
            args,
            end_of_options: false,
            dashdash: false,
            read_only: true,
        }
    }

    /// An extra `-c <key>=<value>` for this command, written by engine code.
    pub fn config(mut self, setting: &'static str) -> Self {
        self.config.push(setting);
        self
    }

    /// An option or fixed word written by engine code. User values never go here.
    pub fn flag(mut self, flag: &'static str) -> Self {
        assert!(
            !self.end_of_options && !self.dashdash,
            "options come before revisions and paths"
        );
        self.args.push(flag.into());
        self
    }

    /// `<option>=<n>`.
    pub fn count(mut self, option: &'static str, n: u32) -> Self {
        assert!(!self.end_of_options && !self.dashdash);
        self.args.push(format!("{option}={n}").into());
        self
    }

    /// Revisions, after `--end-of-options`.
    pub fn revs(mut self, revs: &[Rev]) -> Self {
        assert!(!self.dashdash, "revisions come before paths");
        self.mark_end_of_options();
        self.args
            .extend(revs.iter().map(|r| OsString::from(r.text())));
        self
    }

    /// `<option><value>` as a single argument, before `--end-of-options`: `option` is written by
    /// engine code and ends in `=` (`--message=`), so Git reads a user's `value` only as that
    /// option's value, whatever it starts with. NUL can't be passed and is refused.
    pub fn option_value(mut self, option: &'static str, value: &str) -> Result<Self, GitError> {
        assert!(
            option.starts_with("--") && option.ends_with('='),
            "an option with a value is written --name="
        );
        assert!(
            !self.end_of_options && !self.dashdash,
            "options come before revisions and paths"
        );
        if value.contains('\0') {
            return Err(GitError::Failed(format!("{option} can't contain NUL")));
        }
        self.args.push(format!("{option}{value}").into());
        Ok(self)
    }

    /// A path the engine chose (under its data directory, never from a user), after
    /// `--end-of-options`.
    pub fn engine_path(mut self, path: &Path) -> Self {
        assert!(!self.dashdash, "operands come before paths");
        assert!(path.is_absolute(), "engine paths are absolute");
        self.mark_end_of_options();
        self.args.push(path.as_os_str().to_owned());
        self
    }

    /// `<rev>^{commit}`, after `--end-of-options`.
    fn commit_of(mut self, rev: &Rev) -> Self {
        self.mark_end_of_options();
        self.args.push(format!("{}^{{commit}}", rev.text()).into());
        self
    }

    fn mark_end_of_options(&mut self) {
        if !self.end_of_options {
            self.args.push("--end-of-options".into());
            self.end_of_options = true;
        }
    }

    /// Paths, after `--`.
    pub fn paths(mut self, paths: &[RepoPath]) -> Self {
        if !self.dashdash {
            self.args.push("--".into());
            self.dashdash = true;
        }
        self.args
            .extend(paths.iter().map(|p| OsString::from(p.as_str())));
        self
    }

    /// The command changes the repository, so Git may take its optional locks.
    pub fn writes(mut self) -> Self {
        self.read_only = false;
        self
    }

    /// The arguments after `git`.
    pub fn argv(&self) -> Vec<OsString> {
        let mut argv: Vec<OsString> = Vec::new();
        for o in OVERRIDES {
            argv.push("-c".into());
            argv.push(o.into());
        }
        for c in &self.config {
            argv.push("-c".into());
            argv.push(c.into());
        }
        if let Some(dir) = &self.no_hooks {
            let mut v = OsString::from("core.hooksPath=");
            v.push(dir);
            argv.push("-c".into());
            argv.push(v);
        }
        argv.push(self.subcommand.into());
        argv.extend(self.args.iter().cloned());
        argv
    }

    /// The environment changes: `(name, Some(value))` sets, `(name, None)` removes. `inherited`
    /// is the engine's environment.
    pub fn env_changes(
        &self,
        inherited: impl Iterator<Item = OsString>,
    ) -> Vec<(OsString, Option<OsString>)> {
        let mut changes: Vec<(OsString, Option<OsString>)> = inherited
            .filter(|k| k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"))
            .map(|k| (k, None))
            .collect();
        let mut set = |k: &str, v: &OsStr| changes.push((k.into(), Some(v.to_owned())));
        set("LC_ALL", OsStr::new("C"));
        set("GIT_TERMINAL_PROMPT", OsStr::new("0"));
        set("GIT_LITERAL_PATHSPECS", OsStr::new("1"));
        set("GIT_PROXY_COMMAND", OsStr::new(""));
        set("GIT_ASKPASS", OsStr::new(""));
        if self.read_only {
            set("GIT_OPTIONAL_LOCKS", OsStr::new("0"));
        }
        if let Some(parent) = self.repo.parent().filter(|p| !p.as_os_str().is_empty()) {
            set("GIT_CEILING_DIRECTORIES", parent.as_os_str());
        }
        let config = self.reduced_config();
        if !config.is_empty() {
            set("GIT_CONFIG_COUNT", OsStr::new(&config.len().to_string()));
            for (i, (k, v)) in config.iter().enumerate() {
                set(&format!("GIT_CONFIG_KEY_{i}"), OsStr::new(k));
                set(&format!("GIT_CONFIG_VALUE_{i}"), OsStr::new(v));
            }
        }
        changes
    }

    /// The configuration that switches off an untrusted repository's commands.
    fn reduced_config(&self) -> Vec<(String, String)> {
        let Some((filters, ssh_command)) = &self.reduced else {
            return Vec::new();
        };
        let mut config = vec![
            ("credential.helper".to_owned(), String::new()),
            ("log.showSignature".to_owned(), "false".to_owned()),
        ];
        if *ssh_command {
            config.push(("core.sshCommand".into(), "ssh".into()));
        }
        for name in filters {
            for (key, value) in [
                ("clean", ""),
                ("smudge", ""),
                ("process", ""),
                ("required", "false"),
            ] {
                config.push((format!("filter.{name}.{key}"), value.to_owned()));
            }
        }
        config
    }

    fn build(&self) -> Command {
        let mut cmd = Command::new(&self.git);
        cmd.args(self.argv()).current_dir(&self.repo);
        for (k, v) in self.env_changes(std::env::vars_os().map(|(k, _)| k)) {
            match v {
                Some(v) => cmd.env(k, v),
                None => cmd.env_remove(k),
            };
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cancel::own_group(&mut cmd);
        #[cfg(windows)]
        cmd.creation_flags(
            windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP
                | windows_sys::Win32::System::Threading::CREATE_NO_WINDOW,
        );
        cmd
    }

    /// Runs it and returns standard output. A cancel of `token` stops Git and its children.
    pub async fn run(self, token: &CancelToken) -> Result<Vec<u8>, GitError> {
        if let Some(reason) = token.reason() {
            return Err(GitError::Cancelled(Cancelled { reason }));
        }
        let mut child = self
            .build()
            .spawn()
            .map_err(|e| GitError::Failed(format!("git couldn't start: {}", e.kind())))?;
        let stdout = tokio::spawn(read_capped(child.stdout.take(), STDOUT_LIMIT));
        let stderr = tokio::spawn(read_capped(child.stderr.take(), STDERR_LIMIT));
        let outcome = cancel::run_child(&mut child, token, CHILD_GRACE)
            .await
            .map_err(|e| GitError::Failed(format!("waiting for git failed: {}", e.kind())))?;
        let (stdout, stderr) = (
            stdout.await.unwrap_or_default(),
            stderr.await.unwrap_or_default(),
        );
        let status = match outcome {
            ChildOutcome::Cancelled(reason, _) => {
                return Err(GitError::Cancelled(Cancelled { reason }));
            }
            ChildOutcome::Exited(status) => status,
        };
        let (stdout, truncated) = stdout;
        if !status.success() {
            return Err(GitError::Failed(failure_message(
                self.subcommand,
                status,
                &stderr.0,
            )));
        }
        if truncated {
            return Err(GitError::Failed(format!(
                "git {} printed more than {} MiB",
                self.subcommand,
                STDOUT_LIMIT / (1024 * 1024)
            )));
        }
        Ok(stdout)
    }
}

/// Reads all of `pipe`, keeping the first `limit` bytes. True if there was more.
async fn read_capped(pipe: Option<impl AsyncRead + Unpin>, limit: usize) -> (Vec<u8>, bool) {
    let Some(mut pipe) = pipe else {
        return (Vec::new(), false);
    };
    let mut kept = Vec::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut more = false;
    loop {
        match pipe.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let room = limit.saturating_sub(kept.len());
                kept.extend_from_slice(&buf[..n.min(room)]);
                more |= n > room;
            }
        }
    }
    (kept, more)
}

/// `git <sub> failed (<status>): <last line of stderr>`.
fn failure_message(sub: &str, status: std::process::ExitStatus, stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let last = text.lines().map(str::trim).rfind(|l| !l.is_empty());
    match last {
        Some(line) => {
            let line: String = line.chars().take(500).collect();
            format!("git {sub} failed ({status}): {line}")
        }
        None => format!("git {sub} failed ({status})"),
    }
}

// ---- Parsing -------------------------------------------------------------------------------

/// `git status --porcelain=v2 --branch`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Status {
    pub branch: BranchState,
    pub entries: Vec<StatusEntry>,
}

/// The `# branch.*` headers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BranchState {
    /// None before the first commit.
    pub oid: Option<String>,
    /// None when HEAD is detached.
    pub head: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
}

/// One changed, unmerged, untracked or ignored path. `index` and `worktree` are the `XY`
/// letters (`.` for unchanged).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusEntry {
    Changed {
        index: char,
        worktree: char,
        submodule: bool,
        path: String,
    },
    Renamed {
        index: char,
        worktree: char,
        submodule: bool,
        /// `R100`, `C75`: rename or copy, and the similarity.
        score: String,
        path: String,
        from: String,
    },
    Unmerged {
        index: char,
        worktree: char,
        path: String,
    },
    Untracked {
        path: String,
    },
    Ignored {
        path: String,
    },
}

fn unexpected(what: &str) -> GitError {
    GitError::Failed(format!("git printed unexpected {what}"))
}

fn xy(field: &str) -> Result<(char, char), GitError> {
    let mut c = field.chars();
    match (c.next(), c.next(), c.next()) {
        (Some(x), Some(y), None) => Ok((x, y)),
        _ => Err(unexpected("status letters")),
    }
}

/// Paths are shown as text; a name that isn't UTF-8 has its odd bytes replaced.
fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

pub fn parse_status(out: &[u8]) -> Result<Status, GitError> {
    let mut status = Status::default();
    let mut records = out.split(|&b| b == 0).filter(|r| !r.is_empty());
    while let Some(record) = records.next() {
        let line = text(record);
        let (kind, rest) = line
            .split_once(' ')
            .ok_or_else(|| unexpected("status output"))?;
        match kind {
            "#" => {
                let (key, value) = rest.split_once(' ').unwrap_or((rest, ""));
                let b = &mut status.branch;
                match key {
                    "branch.oid" => b.oid = (value != "(initial)").then(|| value.to_owned()),
                    "branch.head" => b.head = (value != "(detached)").then(|| value.to_owned()),
                    "branch.upstream" => b.upstream = Some(value.to_owned()),
                    "branch.ab" => {
                        let (a, z) = value
                            .split_once(' ')
                            .ok_or_else(|| unexpected("ahead/behind"))?;
                        b.ahead = a
                            .trim_start_matches('+')
                            .parse()
                            .map_err(|_| unexpected("ahead count"))?;
                        b.behind = z
                            .trim_start_matches('-')
                            .parse()
                            .map_err(|_| unexpected("behind count"))?;
                    }
                    _ => {}
                }
            }
            "1" => {
                let f: Vec<&str> = rest.splitn(8, ' ').collect();
                let [code, sub, _, _, _, _, _, path] = f[..] else {
                    return Err(unexpected("a changed entry"));
                };
                let (index, worktree) = xy(code)?;
                status.entries.push(StatusEntry::Changed {
                    index,
                    worktree,
                    submodule: sub.starts_with('S'),
                    path: path.to_owned(),
                });
            }
            "2" => {
                let f: Vec<&str> = rest.splitn(9, ' ').collect();
                let [code, sub, _, _, _, _, _, score, path] = f[..] else {
                    return Err(unexpected("a renamed entry"));
                };
                let (index, worktree) = xy(code)?;
                let from = records
                    .next()
                    .ok_or_else(|| unexpected("a rename source"))?;
                status.entries.push(StatusEntry::Renamed {
                    index,
                    worktree,
                    submodule: sub.starts_with('S'),
                    score: score.to_owned(),
                    path: path.to_owned(),
                    from: text(from),
                });
            }
            "u" => {
                let f: Vec<&str> = rest.splitn(10, ' ').collect();
                let [code, _, _, _, _, _, _, _, _, path] = f[..] else {
                    return Err(unexpected("an unmerged entry"));
                };
                let (index, worktree) = xy(code)?;
                status.entries.push(StatusEntry::Unmerged {
                    index,
                    worktree,
                    path: path.to_owned(),
                });
            }
            "?" => status.entries.push(StatusEntry::Untracked {
                path: rest.to_owned(),
            }),
            "!" => status.entries.push(StatusEntry::Ignored {
                path: rest.to_owned(),
            }),
            _ => return Err(unexpected("a status entry")),
        }
    }
    Ok(status)
}

/// `%H %P %an %ae %aI %s`, NUL-separated; `-z` ends each commit with NUL too.
const LOG_FORMAT: &str = "--format=%H%x00%P%x00%an%x00%ae%x00%aI%x00%s";
const LOG_FIELDS: usize = 6;

/// A commit from `git log`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub oid: String,
    pub parents: Vec<String>,
    pub author_name: String,
    pub author_email: String,
    /// Strict ISO 8601.
    pub author_date: String,
    pub subject: String,
}

pub fn parse_log(out: &[u8]) -> Result<Vec<Commit>, GitError> {
    // `-z` ends every commit with NUL, the last one included.
    let out = out.strip_suffix(b"\n").unwrap_or(out);
    let out = out.strip_suffix(b"\0").unwrap_or(out);
    if out.is_empty() {
        return Ok(Vec::new());
    }
    let fields: Vec<String> = out.split(|&b| b == 0).map(text).collect();
    if !fields.len().is_multiple_of(LOG_FIELDS) {
        return Err(unexpected("log output"));
    }
    fields
        .chunks(LOG_FIELDS)
        .map(|f| {
            let oid = f[0].trim_start_matches('\n').to_owned();
            Oid::new(&oid).map_err(|_| unexpected("a commit ID"))?;
            Ok(Commit {
                oid,
                parents: f[1].split_whitespace().map(str::to_owned).collect(),
                author_name: f[2].clone(),
                author_email: f[3].clone(),
                author_date: f[4].clone(),
                subject: f[5].clone(),
            })
        })
        .collect()
}

/// A local or remote-tracking branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    /// Full name: `refs/heads/main`, `refs/remotes/origin/main`.
    pub name: String,
    pub oid: String,
    pub upstream: Option<String>,
    /// Checked out here.
    pub current: bool,
}

pub fn parse_branches(out: &[u8]) -> Result<Vec<Branch>, GitError> {
    text(out)
        .lines()
        .filter(|l| !l.is_empty())
        .map(|line| {
            let f: Vec<&str> = line.split('\0').collect();
            let [name, oid, upstream, head] = f[..] else {
                return Err(unexpected("a branch"));
            };
            Ok(Branch {
                name: name.to_owned(),
                oid: oid.to_owned(),
                upstream: (!upstream.is_empty()).then(|| upstream.to_owned()),
                current: head == "*",
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
