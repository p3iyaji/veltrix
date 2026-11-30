//! JSON-RPC 2.0 messages (Engine Spec §4.1, §4.6).
//!
//! The engine accepts a strict subset:
//! - a single object per frame (batches are refused);
//! - members `jsonrpc` (exactly `"2.0"`), `id`, `method`, `params`, and nothing else;
//! - `id` is an integer or a string; `null`, fractions and other types are refused;
//! - `params`, when present, is an object (named parameters only).
//!
//! A message without `id` is a notification. JSON-RPC forbids replying to it, and clients have
//! no notifications to send, so the engine ignores them.

use serde_json::{Map, Value, json};

/// JSON-RPC numeric codes for protocol errors. VELTRIX errors use [`VELTRIX_ERROR`].
pub mod code {
    /// The payload isn't valid UTF-8 JSON.
    pub const PARSE_ERROR: i64 = -32700;
    /// Valid JSON, but not an acceptable request.
    pub const INVALID_REQUEST: i64 = -32600;
    /// No operation of that name (for this client).
    pub const METHOD_NOT_FOUND: i64 = -32601;
    /// The parameters don't match the operation's input schema.
    pub const INVALID_PARAMS: i64 = -32602;
    /// The engine failed unexpectedly.
    pub const INTERNAL_ERROR: i64 = -32603;
}

/// JSON-RPC code for every VELTRIX (non-protocol) error (§4.6).
pub const VELTRIX_ERROR: i64 = -32000;

/// A request from a client.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    /// Integer or string, echoed in the response.
    pub id: Value,
    /// Operation name, e.g. `engine.hello`.
    pub method: String,
    /// Named parameters; an empty object when absent.
    pub params: Map<String, Value>,
}

/// A parsed client message.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// Needs a response.
    Request(Request),
    /// No `id`: ignored by the engine (see the module notes).
    Notification {
        /// Method name.
        method: String,
    },
}

/// A JSON-RPC error object. `data` carries VELTRIX's envelope (§4.6).
#[derive(Debug, Clone, PartialEq)]
pub struct RpcError {
    /// JSON-RPC numeric code.
    pub code: i64,
    /// Short message.
    pub message: String,
    /// VELTRIX envelope: `code` (catalogue string), `message`, `retryable`,
    /// `explanation_id`, and where known `details` and `correlation_id` (§4.6).
    pub data: Value,
}

/// Completes `data` from the error catalogue: `retryable` and `explanation_id` (§4.6). A code
/// missing from the catalogue (a bug, caught by tests) gets `engine.internal`.
fn with_catalogue(mut data: Value) -> Value {
    let code = data["code"].as_str().unwrap_or_default().to_owned();
    match super::catalogue::entry(&code) {
        Some(e) => {
            data["retryable"] = json!(e.retryable);
            data["explanation_id"] = json!(e.explanation_id);
        }
        None => {
            data["retryable"] = json!(false);
            data["explanation_id"] = json!("engine.internal");
        }
    }
    data
}

impl RpcError {
    /// A protocol error with catalogue code `catalogue` (`PROTOCOL_…`).
    pub fn protocol(code: i64, catalogue: &str, message: impl Into<String>) -> Self {
        let message = message.into();
        Self {
            code,
            data: with_catalogue(json!({ "code": catalogue, "message": message })),
            message,
        }
    }

    /// `PROTOCOL_INVALID_PARAMS` listing every problem as `{path, message}` (JSON Pointers
    /// into `params`).
    pub fn invalid_params(message: &str, violations: &[(String, String)]) -> Self {
        let list: Vec<Value> = violations
            .iter()
            .map(|(path, message)| json!({ "path": path, "message": message }))
            .collect();
        let mut e = Self::protocol(code::INVALID_PARAMS, "PROTOCOL_INVALID_PARAMS", message);
        e.data["details"] = json!({ "violations": list });
        e
    }

    /// Attaches the request's correlation ID (§4.6).
    pub fn with_correlation_id(mut self, id: &str) -> Self {
        self.data["correlation_id"] = json!(id);
        self
    }

    /// A VELTRIX error (JSON-RPC `-32000`) with catalogue code `catalogue` and `details`.
    pub fn veltrix(catalogue: &str, message: impl Into<String>, details: Value) -> Self {
        let message = message.into();
        Self {
            code: VELTRIX_ERROR,
            data: with_catalogue(json!({
                "code": catalogue, "message": message, "details": details
            })),
            message,
        }
    }

