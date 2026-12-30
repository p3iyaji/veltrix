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
//! authenticate to the device, without asking them (UX S-01; E09-05). `update_check` and
//! `update_install` look for and install signed updates ([`updates`]; FR-26, E10-04).

// No console window behind the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod events;
mod guard;
mod links;
mod native;
mod updates;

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

/// Exports a job's log to a file the user picks in the system Save dialog (E22-03):
/// `{"exported": false}` if they cancel, else `logs.export`'s result with `"exported": true`.
/// The page only suggests a file name ([`bridge::log_file_name`]).
#[tauri::command]
async fn export_log(
    bridge: State<'_, AppBridge>,
    job_id: String,
    file_name: String,
) -> Result<Value, CallError> {
    Ok(bridge.export_log(&job_id, &file_name).await?)
}

/// Exports a release's SBOM to a file the user picks in the system Save dialog (E28-01):
/// `{"exported": false}` if they cancel, else `release.sbom.export`'s result with
/// `"exported": true`. The page passes only the project and release ID.
#[tauri::command]
async fn export_sbom(
    bridge: State<'_, AppBridge>,
    project_id: String,
    rid: String,
) -> Result<Value, CallError> {
    Ok(bridge.export_sbom(&project_id, &rid).await?)
}

/// Imports a private key for a server from a file the user picks in the system Open dialog
/// (E25-03): the core reads it and passes it to `server.key.import`, so the page never holds the
/// key. `passphrase` is the page's masked field, for an encrypted key.
#[tauri::command]
async fn import_server_key(
    bridge: State<'_, AppBridge>,
    server_id: String,
    passphrase: Option<String>,
    replace: Option<bool>,
) -> Result<Value, CallError> {
    Ok(bridge
        .import_server_key(&server_id, passphrase.as_deref(), replace.unwrap_or(false))
        .await?)
}

/// Lets the user choose a project folder in the system folder picker (E11-02):
/// `{"path": null}` if they cancel. The page gets no dialog or file-system permission.
#[tauri::command]
async fn pick_folder(bridge: State<'_, AppBridge>) -> Result<Value, CallError> {
    Ok(bridge.pick_folder().await?)
}

/// The event that reports an update's install progress to the page.
const UPDATE_EVENT: &str = "update-progress";

/// What `update_check` found.
#[derive(Debug, Serialize)]
struct UpdateCheck {
    /// Whether this build can update itself (it has the update key).
    configured: bool,
    /// Whether a newer version is offered on the channel.
    available: bool,
    current: String,
    version: Option<String>,
    notes: Option<String>,
    /// When it was published (RFC 3339).
    date: Option<String>,
}

fn update_error(e: impl std::fmt::Display) -> RpcError {
    RpcError::veltrix("UPDATE_FAILED", e.to_string(), serde_json::json!({}))
}

/// An updater for `channel`, or `None` when this build has no update key.
fn updater(
    app: &AppHandle,
    channel: &str,
) -> Result<Option<tauri_plugin_updater::Updater>, RpcError> {
    use tauri_plugin_updater::UpdaterExt;
    let Some(key) = updates::pubkey() else {
        return Ok(None);
    };
    let url = updates::feed_url(channel).ok_or_else(|| {
        RpcError::invalid_params(
            "the channel must be stable or beta",
            &[("/channel".into(), "isn't a channel".into())],
        )
    })?;
    app.updater_builder()
        .pubkey(key)
        .endpoints(vec![url])
        .and_then(|b| b.build())
        .map(Some)
        .map_err(update_error)
}

