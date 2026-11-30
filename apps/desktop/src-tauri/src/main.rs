//! VELTRIX desktop app: the Tauri core (ADR-0002).
//!
//! At start-up it connects to the engine, starting the sidecar if none runs, and keeps the
//! connection supervised (Engine Spec §3.3, §3.6; backlog E03-03). The webview sees the
//! engine's status (`engine_status`, the `engine-status` event) and reaches the engine only
//! through `engine_call`, which the core forwards and whose confirmations it handles in native
//! dialogs ([`bridge`]; Engine Spec §4.11, E04-09).

// No console window behind the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod guard;
mod native;

use std::io;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::Serialize;
use serde_json::{Map, Value};
use tauri::{Emitter, Manager, State};
use veltrix_core::ipc::jsonrpc::RpcError;
use veltrix_core::launcher::{Launcher, Status};

use crate::bridge::Bridge;
use crate::native::LiveEngine;

#[cfg(not(feature = "e2e-confirm"))]
type Answers = native::NativeConfirmer;
#[cfg(feature = "e2e-confirm")]
type Answers = native::TestResponder;

/// The bridge the webview's calls go through.
type AppBridge = Bridge<LiveEngine, Answers>;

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

/// An engine error as the page receives it: the JSON-RPC error object, with the catalogue
/// fields in `data` (`code`, `message`, `details`, `retryable`, `explanation_id`).
#[derive(Debug, Serialize)]
struct CallError {
    code: i64,
    message: String,
    data: Value,
}

impl From<RpcError> for CallError {
    fn from(e: RpcError) -> Self {
        Self {
            code: e.code,
            message: e.message,
            data: e.data,
        }
    }
}

/// Calls an engine operation for the page (see [`bridge`]).
#[tauri::command]
async fn engine_call(
    bridge: State<'_, AppBridge>,
    method: String,
    input: Option<Value>,
    meta: Option<Map<String, Value>>,
) -> Result<Value, CallError> {
    let input = input.unwrap_or_else(|| Value::Object(Map::new()));
    Ok(bridge.call(&method, meta, input).await?)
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
        // Native dialogs for the core only: the page's capability grants no dialog permission.
        .plugin(tauri_plugin_dialog::init())
        .manage(EngineStatus(Mutex::new(Status::Connecting)))
        .invoke_handler(tauri::generate_handler![engine_status, engine_call])
        .setup(|app| {
            guard::create_main_window(app)?;
            let handle = app.handle().clone();
            let launcher = Launcher::new(engine_exe()?, env!("CARGO_PKG_VERSION"));
            let paths = launcher
                .paths()
                .map_err(|e| io::Error::other(e.to_string()))?;
            #[cfg(not(feature = "e2e-confirm"))]
            let answers = native::NativeConfirmer::new(handle.clone());
            #[cfg(feature = "e2e-confirm")]
            let answers = native::TestResponder;
            app.manage::<AppBridge>(Bridge::new(
                LiveEngine::new(paths, env!("CARGO_PKG_VERSION")),
                answers,
            ));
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

    #[test]
    fn the_page_gets_no_dialog_or_other_plugin_permissions() {
        let cap: Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap_or_default();
        let perms: Vec<&str> = cap["permissions"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        assert!(perms.contains(&"allow-engine-call"));
        for p in &perms {
            assert!(
                !p.starts_with("dialog:") && !p.starts_with("fs:") && !p.starts_with("shell:"),
                "{p}"
            );
        }
    }
}
