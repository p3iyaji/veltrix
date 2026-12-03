use super::*;
use crate::test_support::TempDir;

#[test]
fn nslookup_answers_are_recognised() {
    let refused = "Server:\t\t127.0.0.11\nAddress:\t127.0.0.11:53\n\n** server can't find example.com: SERVFAIL\n";
    assert!(!nslookup_answered(1, refused));
    let answered = "Server:\t\t127.0.0.11\nAddress:\t127.0.0.11:53\n\nNon-authoritative answer:\nName:\texample.com\nAddress: 93.184.215.14\n";
    assert!(nslookup_answered(0, answered));
    // A zero exit without an answer (some busybox builds) isn't a leak.
    assert!(!nslookup_answered(0, refused));
    // A refusal is a reply; a timeout isn't (the resolver may not be listening yet).
    assert!(nslookup_replied(1, refused));
    assert!(nslookup_replied(0, answered));
    let silent = ";; connection timed out; no servers could be reached\n";
    assert!(!nslookup_replied(1, silent));
}

#[test]
fn architecture_and_cli_choices() {
    assert_eq!(other_arch("aarch64"), "amd64");
    assert_eq!(other_arch("arm64"), "amd64");
    assert_eq!(other_arch("x86_64"), "arm64");
    assert_eq!(CliKind::for_product("Podman Engine"), CliKind::Podman);
    assert_eq!(
        CliKind::for_product("Docker Desktop 4.93.0 (240920)"),
        CliKind::Docker
    );
    assert_eq!(CliKind::for_product("OrbStack"), CliKind::Docker);
    assert!(PROBE_IMAGE.contains("@sha256:"), "pinned by digest");
}

/// The cross-platform build starts from the other platform's own manifest, never the index
/// (on Podman that would move the index reference to a foreign-architecture image).
#[test]
fn the_cross_build_starts_from_a_platform_manifest() {
    let index = PROBE_IMAGE.split_once('@').unwrap().1;
    for (platform, digest) in PROBE_PLATFORMS {
        let from = probe_for(platform);
        assert_eq!(from, format!("docker.io/library/busybox@{digest}"));
        assert!(!from.contains(index));
    }
    assert_eq!(probe_for("linux/riscv64"), PROBE_IMAGE);
}

fn c(id: &'static str, required: &'static str, status: &'static str) -> Capability {
    cap(id, required, status, "", None)
}

#[test]
fn usable_needs_every_required_capability() {
    let mut caps = vec![
        c("api_version", "yes", "passed"),
        c("buildkit", "no", "failed"),
        c("dns_isolation", "tests", "failed"),
        c("cross_platform", "cross_target", "failed"),
        c("architecture", "info", "info"),
    ];
    assert!(usable(&caps));
    caps.push(c("bind_mount", "yes", "not_run"));
    assert!(!usable(&caps), "not run is never passed");
}

