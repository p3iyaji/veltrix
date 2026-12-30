//! The webview's way to the engine, through the Tauri core (Engine Spec §4.11; backlog E04-09).
//!
//! The webview calls `engine_call(method, input, meta)`. The core forwards it over its own
//! engine connection as the `desktop` client, with two exceptions:
//!
//! - **`approval.*` (except the read-only `approval.list`, E24-02) and `engine.hello` are never
//!   forwarded.** Only the core answers confirmations, so a compromised page can start a
//!   production deployment but never approve one. `meta.confirmation_token` from the page is dropped. Nor are `events.*`: the page
//!   subscribes through [`crate::events`], whose connection reads events.
//! - **`CONFIRM_REQUIRED` is handled here.** The core shows the engine's summary in a native
//!   dialog (a sheet on the focused main window), asks for device authentication for
//!   `high-risk` operations unless the engine's challenge says the user turned it off
//!   (`details.device_auth: false`, E09-06; absent means ask), then confirms the challenge and
//!   repeats the call with the token.
//!   The page sees only the final result, or `CONFIRM_DECLINED`; never a challenge ID or token.
//!   `secret-write` confirmations get the same dialog without device authentication (owner
//!   decision, 2026-11-30).
//!
//! **Against prompt flooding** (threat T-IPC-6, spike S8): one confirmation at a time (a second
//! one is `CONFIRM_PENDING`), and after [`MAX_CANCELS`] cancellations within [`CANCEL_WINDOW`]
//! new ones are refused for [`COOLDOWN`] (`CONFIRM_COOLDOWN`).

use std::collections::VecDeque;
use std::future::Future;
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{Map, Value, json};
use tokio::time::Instant;
use veltrix_core::ipc::jsonrpc::RpcError;
use veltrix_core::registry::{self, OperationClass};

/// Cancellations that start the cooldown…
pub const MAX_CANCELS: usize = 3;
/// …when they happen within this time.
pub const CANCEL_WINDOW: Duration = Duration::from_secs(120);
/// How long new confirmations are refused after that.
pub const COOLDOWN: Duration = Duration::from_secs(60);

/// The engine, as the core reaches it.
pub trait Engine: Send + Sync {
    /// Calls `method` with `meta` and `input` (adding an `operation_id` if `meta` has none).
    fn request(
        &self,
        method: &str,
        meta: Map<String, Value>,
        input: Value,
    ) -> impl Future<Output = Result<Value, RpcError>> + Send;
}

/// What the user is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    /// The engine's summary of the action. The only text shown; never the page's.
    pub summary: String,
    /// Whether device authentication follows the dialog (`high-risk`).
    pub device_auth: bool,
}

/// The user's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Confirmed (and authenticated, where asked and supported).
    Approved,
    /// Not confirmed: `"dialog"` (cancelled), `"device_auth"` (failed or cancelled) or
    /// `"no_window"`.
    Declined(&'static str),
}

/// Asks the user: native dialogs, or the e2e test responder.
pub trait Confirmer: Send + Sync {
    /// Shows `prompt` and waits for the answer.
    fn confirm(&self, prompt: Prompt) -> impl Future<Output = Decision> + Send;

    /// Asks whether to open `url` in the browser, showing it in full ([`crate::links`]).
    fn confirm_link(&self, url: &str) -> impl Future<Output = Decision> + Send;

    /// Shows the system Save dialog, suggesting `file_name`; the chosen path, or `None` if the
    /// user cancelled (E09-11).
    fn choose_save_path(
        &self,
        file_name: &str,
    ) -> impl Future<Output = Option<std::path::PathBuf>> + Send;

    /// Shows the system folder picker; the chosen folder, or `None` if the user cancelled
    /// (E11-02).
    fn choose_folder(&self) -> impl Future<Output = Option<std::path::PathBuf>> + Send;

    /// Shows the system Open dialog for a private key file; the chosen file, or `None` if the
    /// user cancelled (E25-03).
    fn choose_key_file(&self) -> impl Future<Output = Option<std::path::PathBuf>> + Send;
}

/// The longest key file read (`serverkeys::MAX_KEY_FILE` in the engine).
pub const MAX_KEY_FILE: u64 = 64 * 1024;

/// Reads a private key file the user chose: at most [`MAX_KEY_FILE`] bytes of text.
fn read_key_file(path: &std::path::Path) -> Result<zeroize::Zeroizing<String>, RpcError> {
    let refuse = |why: String| RpcError::veltrix("SSH_KEY_REFUSED", why, json!({}));
    let meta =
        std::fs::metadata(path).map_err(|e| refuse(format!("the file can't be read: {e}")))?;
    if !meta.is_file() || meta.len() > MAX_KEY_FILE {
        return Err(refuse("that file is too large to be a private key".into()));
    }
    let bytes = zeroize::Zeroizing::new(
        std::fs::read(path).map_err(|e| refuse(format!("the file can't be read: {e}")))?,
    );
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| refuse("that file isn't a private key VELTRIX can read".into()))?;
    Ok(zeroize::Zeroizing::new(text.to_owned()))
}

/// The file name the page may suggest for an export: letters, digits, `.`, `-` and `_`, ending
/// in `.jsonl`; anything else becomes `veltrix-audit.jsonl`.
pub fn export_file_name(suggested: &str) -> String {
    let ok = !suggested.is_empty()
        && suggested.len() <= 100
        && suggested.ends_with(".jsonl")
        && !suggested.starts_with('.')
        && suggested
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_');
    if ok {
        suggested.to_owned()
    } else {
        "veltrix-audit.jsonl".to_owned()
    }
}

