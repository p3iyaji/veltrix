//! Events and streaming (Engine Spec §4.7; backlog E04-06).
//!
//! - **Topics** (`engine`, `job/<id>`, `run/<id>`, `deployment/<id>`, `project/<id>`), each with
//!   its own monotonic `seq`. Every event carries the engine start's `epoch`: when it changes,
//!   seq numbers of in-memory topics have started again (owner decision 2026-11-30).
//! - **Replay:** `events.subscribe` with `after_seq` first delivers what the client missed, then
//!   live events, with nothing lost or repeated in between (both happen under one lock). Replay
//!   comes from a [`ReplaySource`] when one owns the topic (the database and job logs, E06),
//!   otherwise from an in-memory window of the last [`REPLAY_WINDOW`] events per topic. At most
//!   [`REPLAY_LIMIT`] events per request; `complete: false` tells the client to page with
//!   `logs.read`.
//! - **Back-pressure:** each connection has a queue of [`QUEUE_CAPACITY`] events. When it's
//!   full, *log* events are dropped and replaced by one `log_gap` event per topic giving the
//!   dropped seq range; *state* events are never dropped.
//! - **Batching:** log lines are coalesced into one `log` event every [`BATCH_INTERVAL`] or
//!   [`BATCH_LINES`] lines, whichever comes first. A [`LogSink`] (job log files, E06-06) gets
//!   each batch with its seq as it goes out, so log events replay later with the same seq.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::Notify;

use crate::instance::now_utc_millis;
use crate::registry::is_uuid;

/// Events a connection may have waiting before log events are dropped.
pub const QUEUE_CAPACITY: usize = 5_000;
/// Events kept per topic in memory for replay.
pub const REPLAY_WINDOW: usize = 10_000;
/// Most events replayed per `events.subscribe` request.
pub const REPLAY_LIMIT: usize = 10_000;
/// Log lines are batched for at most this long…
pub const BATCH_INTERVAL: Duration = Duration::from_millis(50);
/// …or until this many lines are waiting.
pub const BATCH_LINES: usize = 200;
/// Most topics one connection may subscribe to.
pub const MAX_TOPICS: usize = 256;

/// Whether an event may be dropped under back-pressure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// State changes, progress, results: always delivered.
    State,
    /// Log output: dropped (and reported as `log_gap`) when a client falls behind.
    Log,
}

/// One event.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// Topic.
    pub topic: String,
    /// Position in the topic.
    pub seq: u64,
    /// When, RFC 3339 UTC with milliseconds.
    pub ts: String,
    /// Event type, such as `state`, `progress`, `log` or `log_gap`.
    pub kind: String,
    /// Type-specific details.
    pub data: Value,
    /// State or log.
    pub delivery: Delivery,
}

impl Event {
    /// The `params` of the `event` notification (§4.7).
    pub fn to_params(&self, epoch: &str) -> Value {
        json!({
            "topic": self.topic,
            "seq": self.seq,
            "ts": self.ts,
            "epoch": epoch,
            "type": self.kind,
            "data": self.data,
        })
    }
}

/// Whether `topic` is one clients may subscribe to.
pub fn valid_topic(topic: &str) -> bool {
    topic == "engine"
        || ["job/", "run/", "deployment/", "project/"]
            .iter()
            .any(|p| topic.strip_prefix(p).is_some_and(is_uuid))
}

/// A durable replay source for some topics (the database and job logs, E06).
pub trait ReplaySource: Send + Sync {
    /// Whether this source holds the history of `topic`.
    fn owns(&self, topic: &str) -> bool;
    /// Events of `topic` after `after_seq`, oldest first, at most `limit`.
    fn replay(&self, topic: &str, after_seq: u64, limit: usize) -> Vec<Event>;
    /// The highest seq this source holds for `topic`: the bus continues from it after a
    /// restart, so durable topics never reuse a seq.
    fn last_seq(&self, _topic: &str) -> u64 {
        0
    }
}

