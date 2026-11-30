//! Engine operations served so far: `engine.status`, `engine.shutdown` (Engine Spec §3.4,
//! §4.12), `engine.debug_logging` (§15.1), and `audit.list`, `audit.verify`, `audit.export`
//! (§14). The operation registry with schemas (E04-04, E04-05) replaces this dispatcher.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::ENGINE_VERSION;
use crate::audit::{self, AuditEvent};
use crate::db::Database;
use crate::ipc::connection::Handler;
use crate::ipc::handshake::Session;
use crate::ipc::jsonrpc::{Request, RpcError, code};
use crate::ipc::secret::hex;
use crate::lifecycle::{Lifecycle, ShutdownMode, State, not_accepting};
use crate::logging::Logging;
use crate::reconcile::Reconciliation;
use crate::vault::VaultState;

/// Dispatches the engine's own operations.
#[derive(Debug, Clone)]
pub struct EngineOps {
    lifecycle: Arc<Lifecycle>,
    logging: Option<Arc<Logging>>,
    database: Option<Arc<Database>>,
    vault: Option<Arc<VaultState>>,
    reconciliation: Option<Reconciliation>,
}

/// Every method [`EngineOps`] serves, besides the handshake. Each has a schema in
/// `schemas/ipc/v1/<method>.json` (Engine Spec §4.10); a test keeps the two lists equal.
pub const METHODS: &[&str] = &[
    "engine.status",
    "engine.shutdown",
    "engine.debug_logging",
    "audit.list",
    "audit.verify",
    "audit.export",
];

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
        }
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
    async fn audit_list(&self, request: &Request) -> Result<Value, RpcError> {
        let p = &request.params;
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
    async fn audit_verify(&self, request: &Request) -> Result<Value, RpcError> {
        if !request.params.is_empty() {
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
    async fn audit_export(&self, request: &Request) -> Result<Value, RpcError> {
        let path = match (request.params.get("path"), request.params.len()) {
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
    fn debug_logging(&self, request: &Request) -> Result<Value, RpcError> {
        let enabled = match (request.params.get("enabled"), request.params.len()) {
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

    fn shutdown(&self, request: &Request) -> Result<Value, RpcError> {
        let mode = match (request.params.get("mode"), request.params.len()) {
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
    async fn handle(&self, session: &Session, request: &Request) -> Result<Value, RpcError> {
        match request.method.as_str() {
            "engine.status" => Ok(self.status(session)),
            "engine.shutdown" => self.shutdown(request),
            "engine.debug_logging" => self.debug_logging(request),
            "audit.list" => self.audit_list(request).await,
            "audit.verify" => self.audit_verify(request).await,
            "audit.export" => self.audit_export(request).await,
            _ => match self.lifecycle.state() {
                State::Starting => Err(not_accepting(State::Starting)),
                _ => Err(RpcError::unknown_method(&request.method)),
            },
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

    fn req(method: &str, params: Value) -> Request {
        Request {
            id: json!(1),
            method: method.into(),
            params: params.as_object().cloned().unwrap_or_else(Map::new),
        }
    }

    #[tokio::test]
    async fn status_and_shutdown() {
        let l = Lifecycle::new();
        let ops = EngineOps::new(Arc::clone(&l));
        let s = session();

        let e = ops
            .handle(&s, &req("deploy.start", json!({})))
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "ENGINE_STARTING");
        let st = ops
            .handle(&s, &req("engine.status", json!({})))
            .await
            .unwrap();
        assert_eq!(st["state"], "starting");

        l.mark_ready();
        let e = ops
            .handle(&s, &req("deploy.start", json!({})))
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "PROTOCOL_UNKNOWN_METHOD");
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
        for m in METHODS {
            // Bad params, no database: whatever the answer, it isn't "unknown method".
            let r = ops.handle(&session(), &req(m, json!({"bogus": 1}))).await;
            if let Err(e) = r {
                assert_ne!(e.data["code"], "PROTOCOL_UNKNOWN_METHOD", "{m}");
            }
        }
    }
}
