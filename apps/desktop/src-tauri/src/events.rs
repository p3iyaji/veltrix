//! Engine events for the page (Engine Spec §4.7; backlog E09-01).
//!
//! The core keeps one engine connection for events, split so events are read while requests
//! are sent ([`veltrix_core::client::EngineClient::split`]). The page subscribes and
//! unsubscribes through `events_subscribe` and `events_unsubscribe`; events reach it as the
//! [`EVENT`] Tauri event, with the engine's `params` unchanged.
//!
//! - **Replay across reconnects.** The core remembers the last `(epoch, seq)` it delivered per
//!   topic. When the connection drops (the engine restarted, or crashed and was restarted by the
//!   supervisor), it reconnects and subscribes again with that `after_seq` and `epoch`, so the
//!   page misses nothing the engine can still replay. The engine decides what the old epoch's
//!   seq means: durable topics carry on, topics held only in memory replay from this run's
//!   start. Each resubscription's result reaches the page as [`RESUMED`]; a topic with
//!   `complete: false` lost events, which the page pages in with `logs.read`.
//! - **Nothing repeated.** Events at or below a topic's last delivered seq in the same epoch
//!   are dropped here, so the page sees each event once per epoch.
//! - **While the engine is away,** a subscription is kept and answered `ENGINE_UNAVAILABLE`:
//!   its events follow once the engine is back.
//! - **A page load starts afresh** ([`Events::reset`]): a reloaded page subscribes again to
//!   what it shows, so the previous page's topics are dropped.
//! - The page can't use `engine_call` for `events.*`: that connection doesn't read events.

use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use veltrix_core::client::{ClientError, Incoming};
use veltrix_core::ipc::jsonrpc::RpcError;

/// The Tauri event that carries each engine event to the page.
pub const EVENT: &str = "engine-event";
/// The Tauri event that carries a resubscription's result after a reconnect.
pub const RESUMED: &str = "engine-events-resumed";

/// First wait before reconnecting…
const RETRY_MIN: Duration = Duration::from_millis(250);
/// …doubling up to this.
const RETRY_MAX: Duration = Duration::from_secs(2);

/// One topic the page asks for, as in `events.subscribe`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Wanted {
    /// `engine`, or `job/`, `run/`, `deployment/`, `project/` and a UUID.
    pub topic: String,
    /// Replay events after this seq first.
    #[serde(default)]
    pub after_seq: Option<u64>,
    /// The epoch `after_seq` was seen in.
    #[serde(default)]
    pub epoch: Option<String>,
}

impl Wanted {
    fn to_json(&self) -> Value {
        let mut t = json!({ "topic": self.topic });
        if let Some(after) = self.after_seq {
            t["after_seq"] = json!(after);
        }
        if let Some(epoch) = &self.epoch {
            t["epoch"] = json!(epoch);
        }
        t
    }
}

/// Where the page is in each topic it subscribed to.
#[derive(Debug, Default)]
pub struct Positions {
    /// Topic → the last `(epoch, seq)` delivered, once known.
    topics: BTreeMap<String, Option<(String, u64)>>,
}

impl Positions {
    /// Adds `wanted`, keeping what is known of topics already there. Returns the topics that
    /// are new.
    pub fn add(&mut self, wanted: &[Wanted]) -> Vec<String> {
        let mut new = Vec::new();
        for w in wanted {
            if !self.topics.contains_key(&w.topic) {
                let start = w
                    .after_seq
                    .map(|seq| (w.epoch.clone().unwrap_or_default(), seq));
                self.topics.insert(w.topic.clone(), start);
                new.push(w.topic.clone());
            }
        }
        new
    }

    /// Notes an `events.subscribe` result: a topic with no position yet is at its `last_seq`
    /// (the page asked for live events only).
    pub fn subscribed(&mut self, result: &Value) {
        let epoch = result["epoch"].as_str().unwrap_or_default();
        for t in result["topics"].as_array().into_iter().flatten() {
            let (Some(topic), Some(last)) = (t["topic"].as_str(), t["last_seq"].as_u64()) else {
                continue;
            };
            if let Some(pos @ None) = self.topics.get_mut(topic) {
                *pos = Some((epoch.to_owned(), last));
            }
        }
    }

    /// Notes an event; false if the page shouldn't see it (an unsubscribed topic, or a seq it
    /// already had in this epoch).
    pub fn seen(&mut self, event: &Value) -> bool {
        let (Some(topic), Some(seq), Some(epoch)) = (
            event["topic"].as_str(),
            event["seq"].as_u64(),
            event["epoch"].as_str(),
        ) else {
            return false;
        };
        let Some(pos) = self.topics.get_mut(topic) else {
            return false;
        };
        if let Some((e, last)) = pos
            && e == epoch
            && seq <= *last
        {
            return false;
        }
        *pos = Some((epoch.to_owned(), seq));
        true
    }

    /// Drops `topics`.
    pub fn remove(&mut self, topics: &[String]) {
        for t in topics {
            self.topics.remove(t);
        }
    }