/// Stores log batches as they are published (job log files, E06-06).
pub trait LogSink: Send + Sync {
    /// Batch `seq` of `topic` is going out with `lines`. Called under the bus's lock, in seq
    /// order per topic: keep it quick.
    fn persist(&self, topic: &str, seq: u64, lines: &[Value]);
}

/// What a subscription to one topic replayed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopicReplay {
    /// Topic.
    pub topic: String,
    /// Events queued for replay.
    pub replayed: u64,
    /// False if older events were no longer available or the replay limit was reached.
    pub complete: bool,
    /// The topic's latest seq (0 if nothing was published yet).
    pub last_seq: u64,
}

#[derive(Default)]
struct Topic {
    last_seq: u64,
    window: VecDeque<Event>,
    pending_lines: Vec<Value>,
    /// Reserved state events not yet published ([`EventBus::reserve`]). Log batches wait
    /// meanwhile, so the topic's events still go out in seq order.
    held: usize,
}

struct Queue {
    topics: HashSet<String>,
    events: VecDeque<Event>,
    /// Dropped log seq ranges per topic, waiting to be reported.
    gaps: HashMap<String, (u64, u64)>,
}

struct Subscriber {
    queue: Mutex<Queue>,
    ready: Notify,
}

impl Subscriber {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|p| p.into_inner())
    }
}

fn gap_event(topic: &str, (from, to): (u64, u64)) -> Event {
    Event {
        topic: topic.to_owned(),
        seq: to,
        ts: now_utc_millis(),
        kind: "log_gap".into(),
        data: json!({ "from_seq": from, "to_seq": to }),
        delivery: Delivery::State,
    }
}

impl Queue {
    /// Adds a live event, applying back-pressure (§4.7).
    fn push(&mut self, e: Event) {
        if e.delivery == Delivery::Log && self.events.len() >= QUEUE_CAPACITY {
            let gap = self.gaps.entry(e.topic.clone()).or_insert((e.seq, e.seq));
            gap.1 = e.seq;
            return;
        }
        // A gap is reported before the topic's next delivered event.
        if let Some(gap) = self.gaps.remove(&e.topic) {
            self.events.push_back(gap_event(&e.topic, gap));
        }
        self.events.push_back(e);
    }

    fn pop(&mut self) -> Option<Event> {
        if let Some(e) = self.events.pop_front() {
            return Some(e);
        }
        // Caught up: report any gaps not yet followed by an event.
        let topic = self.gaps.keys().next().cloned()?;
        let gap = self.gaps.remove(&topic)?;
        Some(gap_event(&topic, gap))
    }
}

struct Inner {
    topics: HashMap<String, Topic>,
    subscribers: HashMap<String, Arc<Subscriber>>,
}

/// The engine's event bus.
pub struct EventBus {
    epoch: String,
    inner: Mutex<Inner>,
    sources: Vec<Arc<dyn ReplaySource>>,
    sink: OnceLock<Arc<dyn LogSink>>,
}

impl std::fmt::Debug for EventBus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EventBus")
            .field("epoch", &self.epoch)
            .finish()
    }
}

impl EventBus {
    /// A bus for one engine run, identified by `epoch`.
    pub fn new(epoch: String) -> Arc<Self> {
        Self::with_sources(epoch, Vec::new())
    }

    /// A bus that replays some topics from durable sources.
    pub fn with_sources(epoch: String, sources: Vec<Arc<dyn ReplaySource>>) -> Arc<Self> {
        Arc::new(Self {
            epoch,
            inner: Mutex::new(Inner {
                topics: HashMap::new(),
                subscribers: HashMap::new(),
            }),
            sources,
            sink: OnceLock::new(),
        })
    }

    /// Sends every log batch to `sink` from now on (once; later calls are ignored).
    pub fn set_log_sink(&self, sink: Arc<dyn LogSink>) {
        let _ = self.sink.set(sink);
    }

