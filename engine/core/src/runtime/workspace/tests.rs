use std::sync::Mutex;

use super::*;
use crate::runtime::check::{PROBE_IMAGE, probe_image};
use crate::runtime::container::{Exit, Network, Spec, run};
use crate::runtime::image::{ensure, platform};
use crate::test_support::TempDir;

fn labels(run: [u8; 16]) -> Labels {
    Labels {
        install: "test-install".into(),
        job: run,
        run: Some(run),
        project: None,
    }
}

#[test]
fn dependency_dirs_stay_inside_the_worktree() {
    for ok in ["vendor", "node_modules", ".next/cache", "vendor/"] {
        assert!(is_relative_dir(ok), "{ok}");
    }
    for bad in [
        "",
        "/vendor",
        "../x",
        "a/../../b",
        ".git",
        "a/.git",
        "./vendor",
    ] {
        assert!(!is_relative_dir(bad), "{bad}");
    }
}

/// A tree with what the tar must keep and leave out.
fn tree(dir: &TempDir) -> PathBuf {
    let w = dir.path().join("worktrees").join("run");
    std::fs::create_dir_all(w.join("src/deep")).unwrap();
    std::fs::create_dir_all(w.join(".git/objects")).unwrap();
    std::fs::write(w.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(w.join("src/app.php"), "<?php echo 1;\n").unwrap();
    let long = "d".repeat(60);
    std::fs::create_dir_all(w.join(&long).join(&long)).unwrap();
    std::fs::write(w.join(&long).join(&long).join("long-name.txt"), "long\n").unwrap();
    std::fs::write(w.join("run.sh"), "#!/bin/sh\necho ran\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(w.join("run.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink("src/app.php", w.join("link.php")).unwrap();
    }
    #[cfg(target_os = "macos")]
    {
        // An extended attribute, which macOS's own tar would turn into `._app.php`.
        let ok = std::process::Command::new("xattr")
            .args(["-w", "com.apple.provenance", "x"])
            .arg(w.join("src/app.php"))
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "xattr -w");
    }
    w
}

#[test]
fn the_tar_leaves_out_git_and_metadata_files() {
    let dir = TempDir::new("ws-tar");
    let w = tree(&dir);
    let mut buf = Vec::new();
    let n = write_tar(&w, (1000, 1001), &mut buf).unwrap();
    assert!(n >= 7, "{n}");
    let mut archive = tar::Archive::new(&buf[..]);
    let mut names = Vec::new();
    for e in archive.entries().unwrap() {
        let mut e = e.unwrap();
        let path = e.path().unwrap().to_string_lossy().into_owned();
        assert_eq!(
            (e.header().uid().unwrap(), e.header().gid().unwrap()),
            (1000, 1001),
            "{path}"
        );
        assert!(
            e.pax_extensions().unwrap().is_none(),
            "no PAX (xattr) records: {path}"
        );
        if path == "run.sh" && cfg!(unix) {
            assert_eq!(e.header().mode().unwrap() & 0o777, 0o755);
        }
        if path == "link.php" {
            assert_eq!(
                e.link_name().unwrap().unwrap().to_string_lossy(),
                "src/app.php"
            );
        }
        if path.ends_with("long-name.txt") {
            let mut s = String::new();
            std::io::Read::read_to_string(&mut e, &mut s).unwrap();
            assert_eq!(s, "long\n");
        }
        names.push(path);
    }
    assert!(names.iter().all(|n| !n.starts_with(".git")), "{names:?}");
    assert!(
        names
            .iter()
            .all(|n| !n.split('/').any(|c| c.starts_with("._"))),
        "{names:?}"
    );
    assert!(
        names
            .iter()
            .any(|n| n.len() > 100 && n.ends_with("long-name.txt"))
    );
    assert!(names.contains(&"src/app.php".to_owned()));
}

