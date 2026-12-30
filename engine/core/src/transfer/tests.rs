use super::*;
use crate::remote::{argv, find};
use crate::ssh::testing::{Cleanup, docker};
use crate::test_support::TempDir;

#[test]
fn free_space_is_read_from_df() {
    let out = "Filesystem     1024-blocks      Used Available Capacity Mounted on\n\
               /dev/sda1        20511312   7342816  12103916      38% /\n";
    assert_eq!(df_available(out), Some(12_103_916 * 1024));
    assert_eq!(df_available("Filesystem\n"), None);
    assert_eq!(df_available(""), None);
}

#[test]
fn the_disk_check_wants_room_to_load_and_to_spool() {
    const MB: u64 = 1 << 20;
    const GB: u64 = 1 << 30;
    // 400 MB image: 2.5 × 400 MB + 1 GB = 2024 MB.
    assert_eq!(
        disk_shortfall(2024 * MB, 400 * MB, 200 * MB, 150 * MB),
        None
    );
    let why = disk_shortfall(2023 * MB, 400 * MB, 200 * MB, 150 * MB).unwrap();
    assert!(
        why.contains("2023 MB free") && why.contains("2024 MB"),
        "{why}"
    );
    let why = disk_shortfall(10 * GB, 400 * MB, 100 * MB, 150 * MB).unwrap();
    assert!(
        why.contains("transfer folder has 100 MB") && why.contains("150 MB"),
        "{why}"
    );
}

#[test]
fn a_target_survives_the_job_input() {
    let t = Target {
        release: [1; 16],
        server: [2; 16],
        environment: "staging".into(),
        app_root: "/srv/veltrix/shop/staging".into(),
    };
    assert_eq!(Target::from_input(&t.input()), Some(t));
    assert_eq!(Target::from_input(&Map::new()), None);
}

#[test]
fn transfer_actions_stay_under_the_app_root() {
    let roots = vec!["/srv/veltrix/shop/staging".to_owned()];
    let p = |pairs: &[(&str, &str)]| param(pairs);
    let part = "/srv/veltrix/shop/staging/transfer/ab.tar.zst.part";
    assert_eq!(
        argv(
            find("transfer.append").unwrap(),
            &p(&[("path", part)]),
            &roots
        )
        .unwrap()[4],
        part
    );
    for bad in [
        "/srv/veltrix/other/staging/transfer/x",
        "/srv/veltrix/shop/staging/../../x",
        "/etc/passwd",
    ] {
        assert!(
            argv(
                find("transfer.append").unwrap(),
                &p(&[("path", bad)]),
                &roots
            )
            .is_err(),
            "{bad}"
        );
    }
    let d = format!("sha256:{}", "a".repeat(64));
    let tag = argv(
        find("docker.tag_release").unwrap(),
        &p(&[
            ("digest", &d),
            ("slug", "shop"),
            ("rid", "20261230-101500-aaaaaaaa"),
        ]),
        &roots,
    )
    .unwrap();
    assert_eq!(&tag[4..], [d.as_str(), "shop", "20261230-101500-aaaaaaaa"]);
    for bad in [
        "sha256:abc",
        "latest",
        &format!("sha256:{}", "A".repeat(64)),
    ] {
        assert!(
            argv(
                find("docker.image_id").unwrap(),
                &p(&[("digest", bad)]),
                &roots
            )
            .is_err(),
            "{bad}"
        );
    }
    // Change actions need the transfer's authority.
    let ctx = Context::new(roots.clone());
    assert!(remote::prepare(&ctx, "transfer.append", &p(&[("path", part)]), false, true).is_err());
    let mut ctx = Context::new(roots);
    ctx.authority = Some(Authority::Transfer([3; 16]));
    assert!(remote::prepare(&ctx, "transfer.append", &p(&[("path", part)]), false, true).is_ok());
}

#[tokio::test]
async fn a_gzip_copy_is_made_once_from_the_zstd_tarball() {
    let t = TempDir::new("transfer-gzip");
    let db = Database::open(t.path()).unwrap();
    let store = crate::artefacts::Store::open(t.path()).unwrap();
    let content: Vec<u8> = (0..300_000u32).flat_map(|n| n.to_le_bytes()).collect();
    let zst = zstd::encode_all(content.as_slice(), 3).unwrap();
    let (digest, size, path) = store.put(&zst).unwrap();
    let zstd_file = crate::artefacts::Artifact {
        id: [0; 16],
        digest,
        size,
        path,
    };
    let gz = gzip_copy(&db, t.path(), &zstd_file).await.unwrap();
    let mut back = Vec::new();
    std::io::Read::read_to_end(
        &mut flate2::read::GzDecoder::new(std::fs::File::open(&gz.path).unwrap()),
        &mut back,
    )
    .unwrap();
    assert_eq!(back, content);
    assert_eq!(gz.size, std::fs::metadata(&gz.path).unwrap().len());
    // Again: the same file, not a new one.
    let again = gzip_copy(&db, t.path(), &zstd_file).await.unwrap();
    assert_eq!(again.digest, gz.digest);
}

