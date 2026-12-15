use super::*;
use crate::cancel::CancelToken;
use crate::ipc::secret::uuid_string;
use crate::runtime::container::{Exit, create_run_networks, remove_labelled, run as run_container};
use crate::test_support::TempDir;
use std::path::PathBuf;
use std::sync::Mutex;

const INSTALL: &str = "test-install";

fn host(native_linux: bool) -> Host {
    Host {
        memory_total: 8 << 30,
        ncpu: 4,
        native_linux,
        uid_gid: Some((1000, 1000)),
        podman_machine: false,
    }
}

fn caps() -> Vec<String> {
    EXTRA_CAPS.iter().map(|c| (*c).to_owned()).collect()
}

#[test]
fn every_job_type_gets_its_section_11_2_profile() {
    use JobType::*;
    use NetworkKind as N;
    use Workspace as W;
    let table = [
        (DependencyInstall, N::Egress, W::ReadWrite),
        (StaticAnalysis, N::None, W::ReadOnly),
        (Test, N::Internal, W::ReadWrite),
        (VulnerabilityAudit, N::Egress, W::ReadOnly),
        (Custom, N::Internal, W::ReadWrite),
        (StaticBuild, N::Internal, W::ReadWrite),
        (Service, N::Internal, W::Absent),
        (MigrationTest, N::Internal, W::Absent),
    ];
    for (job, network, workspace) in table {
        let p = profile(job, None, Some("1000"), &host(false));
        assert_eq!(
            (p.network, p.workspace, p.widened, p.extra_caps.len()),
            (network, workspace, None, 0),
            "{job:?}"
        );
    }
}

#[test]
fn stage_types_map_to_job_types() {
    for (stage, job) in [
        ("dependency_install", Some(JobType::DependencyInstall)),
        ("static_analysis", Some(JobType::StaticAnalysis)),
        ("test", Some(JobType::Test)),
        ("vulnerability_audit", Some(JobType::VulnerabilityAudit)),
        ("custom", Some(JobType::Custom)),
        ("static_build", Some(JobType::StaticBuild)),
        ("compatibility_check", None),
        ("image_build", None),
        ("deployment", None),
        ("manual_approval", None),
    ] {
        assert_eq!(JobType::of_stage(stage), job, "{stage}");
        if let Some(j) = job {
            assert_eq!(j.as_str(), stage);
        }
    }
}

#[test]
fn a_stage_may_narrow_or_widen_and_a_widening_is_noted() {
    let h = host(false);
    let p = profile(JobType::Test, Some(NetworkKind::Egress), None, &h);
    assert_eq!(p.network, NetworkKind::Egress);
    assert_eq!(p.widened, Some(NetworkKind::Internal));
    assert_eq!(
        p.notice().unwrap(),
        "this test stage uses the egress network instead of its default, internal"
    );
    let p = profile(
        JobType::StaticAnalysis,
        Some(NetworkKind::Internal),
        None,
        &h,
    );
    assert_eq!(p.widened, Some(NetworkKind::None));
    // Narrowing isn't a widening.
    let p = profile(
        JobType::DependencyInstall,
        Some(NetworkKind::None),
        None,
        &h,
    );
    assert_eq!(
        (p.network, p.widened, p.notice()),
        (NetworkKind::None, None, None)
    );
    // Services and the migration test aren't stages: no override.
    let p = profile(JobType::Service, Some(NetworkKind::Egress), None, &h);
    assert_eq!(p.network, NetworkKind::Internal);
    for s in ["none", "internal", "egress"] {
        assert_eq!(NetworkKind::parse(s).unwrap().as_str(), s);
    }
    assert_eq!(NetworkKind::parse("host"), None);
}

#[test]
fn root_is_read_from_the_image_user() {
    for root in [
        None,
        Some(""),
        Some("root"),
        Some("0"),
        Some("0:0"),
        Some("root:staff"),
    ] {
        assert!(runs_as_root(root), "{root:?}");
    }
    for not in [
        Some("node"),
        Some("1000"),
        Some("www-data:www-data"),
        Some("1000:0"),
    ] {
        assert!(!runs_as_root(not), "{not:?}");
    }
}

#[test]
fn capabilities_for_root_installs_off_native_linux_and_root_services() {
    let vm = host(false);
    let linux = host(true);
    assert_eq!(
        profile(JobType::DependencyInstall, None, None, &vm).extra_caps,
        caps()
    );
    assert_eq!(
        profile(JobType::Service, None, Some("0"), &vm).extra_caps,
        caps()
    );
    assert!(
        profile(JobType::DependencyInstall, None, Some("node"), &vm)
            .extra_caps
            .is_empty()
    );
    assert!(
        profile(JobType::DependencyInstall, None, None, &linux)
            .extra_caps
            .is_empty()
    );
    // Services keep the image's own user on native Linux too (E18-05).
    assert_eq!(
        profile(JobType::Service, None, None, &linux).extra_caps,
        caps()
    );
    assert!(
        profile(JobType::Service, None, Some("999"), &linux)
            .extra_caps
            .is_empty()
    );
    for job in [
        JobType::StaticAnalysis,
        JobType::Test,
        JobType::VulnerabilityAudit,
        JobType::Custom,
        JobType::StaticBuild,
        JobType::MigrationTest,
    ] {
        assert!(
            profile(job, None, None, &vm).extra_caps.is_empty(),
            "{job:?}"
        );
    }
}

