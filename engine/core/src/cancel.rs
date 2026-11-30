//! Cooperative cancellation (Engine Spec §4.8; backlog E04-07).
//!
//! Work is never cancelled by force from outside. A job holds a [`CancelToken`] and decides
//! where it can stop:
//!
//! - **Safe points:** [`CancelToken::checkpoint`] between steps returns [`Cancelled`] once a
//!   cancel was requested, so the step that was running finishes first.
//! - **Interruptible steps:** [`CancelToken::run`] abandons a future when a cancel arrives (it
//!   is dropped), for steps whose partial work is discarded anyway.
//! - **Child processes:** [`run_child`] stops a child on cancel: `SIGTERM` to its process group,
//!   then `SIGKILL` after a grace period (Unix); the process is terminated on Windows, where a
//!   windowless engine can't send console signals. Whole process trees on Windows (job objects)
//!   and container stop/kill follow with E06-03.
//!
//! Tokens form a tree: cancelling one cancels everything derived from it. The lifecycle owns the
//! root and cancels it with [`CancelReason::Shutdown`] on entering `stopping` (§3.4), so every
//! job sees a safe cancel at shutdown. `job.cancel` (E06) cancels one job's token with
//! [`CancelReason::User`]; the job answers with its current state and reports the final one as
//! an event.

use std::future::Future;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use tokio::process::{Child, Command};
use tokio::sync::watch;

/// Why work was cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelReason {
    /// The user asked (`job.cancel`).
    User,
    /// The engine is stopping (*Cancel safely and quit*, an OS signal, logoff).
    Shutdown,
    /// The work ran out of time (E06-03).
    Timeout,
}

impl CancelReason {
    /// The name used in job records and events.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Shutdown => "shutdown",
            Self::Timeout => "timeout",
        }
    }
}

/// Work stopped because it was cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelled {
    /// Why.
    pub reason: CancelReason,
}

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "cancelled ({})", self.reason.as_str())
    }
}

impl std::error::Error for Cancelled {}

impl From<Cancelled> for crate::ipc::jsonrpc::RpcError {
    fn from(c: Cancelled) -> Self {
        Self::veltrix(
            "JOB_CANCELLED",
            c.to_string(),
            serde_json::json!({ "reason": c.reason.as_str() }),
        )
    }
}

#[derive(Debug)]
struct Inner {
    reason: watch::Sender<Option<CancelReason>>,
    children: Mutex<Vec<Weak<Inner>>>,
}

impl Inner {
    fn cancel(&self, reason: CancelReason) -> bool {
        let first = self.reason.send_if_modified(|r| {
            let first = r.is_none();
            if first {
                *r = Some(reason);
            }
            first
        });
        if first {
            let children = std::mem::take(&mut *lock(&self.children));
            for child in children.iter().filter_map(Weak::upgrade) {
                child.cancel(reason);
            }
        }
        first
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A cancellation request shared by a piece of work and whoever may cancel it. Cloning shares
/// the same token; [`CancelToken::child`] derives a new one.
#[derive(Debug, Clone)]
pub struct CancelToken {
    inner: Arc<Inner>,
}

impl Default for CancelToken {
    fn default() -> Self {
        Self::new()
    }
}

impl CancelToken {
    /// A root token.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Inner {
                reason: watch::Sender::new(None),
                children: Mutex::new(Vec::new()),
            }),
        }
    }

    /// A token cancelled together with this one (and with the same reason), which can also be
    /// cancelled on its own. Derived from a cancelled token, it starts cancelled.
    pub fn child(&self) -> Self {
        let child = Self::new();
        {
            let mut children = lock(&self.inner.children);
            if let Some(reason) = self.reason() {
                drop(children);
                child.cancel(reason);
                return child;
            }
            children.retain(|w| w.strong_count() > 0);
            children.push(Arc::downgrade(&child.inner));
        }
        child
    }

    /// Requests cancellation. Returns whether this was the first request; later requests
    /// don't change the reason.
    pub fn cancel(&self, reason: CancelReason) -> bool {
        self.inner.cancel(reason)
    }

    /// Why it was cancelled, if it was.
    pub fn reason(&self) -> Option<CancelReason> {
        *self.inner.reason.borrow()
    }

    /// Whether a cancel was requested.
    pub fn is_cancelled(&self) -> bool {
        self.reason().is_some()
    }

    /// A safe point: `Err` once a cancel was requested.
    pub fn checkpoint(&self) -> Result<(), Cancelled> {
        match self.reason() {
            Some(reason) => Err(Cancelled { reason }),
            None => Ok(()),
        }
    }

    /// Waits for a cancel request.
    pub async fn cancelled(&self) -> CancelReason {
        let mut rx = self.inner.reason.subscribe();
        loop {
            if let Some(reason) = *rx.borrow_and_update() {
                return reason;
            }
            // The sender lives in `self`, so this can't close while we wait.
            if rx.changed().await.is_err() {
                std::future::pending::<()>().await;
            }
        }
    }

    /// Runs an interruptible step: its output, or `Err` (and the future dropped) if a cancel
    /// arrives first. A token already cancelled doesn't start the step.
    pub async fn run<F: Future>(&self, step: F) -> Result<F::Output, Cancelled> {
        self.checkpoint()?;
        tokio::select! {
            biased;
            reason = self.cancelled() => Err(Cancelled { reason }),
            out = step => Ok(out),
        }
    }
}

