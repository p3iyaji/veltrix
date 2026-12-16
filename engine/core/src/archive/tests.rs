use std::io::Read;

use serde_json::Value;

use super::*;
use crate::test_support::TempDir;

fn write(dir: &Path, rel: &str, contents: &[u8]) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

#[cfg(unix)]
fn chmod(dir: &Path, rel: &str, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir.join(rel), std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(unix)]
fn symlink(dir: &Path, rel: &str, target: &str) {
    std::os::unix::fs::symlink(target, dir.join(rel)).unwrap();
}

/// A small site: nested folders, an empty folder, an executable and a link.
fn site(dir: &Path, reversed: bool) {
    let mut files = vec![
        ("index.html", b"<h1>hi</h1>".as_slice()),
        ("assets/app.js", b"console.log(1)".as_slice()),
        ("assets/css/site.css", b"body{}".as_slice()),
        ("bin/run.sh", b"#!/bin/sh\necho run\n".as_slice()),
    ];
    if reversed {
        files.reverse();
    }
    for (rel, contents) in files {
        write(dir, rel, contents);
    }
    std::fs::create_dir_all(dir.join("empty")).unwrap();
    #[cfg(unix)]
    {
        chmod(dir, "bin/run.sh", if reversed { 0o700 } else { 0o755 });
        chmod(dir, "index.html", if reversed { 0o600 } else { 0o664 });
        symlink(dir, "latest.js", "assets/app.js");
    }
}

/// (path, type, mode, mtime, uid, gid, link target).
type Listed = (String, tar::EntryType, u32, u64, u64, u64, Option<String>);

/// The archive's entries, in order.
fn entries(path: &Path) -> Vec<Listed> {
    let gz = flate2::read::GzDecoder::new(File::open(path).unwrap());
    let mut ar = tar::Archive::new(gz);
    ar.entries()
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            let h = e.header();
            (
                String::from_utf8(e.path_bytes().into_owned()).unwrap(),
                h.entry_type(),
                h.mode().unwrap(),
                h.mtime().unwrap(),
                h.uid().unwrap(),
                h.gid().unwrap(),
                e.link_name_bytes()
                    .map(|b| String::from_utf8(b.into_owned()).unwrap()),
            )
        })
        .collect()
}

fn read_entry(path: &Path, name: &str) -> Vec<u8> {
    let gz = flate2::read::GzDecoder::new(File::open(path).unwrap());
    let mut ar = tar::Archive::new(gz);
    for e in ar.entries().unwrap() {
        let mut e = e.unwrap();
        if e.path_bytes().as_ref() == name.as_bytes() {
            let mut out = Vec::new();
            e.read_to_end(&mut out).unwrap();
            return out;
        }
    }
    panic!("{name} isn't in the archive");
}

/// The same files give the same archive, whatever their times, permissions (beyond the
/// executable bit) and the order they were written in.
#[cfg(unix)]
#[test]
fn the_same_files_always_give_the_same_archive() {
    let t = TempDir::new("archive-same");
    let store = Store::open(&t.path().join("data")).unwrap();
    let (a, b) = (t.path().join("a"), t.path().join("b"));
    site(&a, false);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    site(&b, true);
    let token = CancelToken::new();
    let one = from_dir(&store, &a, &token).unwrap();
    let two = from_dir(&store, &b, &token).unwrap();
    assert_eq!(one.digest, two.digest);
    assert_eq!(one.path, two.path, "stored once");
    assert_eq!(one.manifest, two.manifest);
    assert_eq!((one.files, one.bytes), (4, 11 + 14 + 6 + 19));

    // A changed byte changes the digest.
    write(&b, "index.html", b"<h1>ho</h1>");
    assert_ne!(from_dir(&store, &b, &token).unwrap().digest, one.digest);
}

