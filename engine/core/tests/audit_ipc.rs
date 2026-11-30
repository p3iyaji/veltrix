//! `audit.list`, `audit.verify` and `audit.export` against the real engine (Engine Spec §14;
//! backlog E05-08).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{Home, call, connect, hello, start_engine, token_of};
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn export_is_audited_and_verifiable() {
    let home = Home::new("audit");
    let (_engine, endpoint) = start_engine(&home);
    let mut c = connect(&endpoint).await;
    hello(&mut c, &token_of(&home), "desktop").await;

    let v = call(&mut c, 1, "audit.verify", json!({})).await;
    assert_eq!(v["result"]["ok"], true, "{v}");
    assert_eq!(v["result"]["checked"], 0);

    // The first export is empty and is itself recorded.
    let first = home.0.join("audit-1.jsonl");
    let r = call(&mut c, 2, "audit.export", json!({"path": first})).await;
    assert_eq!(r["result"]["records"], 0, "{r}");
    let list = call(&mut c, 3, "audit.list", json!({})).await;
    let records = list["result"]["records"].as_array().unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["action"], "audit.export");
    assert_eq!(records[0]["actor"], "local-user");
    assert_eq!(records[0]["prev_hash"], "0".repeat(64));
    assert_eq!(list["result"]["next_after_seq"], 1);

    // A second export contains that record and verifies independently.
    let second = home.0.join("audit-2.jsonl");
    let r = call(&mut c, 4, "audit.export", json!({"path": second})).await;
    assert_eq!(r["result"]["records"], 1);
    let file = std::fs::File::open(&second).unwrap();
    assert_eq!(
        veltrix_core::audit::verify_export(std::io::BufReader::new(file)),
        Ok(1)
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&second).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    // Existing files are never overwritten; paths must be absolute.
    let r = call(&mut c, 5, "audit.export", json!({"path": second})).await;
    assert_eq!(r["error"]["data"]["code"], "AUDIT_EXPORT_FAILED", "{r}");
    let r = call(&mut c, 6, "audit.export", json!({"path": "relative.jsonl"})).await;
    assert_eq!(r["error"]["data"]["code"], "PROTOCOL_INVALID_PARAMS");

    let v = call(&mut c, 7, "audit.verify", json!({})).await;
    assert_eq!(v["result"]["ok"], true);
    assert_eq!(v["result"]["checked"], 2);

    let r = call(&mut c, 8, "audit.list", json!({"limit": 501})).await;
    assert_eq!(r["error"]["data"]["code"], "PROTOCOL_INVALID_PARAMS");
    let r = call(&mut c, 9, "audit.list", json!({"after_seq": 1, "limit": 1})).await;
    assert_eq!(r["result"]["records"][0]["seq"], 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn hook_clients_cannot_read_the_audit_log() {
    let home = Home::new("audit-trigger");
    let (_engine, endpoint) = start_engine(&home);
    let mut c = connect(&endpoint).await;
    hello(&mut c, &token_of(&home), "trigger").await;
    let r = call(&mut c, 1, "audit.list", json!({})).await;
    assert_eq!(r["error"]["data"]["code"], "PROTOCOL_UNKNOWN_METHOD");
}