/// Looks for a newer version on `channel` (`stable` or `beta`) without downloading it.
#[tauri::command]
async fn update_check(app: AppHandle, channel: String) -> Result<UpdateCheck, CallError> {
    let current = app.package_info().version.to_string();
    let Some(updater) = updater(&app, &channel)? else {
        return Ok(UpdateCheck {
            configured: false,
            available: false,
            current,
            version: None,
            notes: None,
            date: None,
        });
    };
    let found = updater.check().await.map_err(update_error)?;
    Ok(match found {
        None => UpdateCheck {
            configured: true,
            available: false,
            current,
            version: None,
            notes: None,
            date: None,
        },
        Some(u) => UpdateCheck {
            configured: true,
            available: true,
            current,
            version: Some(u.version.clone()),
            notes: u.body.clone(),
            // As the feed gives it (RFC 3339).
            date: u
                .raw_json
                .get("pub_date")
                .and_then(Value::as_str)
                .map(str::to_owned),
        },
    })
}

/// Downloads and verifies the update on `channel`, lets the engine finish its jobs and exit,
/// installs the update and restarts the app (Engine Spec §3.7). Progress arrives as
/// `update-progress` events: `downloading` (with bytes), `draining`, `installing`.
#[tauri::command]
async fn update_install(
    app: AppHandle,
    bridge: State<'_, AppBridge>,
    channel: String,
) -> Result<Value, CallError> {
    let Some(updater) = updater(&app, &channel)? else {
        return Err(RpcError::veltrix(
            "UPDATE_NOT_CONFIGURED",
            "this build can't update itself",
            serde_json::json!({}),
        )
        .into());
    };
    let Some(update) = updater.check().await.map_err(update_error)? else {
        return Err(RpcError::veltrix(
            "UPDATE_NONE",
            "there is no newer version on this channel",
            serde_json::json!({}),
        )
        .into());
    };
    let progress = app.clone();
    let mut received = 0u64;
    // The signature is checked against the built-in key before `download` returns.
    let bytes = update
        .download(
            move |chunk, total| {
                received += chunk as u64;
                let _ = progress.emit(UPDATE_EVENT, serde_json::json!({ "stage": "downloading", "received": received, "total": total }));
            },
            || {},
        )
        .await
        .map_err(update_error)?;

    // The engine outlives the app: it finishes its jobs and exits first, so the restarted
    // app starts the new engine.
    let _ = app.emit(UPDATE_EVENT, serde_json::json!({ "stage": "draining" }));
    let running = matches!(
        *app.state::<EngineStatus>().0.lock().map_err(update_error)?,
        Status::Connected { .. }
    );
    if running {
        bridge
            .call(
                "engine.shutdown",
                None,
                serde_json::json!({ "mode": "drain" }),
            )
            .await?;
        loop {
            let now = app
                .state::<EngineStatus>()
                .0
                .lock()
                .map(|s| s.clone())
                .map_err(update_error)?;
            if matches!(now, Status::Stopped | Status::Failed { .. }) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    }

    let _ = app.emit(UPDATE_EVENT, serde_json::json!({ "stage": "installing" }));
    update.install(bytes).map_err(update_error)?;
    app.restart()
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
    let mut builder = tauri::Builder::default()
        // Native dialogs for the core only: the page's capability grants no dialog permission.
        .plugin(tauri_plugin_dialog::init());
    // The updater only in builds with the update key; the page gets no updater permission.
    if updates::pubkey().is_some() {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }
    let result = builder
        .manage(EngineStatus(Mutex::new(Status::Connecting)))
        .invoke_handler(tauri::generate_handler![
            engine_status,
            engine_restart,
            device_auth_status,
            export_audit,
            export_log,
            export_sbom,
            import_server_key,
            pick_folder,
            update_check,
            update_install,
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
        assert!(perms.contains(&"allow-pick-folder"));
        assert!(perms.contains(&"allow-update-check"));
        assert!(perms.contains(&"allow-update-install"));
        for p in &perms {
            assert!(
                !p.starts_with("dialog:")
                    && !p.starts_with("fs:")
                    && !p.starts_with("shell:")
                    && !p.starts_with("updater:"),
                "{p}"
            );
        }
    }
}