/// How long a child process gets to exit after `SIGTERM` before it is killed.
pub const CHILD_GRACE: Duration = Duration::from_secs(10);

/// Prepares `command` so [`stop_child`] reaches everything it starts: its own process group on
/// Unix (Git, for example, runs `ssh` and remote helpers as children), a new process group on
/// Windows. The child is also killed if its handle is dropped.
pub fn own_group(command: &mut Command) -> &mut Command {
    #[cfg(unix)]
    command.process_group(0);
    #[cfg(windows)]
    command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP);
    command.kill_on_drop(true)
}

/// Stops `child`: on Unix `SIGTERM` to its process group (or the process, if it has no group of
/// its own), then `SIGKILL` if it hasn't exited after `grace`; on Windows it is terminated at
/// once. Waits for it and returns its exit status.
pub async fn stop_child(
    child: &mut Child,
    grace: Duration,
) -> std::io::Result<std::process::ExitStatus> {
    if let Some(status) = child.try_wait()? {
        return Ok(status);
    }
    #[cfg(unix)]
    {
        if let Some(pid) = child.id() {
            signal_group(pid, libc::SIGTERM);
            if let Ok(status) = tokio::time::timeout(grace, child.wait()).await {
                return status;
            }
            signal_group(pid, libc::SIGKILL);
        }
    }
    #[cfg(not(unix))]
    let _ = grace;
    match child.kill().await {
        Ok(()) => {}
        // Exited in the meantime.
        Err(e) if e.kind() == std::io::ErrorKind::InvalidInput => {}
        Err(e) => return Err(e),
    }
    child.wait().await
}

/// Sends `signal` to the process group led by `pid`, or to `pid` alone if it leads none.
#[cfg(unix)]
#[allow(unsafe_code)] // kill(2); each block has a SAFETY comment.
fn signal_group(pid: u32, signal: libc::c_int) {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return;
    };
    // SAFETY: kill(2) with a negative PID signals that process group; no memory is involved.
    let sent = unsafe { libc::kill(-pid, signal) } == 0;
    if !sent {
        // SAFETY: as above, for the single process.
        unsafe { libc::kill(pid, signal) };
    }
}

/// How a child process run under a token ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChildOutcome {
    /// It exited by itself.
    Exited(std::process::ExitStatus),
    /// A cancel arrived; it was stopped ([`stop_child`]) and exited with this status.
    Cancelled(CancelReason, std::process::ExitStatus),
}