/// The file name the Save dialog suggests for a job's log: the page's suggestion if it's a
/// plain name ending in `.log` (letters, digits, `.`, `-`, `_`), else `veltrix-job.log`.
/// A release's SBOM file name: `veltrix-sbom-<rid>.cdx.json` when `rid` is a release ID (digits,
/// hex and `-`), else a plain default.
pub fn sbom_file_name(rid: &str) -> String {
    let ok = !rid.is_empty()
        && rid.len() <= 80
        && rid.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    if ok {
        format!("veltrix-sbom-{rid}.cdx.json")
    } else {
        "veltrix-sbom.cdx.json".to_owned()
    }
}

pub fn log_file_name(suggested: &str) -> String {
    let ok = !suggested.is_empty()
        && suggested.len() <= 100
        && suggested.ends_with(".log")
        && !suggested.starts_with('.')
        && suggested
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_');
    if ok {
        suggested.to_owned()
    } else {
        "veltrix-job.log".to_owned()
    }
}

#[derive(Debug, Default)]
struct GateState {
    pending: bool,
    cancels: VecDeque<Instant>,
    cooldown_until: Option<Instant>,
}

/// One confirmation at a time, and the cooldown after repeated cancellations.
#[derive(Debug, Default)]
pub struct Gate(Mutex<GateState>);

/// Holds the gate while a confirmation is shown.
#[derive(Debug)]
pub struct Pending<'a>(&'a Gate);

impl Drop for Pending<'_> {
    fn drop(&mut self) {
        self.0.state().pending = false;
    }
}

impl Gate {
    fn state(&self) -> std::sync::MutexGuard<'_, GateState> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// `Err` while cooling down.
    pub fn check_cooldown(&self) -> Result<(), RpcError> {
        let mut s = self.state();
        match s.cooldown_until {
            Some(until) if Instant::now() < until => {
                let seconds = (until - Instant::now()).as_secs().max(1);
                Err(RpcError::veltrix(
                    "CONFIRM_COOLDOWN",
                    "several confirmations were cancelled; new ones are paused for a minute",
                    json!({ "retry_after_seconds": seconds }),
                ))
            }
            Some(_) => {
                s.cooldown_until = None;
                Ok(())
            }
            None => Ok(()),
        }
    }

    /// Starts a confirmation, unless one is open or the gate is cooling down.
    pub fn begin(&self) -> Result<Pending<'_>, RpcError> {
        self.check_cooldown()?;
        let mut s = self.state();
        if s.pending {
            return Err(RpcError::veltrix(
                "CONFIRM_PENDING",
                "another confirmation is already open",
                json!({}),
            ));
        }
        s.pending = true;
        Ok(Pending(self))
    }

    /// Counts a cancellation; the third within [`CANCEL_WINDOW`] starts the cooldown.
    pub fn cancelled(&self) {
        let now = Instant::now();
        let mut s = self.state();
        while s.cancels.front().is_some_and(|t| now - *t > CANCEL_WINDOW) {
            s.cancels.pop_front();
        }
        s.cancels.push_back(now);
        if s.cancels.len() >= MAX_CANCELS {
            s.cancels.clear();
            s.cooldown_until = Some(now + COOLDOWN);
        }
    }
}

/// The bridge: an engine connection, a way to ask the user, and the gate.
#[derive(Debug)]
pub struct Bridge<E, C> {
    engine: E,
    confirmer: C,
    gate: Gate,
}

/// Methods the page may never call: confirmations belong to the core, and the core does the
/// handshake. `audit.export`, `logs.export` and `release.sbom.export` write where the system
/// Save dialog says, so only the core's `export_audit`, `export_log` and `export_sbom` call them:
/// the page never names a path (E22-03, E28-01).
fn reserved(method: &str) -> bool {
    // `events.*` would subscribe the call connection, which doesn't read events: the page
    // subscribes through `events_subscribe` ([`crate::events`]).
    // `approval.confirm` / `approval.reject` answer native confirmations, so only the core
    // calls them; `approval.list` (the queue, E24-02) only reads.
    (method.starts_with("approval.") && method != "approval.list")
        || method.starts_with("events.")
        || method == veltrix_core::ipc::handshake::HELLO
        || method == "audit.export"
        || method == "logs.export"
        || method == "release.sbom.export"
        // The core reads the key file the user picked, so the page never holds the key.
        || method == "server.key.import"
}

/// Device authentication is asked for `high-risk` operations only (SR-07).
fn needs_device_auth(class: Option<OperationClass>) -> bool {
    class == Some(OperationClass::HighRisk)
}