/// Sorted entries after the manifest, normalised headers and a gzip header without a time.
#[cfg(unix)]
#[test]
fn entries_are_sorted_and_normalised() {
    let t = TempDir::new("archive-shape");
    let store = Store::open(&t.path().join("data")).unwrap();
    let out = t.path().join("out");
    site(&out, false);
    let built = from_dir(&store, &out, &CancelToken::new()).unwrap();

    let raw = std::fs::read(&built.path).unwrap();
    assert_eq!(&raw[..3], &[0x1f, 0x8b, 8], "gzip, deflate");
    assert_eq!(&raw[4..8], &[0, 0, 0, 0], "no gzip time");
    assert_eq!(raw[9], 255, "unknown OS");
    assert_eq!(raw[3] & 0x08, 0, "no file name");
    assert_eq!(
        built.digest,
        format!("sha256:{}", hex(&Sha256::digest(&raw)))
    );

    let got = entries(&built.path);
    let names: Vec<&str> = got.iter().map(|e| e.0.as_str()).collect();
    assert_eq!(
        names,
        [
            MANIFEST,
            "assets/",
            "assets/app.js",
            "assets/css/",
            "assets/css/site.css",
            "bin/",
            "bin/run.sh",
            "empty/",
            "index.html",
            "latest.js",
        ]
    );
    for (name, kind, mode, mtime, uid, gid, link) in &got {
        assert_eq!((*mtime, *uid, *gid), (0, 0, 0), "{name}");
        let want = match name.as_str() {
            "bin/run.sh" => 0o755,
            "latest.js" => 0o777,
            n if n.ends_with('/') => 0o755,
            _ => 0o644,
        };
        assert_eq!(*mode, want, "{name}");
        if name == "latest.js" {
            assert_eq!(*kind, tar::EntryType::Symlink);
            assert_eq!(link.as_deref(), Some("assets/app.js"));
        }
    }

    // The manifest lists every other entry with its hash.
    let manifest: Value = serde_json::from_slice(&read_entry(&built.path, MANIFEST)).unwrap();
    assert_eq!(manifest["version"], 1);
    assert_eq!(manifest["kind"], "static");
    assert!(manifest.get("source_image").is_none());
    let listed = manifest["entries"].as_array().unwrap();
    assert_eq!(listed.len(), names.len() - 1);
    let js = listed
        .iter()
        .find(|e| e["path"] == "assets/app.js")
        .unwrap();
    assert_eq!(js["type"], "file");
    assert_eq!(js["size"], 14);
    assert_eq!(js["mode"], "0644");
    assert_eq!(js["sha256"], hex(&Sha256::digest(b"console.log(1)")));
    let link = listed.iter().find(|e| e["path"] == "latest.js").unwrap();
    assert_eq!(link["type"], "symlink");
    assert_eq!(link["target"], "assets/app.js");
    assert_eq!(listed[0], json!({ "type": "directory", "path": "assets" }));
}

/// Links must stay inside the output, lexically.
#[test]
fn links_must_stay_inside() {
    for (path, target, inside) in [
        ("latest.js", "assets/app.js", true),
        ("a/b/c", "../../x", true),
        ("a/b/c", "../../../x", false),
        ("a/b", "./c/../d", true),
        ("top", "..", false),
        ("a/top", "..", true),
        ("x", "/etc/passwd", false),
        ("x", "", false),
        ("a/x", "../../a/x", false),
    ] {
        assert_eq!(
            link_stays_inside(path, target),
            inside,
            "{path} -> {target}"
        );
    }
}

#[cfg(unix)]
#[test]
fn unsafe_outputs_are_refused() {
    let t = TempDir::new("archive-refused");
    let store = Store::open(&t.path().join("data")).unwrap();
    let token = CancelToken::new();
    let code = |dir: &Path| from_dir(&store, dir, &token).unwrap_err();

    let escaping = t.path().join("escaping");
    write(&escaping, "index.html", b"x");
    symlink(&escaping, "secrets", "../../home");
    let e = code(&escaping);
    assert_eq!(e.data["code"], "JOB_ARCHIVE_REFUSED", "{e:?}");
    assert!(e.message.contains("points outside"), "{}", e.message);

    let absolute = t.path().join("absolute");
    write(&absolute, "index.html", b"x");
    symlink(&absolute, "passwd", "/etc/passwd");
    assert!(code(&absolute).message.contains("points outside"));

    let clash = t.path().join("clash");
    write(&clash, MANIFEST, b"{}");
    assert!(code(&clash).message.contains(MANIFEST));

    let fifo = t.path().join("socket");
    write(&fifo, "index.html", b"x");
    let _socket = std::os::unix::net::UnixListener::bind(fifo.join("sock")).unwrap();
    assert!(code(&fifo).message.contains("special file"));

    let missing = t.path().join("missing");
    assert!(code(&missing).message.contains("isn't a folder"));

    // A link as the output folder isn't followed.
    let real = t.path().join("real");
    write(&real, "index.html", b"x");
    let linked = t.path().join("linked");
    std::os::unix::fs::symlink(&real, &linked).unwrap();
    assert!(code(&linked).message.contains("isn't a folder"));

    // Nothing is left in the store's temporary folder.
    let tmp = t.path().join("data/artefacts/tmp");
    assert_eq!(std::fs::read_dir(tmp).unwrap().count(), 0);
}

