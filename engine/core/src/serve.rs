//! `veltrix-engine serve` start-up (Engine Spec §3.3).
//!
//! Implemented so far: directories, the single-instance lock (E03-01), the IPC endpoint (E04-01)
//! and `engine.json`. Still to come: refusing elevated runs (E03-06), the database and recovery
//! (E05, E06), framing and the handshake token (E04-02, E04-03), lifecycle states and shutdown
//! (E03-02).

use std::fmt;
use std::sync::Arc;

use crate::ExitCode;
use crate::instance::{EngineInfo, InstanceLock, LockError};
use crate::ipc::connection::{self, NoOperations};
use crate::ipc::handshake::Handshake;
use crate::ipc::secret::SessionToken;
use crate::ipc::{Connection, Incoming, IpcListener};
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

/// A started engine: directories ready and the single-instance lock held. Dropping it releases
/// the lock.
#[derive(Debug)]
pub struct Started {
    /// Resolved directories.
    pub paths: EnginePaths,
    _lock: InstanceLock,
}

impl Started {
    /// Writes `engine.json` (§3.3 step 4). Only the lock holder can call this, so a losing second
    /// instance never touches the file.
    pub fn publish(&self, endpoint: &str, token: &SessionToken) -> Result<EngineInfo, StartError> {
        let mut info = EngineInfo::current();
        info.endpoint = Some(endpoint.to_owned());
        info.token = Some(token.clone());
        info.write(&self.paths)
            .map_err(|e| failed(format!("can't write engine.json: {e}")))?;
        Ok(info)
    }
}

/// Runs start-up step 1 of §3.3: directories and the single-instance lock.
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
    Ok(Started { paths, _lock: lock })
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

/// `serve`: start, then serve connections until the process is terminated.
pub fn run() -> ExitCode {
    let paths = match EnginePaths::from_env() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("veltrix-engine: {e}");
            return ExitCode::StartupFailed;
        }
    };
    let started = match start(paths) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("veltrix-engine: {e}");
            return e.code;
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("veltrix-engine: can't start the async runtime: {e}");
            return ExitCode::StartupFailed;
        }
    };
    match runtime.block_on(serve(&started)) {
        Ok(never) => match never {},
        Err(e) => {
            eprintln!("veltrix-engine: {e}");
            e.code
        }
    }
}

/// Creates the endpoint (§3.3 step 3), publishes `engine.json` (step 4) and accepts
/// connections. Returns only on a start-up failure.
async fn serve(started: &Started) -> Result<std::convert::Infallible, StartError> {
    let mut listener = IpcListener::bind(&started.paths)
        .map_err(|e| failed(format!("can't create the IPC endpoint: {e}")))?;
    // A new token every start (§4.2), so clients of an earlier engine can't reconnect.
    let token = SessionToken::generate()
        .map_err(|e| failed(format!("can't generate the session token: {e}")))?;
    let handshake = Arc::new(Handshake::new(token.clone()));
    started.publish(listener.endpoint(), &token)?;
    loop {
        match listener.accept().await {
            Ok(Incoming::Accepted(conn)) => {
                tokio::spawn(hold(conn, Arc::clone(&handshake)));
            }
            // Until engine logging exists (E03-09), rejections go to stderr.
            Ok(Incoming::Rejected(why)) => eprintln!("veltrix-engine: {why}"),
            Err(e) => {
                eprintln!("veltrix-engine: accept failed: {e}");
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        }
    }
}

/// Serves one connection; its slot is held until this returns. Until operations exist
/// (E04-05), every request after the handshake gets `PROTOCOL_UNKNOWN_METHOD`.
async fn hold(conn: Connection, handshake: Arc<Handshake>) {
    connection::serve(conn.stream, &handshake, &NoOperations).await;
}
