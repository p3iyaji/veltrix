use super::*;
use crate::runtime::Search;
use crate::test_support::TempDir;

const JOB: [u8; 16] = [0x21; 16];
/// Tests' install label: never a real install's.
const INSTALL: &str = "test-install";

fn host(native: bool) -> Host {
    Host {
        memory_total: 8 * 1024 * 1024 * 1024,
        ncpu: 8,
        native_linux: native,
        uid_gid: Some((1000, 1000)),
        podman_machine: false,
    }
}

fn spec(network: Network, mounts: Vec<Mount>) -> Spec {
    Spec {
        image: crate::runtime::check::PROBE_IMAGE.into(),
        cmd: vec!["true".into()],
        env: vec!["A=1".into()],
        workdir: Some("/workspace".into()),
        mounts,
        network,
        extra_caps: vec![],
        memory: None,
        nano_cpus: None,
        dns: None,
        labels: Labels {
            install: INSTALL.into(),
            job: JOB,
            run: Some([0x22; 16]),
            project: Some([0x23; 16]),
        },
    }
}

fn code(r: Result<(), RpcError>) -> String {
    r.unwrap_err().data["code"].as_str().unwrap().to_owned()
}

#[test]
fn runtime_sockets_are_recognised() {
    for yes in [
        "/var/run/docker.sock",
        "/run/podman/podman.sock",
        "/Users/a/.docker/run/docker.sock",
        "/var/run",
        "/run/",
        "/var/run/docker",
        "/run/containerd/x",
        r"\\.\pipe\docker_engine",
        "npipe:////./pipe/docker_engine",
        "//./pipe/podman-machine-default",
    ] {
        assert!(is_runtime_socket(yes), "{yes}");
    }
    for no in [
        "/workspace",
        "/work/containerd-tools/src",
        "/var/runner",
        "/tmp/sockets/x",
    ] {
        assert!(!is_runtime_socket(no), "{no}");
    }
}

#[test]
fn the_profile_refuses_runtime_sockets_and_foreign_mounts() {
    let dir = TempDir::new("ctr-validate");
    let worktrees = dir.path().join("worktrees");
    let run = worktrees.join("p").join("r");
    std::fs::create_dir_all(&run).unwrap();
    let mount = |source, target: &str| Mount {
        source,
        target: target.into(),
        read_only: false,
    };
    let h = host(false);
    let ok = spec(
        Network::None,
        vec![
            mount(Source::Worktree(run.clone()), "/workspace"),
            mount(Source::Volume("veltrix-deps-x".into()), "/workspace/vendor"),
        ],
    );
    validate(&ok, &worktrees, &h).unwrap();

    let sock = dir.path().join("docker.sock");
    std::fs::write(&sock, "").unwrap();
    for (m, why) in [
        (mount(Source::Worktree(sock), "/x"), "socket"),
        (
            mount(Source::Worktree("/var/run/docker.sock".into()), "/x"),
            "socket",
        ),
        (
            mount(Source::Worktree(run.clone()), "/var/run/docker.sock"),
            "socket",
        ),
        (mount(Source::Volume("docker.sock".into()), "/x"), "volume"),
        (
            mount(Source::Volume("someone-elses".into()), "/x"),
            "volume",
        ),
        (
            mount(Source::Worktree(dir.path().to_path_buf()), "/x"),
            "worktree",
        ),
        (mount(Source::Worktree(worktrees.clone()), "/x"), "worktree"),
        (
            mount(Source::Worktree(run.join("..").join("..")), "/x"),
            "worktree",
        ),
        (mount(Source::Worktree(run.clone()), "relative"), "absolute"),
        (mount(Source::Worktree(run.clone()), "/a/../b"), "absolute"),
        (mount(Source::Worktree(run.clone()), "/"), "absolute"),
    ] {
        let s = spec(Network::None, vec![m.clone()]);
        let e = validate(&s, &worktrees, &h).unwrap_err();
        assert_eq!(e.data["code"], "RUNTIME_PROFILE_REFUSED", "{m:?}");
        assert!(e.message.contains(why), "{m:?}: {}", e.message);
    }

    let mut s = ok.clone();
    s.extra_caps = vec!["SYS_ADMIN".into()];
    assert_eq!(
        code(validate(&s, &worktrees, &h)),
        "RUNTIME_PROFILE_REFUSED"
    );
    s.extra_caps = EXTRA_CAPS.iter().map(|c| (*c).to_owned()).collect();
    validate(&s, &worktrees, &h).unwrap();
    let mut s = ok.clone();
    s.memory = Some(7 * 1024 * 1024 * 1024);
    assert_eq!(
        code(validate(&s, &worktrees, &h)),
        "RUNTIME_PROFILE_REFUSED"
    );
    let mut s = ok.clone();
    s.nano_cpus = Some(9_000_000_000);
    assert_eq!(
        code(validate(&s, &worktrees, &h)),
        "RUNTIME_PROFILE_REFUSED"
    );
    let mut s = ok.clone();
    s.env = vec!["=x".into()];
    assert_eq!(
        code(validate(&s, &worktrees, &h)),
        "RUNTIME_PROFILE_REFUSED"
    );
    let mut s = ok;
    s.image = String::new();
    assert_eq!(
        code(validate(&s, &worktrees, &h)),
        "RUNTIME_PROFILE_REFUSED"
    );
}

