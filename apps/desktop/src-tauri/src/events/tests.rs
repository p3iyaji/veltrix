#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::*;

/// A fake engine: answers `events.*` as the real one does, sends events on the current
/// connection, and can drop it or refuse new ones.
#[derive(Default)]
struct Server {
    epoch: Mutex<String>,
    up: AtomicBool,
    requests: Mutex<Vec<(String, Value)>>,
    link: Mutex<Option<mpsc::UnboundedSender<Option<Incoming>>>>,
}

impl Server {
    fn new(epoch: &str) -> Arc<Self> {
        let s = Self::default();
        *s.epoch.lock().unwrap() = epoch.into();
        s.up.store(true, Ordering::SeqCst);
        Arc::new(s)
    }

    fn event(&self, topic: &str, seq: u64) {
        let epoch = self.epoch.lock().unwrap().clone();
        self.send(Incoming::Event(json!({
            "topic": topic, "seq": seq, "ts": "t", "epoch": epoch, "type": "state", "data": {}
        })));
    }

    fn send(&self, m: Incoming) {
        if let Some(tx) = self.link.lock().unwrap().as_ref() {
            let _ = tx.send(Some(m));
        }
    }

    /// Drops the connection, as an engine restart does.
    fn drop_link(&self) {
        if let Some(tx) = self.link.lock().unwrap().take() {
            let _ = tx.send(None);
        }
    }

    fn requests(&self) -> Vec<(String, Value)> {
        self.requests.lock().unwrap().clone()
    }
}

struct FakeLink {
    server: Arc<Server>,
    tx: mpsc::UnboundedSender<Option<Incoming>>,
    rx: mpsc::UnboundedReceiver<Option<Incoming>>,
    next: u64,
}

impl Link for FakeLink {
    async fn send(&mut self, method: &str, input: Value) -> Result<u64, ClientError> {
        self.server
            .requests
            .lock()
            .unwrap()
            .push((method.to_owned(), input.clone()));
        self.next += 1;
        let id = self.next;
        let epoch = self.server.epoch.lock().unwrap().clone();
        let topics = input["topics"].as_array().cloned().unwrap_or_default();
        let result = if topics.iter().any(|t| t["topic"] == "bad" || t == "bad") {
            Err(RpcError::invalid_params("isn't a topic", &[]))
        } else if method == "events.subscribe" {
            let topics: Vec<Value> = topics
                .iter()
                .map(|t| json!({"topic": t["topic"], "replayed": 0, "complete": true, "last_seq": 5}))
                .collect();
            Ok(json!({ "epoch": epoch, "topics": topics }))
        } else {
            Ok(json!({}))
        };
        let _ = self.tx.send(Some(Incoming::Response { id, result }));
        Ok(id)
    }

    async fn recv(&mut self) -> Option<Result<Incoming, ClientError>> {
        match self.rx.recv().await {
            Some(Some(m)) => Some(Ok(m)),
            _ => None,
        }
    }
}

impl Connect for Arc<Server> {
    type Link = FakeLink;

    async fn connect(&self) -> Result<FakeLink, String> {
        if !self.up.load(Ordering::SeqCst) {
            return Err("it isn't running".into());
        }
        let (tx, rx) = mpsc::unbounded_channel();
        *self.link.lock().unwrap() = Some(tx.clone());
        Ok(FakeLink {
            server: Arc::clone(self),
            tx,
            rx,
            next: 0,
        })
    }
}

