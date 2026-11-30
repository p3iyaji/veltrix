//! E03-01 acceptance: `veltrix-engine serve` takes `engine.lock`; a second instance exits 3;
//! `engine.json` is written atomically and owner-only; `<data>` and `<run>` are owner-only.
//! E04-01: the endpoint in `engine.json` accepts the engine's own user, with the connection
//! limit. Other-user refusal needs a second account: tools/ci/ipc-other-user.*.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use common::*;

#[test]
fn single_instance_per_user() {
    let home = Home::new("single");

    // First engine starts and writes engine.json.
    let first = Engine(home.command().spawn().unwrap());
    let info_path = home.run().join("engine.json");
    let info = wait_for_info(&info_path, first.0.id());
    let v: serde_json::Value = serde_json::from_str(&info).unwrap();
    assert_eq!(v["protocol"]["min"], "1.0");
    assert_eq!(v["protocol"]["max"], "1.0");
    assert!(v["started_at"].as_str().unwrap().ends_with('Z'));

    // A second engine for the same user exits with code 3 and leaves engine.json alone.
    let (code, err) = wait_exit(home.command().spawn().unwrap());
    assert_eq!(code, 3, "stderr: {err}");
    assert!(err.contains("already running"), "stderr: {err}");
    assert_eq!(std::fs::read_to_string(&info_path).unwrap(), info);

    // No temporary files are left next to engine.json.
    let mut names: Vec<String> = std::fs::read_dir(home.run())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    if cfg!(unix) {
        assert_eq!(names, ["engine.json", "engine.lock", "engine.sock"]);
    } else {
        assert_eq!(names, ["engine.json", "engine.lock"]);
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&home.data()), 0o700);
        assert_eq!(mode(&home.run()), 0o700);
        assert_eq!(mode(&info_path), 0o600);
        assert_eq!(mode(&home.run().join("engine.lock")), 0o600);
    }

    // When the first engine dies (here: killed, as in a crash), the lock is released and a new
    // engine starts and replaces engine.json.
    drop(first);
    let third = Engine(home.command().spawn().unwrap());
    wait_for_info(&info_path, third.0.id());
}

#[cfg(unix)]
#[test]
fn data_dir_owned_by_someone_else_or_symlinked_is_refused() {
    // We can't create a directory owned by another user without root, so check the symlink case,
    // which takes the same refusal path.
    let home = Home::new("symlink");
    let elsewhere = home.0.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let data = home.data();
    std::fs::create_dir_all(data.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &data).unwrap();
    let (code, err) = wait_exit(home.command().spawn().unwrap());
    assert_eq!(code, 1, "stderr: {err}");
    assert!(err.contains("data directory"), "stderr: {err}");
}

#[test]
fn missing_environment_is_a_startup_failure() {
    let mut c = Command::new(ENGINE);
    c.arg("serve").env_clear().stderr(Stdio::piped());
    if cfg!(windows) {
        // VELTRIX_ALLOW_ELEVATED: Windows CI runs elevated (E03-06).
        for k in [
            "SystemRoot",
            "SYSTEMROOT",
            "windir",
            "PATH",
            "VELTRIX_ALLOW_ELEVATED",
        ] {
            if let Some(v) = std::env::var_os(k) {
                c.env(k, v);
            }
        }
    }
    let (code, err) = wait_exit(c.spawn().unwrap());
    assert_eq!(code, 1, "stderr: {err}");
}

#[tokio::test(flavor = "multi_thread")]
async fn endpoint_serves_own_user_up_to_the_limit() {
    let home = Home::new("ipc");
    let engine = Engine(home.command().spawn().unwrap());
    let info = wait_for_info(&home.run().join("engine.json"), engine.0.id());
    let endpoint = endpoint_of(&info);
    if cfg!(unix) {
        assert_eq!(Path::new(&endpoint), home.run().join("engine.sock"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&endpoint).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
    } else {
        assert!(
            endpoint.starts_with(r"\\.\pipe\veltrix-engine-"),
            "{endpoint}"
        );
    }

    // 16 connections stay open.
    let mut held = Vec::new();
    for _ in 0..16 {
        held.push(connect(&endpoint).await);
    }
    for c in held.iter_mut() {
        assert!(!closed_within(c, Duration::from_millis(50)).await);
    }
    // The 17th is closed by the engine.
    let mut extra = connect(&endpoint).await;
    assert!(closed_within(&mut extra, Duration::from_secs(5)).await);
}