fn labels(job: [u8; 16]) -> Labels {
    Labels {
        install: INSTALL.into(),
        job,
        run: Some(job),
        project: None,
    }
}

fn job(workspace: Vec<Mount>, caches: Vec<Mount>) -> Job {
    Job {
        image: crate::runtime::check::PROBE_IMAGE.into(),
        cmd: vec!["true".into()],
        env: vec![],
        workdir: Some("/workspace".into()),
        workspace,
        caches,
        memory: None,
        nano_cpus: None,
        labels: labels([0x31; 16]),
    }
}

fn nets() -> RunNetworks {
    RunNetworks {
        internal: "veltrix-r-internal".into(),
        egress: "veltrix-r-egress".into(),
    }
}

#[test]
fn the_spec_follows_the_profile() {
    let worktree = Mount {
        source: Source::Worktree(PathBuf::from("/w")),
        target: "/workspace".into(),
        read_only: false,
    };
    let deps = Mount {
        source: Source::Volume("veltrix-run-r-deps-0".into()),
        target: "/workspace/vendor".into(),
        read_only: false,
    };
    let cache = Mount {
        source: Source::Volume("veltrix-cache-p-composer".into()),
        target: "/tmp/composer-cache".into(),
        read_only: false,
    };
    let h = host(false);
    let ws = || job(vec![worktree.clone(), deps.clone()], vec![cache.clone()]);

    // Static analysis: no network, everything read-only.
    let s = profile(JobType::StaticAnalysis, None, None, &h).spec(ws(), &nets(), Some("10.0.0.2"));
    assert_eq!(s.network, Network::None);
    assert!(s.mounts.iter().all(|m| m.read_only), "{:?}", s.mounts);
    assert_eq!(s.dns, None);

    // Install: egress, read-write, the cache writable, capabilities for a root image.
    let s =
        profile(JobType::DependencyInstall, None, None, &h).spec(ws(), &nets(), Some("10.0.0.2"));
    assert_eq!(s.network, Network::Egress("veltrix-r-egress".into()));
    assert!(s.mounts.iter().all(|m| !m.read_only));
    assert_eq!(s.extra_caps, caps());
    assert_eq!(s.dns, None, "the resolver is on the internal network only");

    // Tests: internal, the resolver, the workspace writable but the cache read-only.
    let s = profile(JobType::Test, None, None, &h).spec(ws(), &nets(), Some("10.0.0.2"));
    assert_eq!(s.network, Network::Internal("veltrix-r-internal".into()));
    assert_eq!(s.dns.as_deref(), Some("10.0.0.2"));
    let ro: Vec<bool> = s.mounts.iter().map(|m| m.read_only).collect();
    assert_eq!(ro, [false, false, true]);

    // A service: no workspace, no caches.
    let s = profile(JobType::Service, None, Some("999"), &h).spec(ws(), &nets(), None);
    assert!(s.mounts.is_empty());
    assert!(s.extra_caps.is_empty());

    // A worktree folder offered as a cache is never mounted as one.
    let odd = job(vec![], vec![worktree.clone()]);
    let s = profile(JobType::DependencyInstall, None, None, &h).spec(odd, &nets(), None);
    assert!(s.mounts.is_empty());
}

// ---- With a real runtime ---------------------------------------------------------------------

