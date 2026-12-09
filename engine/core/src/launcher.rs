//! The desktop app's engine start-up and supervision (Engine Spec §3.3 "The desktop app's
//! start-up", §3.6; backlog E03-03).
//!
//! 1. If `engine.json` names a live engine whose endpoint passes the server check and the
//!    handshake, use it.
//! 2. Otherwise start `veltrix-engine serve` and wait up to [`START_TIMEOUT`] for it to publish
//!    `engine.json`, then connect.
//! 3. If the engine crashes, start it once more. If that fails too, report [`Diagnostics`]: the
//!    reason, the exit code and the last [`LOG_TAIL_LINES`] lines the engine wrote to stderr.
//!
//! The engine is a separate service: it keeps running when the app closes, and isn't tied to
//! the app's terminal session or console.

use std::ffi::OsString;
use std::fmt;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use serde::Serialize;
use tokio::process::{Child, Command};
use tokio::time::Instant;

use crate::ExitCode;
use crate::client::{ClientError, EngineClient, read_published};
use crate::paths::EnginePaths;
use crate::secure_fs;
use crate::serve::choose_run_dir;

/// How long to wait for a newly started engine to publish `engine.json` (§3.3). Generous,
/// because a first start can be slow (antivirus scanning a newly installed engine, a busy
/// Windows PC); a crash still ends the wait at once.
pub const START_TIMEOUT: Duration = Duration::from_secs(30);
/// How many log lines diagnostics show (§3.6).
pub const LOG_TAIL_LINES: usize = 200;
/// The engine's stderr, in the logs directory: start-up failures before the engine log opens,
/// and panic messages.
pub const STDERR_LOG: &str = "engine-stderr.log";
/// How many stderr lines diagnostics show.
pub const STDERR_TAIL_LINES: usize = 50;
/// The stderr log is cut back to empty at the next start once it is this large.
const STDERR_LOG_MAX: u64 = 1024 * 1024;
/// How long a stopping engine may take to exit after closing connections (§3.4: 20 s budget
/// plus the close grace, with margin).
const EXIT_WAIT: Duration = Duration::from_secs(30);
/// How long a clean exit takes to remove `engine.json` after closing connections.
const INFO_REMOVAL_WAIT: Duration = Duration::from_secs(5);

/// Starts or finds the engine for the desktop app.
#[derive(Debug, Clone)]
pub struct Launcher {
    /// The `veltrix-engine` executable (the sidecar, next to the app's own executable).
    pub engine_exe: PathBuf,
    /// The app's version, sent in the handshake.
    pub client_version: String,
    /// The environment for the engine and for locating its directories. `None` inherits the
    /// app's; `Some` replaces it entirely (tests).
    pub env: Option<Vec<(OsString, OsString)>>,
    /// See [`START_TIMEOUT`].
    pub start_timeout: Duration,
}

/// A connected engine.
#[derive(Debug)]
pub struct Connected {
    /// The authenticated connection.
    pub client: EngineClient,
    /// The engine process, if this launcher started it.
    pub child: Option<Child>,
}

/// Why the engine couldn't be reached or started.
#[derive(Debug)]
pub enum LaunchError {
    /// The engine's directories can't be located.
    Paths(String),
    /// The endpoint is served by someone else (§4.2). Not retried.
    Untrusted(String),
    /// The running engine shares no protocol version with this app (§3.7). Not retried.
    Incompatible {
        /// The running engine's version.
        engine_version: String,
    },
    /// The engine executable couldn't be started.
    Spawn(io::Error),
    /// The engine exited during start-up.
    Exited {
        /// Exit code; `None` if ended by a signal.
        code: Option<i32>,
    },
    /// The engine didn't publish `engine.json` in time.
    Timeout(Duration),
    /// The engine started but the connection or handshake failed.
    Connect(ClientError),
    /// Reading `engine.json` or preparing the log failed.
    Io(io::Error),
}

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Paths(e) => f.write_str(e),
            Self::Untrusted(why) => write!(f, "the engine endpoint isn't trustworthy: {why}"),
            Self::Incompatible { engine_version } => write!(
                f,
                "the running engine (version {engine_version}) is incompatible with this app"
            ),
            Self::Spawn(e) => write!(f, "can't start the engine: {e}"),
            Self::Exited { code: Some(c) } => {
                write!(f, "the engine exited during start-up with code {c}")
            }
            Self::Exited { code: None } => f.write_str("the engine was killed during start-up"),
            Self::Timeout(t) => write!(f, "the engine didn't start within {} s", t.as_secs()),
            Self::Connect(e) => write!(f, "can't connect to the engine: {e}"),
            Self::Io(e) => write!(f, "can't read the engine's state: {e}"),
        }
    }
}