    /// This engine run's ID.
    pub fn epoch(&self) -> &str {
        &self.epoch
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Creates `topic`'s state on first use, continuing from its durable source's last seq.
    fn ensure_topic(&self, inner: &mut Inner, topic: &str) {
        if !inner.topics.contains_key(topic) {
            // Every source that holds the topic (state transitions and log files for a job).
            let last_seq = self
                .sources
                .iter()
                .filter(|s| s.owns(topic))
                .map(|s| s.last_seq(topic))
                .max()
                .unwrap_or(0);
            inner.topics.insert(
                topic.to_owned(),
                Topic {
                    last_seq,
                    ..Topic::default()
                },
            );
        }
    }

    /// Publishes a state event (never dropped). Log lines waiting for the topic go first, so
    /// the order on the topic is what happened. (Topics with durable state events use
    /// [`EventBus::reserve`] and [`EventBus::publish_reserved`] instead.)
    pub fn publish(&self, topic: &str, kind: &str, data: Value) -> u64 {
        let mut inner = self.lock();
        self.ensure_topic(&mut inner, topic);
        self.flush_topic(&mut inner, topic);
        Self::emit(&mut inner, topic, None, kind, data, Delivery::State)
    }

    /// Reserves the next seq of `topic` for a state event that will be stored before it is
    /// published (a state transition, E06-02). Log batches for the topic wait until the event
    /// is published or the reservation released, so nothing overtakes it.
    pub fn reserve(&self, topic: &str) -> u64 {
        let mut inner = self.lock();
        self.ensure_topic(&mut inner, topic);
        self.flush_topic(&mut inner, topic);
        let t = inner.topics.entry(topic.to_owned()).or_default();
        t.last_seq += 1;
        t.held += 1;
        t.last_seq
    }

    /// Publishes the state event for a seq from [`EventBus::reserve`].
    pub fn publish_reserved(&self, topic: &str, seq: u64, kind: &str, data: Value) {
        let mut inner = self.lock();
        Self::emit(&mut inner, topic, Some(seq), kind, data, Delivery::State);
        self.unhold(&mut inner, topic);
    }

    /// Gives up a reservation (its transaction rolled back). The seq stays unused: seqs are
    /// monotonic, not contiguous.
    pub fn release(&self, topic: &str) {
        let mut inner = self.lock();
        self.unhold(&mut inner, topic);
    }

    fn unhold(&self, inner: &mut Inner, topic: &str) {
        if let Some(t) = inner.topics.get_mut(topic) {
            t.held = t.held.saturating_sub(1);
            if t.held == 0 && t.pending_lines.len() >= BATCH_LINES {
                self.flush_topic(inner, topic);
            }
        }
    }

    /// Adds one log line to `topic`; lines go out batched (§4.7).
    pub fn log_line(&self, topic: &str, line: Value) {
        let mut inner = self.lock();
        self.ensure_topic(&mut inner, topic);
        let t = inner.topics.entry(topic.to_owned()).or_default();
        t.pending_lines.push(line);
        if t.pending_lines.len() >= BATCH_LINES {
            self.flush_topic(&mut inner, topic);
        }
    }

    /// Sends every topic's waiting log lines as one `log` event each. Run every
    /// [`BATCH_INTERVAL`] by [`run_batching`].
    pub fn flush_logs(&self) {
        let mut inner = self.lock();
        let waiting: Vec<String> = inner
            .topics
            .iter()
            .filter(|(_, t)| !t.pending_lines.is_empty())
            .map(|(k, _)| k.clone())
            .collect();
        for topic in waiting {
            self.flush_topic(&mut inner, &topic);
        }
    }

    fn flush_topic(&self, inner: &mut Inner, topic: &str) {
        let lines = match inner.topics.get_mut(topic) {
            Some(t) if t.held == 0 && !t.pending_lines.is_empty() => {
                std::mem::take(&mut t.pending_lines)
            }
            _ => return,
        };
        let seq = inner.topics.get(topic).map_or(0, |t| t.last_seq) + 1;
        if let Some(sink) = self.sink.get() {
            sink.persist(topic, seq, &lines);
        }
        let emitted = Self::emit(
            inner,
            topic,
            None,
            "log",
            json!({ "lines": lines }),
            Delivery::Log,
        );
        debug_assert_eq!(emitted, seq);
    }

    fn emit(
        inner: &mut Inner,
        topic: &str,
        reserved: Option<u64>,
        kind: &str,
        data: Value,
        delivery: Delivery,
    ) -> u64 {
        let t = inner.topics.entry(topic.to_owned()).or_default();
        let seq = match reserved {
            Some(seq) => seq,
            None => {
                t.last_seq += 1;
                t.last_seq
            }
        };
        let event = Event {
            topic: topic.to_owned(),
            seq,
            ts: now_utc_millis(),
            kind: kind.to_owned(),
            data,
            delivery,
        };
        t.window.push_back(event.clone());
        if t.window.len() > REPLAY_WINDOW {
            t.window.pop_front();
        }
        for sub in inner.subscribers.values() {
            let mut q = sub.lock();
            if q.topics.contains(topic) {
                q.push(event.clone());
                drop(q);
                sub.ready.notify_one();
            }
        }
        event.seq
    }

    /// Registers connection `id` (one per connection; dropping the stream unregisters it).
    pub fn connect(self: &Arc<Self>, id: &str) -> EventStream {
        let sub = Arc::new(Subscriber {
            queue: Mutex::new(Queue {
                topics: HashSet::new(),
                events: VecDeque::new(),
                gaps: HashMap::new(),
            }),
            ready: Notify::new(),
        });
        self.lock()
            .subscribers
            .insert(id.to_owned(), Arc::clone(&sub));
        EventStream {
            bus: Arc::clone(self),
            id: id.to_owned(),
            sub,
        }
    }

    /// Subscribes connection `id` to `topics`, each with an optional `after_seq` to replay
    /// from. Replay and live delivery start under one lock, so nothing is missed or repeated.
    pub fn subscribe(
        &self,
        id: &str,
        topics: &[(String, Option<u64>)],
    ) -> Result<Vec<TopicReplay>, &'static str> {
        let mut inner = self.lock();
        for (topic, _) in topics {
            self.ensure_topic(&mut inner, topic);
        }
        let sub = inner
            .subscribers
            .get(id)
            .ok_or("connection not registered")?;
        let mut q = sub.lock();
        let new: HashSet<&String> = topics.iter().map(|(t, _)| t).collect();
        if q.topics
            .union(&new.iter().map(|t| (*t).clone()).collect())
            .count()
            > MAX_TOPICS
        {
            return Err("too many topics for one connection");
        }
        let mut budget = REPLAY_LIMIT;
        let mut out = Vec::with_capacity(topics.len());
        for (topic, after) in topics {
            q.topics.insert(topic.clone());
            let last_seq = inner.topics.get(topic).map_or(0, |t| t.last_seq);
            let (replayed, complete) = match after {
                None => (Vec::new(), true),
                Some(after) => self.replay(&inner, topic, *after, budget),
            };
            budget -= replayed.len();
            let n = replayed.len() as u64;
            // Replay bypasses the capacity check: the client asked for exactly these.
            q.events.extend(replayed);
            out.push(TopicReplay {
                topic: topic.clone(),
                replayed: n,
                complete,
                last_seq,
            });
        }
        drop(q);
        sub.ready.notify_one();
        Ok(out)
    }

