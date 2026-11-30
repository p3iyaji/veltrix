//! The operation registry (Engine Spec §4.4, §4.11, §4.12; backlog E04-05).
//!
//! Every operation's permission class, job flag, idempotency rule, allowed clients and input
//! schema are fixed here, generated from `schemas/ipc/v1` (`ipc::operations`). Clients can't
//! widen any of it. A request is accepted only for a method in [`crate::ipc::operations::OPERATIONS`]
//! that its client kind may call; everything else is `PROTOCOL_UNKNOWN_METHOD`.

use crate::ipc::handshake::ClientKind;
use crate::ipc::operations::OPERATIONS;

/// Permission class (Engine Spec §4.11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperationClass {
    /// Reads engine or project state.
    Read,
    /// Runs something on this computer.
    LocalExec,
    /// Writes to a repository.
    RepoWrite,
    /// Writes a secret.
    SecretWrite,
    /// Reads from a server.
    RemoteRead,
    /// Changes a server.
    RemoteChange,
    /// Needs a native confirmation (E04-08, E04-09).
    HighRisk,
}

impl OperationClass {
    /// The name used in the schemas.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::LocalExec => "local-exec",
            Self::RepoWrite => "repo-write",
            Self::SecretWrite => "secret-write",
            Self::RemoteRead => "remote-read",
            Self::RemoteChange => "remote-change",
            Self::HighRisk => "high-risk",
        }
    }

    /// Whether requests must carry `meta.operation_id` (everything but reads, §4.4).
    pub fn changes_state(self) -> bool {
        self != Self::Read
    }
}

/// One registered operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Operation {
    /// Method name.
    pub method: &'static str,
    /// Protocol minor that added it.
    pub since: &'static str,
    /// Permission class.
    pub class: OperationClass,
    /// Long-running: returns a job ID (§4.5).
    pub job: bool,
    /// Requires `meta.idempotency_key` (§4.9).
    pub idempotent: bool,
    /// Who may call it.
    pub clients: &'static [ClientKind],
    /// Whether params use the `{meta, input}` envelope (all but `engine.hello`).
    pub envelope: bool,
    /// The bundle definition its input is validated against.
    pub input: &'static str,
}

/// The operation for `method`, if `client` may call it.
pub fn lookup(method: &str, client: ClientKind) -> Option<&'static Operation> {
    OPERATIONS
        .iter()
        .find(|op| op.method == method && op.clients.contains(&client))
}

/// The operation for `method`, whoever calls it.
pub fn find(method: &str) -> Option<&'static Operation> {
    OPERATIONS.iter().find(|op| op.method == method)
}

/// `params.meta` (Engine Spec §4.4), validated.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Meta {
    /// Client-generated UUIDv7; required unless the operation is class `read`.
    pub operation_id: Option<String>,
    /// Defaults to `operation_id`.
    pub correlation_id: Option<String>,
    /// The project, for project-scoped operations.
    pub project_id: Option<String>,
    /// Required for idempotent operations (§4.9).
    pub idempotency_key: Option<String>,
    /// The client's time limit; the engine applies the lower of this and its own.
    pub timeout_ms: Option<u64>,
    /// The token from `approval.confirm`, when repeating a call that needed confirmation
    /// (§4.11).
    pub confirmation_token: Option<String>,
}

/// A request that passed the registry, the envelope and input validation.
#[derive(Debug, Clone)]
pub struct Call {
    /// The operation.
    pub operation: &'static Operation,
    /// Request metadata.
    pub meta: Meta,
    /// The input, valid against the operation's schema.
    pub input: serde_json::Map<String, serde_json::Value>,
    /// For logs, events, audit records and errors.
    pub correlation_id: String,
}

impl Call {
    /// The method name.
    pub fn method(&self) -> &'static str {
        self.operation.method
    }
}

/// Whether `s` is a UUID in canonical lowercase form.
pub fn is_uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_digit() || (b'a'..=b'f').contains(&b),
        })
}

/// The correlation ID for a raw request: `meta.correlation_id`, else `meta.operation_id`
/// (when they are UUIDs), else a new one.
pub fn correlation_id_of(params: &serde_json::Map<String, serde_json::Value>) -> String {
    let meta = params.get("meta");
    ["correlation_id", "operation_id"]
        .iter()
        .filter_map(|k| meta.and_then(|m| m.get(*k)).and_then(|v| v.as_str()))
        .find(|s| is_uuid(s))
        .map(str::to_owned)
        .or_else(|| crate::ipc::secret::uuid_v7().ok())
        .unwrap_or_default()
}

