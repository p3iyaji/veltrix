//! VELTRIX desktop app: the Tauri core (ADR-0002).
//!
//! At start-up it connects to the engine, starting the sidecar if none runs, and keeps the
//! connection supervised (Engine Spec §3.3, §3.6; backlog E03-03). The webview sees only the
//! engine's status, through the `engine_status` command and the `engine-status` event.

// No console window behind the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io;
use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{Emitter, Manager, State};
use veltrix_core::launcher::{Launcher, Status};

/// The event that carries each engine status change to the UI.
const STATUS_EVENT: &str = "engine-status";

/// The latest engine status, for windows that ask before the first event reaches them.
struct EngineStatus(Mutex<Status>);

/// The current engine status.
#[tauri::command]
fn engine_status(state: State<'_, EngineStatus>) -> Status {
    state
        .0
        .lock()
        .map(|s| s.clone())
        .unwrap_or(Status::Connecting)
}

/// The engine sidecar, next to the app's own executable: where bundles place it, and where
/// Cargo builds it during development.
fn engine_exe() -> io::Result<PathBuf> {
    engine_exe_beside(&std::env::current_exe()?)
}

fn engine_exe_beside(app: &std::path::Path) -> io::Result<PathBuf> {
    let dir = app
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "the app's directory is unknown"))?;
    Ok(dir.join(format!("veltrix-engine{}", std::env::consts::EXE_SUFFIX)))
}

fn main() {
    let result = tauri::Builder::default()
        .manage(EngineStatus(Mutex::new(Status::Connecting)))
        .invoke_handler(tauri::generate_handler![engine_status])
        .setup(|app| {
            let handle = app.handle().clone();
            let launcher = Launcher::new(engine_exe()?, env!("CARGO_PKG_VERSION"));
            tauri::async_runtime::spawn(async move {
                launcher
                    .supervise(|status| {
                        if let Ok(mut current) = handle.state::<EngineStatus>().0.lock() {
                            *current = status.clone();
                        }
                        let _ = handle.emit(STATUS_EVENT, status);
                    })
                    .await;
            });
            Ok(())
        })
        .run(tauri::generate_context!());
    if let Err(e) = result {
        eprintln!("veltrix: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engine_is_looked_for_next_to_the_app() {
        let dir = std::env::temp_dir();
        let exe = engine_exe_beside(&dir.join("veltrix-desktop")).unwrap_or_default();
        assert_eq!(exe.parent(), Some(dir.as_path()));
        let name = exe.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        assert!(name.starts_with("veltrix-engine"));
    }
}
