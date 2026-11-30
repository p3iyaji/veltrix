//! E04-02 acceptance with the real binary: 4-byte length frames, 4 MiB limit, JSON-RPC 2.0.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use common::*;

fn frame(payload: &[u8]) -> Vec<u8> {
    let mut v = (payload.len() as u32).to_be_bytes().to_vec();
    v.extend_from_slice(payload);
    v
}

async fn read_reply<S: tokio::io::AsyncRead + Unpin>(s: &mut S) -> Value {
    let mut header = [0u8; 4];
    s.read_exact(&mut header).await.unwrap();
    let mut body = vec![0u8; u32::from_be_bytes(header) as usize];
    s.read_exact(&mut body).await.unwrap();
    serde_json::from_slice(&body).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn requests_get_json_rpc_responses() {
    let home = Home::new("rpc");
    let (_engine, endpoint) = start_engine(&home);
    let mut c = connect(&endpoint).await;

    // A well-formed request for an operation that doesn't exist yet.
    c.write_all(&frame(
        br#"{"jsonrpc":"2.0","id":7,"method":"engine.status"}"#,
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
