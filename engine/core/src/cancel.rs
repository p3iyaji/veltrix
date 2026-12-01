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
//!   then `SIGKILL` after a grace period (Unix). On Windows, where a windowless engine can't send
//!   console signals, the child runs in a job object and its whole process tree is terminated
//!   (E06-03).
//! - **Anything else that must be stopped** (containers, E08-03): [`CancelToken::stop_on_cancel`]
//!   calls a [`Stop`] target's `stop` on cancel, then its `kill` if the work hasn't ended after
//!   a grace period (E06-03).
//!
//! Tokens form a tree: cancelling one cancels everything derived from it. The lifecycle owns the
//! root and cancels it with [`CancelReason::Shutdown`] on entering `stopping` (§3.4), so every
//! job sees a safe cancel at shutdown. `job.cancel` (E06) cancels one job's token with
//! [`CancelReason::User`]; the job answers with its current state and reports the final one as
//! an event.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use tokio::process::{Child, Command};
use tokio::sync::{oneshot, watch};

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

    /// Stops `target` if a cancel arrives while the returned guard is alive: `stop` first, then
    /// `kill` if the guard hasn't been dropped `grace` after the cancel (a container step: its
    /// runner drops the guard once the container has exited, §4.8). Dropping the guard (the
    /// work ended) disarms it.
    pub fn stop_on_cancel(&self, target: Arc<dyn Stop>, grace: Duration) -> StopGuard {
        let (ended, mut ended_rx) = oneshot::channel::<()>();
        let token = self.clone();
        tokio::spawn(async move {
            tokio::select! {
                biased;
                _ = &mut ended_rx => return,
                _ = token.cancelled() => {}
            }
            let stopped = async {
                target.stop().await;
                let _ = ended_rx.await;
            };
            if tokio::time::timeout(grace, stopped).await.is_err() {
                target.kill().await;
            }
        });
        StopGuard { _ended: ended }
    }
}

/// A boxed future for [`Stop`].
pub type StopFuture<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;

/// Something outside the engine that work started and a cancel must stop (a container, E08).
pub trait Stop: Send + Sync + 'static {
    /// Asks it to stop (a container's `stop`).
    fn stop(&self) -> StopFuture<'_>;
    /// Forces it (a container's `kill`).
    fn kill(&self) -> StopFuture<'_>;
}

/// Keeps a [`CancelToken::stop_on_cancel`] armed; drop it when the work has ended.
#[derive(Debug)]
pub struct StopGuard {
    _ended: oneshot::Sender<()>,
}

/// How long a child process gets to exit after `SIGTERM` before it is killed.
pub const CHILD_GRACE: Duration = Duration::from_secs(10);

/// Prepares `command` so [`stop_child`] reaches everything it starts: its own process group on
/// Unix (Git, for example, runs `ssh` and remote helpers as children), a new process group on
/// Windows ([`run_child`] also puts it in a job object there). The child is also killed if its
/// handle is dropped.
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
///
/// On Windows the child is first put in a job object, and a cancel terminates every process in
/// it, so helpers it started stop too. Processes it starts before it is added (the moment after
/// spawning) escape; if the job object can't be made, only the child itself is stopped. The
/// job object kills whatever is left in it when `run_child` returns.
pub async fn run_child(
    child: &mut Child,
    token: &CancelToken,
    grace: Duration,
) -> std::io::Result<ChildOutcome> {
    #[cfg(windows)]
    let tree = win_tree::JobObject::holding(child)
        .map_err(|e| tracing::warn!("can't put the child in a job object: {e}"))
        .ok();
    let reason = tokio::select! {
        biased;
        reason = token.cancelled() => reason,
        status = child.wait() => return status.map(ChildOutcome::Exited),
    };
    #[cfg(windows)]
    if let Some(tree) = &tree {
        tree.terminate();
    }
    let status = stop_child(child, grace).await?;
    Ok(ChildOutcome::Cancelled(reason, status))
}

/// Whole process trees on Windows: a job object that kills its processes when terminated or
/// closed.
#[cfg(windows)]
#[allow(unsafe_code)] // Win32 job-object APIs; each block has a SAFETY comment.
mod win_tree {
    use std::io;

