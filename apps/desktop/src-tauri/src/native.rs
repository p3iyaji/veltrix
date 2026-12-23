//! The live halves of the bridge (E04-09): the core's own engine connection, the native
//! confirmation dialog with device authentication, and the e2e test responder.

// With `e2e-confirm`, the native confirmer is built but the test responder is used instead.
#![cfg_attr(feature = "e2e-confirm", allow(dead_code))]

use serde_json::{Map, Value, json};
use tauri::{AppHandle, Manager};
use veltrix_core::client::{ClientError, EngineClient, read_published};
use veltrix_core::ipc::jsonrpc::RpcError;
use veltrix_core::paths::EnginePaths;

use crate::bridge::{Confirmer, Decision, Engine, Prompt};

/// The core's connection for forwarded calls, separate from the supervisor's. Opened on first
/// use and again after the engine restarts. Calls take turns on it.
#[derive(Debug)]
pub struct LiveEngine {
    paths: EnginePaths,
    client_version: String,
    connection: tokio::sync::Mutex<Option<EngineClient>>,
}

impl LiveEngine {
    /// The engine found through `paths`.
    pub fn new(paths: EnginePaths, client_version: impl Into<String>) -> Self {
        Self {
            paths,
            client_version: client_version.into(),
            connection: tokio::sync::Mutex::new(None),
        }
    }
}

fn unavailable(why: impl std::fmt::Display) -> RpcError {
    RpcError::veltrix(
        "ENGINE_UNAVAILABLE",
        format!("the engine isn't connected: {why}"),
        json!({}),
    )
}

impl Engine for LiveEngine {
    async fn request(
        &self,
        method: &str,
        meta: Map<String, Value>,
        input: Value,
    ) -> Result<Value, RpcError> {
        let mut slot = self.connection.lock().await;
        if slot.is_none() {
            let engine = read_published(&self.paths)
                .map_err(unavailable)?
                .ok_or_else(|| unavailable("it isn't running"))?;
            let client = EngineClient::connect(&engine, "desktop", &self.client_version)
                .await
                .map_err(unavailable)?;
            *slot = Some(client);
        }
        let Some(client) = slot.as_mut() else {
            return Err(unavailable("no connection"));
        };
        match client.request(method, meta, input).await {
            Ok(v) => Ok(v),
            Err(ClientError::Refused(e)) => Err(e),
            // The connection is gone or out of step: drop it. Calls are never repeated here;
            // the page decides (idempotency keys make that safe, §4.9).
            Err(e) => {
                *slot = None;
                Err(unavailable(e))
            }
        }
    }
}

/// Native dialogs and device authentication.
#[derive(Debug)]
pub struct NativeConfirmer {
    app: AppHandle,
}

impl NativeConfirmer {
    /// Dialogs on `app`'s main window.
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl Confirmer for NativeConfirmer {
    async fn confirm(&self, prompt: Prompt) -> Decision {
        use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
        let Some(window) = self.app.get_webview_window("main") else {
            return Decision::Declined("no_window");
        };
        // Focus first, then a sheet attached to the window: the page behind can't be used
        // while it is open (spike S8 §3.3).
        let _ = window.set_focus();
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.app
            .dialog()
            .message(prompt.summary.clone())
            .title("Confirm in VELTRIX")
            .kind(MessageDialogKind::Warning)
            .parent(&window)
            .buttons(MessageDialogButtons::OkCancelCustom(
                "Confirm".into(),
                "Cancel".into(),
            ))
            .show(move |ok| {
                let _ = tx.send(ok);
            });
        if !rx.await.unwrap_or(false) {
            return Decision::Declined("dialog");
        }
        if !prompt.device_auth {
            return Decision::Approved;
        }
        let summary = prompt.summary;
        match tauri::async_runtime::spawn_blocking(move || device_auth::authenticate(&summary))
            .await
        {
            Ok(device_auth::Outcome::Passed) => Decision::Approved,
            Ok(device_auth::Outcome::Unsupported(why)) => {
                // "Where supported" (SR-07): e.g. an AppImage without the polkit action.
                eprintln!(
                    "veltrix: device authentication isn't available here ({why}); the confirmation dialog alone was used"
                );
                Decision::Approved
            }
            Ok(device_auth::Outcome::Failed(_)) | Err(_) => Decision::Declined("device_auth"),
        }
    }

    async fn confirm_link(&self, url: &str) -> Decision {
        use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
        let Some(window) = self.app.get_webview_window("main") else {
            return Decision::Declined("no_window");
        };
        let _ = window.set_focus();
        let (tx, rx) = tokio::sync::oneshot::channel();
        // The whole URL, as checked: the user sees exactly where the browser will go.
        self.app
            .dialog()
            .message(format!(
                "VELTRIX will open this address in your browser:\n\n{url}"
            ))
            .title("Open in your browser?")
            .kind(MessageDialogKind::Info)
            .parent(&window)
            .buttons(MessageDialogButtons::OkCancelCustom(
                "Open".into(),
                "Cancel".into(),
            ))
            .show(move |ok| {
                let _ = tx.send(ok);
            });
        if rx.await.unwrap_or(false) {
            Decision::Approved
        } else {
            Decision::Declined("dialog")
        }
    }

    async fn choose_save_path(&self, file_name: &str) -> Option<std::path::PathBuf> {
        use tauri_plugin_dialog::DialogExt;
        let window = self.app.get_webview_window("main")?;
        let _ = window.set_focus();
        let (tx, rx) = tokio::sync::oneshot::channel();
        // The system Save dialog asks before replacing a file; the engine never overwrites one
        // anyway (AUDIT_EXPORT_FAILED).
        self.app
            .dialog()
            .file()
            .set_title("Export the audit log")
            .set_file_name(file_name)
            .add_filter("JSON Lines", &["jsonl"])
            .set_parent(&window)
            .save_file(move |path| {
                let _ = tx.send(path);
            });
        rx.await.ok().flatten().and_then(|p| p.into_path().ok())
    }

    async fn choose_key_file(&self) -> Option<std::path::PathBuf> {
        use tauri_plugin_dialog::DialogExt;
        let window = self.app.get_webview_window("main")?;
        let _ = window.set_focus();
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.app
            .dialog()
            .file()
            .set_title("Choose the server's private key")
            .set_parent(&window)
            .pick_file(move |path| {
                let _ = tx.send(path);
            });
        rx.await.ok().flatten().and_then(|p| p.into_path().ok())
    }

    async fn choose_folder(&self) -> Option<std::path::PathBuf> {
        use tauri_plugin_dialog::DialogExt;
        let window = self.app.get_webview_window("main")?;
        let _ = window.set_focus();
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.app
            .dialog()
            .file()
            .set_title("Choose your project's folder")
            .set_parent(&window)
            .pick_folder(move |path| {
                let _ = tx.send(path);
            });
        rx.await.ok().flatten().and_then(|p| p.into_path().ok())
    }
}

/// Device authentication through `robius-authentication` (SR-07, spike S8), behind this
/// module so it can be replaced by direct OS bindings.
pub mod device_auth {
    use robius_authentication::{
        AndroidText, BiometricStrength, Context, Error, PolicyBuilder, Text, WindowsText,
    };