/// E28-02 on a real server: Ubuntu with systemd, sshd and Docker (the distribution's
/// packages, to keep it quick) in a privileged container, the deploy user in the docker group.
/// Runs when `VELTRIX_TEST_DOCKER_HOST` names `ubuntu` (CI's Linux engine job). A small image
/// with 8 MB of random data is sent with the connection cut halfway, so it resumes from the
/// server's spool size; sent again it's skipped; a damaged spool file is refused by its
/// checksum and removed; and without zstd on the server a gzip copy is sent.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_transfer_resumes_skips_and_checks() {
    let wanted = std::env::var("VELTRIX_TEST_DOCKER_HOST").unwrap_or_default();
    if !wanted.split(',').any(|w| w.trim() == "ubuntu") {
        eprintln!("skipped: set VELTRIX_TEST_DOCKER_HOST=ubuntu to run it");
        return;
    }
    let pid = std::process::id();
    // The release: a local image with incompressible content.
    let app = format!("veltrix-test-transfer-app:{pid}");
    docker(
        &["build", "-q", "-t", &app, "-"],
        Some("FROM busybox:1.37\nRUN head -c 8000000 /dev/urandom > /blob\n"),
    )
    .expect("the app image builds");
    let digest = docker(&["image", "inspect", "--format", "{{.Id}}", &app], None).unwrap();
    let arch = docker(&["info", "--format", "{{.Architecture}}"], None).unwrap();
    let (platform, server_arch) = if arch == "x86_64" {
        ("linux/amd64", "x86_64")
    } else {
        ("linux/arm64", "arm64")
    };

    // The server.
    let dockerfile = "FROM ubuntu:24.04\nRUN apt-get update && apt-get install -y --no-install-recommends \
        systemd systemd-sysv openssh-server docker.io zstd && rm -rf /var/lib/apt/lists/* \
        && systemctl enable ssh docker && useradd -m -s /bin/sh -G docker veltrix \
        && install -d -o veltrix -g veltrix -m 750 /srv/veltrix\nSTOPSIGNAL SIGRTMIN+3\n";
    let tag = format!("veltrix-test-transfer-server:{pid}");
    docker(&["build", "-q", "-t", &tag, "-"], Some(dockerfile)).expect("the server image builds");
    let container = docker(
        &[
            "run",
            "-d",
            "--privileged",
            "--tmpfs",
            "/run",
            "--tmpfs",
            "/run/lock",
            "-v",
            "/var/lib/docker",
            "-p",
            "127.0.0.1::22",
            &tag,
            "/sbin/init",
        ],
        None,
    )
    .expect("the server starts");
    let _cleanup = Cleanup {
        container: container.clone(),
        image: tag,
    };
    struct RemoveImage(String);
    impl Drop for RemoveImage {
        fn drop(&mut self) {
            let _ = docker(&["image", "rm", "-f", &self.0], None);
        }
    }
    let _app = RemoveImage(app.clone());
    let key = crate::ssh::testing::key();
    let public = key.public_key().to_openssh().unwrap();
    docker(
        &[
            "exec", &container, "sh", "-c",
            "install -d -o veltrix -g veltrix -m 700 /home/veltrix/.ssh && printf '%s\\n' \"$1\" > /home/veltrix/.ssh/authorized_keys && chown veltrix:veltrix /home/veltrix/.ssh/authorized_keys",
            "sh", &public,
        ],
        None,
    )
    .unwrap();
    let port: u16 = docker(&["port", &container, "22/tcp"], None)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .rsplit(':')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let mut up = false;
    for _ in 0..150 {
        if crate::ssh::probe("127.0.0.1", port).await.is_ok()
            && docker(
                &["exec", &container, "docker", "info", "-f", "{{.ID}}"],
                None,
            )
            .is_some()
        {
            up = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(up, "sshd and Docker answer");

    // VELTRIX's records.
    let t = TempDir::new("transfer-real");
    let db = Arc::new(Database::open(t.path()).unwrap());
    let keys = crate::vault::FileKeyStore::new(t.path().join("test-vault.key"));
    let vault =
        crate::vault::VaultState::Ready(crate::vault::Vault::open(t.path(), &keys).unwrap());
    let crate::vault::VaultState::Ready(v) = &vault else {
        unreachable!()
    };
    let (d, p0, pl, sa) = (digest.clone(), port, platform, server_arch);
    db.write(move |tx| {
        tx.execute("INSERT INTO workspaces (id, name, created_at) VALUES (?1, 'w', 't')", [[7u8; 16].as_slice()])?;
        tx.execute("INSERT INTO repositories (id, path, created_at) VALUES (?1, '/r', 't')", [[8u8; 16].as_slice()])?;
        tx.execute(
            "INSERT INTO projects (id, workspace_id, repository_id, name, slug, created_at) VALUES (?1, ?2, ?3, 'Shop', 'shop', 't')",
            rusqlite::params![[9u8; 16].as_slice(), [7u8; 16].as_slice(), [8u8; 16].as_slice()],
        )?;
        tx.execute(
            "INSERT INTO jobs (id, kind, state, input_hash, input, correlation_id, created_at) VALUES (?1, 'pipeline.run', 'succeeded', 'h', '{}', ?1, 't')",
            [[20u8; 16].as_slice()],
        )?;
        tx.execute(
            "INSERT INTO pipeline_runs (id, project_id, number, trigger_type, ref_name, commit_sha, config_hash, pipeline_name, state, created_at)
             VALUES (?1, ?2, 1, 'manual', 'main', ?3, 'cfg1', 'CI', 'succeeded', 't')",
            rusqlite::params![[20u8; 16].as_slice(), [9u8; 16].as_slice(), "a".repeat(40)],
        )?;
        tx.execute(
            "INSERT INTO releases (id, project_id, rid, run_id, commit_sha, config_hash, dependencies_hash, catalogue_version,
               digest, digest_kind, platform, resolved_images, smoke_test, author, created_at)
             VALUES (?1, ?2, '20261230-101500-aaaaaaaa', ?3, ?4, 'cfg1', 'dep1', '2026.12.1', ?5, 'image_id', ?6, '[]', 'passed', 'Ada', 't')",
            rusqlite::params![[30u8; 16].as_slice(), [9u8; 16].as_slice(), [20u8; 16].as_slice(), "a".repeat(40), d, pl],
        )?;
        tx.execute(
            "INSERT INTO servers (id, label, host, port, admin_user, arch, created_at) VALUES (?1, 'web-1', '127.0.0.1', ?2, 'veltrix', ?3, 't')",
            rusqlite::params![[1u8; 16].as_slice(), p0, sa],
        )?;
        for n in 40u8..=45 {
            tx.execute(
                "INSERT INTO jobs (id, kind, state, input_hash, input, correlation_id, created_at) VALUES (?1, 'release.transfer', 'running', 'h', '{}', ?1, 't')",
                [[n; 16].as_slice()],
            )?;
        }
        Ok(())
    })
    .await
    .unwrap();
    let server = crate::hostkeys::server(&db, [1; 16]).await.unwrap();
    crate::serverkeys::store_for(
        &db,
        v,
        &server,
        &key,
        "server.deploy_key.generate",
        false,
        [9; 16],
        crate::serverkeys::Role::Deploy,
    )
    .await
    .unwrap();
    let probe = crate::ssh::probe("127.0.0.1", port).await.unwrap();
    crate::hostkeys::pin(
        &db,
        [1; 16],
        &probe,
        [9; 16],
        crate::hostkeys::How::Confirmed,
    )
    .await
    .unwrap();
    let target = Target {
        release: [30; 16],
        server: [1; 16],
        environment: "staging".into(),
        app_root: "/srv/veltrix/shop/staging".into(),
    };
    check(&db, &target).await.unwrap();
    let runtime = crate::runtime::RuntimeState::new();
    runtime.set(crate::runtime::detect(&crate::runtime::Search::system(), None).await);
    let token = crate::cancel::CancelToken::new();
    let log = |_: Stream, line: &str| eprintln!("  {line}");
    let quick = Options {
        backoff: vec![Duration::from_millis(50); 5],
        stall_limit: 3,
        cut_after: None,
    };
    let data = t.path().to_path_buf();
    let send_with = |opts: Options, job: u8| {
        let (db, vault, runtime, token, target, data) =
            (&db, &vault, &runtime, &token, &target, &data);
        async move {
            send(
                db,
                vault,
                runtime,
                data,
                target,
                [job; 16],
                &opts,
                &log,
                &|_| {},
                token,
            )
            .await
        }
    };
    let on_server = |args: &[&str]| {
        let mut a = vec!["exec", container.as_str()];
        a.extend_from_slice(args);
        docker(&a, None)
    };

    // 1. Cut halfway: it resumes from the server's size.
    let r = send_with(
        Options {
            cut_after: Some(3_000_000),
            ..quick.clone()
        },
        40,
    )
    .await
    .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(r["skipped"], false, "{r}");
    assert!(r["resumed"].as_u64().unwrap() >= 1, "{r}");
    assert_eq!(r["compression"], "zstd", "{r}");
    assert_eq!(r["bytes_sent"], r["size"], "{r}");
    // The server's ID is the release's digest, or one the tarball names.
    let server_id = r["server_image_id"].as_str().unwrap().to_owned();
    assert!(
        server_id == digest || tarball_ids_of(&db, t.path()).await.contains(&server_id),
        "{r}"
    );
    assert_eq!(
        on_server(&[
            "docker",
            "image",
            "inspect",
            "--format",
            "{{.Id}}",
            "veltrix.local/shop:20261230-101500-aaaaaaaa"
        ])
        .as_deref(),
        Some(server_id.as_str()),
        "loaded and tagged"
    );
    assert_eq!(
        on_server(&[
            "sh",
            "-c",
            "ls -A /srv/veltrix/shop/staging/transfer | wc -l"
        ])
        .as_deref(),
        Some("0"),
        "the spool file is removed"
    );
    assert_eq!(
        on_server(&["stat", "-c", "%U %a", "/srv/veltrix/shop/staging/transfer"]).as_deref(),
        Some("veltrix 700")
    );

    // 2. Again: the server has it, so only the tag.
    let r = send_with(quick.clone(), 41).await.unwrap();
    assert_eq!(r["skipped"], true, "{r}");

    // 3. A damaged spool file of the right size is refused by its checksum and removed.
    on_server(&[
        "docker",
        "image",
        "rm",
        "-f",
        "veltrix.local/shop:20261230-101500-aaaaaaaa",
        &server_id,
    ])
    .unwrap();
    let stored: String = db
        .read(|c| {
            c.query_row(
                "SELECT a.digest FROM artifacts a JOIN release_artifacts ra ON ra.artifact_id = a.id WHERE ra.role = 'image'",
                [],
                |r| r.get(0),
            )
        })
        .await
        .unwrap();
    let hexd = stored.trim_start_matches("sha256:");
    let tarball_size = std::fs::metadata(
        crate::artefacts::Store::open(t.path())
            .unwrap()
            .path(&stored)
            .unwrap(),
    )
    .unwrap()
    .len();
    let part = format!("/srv/veltrix/shop/staging/transfer/{hexd}.tar.zst.part");
    on_server(&[
        "su",
        "veltrix",
        "-c",
        &format!("head -c {tarball_size} /dev/zero > {part}"),
    ])
    .unwrap();
    let e = send_with(quick.clone(), 42).await.unwrap_err();
    assert_eq!(e.data["code"], "TRANSFER_CHECKSUM_MISMATCH", "{e:?}");
    assert_eq!(
        on_server(&["test", "-e", &part]),
        None,
        "the damaged file is removed"
    );
    // Then it goes through.
    let r = send_with(quick.clone(), 43).await.unwrap();
    assert_eq!(r["skipped"], false, "{r}");

    // 4. Without zstd on the server, a gzip copy goes instead.
    on_server(&[
        "docker",
        "image",
        "rm",
        "-f",
        "veltrix.local/shop:20261230-101500-aaaaaaaa",
        &server_id,
    ])
    .unwrap();
    on_server(&["sh", "-c", "mv /usr/bin/zstd /usr/bin/zstd.off"]).unwrap();
    let r = send_with(quick.clone(), 44).await.unwrap();
    assert_eq!(r["compression"], "gzip", "{r}");
    assert_eq!(r["server_image_id"], server_id.as_str(), "{r}");

    // Audited, every time.
    let n: i64 = db
        .read(|c| {
            c.query_row(
                "SELECT COUNT(*) FROM audit_logs WHERE action = 'release.transfer'",
                [],
                |r| r.get(0),
            )
        })
        .await
        .unwrap();
    assert_eq!(n, 4);
}

async fn tarball_ids_of(db: &Database, data: &std::path::Path) -> Vec<String> {
    let stored: String = db
        .read(|c| {
            c.query_row(
                "SELECT a.digest FROM artifacts a JOIN release_artifacts ra ON ra.artifact_id = a.id WHERE ra.role = 'image'",
                [],
                |r| r.get(0),
            )
        })
        .await
        .unwrap();
    let path = crate::artefacts::Store::open(data)
        .unwrap()
        .path(&stored)
        .unwrap();
    tarball_ids(&path).await.unwrap()
}
