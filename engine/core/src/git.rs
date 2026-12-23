//! Git detection (Engine Spec §10.1, ADR-007; E07-01).
//!
//! The engine needs a system Git, 2.34 or later. At start-up it looks for `git` in `PATH`,
//! then in the standard install locations, and runs `git --version`:
//! - **Windows:** Git for Windows under `Program Files` (64- and 32-bit) and the per-user
//!   install under `%LOCALAPPDATA%\Programs`.
//! - **macOS:** Homebrew (`/opt/homebrew/bin`, `/usr/local/bin`). An app started from the
//!   Finder gets launchd's short `PATH`, without Homebrew.
//!
//! Only absolute `PATH` entries count, so a `git` in the working directory is never run.
//! Without `PATH`, Unix searches `/usr/bin:/bin`, as `execvp` does.
//! On macOS `/usr/bin/git` is a stub that opens the "install the command line developer
//! tools" dialog when no developer tools are installed. The engine never runs it then: it asks
//! `xcode-select -p` for the developer directory first and skips the stub if that has no Git.
//!
//! Candidates are tried in order. The first new enough Git wins. If every Git found is too old,
//! the first one is reported (`GIT_TOO_OLD`). If none runs, `GIT_NOT_INSTALLED`. Either way
//! the result carries OS-specific install guidance for the UI. The result shows in
//! `engine.status` and as a `git` event on the `engine` topic. `runtime.check` (E08-02) and
//! `doctor` (E03-08) will re-run the same detection.

pub mod cli;
pub mod commit;
pub mod hooks;
pub mod trust;
pub mod worktree;

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::RwLock;
use std::time::Duration;

use serde_json::{Value, json};

/// The oldest Git the engine works with (Engine Spec §10.1, decision E11).
pub const MINIMUM: Version = Version {
    major: 2,
    minor: 34,
    patch: 0,
};

/// How long `git --version` may take before that Git counts as not working.
const VERSION_TIMEOUT: Duration = Duration::from_secs(10);

/// A Git release number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl Version {
    /// Reads `git --version` output: `git version 2.39.3 (Apple Git-146)`,
    /// `git version 2.45.1.windows.1`, `git version 2.34.0.rc2`. A missing patch number reads
    /// as 0.
    pub fn parse(output: &str) -> Option<Self> {
        let rest = output.trim().strip_prefix("git version ")?;
        let number = rest.split_whitespace().next()?;
        let mut parts = number.split('.');
        let mut part = |required: bool| -> Option<u32> {
            match parts.next() {
                Some(p) => {
                    let digits: &str =
                        &p[..p.find(|c: char| !c.is_ascii_digit()).unwrap_or(p.len())];
                    digits.parse().ok()
                }
                None if required => None,
                None => Some(0),
            }
        };
        Some(Self {
            major: part(true)?,
            minor: part(true)?,
            patch: part(false).unwrap_or(0),
        })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// A working Git, new enough for the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Git {
    /// The executable the engine runs for every Git command (E07-02).
    pub path: PathBuf,
    pub version: Version,
}

/// What detection found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Detection {
    Ready(Git),
    Unavailable {
        /// `GIT_NOT_INSTALLED` or `GIT_TOO_OLD`.
        code: &'static str,
        /// The version found, for `GIT_TOO_OLD`.
        version: Option<Version>,
        /// For the engine log and `engine.status`. Never holds a path.
        message: String,
    },
}

/// Ways to install or update Git on `os` (`std::env::consts::OS`), most usual first. The UI
/// words them (§10.1: guided mode explains how to install Git).
pub fn guidance(os: &str) -> &'static [&'static str] {
    match os {
        "macos" => &["xcode_command_line_tools", "homebrew"],
        "windows" => &["git_for_windows", "winget"],
        _ => &["package_manager"],
    }
}

/// An environment-variable lookup.
pub type EnvLookup = Box<dyn Fn(&str) -> Option<OsString> + Send + Sync>;

/// Where to look, and how to ask the OS. Tests replace the parts that touch the machine.
pub struct Search {
    /// `PATH` as the engine received it.
    pub path: Option<OsString>,
    /// Environment lookups for the Windows install locations.
    pub env: EnvLookup,
    /// `std::env::consts::OS`.
    pub os: &'static str,
    /// macOS: the active developer directory (`xcode-select -p`), if any.
    pub developer_dir: Box<dyn Fn() -> Option<PathBuf> + Send + Sync>,
}

impl fmt::Debug for Search {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Search")
            .field("path", &self.path)
            .field("os", &self.os)
            .finish_non_exhaustive()
    }
}