fn error_code(e: &RpcError) -> &str {
    e.data
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn declined(reason: &str) -> RpcError {
    RpcError::veltrix(
        "CONFIRM_DECLINED",
        "the action was not confirmed",
        json!({ "reason": reason }),
    )
}

impl<E: Engine, C: Confirmer> Bridge<E, C> {
    /// A bridge to `engine` that asks the user through `confirmer`.
    pub fn new(engine: E, confirmer: C) -> Self {
        Self {
            engine,
            confirmer,
            gate: Gate::default(),
        }
    }

    /// Forwards a call from the page (see the module docs).
    pub async fn call(
        &self,
        method: &str,
        meta: Option<Map<String, Value>>,
        input: Value,
    ) -> Result<Value, RpcError> {
        if reserved(method) {
            return Err(RpcError::unknown_method(method));
        }
        self.forward(method, meta, input).await
    }

    /// A call the core makes itself, reserved methods included (with the same confirmations).
    async fn forward(
        &self,
        method: &str,
        meta: Option<Map<String, Value>>,
        input: Value,
    ) -> Result<Value, RpcError> {
        let mut meta = meta.unwrap_or_default();
        meta.remove("confirmation_token");
        if !meta.contains_key("operation_id") {
            let id = veltrix_core::ipc::secret::uuid_v7()
                .map_err(|e| RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({})))?;
            meta.insert("operation_id".into(), Value::String(id));
        }
        let class = registry::find(method).map(|op| op.class);
        if class == Some(OperationClass::HighRisk) {
            self.gate.check_cooldown()?;
        }

        let challenge = match self
            .engine
            .request(method, meta.clone(), input.clone())
            .await
        {
            Err(e) if error_code(&e) == "CONFIRM_REQUIRED" => e,
            other => return other,
        };
        let details = challenge.data.get("details").cloned().unwrap_or_default();
        let (Some(challenge_id), Some(summary)) = (
            details.get("challenge_id").and_then(Value::as_str),
            details.get("summary").and_then(Value::as_str),
        ) else {
            return Err(RpcError::veltrix(
                "ENGINE_INTERNAL",
                "the engine asked for confirmation without a challenge",
                json!({}),
            ));
        };
        let ids = json!({ "challenge_id": challenge_id });

        let pending = match self.gate.begin() {
            Ok(p) => p,
            Err(e) => {
                self.reject(&ids).await;
                return Err(e);
            }
        };
        let decision = self
            .confirmer
            .confirm(Prompt {
                summary: summary.to_owned(),
                device_auth: needs_device_auth(class)
                    && details.get("device_auth").and_then(Value::as_bool) != Some(false),
            })
            .await;
        if let Decision::Declined(reason) = decision {
            self.gate.cancelled();
            drop(pending);
            self.reject(&ids).await;
            return Err(declined(reason));
        }
        let confirmed = self
            .engine
            .request("approval.confirm", Map::new(), ids)
            .await;
        drop(pending);
        let token = confirmed?
            .get("confirmation_token")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| {
                RpcError::veltrix(
                    "ENGINE_INTERNAL",
                    "approval.confirm returned no token",
                    json!({}),
                )
            })?;
        meta.insert("confirmation_token".into(), Value::String(token));
        self.engine.request(method, meta, input).await
    }

    /// Opens a link from the page in the browser, after the user has seen it in full and
    /// chosen to (see [`crate::links`]). The dialog takes its turn at the gate, so a page can't
    /// flood the user with links either; a cancelled one counts towards the cooldown.
    /// `{"opened": false}` when the user cancels.
    pub async fn open_link(
        &self,
        raw: &str,
        open: impl FnOnce(&str) -> std::io::Result<()>,
    ) -> Result<Value, RpcError> {
        let url = crate::links::checked(raw)?;
        let pending = self.gate.begin()?;
        let decision = self.confirmer.confirm_link(url.as_str()).await;
        if let Decision::Declined(_) = decision {
            self.gate.cancelled();
            return Ok(json!({ "opened": false }));
        }
        drop(pending);
        open(url.as_str()).map_err(|e| {
            RpcError::veltrix(
                "LINK_OPEN_FAILED",
                format!("the browser couldn't be opened: {e}"),
                json!({}),
            )
        })?;
        Ok(json!({ "opened": true }))
    }

    /// Exports the audit log to a file the user picks in the system Save dialog (E09-11). The
    /// page never names the path: it only suggests a file name. The dialog takes its turn at
    /// the gate like a confirmation. `{"exported": false}` when the user cancels; otherwise
    /// `audit.export`'s result with `"exported": true`.
    pub async fn export_audit(&self, suggested: &str) -> Result<Value, RpcError> {
        let pending = self.gate.begin()?;
        let path = self
            .confirmer
            .choose_save_path(&export_file_name(suggested))
            .await;
        drop(pending);
        let Some(path) = path else {
            return Ok(json!({ "exported": false }));
        };
        let mut result = self
            .forward(
                "audit.export",
                None,
                json!({ "path": path.to_string_lossy() }),
            )
            .await?;
        if let Some(o) = result.as_object_mut() {
            o.insert("exported".into(), Value::Bool(true));
        }
        Ok(result)
    }

    /// Exports job `job_id`'s log to a file the user picks in the system Save dialog (E22-03;
    /// owner decision 2026-12-20), like the audit export: the page only suggests a name.
    /// `{"exported": false}` when the user cancels; otherwise `logs.export`'s result with
    /// `"exported": true`.
    pub async fn export_log(&self, job_id: &str, suggested: &str) -> Result<Value, RpcError> {
        let pending = self.gate.begin()?;
        let path = self
            .confirmer
            .choose_save_path(&log_file_name(suggested))
            .await;
        drop(pending);
        let Some(path) = path else {
            return Ok(json!({ "exported": false }));
        };
        let mut result = self
            .forward(
                "logs.export",
                None,
                json!({ "job_id": job_id, "path": path.to_string_lossy() }),
            )
            .await?;
        if let Some(o) = result.as_object_mut() {
            o.insert("exported".into(), Value::Bool(true));
        }
        Ok(result)
    }

    /// Exports release `rid`'s SBOM of project `project_id` to a file the user picks in the
    /// system Save dialog (E28-01, owner decision 2026-12-29), like the log export.
    /// `{"exported": false}` when they cancel; otherwise `release.sbom.export`'s result with
    /// `"exported": true`.
    pub async fn export_sbom(&self, project_id: &str, rid: &str) -> Result<Value, RpcError> {
        let pending = self.gate.begin()?;
        let path = self.confirmer.choose_save_path(&sbom_file_name(rid)).await;
        drop(pending);
        let Some(path) = path else {
            return Ok(json!({ "exported": false }));
        };
        let mut meta = Map::new();
        meta.insert("project_id".into(), Value::String(project_id.to_owned()));
        let mut result = self
            .forward(
                "release.sbom.export",
                Some(meta),
                json!({ "rid": rid, "path": path.to_string_lossy() }),
            )
            .await?;
        if let Some(o) = result.as_object_mut() {
            o.insert("exported".into(), Value::Bool(true));
        }
        Ok(result)
    }

    /// Imports a private key for `server_id` from a file the user picks in the system Open
    /// dialog (E25-03): the core reads it and passes it to `server.key.import`, so the page never
    /// holds the key. `passphrase` (for an encrypted key) comes from the page's masked field.
    /// `{"imported": false}` when they cancel.
    pub async fn import_server_key(
        &self,
        server_id: &str,
        passphrase: Option<&str>,
        replace: bool,
    ) -> Result<Value, RpcError> {
        let pending = self.gate.begin()?;
        let path = self.confirmer.choose_key_file().await;
        drop(pending);
        let Some(path) = path else {
            return Ok(json!({ "imported": false }));
        };
        let text = read_key_file(&path)?;
        let mut input =
            json!({ "server_id": server_id, "private_key": text.as_str(), "replace": replace });
        if let Some(p) = passphrase.filter(|p| !p.is_empty()) {
            input["passphrase"] = json!(p);
        }
        let mut result = self.forward("server.key.import", None, input).await?;
        if let Some(o) = result.as_object_mut() {
            o.insert("imported".into(), Value::Bool(true));
        }
        Ok(result)
    }

    /// Lets the user choose a folder in the system folder picker (E11-02; owner decision
    /// 2026-12-09), so the page needs no file-system or dialog permission: `{"path": null}` when
    /// they cancel. The picker takes its turn at the gate like a confirmation.
    pub async fn pick_folder(&self) -> Result<Value, RpcError> {
        let pending = self.gate.begin()?;
        let path = self.confirmer.choose_folder().await;
        drop(pending);
        Ok(json!({ "path": path.map(|p| p.to_string_lossy().into_owned()) }))
    }

    /// Closes a challenge that won't be confirmed. Best effort: it expires anyway.
    async fn reject(&self, ids: &Value) {
        let _ = self
            .engine
            .request("approval.reject", Map::new(), ids.clone())
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::Mutex as StdMutex;

    /// One request the fake engine received: method, meta, input.
    type Request = (String, Map<String, Value>, Value);
    type Setup = (
        Bridge<Arc<FakeEngine>, Arc<Responder>>,
        Arc<FakeEngine>,
        Arc<Responder>,
    );

    /// An engine that needs confirmation for `risky.*` (a copy of the engine's rules, enough
    /// to drive the bridge) and records every request.
    #[derive(Default)]
    struct FakeEngine {
        log: StdMutex<Vec<Request>>,
        issued: StdMutex<u32>,
        /// `details.device_auth` in challenges; left out when `None`.
        device_auth: StdMutex<Option<bool>>,
    }

    impl FakeEngine {
        fn methods(&self) -> Vec<String> {
            self.log
                .lock()
                .unwrap()
                .iter()
                .map(|r| r.0.clone())
                .collect()
        }
    }

    impl Engine for Arc<FakeEngine> {
        async fn request(
            &self,
            method: &str,
            meta: Map<String, Value>,
            input: Value,
        ) -> Result<Value, RpcError> {
            self.log
                .lock()
                .unwrap()
                .push((method.to_owned(), meta.clone(), input.clone()));
            match method {
                "approval.confirm" => Ok(json!({ "confirmation_token": "tok", "expires_at": "t" })),
                "approval.reject" => Ok(json!({})),
                // A high-risk operation by class in the registry would do; none is registered
                // yet, so the fake decides by method.
                m if m.starts_with("risky.") || m == "settings.security.set" => {
                    if meta.get("confirmation_token").and_then(Value::as_str) == Some("tok") {
                        Ok(json!({ "ran": m }))
                    } else {
                        let mut n = self.issued.lock().unwrap();
                        *n += 1;
                        let mut details = json!({ "challenge_id": format!("c-{n}"),
                                    "summary": "Deploy sha256:3f2a to production",
                                    "binds": {}, "expires_at": "t" });
                        if let Some(on) = *self.device_auth.lock().unwrap() {
                            details["device_auth"] = json!(on);
                        }
                        Err(RpcError::veltrix(
                            "CONFIRM_REQUIRED",
                            "needs confirmation",
                            details,
                        ))
                    }
                }
                m => Ok(json!({ "ran": m })),
            }
        }
    }

    /// Answers with a fixed decision and records the prompts it was shown.
    struct Responder {
        answer: Decision,
        prompts: StdMutex<Vec<Prompt>>,
        links: StdMutex<Vec<String>>,
        /// What the Save dialog was asked to suggest, and what it answers.
        saves: StdMutex<Vec<String>>,
        save_to: Option<std::path::PathBuf>,
        /// Holds the dialog open until notified.
        hold: Option<Arc<tokio::sync::Notify>>,
    }

    impl Responder {
        fn new(answer: Decision) -> Self {
            Self {
                answer,
                prompts: StdMutex::new(Vec::new()),
                links: StdMutex::new(Vec::new()),
                saves: StdMutex::new(Vec::new()),
                save_to: None,
                hold: None,
            }
        }
    }

    impl Confirmer for Arc<Responder> {
        async fn confirm(&self, prompt: Prompt) -> Decision {
            self.prompts.lock().unwrap().push(prompt);
            if let Some(hold) = &self.hold {
                hold.notified().await;
            }
            self.answer.clone()
        }

        async fn confirm_link(&self, url: &str) -> Decision {
            self.links.lock().unwrap().push(url.to_owned());
            if let Some(hold) = &self.hold {
                hold.notified().await;
            }
            self.answer.clone()
        }

        async fn choose_save_path(&self, file_name: &str) -> Option<std::path::PathBuf> {
            self.saves.lock().unwrap().push(file_name.to_owned());
            self.save_to.clone()
        }

        async fn choose_folder(&self) -> Option<std::path::PathBuf> {
            self.save_to.clone()
        }

        async fn choose_key_file(&self) -> Option<std::path::PathBuf> {
            self.save_to.clone()
        }
    }

    fn bridge(answer: Decision) -> Setup {
        let engine = Arc::new(FakeEngine::default());
        let responder = Arc::new(Responder::new(answer));
        (
            Bridge::new(Arc::clone(&engine), Arc::clone(&responder)),
            engine,
            responder,
        )
    }

    #[tokio::test]
    async fn ordinary_calls_are_forwarded_with_an_operation_id() {
        let (b, engine, responder) = bridge(Decision::Approved);
        let r = b.call("engine.status", None, json!({})).await.unwrap();
        assert_eq!(r, json!({ "ran": "engine.status" }));
        let log = engine.log.lock().unwrap();
        assert!(log[0].1["operation_id"].is_string());
        assert!(responder.prompts.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn the_page_can_never_confirm_or_bring_a_token() {
        let (b, engine, _) = bridge(Decision::Approved);
        for m in [
            "approval.confirm",
            "approval.reject",
            "engine.hello",
            "events.subscribe",
        ] {
            let e = b
                .call(m, None, json!({ "challenge_id": "c-1" }))
                .await
                .unwrap_err();
            assert_eq!(error_code(&e), "PROTOCOL_UNKNOWN_METHOD", "{m}");
        }
        assert!(engine.methods().is_empty(), "nothing reached the engine");
        // The queue only reads, so it goes through (E24-02).
        b.call("approval.list", None, json!({})).await.unwrap();
        assert_eq!(engine.methods(), ["approval.list"]);

        // A token the page made up is dropped, so the engine asks for confirmation.
        let (b, engine, responder) = bridge(Decision::Declined("dialog"));
        let mut meta = Map::new();
        meta.insert("confirmation_token".into(), json!("tok"));
        let e = b
            .call("risky.deploy", Some(meta), json!({}))
            .await
            .unwrap_err();
        assert_eq!(error_code(&e), "CONFIRM_DECLINED");
        assert!(
            engine.log.lock().unwrap()[0]
                .1
                .get("confirmation_token")
                .is_none()
        );
        assert_eq!(responder.prompts.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn an_approved_confirmation_repeats_the_call_with_the_token() {
        let (b, engine, responder) = bridge(Decision::Approved);
        let r = b
            .call("risky.deploy", None, json!({ "env": "prod" }))
            .await
            .unwrap();
        assert_eq!(r, json!({ "ran": "risky.deploy" }));
        assert_eq!(
            engine.methods(),
            ["risky.deploy", "approval.confirm", "risky.deploy"]
        );
        let log = engine.log.lock().unwrap();
        assert_eq!(log[1].2, json!({ "challenge_id": "c-1" }));
        assert_eq!(log[2].1["confirmation_token"], "tok");
        // The same operation, input and ID the first time and the second.
        assert_eq!(log[0].1["operation_id"], log[2].1["operation_id"]);
        assert_eq!(log[0].2, log[2].2);
        // The engine's text is what the user saw.
        let prompts = responder.prompts.lock().unwrap();
        assert_eq!(prompts[0].summary, "Deploy sha256:3f2a to production");
        // Not registered as high-risk, so no device authentication (secret-write path).
        assert!(!prompts[0].device_auth);
    }

    #[test]
    fn device_authentication_is_for_high_risk_only() {
        assert!(needs_device_auth(Some(OperationClass::HighRisk)));
        assert!(!needs_device_auth(Some(OperationClass::SecretWrite)));
        assert!(!needs_device_auth(None));
    }

    #[tokio::test]
    async fn device_authentication_follows_the_engine_and_is_asked_when_unsaid() {
        // settings.security.set is registered high-risk.
        for (said, asked) in [(None, true), (Some(true), true), (Some(false), false)] {
            let (b, engine, responder) = bridge(Decision::Approved);
            *engine.device_auth.lock().unwrap() = said;
            b.call(
                "settings.security.set",
                None,
                json!({ "device_auth": false }),
            )
            .await
            .unwrap();
            let prompts = responder.prompts.lock().unwrap();
            assert_eq!(prompts[0].device_auth, asked, "{said:?}");
        }
    }

    #[tokio::test]
    async fn a_declined_confirmation_rejects_the_challenge() {
        let (b, engine, _) = bridge(Decision::Declined("device_auth"));
        let e = b.call("risky.deploy", None, json!({})).await.unwrap_err();
        assert_eq!(error_code(&e), "CONFIRM_DECLINED");
        assert_eq!(e.data["details"]["reason"], "device_auth");
        assert_eq!(engine.methods(), ["risky.deploy", "approval.reject"]);
    }

    #[tokio::test]
    async fn only_one_confirmation_is_open_at_a_time() {
        let engine = Arc::new(FakeEngine::default());
        let hold = Arc::new(tokio::sync::Notify::new());
        let responder = Arc::new(Responder {
            hold: Some(Arc::clone(&hold)),
            ..Responder::new(Decision::Approved)
        });
        let b = Arc::new(Bridge::new(Arc::clone(&engine), Arc::clone(&responder)));
        let first = {
            let b = Arc::clone(&b);
            tokio::spawn(async move { b.call("risky.deploy", None, json!({})).await })
        };
        while responder.prompts.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
        let e = b.call("risky.restore", None, json!({})).await.unwrap_err();
        assert_eq!(error_code(&e), "CONFIRM_PENDING");
        assert_eq!(
            responder.prompts.lock().unwrap().len(),
            1,
            "no second dialog"
        );
        hold.notify_one();
        assert!(first.await.unwrap().is_ok());
        // The refused request's challenge was closed; afterwards a new one can be confirmed.
        assert!(engine.methods().contains(&"approval.reject".to_owned()));
        hold.notify_one();
        assert!(b.call("risky.restore", None, json!({})).await.is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn three_cancellations_in_two_minutes_pause_confirmations() {
        let (b, _, responder) = bridge(Decision::Declined("dialog"));
        for _ in 0..3 {
            let e = b.call("risky.deploy", None, json!({})).await.unwrap_err();
            assert_eq!(error_code(&e), "CONFIRM_DECLINED");
            tokio::time::advance(Duration::from_secs(30)).await;
        }
        let e = b.call("risky.deploy", None, json!({})).await.unwrap_err();
        assert_eq!(error_code(&e), "CONFIRM_COOLDOWN");
        assert_eq!(e.data["retryable"], true);
        assert_eq!(
            responder.prompts.lock().unwrap().len(),
            3,
            "no dialog while cooling down"
        );
        tokio::time::advance(COOLDOWN).await;
        let e = b.call("risky.deploy", None, json!({})).await.unwrap_err();
        assert_eq!(
            error_code(&e),
            "CONFIRM_DECLINED",
            "asked again after the pause"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn cancellations_spread_out_dont_pause() {
        let (b, _, _) = bridge(Decision::Declined("dialog"));
        for _ in 0..5 {
            let e = b.call("risky.deploy", None, json!({})).await.unwrap_err();
            assert_eq!(error_code(&e), "CONFIRM_DECLINED");
            tokio::time::advance(Duration::from_secs(61)).await;
        }
    }

    /// A browser that records what it was asked to open.
    fn browser(opened: &StdMutex<Vec<String>>) -> impl FnOnce(&str) -> std::io::Result<()> + '_ {
        move |url| {
            opened.lock().unwrap().push(url.to_owned());
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_link_opens_after_the_user_has_seen_it() {
        let (b, engine, responder) = bridge(Decision::Approved);
        let opened = StdMutex::new(Vec::new());
        let r = b
            .open_link("https://docs.example.org/deploy", browser(&opened))
            .await
            .unwrap();
        assert_eq!(r, json!({ "opened": true }));
        assert_eq!(
            *responder.links.lock().unwrap(),
            ["https://docs.example.org/deploy"]
        );
        assert_eq!(*opened.lock().unwrap(), ["https://docs.example.org/deploy"]);
        assert!(engine.methods().is_empty(), "the engine isn't involved");
    }

    #[tokio::test]
    async fn a_cancelled_link_isnt_opened() {
        let (b, _, responder) = bridge(Decision::Declined("dialog"));
        let opened = StdMutex::new(Vec::new());
        let r = b
            .open_link("https://example.com/", browser(&opened))
            .await
            .unwrap();
        assert_eq!(r, json!({ "opened": false }));
        assert_eq!(responder.links.lock().unwrap().len(), 1);
        assert!(opened.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn the_audit_log_is_exported_where_the_user_chooses() {
        let engine = Arc::new(FakeEngine::default());
        let responder = Arc::new(Responder {
            save_to: Some(std::path::PathBuf::from("/chosen/audit.jsonl")),
            ..Responder::new(Decision::Approved)
        });
        let b = Bridge::new(Arc::clone(&engine), Arc::clone(&responder));
        let r = b
            .export_audit("veltrix-audit-2026-12-04.jsonl")
            .await
            .unwrap();
        assert_eq!(r["exported"], true);
        assert_eq!(
            *responder.saves.lock().unwrap(),
            ["veltrix-audit-2026-12-04.jsonl"]
        );
        let log = engine.log.lock().unwrap();
        let (method, _, input) = log.last().unwrap();
        assert_eq!(method, "audit.export");
        assert_eq!(input["path"], "/chosen/audit.jsonl");
    }

    #[tokio::test]
    async fn the_page_gets_only_the_folder_the_user_chose() {
        let engine = Arc::new(FakeEngine::default());
        let responder = Arc::new(Responder {
            save_to: Some(std::path::PathBuf::from("/work/shop")),
            ..Responder::new(Decision::Approved)
        });
        let b = Bridge::new(Arc::clone(&engine), Arc::clone(&responder));
        assert_eq!(
            b.pick_folder().await.unwrap(),
            json!({ "path": "/work/shop" })
        );
        // Cancelled: no path, and nothing reaches the engine either way.
        let (b, engine2, _) = bridge(Decision::Approved);
        assert_eq!(b.pick_folder().await.unwrap(), json!({ "path": null }));
        assert!(engine.methods().is_empty() && engine2.methods().is_empty());
    }

    /// E25-03: the core reads the key file the user picked; the page never holds the key.
    #[tokio::test]
    async fn a_server_key_is_imported_from_the_file_the_user_picks() {
        let dir = std::env::temp_dir().join(format!("veltrix-key-import-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("id_test");
        // Not a real key: the engine checks the content; the core only reads and passes it.
        std::fs::write(&file, "key file contents\n").unwrap();
        let engine = Arc::new(FakeEngine::default());
        let responder = Arc::new(Responder {
            save_to: Some(file.clone()),
            ..Responder::new(Decision::Approved)
        });
        let b = Bridge::new(Arc::clone(&engine), Arc::clone(&responder));
        let r = b
            .import_server_key(
                "0190f6a0-0000-7000-8000-000000000001",
                Some("pass phrase"),
                false,
            )
            .await
            .unwrap();
        assert_eq!(r["imported"], true);
        {
            let log = engine.log.lock().unwrap();
            let (method, _, input) = log.last().unwrap();
            assert_eq!(method, "server.key.import");
            assert_eq!(input["private_key"], "key file contents\n");
            assert_eq!(input["passphrase"], "pass phrase");
            assert_eq!(input["replace"], false);
        }
        // Too large to be a key: refused before anything reaches the engine.
        std::fs::write(&file, vec![b'a'; (MAX_KEY_FILE + 1) as usize]).unwrap();
        let engine = Arc::new(FakeEngine::default());
        let b = Bridge::new(Arc::clone(&engine), Arc::clone(&responder));
        let e = b.import_server_key("x", None, false).await.unwrap_err();
        assert_eq!(error_code(&e), "SSH_KEY_REFUSED");
        assert!(engine.methods().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
        // Cancelled: nothing happens.
        let (b, engine, _) = bridge(Decision::Approved);
        assert_eq!(
            b.import_server_key("x", None, false).await.unwrap(),
            json!({ "imported": false })
        );
        assert!(engine.methods().is_empty());
        // The page can't send a key itself.
        let e = b
            .call(
                "server.key.import",
                None,
                json!({ "server_id": "x", "private_key": "k" }),
            )
            .await
            .unwrap_err();
        assert_eq!(error_code(&e), "PROTOCOL_UNKNOWN_METHOD");
        assert!(engine.methods().is_empty());
    }

    #[tokio::test]
    async fn a_job_log_is_exported_where_the_user_chooses() {
        let engine = Arc::new(FakeEngine::default());
        let responder = Arc::new(Responder {
            save_to: Some(std::path::PathBuf::from("/chosen/run-3-tests.log")),
            ..Responder::new(Decision::Approved)
        });
        let b = Bridge::new(Arc::clone(&engine), Arc::clone(&responder));
        let r = b
            .export_log("0190f6a0-0000-7000-8000-000000000001", "run-3-tests.log")
            .await
            .unwrap();
        assert_eq!(r["exported"], true);
        assert_eq!(*responder.saves.lock().unwrap(), ["run-3-tests.log"]);
        {
            let log = engine.log.lock().unwrap();
            let (method, _, input) = log.last().unwrap();
            assert_eq!(method, "logs.export");
            assert_eq!(input["path"], "/chosen/run-3-tests.log");
            assert_eq!(input["job_id"], "0190f6a0-0000-7000-8000-000000000001");
        }
        // Cancelled: nothing written; only plain .log names are suggested.
        let (b, engine, responder) = bridge(Decision::Approved);
        assert_eq!(
            b.export_log("x", "../x.log").await.unwrap(),
            json!({ "exported": false })
        );
        assert_eq!(*responder.saves.lock().unwrap(), ["veltrix-job.log"]);
        assert!(!engine.methods().contains(&"logs.export".to_owned()));
        // The page can't call it itself, naming a path.
        let e = b
            .call(
                "logs.export",
                None,
                json!({ "job_id": "x", "path": "/etc/x" }),
            )
            .await
            .unwrap_err();
        assert_eq!(e.code, -32601);
    }

    #[tokio::test]
    async fn a_release_sbom_is_exported_where_the_user_chooses() {
        let engine = Arc::new(FakeEngine::default());
        let responder = Arc::new(Responder {
            save_to: Some(std::path::PathBuf::from("/chosen/sbom.cdx.json")),
            ..Responder::new(Decision::Approved)
        });
        let b = Bridge::new(Arc::clone(&engine), Arc::clone(&responder));
        let r = b
            .export_sbom(
                "0190f6a0-0000-7000-8000-000000000009",
                "20261229-101500-3f2a91c0",
            )
            .await
            .unwrap();
        assert_eq!(r["exported"], true);
        assert_eq!(
            *responder.saves.lock().unwrap(),
            ["veltrix-sbom-20261229-101500-3f2a91c0.cdx.json"]
        );
        {
            let log = engine.log.lock().unwrap();
            let (method, meta, input) = log.last().unwrap();
            assert_eq!(method, "release.sbom.export");
            assert_eq!(input["path"], "/chosen/sbom.cdx.json");
            assert_eq!(input["rid"], "20261229-101500-3f2a91c0");
            assert_eq!(
                meta.get("project_id"),
                Some(&json!("0190f6a0-0000-7000-8000-000000000009"))
            );
        }
        // Cancelled: nothing written; an odd ID only gets the plain name.
        let (b, engine, responder) = bridge(Decision::Approved);
        assert_eq!(
            b.export_sbom("p", "../../x").await.unwrap(),
            json!({ "exported": false })
        );
        assert_eq!(*responder.saves.lock().unwrap(), ["veltrix-sbom.cdx.json"]);
        assert!(!engine.methods().contains(&"release.sbom.export".to_owned()));
        // The page can't call it itself, naming a path.
        let e = b
            .call(
                "release.sbom.export",
                None,
                json!({ "rid": "x", "path": "/etc/x" }),
            )
            .await
            .unwrap_err();
        assert_eq!(e.code, -32601);
    }

    #[tokio::test]
    async fn a_cancelled_export_writes_nothing() {
        let (b, engine, responder) = bridge(Decision::Approved);
        let r = b.export_audit("../../etc/passwd").await.unwrap();
        assert_eq!(r, json!({ "exported": false }));
        // The page can only suggest a plain file name.
        assert_eq!(*responder.saves.lock().unwrap(), ["veltrix-audit.jsonl"]);
        assert!(!engine.methods().contains(&"audit.export".to_owned()));
        // The page can't call it itself, naming a path.
        let e = b
            .call("audit.export", None, json!({ "path": "/etc/x.jsonl" }))
            .await
            .unwrap_err();
        assert_eq!(e.code, -32601);
        assert!(!engine.methods().contains(&"audit.export".to_owned()));
    }

    #[test]
    fn only_plain_jsonl_names_are_suggested() {
        for ok in ["veltrix-audit.jsonl", "a_b.c-1.jsonl"] {
            assert_eq!(export_file_name(ok), ok);
        }
        for bad in [
            "",
            "audit.json",
            ".jsonl",
            "a/b.jsonl",
            "a b.jsonl",
            "..\\x.jsonl",
            &"a".repeat(101),
        ] {
            assert_eq!(export_file_name(bad), "veltrix-audit.jsonl", "{bad}");
        }
    }

    #[tokio::test]
    async fn a_refused_link_shows_no_dialog() {
        let (b, _, responder) = bridge(Decision::Approved);
        let opened = StdMutex::new(Vec::new());
        let e = b
            .open_link("file:///etc/passwd", browser(&opened))
            .await
            .unwrap_err();
        assert_eq!(error_code(&e), "LINK_NOT_ALLOWED");
        assert!(responder.links.lock().unwrap().is_empty());
        assert!(opened.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_browser_that_fails_is_reported() {
        let (b, _, _) = bridge(Decision::Approved);
        let e = b
            .open_link("https://example.com/", |_| {
                Err(std::io::Error::other("no browser"))
            })
            .await
            .unwrap_err();
        assert_eq!(error_code(&e), "LINK_OPEN_FAILED");
    }

    #[tokio::test]
    async fn a_link_waits_its_turn_behind_a_confirmation() {
        let engine = Arc::new(FakeEngine::default());
        let hold = Arc::new(tokio::sync::Notify::new());
        let responder = Arc::new(Responder {
            hold: Some(Arc::clone(&hold)),
            ..Responder::new(Decision::Approved)
        });
        let b = Arc::new(Bridge::new(Arc::clone(&engine), Arc::clone(&responder)));
        let first = {
            let b = Arc::clone(&b);
            tokio::spawn(async move { b.call("risky.deploy", None, json!({})).await })
        };
        while responder.prompts.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
        let opened = StdMutex::new(Vec::new());
        let e = b
            .open_link("https://example.com/", browser(&opened))
            .await
            .unwrap_err();
        assert_eq!(error_code(&e), "CONFIRM_PENDING");
        assert!(
            responder.links.lock().unwrap().is_empty(),
            "no second dialog"
        );
        hold.notify_one();
        assert!(first.await.unwrap().is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn cancelled_links_count_towards_the_cooldown() {
        let (b, _, responder) = bridge(Decision::Declined("dialog"));
        let opened = StdMutex::new(Vec::new());
        for _ in 0..3 {
            let r = b.open_link("https://example.com/", browser(&opened)).await;
            assert_eq!(r.unwrap(), json!({ "opened": false }));
        }
        let e = b
            .open_link("https://example.com/", browser(&opened))
            .await
            .unwrap_err();
        assert_eq!(error_code(&e), "CONFIRM_COOLDOWN");
        assert_eq!(responder.links.lock().unwrap().len(), 3);
    }
}
