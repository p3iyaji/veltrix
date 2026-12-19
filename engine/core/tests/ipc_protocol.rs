//! With the real binary. E04-02: 4-byte length frames, 4 MiB limit, JSON-RPC 2.0.
//! E04-03: `engine.hello` first, token from `engine.json`, a new token each start.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;

use common::*;

#[tokio::test(flavor = "multi_thread")]
async fn requests_get_json_rpc_responses() {
    let home = Home::new("rpc");
    let (_engine, endpoint) = start_engine(&home);
    let mut c = connect(&endpoint).await;
    assert_eq!(
        hello(&mut c, &token_of(&home), "desktop").await["result"]["protocol"],
        "1.0"
    );

    // A well-formed request for an operation that doesn't exist.
    c.write_all(&frame(
        br#"{"jsonrpc":"2.0","id":7,"method":"example.not_an_operation"}"#,
    ))
    .await
    .unwrap();
    let r = read_reply(&mut c).await;
    assert_eq!(r["jsonrpc"], "2.0");
    assert_eq!(r["id"], 7);
    assert_eq!(r["error"]["code"], -32601);
    assert_eq!(r["error"]["data"]["code"], "PROTOCOL_UNKNOWN_METHOD");

    // Invalid JSON: parse error with a null id; the connection stays usable.
    c.write_all(&frame(b"{oops")).await.unwrap();
    let r = read_reply(&mut c).await;
    assert_eq!(r["id"], Value::Null);
    assert_eq!(r["error"]["code"], -32700);

    // Two requests in one write are answered in order.
    let mut two = frame(br#"{"jsonrpc":"2.0","id":"a","method":"x"}"#);
    two.extend(frame(
        br#"{"jsonrpc":"2.0","id":"b","method":"x","params":[]}"#,
    ));
    c.write_all(&two).await.unwrap();
    assert_eq!(read_reply(&mut c).await["id"], json!("a"));
    let r = read_reply(&mut c).await;
    assert_eq!(r["id"], json!("b"));
    assert_eq!(r["error"]["data"]["code"], "PROTOCOL_INVALID_REQUEST");
}

#[tokio::test(flavor = "multi_thread")]
async fn oversized_frame_is_refused_and_connection_closed() {
    let home = Home::new("big");
    let (_engine, endpoint) = start_engine(&home);
    let mut c = connect(&endpoint).await;
    c.write_all(&(4 * 1024 * 1024 + 1u32).to_be_bytes())
        .await
        .unwrap();
    let r = read_reply(&mut c).await;
    assert_eq!(r["id"], Value::Null);
    assert_eq!(r["error"]["data"]["code"], "PROTOCOL_FRAME_TOO_LARGE");
    assert!(closed_within(&mut c, std::time::Duration::from_secs(5)).await);

    // The engine is still serving other connections.
    let mut c2 = connect(&endpoint).await;
    hello(&mut c2, &token_of(&home), "desktop").await;
    c2.write_all(&frame(br#"{"jsonrpc":"2.0","id":1,"method":"x"}"#))
        .await
        .unwrap();
    assert_eq!(read_reply(&mut c2).await["id"], 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_four_mib_frame_is_accepted() {
    let home = Home::new("max");
    let (_engine, endpoint) = start_engine(&home);
    let mut c = connect(&endpoint).await;
    hello(&mut c, &token_of(&home), "desktop").await;
    let prefix = br#"{"jsonrpc":"2.0","id":9,"method":"x","params":{"pad":""#;
    let suffix = br#""}}"#;
    let pad = 4 * 1024 * 1024 - prefix.len() - suffix.len();
    let mut payload = prefix.to_vec();
    payload.extend(std::iter::repeat_n(b'p', pad));
    payload.extend_from_slice(suffix);
    assert_eq!(payload.len(), 4 * 1024 * 1024);
    c.write_all(&frame(&payload)).await.unwrap();
    assert_eq!(read_reply(&mut c).await["id"], 9);
}

#[tokio::test(flavor = "multi_thread")]
async fn handshake_with_the_token_from_engine_json() {
    let home = Home::new("hello");
    let (engine, endpoint) = start_engine(&home);
    let token = token_of(&home);
    assert_eq!(token.len(), 43);

    // Without engine.hello first, the connection is refused.
    let mut c = connect(&endpoint).await;
    c.write_all(&frame(
        br#"{"jsonrpc":"2.0","id":1,"method":"engine.status"}"#,
    ))
    .await
    .unwrap();
    let r = read_reply(&mut c).await;
    assert_eq!(r["error"]["data"]["code"], "PROTOCOL_HANDSHAKE_REQUIRED");
    assert!(closed_within(&mut c, std::time::Duration::from_secs(5)).await);

    // A wrong token is refused and the connection closed.
    let mut c = connect(&endpoint).await;
    let r = hello(&mut c, "not-the-token", "desktop").await;
    assert_eq!(r["error"]["data"]["code"], "AUTH_INVALID_TOKEN");
    assert!(closed_within(&mut c, std::time::Duration::from_secs(5)).await);

    // The right token works.
    let mut c = connect(&endpoint).await;
    let r = hello(&mut c, &token, "desktop").await;
    assert_eq!(r["result"]["state"], "ready");
    assert_eq!(r["result"]["connection_id"].as_str().unwrap().len(), 36);
    drop(c);

    // A restarted engine has a new token; the old one no longer works.
    drop(engine);
    let (_engine2, endpoint2) = start_engine(&home);
    let new_token = token_of(&home);
    assert_ne!(new_token, token);
    let mut c = connect(&endpoint2).await;
    let r = hello(&mut c, &token, "desktop").await;
    assert_eq!(r["error"]["data"]["code"], "AUTH_INVALID_TOKEN");
}

#[tokio::test(flavor = "multi_thread")]
async fn trigger_clients_only_reach_trigger_fire() {
    let home = Home::new("kinds");
    let (_engine, endpoint) = start_engine(&home);
    let mut c = connect(&endpoint).await;
    hello(&mut c, &token_of(&home), "trigger").await;
    c.write_all(&frame(
        br#"{"jsonrpc":"2.0","id":1,"method":"deploy.start","params":{}}"#,
    ))
    .await
    .unwrap();
    assert_eq!(
        read_reply(&mut c).await["error"]["data"]["code"],
        "PROTOCOL_UNKNOWN_METHOD"
    );
}
