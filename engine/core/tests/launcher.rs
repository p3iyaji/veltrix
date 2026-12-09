//! Desktop start-up and supervision against the real engine binary (Engine Spec §3.3, §3.6;
//! backlog E03-03).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use common::{ENGINE, Home};
use serde_json::json;
use tokio::sync::mpsc;
use veltrix_core::client::{EngineClient, read_published};
use veltrix_core::launcher::{Launcher, Status};

fn launcher(home: &Home) -> Launcher {
    let mut l = Launcher::new(PathBuf::from(ENGINE), "test");
    l.env = Some(home.env());
    // The product waits 5 s (START_TIMEOUT); tests allow for slow CI runners.
    l.start_timeout = common::PATIENCE;
    l
}

/// Kills an engine process at the end of a test, since launched engines outlive the launcher.
struct KillOnDrop(u32);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        kill(self.0);
    }
}

fn kill(pid: u32) {
    let status = if cfg!(windows) {
        std::process::Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .output()
    } else {
        std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .output()
    };
    let _ = status;
}

fn wait_gone(home: &Home, pid: u32) {
    // A killed engine leaves engine.json; wait until its endpoint stops answering instead.
    let deadline = Instant::now() + common::PATIENCE;
    while Instant::now() < deadline {
        let alive = if cfg!(windows) {
            std::process::Command::new("tasklist")
                .args(["/FI", &format!("PID eq {pid}"), "/NH"])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).contains(&pid.to_string()))
                .unwrap_or(false)
        } else {
            std::process::Command::new("kill")
                .args(["-0", &pid.to_string()])
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        };
        if !alive {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = home;
    panic!("engine {pid} did not exit");
}

#[tokio::test(flavor = "multi_thread")]
async fn spawns_when_none_runs_then_reuses_it() {
    let home = Home::new("launch-reuse");
    let l = launcher(&home);
    let start = Instant::now();
    let first = l.connect_or_spawn().await.unwrap();
    let _guard = KillOnDrop(first.client.engine_pid);
    assert!(
        first.child.is_some(),
        "no engine was running, so one was started"
    );
    assert!(start.elapsed() < common::PATIENCE);
    assert_eq!(first.client.hello.state, "ready");
    assert_eq!(first.client.hello.protocol, "1.0");

    let second = l.connect_or_spawn().await.unwrap();
    assert!(second.child.is_none(), "the running engine is reused");
    assert_eq!(second.client.engine_pid, first.client.engine_pid);
}

#[tokio::test(flavor = "multi_thread")]
async fn simultaneous_launches_share_one_engine() {
    let home = Home::new("launch-race");
    let (a, b) = (launcher(&home), launcher(&home));
    let (a, b) = tokio::join!(a.connect_or_spawn(), b.connect_or_spawn());
    let (a, b) = (a.unwrap(), b.unwrap());
    let _guard = KillOnDrop(a.client.engine_pid);
    assert_eq!(a.client.engine_pid, b.client.engine_pid);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dead_engines_leftovers_are_replaced() {
    let home = Home::new("launch-stale");
    let l = launcher(&home);
    let first = l.connect_or_spawn().await.unwrap();
    let old = first.client.engine_pid;
    drop(first);
    kill(old);
    wait_gone(&home, old);
    assert!(
        home.run().join("engine.json").exists(),
        "a killed engine leaves engine.json behind"
    );

    let second = l.connect_or_spawn().await.unwrap();
    let _guard = KillOnDrop(second.client.engine_pid);
    assert_ne!(second.client.engine_pid, old);
    assert!(second.child.is_some());
}

/// Runs the supervisor in the background and returns a stream of its reports.
fn supervise(l: Launcher) -> mpsc::UnboundedReceiver<Status> {
    let (tx, rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        l.supervise(|s| {
            let _ = tx.send(s.clone());
        })
        .await;
    });
    rx
}

async fn next(rx: &mut mpsc::UnboundedReceiver<Status>) -> Status {
    tokio::time::timeout(Duration::from_secs(40), rx.recv())
        .await
        .expect("a status report in time")
        .expect("the supervisor is still reporting")
}

async fn connected_pid(rx: &mut mpsc::UnboundedReceiver<Status>) -> u32 {
    match next(rx).await {
        Status::Connected { pid, .. } => pid,
        other => panic!("expected connected, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_crashed_engine_is_restarted_once_then_diagnostics_are_shown() {
    let home = Home::new("supervise-crash");
    let mut rx = supervise(launcher(&home));
    assert_eq!(next(&mut rx).await, Status::Connecting);

    let first = connected_pid(&mut rx).await;
    let _g1 = KillOnDrop(first);
    kill(first);
    assert!(matches!(next(&mut rx).await, Status::Restarting { .. }));

    let second = connected_pid(&mut rx).await;
    let _g2 = KillOnDrop(second);
    assert_ne!(first, second);
    kill(second);
    match next(&mut rx).await {
        Status::Failed { diagnostics } => {
            assert!(!diagnostics.reason.is_empty());
            assert!(diagnostics.stderr_path.ends_with("engine-stderr.log"));
            // Both engines started and logged before being killed.
            assert!(diagnostics.log_path.contains("engine-"), "{diagnostics:?}");
            assert!(
                diagnostics
                    .log_tail
                    .iter()
                    .any(|l| l.contains("engine ready")),
                "{:?}",
                diagnostics.log_tail
            );
            assert!(diagnostics.doctor_command.ends_with(" doctor"));
        }
        other => panic!("expected failed, got {other:?}"),
    }
    assert!(
        rx.recv().await.is_none(),
        "nothing is tried after giving up"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_requested_shutdown_is_not_a_crash() {
    let home = Home::new("supervise-stop");
    let l = launcher(&home);
    let mut rx = supervise(l.clone());
    assert_eq!(next(&mut rx).await, Status::Connecting);
    let pid = connected_pid(&mut rx).await;
    let _guard = KillOnDrop(pid);

    let info = read_published(&l.paths().unwrap()).unwrap().unwrap();
    let mut other = EngineClient::connect(&info, "desktop", "test")
        .await
        .unwrap();
    other
        .call("engine.shutdown", json!({"mode": "drain"}))
        .await
        .unwrap();
    assert_eq!(next(&mut rx).await, Status::Stopped);
}

#[tokio::test(flavor = "multi_thread")]
async fn start_up_failures_are_retried_once_with_the_engine_log() {
    let home = Home::new("supervise-fail");
    // <run> is a file, so the engine can't start: it says why on stderr and exits 1.
    std::fs::create_dir_all(home.data()).unwrap();
    std::fs::write(home.run(), b"not a directory").unwrap();

    let mut rx = supervise(launcher(&home));
    assert_eq!(next(&mut rx).await, Status::Connecting);
    assert!(matches!(next(&mut rx).await, Status::Restarting { .. }));
    match next(&mut rx).await {
        Status::Failed { diagnostics } => {
            assert_eq!(diagnostics.exit_code, Some(1));
            assert!(
                diagnostics
                    .stderr_tail
                    .iter()
                    .any(|l| l.contains("runtime directory")),
                "{:?}",
                diagnostics.stderr_tail
            );
        }
        other => panic!("expected failed, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_engine_binary_is_not_retried() {
    let home = Home::new("supervise-missing");
    let mut l = launcher(&home);
    l.engine_exe = home.0.join("no-such-engine");
    let mut rx = supervise(l);
    assert_eq!(next(&mut rx).await, Status::Connecting);
    assert!(matches!(next(&mut rx).await, Status::Failed { .. }));
}