type Emitted = Arc<Mutex<Vec<(&'static str, Value)>>>;

fn hub(server: &Arc<Server>) -> (Events, Emitted) {
    let emitted: Emitted = Arc::default();
    let sink = Arc::clone(&emitted);
    let (events, run) = Events::new(Arc::clone(server), move |name, v: &Value| {
        sink.lock().unwrap().push((name, v.clone()));
    });
    tokio::spawn(run);
    (events, emitted)
}

fn wanted(topic: &str) -> Wanted {
    Wanted {
        topic: topic.into(),
        after_seq: None,
        epoch: None,
    }
}

/// The seqs of `topic` the page received.
fn seqs(emitted: &Emitted, topic: &str) -> Vec<u64> {
    emitted
        .lock()
        .unwrap()
        .iter()
        .filter(|(n, v)| *n == EVENT && v["topic"] == topic)
        .map(|(_, v)| v["seq"].as_u64().unwrap())
        .collect()
}

/// Waits until `ok` holds, for at most 5 s.
async fn until(mut ok: impl FnMut() -> bool) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !ok() {
        assert!(tokio::time::Instant::now() < deadline, "timed out");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn events_reach_the_page_once_and_only_for_its_topics() {
    let server = Server::new("e1");
    let (events, emitted) = hub(&server);
    let r = events.subscribe(vec![wanted("engine")]).await.unwrap();
    assert_eq!(r["topics"][0]["last_seq"], 5);
    for seq in [4, 5, 6, 6, 7] {
        server.event("engine", seq);
    }
    server.event("job/other", 9);
    until(|| seqs(&emitted, "engine").len() >= 2).await;
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(
        seqs(&emitted, "engine"),
        [6, 7],
        "at or below last_seq, or repeated: dropped"
    );
    assert!(seqs(&emitted, "job/other").is_empty());

    events.unsubscribe(vec!["engine".into()]).await.unwrap();
    server.event("engine", 8);
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(seqs(&emitted, "engine"), [6, 7]);
}

#[tokio::test]
async fn a_reconnect_resumes_after_the_last_event_and_epoch() {
    let server = Server::new("e1");
    let (events, emitted) = hub(&server);
    events.subscribe(vec![wanted("engine")]).await.unwrap();
    server.event("engine", 6);
    until(|| seqs(&emitted, "engine") == [6]).await;

    // The engine restarts: a new epoch, and the in-memory topic counts from 1 again.
    *server.epoch.lock().unwrap() = "e2".into();
    server.drop_link();
    until(|| server.requests().len() >= 2).await;
    let (method, input) = server.requests()[1].clone();
    assert_eq!(method, "events.subscribe");
    assert_eq!(
        input,
        json!({"topics": [{"topic": "engine", "after_seq": 6, "epoch": "e1"}]})
    );
    until(|| emitted.lock().unwrap().iter().any(|(n, _)| *n == RESUMED)).await;
    server.event("engine", 1);
    until(|| seqs(&emitted, "engine") == [6, 1]).await;
}

#[tokio::test]
async fn a_subscription_made_while_the_engine_is_away_follows_it_back() {
    let server = Server::new("e1");
    server.up.store(false, Ordering::SeqCst);
    let (events, emitted) = hub(&server);
    let e = events.subscribe(vec![wanted("engine")]).await.unwrap_err();
    assert_eq!(e.data["code"], "ENGINE_UNAVAILABLE");

    server.up.store(true, Ordering::SeqCst);
    until(|| !server.requests().is_empty()).await;
    assert_eq!(
        server.requests()[0].1,
        json!({"topics": [{"topic": "engine"}]}),
        "live only: the page asked for no replay"
    );
    until(|| emitted.lock().unwrap().iter().any(|(n, _)| *n == RESUMED)).await;
    server.event("engine", 6);
    until(|| seqs(&emitted, "engine") == [6]).await;
}

#[tokio::test]
async fn a_refused_topic_is_not_kept() {
    let server = Server::new("e1");
    let (events, _) = hub(&server);
    let e = events.subscribe(vec![wanted("bad")]).await.unwrap_err();
    assert_eq!(e.data["code"], "PROTOCOL_INVALID_PARAMS", "{e:?}");
    events.subscribe(vec![wanted("engine")]).await.unwrap();
    server.drop_link();
    until(|| server.requests().len() >= 3).await;
    assert_eq!(
        server.requests()[2].1,
        json!({"topics": [{"topic": "engine", "after_seq": 5, "epoch": "e1"}]})
    );
}

#[tokio::test]
async fn a_page_load_drops_the_previous_pages_topics() {
    let server = Server::new("e1");
    let (events, emitted) = hub(&server);
    events
        .subscribe(vec![wanted("engine"), wanted("job/a")])
        .await
        .unwrap();
    events.reset();
    until(|| server.requests().len() >= 2).await;
    let (method, input) = server.requests()[1].clone();
    assert_eq!(method, "events.unsubscribe");
    assert_eq!(input, json!({"topics": ["engine", "job/a"]}));
    server.event("engine", 6);
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert!(seqs(&emitted, "engine").is_empty());
}

#[test]
fn a_page_given_place_is_resumed_until_events_move_it() {
    let mut p = Positions::default();
    let new = p.add(&[Wanted {
        topic: "job/a".into(),
        after_seq: Some(40),
        epoch: Some("e0".into()),
    }]);
    assert_eq!(new, ["job/a"]);
    assert!(p.add(&[wanted("job/a")]).is_empty(), "already there");
    p.subscribed(&json!({"epoch": "e1", "topics": [{"topic": "job/a", "last_seq": 50}]}));
    assert_eq!(
        p.resume().unwrap(),
        json!({"topics": [{"topic": "job/a", "after_seq": 40, "epoch": "e0"}]}),
        "the replay hasn't arrived yet"
    );
    let ev = |seq: u64| json!({"topic": "job/a", "seq": seq, "epoch": "e1"});
    assert!(p.seen(&ev(41)));
    assert!(!p.seen(&ev(41)));
    assert_eq!(
        p.resume().unwrap(),
        json!({"topics": [{"topic": "job/a", "after_seq": 41, "epoch": "e1"}]})
    );
}