#[test]
fn the_baseline_profile_is_applied() {
    let h = host(false);
    let c = host_config(&spec(Network::None, vec![]), &h);
    assert_eq!(c.privileged, Some(false));
    assert_eq!(c.cap_drop, Some(vec!["ALL".to_owned()]));
    assert_eq!(c.cap_add, None);
    assert_eq!(
        c.security_opt,
        Some(vec!["no-new-privileges:true".to_owned()])
    );
    assert_eq!(c.pids_limit, Some(2048));
    assert_eq!(c.memory, Some(DEFAULT_MEMORY));
    assert_eq!(c.nano_cpus, Some(4_000_000_000), "half the CPUs");
    assert_eq!(c.tmpfs.unwrap()["/tmp"], TMP_OPTIONS);
    assert_eq!(c.network_mode.as_deref(), Some("none"));
    assert_eq!(c.extra_hosts, None);
    assert!(c.binds.is_none(), "mounts only, never binds strings");

    // The memory default never exceeds 75 % of a small runtime.
    let small = Host {
        memory_total: 2 * 1024 * 1024 * 1024,
        ..h.clone()
    };
    let c = host_config(&spec(Network::None, vec![]), &small);
    assert_eq!(c.memory, Some(1536 * 1024 * 1024));

    let c = host_config(&spec(Network::Internal("n-int".into()), vec![]), &h);
    assert_eq!(c.network_mode.as_deref(), Some("n-int"));
    assert_eq!(c.extra_hosts, None);
    let c = host_config(&spec(Network::Egress("n-out".into()), vec![]), &h);
    assert_eq!(c.network_mode.as_deref(), Some("n-out"));
    assert_eq!(
        c.extra_hosts,
        Some(vec![
            "host.docker.internal:127.0.0.1".to_owned(),
            "gateway.docker.internal:127.0.0.1".to_owned()
        ])
    );
}

/// Podman is Podman machine off Linux; rootless Podman on Linux has no VM.
#[test]
fn podman_machine_is_podman_off_linux() {
    let off_linux = !cfg!(target_os = "linux");
    assert_eq!(is_podman_machine("Podman Engine"), off_linux);
    assert!(!is_podman_machine("Docker Desktop 4.93.0 (240920)"));
    assert!(!is_podman_machine("Docker Engine - Community"));
}

