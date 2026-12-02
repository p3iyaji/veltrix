//! Events against the real engine (Engine Spec §4.7; backlog E04-06): subscribe with replay,
//! live delivery between replies, the epoch, and the event schema.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{Home, call, connect, hello, read_reply, start_engine, token_of};
use serde_json::{Value, json};
use veltrix_core::ipc::types::{EngineStateData, Event, EventsSubscribeResult, GitStatus};

fn event(v: &Value) -> Event {
    assert_eq!(v["method"], "event", "{v}");
    serde_json::from_value(v["params"].clone())
        .unwrap_or_else(|e| panic!("event doesn't match events.json: {e}\n{v}"))
}

fn state_of(e: &Event) -> String {
    let d: EngineStateData = serde_json::from_value(Value::Object(e.data.clone())).unwrap();
    serde_json::to_value(d.state)
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn engine_state_is_replayed_then_streamed_live() {
    let home = Home::new("events");
    let (_engine, endpoint) = start_engine(&home);
    let token = token_of(&home);
    let mut watcher = connect(&endpoint).await;
    hello(&mut watcher, &token, "desktop").await;

    let reply = call(
        &mut watcher,
        1,
        "events.subscribe",
        json!({"topics": [{"topic": "engine", "after_seq": 0}]}),
    )
    .await;
    let result: EventsSubscribeResult =
        serde_json::from_value(reply["result"].clone()).unwrap_or_else(|e| panic!("{e}: {reply}"));
    let epoch = result.epoch.clone();
    let replayed = result.topics[0].replayed;
    assert!(result.topics[0].complete);
    assert!(replayed >= 1, "the engine's start-up states");

    // The replay follows the result, in seq order. Its last state is `ready`. Git detection
    // (E07-01) runs alongside start-up, so its `git` event may come anywhere.
    let mut last = None;
    let mut git = None;
    for expected_seq in 1..=replayed {
        let e = event(&read_reply(&mut watcher).await);
        assert_eq!((e.topic.as_str(), e.seq.get()), ("engine", expected_seq));
        assert_eq!(e.epoch.to_string(), epoch.to_string());
        match e.type_.as_str() {
            "git" => git = Some(e),
            _ => last = Some(state_of(&e)),
        }
    }
    assert_eq!(last.as_deref(), Some("ready"));
    // Nothing else happens on the topic before the drain, so if detection was still running,
    // its event is the next one.
    let mut seq = replayed;
    if git.is_none() {
        let e = event(&read_reply(&mut watcher).await);
        assert_eq!((e.type_.as_str(), e.seq.get()), ("git", replayed + 1));
        seq = e.seq.get();
        git = Some(e);
    }

    // Another client asks the engine to drain; the watcher sees it live.
    let mut other = connect(&endpoint).await;
    hello(&mut other, &token, "desktop").await;
    let r = call(&mut other, 1, "engine.shutdown", json!({"mode": "drain"})).await;
    assert_eq!(r["result"]["state"], "draining", "{r}");
    let e = event(&read_reply(&mut watcher).await);
    assert_eq!(
        (state_of(&e), e.seq.get()),
        ("draining".to_owned(), seq + 1)
    );
    let e = event(&read_reply(&mut watcher).await);
    assert_eq!(state_of(&e), "stopping");

    // The detection result matches the schema (the test machine has Git).
    let git = git.expect("a git event on the engine topic");
    let status: GitStatus = serde_json::from_value(Value::Object(git.data.clone())).unwrap();
    assert_eq!(
        serde_json::to_value(&status).unwrap()["state"],
        "ready",
        "{status:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn only_real_topics_and_desktop_clients_can_subscribe() {
    let home = Home::new("events-bad");
    let (_engine, endpoint) = start_engine(&home);
    let token = token_of(&home);
    let mut c = connect(&endpoint).await;
    hello(&mut c, &token, "desktop").await;
    let r = call(
        &mut c,
        1,
        "events.subscribe",
        json!({"topics": [{"topic": "secrets"}]}),
    )
    .await;
    assert_eq!(r["error"]["data"]["code"], "PROTOCOL_INVALID_PARAMS", "{r}");
    let r = call(&mut c, 2, "events.subscribe", json!({"topics": []})).await;
    assert_eq!(
        r["error"]["data"]["details"]["violations"][0]["message"],
        "must have at least 1 items"
    );
    let r = call(
        &mut c,
        3,
        "events.unsubscribe",
        json!({"topics": ["engine"]}),
    )
    .await;
    assert_eq!(r["result"], json!({}));

    let mut hook = connect(&endpoint).await;
    hello(&mut hook, &token, "trigger").await;
    let r = call(
        &mut hook,
        1,
        "events.subscribe",
        json!({"topics": [{"topic": "engine"}]}),
    )
    .await;
    assert_eq!(r["error"]["data"]["code"], "PROTOCOL_UNKNOWN_METHOD");
}
