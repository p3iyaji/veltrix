//! E03-02 acceptance with the real binary: lifecycle states, `engine.shutdown {mode}`, and OS
//! shutdown signals handled as *cancel safely*.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use serde_json::json;

use common::*;

#[tokio::test(flavor = "multi_thread")]
async fn status_reports_ready() {
    let home = Home::new("status");
    let (_engine, endpoint) = start_engine(&home);
    let mut c = connect(&endpoint).await;
    let h = hello(&mut c, &token_of(&home), "desktop").await;
    assert_eq!(h["result"]["state"], "ready");
    let r = call(&mut c, 1, "engine.status", json!({})).await;
    assert_eq!(r["result"]["state"], "ready");
    assert_eq!(r["result"]["active_jobs"], 0);
}

async fn shutdown_via_ipc(mode: &str, expected_state: &str) {
    let home = Home::new(&format!("shut-{mode}"));
    let (mut engine, endpoint) = start_engine(&home);
    let mut c = connect(&endpoint).await;
    hello(&mut c, &token_of(&home), "desktop").await;

    let r = call(&mut c, 1, "engine.shutdown", json!({"mode": mode})).await;
    assert_eq!(r["result"]["state"], expected_state, "{r}");

    // No jobs are running, so the engine exits at once, cleanly, and tidies up.
    assert_eq!(wait_engine_exit(&mut engine, 10), Some(0));
    assert!(!home.run().join("engine.json").exists());
    #[cfg(unix)]
    assert!(!home.run().join("engine.sock").exists());
    assert!(closed_within(&mut c, std::time::Duration::from_secs(2)).await);

    // The lock was released: a new engine starts.
    let (_again, _) = start_engine(&home);
}

#[tokio::test(flavor = "multi_thread")]
async fn shutdown_cancel_exits_cleanly() {
    shutdown_via_ipc("cancel", "stopping").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn shutdown_drain_exits_when_idle() {
    shutdown_via_ipc("drain", "draining").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn shutdown_needs_a_valid_mode_and_the_desktop() {
    let home = Home::new("shut-bad");
    let (_engine, endpoint) = start_engine(&home);
    let mut c = connect(&endpoint).await;
    hello(&mut c, &token_of(&home), "desktop").await;
    let r = call(&mut c, 1, "engine.shutdown", json!({"mode": "now"})).await;
    assert_eq!(r["error"]["code"], -32602);

    // Git hooks can't stop the engine.
    let mut t = connect(&endpoint).await;
    hello(&mut t, &token_of(&home), "trigger").await;
    let r = call(&mut t, 1, "engine.shutdown", json!({"mode": "cancel"})).await;
    assert_eq!(r["error"]["data"]["code"], "PROTOCOL_UNKNOWN_METHOD");
    let r = call(&mut c, 2, "engine.status", json!({})).await;
    assert_eq!(r["result"]["state"], "ready");
}

#[cfg(unix)]
#[test]
fn sigterm_is_a_safe_cancel() {
    for sig in ["TERM", "INT", "HUP"] {
        let home = Home::new(&format!("sig-{sig}"));
        let (mut engine, _) = start_engine(&home);
        let status = std::process::Command::new("kill")
            .args([format!("-{sig}"), engine.0.id().to_string()])
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(wait_engine_exit(&mut engine, 10), Some(0), "SIG{sig}");
        assert!(!home.run().join("engine.json").exists(), "SIG{sig}");
    }
}
