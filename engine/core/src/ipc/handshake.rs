//! `engine.hello` (Engine Spec §4.3): token check, protocol agreement and client kinds.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Map, Value, json};

use super::jsonrpc::{RpcError, code};
use super::secret::{SessionToken, uuid_v7};
use crate::lifecycle::Lifecycle;
use crate::{ENGINE_VERSION, IPC_PROTOCOL_MAX, IPC_PROTOCOL_MIN};

/// How long a new connection has to send `engine.hello`. Without a limit, idle connections
/// could hold all 16 slots.
pub const HELLO_TIMEOUT: Duration = Duration::from_secs(10);

/// The handshake method.
pub const HELLO: &str = "engine.hello";

/// The three kinds of client (§4.3), each with its own allow-list (§4.12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientKind {
    /// The Tauri core of the desktop app.
    Desktop,
    /// `veltrix-engine git-credential`.
    GitCredential,
    /// `veltrix-engine trigger` (Git hooks).
    Trigger,
}

impl ClientKind {
    fn parse(s: &str) -> Option<Self> {
        match s {
            "desktop" => Some(Self::Desktop),
            "git-credential" => Some(Self::GitCredential),
            "trigger" => Some(Self::Trigger),
            _ => None,
        }
    }

    /// Whether this kind of client may call `method` (§4.12). `git-credential` clients can only
    /// call `git.credential.*`, and `trigger` clients only `trigger.fire`; the desktop can call
    /// everything except those two.
    pub fn may_call(self, method: &str) -> bool {
        let credential = method.starts_with("git.credential.");
        let fire = method == "trigger.fire";
        match self {
            Self::Desktop => !credential && !fire,
            Self::GitCredential => credential,
            Self::Trigger => fire,
        }
    }
}

/// A protocol version, `major.minor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProtocolVersion {
    /// Incompatible changes.
    pub major: u16,
    /// Compatible additions.
    pub minor: u16,
}

impl ProtocolVersion {
    /// Parses `"1.0"`. Leading zeros, signs and extra parts are refused.
    pub fn parse(s: &str) -> Option<Self> {
        let (a, b) = s.split_once('.')?;
        let num = |p: &str| -> Option<u16> {
            if p.is_empty() || p.len() > 5 || !p.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            if p.len() > 1 && p.starts_with('0') {
                return None;
            }
            p.parse().ok()
        };
        Some(Self {
            major: num(a)?,
            minor: num(b)?,
        })
    }
}

impl fmt::Display for ProtocolVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

/// An inclusive version range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtocolRange {
    /// Oldest.
    pub min: ProtocolVersion,
    /// Newest.
    pub max: ProtocolVersion,
}

impl ProtocolRange {
    /// The range this engine supports.
    pub fn engine() -> Self {
        let v = |s| ProtocolVersion::parse(s).unwrap_or(ProtocolVersion { major: 1, minor: 0 });
        Self {
            min: v(IPC_PROTOCOL_MIN),
            max: v(IPC_PROTOCOL_MAX),
        }
    }

    /// The newest version in both ranges, if they overlap (§3.7). Within a range, versions are
    /// ordered by major then minor, so an overlap always shares a major.
    pub fn agree(self, other: Self) -> Option<ProtocolVersion> {
        let lo = self.min.max(other.min);
        let hi = self.max.min(other.max);
        (lo <= hi).then_some(hi)
    }
}

/// What a connection learned from a successful handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    /// Kind of client; decides the allow-list.
    pub client: ClientKind,
    /// The client's version string (for logs and diagnostics).
    pub client_version: String,
    /// Agreed protocol version.
    pub protocol: ProtocolVersion,
    /// UUIDv7 for this connection, used in logs and correlation.
    pub connection_id: String,
}

/// The engine's side of the handshake.
#[derive(Debug, Clone)]
pub struct Handshake {
    token: SessionToken,
    range: ProtocolRange,
    capabilities: Vec<String>,
    lifecycle: Option<Arc<Lifecycle>>,
}