    /// The polkit action installed by the Linux packages (E10-03).
    pub const POLKIT_ACTION: &str = "dev.veltrix.confirm-high-risk";

    /// How device authentication went.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Outcome {
        /// The user authenticated.
        Passed,
        /// This device can't authenticate the user (no method set up, or no polkit action).
        Unsupported(String),
        /// The user cancelled or failed.
        Failed(String),
    }

    /// Whether `e` means "this device can't do it" rather than "the user didn't".
    pub fn is_unsupported(e: &Error) -> bool {
        matches!(
            e,
            Error::Unavailable | Error::NotConfigured | Error::PasscodeNotSet
        )
    }

    /// Asks the OS to authenticate the user for `summary`. Blocks until answered.
    pub fn authenticate(summary: &str) -> Outcome {
        let Some(policy) = PolicyBuilder::new()
            .biometrics(Some(BiometricStrength::Strong))
            .password(true)
            .companion(true)
            .action_ids([POLKIT_ACTION])
            .build()
        else {
            return Outcome::Unsupported("no authentication policy on this OS".into());
        };
        // macOS shows "VELTRIX is trying to <reason>".
        let reason = format!("confirm: {summary}");
        let text = Text {
            android: AndroidText {
                title: "VELTRIX",
                subtitle: None,
                description: None,
            },
            apple: &reason,
            windows: WindowsText::new_truncated("VELTRIX", &reason),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let result = Context::new(()).authenticate(text, &policy, move |r| {
            let _ = tx.send(r);
        });
        let answer = match result {
            Ok(()) => rx.recv().unwrap_or(Err(Error::Unknown)),
            Err(e) => Err(e),
        };
        match answer {
            Ok(()) => Outcome::Passed,
            Err(e) if is_unsupported(&e) => Outcome::Unsupported(e.to_string()),
            Err(e) => Outcome::Failed(e.to_string()),
        }
    }

    /// Whether this device can authenticate the user, found without asking them (UX S-01,
    /// E09-05): the onboarding screen says whether high-risk confirmations will ask for it.
    #[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
    pub struct Support {
        /// `true` when the OS has a way to authenticate the user set up.
        pub supported: bool,
        /// `local_authentication` (macOS), `windows_hello` or `polkit`; `none` elsewhere.
        pub method: &'static str,
        /// Why it isn't supported, in the OS's terms (for Diagnostics); empty when supported.
        pub reason: String,
    }

    fn support(supported: bool, method: &'static str, reason: impl Into<String>) -> Support {
        Support {
            supported,
            method,
            reason: if supported {
                String::new()
            } else {
                reason.into()
            },
        }
    }

    /// Asks LocalAuthentication whether Touch ID or the Mac's password can be used, which
    /// shows nothing to the user.
    #[cfg(target_os = "macos")]
    #[allow(unsafe_code)] // One LocalAuthentication call; SAFETY comment below.
    pub fn support_now() -> Support {
        use objc2_local_authentication::{LAContext, LAPolicy};
        // SAFETY: LAContext's methods are declared unsafe only because they're Objective-C
        // calls; this one makes a fresh context, used once on this thread, and asks whether a
        // policy can be evaluated, which shows no UI and changes nothing.
        let result = unsafe {
            LAContext::new().canEvaluatePolicy_error(LAPolicy::DeviceOwnerAuthentication)
        };
        match result {
            Ok(()) => support(true, "local_authentication", ""),
            Err(e) => support(false, "local_authentication", format!("{e:?}")),
        }
    }

    /// Asks Windows Hello whether it is set up (`UserConsentVerifier::CheckAvailabilityAsync`),
    /// which shows nothing to the user.
    #[cfg(windows)]
    pub fn support_now() -> Support {
        use windows::Security::Credentials::UI::{
            UserConsentVerifier, UserConsentVerifierAvailability as A,
        };
        match UserConsentVerifier::CheckAvailabilityAsync().and_then(|op| op.get()) {
            Ok(a) if a == A::Available => support(true, "windows_hello", ""),
            Ok(a) => support(false, "windows_hello", format!("Windows Hello: {a:?}")),
            Err(e) => support(false, "windows_hello", e.to_string()),
        }
    }

    /// Where the Linux packages install VELTRIX's polkit action (E10-03).
    #[cfg(all(unix, not(target_os = "macos")))]
    pub const POLKIT_ACTION_FILE: &str =
        "/usr/share/polkit-1/actions/dev.veltrix.confirm-high-risk.policy";

    /// On Linux, device authentication works when the package installed the polkit action;
    /// AppImage builds have none (Engine Spec §4.11).
    #[cfg(all(unix, not(target_os = "macos")))]
    pub fn support_now() -> Support {
        if std::path::Path::new(POLKIT_ACTION_FILE).is_file() {
            support(true, "polkit", "")
        } else {
            support(false, "polkit", "the VELTRIX polkit action isn't installed")
        }
    }

    #[cfg(not(any(unix, windows)))]
    pub fn support_now() -> Support {
        support(false, "none", "no device authentication on this OS")
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_missing_capability_counts_as_unsupported() {
            assert!(is_unsupported(&Error::Unavailable));
            assert!(is_unsupported(&Error::NotConfigured));
            for e in [
                Error::UserCanceled,
                Error::Authentication,
                Error::Exhausted,
                Error::SystemCanceled,
                Error::Unknown,
            ] {
                assert!(!is_unsupported(&e), "{e}");
            }
        }

        #[test]
        fn support_is_checked_without_asking() {
            // Runs on every CI OS; it must answer without showing anything.
            let s = support_now();
            assert_eq!(s.supported, s.reason.is_empty(), "{s:?}");
            let expected = if cfg!(target_os = "macos") {
                "local_authentication"
            } else if cfg!(windows) {
                "windows_hello"
            } else {
                "polkit"
            };
            assert_eq!(s.method, expected);
            #[cfg(all(unix, not(target_os = "macos")))]
            assert!(POLKIT_ACTION_FILE.ends_with(&format!("/{POLKIT_ACTION}.policy")));
        }
    }
}

/// The e2e test responder (feature `e2e-confirm`): no dialogs, the answer comes from
/// `VELTRIX_E2E_CONFIRM` (`approve`; anything else declines).
#[cfg(feature = "e2e-confirm")]
#[derive(Debug, Default)]
pub struct TestResponder;

#[cfg(feature = "e2e-confirm")]
impl Confirmer for TestResponder {
    async fn confirm(&self, prompt: Prompt) -> Decision {
        eprintln!(
            "veltrix e2e-confirm: {} (device auth: {})",
            prompt.summary, prompt.device_auth
        );
        match std::env::var("VELTRIX_E2E_CONFIRM").as_deref() {
            Ok("approve") => Decision::Approved,
            _ => Decision::Declined("dialog"),
        }
    }

    async fn confirm_link(&self, url: &str) -> Decision {
        eprintln!("veltrix e2e-confirm: open {url}");
        match std::env::var("VELTRIX_E2E_CONFIRM").as_deref() {
            Ok("approve") => Decision::Approved,
            _ => Decision::Declined("dialog"),
        }
    }

    async fn choose_folder(&self) -> Option<std::path::PathBuf> {
        eprintln!("veltrix e2e-confirm: choose a folder");
        std::env::var_os("VELTRIX_E2E_FOLDER").map(std::path::PathBuf::from)
    }

    async fn choose_key_file(&self) -> Option<std::path::PathBuf> {
        eprintln!("veltrix e2e-confirm: choose a key file");
        std::env::var_os("VELTRIX_E2E_KEY_FILE").map(std::path::PathBuf::from)
    }

    async fn choose_save_path(&self, file_name: &str) -> Option<std::path::PathBuf> {
        eprintln!("veltrix e2e-confirm: save {file_name}");
        match std::env::var("VELTRIX_E2E_CONFIRM").as_deref() {
            Ok("approve") => Some(std::env::temp_dir().join(file_name)),
            _ => None,
        }
    }
}
