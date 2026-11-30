//! The engine's own log (Engine Spec §15.1; backlog E03-09): JSON lines with connection and
//! correlation IDs, debug switched on over IPC, no session token.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::time::{Duration, Instant};

use common::{Home, call, connect, hello, start_engine, token_of};
use serde_json::{Value, json};

/// All JSON lines of the newest log file, once one matching `pred` has been written.
fn wait_for_line(home: &Home, pred: impl Fn(&Value) -> bool) -> Vec<Value> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let lines: Vec<Value> = veltrix_core::logging::newest_log(&home.logs())
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        if lines.iter().any(&pred) {
            return lines;
        }
        assert!(
            Instant::now() < deadline,
            "no matching log line in {lines:#?}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn message(v: &Value) -> &str {
    v["fields"]["message"].as_str().unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_engine_logs_json_with_ids_and_debug_can_be_switched_on() {
    let home = Home::new("engine-log");
    let (_engine, endpoint) = start_engine(&home);
    let token = token_of(&home);

    let ready = wait_for_line(&home, |v| message(v) == "engine ready");
    let line = ready.iter().find(|v| message(v) == "engine ready").unwrap();
    assert_eq!(line["level"], "INFO");
    assert!(line["timestamp"].as_str().unwrap().ends_with('Z'));

    let mut s = connect(&endpoint).await;
    let reply = hello(&mut s, &token, "desktop").await;
    let connection_id = reply["result"]["connection_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let lines = wait_for_line(&home, |v| message(v) == "client connected");
    let connected = lines
        .iter()
        .find(|v| message(v) == "client connected")
        .unwrap();
    assert_eq!(connected["span"]["connection_id"], connection_id.as_str());

    // At info, requests aren't logged; switch debug on for an hour.
    let on = call(&mut s, 1, "engine.debug_logging", json!({"enabled": true})).await;
    assert_eq!(on["result"]["level"], "debug", "{on}");
    assert!(on["result"]["debug_until"].as_str().is_some());
    let status = call(&mut s, 2, "engine.status", json!({})).await;
    assert_eq!(status["result"]["log_level"], "debug");

    let lines = wait_for_line(&home, |v| {
        v["level"] == "DEBUG" && v["span"]["operation"] == "engine.status"
    });
    let request = lines
        .iter()
        .find(|v| v["level"] == "DEBUG" && v["span"]["operation"] == "engine.status")
        .unwrap();
    assert!(
        request["span"]["correlation_id"].as_str().unwrap().len() == 36,
        "a UUID per request: {request}"
    );
    let spans = request["spans"].as_array().unwrap();
    assert_eq!(spans[0]["connection_id"], connection_id.as_str());

    let off = call(&mut s, 3, "engine.debug_logging", json!({"enabled": false})).await;
    assert_eq!(off["result"]["level"], "info");
    assert!(off["result"]["debug_until"].is_null());

    let text =
        std::fs::read_to_string(veltrix_core::logging::newest_log(&home.logs()).unwrap()).unwrap();
    assert!(
        !text.contains(&token),
        "the session token never reaches the log"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_token_is_logged_without_the_token() {
    let home = Home::new("engine-log-auth");
    let (_engine, endpoint) = start_engine(&home);
    let mut s = connect(&endpoint).await;
    let wrong = "wrong-token-0123456789-0123456789-0123456789";
    let reply = hello(&mut s, wrong, "desktop").await;
    assert_eq!(reply["error"]["data"]["code"], "AUTH_INVALID_TOKEN");
    let lines = wait_for_line(&home, |v| message(v) == "handshake refused");
    let refused = lines
        .iter()
        .find(|v| message(v) == "handshake refused")
        .unwrap();
    assert_eq!(refused["fields"]["code"], "AUTH_INVALID_TOKEN");
    let all = serde_json::to_string(&lines).unwrap();
    assert!(!all.contains(wrong));
}