    /// Every topic.
    pub fn all(&self) -> Vec<String> {
        self.topics.keys().cloned().collect()
    }

    /// The `events.subscribe` input that resumes every topic, or `None` if there are none.
    pub fn resume(&self) -> Option<Value> {
        if self.topics.is_empty() {
            return None;
        }
        let topics: Vec<Value> = self
            .topics
            .iter()
            .map(|(topic, pos)| {
                Wanted {
                    topic: topic.clone(),
                    after_seq: pos.as_ref().map(|(_, seq)| *seq),
                    epoch: pos
                        .as_ref()
                        .map(|(e, _)| e.clone())
                        .filter(|e| !e.is_empty()),
                }
                .to_json()
            })
            .collect();
        Some(json!({ "topics": topics }))
    }
}

type Reply = oneshot::Sender<Result<Value, RpcError>>;

/// A request from the page to the hub.
#[derive(Debug)]
enum Command {
    Subscribe(Vec<Wanted>, Reply),
    Unsubscribe(Vec<String>, Reply),
    Reset,
}

/// What a request on the connection was for.
#[derive(Debug)]
enum Pending {
    /// The resubscription after connecting.
    Resume,
    /// The page's subscription; `new` are the topics it added.
    Subscribe {
        new: Vec<String>,
        reply: Reply,
    },
    Unsubscribe(Reply),
    /// Nobody waits for the answer.
    Ignore,
}

/// The two halves of an event connection.
pub trait Link: Send {
    /// Sends a request; its ID.
    fn send(
        &mut self,
        method: &str,
        input: Value,
    ) -> impl Future<Output = Result<u64, ClientError>> + Send;
    /// The next message, or `None` once the connection is gone.
    fn recv(&mut self) -> impl Future<Output = Option<Result<Incoming, ClientError>>> + Send;
}

/// Opens event connections.
pub trait Connect: Send + Sync + 'static {
    /// The connection type.
    type Link: Link;
    /// Connects to the engine that is running now.
    fn connect(&self) -> impl Future<Output = Result<Self::Link, String>> + Send;
}

/// The page's handle on the hub.
#[derive(Debug, Clone)]
pub struct Events {
    commands: mpsc::Sender<Command>,
}