    fn replay(&self, inner: &Inner, topic: &str, after: u64, budget: usize) -> (Vec<Event>, bool) {
        let owners: Vec<_> = self.sources.iter().filter(|s| s.owns(topic)).collect();
        if !owners.is_empty() {
            // Every durable source (state transitions, job log files), merged with this run's
            // events still in the window that no source holds (yet).
            let mut events: Vec<Event> = owners
                .iter()
                .flat_map(|src| src.replay(topic, after, budget + 1))
                .collect();
            events.sort_by_key(|e| e.seq);
            events.dedup_by_key(|e| e.seq);
            if let Some(t) = inner.topics.get(topic) {
                let durable: HashSet<u64> = events.iter().map(|e| e.seq).collect();
                events.extend(
                    t.window
                        .iter()
                        .filter(|e| e.seq > after && !durable.contains(&e.seq))
                        .cloned(),
                );
                events.sort_by_key(|e| e.seq);
            }
            let complete = events.len() <= budget;
            return (events.into_iter().take(budget).collect(), complete);
        }
        let Some(t) = inner.topics.get(topic) else {
            return (Vec::new(), after == 0);
        };
        let oldest = t.window.front().map_or(t.last_seq + 1, |e| e.seq);
        let missing_older = after + 1 < oldest;
        let wanted: Vec<Event> = t.window.iter().filter(|e| e.seq > after).cloned().collect();
        let complete = !missing_older && wanted.len() <= budget;
        (wanted.into_iter().take(budget).collect(), complete)
    }

