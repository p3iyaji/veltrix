//! Engine operations served so far: `engine.status`, `engine.shutdown` (Engine Spec §3.4,
//! §4.12), `engine.debug_logging` (§15.1), `audit.list`, `audit.verify`, `audit.export` (§14),
//! and `events.subscribe`, `events.unsubscribe` (§4.7). The operation registry with schemas (E04-04, E04-05) replaces this dispatcher.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::ENGINE_VERSION;
use crate::audit::{self, AuditEvent};
use crate::db::Database;
use crate::events::{EventBus, valid_topic};
use crate::idempotency::Idempotency;
use crate::ipc::connection::Handler;
use crate::ipc::handshake::Session;
use crate::ipc::jsonrpc::{RpcError, code};
use crate::ipc::secret::hex;
use crate::lifecycle::{Lifecycle, ShutdownMode, State, not_accepting};
use crate::logging::Logging;
use crate::reconcile::Reconciliation;
use crate::registry::Call;
use crate::vault::VaultState;

/// Dispatches the engine's own operations.
#[derive(Debug, Clone)]
pub struct EngineOps {
    lifecycle: Arc<Lifecycle>,
    logging: Option<Arc<Logging>>,
    database: Option<Arc<Database>>,
    vault: Option<Arc<VaultState>>,
    reconciliation: Option<Reconciliation>,
    events: Option<Arc<EventBus>>,
    idempotency: Option<Arc<Idempotency>>,
}

/// Most records `audit.list` returns at once.
pub const AUDIT_LIST_MAX: u32 = 500;

fn invalid_params(message: &str) -> RpcError {
    RpcError::protocol(code::INVALID_PARAMS, "PROTOCOL_INVALID_PARAMS", message)
}

fn db_error(e: crate::db::DbError) -> RpcError {
    RpcError::veltrix(e.code(), e.to_string(), json!({}))
}

impl EngineOps {
    /// Operations bound to `lifecycle`.
    pub fn new(lifecycle: Arc<Lifecycle>) -> Self {
        Self {
            lifecycle,
            logging: None,
            database: None,
            vault: None,
            reconciliation: None,
            events: None,
            idempotency: None,
        }
    }

    /// Adds the event bus (`events.subscribe`, `events.unsubscribe`).
    pub fn with_events(mut self, bus: Arc<EventBus>) -> Self {
        self.events = Some(bus);
        self
    }

    fn bus(&self) -> Result<&Arc<EventBus>, RpcError> {
        self.events.as_ref().ok_or_else(|| {
            RpcError::veltrix("ENGINE_INTERNAL", "events aren't available", json!({}))
        })
    }

