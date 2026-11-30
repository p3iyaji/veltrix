//! Engine directories (Engine Spec §3.2).
//!
//! | Purpose | macOS | Windows | Linux |
//! |---|---|---|---|
//! | `<data>` | `~/Library/Application Support/dev.veltrix/` | `%LOCALAPPDATA%\Veltrix\` | `$XDG_DATA_HOME/veltrix/` |
//! | `<run>` | `<data>/run/` | `<data>\run\` | `$XDG_RUNTIME_DIR/veltrix/` (fallback `<data>/run/`) |
//! | logs | `~/Library/Logs/Veltrix/` | `<data>\logs\` | `$XDG_STATE_HOME/veltrix/logs/` |
//!
//! Resolution reads the environment through a lookup function so that it can be tested without
//! touching the process environment.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};

/// The engine's directories for the current OS user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnginePaths {
    /// `<data>`: database, vault, artefacts, worktrees.
    pub data: PathBuf,
    /// `<run>`: `engine.lock`, `engine.json` and the IPC endpoint.
    pub run: PathBuf,
    /// The engine's own logs (created by E03-09, not at start-up).
    pub logs: PathBuf,
    /// On Linux, whether `<run>` is the `$XDG_RUNTIME_DIR` location (true) or the
    /// `<data>/run` fallback (false). Always false on other systems.
    pub run_in_xdg_runtime_dir: bool,
}

/// The environment variable needed to locate `<data>` is missing or not absolute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathsError(pub String);

impl fmt::Display for PathsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PathsError {}

/// `<run>` lives in this file name, inside `<run>`: the single-instance lock.
pub const LOCK_FILE: &str = "engine.lock";
/// Connection details for clients, inside `<run>`.
pub const INFO_FILE: &str = "engine.json";

impl EnginePaths {
    /// Resolves the directories from the real process environment.
    pub fn from_env() -> Result<Self, PathsError> {
        Self::resolve(|name| std::env::var_os(name))
    }

    /// Path of `engine.lock`.
    pub fn lock_file(&self) -> PathBuf {
        self.run.join(LOCK_FILE)
    }

    /// Path of `engine.json`.
    pub fn info_file(&self) -> PathBuf {
        self.run.join(INFO_FILE)
    }

    /// Resolves the directories using `get` to read environment variables.
    ///
    /// Only absolute values are used; a relative value is treated as unset, as the XDG Base
    /// Directory specification requires.
    pub fn resolve(get: impl Fn(&str) -> Option<OsString>) -> Result<Self, PathsError> {
        let abs = |name: &str| -> Option<PathBuf> {
            get(name).map(PathBuf::from).filter(|p| p.is_absolute())
        };
        let need = |name: &str| -> Result<PathBuf, PathsError> {
            abs(name).ok_or_else(|| {
                PathsError(format!(
                    "{name} is not set to an absolute path, so the engine's data directory can't be located"
                ))
            })
        };

        if cfg!(target_os = "macos") {
            let home = need("HOME")?;
            let data = home.join("Library/Application Support/dev.veltrix");
            Ok(Self {
                run: data.join("run"),
                logs: home.join("Library/Logs/Veltrix"),
                data,
                run_in_xdg_runtime_dir: false,
            })
        } else if cfg!(windows) {
            let data = need("LOCALAPPDATA")?.join("Veltrix");
            Ok(Self {
                run: data.join("run"),
                logs: data.join("logs"),
                data,
                run_in_xdg_runtime_dir: false,
            })
        } else {
            // Linux and other Unix systems follow the XDG Base Directory specification.
            let home = abs("HOME");
            let base = |var: &str, default: &str| -> Result<PathBuf, PathsError> {
                match (abs(var), &home) {
                    (Some(p), _) => Ok(p),
                    (None, Some(h)) => Ok(h.join(default)),
                    (None, None) => Err(PathsError(format!(
                        "neither {var} nor HOME is set to an absolute path, so the engine's directories can't be located"
                    ))),
                }
            };
            let data = base("XDG_DATA_HOME", ".local/share")?.join("veltrix");
            let logs = base("XDG_STATE_HOME", ".local/state")?.join("veltrix/logs");
            let (run, in_xdg) = match abs("XDG_RUNTIME_DIR") {
                Some(p) => (p.join("veltrix"), true),
                None => (data.join("run"), false),
            };
            Ok(Self {
                data,
                run,
                logs,
                run_in_xdg_runtime_dir: in_xdg,
            })
        }
    }