    /// Where to replay `topic` from for a client that last saw `after` in `epoch`. In the same
    /// epoch (or with no epoch given) that is `after`. After a restart, a topic held only in
    /// memory started its seq numbers again, so the client's `after` means nothing here: the
    /// whole of this run's window is replayed. Durable topics keep their numbers across
    /// restarts, so `after` stands.
    pub fn resume_after(
        &self,
        topic: &str,
        after: Option<u64>,
        epoch: Option<&str>,
    ) -> Option<u64> {
        let restarted = epoch.is_some_and(|e| e != self.epoch);
        match after {
            Some(_) if restarted && !self.sources.iter().any(|s| s.owns(topic)) => Some(0),
            other => other,
        }
    }

    /// Stops delivering `topics` to connection `id`.
    pub fn unsubscribe(&self, id: &str, topics: &[String]) {
        if let Some(sub) = self.lock().subscribers.get(id) {
            let mut q = sub.lock();
            for t in topics {
                q.topics.remove(t);
                q.gaps.remove(t);
            }
            q.events.retain(|e| !topics.contains(&e.topic));
        }
    }
}

/// One connection's events, in delivery order.
pub struct EventStream {
    bus: Arc<EventBus>,
    id: String,
    sub: Arc<Subscriber>,
}

impl std::fmt::Debug for EventStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EventStream").field("id", &self.id).finish()
    }
}

impl EventStream {
    /// The next event; waits until there is one.
    pub async fn next(&mut self) -> Event {
        loop {
            // Register interest before checking, so a push in between isn't missed.
            let notified = self.sub.ready.notified();
            if let Some(e) = self.sub.lock().pop() {
                return e;
            }
            notified.await;
        }
    }

    /// The next event if one is waiting, without waiting.
    pub fn try_next(&mut self) -> Option<Event> {
        self.sub.lock().pop()
    }

    /// The bus's epoch.
    pub fn epoch(&self) -> &str {
        self.bus.epoch()
    }
}

impl Drop for EventStream {
    fn drop(&mut self) {
        self.bus.lock().subscribers.remove(&self.id);
    }
}