impl Search {
    /// The engine's own environment.
    pub fn system() -> Self {
        Self {
            path: std::env::var_os("PATH"),
            env: Box::new(|k| std::env::var_os(k)),
            os: std::env::consts::OS,
            developer_dir: Box::new(xcode_developer_dir),
        }
    }

    /// Executables to try, in order, without duplicates. They may not exist.
    pub fn candidates(&self) -> Vec<PathBuf> {
        let exe = if self.os == "windows" {
            "git.exe"
        } else {
            "git"
        };
        let mut out: Vec<PathBuf> = Vec::new();
        let mut add = |p: PathBuf| {
            if p.is_absolute() && !out.contains(&p) {
                out.push(p);
            }
        };
        // Without PATH, Unix programs search `/usr/bin:/bin` (as `execvp` does).
        let default = OsString::from("/usr/bin:/bin");
        let path = match &self.path {
            Some(p) if !p.is_empty() => Some(p),
            _ if self.os != "windows" => Some(&default),
            _ => None,
        };
        if let Some(path) = path {
            for dir in split_path(path, self.os) {
                add(dir.join(exe));
            }
        }
        match self.os {
            "windows" => {
                for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
                    if let Some(root) = (self.env)(var) {
                        add(PathBuf::from(root).join("Git").join("cmd").join(exe));
                    }
                }
                if let Some(local) = (self.env)("LOCALAPPDATA") {
                    add(PathBuf::from(local)
                        .join("Programs")
                        .join("Git")
                        .join("cmd")
                        .join(exe));
                }
            }
            "macos" => {
                add(PathBuf::from("/opt/homebrew/bin/git"));
                add(PathBuf::from("/usr/local/bin/git"));
            }
            _ => {}
        }
        out
    }

    /// macOS: true for the `/usr/bin/git` stub when no developer tools are installed. Running
    /// it would open Apple's install dialog.
    fn is_bare_stub(&self, candidate: &Path) -> bool {
        if self.os != "macos" || candidate != Path::new("/usr/bin/git") {
            return false;
        }
        match (self.developer_dir)() {
            Some(dir) => !dir.join("usr").join("bin").join("git").is_file(),
            None => true,
        }
    }
}