    /// `{"topics": [{"topic", "after_seq"?}]}` → `{"epoch", "topics": [...]}`. Replayed
    /// events follow the result.
    fn events_subscribe(&self, session: &Session, call: &Call) -> Result<Value, RpcError> {
        let mut wanted = Vec::new();
        let mut bad = Vec::new();
        for (i, t) in call
            .input
            .get("topics")
            .unwrap_or(&Value::Null)
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let topic = t["topic"].as_str().unwrap_or_default();
            if !valid_topic(topic) {
                bad.push((
                    format!("/input/topics/{i}/topic"),
                    "isn't a topic: engine, or job/, run/, deployment/, project/ and a UUID".into(),
                ));
            }
            wanted.push((topic.to_owned(), t["after_seq"].as_u64()));
        }
        if !bad.is_empty() {
            return Err(RpcError::invalid_params(
                "events.subscribe isn't valid",
                &bad,
            ));
        }
        let bus = self.bus()?;
        let replays = bus
            .subscribe(&session.connection_id, &wanted)
            .map_err(|why| RpcError::invalid_params(why, &[]))?;
        Ok(json!({
            "epoch": bus.epoch(),
            "topics": replays.iter().map(|r| json!({
                "topic": r.topic,
                "replayed": r.replayed,
                "complete": r.complete,
                "last_seq": r.last_seq,
            })).collect::<Vec<_>>(),
        }))
    }

    fn events_unsubscribe(&self, session: &Session, call: &Call) -> Result<Value, RpcError> {
        let topics: Vec<String> = call
            .input
            .get("topics")
            .unwrap_or(&Value::Null)
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t.as_str().map(str::to_owned))
            .collect();
        self.bus()?.unsubscribe(&session.connection_id, &topics);
        Ok(json!({}))
    }

    /// Adds the start-up reconciliation result (missing values in `engine.status`).
    pub fn with_reconciliation(mut self, r: Reconciliation) -> Self {
        self.reconciliation = Some(r);
        self
    }

    /// Adds the vault (its state in `engine.status`; secret operations later).
    pub fn with_vault(mut self, vault: Arc<VaultState>) -> Self {
        self.vault = Some(vault);
        self
    }

    fn vault_json(&self) -> Value {
        match self.vault.as_deref() {
            Some(VaultState::Ready(_)) => json!({
                "state": "ready",
                "missing_values": self.reconciliation.as_ref().map_or(0, |r| r.missing.len()),
            }),
            Some(VaultState::Unavailable(e)) => json!({
                "state": "unavailable",
                "code": e.code(),
                "message": e.to_string(),
            }),
            None => json!({ "state": "unavailable", "code": "VAULT_NOT_OPENED" }),
        }
    }

    /// Adds the engine database (the `audit.*` operations).
    pub fn with_database(mut self, database: Arc<Database>) -> Self {
        self.idempotency = Some(Arc::new(Idempotency::new(Arc::clone(&database))));
        self.database = Some(database);
        self
    }

    fn database(&self) -> Result<&Arc<Database>, RpcError> {
        self.database.as_ref().ok_or_else(|| {
            RpcError::veltrix(
                "DB_UNAVAILABLE",
                "the engine database isn't open",
                json!({}),
            )
        })
    }

    /// `{"after_seq"?: n, "limit"?: 1..500}` → `{"records": [...], "next_after_seq"}`.
    async fn audit_list(&self, call: &Call) -> Result<Value, RpcError> {
        let p = &call.input;
        if p.keys().any(|k| k != "after_seq" && k != "limit") {
            return Err(invalid_params("params may only be after_seq and limit"));
        }
        let after = match p.get("after_seq") {
            None => 0,
            Some(v) => v
                .as_i64()
                .filter(|n| *n >= 0)
                .ok_or_else(|| invalid_params("after_seq must be a whole number ≥ 0"))?,
        };
        let limit = match p.get("limit") {
            None => 100,
            Some(v) => v
                .as_u64()
                .filter(|n| (1..=u64::from(AUDIT_LIST_MAX)).contains(n))
                .map(|n| n as u32)
                .ok_or_else(|| invalid_params("limit must be 1 to 500"))?,
        };
        let records = self
            .database()?
            .read(move |c| audit::list(c, after, limit))
            .await
            .map_err(db_error)?;
        let next = records.last().map(|r| r.seq);
        Ok(json!({
            "records": records.iter().map(audit::AuditRecord::export_object).collect::<Vec<_>>(),
            "next_after_seq": next,
        }))
    }

    /// `{}` → the verification report (§14).
    async fn audit_verify(&self, call: &Call) -> Result<Value, RpcError> {
        if !call.input.is_empty() {
            return Err(invalid_params("audit.verify takes no params"));
        }
        let v = self
            .database()?
            .read(|c| {
                let tx = c.unchecked_transaction()?; // one snapshot for the whole walk
                audit::verify(&tx)
            })
            .await
            .map_err(db_error)?;
        Ok(verification_json(&v))
    }

    /// `{"path": absolute path of a new file}` → `{"path", "records", "last_hash"}`. Writes the
    /// chain as JSON Lines, then records `audit.export`. An existing file is never overwritten.
    async fn audit_export(&self, call: &Call) -> Result<Value, RpcError> {
        let path = match (call.input.get("path"), call.input.len()) {
            (Some(Value::String(p)), 1) if std::path::Path::new(p).is_absolute() => {
                std::path::PathBuf::from(p)
            }
            _ => return Err(invalid_params("params must be {\"path\": absolute path}")),
        };
        let db = self.database()?;
        let target = path.clone();
        let written = db
            .read(move |c| {
                let tx = c.unchecked_transaction()?;
                let file = new_private_file(&target).map_err(to_sql_error)?;
                let mut out = std::io::BufWriter::new(file);
                audit::export(&tx, &mut out).map_err(to_sql_error)
            })
            .await
            .map_err(|e| {
                RpcError::veltrix(
                    "AUDIT_EXPORT_FAILED",
                    format!("the audit log couldn't be exported: {e}"),
                    json!({}),
                )
            })?;
        let (records, last_hash) = written;
        let last_hex = last_hash.map(|h| hex(&h));
        let event = AuditEvent::new(
            "audit.export",
            json!({ "records": records, "last_hash": last_hex }),
        );
        db.write(move |tx| audit::record(tx, &event))
            .await
            .map_err(db_error)?;
        Ok(json!({
            "path": path.to_string_lossy(),
            "records": records,
            "last_hash": last_hex,
        }))
    }

    /// Adds control of the engine log (`engine.debug_logging`).
    pub fn with_logging(mut self, logging: Arc<Logging>) -> Self {
        self.logging = Some(logging);
        self
    }

    fn status(&self, session: &Session) -> Value {
        json!({
            "state": self.lifecycle.state().as_str(),
            "active_jobs": self.lifecycle.active_work(),
            "engine_version": ENGINE_VERSION,
            "protocol": session.protocol.to_string(),
            "log_level": self.logging.as_ref().map_or("info", |l| l.state().level),
            "vault": self.vault_json(),
        })
    }

    /// `{"enabled": bool}` → `{"level", "debug_until"}`. Debug ends by itself after an hour.
    fn debug_logging(&self, call: &Call) -> Result<Value, RpcError> {
        let enabled = match (call.input.get("enabled"), call.input.len()) {
            (Some(Value::Bool(b)), 1) => *b,
            _ => {
                return Err(RpcError::protocol(
                    code::INVALID_PARAMS,
                    "PROTOCOL_INVALID_PARAMS",
                    "params must be {\"enabled\": true | false}",
                ));
            }
        };
        let Some(logging) = &self.logging else {
            return Err(RpcError::veltrix(
                "ENGINE_LOG_UNAVAILABLE",
                "the engine log couldn't be opened at start-up",
                json!({}),
            ));
        };
        let state = logging.set_debug(enabled);
        Ok(json!({ "level": state.level, "debug_until": state.debug_until }))
    }

    fn shutdown(&self, call: &Call) -> Result<Value, RpcError> {
        let mode = match (call.input.get("mode"), call.input.len()) {
            (Some(Value::String(m)), 1) => ShutdownMode::parse(m),
            _ => None,
        }
        .ok_or_else(|| {
            RpcError::protocol(
                code::INVALID_PARAMS,
                "PROTOCOL_INVALID_PARAMS",
                "params must be {\"mode\": \"drain\" | \"cancel\"}",
            )
        })?;
        let state = self.lifecycle.request_shutdown(mode);
        Ok(json!({ "state": state.as_str() }))
    }
}