    /// `PROTOCOL_UNKNOWN_METHOD` for `method`.
    pub fn unknown_method(method: &str) -> Self {
        // The method name comes from the client; keep the echo short.
        let shown: String = method.chars().take(100).collect();
        Self::protocol(
            code::METHOD_NOT_FOUND,
            "PROTOCOL_UNKNOWN_METHOD",
            format!("unknown method `{shown}`"),
        )
    }

    /// `PROTOCOL_FRAME_TOO_LARGE`.
    pub fn frame_too_large(len: u32) -> Self {
        Self::protocol(
            code::INVALID_REQUEST,
            "PROTOCOL_FRAME_TOO_LARGE",
            format!(
                "message of {len} bytes exceeds the {}-byte limit",
                super::frame::MAX_FRAME_LEN
            ),
        )
    }

    fn parse_error(message: impl Into<String>) -> Self {
        Self::protocol(code::PARSE_ERROR, "PROTOCOL_PARSE_ERROR", message)
    }

    fn invalid(message: impl Into<String>) -> Self {
        Self::protocol(code::INVALID_REQUEST, "PROTOCOL_INVALID_REQUEST", message)
    }
}

/// A message that couldn't be accepted, with the `id` to answer with (`null` when the request's
/// own `id` couldn't be determined).
#[derive(Debug, Clone, PartialEq)]
pub struct Rejection {
    /// Response `id`.
    pub id: Value,
    /// The error to send.
    pub error: RpcError,
}

/// Parses one frame's payload.
pub fn parse(payload: &[u8]) -> Result<Message, Rejection> {
    let reject = |id: Value, error: RpcError| Rejection { id, error };
    let text = std::str::from_utf8(payload).map_err(|_| {
        reject(
            Value::Null,
            RpcError::parse_error("message is not valid UTF-8"),
        )
    })?;
    // serde_json limits nesting depth (128), so deep input can't exhaust the stack.
    let value: Value = serde_json::from_str(text).map_err(|e| {
        reject(
            Value::Null,
            RpcError::parse_error(format!("invalid JSON: {e}")),
        )
    })?;
    let mut obj = match value {
        Value::Object(o) => o,
        Value::Array(_) => {
            return Err(reject(
                Value::Null,
                RpcError::invalid("batches are not supported"),
            ));
        }
        _ => {
            return Err(reject(
                Value::Null,
                RpcError::invalid("message must be an object"),
            ));
        }
    };

    // Determine the id first, so later errors can be answered with it.
    let id = match obj.remove("id") {
        None => None,
        Some(id @ Value::String(_)) => Some(id),
        Some(Value::Number(n)) if n.is_i64() || n.is_u64() => Some(Value::Number(n)),
        Some(_) => {
            return Err(reject(
                Value::Null,
                RpcError::invalid("`id` must be an integer or a string"),
            ));
        }
    };
    let answer = id.clone().unwrap_or(Value::Null);

    if obj.remove("jsonrpc") != Some(Value::String("2.0".into())) {
        return Err(reject(
            answer,
            RpcError::invalid("`jsonrpc` must be \"2.0\""),
        ));
    }
    let method = match obj.remove("method") {
        Some(Value::String(m)) => m,
        _ => {
            return Err(reject(
                answer,
                RpcError::invalid("`method` must be a string"),
            ));
        }
    };
    let params = match obj.remove("params") {
        None => Map::new(),
        Some(Value::Object(p)) => p,
        Some(_) => {
            return Err(reject(
                answer,
                RpcError::invalid("`params` must be an object (named parameters)"),
            ));
        }
    };
    if let Some(extra) = obj.keys().next() {
        let shown: String = extra.chars().take(40).collect();
        return Err(reject(
            answer,
            RpcError::invalid(format!("unexpected member `{shown}`")),
        ));
    }
    Ok(match id {
        Some(id) => Message::Request(Request { id, method, params }),
        None => Message::Notification { method },
    })
}

/// A success response.
pub fn success(id: &Value, result: Value) -> Vec<u8> {
    to_bytes(&json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// An error response.
pub fn failure(id: &Value, error: &RpcError) -> Vec<u8> {
    to_bytes(&json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": error.code, "message": error.message, "data": error.data },
    }))
}

/// A server-to-client notification (events, §4.7).
pub fn notification(method: &str, params: Value) -> Vec<u8> {
    to_bytes(&json!({ "jsonrpc": "2.0", "method": method, "params": params }))
}