/// `PATH` entries. Uses the separator of `os`, so tests can describe any OS.
fn split_path(path: &OsStr, os: &str) -> Vec<PathBuf> {
    if os == std::env::consts::OS {
        return std::env::split_paths(path).collect();
    }
    let sep = if os == "windows" { ';' } else { ':' };
    path.to_string_lossy()
        .split(sep)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// `xcode-select -p`: the active developer directory. Prints a path, or fails when none is
/// set; it never opens a dialog.
fn xcode_developer_dir() -> Option<PathBuf> {
    let out = std::process::Command::new("/usr/bin/xcode-select")
        .arg("-p")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let dir = String::from_utf8(out.stdout).ok()?;
    let dir = dir.trim();
    (!dir.is_empty()).then(|| PathBuf::from(dir))
}

/// Runs `<git> --version`.
async fn version_of(git: &Path) -> Result<Version, String> {
    let mut cmd = tokio::process::Command::new(git);
    cmd.arg("--version")
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    let out = match tokio::time::timeout(VERSION_TIMEOUT, cmd.output()).await {
        Err(_) => return Err("`git --version` didn't answer within 10 s".into()),
        Ok(Err(e)) => return Err(format!("`git --version` couldn't start: {}", e.kind())),
        Ok(Ok(out)) => out,
    };
    if !out.status.success() {
        return Err(format!("`git --version` failed ({})", out.status));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Version::parse(&text).ok_or_else(|| "`git --version` printed an unrecognised version".into())
}

/// Finds Git. See the module notes for the order and the rules.
pub async fn detect(search: &Search) -> Detection {
    let mut too_old: Option<Version> = None;
    let mut broken: Option<String> = None;
    for candidate in search.candidates() {
        if !candidate.is_file() || search.is_bare_stub(&candidate) {
            continue;
        }
        match version_of(&candidate).await {
            Ok(version) if version >= MINIMUM => {
                return Detection::Ready(Git {
                    path: candidate,
                    version,
                });
            }
            Ok(version) => {
                too_old.get_or_insert(version);
            }
            Err(e) => {
                broken.get_or_insert(e);
            }
        }
    }
    match (too_old, broken) {
        (Some(version), _) => Detection::Unavailable {
            code: "GIT_TOO_OLD",
            version: Some(version),
            message: format!("Git {version} is older than {MINIMUM}"),
        },
        (None, Some(e)) => Detection::Unavailable {
            code: "GIT_NOT_INSTALLED",
            version: None,
            message: format!("no working Git found: {e}"),
        },
        (None, None) => Detection::Unavailable {
            code: "GIT_NOT_INSTALLED",
            version: None,
            message: "Git wasn't found in PATH or the standard install locations".into(),
        },
    }
}

/// The latest detection, shared with `engine.status` and, later, the Git adapter.
#[derive(Debug, Default)]
pub struct GitState {
    detection: RwLock<Option<Detection>>,
    cli: RwLock<Option<cli::GitCli>>,
}

impl GitState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a detection.
    pub fn set(&self, detection: Detection) {
        *self.detection.write().unwrap_or_else(|e| e.into_inner()) = Some(detection);
    }

    /// Records the wrapper built around the Git detection found (E07-02).
    pub fn set_cli(&self, cli: cli::GitCli) {
        *self.cli.write().unwrap_or_else(|e| e.into_inner()) = Some(cli);
    }

    /// The wrapper, or why there is none: Git is missing or too old (the detection's code), or
    /// detection hasn't finished (`ENGINE_STARTING`).
    pub fn cli(&self) -> Result<cli::GitCli, crate::ipc::jsonrpc::RpcError> {
        if let Some(c) = &*self.cli.read().unwrap_or_else(|e| e.into_inner()) {
            return Ok(c.clone());
        }
        let (code, message) = match &*self.detection.read().unwrap_or_else(|e| e.into_inner()) {
            Some(Detection::Unavailable { code, message, .. }) => (*code, message.clone()),
            Some(Detection::Ready(_)) => (
                "GIT_FAILED",
                "the engine couldn't prepare to run Git".to_owned(),
            ),
            None => (
                "ENGINE_STARTING",
                "Git detection hasn't finished yet".to_owned(),
            ),
        };
        Err(crate::ipc::jsonrpc::RpcError::veltrix(
            code,
            message,
            json!({}),
        ))
    }

    /// The Git to run, once detection found a usable one.
    pub fn git(&self) -> Option<Git> {
        match &*self.detection.read().unwrap_or_else(|e| e.into_inner()) {
            Some(Detection::Ready(git)) => Some(git.clone()),
            _ => None,
        }
    }

    /// `common.json#/$defs/GitStatus`: the `git` field of `engine.status`, and the data of the
    /// `git` event on the `engine` topic.
    pub fn json(&self) -> Value {
        status_json(
            self.detection
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref(),
            std::env::consts::OS,
        )
    }
}

fn status_json(detection: Option<&Detection>, os: &str) -> Value {
    match detection {
        None => json!({ "state": "checking" }),
        Some(Detection::Ready(git)) => json!({
            "state": "ready",
            "version": git.version.to_string(),
        }),
        Some(Detection::Unavailable {
            code,
            version,
            message,
        }) => {
            let mut v = json!({
                "state": "unavailable",
                "code": code,
                "message": message,
                "guidance": guidance(os),
            });
            if let Some(version) = version {
                v["version"] = json!(version.to_string());
            }
            v
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(major: u32, minor: u32, patch: u32) -> Version {
        Version {
            major,
            minor,
            patch,
        }
    }

    #[test]
    fn versions_parse_from_every_platforms_output() {
        for (out, want) in [
            ("git version 2.39.3 (Apple Git-146)\n", Some(v(2, 39, 3))),
            ("git version 2.45.1.windows.1\n", Some(v(2, 45, 1))),
            ("git version 2.34.0.rc2", Some(v(2, 34, 0))),
            ("git version 2.34", Some(v(2, 34, 0))),
            ("git version 2.43.0", Some(v(2, 43, 0))),
            ("git version 3.0.0-beta", Some(v(3, 0, 0))),
            ("  git version 2.30.1  ", Some(v(2, 30, 1))),
            ("git version", None),
            ("git version x.y", None),
            ("git version 2", None),
            ("hub version 2.40.0", None),
            ("", None),
        ] {
            assert_eq!(Version::parse(out), want, "{out:?}");
        }
    }

    #[test]
    fn the_minimum_is_2_34_and_compares_numerically() {
        assert!(v(2, 34, 0) >= MINIMUM);
        assert!(v(2, 100, 0) >= MINIMUM);
        assert!(v(3, 0, 0) >= MINIMUM);
        assert!(v(2, 33, 99) < MINIMUM);
        assert!(v(1, 99, 0) < MINIMUM);
    }

    fn search(os: &'static str, path: &str, env: &[(&'static str, &'static str)]) -> Search {
        let env: Vec<(&'static str, &'static str)> = env.to_vec();
        Search {
            path: Some(path.into()),
            env: Box::new(move |k| {
                env.iter()
                    .find(|(name, _)| *name == k)
                    .map(|(_, v)| OsString::from(v))
            }),
            os,
            developer_dir: Box::new(|| None),
        }
    }

    // Unix paths aren't absolute on Windows (no drive), so these run where they are.
    #[cfg(unix)]
    #[test]
    fn unix_candidates_are_absolute_path_entries_once_each() {
        let s = search(
            "linux",
            "/usr/local/bin::.:bin:/usr/bin:/usr/local/bin",
            &[],
        );
        assert_eq!(
            s.candidates(),
            vec![
                PathBuf::from("/usr/local/bin/git"),
                PathBuf::from("/usr/bin/git")
            ]
        );
    }

    // Unix paths aren't absolute on Windows (no drive), so these run where they are.
    #[cfg(unix)]
    #[test]
    fn without_path_unix_searches_usr_bin_and_bin() {
        let mut s = search("linux", "", &[]);
        let want = ["/usr/bin/git", "/bin/git"].map(PathBuf::from).to_vec();
        assert_eq!(s.candidates(), want);
        s.path = None;
        assert_eq!(s.candidates(), want);
    }

    // Unix paths aren't absolute on Windows (no drive), so these run where they are.
    #[cfg(unix)]
    #[test]
    fn macos_candidates_add_homebrew_after_path() {
        let s = search("macos", "/usr/bin:/bin:/usr/sbin:/sbin", &[]);
        assert_eq!(
            s.candidates(),
            [
                "/usr/bin/git",
                "/bin/git",
                "/usr/sbin/git",
                "/sbin/git",
                "/opt/homebrew/bin/git",
                "/usr/local/bin/git"
            ]
            .map(PathBuf::from)
            .to_vec()
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_candidates_add_git_for_windows_locations() {
        let s = search(
            "windows",
            r"C:\Windows\system32;.;C:\Program Files\Git\cmd",
            &[
                ("ProgramFiles", r"C:\Program Files"),
                ("ProgramW6432", r"C:\Program Files"),
                ("ProgramFiles(x86)", r"C:\Program Files (x86)"),
                ("LOCALAPPDATA", r"C:\Users\a\AppData\Local"),
            ],
        );
        assert_eq!(
            s.candidates(),
            [
                r"C:\Windows\system32\git.exe",
                r"C:\Program Files\Git\cmd\git.exe",
                r"C:\Program Files (x86)\Git\cmd\git.exe",
                r"C:\Users\a\AppData\Local\Programs\Git\cmd\git.exe",
            ]
            .map(PathBuf::from)
            .to_vec()
        );
    }

    #[test]
    fn the_macos_stub_is_skipped_without_developer_tools() {
        let mut s = search("macos", "/usr/bin", &[]);
        assert!(s.is_bare_stub(Path::new("/usr/bin/git")));
        assert!(!s.is_bare_stub(Path::new("/opt/homebrew/bin/git")));
        // A developer directory without Git (tools removed) is still a bare stub.
        let empty = std::env::temp_dir().join("veltrix-no-developer-tools");
        s.developer_dir = Box::new(move || Some(empty.clone()));
        assert!(s.is_bare_stub(Path::new("/usr/bin/git")));
        // Other OSes have no stub.
        let linux = search("linux", "/usr/bin", &[]);
        assert!(!linux.is_bare_stub(Path::new("/usr/bin/git")));
    }

    #[test]
    fn status_json_covers_every_outcome() {
        assert_eq!(status_json(None, "linux"), json!({"state": "checking"}));
        let ready = Detection::Ready(Git {
            path: "/usr/bin/git".into(),
            version: v(2, 43, 0),
        });
        // The path stays out (it can name the user's home directory).
        assert_eq!(
            status_json(Some(&ready), "linux"),
            json!({"state": "ready", "version": "2.43.0"})
        );
        let old = Detection::Unavailable {
            code: "GIT_TOO_OLD",
            version: Some(v(2, 30, 1)),
            message: "Git 2.30.1 is older than 2.34.0".into(),
        };
        assert_eq!(
            status_json(Some(&old), "macos"),
            json!({"state": "unavailable", "code": "GIT_TOO_OLD", "version": "2.30.1",
                   "message": "Git 2.30.1 is older than 2.34.0",
                   "guidance": ["xcode_command_line_tools", "homebrew"]})
        );
        let missing = Detection::Unavailable {
            code: "GIT_NOT_INSTALLED",
            version: None,
            message: "none".into(),
        };
        assert_eq!(
            status_json(Some(&missing), "windows")["guidance"],
            json!(["git_for_windows", "winget"])
        );
        assert_eq!(
            status_json(Some(&missing), "linux")["guidance"],
            json!(["package_manager"])
        );
    }

    #[test]
    fn state_reports_checking_until_set_and_hands_out_the_git() {
        let state = GitState::new();
        assert_eq!(state.json()["state"], "checking");
        assert_eq!(state.git(), None);
        let git = Git {
            path: "/usr/bin/git".into(),
            version: v(2, 43, 0),
        };
        state.set(Detection::Ready(git.clone()));
        assert_eq!(state.git(), Some(git));
    }

    /// The CI machines (and developers') have a Git new enough.
    #[tokio::test]
    async fn the_systems_git_is_found() {
        match detect(&Search::system()).await {
            Detection::Ready(git) => assert!(git.version >= MINIMUM && git.path.is_absolute()),
            other => panic!("expected a usable Git, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn nothing_found_is_not_installed() {
        let dir = std::env::temp_dir().join(format!("veltrix-git-none-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let s = search("linux", dir.to_str().unwrap(), &[]);
        let d = detect(&s).await;
        assert!(
            matches!(
                &d,
                Detection::Unavailable {
                    code: "GIT_NOT_INSTALLED",
                    version: None,
                    ..
                }
            ),
            "{d:?}"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(unix)]
    mod fake {
        use super::*;
        use std::os::unix::fs::PermissionsExt;

        /// A directory holding a `git` script.
        fn fake_git(name: &str, script: &str) -> PathBuf {
            let dir =
                std::env::temp_dir().join(format!("veltrix-git-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let git = dir.join("git");
            std::fs::write(&git, format!("#!/bin/sh\n{script}\n")).unwrap();
            std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
            dir
        }

        fn path_of(dirs: &[&Path]) -> String {
            dirs.iter()
                .map(|d| d.to_str().unwrap())
                .collect::<Vec<_>>()
                .join(":")
        }

        #[tokio::test]
        async fn an_old_git_is_too_old_and_a_newer_one_later_wins() {
            let old = fake_git("old", "echo 'git version 2.30.1'");
            let new = fake_git("new", "echo 'git version 2.44.0'");
            let only_old = search("linux", &path_of(&[&old]), &[]);
            assert_eq!(
                detect(&only_old).await,
                Detection::Unavailable {
                    code: "GIT_TOO_OLD",
                    version: Some(v(2, 30, 1)),
                    message: "Git 2.30.1 is older than 2.34.0".into(),
                }
            );
            let both = search("linux", &path_of(&[&old, &new]), &[]);
            assert_eq!(
                detect(&both).await,
                Detection::Ready(Git {
                    path: new.join("git"),
                    version: v(2, 44, 0)
                })
            );
            std::fs::remove_dir_all(&old).ok();
            std::fs::remove_dir_all(&new).ok();
        }

        #[tokio::test]
        async fn a_broken_git_is_not_installed_and_never_wins_over_a_working_one() {
            let broken = fake_git("broken", "exit 3");
            let garbled = fake_git("garbled", "echo 'not git'");
            let good = fake_git("good", "echo 'git version 2.34.0'");
            let d = detect(&search("linux", &path_of(&[&broken, &garbled]), &[])).await;
            match d {
                Detection::Unavailable {
                    code: "GIT_NOT_INSTALLED",
                    message,
                    ..
                } => assert!(message.contains("failed"), "{message}"),
                other => panic!("{other:?}"),
            }
            let d = detect(&search("linux", &path_of(&[&broken, &good]), &[])).await;
            assert!(matches!(d, Detection::Ready(Git { version, .. }) if version == MINIMUM));
            for d in [broken, garbled, good] {
                std::fs::remove_dir_all(d).ok();
            }
        }

        #[tokio::test]
        async fn the_version_check_runs_without_terminal_prompts_in_the_c_locale() {
            let env = fake_git(
                "env",
                "[ \"$LC_ALL\" = C ] && [ \"$GIT_TERMINAL_PROMPT\" = 0 ] || exit 1\necho 'git version 2.40.0'",
            );
            let d = detect(&search("linux", &path_of(&[&env]), &[])).await;
            assert!(matches!(d, Detection::Ready(_)), "{d:?}");
            std::fs::remove_dir_all(env).ok();
        }
    }
}
