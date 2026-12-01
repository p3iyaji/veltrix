//! Engine lifecycle (Engine Spec §3.4): `starting → ready ⇄ draining → stopping → exit`.
//!
//! Work that must finish or be cancelled before exit (jobs, from E06) registers through
//! [`Lifecycle::begin_work`] and holds a [`WorkGuard`] while it runs.
//!
//! - **Draining** refuses new work, waits for running work to finish, then stops.
//! - **Stopping** asks running work to cancel at a safe point and waits at most the safe-cancel
//!   budget ([`SAFE_CANCEL_BUDGET`], 20 s). Anything still running is left for restart recovery,
//!   which marks it `interrupted` (§8.3).

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use tokio::sync::watch;

use crate::cancel::{CancelReason, CancelToken};
use crate::ipc::jsonrpc::RpcError;

/// How long `stopping` waits for work to reach a safe point (OS shutdown, §3.4).
pub const SAFE_CANCEL_BUDGET: Duration = Duration::from_secs(20);

/// Lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Migrating and recovering. Only `engine.hello` and `engine.status` are accepted.
    Starting,
    /// Normal operation.
    Ready,
    /// No new work starts; running work finishes.
    Draining,
    /// Cancelling remaining work at safe points, then exiting.
    Stopping,
}

impl State {
    /// The name used in the IPC contract.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Ready => "ready",
            Self::Draining => "draining",
            Self::Stopping => "stopping",
        }
    }
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// `engine.shutdown {mode}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownMode {
    /// *Finish jobs then quit*: `draining`, exit when idle.
    Drain,
    /// *Cancel safely and quit*: `stopping`.
    Cancel,
}

impl ShutdownMode {
    /// Parses `"drain"` or `"cancel"`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "drain" => Some(Self::Drain),
            "cancel" => Some(Self::Cancel),
            _ => None,
        }
    }
}

/// How the engine left `stopping`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShutdownReport {
    /// Work still running when the budget ran out (left for restart recovery).
    pub unfinished: usize,
}

/// Called with each new state, at the moment of the transition (events, §4.7).
type Observer = Box<dyn Fn(State) + Send + Sync>;

/// Shared lifecycle state and the work registry.
pub struct Lifecycle {
    state: watch::Sender<State>,
    active: watch::Sender<usize>,
    /// The root of every job's cancel token (E04-07): cancelled on entering `stopping`.
    cancel: CancelToken,
    observer: std::sync::OnceLock<Observer>,
    /// Held across each state change and its report to the observer, so reports follow the
    /// order of the changes even when two threads change the state at once.
    transitions: std::sync::Mutex<()>,
}

impl fmt::Debug for Lifecycle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Lifecycle")
            .field("state", &self.state())
            .field("active", &self.active_work())
            .finish()
    }
}

