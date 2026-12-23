//! `veltrix-engine trigger` (Engine Spec §3.1, §13; E23-02): what installed Git hooks run,
//! through the launcher the engine writes at start. It always exits 0, quickly, so Git is
//! never blocked or failed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{ENGINE, Home, start_engine};
use serde_json::Value;

/// Runs `veltrix-engine trigger <args>`, or (`launcher`) the launcher script through `sh`.
fn trigger(home: &Home, launcher: Option<&std::path::Path>, args: &[&str]) -> (i32, Duration) {
    let started = Instant::now();
    let mut c = match launcher {
        Some(l) => {
            let mut c = Command::new("sh");
            c.arg(l);
            c
        }
        None => {
            let mut c = Command::new(ENGINE);
            c.arg("trigger");
            c
        }
    };
    let status = c
        .args(args)
        .env_clear()
        .envs(home.env())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    (status.code().unwrap_or(-1), started.elapsed())
}

#[test]
fn without_an_engine_it_exits_0_at_once() {
    let home = Home::new("trigger-none");
    let (code, took) = trigger(&home, None, &["--repo", "/x", "--event", "post-commit"]);
    assert_eq!(code, 0);
    assert!(took < Duration::from_secs(5), "took {took:?}");
    // Bad arguments too: a hook must never fail.
    let (code, _) = trigger(&home, None, &["--event", "pre-commit"]);
    assert_eq!(code, 0);
}

#[test]
fn the_launcher_reaches_a_running_engine() {
    let home = Home::new("trigger-engine");
    let (_engine, _endpoint) = start_engine(&home);
    // Written at start, pointing at this binary.
    let launcher = home.data().join("bin").join("veltrix-trigger");
    let deadline = Instant::now() + common::PATIENCE;
    while !launcher.exists() {
        assert!(
            Instant::now() < deadline,
            "no launcher at {}",
            launcher.display()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let text = std::fs::read_to_string(&launcher).unwrap();
    assert!(text.starts_with("#!/bin/sh\n"), "{text}");
    assert!(text.contains(" trigger \"$@\""), "{text}");

    let folder = home.0.join("not-a-project");
    std::fs::create_dir_all(&folder).unwrap();
    let folder = folder.to_string_lossy().into_owned();
    // Through the launcher where `sh` is the hooks' shell; Windows CI runs the binary.
    let via = cfg!(unix).then_some(launcher.as_path());
    let (code, took) = trigger(&home, via, &["--repo", &folder, "--event", "post-commit"]);
    assert_eq!(code, 0);
    assert!(took < Duration::from_secs(10), "took {took:?}");
    // The engine got it, and logged why nothing ran.
    let deadline = Instant::now() + common::PATIENCE;
    loop {
        let found = veltrix_core::logging::newest_log(&home.logs())
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .any(|v| {
                v["fields"]["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("git hook ignored: not a project's repository"))
            });
        if found {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the engine never logged the firing"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The whole chain on a real repository: a hook installed with `git.hooks.install`, a real
/// `git commit`, the launcher, `veltrix-engine trigger`, and `trigger.fire` matching the
/// project and its `git_hook` trigger.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_real_commit_fires_an_installed_hook() {
    use common::{call, call_raw, connect, hello, token_of};
    let home = Home::new("trigger-e2e");
    let (_engine, endpoint) = start_engine(&home);
    let mut s = connect(&endpoint).await;
    assert!(hello(&mut s, &token_of(&home), "desktop").await["result"].is_object());
    // Git is found in the background.
    let deadline = Instant::now() + common::PATIENCE;
    let mut n = 1;
    loop {
        n += 1;
        let st = call(&mut s, n, "engine.status", serde_json::json!({})).await;
        if st["result"]["git"]["state"] == "ready" {
            break;
        }
        assert!(Instant::now() < deadline, "git never ready: {st}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // A repository with a post-commit trigger, committed with the test home's environment
    // (the hook inherits it, as a user's would).
    let repo = home.0.join("repo");
    std::fs::create_dir_all(repo.join(".veltrix")).unwrap();
    std::fs::write(
        repo.join(".veltrix/pipeline.json"),
        r#"{ "schema_version": 1, "name": "E2E",
             "triggers": [{ "type": "git_hook", "events": ["post-commit"] }],
             "stages": [{ "id": "hello", "type": "custom", "image": "catalogue:node-24", "commands": ["true"] }] }"#,
    )
    .unwrap();
    let git = |args: &[&str]| {
        let mut path = std::env::var_os("PATH").unwrap_or_default();
        if path.is_empty() {
            path = "/usr/bin:/bin".into();
        }
        let ok = Command::new("git")
            .current_dir(&repo)
            .args(args)
            .env_clear()
            .envs(home.env())
            .env("PATH", path)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    };
    git(&["init", "-q", "-b", "main"]);
    for (k, v) in [
        ("user.name", "Test"),
        ("user.email", "test@example.com"),
        ("commit.gpgsign", "false"),
    ] {
        git(&["config", k, v]);
    }
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "first"]);

    n += 1;
    let ws = call(&mut s, n, "workspace.list", serde_json::json!({})).await["result"]["workspaces"]
        [0]["workspace_id"]
        .as_str()
        .unwrap()
        .to_owned();
    n += 1;
    let added = call(
        &mut s,
        n,
        "project.add",
        serde_json::json!({ "path": repo.to_string_lossy(), "workspace_id": ws }),
    )
    .await;
    let project = added["result"]["project"]["project_id"]
        .as_str()
        .unwrap_or_else(|| panic!("{added}"))
        .to_owned();
    n += 1;
    let op = veltrix_core::ipc::secret::uuid_v7().unwrap();
    let installed = call_raw(
        &mut s,
        n,
        "git.hooks.install",
        serde_json::json!({ "meta": { "operation_id": op, "project_id": project },
                            "input": { "events": ["post-commit"] } }),
    )
    .await;
    assert_eq!(
        installed["result"]["events"][0]["state"], "installed",
        "{installed}"
    );

    // A real commit runs the hook.
    std::fs::write(repo.join("change.txt"), "x\n").unwrap();
    git(&["add", "-A"]);
    let started = Instant::now();
    git(&["commit", "-q", "-m", "second"]);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the commit waited for the hook"
    );
    let deadline = Instant::now() + common::PATIENCE;
    let fired = loop {
        let lines: Vec<String> = veltrix_core::logging::newest_log(&home.logs())
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter_map(|v| v["fields"]["message"].as_str().map(str::to_owned))
            .filter(|m| m.starts_with("git hook"))
            .collect();
        if let Some(m) = lines.into_iter().next() {
            break m;
        }
        assert!(
            Instant::now() < deadline,
            "the hook never reached the engine"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    // The project and its trigger matched; whether the run then starts depends on the rest of
    // the configuration, which this tiny repository doesn't have.
    assert!(
        fired == "git hook started a run"
            || fired == "git hook ignored: the configuration isn't valid",
        "{fired}"
    );
}