async fn real() -> Option<(bollard::Docker, Host)> {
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

async fn pull(docker: &bollard::Docker) {
    use futures_util::StreamExt;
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

/// Runs `spec` to the end; its exit and its stdout and stderr lines.
async fn go(
    docker: &bollard::Docker,
    spec: &Spec,
    host: &Host,
    worktrees: &std::path::Path,
    name: &str,
) -> (Exit, String) {
    let lines = Mutex::new(Vec::<String>::new());
    let out = |_: bool, l: &str| lines.lock().unwrap().push(l.to_owned());
    let exit = run_container(
        docker,
        spec,
        host,
        worktrees,
        name,
        &CancelToken::new(),
        &out,
    )
    .await
    .unwrap();
    (exit, lines.into_inner().unwrap().join("\n"))
}

#[tokio::test(flavor = "multi_thread")]
async fn real_containers_get_their_profiles() {
    let Some((docker, host)) = real().await else {
        eprintln!("no Linux container runtime: skipped");
        return;
    };
    pull(&docker).await;
    let dir = TempDir::new("profile-real");
    let worktrees = dir.path().join("worktrees");
    let run_dir = worktrees.join("p").join("r");
    std::fs::create_dir_all(&run_dir).unwrap();
    std::fs::write(run_dir.join("hello.txt"), "hi\n").unwrap();
    let run = crate::ipc::secret::uuid_v7_bytes().unwrap();
    let networks = create_run_networks(&docker, &labels(run)).await.unwrap();
    let ws = || {
        vec![Mount {
            source: Source::Worktree(run_dir.clone()),
            target: "/workspace".into(),
            read_only: false,
        }]
    };
    let image_user = image_user(&docker, crate::runtime::check::PROBE_IMAGE)
        .await
        .unwrap();
    assert!(runs_as_root(image_user.as_deref()), "busybox runs as root");
    let job_of = |cmd: &str, n: u8| Job {
        cmd: vec!["sh".into(), "-c".into(), cmd.into()],
        labels: Labels {
            job: [n; 16],
            ..labels(run)
        },
        ..job(ws(), vec![])
    };
    let name = |what: &str| format!("veltrix-test-{what}-{}", uuid_string(&run));

    // Static analysis: no network interface but loopback, and a read-only workspace.
    let p = profile(JobType::StaticAnalysis, None, image_user.as_deref(), &host);
    let s = p.spec(
        job_of(
            "cat /workspace/hello.txt; ls /sys/class/net; \
             touch /workspace/x 2>/dev/null && echo wrote || echo read-only",
            1,
        ),
        &networks,
        None,
    );
    let (exit, text) = go(&docker, &s, &host, &worktrees, &name("lint")).await;
    assert_eq!(exit, Exit::Code(0), "{text}");
    assert!(text.contains("hi"), "{text}");
    assert!(text.contains("read-only"), "{text}");
    assert!(
        text.lines().filter(|l| *l == "lo").count() == 1
            && !text.lines().any(|l| l.starts_with("eth")),
        "only loopback: {text}"
    );

    // A service on the internal network, and a test job that reaches it by name but can't
    // reach the internet; its workspace is writable.
    let svc_name = name("svc");
    let sp = profile(JobType::Service, None, image_user.as_deref(), &host);
    let svc = sp.spec(
        Job {
            cmd: ["sh", "-c", "mkdir -p /tmp/www && echo service-up > /tmp/www/index.html && exec httpd -f -p 8080 -h /tmp/www"]
                .map(str::to_owned)
                .to_vec(),
            workdir: None,
            labels: Labels {
                job: [2; 16],
                ..labels(run)
            },
            ..job(vec![], vec![])
        },
        &networks,
        None,
    );
    let token = CancelToken::new();
    let svc_task = {
        let (docker, host, worktrees, svc_name, token) = (
            docker.clone(),
            host.clone(),
            worktrees.clone(),
            svc_name.clone(),
            token.clone(),
        );
        tokio::spawn(async move {
            let out = |_: bool, _: &str| {};
            let _ = run_container(&docker, &svc, &host, &worktrees, &svc_name, &token, &out).await;
        })
    };
    let tp = profile(JobType::Test, None, image_user.as_deref(), &host);
    let s = tp.spec(
        job_of(
            &format!(
                "for i in 1 2 3 4 5 6 7 8 9 10; do wget -q -T 2 -O - http://{svc_name}:8080/ && break; sleep 1; done; \
                 wget -q -T 3 -O /dev/null http://example.com/ 2>/dev/null && echo internet || echo no-internet; \
                 touch /workspace/x && echo wrote; grep CapEff /proc/self/status"
            ),
            3,
        ),
        &networks,
        None,
    );
    let (exit, text) = go(&docker, &s, &host, &worktrees, &name("test")).await;
    token.cancel(crate::cancel::CancelReason::User);
    let _ = svc_task.await;
    assert_eq!(exit, Exit::Code(0), "{text}");
    assert!(text.contains("service-up"), "reaches the service: {text}");
    assert!(text.contains("no-internet"), "{text}");
    assert!(text.contains("wrote"), "{text}");
    assert!(text.contains("CapEff:\t0000000000000000"), "{text}");

    // Install: egress (its host aliases) and, off native Linux, the five capabilities.
    let ip = profile(
        JobType::DependencyInstall,
        None,
        image_user.as_deref(),
        &host,
    );
    let s = ip.spec(
        job_of(
            "grep -c docker.internal /etc/hosts; grep CapEff /proc/self/status",
            4,
        ),
        &networks,
        None,
    );
    let (exit, text) = go(&docker, &s, &host, &worktrees, &name("install")).await;
    assert_eq!(exit, Exit::Code(0), "{text}");
    assert!(
        text.lines().any(|l| l.trim() == "2"),
        "egress aliases: {text}"
    );
    if host.native_linux {
        assert!(text.contains("CapEff:\t0000000000000000"), "{text}");
    } else {
        // CHOWN, DAC_OVERRIDE, FOWNER, SETGID, SETUID: bits 0, 1, 3, 6, 7.
        assert!(text.contains("CapEff:\t00000000000000cb"), "{text}");
    }

    assert!(remove_labelled(&docker, INSTALL, run).await >= 2);
}