fn to_bytes(v: &Value) -> Vec<u8> {
    // Serialising a Value can't fail.
    serde_json::to_vec(v).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(s: &str) -> Request {
        match parse(s.as_bytes()) {
            Ok(Message::Request(r)) => r,
            other => panic!("expected a request, got {other:?}"),
        }
    }

    fn rejected(s: &[u8]) -> Rejection {
        parse(s).expect_err("should be rejected")
    }

    fn catalogue(r: &Rejection) -> &str {
        r.error.data["code"].as_str().unwrap()
    }

    #[test]
    fn valid_requests() {
        let r = req(r#"{"jsonrpc":"2.0","id":1,"method":"engine.hello","params":{"a":1}}"#);
        assert_eq!(r.id, json!(1));
        assert_eq!(r.method, "engine.hello");
        assert_eq!(r.params["a"], 1);
        assert_eq!(
            req(r#"{"jsonrpc":"2.0","id":"x-1","method":"m"}"#).id,
            json!("x-1")
        );
        assert!(
            req(r#"{"jsonrpc":"2.0","id":-5,"method":"m"}"#)
                .params
                .is_empty()
        );
        assert_eq!(
            req(r#"{"jsonrpc":"2.0","id":18446744073709551615,"method":"m"}"#).id,
            json!(u64::MAX)
        );
    }

    #[test]
    fn notifications_are_recognised() {
        assert_eq!(
            parse(br#"{"jsonrpc":"2.0","method":"note"}"#),
            Ok(Message::Notification {
                method: "note".into()
            })
        );
    }

    #[test]
    fn parse_errors_answer_with_null_id() {
        for bad in [&b"{"[..], b"", b"\xff\xfe", b"[1,", b"nul"] {
            let r = rejected(bad);
            assert_eq!(r.id, Value::Null);
            assert_eq!(r.error.code, code::PARSE_ERROR);
            assert_eq!(catalogue(&r), "PROTOCOL_PARSE_ERROR");
        }
    }

    #[test]
    fn invalid_requests() {
        let cases: &[(&str, Value)] = &[
            (r#"[{"jsonrpc":"2.0","id":1,"method":"m"}]"#, Value::Null), // batch
            (r#""text""#, Value::Null),
            (r#"{"jsonrpc":"2.0","id":null,"method":"m"}"#, Value::Null),
            (r#"{"jsonrpc":"2.0","id":1.5,"method":"m"}"#, Value::Null),
            (r#"{"jsonrpc":"2.0","id":true,"method":"m"}"#, Value::Null),
            (r#"{"jsonrpc":"2.0","id":{},"method":"m"}"#, Value::Null),
            (r#"{"id":7,"method":"m"}"#, json!(7)),
            (r#"{"jsonrpc":"1.0","id":7,"method":"m"}"#, json!(7)),
            (r#"{"jsonrpc":"2.0","id":7}"#, json!(7)),
            (r#"{"jsonrpc":"2.0","id":7,"method":3}"#, json!(7)),
            (
                r#"{"jsonrpc":"2.0","id":7,"method":"m","params":[1]}"#,
                json!(7),
            ),
            (
                r#"{"jsonrpc":"2.0","id":"a","method":"m","extra":1}"#,
                json!("a"),
            ),
        ];
        for (text, id) in cases {
            let r = rejected(text.as_bytes());
            assert_eq!(&r.id, id, "{text}");
            assert_eq!(r.error.code, code::INVALID_REQUEST, "{text}");
            assert_eq!(catalogue(&r), "PROTOCOL_INVALID_REQUEST", "{text}");
            assert_eq!(r.error.data["retryable"], false);
        }
    }

    #[test]
    fn deep_nesting_is_an_error_not_a_crash() {
        let deep = format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"m","params":{{"a":{}{}}}}}"#,
            "[".repeat(100_000),
            "]".repeat(100_000)
        );
        assert_eq!(rejected(deep.as_bytes()).error.code, code::PARSE_ERROR);
    }

    #[test]
    fn responses() {
        let ok: Value = serde_json::from_slice(&success(&json!(3), json!({"x":1}))).unwrap();
        assert_eq!(ok, json!({"jsonrpc":"2.0","id":3,"result":{"x":1}}));
        let e = RpcError::unknown_method("nope");
        let err: Value = serde_json::from_slice(&failure(&json!("i"), &e)).unwrap();
        assert_eq!(err["id"], "i");
        assert_eq!(err["error"]["code"], -32601);
        assert_eq!(err["error"]["data"]["code"], "PROTOCOL_UNKNOWN_METHOD");
        let n: Value = serde_json::from_slice(&notification("event", json!({"seq":1}))).unwrap();
        assert!(n.get("id").is_none());
        assert_eq!(n["method"], "event");
    }

    #[test]
    fn long_method_names_are_cut_in_errors() {
        let e = RpcError::unknown_method(&"m".repeat(10_000));
        assert!(e.message.len() < 200);
    }
}