async fn real() -> Option<(Docker, Host, String)> {
    let d = crate::test_support::test_runtime().await;
    let (i, docker) = d.selected.clone()?;
    let info = d.reports[i].info.clone()?;
    if info.os != "linux" {
        eprintln!("{} runs {} containers: skipped", info.product, info.os);
        return None;
    }
    let host = Host::of(&docker, &info.product).await.ok()?;
    let platform = platform(&info.os, &info.arch);
    ensure(
        &docker,
        &probe_image(),
        &platform,
        &CancelToken::new(),
        &|_| {},
    )
    .await
    .ok()?;
    Some((docker, host, platform))
}

/// Runs `script` in a container with the workspace mounted; its standard output.
async fn inside(
    docker: &Docker,
    host: &Host,
    worktrees: &Path,
    p: &Prepared,
    l: &Labels,
    script: &str,
) -> String {
    let spec = Spec {
        image: PROBE_IMAGE.into(),
        cmd: vec!["sh".into(), "-c".into(), script.into()],
        env: vec![],
        workdir: Some(WORKSPACE.into()),
        mounts: p.mounts.clone(),
        network: Network::None,
        extra_caps: vec![],
        memory: None,
        nano_cpus: None,
        dns: None,
        labels: l.clone(),
    };
    let lines = Mutex::new(Vec::<String>::new());
    let out = |err: bool, line: &str| {
        if !err {
            lines.lock().unwrap().push(line.to_owned());
        }
    };
    let name = format!(
        "veltrix-test-ws-{}",
        uuid_string(&crate::ipc::secret::uuid_v7_bytes().unwrap())
    );
    let exit = run(
        docker,
        &spec,
        host,
        worktrees,
        &name,
        &CancelToken::new(),
        &out,
    )
    .await
    .unwrap();
    assert_eq!(exit, Exit::Code(0), "{:?}", lines.lock().unwrap());
    lines.into_inner().unwrap().join("\n")
}

async fn exists(docker: &Docker, volume: &str) -> bool {
    docker.inspect_volume(volume).await.is_ok()
}

/// The VM layout (forced, so CI's native Linux runs it too): dependency directories on run
/// volumes, a committed one left on the bind, everything removed by `release`.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_bind_layout_puts_dependencies_on_volumes() {
    let Some((docker, mut host, _)) = real().await else {
        eprintln!("no Linux container runtime: skipped");
        return;
    };
    let dir = TempDir::new("ws-bind");
    let worktrees = dir.path().join("worktrees");
    let w = tree(&dir);
    std::fs::create_dir_all(w.join("vendor/acme")).unwrap();
    std::fs::write(w.join("vendor/acme/lib.php"), "committed\n").unwrap();
    let run_id = crate::ipc::secret::uuid_v7_bytes().unwrap();
    let l = labels(run_id);
    let dirs = ["vendor", "node_modules"];
    let lines = Mutex::new(Vec::<String>::new());
    let log = |s: &str| lines.lock().unwrap().push(s.to_owned());
    let request = Request {
        run: run_id,
        worktree: &w,
        dependency_dirs: &dirs,
        layout: Layout::Bind,
        image: PROBE_IMAGE,
        owner: None,
        labels: &l,
    };

    host.native_linux = true;
    let p = prepare(&docker, &host, &request, &CancelToken::new(), &log)
        .await
        .unwrap();
    assert_eq!(p.mounts.len(), 1, "native Linux: one bind mount");
    assert!(p.volumes.is_empty());

    host.native_linux = false;
    host.podman_machine = false;
    let p = prepare(&docker, &host, &request, &CancelToken::new(), &log)
        .await
        .unwrap();
    assert_eq!(p.volumes.len(), 1, "{:?}", lines.lock().unwrap());
    assert_eq!(p.mounts[1].target, "/workspace/node_modules");
    assert!(
        lines
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.starts_with("vendor has committed files"))
    );
    let out = inside(
        &docker,
        &host,
        &worktrees,
        &p,
        &l,
        "cat vendor/acme/lib.php; echo installed > node_modules/x; cat node_modules/x; cat src/app.php",
    )
    .await;
    assert!(
        out.contains("committed") && out.contains("installed") && out.contains("echo 1"),
        "{out}"
    );
    assert!(
        !w.join("node_modules/x").exists(),
        "the install went to the volume, not the worktree"
    );
    let info = docker.inspect_volume(&p.volumes[0]).await.unwrap();
    assert_eq!(
        info.labels.get("dev.veltrix.run").map(String::as_str),
        Some(uuid_string(&run_id).as_str())
    );
    release(&docker, &p).await;
    assert!(!exists(&docker, &p.volumes[0]).await);

    // Podman machine: the default layout is the copy to a volume, with a log line saying why.
    host.podman_machine = true;
    let p = prepare(&docker, &host, &request, &CancelToken::new(), &log)
        .await
        .unwrap();
    assert_eq!(p.volumes.len(), 1, "{:?}", lines.lock().unwrap());
    assert!(p.volumes[0].ends_with("-workspace"), "{:?}", p.volumes);
    assert_eq!(p.mounts.len(), 1);
    assert_eq!(p.mounts[0].target, "/workspace");
    assert!(matches!(p.mounts[0].source, Source::Volume(_)));
    assert!(
        lines
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.starts_with("Podman machine: the worktree is copied"))
    );
    release(&docker, &p).await;
    assert!(!exists(&docker, &p.volumes[0]).await);
    host.podman_machine = false;

    let bad = ["../etc"];
    let e = prepare(
        &docker,
        &host,
        &Request {
            dependency_dirs: &bad,
            ..request
        },
        &CancelToken::new(),
        &log,
    )
    .await
    .unwrap_err();
    assert_eq!(e.data["code"], "RUNTIME_PROFILE_REFUSED");
}