impl Handshake {
    /// A handshake checking `token`, offering this engine's protocol range.
    pub fn new(token: SessionToken) -> Self {
        Self {
            token,
            range: ProtocolRange::engine(),
            capabilities: Vec::new(),
            lifecycle: None,
        }
    }

    /// Reports `lifecycle`'s state in the hello result (otherwise `ready`).
    pub fn with_lifecycle(mut self, lifecycle: Arc<Lifecycle>) -> Self {
        self.lifecycle = Some(lifecycle);
        self
    }

    /// Checks an `engine.hello` request's parameters. On success returns the session and the
    /// result to send. On failure, the error to send before closing the connection.
    pub fn accept(&self, params: &Map<String, Value>) -> Result<(Session, Value), RpcError> {
        let text = |name: &str, max: usize| -> Result<&str, RpcError> {
            match params.get(name) {
                Some(Value::String(s)) if s.len() <= max => Ok(s),
                _ => Err(invalid_params(format!(
                    "`{name}` must be a string of at most {max} bytes"
                ))),
            }
        };
        // The token is checked first: nothing about the engine is revealed without it.
        if !self.token.matches(text("token", 256)?) {
            return Err(RpcError::veltrix(
                "AUTH_INVALID_TOKEN",
                "the session token is wrong or from an earlier engine start",
                json!({}),
            ));
        }
        let client = ClientKind::parse(text("client", 32)?)
            .ok_or_else(|| invalid_params("`client` must be desktop, git-credential or trigger"))?;
        let client_version = text("client_version", 64)?.to_owned();
        let range = match params.get("protocol") {
            Some(Value::Object(p)) => {
                let v = |k: &str| {
                    p.get(k)
                        .and_then(Value::as_str)
                        .and_then(ProtocolVersion::parse)
                };
                match (v("min"), v("max")) {
                    (Some(min), Some(max)) if min <= max => ProtocolRange { min, max },
                    _ => {
                        return Err(invalid_params(
                            "`protocol` must be {\"min\": \"M.m\", \"max\": \"M.m\"} with min ≤ max",
                        ));
                    }
                }
            }
            _ => return Err(invalid_params("`protocol` must be an object")),
        };
        let Some(protocol) = self.range.agree(range) else {
            return Err(RpcError::veltrix(
                "PROTOCOL_INCOMPATIBLE",
                "the app and the engine have no protocol version in common",
                json!({ "engine": { "min": self.range.min.to_string(), "max": self.range.max.to_string() } }),
            ));
        };
        let connection_id = uuid_v7().map_err(|e| {
            RpcError::protocol(
                code::INTERNAL_ERROR,
                "ENGINE_INTERNAL",
                format!("random source unavailable: {e}"),
            )
        })?;
        let result = json!({
            "protocol": protocol.to_string(),
            "engine_version": ENGINE_VERSION,
            "state": self.lifecycle.as_ref().map_or("ready", |l| l.state().as_str()),
            "connection_id": connection_id,
            "capabilities": self.capabilities,
        });
        Ok((
            Session {
                client,
                client_version,
                protocol,
                connection_id,
            },
            result,
        ))
    }
}