#[test]
fn native_linux_runs_as_the_user_with_labels() {
    let mut s = spec(Network::None, vec![]);
    s.env.push("HOME=/root".into());
    let b = create_body(&s, &host(true));
    assert_eq!(b.user.as_deref(), Some("1000:1000"));
    let env = b.env.unwrap();
    assert!(env.contains(&"HOME=/tmp".to_owned()));
    assert!(!env.contains(&"HOME=/root".to_owned()));
    assert_eq!(b.network_disabled, Some(true));
    let labels = b.labels.unwrap();
    assert_eq!(labels[LABEL_INSTALL], INSTALL);
    assert_eq!(labels[LABEL_JOB], uuid_string(&JOB));
    assert_eq!(labels[LABEL_RUN], uuid_string(&[0x22; 16]));
    assert_eq!(labels[LABEL_PROJECT], uuid_string(&[0x23; 16]));

    let b = create_body(&s, &host(false));
    assert_eq!(b.user, None, "VM runtimes keep the image's user");
}

#[tokio::test(flavor = "multi_thread")]
async fn leftovers_wait_for_a_runtime() {
    let state = Arc::new(RuntimeState::with_search(|| Search {
        env: Box::new(|_| None),
        os: "windows",
        podman_sockets: Some(vec![]),
    }));
    let l = RuntimeLeftovers::new(Arc::clone(&state), INSTALL.into());
    l.clear(JOB).await;
    l.clear([0x24; 16]).await;
    assert_eq!(l.pending(), 2);
    // Still no runtime: nothing happens, the IDs keep waiting.
    assert_eq!(l.drain().await, 0);
    assert_eq!(l.pending(), 2);
}

// ---- With a real runtime ---------------------------------------------------------------------

/// A runtime running Linux containers, or `None` (the test then passes, saying so).
async fn real() -> Option<(Docker, Host)> {
    let d = crate::test_support::test_runtime().await;
    let (i, docker) = d.selected.clone()?;
    let info = d.reports[i].info.clone()?;
    if info.os != "linux" {
        eprintln!("{} runs {} containers: skipped", info.product, info.os);
        return None;
    }
    let host = Host::of(&docker, &info.product).await.ok()?;
    Some((docker, host))
}