    use tokio::process::Child;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    };

    /// An owned job-object handle.
    pub(super) struct JobObject(HANDLE);

    // SAFETY: a job-object handle may be used and closed from any thread.
    unsafe impl Send for JobObject {}
    // SAFETY: as above; the Win32 calls made through `&self` are thread-safe.
    unsafe impl Sync for JobObject {}

    impl JobObject {
        /// A new job object (killing its processes when closed) holding `child`.
        pub(super) fn holding(child: &Child) -> io::Result<Self> {
            let process = child
                .raw_handle()
                .ok_or_else(|| io::Error::other("the child has exited"))?;
            // SAFETY: null attributes and name are allowed; the handle is owned by the returned
            // value (closed on drop) from here on.
            let job = Self(unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) });
            if job.0.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: a zeroed JOBOBJECT_EXTENDED_LIMIT_INFORMATION is a valid value (plain
            // integers and nested structs of integers).
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let len = u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>())
                .map_err(io::Error::other)?;
            // SAFETY: `info` lives across the call and `len` is its size, as the information
            // class requires.
            let set = unsafe {
                SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast(),
                    len,
                )
            };
            if set == 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: both handles are valid: the job's is owned here, and the child's lives
            // as long as `child`, which is borrowed for this call.
            if unsafe { AssignProcessToJobObject(job.0, process.cast()) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(job)
        }

        /// Terminates every process in it.
        pub(super) fn terminate(&self) {
            // SAFETY: the handle is valid until drop.
            unsafe { TerminateJobObject(self.0, 1) };
        }
    }

    impl Drop for JobObject {
        fn drop(&mut self) {
            // SAFETY: the handle is owned and closed exactly once.
            unsafe { CloseHandle(self.0) };
        }
    }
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

    #[cfg(windows)]
    #[tokio::test]
    async fn a_cancelled_childs_whole_tree_is_terminated() {
        use tokio::io::AsyncBufReadExt;
        fn running(pid: u32) -> bool {
            let out = std::process::Command::new("tasklist")
                .args(["/FI", &format!("PID eq {pid}"), "/NH"])
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout)
                .to_lowercase()
                .contains("ping.exe")
        }
        // PowerShell starts `ping` and prints its PID; neither stops by itself for a minute.
        let mut cmd = Command::new("powershell");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$i = New-Object Diagnostics.ProcessStartInfo 'ping', '-n 60 127.0.0.1'; \
             $i.UseShellExecute = $false; $i.RedirectStandardOutput = $true; \
             $p = [Diagnostics.Process]::Start($i); $p.Id; [Console]::Out.Flush(); \
             Start-Sleep 60",
        ])
        .stdout(std::process::Stdio::piped());
        let mut child = own_group(&mut cmd).spawn().unwrap();
        let mut lines = tokio::io::BufReader::new(child.stdout.take().unwrap()).lines();
        let token = CancelToken::new();
        let canceller = token.clone();
        let grandchild = tokio::spawn(async move {
            let pid: u32 = lines
                .next_line()
                .await
                .unwrap()
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            assert!(running(pid));
            canceller.cancel(CancelReason::User);
            pid
        });
        let outcome = run_child(&mut child, &token, CHILD_GRACE).await.unwrap();
        assert!(matches!(
            outcome,
            ChildOutcome::Cancelled(CancelReason::User, _)
        ));
        let pid = grandchild.await.unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while running(pid) && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!running(pid), "the grandchild survived");
    }

    /// Records what it was asked to do.
    #[derive(Default)]
    struct Target {
        calls: Mutex<Vec<&'static str>>,
    }

    impl Stop for Target {
        fn stop(&self) -> StopFuture<'_> {
            Box::pin(async { lock(&self.calls).push("stop") })
        }
        fn kill(&self) -> StopFuture<'_> {
            Box::pin(async { lock(&self.calls).push("kill") })
        }
    }

    async fn settle() {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    #[tokio::test]
    async fn a_stop_target_is_stopped_on_cancel_and_killed_only_after_the_grace() {
        // The work ends within the grace: stopped, not killed.
        let target = Arc::new(Target::default());
        let token = CancelToken::new();
        let guard = token.stop_on_cancel(
            Arc::clone(&target) as Arc<dyn Stop>,
            Duration::from_millis(300),
        );
        token.cancel(CancelReason::User);
        settle().await;
        assert_eq!(*lock(&target.calls), ["stop"]);
        drop(guard);
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert_eq!(*lock(&target.calls), ["stop"]);

        // The work doesn't end: killed after the grace.
        let target = Arc::new(Target::default());
        let token = CancelToken::new();
        let _guard = token.stop_on_cancel(
            Arc::clone(&target) as Arc<dyn Stop>,
            Duration::from_millis(100),
        );
        token.cancel(CancelReason::Timeout);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(*lock(&target.calls), ["stop", "kill"]);
    }

    #[tokio::test]
    async fn a_disarmed_stop_target_is_left_alone() {
        let target = Arc::new(Target::default());
        let token = CancelToken::new();
        drop(token.stop_on_cancel(Arc::clone(&target) as Arc<dyn Stop>, Duration::ZERO));
        settle().await;
        token.cancel(CancelReason::Shutdown);
        settle().await;
        assert!(lock(&target.calls).is_empty());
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