impl Lifecycle {
    /// A new lifecycle in `starting`.
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            state: watch::Sender::new(State::Starting),
            active: watch::Sender::new(0),
            cancel: CancelToken::new(),
            observer: std::sync::OnceLock::new(),
            transitions: std::sync::Mutex::new(()),
        })
    }

    /// Reports every transition to `f`, synchronously and in order: unlike a watch channel,
    /// no state is skipped however quickly the next one follows. Set once.
    pub fn observe(&self, f: impl Fn(State) + Send + Sync + 'static) {
        let _ = self.observer.set(Box::new(f));
    }

    fn order(&self) -> std::sync::MutexGuard<'_, ()> {
        self.transitions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn changed(&self, to: State) {
        if let Some(f) = self.observer.get() {
            f(to);
        }
    }

    /// Current state.
    pub fn state(&self) -> State {
        *self.state.borrow()
    }

    /// Number of running work items.
    pub fn active_work(&self) -> usize {
        *self.active.borrow()
    }

    /// `starting → ready`, once start-up has finished.
    pub fn mark_ready(&self) {
        let _order = self.order();
        let changed = self.state.send_if_modified(|s| {
            let change = *s == State::Starting;
            if change {
                *s = State::Ready;
            }
            change
        });
        if changed {
            self.changed(State::Ready);
        }
    }

    /// Applies a shutdown request and returns the resulting state. Requests never move the
    /// engine backwards: `drain` while stopping stays stopping.
    ///
    /// The state returned is the one this request produced, not a fresh read: the shutdown
    /// driver may already have moved an idle engine on from `draining` to `stopping`.
    pub fn request_shutdown(&self, mode: ShutdownMode) -> State {
        let _order = self.order();
        let mut result = State::Stopping;
        let changed = self.state.send_if_modified(|s| {
            let next = match (*s, mode) {
                (State::Stopping, _) => State::Stopping,
                (_, ShutdownMode::Cancel) => State::Stopping,
                (State::Draining, ShutdownMode::Drain) => State::Draining,
                (State::Starting | State::Ready, ShutdownMode::Drain) => State::Draining,
            };
            let change = next != *s;
            *s = next;
            result = next;
            change
        });
        if changed {
            self.changed(result);
        }
        result
    }

    /// `draining → ready` (for example, the user chose *Later* during an upgrade). Returns
    /// whether the engine is now ready.
    pub fn resume(&self) -> bool {
        let _order = self.order();
        let changed = self.state.send_if_modified(|s| {
            let change = *s == State::Draining;
            if change {
                *s = State::Ready;
            }
            change
        });
        if changed {
            self.changed(State::Ready);
        }
        self.state() == State::Ready
    }

    /// Registers a new unit of work. Refused unless the engine is `ready`.
    pub fn begin_work(self: &Arc<Self>) -> Result<WorkGuard, RpcError> {
        // Holding the state's read lock while counting the work makes "check ready, then count"
        // atomic: a shutdown request (which needs the write lock) happens wholly before or after.
        let state = self.state.borrow();
        if *state != State::Ready {
            return Err(not_accepting(*state));
        }
        self.active.send_modify(|n| *n += 1);
        drop(state);
        Ok(WorkGuard {
            lifecycle: Arc::clone(self),
            cancel: self.cancel.child(),
        })
    }

    /// Registers work found by restart recovery (queued jobs, §8.3): like
    /// [`Lifecycle::begin_work`], but also while `starting`, because recovery runs before the
    /// engine is ready.
    pub fn begin_recovered_work(self: &Arc<Self>) -> Result<WorkGuard, RpcError> {
        let state = self.state.borrow();
        if !matches!(*state, State::Starting | State::Ready) {
            return Err(not_accepting(*state));
        }
        self.active.send_modify(|n| *n += 1);
        drop(state);
        Ok(WorkGuard {
            lifecycle: Arc::clone(self),
            cancel: self.cancel.child(),
        })
    }

    /// Watches state changes.
    pub fn subscribe(&self) -> watch::Receiver<State> {
        self.state.subscribe()
    }

    /// Drives `draining` and `stopping` and returns when the engine should exit.
    pub async fn wait_for_exit(&self, budget: Duration) -> ShutdownReport {
        let mut state = self.state.subscribe();
        let mut active = self.active.subscribe();
        loop {
            let current = *state.borrow_and_update();
            match current {
                State::Starting | State::Ready => {
                    let _ = state.changed().await;
                }
                State::Draining => {
                    tokio::select! {
                        _ = state.changed() => {}
                        _ = active.wait_for(|n| *n == 0) => {
                            self.request_shutdown(ShutdownMode::Cancel);
                        }
                    }
                }
                State::Stopping => {
                    self.cancel.cancel(CancelReason::Shutdown);
                    let _ = tokio::time::timeout(budget, active.wait_for(|n| *n == 0)).await;
                    return ShutdownReport {
                        unfinished: self.active_work(),
                    };
                }
            }
        }
    }
}

/// The error for operations that can't run in `state`.
pub fn not_accepting(state: State) -> RpcError {
    let (code, message) = match state {
        State::Starting => ("ENGINE_STARTING", "the engine is still starting"),
        State::Draining => (
            "ENGINE_DRAINING",
            "the engine is finishing its jobs before quitting",
        ),
        State::Stopping | State::Ready => ("ENGINE_STOPPING", "the engine is shutting down"),
    };
    let mut e = RpcError::veltrix(code, message, json!({ "state": state.as_str() }));
    // Starting is temporary; a client should retry.
    e.data["retryable"] = json!(state == State::Starting);
    e
}

/// A running unit of work. Dropping it marks the work finished.
#[derive(Debug)]
pub struct WorkGuard {
    lifecycle: Arc<Lifecycle>,
    cancel: CancelToken,
}

impl WorkGuard {
    /// Whether cancellation has been requested.
    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    /// Completes when cancellation is requested; work should then stop at its next safe point.
    pub async fn cancelled(&self) -> CancelReason {
        self.cancel.cancelled().await
    }

    /// This work's cancel token: cancelled at shutdown, and by `job.cancel` (E06) on its own.
    pub fn token(&self) -> &CancelToken {
        &self.cancel
    }
}

