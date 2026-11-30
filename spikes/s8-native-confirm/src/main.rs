//! Spike S8: high-risk confirmation from the Tauri core (throwaway).
//!
//! The webview may only *start* a high-risk operation by ID. The Rust core shows a native
//! dialog with text that comes from the "engine" (here: a fixed table), never from the webview,
//! then asks for device authentication (Touch ID / password, Windows Hello, polkit).
//! Results are appended as JSON lines to $S8_OUT (default ./s8-results.jsonl).

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Instant;

use robius_authentication::{AndroidText, BiometricStrength, Context, PolicyBuilder, Text, WindowsText};
use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewWindow};
use std::time::Duration;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

/// What the engine would return with CONFIRM_REQUIRED (Engine Spec §4.11).
fn engine_challenge(op: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match op {
        "deploy-production" => Some((
            "Deploy to production",
            "Deploy image sha256:3f2a…91 (commit 8c1d2e4) to PRODUCTION on server web-01.\n\n\
             Changes: 2 migrations (1 destructive: drops column users.legacy_token), 3 env vars.\n\
             Backup taken before migrations: yes.",
            "approve deploying sha256:3f2a…91 to production",
        )),
        "trust-host-key" => Some((
            "Trust new host key",
            "Server web-01 presented a NEW host key:\nED25519 SHA256:vAHgfZdK8m7QVcH1T63nD97+jlVqbBDUjE7MjVuJR0Y\n\
             The previous key will be kept in history.",
            "approve trusting a new host key for web-01",
        )),
        _ => None,
    }
}

#[derive(Serialize)]
struct Outcome {
    operation: String,
    webview_summary_ignored: bool,
    dialog_confirmed: bool,
    dialog_ms: u128,
    device_auth: String,
    device_auth_ms: u128,
    approved: bool,
}

fn record(o: &impl Serialize) {
    let path = std::env::var("S8_OUT").unwrap_or_else(|_| "s8-results.jsonl".into());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{}", serde_json::to_string(o).unwrap_or_default());
    }
}

fn device_auth(reason: &str) -> String {
    let Some(policy) = PolicyBuilder::new()
        .biometrics(Some(BiometricStrength::Strong))
        .password(true) // fall back to the account password when Touch ID isn't available
        .companion(true) // Apple Watch
        .action_ids(["dev.veltrix.confirm-high-risk"]) // polkit action (Linux only)
        .build()
    else {
        return "policy_unsupported".into();
    };
    let text = Text {
        android: AndroidText { title: "VELTRIX", subtitle: None, description: None },
        apple: reason,
        windows: WindowsText::new_truncated("VELTRIX", reason),
    };
    let (tx, rx) = mpsc::channel();
    if let Err(e) = Context::new(()).authenticate(text, &policy, move |r| {
        let _ = tx.send(r);
    }) {
        return format!("prompt_failed: {e:?}");
    }
    match rx.recv() {
        Ok(Ok(())) => "ok".into(),
        Ok(Err(e)) => format!("{e:?}"),
        Err(_) => "no_result".into(),
    }
}

/// At most one high-risk confirmation may be pending; a hostile page can't stack prompts.
static PENDING: AtomicBool = AtomicBool::new(false);
struct PendingGuard;
impl Drop for PendingGuard {
    fn drop(&mut self) {
        PENDING.store(false, Ordering::SeqCst);
    }
}

/// The only high-risk command the webview can call. It can start, never approve.
#[tauri::command]
async fn start_high_risk(app: AppHandle, window: WebviewWindow, operation: String, summary: Option<String>) -> Result<Outcome, String> {
    let (title, text, auth_reason) = engine_challenge(&operation).ok_or("unknown operation")?;
    if PENDING.swap(true, Ordering::SeqCst) {
        record(&serde_json::json!({"operation": operation, "rejected": "CONFIRM_PENDING"}));
        return Err("CONFIRM_PENDING: another confirmation is already open".into());
    }
    let _guard = PendingGuard;
    let _ = window.set_focus();
    let t = Instant::now();
    let confirmed = app
        .dialog()
        .message(text) // engine text; the webview's `summary` is deliberately unused
        .title(title)
        .kind(MessageDialogKind::Warning)
        .parent(&window) // sheet attached to the window: the page behind can't be clicked
        .buttons(MessageDialogButtons::OkCancelCustom(title.to_string(), "Cancel".to_string()))
        .blocking_show();
    let dialog_ms = t.elapsed().as_millis();
    let (auth, auth_ms) = if confirmed {
        let t = Instant::now();
        let a = tauri::async_runtime::spawn_blocking(move || device_auth(auth_reason)).await.unwrap_or_default();
        (a, t.elapsed().as_millis())
    } else {
        ("not_asked".into(), 0)
    };
    let o = Outcome {
        operation,
        webview_summary_ignored: summary.is_some(),
        dialog_confirmed: confirmed,
        dialog_ms,
        approved: confirmed && auth == "ok",
        device_auth: auth,
        device_auth_ms: auth_ms,
    };
    record(&o);
    Ok(o)
}

/// Lets the page log the results of its attack attempts.
#[tauri::command]
fn report(name: String, result: String) {
    #[derive(Serialize)]
    struct R { attack: String, result: String }
    record(&R { attack: name, result });
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![start_high_risk, report])
        .setup(|app| {
            // S8_AUTOSTACK=1: press the stacking-test button automatically (unattended check).
            if std::env::var_os("S8_AUTOSTACK").is_some() {
                let w = app.get_webview_window("main").expect("main window");
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(2));
                    let _ = w.eval("document.getElementById('t4').click()");
                });
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running the S8 spike");
}