impl std::error::Error for LaunchError {}

impl LaunchError {
    /// Whether starting again could help.
    fn retryable(&self) -> bool {
        match self {
            Self::Paths(_) | Self::Untrusted(_) | Self::Incompatible { .. } => false,
            Self::Spawn(e) => e.kind() != io::ErrorKind::NotFound,
            Self::Exited { .. } | Self::Timeout(_) | Self::Connect(_) | Self::Io(_) => true,
        }
    }

    fn exit_code(&self) -> Option<i32> {
        match self {
            Self::Exited { code } => *code,
            _ => None,
        }
    }
}

/// The engine as the app sees it. Sent to the UI as JSON, `{"state": …}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Status {
    /// Looking for or starting the engine.
    Connecting,
    /// Connected and handshaken.
    Connected {
        /// Engine version.
        engine_version: String,
        /// Engine process ID.
        pid: u32,
        /// Agreed protocol version.
        protocol: String,
        /// True if an already-running engine was used.
        reused: bool,
    },
    /// The engine crashed or failed to start; starting it once more.
    Restarting {
        /// What happened.
        reason: String,
    },
    /// The engine shut down normally (`engine.shutdown` or the OS).
    Stopped,
    /// The engine can't be started; nothing more is tried automatically.
    Failed {
        /// What to show the user.
        diagnostics: Diagnostics,
    },
}

/// Shown when the engine can't be kept running (§3.6). Contains no token: the engine never
/// prints it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Diagnostics {
    /// What went wrong, in one sentence.
    pub reason: String,
    /// The engine's last exit code, if it exited with one.
    pub exit_code: Option<i32>,
    /// The newest engine log file (§15.1), if there is one.
    pub log_path: String,
    /// Its last [`LOG_TAIL_LINES`] lines (JSON).
    pub log_tail: Vec<String>,
    /// Where the engine's stderr is kept: start-up failures before the log opens, and panics.
    pub stderr_path: String,
    /// Its last [`STDERR_TAIL_LINES`] lines.
    pub stderr_tail: Vec<String>,
    /// The command that checks the environment (`doctor`, E03-08).
    pub doctor_command: String,
}

/// How a connected engine went away.
enum Gone {
    /// Exited normally.
    Stopped,
    /// Crashed, was killed, or dropped the connection without exiting.
    Crashed(String, Option<i32>),
}

impl Launcher {
    /// A launcher for the sidecar at `engine_exe`, inheriting the app's environment.
    pub fn new(engine_exe: PathBuf, client_version: impl Into<String>) -> Self {
        Self {
            engine_exe,
            client_version: client_version.into(),
            env: None,
            start_timeout: START_TIMEOUT,
        }
    }

    /// The engine's directories, resolved from the same environment the engine will see.
    pub fn paths(&self) -> Result<EnginePaths, LaunchError> {
        let paths = match &self.env {
            None => EnginePaths::from_env(),
            Some(env) => EnginePaths::resolve(|name| {
                env.iter()
                    .find(|(k, _)| k.as_os_str() == name)
                    .map(|(_, v)| v.clone())
            }),
        }
        .map_err(|e| LaunchError::Paths(e.to_string()))?;
        Ok(choose_run_dir(paths))
    }