/// The `audit.verify` result.
pub fn verification_json(v: &audit::Verification) -> Value {
    json!({
        "ok": v.first_broken.is_none(),
        "checked": v.checked,
        "last_good_seq": v.last_good_seq,
        "from_checkpoint": v.from_checkpoint,
        "first_broken": v.first_broken.as_ref().map(|b| json!({
            "seq": b.seq,
            "reason": b.reason.as_str(),
        })),
    })
}

fn to_sql_error(e: std::io::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(e))
}

/// Creates `path` for writing: it must not exist; owner-only on Unix.
fn new_private_file(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)
}

impl Handler for EngineOps {
    fn events(&self, session: &Session) -> Option<crate::events::EventStream> {
        self.events
            .as_ref()
            .map(|b| b.connect(&session.connection_id))
    }

    async fn handle(&self, session: &Session, call: &Call) -> Result<Value, RpcError> {
        // While starting, only engine.status is answered (§3.4; engine.hello is the handshake).
        if self.lifecycle.state() == State::Starting && call.method() != "engine.status" {
            return Err(not_accepting(State::Starting));
        }
        // Idempotent operations run once per key and input (§4.9).
        if call.operation.idempotent {
            let key = call.meta.idempotency_key.as_deref().unwrap_or_default();
            let store = self.idempotency.as_ref().ok_or_else(|| {
                RpcError::veltrix(
                    "DB_UNAVAILABLE",
                    "the engine database isn't open",
                    json!({}),
                )
            })?;
            return store
                .run(call.method(), key, &call.input, || {
                    self.dispatch(session, call)
                })
                .await;
        }
        self.dispatch(session, call).await
    }
}