/// Waits for `child`, stopping it if `token` is cancelled first.
pub async fn run_child(
    child: &mut Child,
    token: &CancelToken,
    grace: Duration,
) -> std::io::Result<ChildOutcome> {
    let reason = tokio::select! {
        biased;
        reason = token.cancelled() => reason,
        status = child.wait() => return status.map(ChildOutcome::Exited),
    };
    let status = stop_child(child, grace).await?;
    Ok(ChildOutcome::Cancelled(reason, status))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn cancelling_a_token_cancels_everything_derived_from_it() {
        let root = CancelToken::new();
        let job = root.child();
        let step = job.child();
        let other = root.child();
        assert!(step.checkpoint().is_ok());

        // Cancelling a job leaves its parent and siblings alone.
        assert!(job.cancel(CancelReason::User));
        assert_eq!(step.reason(), Some(CancelReason::User));
        assert!(!root.is_cancelled() && !other.is_cancelled());
        assert!(!job.cancel(CancelReason::Timeout), "the first reason stays");
        assert_eq!(job.reason(), Some(CancelReason::User));

        // Shutdown reaches the rest, and tokens derived afterwards start cancelled.
        root.cancel(CancelReason::Shutdown);
        assert_eq!(other.reason(), Some(CancelReason::Shutdown));
        assert_eq!(step.reason(), Some(CancelReason::User));
        assert_eq!(
            root.child().checkpoint(),
            Err(Cancelled {
                reason: CancelReason::Shutdown
            })
        );
    }

    #[test]
    fn dropped_children_are_forgotten() {
        let root = CancelToken::new();
        for _ in 0..100 {
            drop(root.child());
        }
        let _kept = root.child();
        assert!(lock(&root.inner.children).len() <= 2);
    }

    #[tokio::test]
    async fn an_interruptible_step_is_abandoned_on_cancel() {
        let token = CancelToken::new();
        assert_eq!(token.run(async { 7 }).await, Ok(7));

        let canceller = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            canceller.cancel(CancelReason::User);
        });
        let out = token.run(tokio::time::sleep(Duration::from_secs(30))).await;
        assert_eq!(
            out,
            Err(Cancelled {
                reason: CancelReason::User
            })
        );
        // Already cancelled: the step doesn't start.
        let mut started = false;
        let _ = token.run(async { started = true }).await;
        assert!(!started);
        assert_eq!(token.cancelled().await, CancelReason::User);
    }

    #[test]
    fn cancelled_maps_to_the_catalogue_code() {
        let e = crate::ipc::jsonrpc::RpcError::from(Cancelled {
            reason: CancelReason::Shutdown,
        });
        assert_eq!(e.data["code"], "JOB_CANCELLED");
        assert_eq!(e.data["details"]["reason"], "shutdown");
        assert_eq!(e.data["retryable"], false);
    }

    #[cfg(unix)]
    #[allow(unsafe_code)]
    fn alive(pid: i32) -> bool {
        // SAFETY: signal 0 only checks that the process exists.
        unsafe { libc::kill(pid, 0) == 0 }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_cancelled_child_and_its_children_are_stopped() {
        use tokio::io::AsyncBufReadExt;
        // The shell and its `sleep` ignore SIGTERM, so only SIGKILL after the grace ends them.
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "trap '' TERM; sleep 30 & echo $!; wait"])
            .stdout(std::process::Stdio::piped());
        let mut child = own_group(&mut cmd).spawn().unwrap();
        let mut lines = tokio::io::BufReader::new(child.stdout.take().unwrap()).lines();
        let grandchild: i32 = lines.next_line().await.unwrap().unwrap().parse().unwrap();
        assert!(alive(grandchild));

        let token = CancelToken::new();
        let canceller = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            canceller.cancel(CancelReason::User);
        });
        let started = Instant::now();
        let outcome = run_child(&mut child, &token, Duration::from_millis(300))
            .await
            .unwrap();
        let ChildOutcome::Cancelled(CancelReason::User, status) = outcome else {
            panic!("{outcome:?}");
        };
        assert!(!status.success());
        assert!(started.elapsed() < Duration::from_secs(10));
        // The grandchild was in the same group, so it got SIGKILL too (init reaps it).
        let deadline = Instant::now() + Duration::from_secs(5);
        while alive(grandchild) && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(!alive(grandchild), "the grandchild survived");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_child_that_exits_on_sigterm_is_not_killed() {
        use std::os::unix::process::ExitStatusExt;
        let mut cmd = Command::new("sleep");
        cmd.arg("30");
        let mut child = own_group(&mut cmd).spawn().unwrap();
        let status = stop_child(&mut child, Duration::from_secs(20))
            .await
            .unwrap();
        assert_eq!(status.signal(), Some(libc::SIGTERM));
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_cancelled_child_is_terminated() {
        let mut cmd = Command::new("ping");
        cmd.args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null());
        let mut child = own_group(&mut cmd).spawn().unwrap();
        let token = CancelToken::new();
        token.cancel(CancelReason::Shutdown);
        let started = Instant::now();
        let outcome = run_child(&mut child, &token, CHILD_GRACE).await.unwrap();
        assert!(matches!(
            outcome,
            ChildOutcome::Cancelled(CancelReason::Shutdown, _)
        ));
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[tokio::test]
    async fn a_child_that_finishes_is_just_waited_for() {
        #[cfg(unix)]
        let mut cmd = Command::new("true");
        #[cfg(windows)]
        let mut cmd = {
            let mut c = Command::new("cmd");
            c.args(["/C", "exit 0"]);
            c
        };
        let mut child = own_group(&mut cmd).spawn().unwrap();
        let outcome = run_child(&mut child, &CancelToken::new(), CHILD_GRACE)
            .await
            .unwrap();
        assert!(matches!(outcome, ChildOutcome::Exited(s) if s.success()));
    }
}