/// Checks a request for `operation` (§4.4): the `{meta, input}` envelope, `meta` (IDs as
/// UUIDs; `operation_id` unless class `read`; `idempotency_key` if idempotent), then `input`
/// against the operation's schema. Nothing reaches the handler before this passes.
pub fn prepare(
    operation: &'static Operation,
    params: &serde_json::Map<String, serde_json::Value>,
    correlation_id: String,
) -> Result<Call, crate::ipc::jsonrpc::RpcError> {
    use crate::ipc::jsonrpc::RpcError;
    use crate::validate::validate_ipc;
    use serde_json::{Map, Value};

    let empty = Value::Object(Map::new());
    if let Some(extra) = params.keys().find(|k| *k != "meta" && *k != "input") {
        return Err(RpcError::invalid_params(
            "params may only contain meta and input",
            &[(format!("/{extra}"), "isn't an allowed field".into())],
        ));
    }
    let meta_value = params.get("meta").unwrap_or(&empty);
    let input_value = params.get("input").unwrap_or(&empty);

    let mut problems: Vec<(String, String)> = validate_ipc("RequestMeta", meta_value)
        .into_iter()
        .map(|v| (format!("/meta{}", v.path), v.message))
        .collect();
    let text = |k: &str| meta_value.get(k).and_then(Value::as_str).map(str::to_owned);
    let meta = Meta {
        operation_id: text("operation_id"),
        correlation_id: text("correlation_id"),
        project_id: text("project_id"),
        idempotency_key: text("idempotency_key"),
        timeout_ms: meta_value.get("timeout_ms").and_then(Value::as_u64),
        confirmation_token: text("confirmation_token"),
    };
    for (key, value) in [
        ("operation_id", &meta.operation_id),
        ("correlation_id", &meta.correlation_id),
        ("project_id", &meta.project_id),
    ] {
        if value.as_deref().is_some_and(|v| !is_uuid(v)) {
            problems.push((format!("/meta/{key}"), "must be a lowercase UUID".into()));
        }
    }
    if operation.class.changes_state() && meta.operation_id.is_none() {
        problems.push((
            "/meta/operation_id".into(),
            format!("is required for {} operations", operation.class.as_str()),
        ));
    }
    if operation.idempotent && meta.idempotency_key.is_none() {
        problems.push((
            "/meta/idempotency_key".into(),
            "is required for this operation".into(),
        ));
    }
    problems.extend(
        validate_ipc(operation.input, input_value)
            .into_iter()
            .map(|v| (format!("/input{}", v.path), v.message)),
    );
    if !problems.is_empty() {
        return Err(RpcError::invalid_params(
            &format!("{} isn't valid", operation.method),
            &problems,
        ));
    }
    Ok(Call {
        operation,
        meta,
        input: input_value.as_object().cloned().unwrap_or_default(),
        correlation_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn params(v: serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
        v.as_object().unwrap().clone()
    }

    const OP: &str = "0193a4b2-0000-7000-8000-000000000001";

    #[test]
    fn lookup_respects_client_kinds() {
        assert!(lookup("engine.status", ClientKind::Desktop).is_some());
        assert!(lookup("engine.status", ClientKind::Trigger).is_none());
        assert!(lookup("engine.hello", ClientKind::GitCredential).is_some());
        assert!(
            lookup("deploy.start", ClientKind::Desktop).is_none(),
            "not registered yet"
        );
    }

    #[test]
    fn state_changing_operations_need_an_operation_id() {
        let op = find("engine.shutdown").unwrap();
        let e = prepare(op, &params(json!({"input": {"mode": "drain"}})), "c".into()).unwrap_err();
        assert_eq!(e.data["code"], "PROTOCOL_INVALID_PARAMS");
        assert_eq!(
            e.data["details"]["violations"][0]["path"],
            "/meta/operation_id"
        );
        let call = prepare(
            op,
            &params(json!({"meta": {"operation_id": OP}, "input": {"mode": "drain"}})),
            "c".into(),
        )
        .unwrap();
        assert_eq!(call.input["mode"], "drain");
        assert_eq!(call.meta.operation_id.as_deref(), Some(OP));
    }

    #[test]
    fn reads_need_no_meta_and_input_defaults_to_empty() {
        let op = find("engine.status").unwrap();
        assert!(prepare(op, &params(json!({})), "c".into()).is_ok());
    }

    #[test]
    fn every_problem_is_reported_with_its_path() {
        let op = find("audit.list").unwrap();
        let e = prepare(
            op,
            &params(
                json!({"meta": {"correlation_id": "NOT-A-UUID", "colour": 1},
                           "input": {"limit": 0}}),
            ),
            "c".into(),
        )
        .unwrap_err();
        let paths: Vec<&str> = e.data["details"]["violations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["path"].as_str().unwrap())
            .collect();
        assert_eq!(
            paths,
            ["/meta/colour", "/meta/correlation_id", "/input/limit"]
        );
        let e = prepare(op, &params(json!({"limit": 5})), "c".into()).unwrap_err();
        assert_eq!(e.data["details"]["violations"][0]["path"], "/limit");
    }

    #[test]
    fn correlation_ids_come_from_meta_when_valid() {
        let c = correlation_id_of(&params(json!({"meta": {"operation_id": OP}})));
        assert_eq!(c, OP);
        let c = correlation_id_of(&params(json!({"meta": {"correlation_id": "bad"}})));
        assert!(is_uuid(&c) && c != "bad");
    }

    #[test]
    fn uuids_are_canonical() {
        assert!(is_uuid(OP));
        assert!(!is_uuid(&OP.to_uppercase()));
        assert!(!is_uuid("0193a4b2000070008000000000000001"));
    }
}