impl EngineOps {
    async fn dispatch(&self, session: &Session, call: &Call) -> Result<Value, RpcError> {
        match call.method() {
            "engine.status" => Ok(self.status(session)),
            "engine.shutdown" => self.shutdown(call),
            "engine.debug_logging" => self.debug_logging(call),
            "audit.list" => self.audit_list(call).await,
            "audit.verify" => self.audit_verify(call).await,
            "audit.export" => self.audit_export(call).await,
            "events.subscribe" => self.events_subscribe(session, call),
            "events.unsubscribe" => self.events_unsubscribe(session, call),
            // Registered (it has a schema) but its story hasn't implemented it yet.
            other => Err(RpcError::unknown_method(other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::handshake::{ClientKind, ProtocolVersion};
    use serde_json::Map;

    fn session() -> Session {
        Session {
            client: ClientKind::Desktop,
            client_version: "t".into(),
            protocol: ProtocolVersion { major: 1, minor: 0 },
            connection_id: "c".into(),
        }
    }

    /// A call as the registry would hand it over (validation itself is tested in registry).
    fn req(method: &str, input: Value) -> Call {
        Call {
            operation: crate::registry::find(method).expect("registered"),
            meta: crate::registry::Meta::default(),
            input: input.as_object().cloned().unwrap_or_else(Map::new),
            correlation_id: "c".into(),
        }
    }

    #[tokio::test]
    async fn status_and_shutdown() {
        let l = Lifecycle::new();
        let ops = EngineOps::new(Arc::clone(&l));
        let s = session();

        let e = ops
            .handle(&s, &req("audit.list", json!({})))
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "ENGINE_STARTING");
        let st = ops
            .handle(&s, &req("engine.status", json!({})))
            .await
            .unwrap();
        assert_eq!(st["state"], "starting");

        l.mark_ready();
        let st = ops
            .handle(&s, &req("engine.status", json!({})))
            .await
            .unwrap();
        assert_eq!(
            st,
            json!({"state":"ready","active_jobs":0,"engine_version":ENGINE_VERSION,"protocol":"1.0","log_level":"info","vault":{"state":"unavailable","code":"VAULT_NOT_OPENED"}})
        );

        for bad in [
            json!({}),
            json!({"mode": "now"}),
            json!({"mode": "drain", "x": 1}),
        ] {
            let e = ops
                .handle(&s, &req("engine.shutdown", bad))
                .await
                .unwrap_err();
            assert_eq!(e.code, -32602);
        }
        let r = ops
            .handle(&s, &req("engine.shutdown", json!({"mode": "drain"})))
            .await
            .unwrap();
        assert_eq!(r["state"], "draining");
        let r = ops
            .handle(&s, &req("engine.shutdown", json!({"mode": "cancel"})))
            .await
            .unwrap();
        assert_eq!(r["state"], "stopping");
    }

    #[tokio::test]
    async fn debug_logging_checks_its_params() {
        let l = Lifecycle::new();
        l.mark_ready();
        let ops = EngineOps::new(l);
        let s = session();
        for bad in [
            json!({}),
            json!({"enabled": "yes"}),
            json!({"enabled": true, "x": 1}),
        ] {
            let e = ops
                .handle(&s, &req("engine.debug_logging", bad))
                .await
                .unwrap_err();
            assert_eq!(e.data["code"], "PROTOCOL_INVALID_PARAMS");
        }
        // Without a log (it couldn't be opened), switching is refused, not silently ignored.
        let e = ops
            .handle(&s, &req("engine.debug_logging", json!({"enabled": true})))
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "ENGINE_LOG_UNAVAILABLE");
    }

    #[tokio::test]
    async fn every_listed_method_is_dispatched() {
        let l = Lifecycle::new();
        l.mark_ready();
        let ops = EngineOps::new(l);
        let served = crate::ipc::operations::OPERATIONS
            .iter()
            .filter(|op| op.method != crate::ipc::handshake::HELLO);
        for m in served.map(|op| op.method) {
            // Bad input, no database: whatever the answer, it isn't "unknown method".
            let r = ops.handle(&session(), &req(m, json!({"bogus": 1}))).await;
            if let Err(e) = r {
                assert_ne!(e.data["code"], "PROTOCOL_UNKNOWN_METHOD", "{m}");
            }
        }
    }
    #[tokio::test(flavor = "multi_thread")]
    async fn idempotent_operations_go_through_the_store() {
        // No registered operation is idempotent yet: mark a copy of engine.shutdown as one.
        let op: &'static crate::registry::Operation =
            Box::leak(Box::new(crate::registry::Operation {
                idempotent: true,
                ..*crate::registry::find("engine.shutdown").unwrap()
            }));
        let t = crate::test_support::TempDir::new("ops-idem");
        let l = Lifecycle::new();
        l.mark_ready();
        let ops = EngineOps::new(Arc::clone(&l))
            .with_database(Arc::new(Database::open(t.path()).unwrap()));
        let call = |mode: &str| Call {
            operation: op,
            meta: crate::registry::Meta {
                idempotency_key: Some("0193a4b2-0000-7000-8000-0000000000bb".into()),
                ..Default::default()
            },
            input: json!({ "mode": mode }).as_object().cloned().unwrap(),
            correlation_id: "c".into(),
        };
        let first = ops.handle(&session(), &call("drain")).await.unwrap();
        assert_eq!(first, json!({"state": "draining"}));
        assert!(l.resume(), "back to ready");
        // A retry is answered from the store: the engine isn't drained again.
        let again = ops.handle(&session(), &call("drain")).await.unwrap();
        assert_eq!(again, first);
        assert_eq!(l.state(), State::Ready);
        // The same key with other input is refused without running.
        let e = ops.handle(&session(), &call("cancel")).await.unwrap_err();
        assert_eq!(e.data["details"]["reason"], "idempotency_key_reused");
        assert_eq!(l.state(), State::Ready);
    }
}
