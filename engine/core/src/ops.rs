//! Engine operations served so far: `engine.status`, `engine.shutdown` (Engine Spec §3.4,
//! §4.12) and `engine.debug_logging` (§15.1). The operation registry with schemas (E04-04, E04-05) replaces this dispatcher.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::ENGINE_VERSION;
use crate::ipc::connection::Handler;
use crate::ipc::handshake::Session;
use crate::ipc::jsonrpc::{Request, RpcError, code};
use crate::lifecycle::{Lifecycle, ShutdownMode, State, not_accepting};
use crate::logging::Logging;

/// Dispatches the engine's own operations.
#[derive(Debug, Clone)]
pub struct EngineOps {
    lifecycle: Arc<Lifecycle>,
    logging: Option<Arc<Logging>>,
}

impl EngineOps {
    /// Operations bound to `lifecycle`.
    pub fn new(lifecycle: Arc<Lifecycle>) -> Self {
        Self {
            lifecycle,
            logging: None,
        }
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

impl Handler for EngineOps {
    async fn handle(&self, session: &Session, request: &Request) -> Result<Value, RpcError> {
        match request.method.as_str() {
            "engine.status" => Ok(self.status(session)),
            "engine.shutdown" => self.shutdown(request),
            "engine.debug_logging" => self.debug_logging(request),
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
            json!({"state":"ready","active_jobs":0,"engine_version":ENGINE_VERSION,"protocol":"1.0","log_level":"info"})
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
}