/// Flushes batched log lines every [`BATCH_INTERVAL`] while the bus is in use.
pub async fn run_batching(bus: Arc<EventBus>) {
    let mut tick = tokio::time::interval(BATCH_INTERVAL);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        bus.flush_logs();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOB: &str = "job/0193a4b2-0000-7000-8000-000000000001";

    fn bus() -> Arc<EventBus> {
        EventBus::new("epoch-1".into())
    }

    async fn take(s: &mut EventStream, n: usize) -> Vec<Event> {
        let mut out = Vec::new();
        for _ in 0..n {
            out.push(
                tokio::time::timeout(Duration::from_secs(1), s.next())
                    .await
                    .expect("an event in time"),
            );
        }
        out
    }

    async fn nothing_waiting(s: &mut EventStream) -> bool {
        tokio::time::timeout(Duration::from_millis(20), s.next())
            .await
            .is_err()
    }

    #[test]
    fn topics_are_checked() {
        assert!(valid_topic("engine"));
        assert!(valid_topic(JOB));
        assert!(!valid_topic("job/not-a-uuid"));
        assert!(!valid_topic("secrets"));
    }

    #[tokio::test]
    async fn seq_is_per_topic_and_only_subscribed_topics_arrive() {
        let b = bus();
        let mut s = b.connect("c1");
        b.subscribe("c1", &[("engine".into(), None)]).unwrap();
        assert_eq!(b.publish(JOB, "state", json!({})), 1);
        assert_eq!(b.publish("engine", "state", json!({"state": "ready"})), 1);
        assert_eq!(
            b.publish("engine", "state", json!({"state": "draining"})),
            2
        );
        let got = take(&mut s, 2).await;
        assert_eq!((got[0].seq, got[1].seq), (1, 2));
        assert!(got.iter().all(|e| e.topic == "engine"));
        assert!(nothing_waiting(&mut s).await);
        assert_eq!(got[0].to_params("epoch-1")["epoch"], "epoch-1");
    }

    #[tokio::test]
    async fn replay_then_live_with_nothing_missed_or_repeated() {
        let b = bus();
        for i in 1..=5 {
            b.publish(JOB, "state", json!({ "n": i }));
        }
        let mut s = b.connect("c1");
        let r = b.subscribe("c1", &[(JOB.into(), Some(2))]).unwrap();
        assert_eq!(
            r[0],
            TopicReplay {
                topic: JOB.into(),
                replayed: 3,
                complete: true,
                last_seq: 5
            }
        );
        b.publish(JOB, "state", json!({ "n": 6 }));
        let seqs: Vec<u64> = take(&mut s, 4).await.iter().map(|e| e.seq).collect();
        assert_eq!(seqs, [3, 4, 5, 6]);
    }

    #[tokio::test]
    async fn replay_beyond_the_window_is_marked_incomplete() {
        let b = bus();
        for _ in 0..(REPLAY_WINDOW + 10) {
            b.publish(JOB, "state", json!({}));
        }
        let _s = b.connect("c1");
        let r = b.subscribe("c1", &[(JOB.into(), Some(0))]).unwrap();
        assert!(!r[0].complete);
        assert_eq!(r[0].replayed, REPLAY_WINDOW as u64);
    }

    #[tokio::test]
    async fn a_slow_client_loses_log_events_as_a_gap_but_never_state() {
        let b = bus();
        let mut s = b.connect("c1");
        b.subscribe("c1", &[(JOB.into(), None)]).unwrap();
        // Fill the queue with log events, then overflow with more logs and one state change.
        for _ in 0..QUEUE_CAPACITY {
            b.log_line(JOB, json!("x"));
            b.flush_logs();
        }
        for _ in 0..3 {
            b.log_line(JOB, json!("dropped"));
            b.flush_logs();
        }
        let state_seq = b.publish(JOB, "state", json!({"state": "succeeded"}));
        let got = take(&mut s, QUEUE_CAPACITY + 2).await;
        let tail = &got[QUEUE_CAPACITY..];
        assert_eq!(tail[0].kind, "log_gap");
        assert_eq!(tail[0].data, json!({"from_seq": 5001, "to_seq": 5003}));
        assert_eq!((tail[1].kind.as_str(), tail[1].seq), ("state", state_seq));
        assert!(nothing_waiting(&mut s).await);
    }

    #[tokio::test]
    async fn a_trailing_gap_is_reported_once_the_client_catches_up() {
        let b = bus();
        let mut s = b.connect("c1");
        b.subscribe("c1", &[(JOB.into(), None)]).unwrap();
        for _ in 0..=QUEUE_CAPACITY {
            b.log_line(JOB, json!("x"));
            b.flush_logs();
        }
        let got = take(&mut s, QUEUE_CAPACITY + 1).await;
        assert_eq!(got[QUEUE_CAPACITY].kind, "log_gap");
    }

    #[tokio::test(start_paused = true)]
    async fn log_lines_are_batched_by_time_or_count() {
        let b = bus();
        let mut s = b.connect("c1");
        b.subscribe("c1", &[(JOB.into(), None)]).unwrap();
        tokio::spawn(run_batching(Arc::clone(&b)));
        b.log_line(JOB, json!("a"));
        b.log_line(JOB, json!("b"));
        let e = tokio::time::timeout(Duration::from_millis(60), s.next())
            .await
            .unwrap();
        assert_eq!(e.data["lines"], json!(["a", "b"]));
        // 200 lines go out at once, without waiting for the timer.
        for i in 0..BATCH_LINES {
            b.log_line(JOB, json!(i));
        }
        let e = take(&mut s, 1).await.remove(0);
        assert_eq!(e.data["lines"].as_array().unwrap().len(), BATCH_LINES);
    }

    #[tokio::test]
    async fn waiting_log_lines_precede_a_state_change() {
        let b = bus();
        let mut s = b.connect("c1");
        b.subscribe("c1", &[(JOB.into(), None)]).unwrap();
        b.log_line(JOB, json!("last line"));
        b.publish(JOB, "state", json!({"state": "failed"}));
        let got = take(&mut s, 2).await;
        assert_eq!(
            (got[0].kind.as_str(), got[1].kind.as_str()),
            ("log", "state")
        );
    }

    #[tokio::test]
    async fn unsubscribe_and_disconnect_stop_delivery() {
        let b = bus();
        let mut s = b.connect("c1");
        b.subscribe("c1", &[("engine".into(), None)]).unwrap();
        b.unsubscribe("c1", &["engine".into()]);
        b.publish("engine", "state", json!({}));
        assert!(nothing_waiting(&mut s).await);
        drop(s);
        assert!(b.subscribe("c1", &[("engine".into(), None)]).is_err());
    }

    #[test]
    fn a_durable_source_is_used_for_the_topics_it_owns() {
        struct Db;
        impl ReplaySource for Db {
            fn owns(&self, t: &str) -> bool {
                t.starts_with("job/")
            }
            fn replay(&self, t: &str, after: u64, limit: usize) -> Vec<Event> {
                (after + 1..=after + 3)
                    .take(limit)
                    .map(|seq| Event {
                        topic: t.into(),
                        seq,
                        ts: "t".into(),
                        kind: "state".into(),
                        data: json!({}),
                        delivery: Delivery::State,
                    })
                    .collect()
            }
        }
        let b = EventBus::with_sources("e".into(), vec![Arc::new(Db)]);
        let _s = b.connect("c1");
        let r = b.subscribe("c1", &[(JOB.into(), Some(40))]).unwrap();
        assert_eq!((r[0].replayed, r[0].complete), (3, true));
        // After a restart, a durable topic keeps the client's place.
        assert_eq!(b.resume_after(JOB, Some(40), Some("earlier")), Some(40));
    }

    #[test]
    fn a_restart_replays_memory_topics_from_the_start() {
        let b = bus();
        assert_eq!(b.resume_after("engine", Some(7), Some("epoch-1")), Some(7));
        assert_eq!(b.resume_after("engine", Some(7), None), Some(7));
        assert_eq!(b.resume_after("engine", Some(7), Some("earlier")), Some(0));
        assert_eq!(b.resume_after("engine", None, Some("earlier")), None);
        assert_eq!(b.resume_after(JOB, Some(7), Some("earlier")), Some(0));
    }

    #[test]
    fn a_connection_can_hold_only_so_many_topics() {
        let b = bus();
        let _s = b.connect("c1");
        let many: Vec<(String, Option<u64>)> = (0..=MAX_TOPICS)
            .map(|i| (format!("job/0193a4b2-0000-7000-8000-{i:012}"), None))
            .collect();
        assert!(b.subscribe("c1", &many).is_err());
    }
}
