//! The IPC contract (Engine Spec §4.10; backlog E04-04): the schemas in `schemas/ipc/v1` and
//! the running engine agree.
//! - every method the engine serves has a schema, and every schema a method;
//! - real responses parse into the types generated from the schemas (which reject unknown
//!   fields), and requests built from the generated params types are accepted;
//! - errors parse as the schema's `RpcError` and use known codes.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::collections::BTreeSet;

use common::{Home, call, connect, frame, hello, read_reply, start_engine, token_of};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use veltrix_core::ipc::types::{
    AuditExportParams, AuditExportResult, AuditListParams, AuditListResult, AuditVerifyResult,
    EngineDebugLoggingParams, EngineDebugLoggingResult, EngineHelloResult, EngineShutdownParams,
    EngineShutdownParamsMode, EngineShutdownResult, EngineStatusResult, KnownErrorCode, RpcError,
};

const SHARED: &[&str] = &["common", "errors", "events"];

fn schema_methods() -> BTreeSet<String> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../schemas/ipc/v1");
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| {
            let name = e.unwrap().file_name().to_string_lossy().into_owned();
            name.strip_suffix(".json").map(str::to_owned)
        })
        .filter(|m| !SHARED.contains(&m.as_str()))
        .collect()
}

#[test]
fn every_served_method_has_a_schema_and_back() {
    let served: BTreeSet<String> = veltrix_core::ops::METHODS
        .iter()
        .chain([&veltrix_core::ipc::handshake::HELLO])
        .map(|m| (*m).to_owned())
        .collect();
    assert_eq!(served, schema_methods());
}

/// The result of `reply`, parsed strictly into `T`.
fn result<T: DeserializeOwned>(reply: &Value) -> T {
    assert!(reply.get("error").is_none(), "unexpected error: {reply}");
    serde_json::from_value(reply["result"].clone())
        .unwrap_or_else(|e| panic!("result doesn't match its schema: {e}\n{reply}"))
}

fn error(reply: &Value) -> RpcError {
    let e: RpcError = serde_json::from_value(reply["error"].clone())
        .unwrap_or_else(|e| panic!("error doesn't match errors.json: {e}\n{reply}"));
    let known: Result<KnownErrorCode, _> = serde_json::from_value(json!(e.data.code));
    assert!(known.is_ok(), "unknown error code {}", e.data.code);
    e
}

fn params<T: serde::Serialize>(p: T) -> Value {
    serde_json::to_value(p).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_engine_speaks_its_schemas() {
    let home = Home::new("contract");
    let (_engine, endpoint) = start_engine(&home);
    let mut c = connect(&endpoint).await;

    let _: EngineHelloResult = result(&hello(&mut c, &token_of(&home), "desktop").await);
    let _: EngineStatusResult = result(&call(&mut c, 1, "engine.status", json!({})).await);

    let on = EngineDebugLoggingParams { enabled: true };
    let r: EngineDebugLoggingResult =
        result(&call(&mut c, 2, "engine.debug_logging", params(on)).await);
    assert!(r.debug_until.is_some());

    let export = home.0.join("contract.jsonl");
    let p = AuditExportParams {
        path: export.to_string_lossy().into_owned(),
    };
    let r: AuditExportResult = result(&call(&mut c, 3, "audit.export", params(p)).await);
    assert_eq!(r.records, 0);

    let p = AuditListParams {
        after_seq: 0,
        limit: std::num::NonZeroU64::new(10).unwrap(),
    };
    let r: AuditListResult = result(&call(&mut c, 4, "audit.list", params(p)).await);
    assert_eq!(r.records.len(), 1, "the export was audited");
    let v: AuditVerifyResult = result(&call(&mut c, 5, "audit.verify", json!({})).await);
    assert!(v.ok);

    // Errors: a protocol error and a VELTRIX error both match errors.json.
    let e = error(&call(&mut c, 6, "engine.shutdown", json!({"mode": "now"})).await);
    assert_eq!(e.code, -32602);
    let e = error(
        &call(
            &mut c,
            7,
            "audit.export",
            params(AuditExportParams {
                path: export.to_string_lossy().into_owned(),
            }),
        )
        .await,
    );
    assert_eq!(e.data.code, "AUDIT_EXPORT_FAILED");
    let e = error(&call(&mut c, 8, "no.such.method", json!({})).await);
    assert_eq!(e.data.code, "PROTOCOL_UNKNOWN_METHOD");

    let p = EngineShutdownParams {
        mode: EngineShutdownParamsMode::Drain,
    };
    let _: EngineShutdownResult = result(&call(&mut c, 9, "engine.shutdown", params(p)).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn handshake_errors_match_errors_json() {
    let home = Home::new("contract-auth");
    let (_engine, endpoint) = start_engine(&home);
    let mut c = connect(&endpoint).await;
    let e = error(&hello(&mut c, "wrong-token", "desktop").await);
    assert_eq!(e.data.code, "AUTH_INVALID_TOKEN");

    // Not hello first, and garbage: both answered per errors.json.
    let mut c = connect(&endpoint).await;
    c.write_all(&frame(b"{not json")).await.unwrap();
    let e = error(&read_reply(&mut c).await);
    assert_eq!(e.data.code, "PROTOCOL_PARSE_ERROR");
}
