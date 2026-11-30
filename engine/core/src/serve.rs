//! `veltrix-engine serve` start-up (Engine Spec §3.3).
//!
//! Implemented so far (E03-01): directories, the single-instance lock and `engine.json`.
//! Still to come: refusing elevated runs (E03-06), the database and recovery (E05, E06), the IPC
//! endpoint and token (E04-01, E04-03), lifecycle states and shutdown (E03-02).

use std::fmt;

use crate::ExitCode;
use crate::instance::{EngineInfo, InstanceLock, LockError};
use crate::paths::EnginePaths;
use crate::secure_fs;

/// A start-up failure, with the exit code the process should end with.
#[derive(Debug)]
pub struct StartError {
    /// Process exit code.
    pub code: ExitCode,
    /// Message for stderr.
    pub message: String,
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for StartError {}

fn failed(message: String) -> StartError {
    StartError {
        code: ExitCode::StartupFailed,
        message,
    }
}

/// A started engine. Dropping it releases the single-instance lock.
#[derive(Debug)]
pub struct Started {
    /// Resolved directories.
    pub paths: EnginePaths,
    /// What was written to `engine.json`.
    pub info: EngineInfo,
    _lock: InstanceLock,
}

/// Runs start-up steps 1 and 4 of §3.3.
pub fn start(paths: EnginePaths) -> Result<Started, StartError> {
    secure_fs::ensure_private_dir(&paths.data)
        .map_err(|e| failed(format!("can't prepare the data directory: {e}")))?;
    let paths = choose_run_dir(paths);
    secure_fs::ensure_private_dir(&paths.run)
        .map_err(|e| failed(format!("can't prepare the runtime directory: {e}")))?;

    let lock = match InstanceLock::acquire(&paths) {
        Ok(lock) => lock,
        Err(LockError::AlreadyRunning) => {
            return Err(StartError {
                code: ExitCode::AlreadyRunning,
                message: "another VELTRIX engine is already running for this user".into(),
            });
        }
        Err(LockError::Io(e)) => {
            return Err(failed(format!("can't take the engine lock: {e}")));
        }
    };

    // Only the lock holder writes engine.json, so a losing second instance never touches it.
    let info = EngineInfo::current();
    info.write(&paths)
        .map_err(|e| failed(format!("can't write engine.json: {e}")))?;
    Ok(Started {
        paths,
        info,
        _lock: lock,
    })
}

/// On Linux, `$XDG_RUNTIME_DIR` is used only if it is a directory private to this user, as the
/// XDG specification promises; otherwise `<data>/run` is used.
fn choose_run_dir(paths: EnginePaths) -> EnginePaths {
    #[cfg(unix)]
    if let Some(xdg) = paths.xdg_runtime_dir()
        && !secure_fs::is_private_user_dir(xdg)
    {
        return paths.with_run_fallback();
    }
    paths
}

/// `serve`: start, then stay running until the process is terminated.
pub fn run() -> ExitCode {
    let paths = match EnginePaths::from_env() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("veltrix-engine: {e}");
            return ExitCode::StartupFailed;
        }
    };
    match start(paths) {
        Ok(started) => {
            // Until E03-02 adds lifecycle states and shutdown, the engine simply waits. The OS
            // releases the lock when the process ends.
            loop {
                std::thread::park();
                let _ = &started;
            }
        }
        Err(e) => {
            eprintln!("veltrix-engine: {e}");
            e.code
        }
    }
}
