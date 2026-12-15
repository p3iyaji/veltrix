use std::sync::Mutex;

use super::*;
use crate::runtime::container::{Exit, Labels, Network, Spec, run};
use crate::test_support::TempDir;

const P: [u8; 16] = [0x51; 16];

#[test]
fn names_targets_and_environment() {
    assert_eq!(
        volume(&P, Manager::Composer),
        format!("veltrix-cache-{}-composer", uuid_string(&P))
    );
    for m in Manager::ALL {
        assert_eq!(Manager::parse(m.as_str()), Some(m));
        assert!(m.target().starts_with("/veltrix-cache/"));
    }
    assert_eq!(Manager::parse("bun"), None);
    let (mounts, env) = mounts(&P, &[Manager::Yarn, Manager::Composer, Manager::Yarn]);
    assert_eq!(
        mounts.iter().map(|m| m.target.as_str()).collect::<Vec<_>>(),
        ["/veltrix-cache/composer", "/veltrix-cache/yarn"]
    );
    assert!(
        mounts
            .iter()
            .all(|m| matches!(&m.source, Source::Volume(v) if v.starts_with("veltrix-cache-")))
    );
    assert_eq!(
        env,
        [
            "COMPOSER_CACHE_DIR=/veltrix-cache/composer",
            "YARN_CACHE_FOLDER=/veltrix-cache/yarn/cache",
            "YARN_GLOBAL_FOLDER=/veltrix-cache/yarn",
        ]
    );
    let (_, env) = mounts_env(&[Manager::Npm, Manager::Pnpm]);
    assert_eq!(
        env,
        [
            "npm_config_cache=/veltrix-cache/npm",
            "npm_config_store_dir=/veltrix-cache/pnpm/store",
        ]
    );
}

fn mounts_env(m: &[Manager]) -> (Vec<Mount>, Vec<String>) {
    mounts(&P, m)
}

#[test]
fn cache_volumes_pass_the_job_container_rules() {
    let host = Host {
        memory_total: 8 << 30,
        ncpu: 4,
        native_linux: false,
        uid_gid: None,
        podman_machine: false,
    };
    let (mounts, env) = mounts(&P, &Manager::ALL);
    let spec = Spec {
        image: "x@sha256:0".into(),
        cmd: vec![],
        env,
        workdir: None,
        mounts,
        network: Network::None,
        extra_caps: vec![],
        memory: None,
        nano_cpus: None,
        labels: Labels {
            install: "i".into(),
            job: [1; 16],
            run: None,
            project: Some(P),
        },
        dns: None,
    };
    let dir = TempDir::new("cache-validate");
    crate::runtime::container::validate(&spec, dir.path(), &host).unwrap();
}

// ---- With a real runtime ---------------------------------------------------------------------