impl Events {
    /// The page's handle, and the hub to spawn: it connects through `connect` and hands
    /// events to `emit` (a Tauri event name and its payload).
    pub fn new<C, F>(connect: C, emit: F) -> (Self, impl Future<Output = ()> + Send + 'static)
    where
        C: Connect,
        F: Fn(&'static str, &Value) + Send + Sync + 'static,
    {
        let (tx, rx) = mpsc::channel(64);
        (Self { commands: tx }, run(connect, emit, rx))
    }

    /// Subscribes to `topics`; the `events.subscribe` result.
    pub async fn subscribe(&self, topics: Vec<Wanted>) -> Result<Value, RpcError> {
        self.ask(|reply| Command::Subscribe(topics, reply)).await
    }

    /// Unsubscribes from `topics`.
    pub async fn unsubscribe(&self, topics: Vec<String>) -> Result<Value, RpcError> {
        self.ask(|reply| Command::Unsubscribe(topics, reply)).await
    }

    /// Drops every subscription: the page is loading again.
    pub fn reset(&self) {
        let _ = self.commands.try_send(Command::Reset);
    }

    async fn ask(&self, command: impl FnOnce(Reply) -> Command) -> Result<Value, RpcError> {
        let (reply, answer) = oneshot::channel();
        self.commands
            .send(command(reply))
            .await
            .map_err(|_| unavailable("the event hub stopped"))?;
        answer
            .await
            .unwrap_or_else(|_| Err(unavailable("the event hub stopped")))
    }
}

fn unavailable(why: impl std::fmt::Display) -> RpcError {
    RpcError::veltrix(
        "ENGINE_UNAVAILABLE",
        format!("the engine isn't connected: {why}"),
        json!({}),
    )
}

/// The hub: connects, resumes, forwards, and reconnects when the connection drops. Returns
/// when every [`Events`] handle is gone.
async fn run<C, F>(connect: C, emit: F, mut commands: mpsc::Receiver<Command>)
where
    C: Connect,
    F: Fn(&'static str, &Value) + Send + Sync + 'static,
{
    let mut positions = Positions::default();
    let mut retry = RETRY_MIN;
    loop {
        let link = match connect.connect().await {
            Ok(link) => link,
            Err(why) => {
                let wait = tokio::time::sleep(retry);
                tokio::pin!(wait);
                loop {
                    tokio::select! {
                        () = &mut wait => break,
                        c = commands.recv() => match c {
                            Some(c) => offline(&mut positions, c, &why),
                            None => return,
                        },
                    }
                }
                retry = (retry * 2).min(RETRY_MAX);
                continue;
            }
        };
        retry = RETRY_MIN;
        if !online(link, &mut positions, &emit, &mut commands).await {
            return;
        }
    }
}

/// Answers a command while there is no connection.
fn offline(positions: &mut Positions, command: Command, why: &str) {
    match command {
        Command::Subscribe(wanted, reply) => {
            positions.add(&wanted);
            let _ = reply.send(Err(unavailable(format!(
                "{why}; the subscription stands and its events follow once it is back"
            ))));
        }
        Command::Unsubscribe(topics, reply) => {
            positions.remove(&topics);
            let _ = reply.send(Ok(json!({})));
        }
        Command::Reset => *positions = Positions::default(),
    }
}

/// Serves one connection until it drops (true) or the handles are gone (false).
async fn online<L, F>(
    mut link: L,
    positions: &mut Positions,
    emit: &F,
    commands: &mut mpsc::Receiver<Command>,
) -> bool
where
    L: Link,
    F: Fn(&'static str, &Value) + Sync,
{
    let mut pending: HashMap<u64, Pending> = HashMap::new();
    let mut alive = true;
    if let Some(input) = positions.resume() {
        match link.send("events.subscribe", input).await {
            Ok(id) => {
                pending.insert(id, Pending::Resume);
            }
            Err(_) => alive = false,
        }
    }
    while alive {
        tokio::select! {
            c = commands.recv() => {
                let Some(c) = c else { return false };
                let (method, input, what) = match c {
                    Command::Subscribe(wanted, reply) => {
                        let new = positions.add(&wanted);
                        let topics: Vec<Value> = wanted.iter().map(Wanted::to_json).collect();
                        ("events.subscribe", json!({ "topics": topics }), Pending::Subscribe { new, reply })
                    }
                    Command::Unsubscribe(topics, reply) => {
                        positions.remove(&topics);
                        ("events.unsubscribe", json!({ "topics": topics }), Pending::Unsubscribe(reply))
                    }
                    Command::Reset => {
                        let topics = positions.all();
                        *positions = Positions::default();
                        if topics.is_empty() {
                            continue;
                        }
                        ("events.unsubscribe", json!({ "topics": topics }), Pending::Ignore)
                    }
                };
                match link.send(method, input).await {
                    Ok(id) => {
                        pending.insert(id, what);
                    }
                    Err(e) => {
                        answer(what, positions, Err(unavailable(e)));
                        alive = false;
                    }
                }
            }
            m = link.recv() => match m {
                Some(Ok(Incoming::Event(e))) => {
                    if positions.seen(&e) {
                        emit(EVENT, &e);
                    }
                }
                Some(Ok(Incoming::Response { id, result })) => {
                    match pending.remove(&id) {
                        Some(Pending::Resume) => {
                            if let Ok(r) = &result {
                                positions.subscribed(r);
                                emit(RESUMED, r);
                            }
                        }
                        Some(what) => answer(what, positions, result),
                        None => {}
                    }
                }
                Some(Err(_)) | None => alive = false,
            },
        }
    }
    for (_, what) in pending.drain() {
        answer(what, positions, Err(unavailable("the connection dropped")));
    }
    true
}

/// Settles a page request with `result`.
fn answer(what: Pending, positions: &mut Positions, result: Result<Value, RpcError>) {
    match what {
        Pending::Subscribe { new, reply } => {
            match &result {
                Ok(r) => positions.subscribed(r),
                // Refused topics aren't kept; a dropped connection keeps them (see module docs).
                Err(e) if e.data["code"] != "ENGINE_UNAVAILABLE" => positions.remove(&new),
                Err(_) => {}
            }
            let _ = reply.send(result);
        }
        Pending::Unsubscribe(reply) => {
            let _ = reply.send(result);
        }
        Pending::Resume | Pending::Ignore => {}
    }
}

/// Event connections to the engine published in `paths`, as the `desktop` client.
#[derive(Debug)]
pub struct LiveConnect {
    /// Where the engine publishes itself.
    pub paths: veltrix_core::paths::EnginePaths,
    /// The app's version.
    pub client_version: String,
}

/// A live split connection.
#[derive(Debug)]
pub struct LiveLink {
    requests: veltrix_core::client::Requests,
    incoming: mpsc::Receiver<Result<Incoming, ClientError>>,
}

impl Link for LiveLink {
    async fn send(&mut self, method: &str, input: Value) -> Result<u64, ClientError> {
        self.requests.send(method, input).await
    }

    async fn recv(&mut self) -> Option<Result<Incoming, ClientError>> {
        self.incoming.recv().await
    }
}

impl Connect for LiveConnect {
    type Link = LiveLink;

    async fn connect(&self) -> Result<LiveLink, String> {
        let engine = veltrix_core::client::read_published(&self.paths)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "it isn't running".to_owned())?;
        let client =
            veltrix_core::client::EngineClient::connect(&engine, "desktop", &self.client_version)
                .await
                .map_err(|e| e.to_string())?;
        let (requests, incoming) = client.split();
        Ok(LiveLink { requests, incoming })
    }
}

#[cfg(test)]
mod tests;