fn info(version: &str) -> Info {
    Info {
        product: "Docker Desktop".into(),
        version: version.into(),
        api_version: "1.56".into(),
        os: "linux".into(),
        arch: "arm64".into(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn reports_are_cached_per_runtime_identity() {
    let dir = TempDir::new("rt-cache");
    let db = Database::open(dir.path()).unwrap();
    assert_eq!(cached(&db, &identity(&info("1"))).await.unwrap(), None);
    let caps = [c("api_version", "yes", "passed")];
    for v in 0..7 {
        store(&db, report(&info(&v.to_string()), &caps))
            .await
            .unwrap();
    }
    // Only the last five identities are kept, newest first.
    assert_eq!(cached(&db, &identity(&info("1"))).await.unwrap(), None);
    let r = cached(&db, &identity(&info("6"))).await.unwrap().unwrap();
    assert_eq!(r["runtime"]["version"], "6");
    assert_eq!(r["usable"], true);
    // Checking again replaces the entry for the same runtime.
    store(
        &db,
        report(&info("6"), &[c("api_version", "yes", "failed")]),
    )
    .await
    .unwrap();
    let r = cached(&db, &identity(&info("6"))).await.unwrap().unwrap();
    assert_eq!(r["usable"], false);
    assert_eq!(load(&db).await.unwrap().len(), CACHE_ENTRIES);
}

/// The whole check against a real runtime running Linux containers, when there is one (CI's
/// Ubuntu runner, a developer's Docker Desktop). Elsewhere it says so and passes.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_runtime_passes_the_required_checks() {
    let detected = crate::test_support::test_runtime().await;
    let Some((i, docker)) = detected.selected.clone() else {
        eprintln!("no container runtime: skipped");
        return;
    };
    let report = &detected.reports[i];
    let info = report.info.clone().unwrap();
    if info.os != "linux" {
        eprintln!("{} runs {} containers: skipped", info.product, info.os);
        return;
    }
    let dir = TempDir::new("rt-check");
    let token = CancelToken::new();
    let lines = std::sync::Mutex::new(Vec::<String>::new());
    let log = |step: &str, line: &str| lines.lock().unwrap().push(format!("{step}: {line}"));
    let probe = Probe {
        docker: &docker,
        info: &info,
        endpoint: &report.candidate.url,
        data: dir.path(),
        token: &token,
        log: &log,
        install: "test-install",
    };
    let caps = run(&probe).await.unwrap();
    for c in &caps {
        eprintln!("{:<18} {:<8} {}", c.id, c.status, c.detail);
    }
    let status = |id: &str| caps.iter().find(|c| c.id == id).unwrap().status;
    for id in [
        "api_version",
        "image_pull",
        "networks_internal",
        "volumes",
        "resource_limits",
        "bind_mount",
        "save_load",
        "build",
    ] {
        assert_eq!(status(id), "passed", "{id}");
    }
    assert_ne!(status("dns_isolation"), "not_run");
    // A leaking runtime (Podman 4.9 in CI) is contained by the refusing resolver (E08-09).
    match status("dns_isolation") {
        "failed" => assert_eq!(status("dns_containment"), "passed"),
        _ => assert_eq!(status("dns_containment"), "info"),
    }
    if std::env::var("VELTRIX_TEST_EXPECT_LEAK").as_deref() == Ok("1") {
        assert_eq!(
            status("dns_isolation"),
            "failed",
            "this runtime was expected to leak"
        );
    }
    assert!(usable(&caps));
    assert!(!lines.lock().unwrap().is_empty(), "progress is logged");
    // Nothing is left behind: no probe folders, no probe containers.
    let left: Vec<_> = std::fs::read_dir(dir.path().join("worktrees"))
        .map(|d| d.flatten().collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
    let containers = docker
        .list_containers(Some(bollard::query_parameters::ListContainersOptions {
            all: true,
            filters: Some([("label".to_owned(), vec![LABEL.to_owned()])].into()),
            ..Default::default()
        }))
        .await
        .unwrap();
    assert!(containers.is_empty(), "{containers:?}");
}

/// The check as a job, against a fake runtime that answers only `/_ping` and `/version`:
/// it finishes, reports what it couldn't do as failed or not run, and is cached.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn the_check_runs_as_a_job_and_is_cached() {
    use crate::jobs::{Limits, Scheduler};
    use crate::lifecycle::Lifecycle;
    use crate::test_support::FakeDocker;

    let dir = TempDir::short("rt-job");
    let socket = dir.path().join("d.sock");
    let _fake = FakeDocker::start(&socket, "Fake Engine");
    let url = format!("unix://{}", socket.display());
    let db = Arc::new(Database::open(dir.path()).unwrap());
    // The fake is the chosen runtime; nothing else is found (Windows' pipes can't be reached).
    crate::runtime::set_chosen(&db, Some(url)).await.unwrap();
    let runtime = Arc::new(RuntimeState::with_search(|| crate::runtime::Search {
        env: Box::new(|_| None),
        os: "windows",
        podman_sockets: Some(vec![]),
    }));
    runtime.refresh(Some(&db)).await;
    let (_, info, _) = runtime.selected().expect("the fake is selected");

    let lifecycle = Lifecycle::new();
    lifecycle.mark_ready();
    let runner: Arc<dyn JobRunner> = Arc::new(CheckRunner {
        runtime: Arc::clone(&runtime),
        database: Arc::clone(&db),
        data: dir.path().to_path_buf(),
        install: "test-install".into(),
    });
    let jobs = Scheduler::new(
        Arc::clone(&db),
        lifecycle,
        None,
        vec![runner],
        Limits::default(),
    );
    let s = submission().unwrap();
    let id = s.id;
    jobs.submit(s).await.unwrap();
    let job = loop {
        let j = jobs.get(id).await.unwrap().unwrap();
        if j["finished_at"].is_string() {
            break j;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(job["state"], "succeeded", "{job}");
    let report = &job["result"];
    let status = |id: &str| {
        report["capabilities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap_or_else(|| panic!("{id}"))["status"]
            .clone()
    };
    assert_eq!(status("api_version"), "passed");
    assert_eq!(status("image_pull"), "failed");
    for id in [
        "resource_limits",
        "bind_mount",
        "dns_isolation",
        "save_load",
    ] {
        assert_eq!(
            status(id),
            "not_run",
            "{id}: never passed without the image"
        );
    }
    assert_eq!(report["usable"], false);
    assert_eq!(
        cached(&db, &identity(&info)).await.unwrap().as_ref(),
        Some(report)
    );
}