fn invalid_params(message: impl Into<String>) -> RpcError {
    RpcError::protocol(code::INVALID_PARAMS, "PROTOCOL_INVALID_PARAMS", message)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "test-token-0123456789-0123456789-0123456789";

    fn hs() -> Handshake {
        Handshake::new(SessionToken::from_test_value(TOKEN))
    }

    fn hello(overrides: Value) -> Map<String, Value> {
        let mut p = json!({
            "token": TOKEN, "client": "desktop", "client_version": "0.1.0",
            "protocol": {"min": "1.0", "max": "1.0"}
        });
        for (k, v) in overrides.as_object().unwrap() {
            if v.is_null() {
                p.as_object_mut().unwrap().remove(k);
            } else {
                p[k] = v.clone();
            }
        }
        p.as_object().unwrap().clone()
    }

    fn catalogue(e: &RpcError) -> &str {
        e.data["code"].as_str().unwrap()
    }

    #[test]
    fn good_hello() {
        let (s, r) = hs().accept(&hello(json!({}))).unwrap();
        assert_eq!(s.client, ClientKind::Desktop);
        assert_eq!(s.protocol.to_string(), "1.0");
        assert_eq!(r["protocol"], "1.0");
        assert_eq!(r["engine_version"], ENGINE_VERSION);
        assert_eq!(r["state"], "ready");
        assert_eq!(r["connection_id"].as_str().unwrap().len(), 36);
        assert_eq!(r["capabilities"], json!([]));
        // Unknown extra parameters from newer clients are tolerated.
        assert!(hs().accept(&hello(json!({"future_field": 1}))).is_ok());
    }

    #[test]
    fn token_is_checked_before_anything_else() {
        let e = hs()
            .accept(&hello(json!({"token": "wrong", "client": "nonsense"})))
            .unwrap_err();
        assert_eq!(e.code, -32000);
        assert_eq!(catalogue(&e), "AUTH_INVALID_TOKEN");
        let e = hs().accept(&hello(json!({"token": null}))).unwrap_err();
        assert_eq!(catalogue(&e), "PROTOCOL_INVALID_PARAMS");
    }

    #[test]
    fn bad_parameters() {
        for o in [
            json!({"client": "browser"}),
            json!({"client": 1}),
            json!({"client_version": null}),
            json!({"protocol": "1.0"}),
            json!({"protocol": {"min": "1.0"}}),
            json!({"protocol": {"min": "2.0", "max": "1.0"}}),
            json!({"protocol": {"min": "01.0", "max": "1.0"}}),
            json!({"client_version": "x".repeat(65)}),
        ] {
            let e = hs().accept(&hello(o.clone())).unwrap_err();
            assert_eq!(e.code, -32602, "{o}");
            assert_eq!(catalogue(&e), "PROTOCOL_INVALID_PARAMS", "{o}");
        }
    }

    #[test]
    fn protocol_agreement() {
        let r = |a: &str, b: &str| ProtocolRange {
            min: ProtocolVersion::parse(a).unwrap(),
            max: ProtocolVersion::parse(b).unwrap(),
        };
        assert_eq!(
            r("1.0", "1.0").agree(r("1.0", "1.3")).unwrap().to_string(),
            "1.0"
        );
        assert_eq!(
            r("1.0", "1.5").agree(r("1.2", "2.0")).unwrap().to_string(),
            "1.5"
        );
        assert_eq!(
            r("1.0", "2.1").agree(r("2.0", "2.4")).unwrap().to_string(),
            "2.1"
        );
        assert!(r("1.0", "1.9").agree(r("2.0", "2.0")).is_none());

        let e = hs()
            .accept(&hello(json!({"protocol": {"min": "2.0", "max": "2.3"}})))
            .unwrap_err();
        assert_eq!(catalogue(&e), "PROTOCOL_INCOMPATIBLE");
        assert_eq!(
            e.data["details"]["engine"],
            json!({"min": "1.0", "max": "1.0"})
        );
    }

    #[test]
    fn version_parsing() {
        assert!(ProtocolVersion::parse("1.0").is_some());
        assert!(ProtocolVersion::parse("10.12").is_some());
        for bad in [
            "1",
            "1.",
            ".1",
            "1.0.0",
            "-1.0",
            "+1.0",
            "1.a",
            "01.0",
            "1.00",
            "",
            "99999999.0",
        ] {
            assert!(ProtocolVersion::parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn allow_lists() {
        use ClientKind::*;
        assert!(Desktop.may_call("deploy.start"));
        assert!(!Desktop.may_call("git.credential.get"));
        assert!(!Desktop.may_call("trigger.fire"));
        assert!(Desktop.may_call("trigger.schedule.list"));
        assert!(GitCredential.may_call("git.credential.get"));
        assert!(!GitCredential.may_call("git.status"));
        assert!(!GitCredential.may_call("deploy.start"));
        assert!(Trigger.may_call("trigger.fire"));
        assert!(!Trigger.may_call("trigger.schedule.set"));
        assert!(!Trigger.may_call("engine.status"));
    }
}