/// Creates a project's caches (owned by the user on native Linux), writes to one from a job,
/// leaves them alone in the orphan sweep's terms, refuses to clear while in use, then clears.
#[tokio::test(flavor = "multi_thread")]
async fn real_caches_are_created_written_and_cleared() {
    let detected = crate::test_support::test_runtime().await;
    let Some((i, docker)) = detected.selected.clone() else {
        eprintln!("no container runtime: skipped");
        return;
    };
    let Some(info) = detected.reports[i].info.clone() else {
        return;
    };
    if info.os != "linux" {
        eprintln!("{} runs {} containers: skipped", info.product, info.os);
        return;
    }
    let host = Host::of(&docker, &info.product).await.unwrap();
    let platform = crate::runtime::image::platform(&info.os, &info.arch);
    let install = "test-install-cache";
    // The job image, present whatever order the tests run in.
    crate::runtime::image::ensure(
        &docker,
        &crate::runtime::check::probe_image(),
        &crate::runtime::image::platform(&info.os, &info.arch),
        &crate::cancel::CancelToken::new(),
        &|_| {},
    )
    .await
    .unwrap();
    let project = crate::ipc::secret::uuid_v7_bytes().unwrap();
    let token = CancelToken::new();

    let made = ensure(
        &docker,
        &host,
        install,
        &project,
        &[Manager::Composer, Manager::Npm],
        &platform,
        &token,
    )
    .await
    .unwrap();
    assert_eq!(made.len(), 2);
    let again = ensure(
        &docker,
        &host,
        install,
        &project,
        &[Manager::Composer, Manager::Npm],
        &platform,
        &token,
    )
    .await
    .unwrap();
    assert!(again.is_empty(), "already there");
    let listed = project_volumes(&docker, install, &project).await.unwrap();
    assert_eq!(listed.len(), 2);
    let v = docker
        .inspect_volume(&volume(&project, Manager::Composer))
        .await
        .unwrap();
    assert_eq!(
        v.labels.get(LABEL_CACHE).map(String::as_str),
        Some("composer")
    );
    assert!(
        !v.labels.contains_key(crate::runtime::container::LABEL_JOB)
            && !v.labels.contains_key(crate::runtime::container::LABEL_RUN),
        "no job or run label, so the sweep keeps it"
    );

    // A job writes into its cache (as the user on native Linux), and a second job reads it.
    let dir = TempDir::new("cache-real");
    let worktrees = dir.path().join("worktrees");
    std::fs::create_dir_all(&worktrees).unwrap();
    let (mounts, env) = mounts(&project, &[Manager::Composer]);
    let job = |cmd: &str, n: u8| Spec {
        image: crate::runtime::check::PROBE_IMAGE.into(),
        cmd: vec!["sh".into(), "-c".into(), cmd.into()],
        env: env.clone(),
        workdir: None,
        mounts: mounts.clone(),
        network: Network::None,
        extra_caps: vec![],
        memory: None,
        nano_cpus: None,
        labels: Labels {
            install: install.into(),
            job: [n; 16],
            run: None,
            project: Some(project),
        },
        dns: None,
    };
    let go = |spec: Spec, name: String| {
        let (docker, host, worktrees, token) = (
            docker.clone(),
            host.clone(),
            worktrees.clone(),
            token.clone(),
        );
        async move {
            let lines = Mutex::new(Vec::<String>::new());
            let exit = run(&docker, &spec, &host, &worktrees, &name, &token, &|_, l| {
                lines.lock().unwrap().push(l.to_owned())
            })
            .await
            .unwrap();
            (exit, lines.into_inner().unwrap().join("\n"))
        }
    };
    let tag = uuid_string(&project);
    let (exit, text) = go(
        job("echo cached > \"$COMPOSER_CACHE_DIR/hit\" && echo wrote", 1),
        format!("veltrix-test-cache-w-{tag}"),
    )
    .await;
    assert_eq!(exit, Exit::Code(0), "{text}");
    let (exit, text) = go(
        job("cat \"$COMPOSER_CACHE_DIR/hit\"", 2),
        format!("veltrix-test-cache-r-{tag}"),
    )
    .await;
    assert_eq!(exit, Exit::Code(0), "{text}");
    assert!(text.contains("cached"), "{text}");

    // In use: a running container holds a cache, so nothing is cleared.
    let holder_token = CancelToken::new();
    let holder = {
        let (docker, host, worktrees, holder_token) = (
            docker.clone(),
            host.clone(),
            worktrees.clone(),
            holder_token.clone(),
        );
        let spec = job("sleep 60", 3);
        let name = format!("veltrix-test-cache-h-{tag}");
        tokio::spawn(async move {
            let _ = run(
                &docker,
                &spec,
                &host,
                &worktrees,
                &name,
                &holder_token,
                &|_, _| {},
            )
            .await;
        })
    };
    let held = volume(&project, Manager::Composer);
    let mut running = false;
    for _ in 0..100 {
        let users = docker
            .list_containers(Some(ListContainersOptions {
                filters: Some(HashMap::from([("volume".to_owned(), vec![held.clone()])])),
                ..Default::default()
            }))
            .await
            .unwrap();
        if !users.is_empty() {
            running = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(running, "the holder started");
    let e = clear(&docker, install, &project).await.unwrap_err();
    assert_eq!(e.data["code"], "CACHE_IN_USE");
    assert_eq!(
        project_volumes(&docker, install, &project)
            .await
            .unwrap()
            .len(),
        2,
        "nothing removed"
    );
    holder_token.cancel(crate::cancel::CancelReason::User);
    let _ = holder.await;

    let cleared = clear(&docker, install, &project).await.unwrap();
    assert_eq!(cleared.volumes.len(), 2, "{cleared:?}");
    assert!(
        project_volumes(&docker, install, &project)
            .await
            .unwrap()
            .is_empty()
    );
}

/// The native-Linux ownership helper, run directly on any Linux-container runtime: the volume's
/// top folder becomes the given UID:GID, and the helper container is gone afterwards.
#[tokio::test(flavor = "multi_thread")]
async fn the_ownership_helper_hands_a_volume_over() {
    let detected = crate::test_support::test_runtime().await;
    let Some((i, docker)) = detected.selected.clone() else {
        eprintln!("no container runtime: skipped");
        return;
    };
    let Some(info) = detected.reports[i].info.clone() else {
        return;
    };
    if info.os != "linux" {
        eprintln!("{} runs {} containers: skipped", info.product, info.os);
        return;
    }
    let platform = crate::runtime::image::platform(&info.os, &info.arch);
    let install = "test-install-chown";
    let name = format!(
        "veltrix-cache-{}-composer",
        uuid_string(&crate::ipc::secret::uuid_v7_bytes().unwrap())
    );
    docker
        .create_volume(VolumeCreateRequest {
            name: Some(name.clone()),
            labels: Some(HashMap::from([(
                LABEL_INSTALL.to_owned(),
                install.to_owned(),
            )])),
            ..Default::default()
        })
        .await
        .unwrap();
    let token = CancelToken::new();
    chown(&docker, install, &name, (4321, 4322), &platform, &token)
        .await
        .unwrap();
    assert!(
        docker
            .inspect_container(&format!("{name}-chown"), None)
            .await
            .is_err(),
        "the helper is removed"
    );
    // Read the owner back with a plain container (as the image's user, root).
    let host = Host {
        native_linux: false,
        ..Host::of(&docker, &info.product).await.unwrap()
    };
    let dir = TempDir::new("cache-chown");
    std::fs::create_dir_all(dir.path().join("worktrees")).unwrap();
    let spec = Spec {
        image: crate::runtime::check::PROBE_IMAGE.into(),
        cmd: vec!["stat".into(), "-c".into(), "%u:%g".into(), "/c".into()],
        env: vec![],
        workdir: None,
        mounts: vec![Mount {
            source: Source::Volume(name.clone()),
            target: "/c".into(),
            read_only: true,
        }],
        network: Network::None,
        extra_caps: vec![],
        memory: None,
        nano_cpus: None,
        labels: Labels {
            install: install.into(),
            job: [9; 16],
            run: None,
            project: None,
        },
        dns: None,
    };
    let lines = Mutex::new(Vec::<String>::new());
    let exit = run(
        &docker,
        &spec,
        &host,
        &dir.path().join("worktrees"),
        &format!("{name}-stat"),
        &token,
        &|_, l| lines.lock().unwrap().push(l.to_owned()),
    )
    .await
    .unwrap();
    let text = lines.into_inner().unwrap().join("\n");
    assert_eq!(exit, Exit::Code(0), "{text}");
    assert_eq!(text.trim(), "4321:4322");
    let _ = docker
        .remove_volume(
            &name,
            None::<bollard::query_parameters::RemoveVolumeOptions>,
        )
        .await;
}