/// Copy to a volume: the files arrive with their owner, mode and symlinks, without `.git`
/// or `._*` files, and the copy container is gone.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_copy_to_volume_has_the_worktree_without_git() {
    let Some((docker, mut host, _)) = real().await else {
        eprintln!("no Linux container runtime: skipped");
        return;
    };
    host.native_linux = false;
    let dir = TempDir::new("ws-copy");
    let worktrees = dir.path().join("worktrees");
    let w = tree(&dir);
    let run_id = crate::ipc::secret::uuid_v7_bytes().unwrap();
    let l = labels(run_id);
    let request = Request {
        run: run_id,
        worktree: &w,
        dependency_dirs: &["vendor"],
        layout: Layout::CopyToVolume,
        image: PROBE_IMAGE,
        owner: Some((1234, 5678)),
        labels: &l,
    };
    let p = prepare(&docker, &host, &request, &CancelToken::new(), &|_| {})
        .await
        .unwrap();
    assert_eq!(p.mounts.len(), 1);
    assert!(matches!(&p.mounts[0].source, Source::Volume(v) if v.ends_with("-workspace")));
    let out = inside(
        &docker,
        &host,
        &worktrees,
        &p,
        &l,
        "cat src/app.php; stat -c '%u:%g %a' src/app.php run.sh; readlink link.php; \
         ls -a; find . -name '._*' | wc -l",
    )
    .await;
    eprintln!("{out}");
    assert!(out.contains("echo 1"), "{out}");
    assert!(out.contains("1234:5678"), "owner: {out}");
    if cfg!(unix) {
        assert!(out.contains("1234:5678 755"), "mode: {out}");
        assert!(out.contains("src/app.php\n"), "symlink: {out}");
    }
    assert!(!out.lines().any(|l| l == ".git"), "{out}");
    assert!(
        out.lines().last() == Some("0"),
        "no AppleDouble files: {out}"
    );
    let copy = docker
        .inspect_container(
            &format!("{}-copy", p.volumes[0]),
            None::<bollard::query_parameters::InspectContainerOptions>,
        )
        .await;
    assert!(copy.is_err(), "the copy container was removed");
    release(&docker, &p).await;
    assert!(!exists(&docker, &p.volumes[0]).await);
}
