//! VELTRIX desktop app: the Tauri core (ADR-0002).
//!
//! At start-up it connects to the engine, starting the sidecar if none runs, and keeps the
//! connection supervised (Engine Spec §3.3, §3.6; backlog E03-03). The webview sees the
//! engine's status (`engine_status`, the `engine-status` event) and reaches the engine only
//! through `engine_call`, which the core forwards and whose confirmations it handles in native
//! dialogs ([`bridge`]; Engine Spec §4.11, E04-09). Engine events reach it through
//! `events_subscribe` and `events_unsubscribe`, with replay across reconnects ([`events`];
//! §4.7, E09-01). Links leave through `open_external`: `https:` only, shown in full in a native
//! dialog first ([`links`]; E09-03). When the engine has stopped or can't be started,
//! `engine_restart` starts it again (the engine status menu's *Restart*, UX §4; E09-04).
//! `device_auth_status` tells onboarding whether high-risk confirmations will ask the user to
//! authenticate to the device, without asking them (UX S-01; E09-05).

// No console window behind the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod events;
mod guard;
mod links;
mod native;

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde_json::{Map, Value};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, State};
use veltrix_core::ipc::jsonrpc::RpcError;
use veltrix_core::launcher::{Launcher, Status};

use crate::bridge::Bridge;
use crate::events::{Events, LiveConnect, Wanted};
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

/// The launcher, and whether it is supervising the engine. It stops once the engine has
/// stopped or failed; `engine_restart` starts it again.
struct Supervisor {
    launcher: Launcher,
    running: AtomicBool,
}

/// Starts supervising the engine (connect or start it, restart it once after a crash),
/// reporting each status to the page. `false` if it is already being supervised.
fn supervise(app: &AppHandle) -> bool {
    let supervisor = Arc::clone(&app.state::<Arc<Supervisor>>());
    if supervisor.running.swap(true, Ordering::SeqCst) {
        return false;
    }
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        supervisor
            .launcher
            .supervise(|status| {
                if let Ok(mut current) = handle.state::<EngineStatus>().0.lock() {
                    *current = status.clone();
                }
                let _ = handle.emit(STATUS_EVENT, status);
            })
            .await;
        supervisor.running.store(false, Ordering::SeqCst);
    });
    true
}

/// Starts the engine again after it stopped or couldn't be started: `{"restarted": true}`.
/// While the engine is running or starting it does nothing (`false`).
#[tauri::command]
fn engine_restart(app: AppHandle) -> Value {
    serde_json::json!({ "restarted": supervise(&app) })
}

/// Whether this device can authenticate the user (see [`native::device_auth::support_now`]).
#[tauri::command]
async fn device_auth_status() -> native::device_auth::Support {
    // Windows' check waits on a WinRT operation: off the main thread.
    tauri::async_runtime::spawn_blocking(native::device_auth::support_now)
        .await
        .unwrap_or_else(|e| native::device_auth::Support {
            supported: false,
            method: "none",
            reason: e.to_string(),
        })
}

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

/// Subscribes the page to engine events (see [`events`]); the `events.subscribe` result.
#[tauri::command]
async fn events_subscribe(
    events: State<'_, Events>,
    topics: Vec<Wanted>,
) -> Result<Value, CallError> {
    Ok(events.subscribe(topics).await?)
}

/// Stops the page's events for `topics`.
#[tauri::command]
async fn events_unsubscribe(
    events: State<'_, Events>,
    topics: Vec<String>,
) -> Result<Value, CallError> {
    Ok(events.unsubscribe(topics).await?)
}

/// Opens an `https:` link in the default browser once the user has seen it and chosen to
/// ([`links`]): `{"opened": true}`, or `false` if they cancelled.
#[tauri::command]
async fn open_external(bridge: State<'_, AppBridge>, url: String) -> Result<Value, CallError> {
    Ok(bridge.open_link(&url, open_in_browser).await?)
}

/// Exports the audit log to a file the user picks in the system Save dialog (E09-11):
/// `{"exported": false}` if they cancel, else `audit.export`'s result with `"exported": true`.
/// The page only suggests a file name ([`bridge::export_file_name`]).
#[tauri::command]
async fn export_audit(bridge: State<'_, AppBridge>, file_name: String) -> Result<Value, CallError> {
    Ok(bridge.export_audit(&file_name).await?)
}

/// The OS opens `url` with the default browser: `/usr/bin/open` on macOS, `ShellExecuteW`
/// on Windows, `xdg-open` and its fallbacks on Linux. It doesn't wait for the browser.
#[cfg(not(feature = "e2e-confirm"))]
fn open_in_browser(url: &str) -> io::Result<()> {
    open::that_detached(url)
}

// End-to-end builds keep the `open` dependency but never launch a browser.
#[cfg(feature = "e2e-confirm")]
use open as _;

/// End-to-end tests open no browser.
#[cfg(feature = "e2e-confirm")]
fn open_in_browser(url: &str) -> io::Result<()> {
    eprintln!("veltrix e2e-confirm: opened {url}");
    Ok(())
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
        .invoke_handler(tauri::generate_handler![
            engine_status,
            engine_restart,
            device_auth_status,
            export_audit,
            engine_call,
            events_subscribe,
            events_unsubscribe,
            open_external
        ])
        // A page that loads (again) subscribes to what it shows: the previous page's topics go.
        .on_page_load(|webview, payload| {
            if payload.event() == PageLoadEvent::Started
                && let Some(events) = webview.try_state::<Events>()
            {
                events.reset();
            }
        })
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
            let emitter = handle.clone();
            let (events, hub) = Events::new(
                LiveConnect {
                    paths: paths.clone(),
                    client_version: env!("CARGO_PKG_VERSION").into(),
                },
                move |name, payload| {
                    let _ = emitter.emit(name, payload);
                },
            );
            tauri::async_runtime::spawn(hub);
            app.manage(events);
            app.manage::<AppBridge>(Bridge::new(
                LiveEngine::new(paths, env!("CARGO_PKG_VERSION")),
                answers,
            ));
            app.manage(Arc::new(Supervisor {
                launcher,
                running: AtomicBool::new(false),
            }));
            supervise(&handle);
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
        assert!(perms.contains(&"allow-events-subscribe"));
        assert!(perms.contains(&"allow-events-unsubscribe"));
        assert!(perms.contains(&"allow-open-external"));
        assert!(perms.contains(&"allow-engine-restart"));
        assert!(perms.contains(&"allow-device-auth-status"));
        assert!(perms.contains(&"allow-export-audit"));
        for p in &perms {
            assert!(
                !p.starts_with("dialog:") && !p.starts_with("fs:") && !p.starts_with("shell:"),
                "{p}"
            );
        }
    }
}