    /// The fallback `<run>` used when `$XDG_RUNTIME_DIR` can't be used (Linux).
    pub fn with_run_fallback(mut self) -> Self {
        self.run = self.data.join("run");
        self.run_in_xdg_runtime_dir = false;
        self
    }

    /// The parent that must be a private, user-owned directory for the XDG `<run>` to be used.
    pub fn xdg_runtime_dir(&self) -> Option<&Path> {
        if self.run_in_xdg_runtime_dir {
            self.run.parent()
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let map: HashMap<String, OsString> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), OsString::from(v)))
            .collect();
        move |name| map.get(name).cloned()
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_layout() {
        let p = EnginePaths::resolve(env(&[("HOME", "/Users/a")])).unwrap();
        assert_eq!(
            p.data,
            Path::new("/Users/a/Library/Application Support/dev.veltrix")
        );
        assert_eq!(
            p.run,
            Path::new("/Users/a/Library/Application Support/dev.veltrix/run")
        );
        assert_eq!(p.logs, Path::new("/Users/a/Library/Logs/Veltrix"));
        assert_eq!(p.info_file(), p.run.join("engine.json"));
        assert!(EnginePaths::resolve(env(&[("HOME", "relative")])).is_err());
        assert!(EnginePaths::resolve(env(&[])).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn windows_layout() {
        let p =
            EnginePaths::resolve(env(&[("LOCALAPPDATA", r"C:\Users\a\AppData\Local")])).unwrap();
        assert_eq!(p.data, Path::new(r"C:\Users\a\AppData\Local\Veltrix"));
        assert_eq!(p.run, Path::new(r"C:\Users\a\AppData\Local\Veltrix\run"));
        assert_eq!(p.logs, Path::new(r"C:\Users\a\AppData\Local\Veltrix\logs"));
        assert!(EnginePaths::resolve(env(&[])).is_err());
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn xdg_layout() {
        let p = EnginePaths::resolve(env(&[
            ("HOME", "/home/a"),
            ("XDG_DATA_HOME", "/d"),
            ("XDG_STATE_HOME", "/s"),
            ("XDG_RUNTIME_DIR", "/run/user/1000"),
        ]))
        .unwrap();
        assert_eq!(p.data, Path::new("/d/veltrix"));
        assert_eq!(p.logs, Path::new("/s/veltrix/logs"));
        assert_eq!(p.run, Path::new("/run/user/1000/veltrix"));
        assert_eq!(p.xdg_runtime_dir(), Some(Path::new("/run/user/1000")));
        let f = p.with_run_fallback();
        assert_eq!(f.run, Path::new("/d/veltrix/run"));
        assert_eq!(f.xdg_runtime_dir(), None);
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn xdg_defaults_and_relative_values() {
        let p = EnginePaths::resolve(env(&[
            ("HOME", "/home/a"),
            ("XDG_DATA_HOME", "relative/ignored"),
        ]))
        .unwrap();
        assert_eq!(p.data, Path::new("/home/a/.local/share/veltrix"));
        assert_eq!(p.logs, Path::new("/home/a/.local/state/veltrix/logs"));
        assert_eq!(p.run, Path::new("/home/a/.local/share/veltrix/run"));
        assert!(!p.run_in_xdg_runtime_dir);
        assert!(EnginePaths::resolve(env(&[])).is_err());
    }
}