async fn pull(docker: &Docker) {
    let mut s = docker.create_image(
        Some(bollard::query_parameters::CreateImageOptions {
            from_image: Some(crate::runtime::check::PROBE_IMAGE.into()),
            ..Default::default()
        }),
        None,
        None,
    );
    while let Some(r) = s.next().await {
        r.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_real_job_container_runs_hardened() {
    let Some((docker, host)) = real().await else {
        eprintln!("no Linux container runtime: skipped");
        return;
    };
    pull(&docker).await;
    let dir = TempDir::new("ctr-real");
    let worktrees = dir.path().join("worktrees");
    let run_dir = worktrees.join("p").join("r");
    std::fs::create_dir_all(&run_dir).unwrap();
    std::fs::write(run_dir.join("hello.txt"), "from the worktree\n").unwrap();
    let job = crate::ipc::secret::uuid_v7_bytes().unwrap();
    let labels = Labels {
        install: INSTALL.into(),
        job,
        run: Some(job),
        project: None,
    };
    let nets = create_run_networks(&docker, &labels).await.unwrap();

    let mut s = spec(
        Network::Egress(nets.egress.clone()),
        vec![Mount {
            source: Source::Worktree(run_dir.clone()),
            target: "/workspace".into(),
            read_only: true,
        }],
    );
    s.labels = labels.clone();
    s.cmd = [
        "sh",
        "-c",
        "grep CapEff /proc/self/status; grep NoNewPrivs /proc/self/status; \
         cat /workspace/hello.txt; id -u; grep docker.internal /etc/hosts; \
         touch /workspace/x 2>/dev/null || echo read-only; echo to-stderr >&2; exit 3",
    ]
    .map(str::to_owned)
    .to_vec();
    let lines = Mutex::new(Vec::<(bool, String)>::new());
    let out = |err: bool, l: &str| lines.lock().unwrap().push((err, l.to_owned()));
    let name = format!("veltrix-test-{}", uuid_string(&job));
    let exit = run(
        &docker,
        &s,
        &host,
        &worktrees,
        &name,
        &CancelToken::new(),
        &out,
    )
    .await
    .unwrap();
    assert_eq!(exit, Exit::Code(3));
    let lines = lines.into_inner().unwrap();
    let stdout: Vec<&str> = lines
        .iter()
        .filter(|(e, _)| !e)
        .map(|(_, l)| l.as_str())
        .collect();
    let text = stdout.join("\n");
    assert!(text.contains("CapEff:\t0000000000000000"), "{text}");
    assert!(text.contains("NoNewPrivs:\t1"), "{text}");
    assert!(text.contains("from the worktree"), "{text}");
    assert!(text.contains("read-only"), "{text}");
    for name in ["host.docker.internal", "gateway.docker.internal"] {
        assert!(
            stdout
                .iter()
                .any(|l| l.starts_with("127.0.0.1") && l.split_whitespace().any(|w| w == name)),
            "{name}: {text}"
        );
    }
    if host.native_linux {
        let uid = host.uid_gid.unwrap().0.to_string();
        assert!(stdout.contains(&uid.as_str()), "runs as the user: {text}");
    }
    assert!(lines.contains(&(true, "to-stderr".to_owned())));

    // The socket stays out even when asked for in the container.
    s.mounts.push(Mount {
        source: Source::Worktree(run_dir.clone()),
        target: "/var/run/docker.sock".into(),
        read_only: true,
    });
    let e = run(
        &docker,
        &s,
        &host,
        &worktrees,
        &name,
        &CancelToken::new(),
        &|_, _| {},
    )
    .await
    .unwrap_err();
    assert_eq!(e.data["code"], "RUNTIME_PROFILE_REFUSED");

    // Everything labelled with the run goes, and nothing else.
    assert!(
        remove_labelled(&docker, INSTALL, job).await >= 2,
        "both networks"
    );
    assert_eq!(remove_labelled(&docker, INSTALL, job).await, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_stops_the_container_and_leftovers_are_cleared() {
    let Some((docker, host)) = real().await else {
        eprintln!("no Linux container runtime: skipped");
        return;
    };
    pull(&docker).await;
    let dir = TempDir::new("ctr-cancel");
    let worktrees = dir.path().join("worktrees");
    std::fs::create_dir_all(&worktrees).unwrap();
    let job = crate::ipc::secret::uuid_v7_bytes().unwrap();
    let mut s = spec(Network::None, vec![]);
    s.labels = Labels {
        install: INSTALL.into(),
        job,
        run: None,
        project: None,
    };
    // `sleep` as PID 1 under tini ignores nothing; stop works within the grace.
    s.cmd = vec!["sleep".into(), "60".into()];
    let token = CancelToken::new();
    let canceller = {
        let t = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(800)).await;
            t.cancel(crate::cancel::CancelReason::User);
        })
    };
    let name = format!("veltrix-test-{}", uuid_string(&job));
    let started = std::time::Instant::now();
    let exit = run(&docker, &s, &host, &worktrees, &name, &token, &|_, _| {})
        .await
        .unwrap();
    canceller.await.unwrap();
    assert!(matches!(exit, Exit::Cancelled(_)), "{exit:?}");
    assert!(started.elapsed() < Duration::from_secs(25));

    // A container left by an interrupted job (created, never started), then recovery.
    docker
        .create_container(
            Some(CreateContainerOptions {
                name: Some(name.clone()),
                ..Default::default()
            }),
            create_body(&s, &host),
        )
        .await
        .unwrap();
    let state = Arc::new(RuntimeState::new());
    state.set(crate::test_support::test_runtime().await);
    let l = RuntimeLeftovers::new(state, INSTALL.into());
    l.clear(job).await;
    assert_eq!(l.pending(), 0);
    let left = docker
        .list_containers(Some(ListContainersOptions {
            all: true,
            filters: Some(HashMap::from([(
                "label".to_owned(),
                vec![format!("{LABEL_JOB}={}", uuid_string(&job))],
            )])),
            ..Default::default()
        }))
        .await
        .unwrap();
    assert!(left.is_empty(), "{left:?}");
}