    /// Connects to the running engine, or starts one and connects (§3.3).
    pub async fn connect_or_spawn(&self) -> Result<Connected, LaunchError> {
        let paths = self.paths()?;
        if let Some(client) = self.try_existing(&paths).await? {
            return Ok(Connected {
                client,
                child: None,
            });
        }
        let mut child = self.spawn(&paths)?;
        let pid = child.id();
        let deadline = Instant::now() + self.start_timeout;
        loop {
            if let Some(status) = child.try_wait().map_err(LaunchError::Io)? {
                if status.code() == Some(ExitCode::AlreadyRunning as i32) {
                    // Another app instance started an engine at the same moment; use that one.
                    return match self.wait_existing(&paths, deadline).await? {
                        Some(client) => Ok(Connected {
                            client,
                            child: None,
                        }),
                        None => Err(LaunchError::Timeout(self.start_timeout)),
                    };
                }
                return Err(LaunchError::Exited {
                    code: status.code(),
                });
            }
            if let Some(info) = read_published(&paths).map_err(LaunchError::Io)?
                && Some(info.pid) == pid
            {
                let client = EngineClient::connect(&info, "desktop", &self.client_version)
                    .await
                    .map_err(|e| classify(e, &info.engine_version))?;
                return Ok(Connected {
                    client,
                    child: Some(child),
                });
            }
            if Instant::now() >= deadline {
                return Err(LaunchError::Timeout(self.start_timeout));
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Keeps the app connected: connects or starts the engine, restarts it once if it crashes,
    /// and reports every change through `report`. Returns the final status, [`Status::Stopped`]
    /// or [`Status::Failed`].
    pub async fn supervise(&self, mut report: impl FnMut(&Status)) -> Status {
        let mut restarts_left = 1u32;
        report(&Status::Connecting);
        loop {
            let (reason, exit_code, retry) = match self.connect_or_spawn().await {
                Ok(mut connected) => {
                    report(&Status::Connected {
                        engine_version: connected.client.hello.engine_version.clone(),
                        pid: connected.client.engine_pid,
                        protocol: connected.client.hello.protocol.clone(),
                        reused: connected.child.is_none(),
                    });
                    match self.watch(&mut connected).await {
                        Gone::Stopped => {
                            report(&Status::Stopped);
                            return Status::Stopped;
                        }
                        Gone::Crashed(reason, code) => (reason, code, true),
                    }
                }
                Err(e) => (e.to_string(), e.exit_code(), e.retryable()),
            };
            if retry && restarts_left > 0 {
                restarts_left -= 1;
                report(&Status::Restarting { reason });
                continue;
            }
            let failed = Status::Failed {
                diagnostics: self.diagnostics(reason, exit_code),
            };
            report(&failed);
            return failed;
        }
    }

    /// Waits until the connected engine goes away and works out whether it stopped normally.
    async fn watch(&self, connected: &mut Connected) -> Gone {
        let Connected { client, child } = connected;
        let exit = match child {
            Some(child) => {
                let status = tokio::select! {
                    status = child.wait() => status.ok(),
                    () = client.closed() => tokio::time::timeout(EXIT_WAIT, child.wait())
                        .await
                        .ok()
                        .and_then(Result::ok),
                };
                Some(status)
            }
            None => {
                client.closed().await;
                None
            }
        };
        match exit {
            Some(Some(status)) => exit_meaning(status),
            Some(None) => Gone::Crashed(
                "the engine dropped the connection but kept running".into(),
                None,
            ),
            // Not our child, so no exit status: a clean exit removes engine.json, a crash
            // leaves it behind.
            None => {
                let pid = client.engine_pid;
                let deadline = Instant::now() + INFO_REMOVAL_WAIT;
                loop {
                    match self.paths().map(|p| read_published(&p)) {
                        Ok(Ok(Some(info))) if info.pid == pid => {}
                        _ => return Gone::Stopped,
                    }
                    if Instant::now() >= deadline {
                        return Gone::Crashed("the engine stopped unexpectedly".into(), None);
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
        }
    }

    async fn try_existing(&self, paths: &EnginePaths) -> Result<Option<EngineClient>, LaunchError> {
        let Some(info) = read_published(paths).map_err(LaunchError::Io)? else {
            return Ok(None);
        };
        match EngineClient::connect(&info, "desktop", &self.client_version).await {
            Ok(c) => Ok(Some(c)),
            Err(e @ ClientError::UntrustedServer(_)) => Err(classify(e, &info.engine_version)),
            Err(e) if e.refusal_code() == Some("PROTOCOL_INCOMPATIBLE") => {
                Err(classify(e, &info.engine_version))
            }
            // Stale engine.json: the engine has gone.
            Err(_) => Ok(None),
        }
    }

    async fn wait_existing(
        &self,
        paths: &EnginePaths,
        deadline: Instant,
    ) -> Result<Option<EngineClient>, LaunchError> {
        loop {
            if let Some(c) = self.try_existing(paths).await? {
                return Ok(Some(c));
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    fn spawn(&self, paths: &EnginePaths) -> Result<Child, LaunchError> {
        let log = open_stderr_log(&paths.logs).map_err(LaunchError::Io)?;
        let mut cmd = Command::new(&self.engine_exe);
        cmd.arg("serve")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log)
            .kill_on_drop(false);
        if let Some(env) = &self.env {
            cmd.env_clear().envs(env.iter().cloned());
        }
        // The engine outlives the app: keep it out of the app's terminal session (Ctrl+C) …
        #[cfg(unix)]
        cmd.process_group(0);
        // … and on Windows don't give it a console window.
        #[cfg(windows)]
        cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        cmd.spawn().map_err(LaunchError::Spawn)
    }

    fn diagnostics(&self, reason: String, exit_code: Option<i32>) -> Diagnostics {
        let logs = self.paths().ok().map(|p| p.logs);
        let log = logs.as_deref().and_then(crate::logging::newest_log);
        let stderr = logs.as_ref().map(|d| d.join(STDERR_LOG));
        let shown = |p: &Option<PathBuf>| {
            p.as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default()
        };
        Diagnostics {
            reason,
            exit_code,
            log_path: shown(&log),
            log_tail: log
                .as_deref()
                .map(|p| tail(p, LOG_TAIL_LINES))
                .unwrap_or_default(),
            stderr_path: shown(&stderr),
            stderr_tail: stderr
                .as_deref()
                .map(|p| tail(p, STDERR_TAIL_LINES))
                .unwrap_or_default(),
            doctor_command: format!("{} doctor", self.engine_exe.display()),
        }
    }
}

fn classify(e: ClientError, engine_version: &str) -> LaunchError {
    match e {
        ClientError::UntrustedServer(why) => LaunchError::Untrusted(why),
        e if e.refusal_code() == Some("PROTOCOL_INCOMPATIBLE") => LaunchError::Incompatible {
            engine_version: engine_version.to_owned(),
        },
        e => LaunchError::Connect(e),
    }
}

fn exit_meaning(status: ExitStatus) -> Gone {
    if status.success() {
        return Gone::Stopped;
    }
    match status.code() {
        Some(code) => Gone::Crashed(format!("the engine exited with code {code}"), Some(code)),
        None => Gone::Crashed("the engine was killed".into(), None),
    }
}

/// Opens `<logs>/engine-stderr.log` for the new engine's stderr, positioned at the end.
fn open_stderr_log(logs: &Path) -> io::Result<File> {
    secure_fs::ensure_private_dir(logs)?;
    let mut f = secure_fs::open_private_file(&logs.join(STDERR_LOG))?;
    if f.metadata()?.len() > STDERR_LOG_MAX {
        f.set_len(0)?;
    }
    f.seek(SeekFrom::End(0))?;
    Ok(f)
}

/// The last `n` lines of `path` (empty if it can't be read).
fn tail(path: &Path, n: usize) -> Vec<String> {
    let mut text = String::new();
    let Ok(mut f) = File::open(path) else {
        return Vec::new();
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    // 200 JSON log lines fit comfortably in 256 KiB.
    let _ = f.seek(SeekFrom::Start(len.saturating_sub(256 * 1024)));
    let mut bytes = Vec::new();
    if f.read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    text.push_str(&String::from_utf8_lossy(&bytes));
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(n);
    lines[start..].iter().map(|l| (*l).to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn tail_keeps_the_last_lines() {
        let t = TempDir::new("tail");
        let p = t.path().join("log");
        let text: String = (0..500).map(|i| format!("line {i}\n")).collect();
        std::fs::write(&p, text).unwrap();
        let lines = tail(&p, LOG_TAIL_LINES);
        assert_eq!(lines.len(), LOG_TAIL_LINES);
        assert_eq!(lines[0], "line 300");
        assert_eq!(lines[LOG_TAIL_LINES - 1], "line 499");
        assert!(tail(&t.path().join("missing"), 5).is_empty());
    }

    #[test]
    fn status_json_shape() {
        let s = Status::Connected {
            engine_version: "0.1.0".into(),
            pid: 9,
            protocol: "1.0".into(),
            reused: true,
        };
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["state"], "connected");
        assert_eq!(v["reused"], true);
        assert_eq!(
            serde_json::to_value(Status::Stopped).unwrap()["state"],
            "stopped"
        );
    }

    #[test]
    fn only_transient_failures_are_retried() {
        assert!(!LaunchError::Untrusted("x".into()).retryable());
        assert!(
            !LaunchError::Spawn(io::Error::from(io::ErrorKind::NotFound)).retryable(),
            "a missing engine binary won't appear by retrying"
        );
        assert!(LaunchError::Exited { code: Some(1) }.retryable());
        assert!(LaunchError::Timeout(START_TIMEOUT).retryable());
    }
}