impl Drop for WorkGuard {
    fn drop(&mut self) {
        self.lifecycle
            .active
            .send_modify(|n| *n = n.saturating_sub(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transitions() {
        let l = Lifecycle::new();
        assert_eq!(l.state(), State::Starting);
        l.mark_ready();
        assert_eq!(l.state(), State::Ready);
        assert_eq!(l.request_shutdown(ShutdownMode::Drain), State::Draining);
        assert!(l.resume());
        assert_eq!(l.state(), State::Ready);
        assert_eq!(l.request_shutdown(ShutdownMode::Drain), State::Draining);
        assert_eq!(l.request_shutdown(ShutdownMode::Cancel), State::Stopping);
        // Never backwards.
        assert_eq!(l.request_shutdown(ShutdownMode::Drain), State::Stopping);
        assert!(!l.resume());
        l.mark_ready();
        assert_eq!(l.state(), State::Stopping);
    }

    #[test]
    fn work_only_starts_when_ready() {
        let l = Lifecycle::new();
        let e = l.begin_work().unwrap_err();
        assert_eq!(e.data["code"], "ENGINE_STARTING");
        assert_eq!(e.data["retryable"], true);
        l.mark_ready();
        let g = l.begin_work().unwrap();
        assert_eq!(l.active_work(), 1);
        l.request_shutdown(ShutdownMode::Drain);
        assert_eq!(l.begin_work().unwrap_err().data["code"], "ENGINE_DRAINING");
        drop(g);
        assert_eq!(l.active_work(), 0);
        l.request_shutdown(ShutdownMode::Cancel);
        let e = l.begin_work().unwrap_err();
        assert_eq!(e.data["code"], "ENGINE_STOPPING");
        assert_eq!(e.data["retryable"], false);
    }

    #[tokio::test(start_paused = true)]
    async fn drain_waits_for_work_then_stops() {
        let l = Lifecycle::new();
        l.mark_ready();
        let g = l.begin_work().unwrap();
        l.request_shutdown(ShutdownMode::Drain);
        let driver = {
            let l = Arc::clone(&l);
            tokio::spawn(async move { l.wait_for_exit(SAFE_CANCEL_BUDGET).await })
        };
        tokio::time::sleep(Duration::from_secs(3600)).await;
        assert!(!driver.is_finished(), "draining waits as long as work runs");
        assert!(!g.is_cancelled(), "draining doesn't cancel");
        drop(g);
        let report = driver.await.unwrap();
        assert_eq!(report.unfinished, 0);
        assert_eq!(l.state(), State::Stopping);
    }

    #[tokio::test(start_paused = true)]
    async fn cancel_reaches_work_and_cooperative_work_finishes() {
        let l = Lifecycle::new();
        l.mark_ready();
        let g = l.begin_work().unwrap();
        let worker = tokio::spawn(async move {
            assert_eq!(g.cancelled().await, CancelReason::Shutdown);
            tokio::time::sleep(Duration::from_secs(2)).await; // reach a safe point
            drop(g);
        });
        l.request_shutdown(ShutdownMode::Cancel);
        let start = tokio::time::Instant::now();
        let report = l.wait_for_exit(SAFE_CANCEL_BUDGET).await;
        assert_eq!(report.unfinished, 0);
        assert!(start.elapsed() < Duration::from_secs(3));
        worker.await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn stuck_work_is_abandoned_after_the_budget() {
        let l = Lifecycle::new();
        l.mark_ready();
        let _stuck = l.begin_work().unwrap();
        l.request_shutdown(ShutdownMode::Cancel);
        let start = tokio::time::Instant::now();
        let report = l.wait_for_exit(SAFE_CANCEL_BUDGET).await;
        assert_eq!(report.unfinished, 1);
        assert_eq!(start.elapsed(), SAFE_CANCEL_BUDGET);
    }

    #[tokio::test(start_paused = true)]
    async fn idle_drain_stops_at_once() {
        let l = Lifecycle::new();
        l.mark_ready();
        l.request_shutdown(ShutdownMode::Drain);
        let report = l.wait_for_exit(SAFE_CANCEL_BUDGET).await;
        assert_eq!(report.unfinished, 0);
    }

    #[test]
    fn the_observer_sees_every_transition_in_order() {
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let l = Lifecycle::new();
        let log = Arc::clone(&seen);
        l.observe(move |s| log.lock().unwrap().push(s));
        l.mark_ready();
        l.request_shutdown(ShutdownMode::Drain);
        l.request_shutdown(ShutdownMode::Cancel);
        l.request_shutdown(ShutdownMode::Cancel); // no change, no report
        assert_eq!(
            *seen.lock().unwrap(),
            [State::Ready, State::Draining, State::Stopping]
        );
    }

    #[test]
    fn reports_follow_the_order_of_concurrent_changes() {
        // A drain request and the shutdown driver's move to stopping can race; the observer
        // must never see stopping before draining.
        for _ in 0..500 {
            let l = Lifecycle::new();
            let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
            let log = Arc::clone(&seen);
            l.observe(move |s| log.lock().unwrap().push(s));
            l.mark_ready();
            let other = {
                let l = Arc::clone(&l);
                std::thread::spawn(move || l.request_shutdown(ShutdownMode::Drain))
            };
            l.request_shutdown(ShutdownMode::Cancel);
            other.join().unwrap();
            let seen = seen.lock().unwrap().clone();
            assert!(
                seen == [State::Ready, State::Draining, State::Stopping]
                    || seen == [State::Ready, State::Stopping],
                "{seen:?}"
            );
        }
    }
}