#[test]
fn the_limits_hold() {
    let mut c = Collected::default();
    let big = Node::File {
        size: MAX_BYTES,
        exec: false,
        data: Data::Spool(0),
    };
    c.push("a".into(), big.clone()).unwrap();
    let e = c
        .push(
            "b".into(),
            Node::File {
                size: 1,
                exec: false,
                data: Data::Spool(0),
            },
        )
        .unwrap_err();
    assert!(e.message.contains("2 GiB"), "{}", e.message);

    let mut c = Collected::default();
    for i in 0..MAX_ENTRIES {
        c.push(format!("d{i}"), Node::Dir).unwrap();
    }
    let e = c.push("one-more".into(), Node::Dir).unwrap_err();
    assert!(e.message.contains("200000"), "{}", e.message);
}

#[test]
fn app_directories_are_absolute_plain_paths() {
    assert_eq!(app_dir_name("/app").unwrap(), "app");
    assert_eq!(app_dir_name("/var/www/html").unwrap(), "html");
    for bad in ["", "/", "app", "/app/", "/a/../b", "/a//b", "/./app"] {
        assert!(app_dir_name(bad).is_err(), "{bad:?}");
    }
}

/// A tar like the runtime's copy of `/app`: the folder itself, a file, a hard link to it, an
/// executable, a link and a nested folder.
fn runtime_tar(extra: Option<(&str, tar::EntryType)>) -> Vec<u8> {
    let mut b = tar::Builder::new(Vec::new());
    let mut add = |path: &str, kind: tar::EntryType, mode: u32, data: &[u8], link: Option<&str>| {
        let mut h = tar::Header::new_ustar();
        h.set_entry_type(kind);
        h.set_mode(mode);
        h.set_size(data.len() as u64);
        h.set_mtime(1_700_000_000);
        h.set_uid(33);
        h.set_gid(33);
        match link {
            Some(l) => b.append_link(&mut h, path, l).unwrap(),
            None => b.append_data(&mut h, path, data).unwrap(),
        }
    };
    add("app/", tar::EntryType::Directory, 0o755, b"", None);
    add(
        "app/artisan",
        tar::EntryType::Regular,
        0o755,
        b"#!/usr/bin/env php\n",
        None,
    );
    add("app/public/", tar::EntryType::Directory, 0o775, b"", None);
    add(
        "app/public/index.php",
        tar::EntryType::Regular,
        0o664,
        b"<?php echo 1;",
        None,
    );
    add(
        "app/public/again.php",
        tar::EntryType::Link,
        0o664,
        b"",
        Some("app/public/index.php"),
    );
    add(
        "app/storage",
        tar::EntryType::Symlink,
        0o777,
        b"",
        Some("public"),
    );
    if let Some((path, kind)) = extra {
        add(path, kind, 0o644, b"", None);
    }
    b.into_inner().unwrap()
}

#[test]
fn a_runtime_copy_is_archived_with_hard_links_as_files() {
    let t = TempDir::new("archive-spool");
    let store = Store::open(&t.path().join("data")).unwrap();
    let spool = t.path().join("copy.tar");
    std::fs::write(&spool, runtime_tar(None)).unwrap();
    let mut c = Collected::default();
    read_spool(&spool, "app", &mut c).unwrap();
    let built = finish(
        &store,
        c,
        Kind::ReleaseDirectory,
        Some("sha256:abc".into()),
        Some(&spool),
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(built.files, 3);
    let names: Vec<String> = entries(&built.path).into_iter().map(|e| e.0).collect();
    assert_eq!(
        names,
        [
            MANIFEST,
            "artisan",
            "public/",
            "public/again.php",
            "public/index.php",
            "storage"
        ]
    );
    assert_eq!(
        read_entry(&built.path, "public/again.php"),
        b"<?php echo 1;"
    );
    let m = &built.manifest;
    assert_eq!(m.kind, Kind::ReleaseDirectory);
    assert_eq!(m.source_image.as_deref(), Some("sha256:abc"));
    let mode = |p: &str| {
        m.entries.iter().find_map(|e| match e {
            Entry::File { path, mode, .. } if path == p => Some(mode.clone()),
            _ => None,
        })
    };
    assert_eq!(mode("artisan").as_deref(), Some("0755"));
    assert_eq!(mode("public/index.php").as_deref(), Some("0644"));
    let manifest: Value = serde_json::from_slice(&read_entry(&built.path, MANIFEST)).unwrap();
    assert_eq!(manifest["kind"], "release_directory");
    assert_eq!(manifest["source_image"], "sha256:abc");

    // The same copy again gives the same archive.
    let mut c = Collected::default();
    read_spool(&spool, "app", &mut c).unwrap();
    let again = finish(
        &store,
        c,
        Kind::ReleaseDirectory,
        Some("sha256:abc".into()),
        Some(&spool),
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(again.digest, built.digest);
}

#[test]
fn a_runtime_copy_with_special_files_or_strays_is_refused() {
    let t = TempDir::new("archive-spool-bad");
    let spool = t.path().join("copy.tar");
    for (extra, why) in [
        (("app/dev", tar::EntryType::Char), "special file"),
        (("app/fifo", tar::EntryType::Fifo), "special file"),
        (("other/x", tar::EntryType::Regular), "unexpected entry"),
    ] {
        std::fs::write(&spool, runtime_tar(Some(extra))).unwrap();
        let mut c = Collected::default();
        let e = read_spool(&spool, "app", &mut c).unwrap_err();
        assert!(e.message.contains(why), "{extra:?}: {}", e.message);
    }
}

#[tokio::test]
async fn an_archive_is_recorded_by_kind() {
    let t = TempDir::new("archive-record");
    let db = crate::db::Database::open(t.path()).unwrap();
    let store = Store::open(t.path()).unwrap();
    let out = t.path().join("out");
    write(&out, "index.html", b"hi");
    let built = from_dir(&store, &out, &CancelToken::new()).unwrap();
    let a = record(&db, &built).await.unwrap();
    assert_eq!(record(&db, &built).await.unwrap(), a);
    let (kind, digest): (String, String) = db
        .read(move |c| {
            c.query_row(
                "SELECT kind, digest FROM artifacts WHERE id = ?1",
                [a.as_slice()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
        })
        .await
        .unwrap();
    assert_eq!((kind.as_str(), digest), ("static_archive", built.digest));
}

/// A real image's app directory: copied out of a container that never starts, archived the
/// same way twice, and a missing directory refused. Everything it makes is removed.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_images_app_directory_is_archived() {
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
    let token = CancelToken::new();
    let base = crate::runtime::image::ensure(
        &docker,
        &crate::runtime::check::probe_image(),
        &crate::runtime::image::platform(&info.os, &info.arch),
        &token,
        &|_| {},
    )
    .await
    .unwrap();

    // An image with /app: a stopped container given the files, committed.
    let job = crate::ipc::secret::uuid_v7_bytes().unwrap();
    let id = uuid_string(&job);
    let maker = format!("veltrix-test-archive-{id}");
    docker
        .create_container(
            Some(CreateContainerOptions {
                name: Some(maker.clone()),
                ..Default::default()
            }),
            ContainerCreateBody {
                image: Some(base.image_id.clone()),
                cmd: Some(vec!["true".into()]),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    docker
        .upload_to_container(
            &maker,
            Some(bollard::query_parameters::UploadToContainerOptions {
                path: "/".into(),
                ..Default::default()
            }),
            bollard::body_full(runtime_tar(None).into()),
        )
        .await
        .unwrap();
    let repo = "veltrix.local/test-archive";
    let committed = docker
        .commit_container(
            bollard::query_parameters::CommitContainerOptionsBuilder::new()
                .container(&maker)
                .repo(repo)
                .tag(&id)
                .build(),
            bollard::models::ContainerConfig::default(),
        )
        .await
        .unwrap();
    remove(&docker, &maker).await;
    let image = committed.id;

    let t = TempDir::new("archive-real");
    let store = Store::open(t.path()).unwrap();
    let labels = Labels {
        install: "test-install-archive".into(),
        job,
        run: None,
        project: None,
    };
    let result = async {
        let one = from_image(&docker, &store, &image, "/app", &labels, &token).await?;
        let two = from_image(&docker, &store, &image, "/app", &labels, &token).await?;
        let missing = from_image(&docker, &store, &image, "/nowhere", &labels, &token).await;
        Ok::<_, RpcError>((one, two, missing))
    }
    .await;
    let _ = docker
        .remove_image(
            &image,
            Some(bollard::query_parameters::RemoveImageOptions {
                force: true,
                ..Default::default()
            }),
            None,
        )
        .await;
    let (one, two, missing) = result.unwrap();
    assert_eq!(one.digest, two.digest);
    assert_eq!(one.files, 3);
    assert_eq!(one.manifest.source_image.as_deref(), Some(image.as_str()));
    assert_eq!(read_entry(&one.path, "public/again.php"), b"<?php echo 1;");
    let e = missing.unwrap_err();
    assert!(e.message.contains("no /nowhere"), "{}", e.message);
    // No export container is left.
    let name = format!("veltrix-export-{id}");
    assert!(docker.inspect_container(&name, None).await.is_err());
    assert_eq!(
        std::fs::read_dir(t.path().join("artefacts/tmp"))
            .unwrap()
            .count(),
        0
    );
}
