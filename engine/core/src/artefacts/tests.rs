use super::*;
use crate::runtime::check::probe_image;
use crate::runtime::image::{ensure, platform};
use crate::runtime::{Search, detect};
use crate::test_support::TempDir;

#[test]
fn paths_are_content_addressed() {
    let dir = TempDir::new("art-path");
    let store = Store::open(dir.path()).unwrap();
    let hex = "ab".repeat(32);
    assert_eq!(
        store.path(&format!("sha256:{hex}")).unwrap(),
        dir.path().join("artefacts").join("sha256").join(&hex)
    );
    for bad in [
        "sha256:../../etc",
        "sha256:AB",
        "md5:00",
        &format!("sha256:{}", "AB".repeat(32)),
    ] {
        assert_eq!(store.path(bad), None, "{bad}");
    }
}

#[test]
fn platforms_are_sent_as_oci_json() {
    let v: serde_json::Value = serde_json::from_str(&oci_platform("linux/arm64")).unwrap();
    assert_eq!(v, json!({ "os": "linux", "architecture": "arm64" }));
}

#[test]
fn interrupted_saves_are_cleared_on_open() {
    let dir = TempDir::new("art-open");
    let store = Store::open(dir.path()).unwrap();
    let part = store.part().unwrap();
    std::fs::write(&part, b"half").unwrap();
    Store::open(dir.path()).unwrap();
    assert!(!part.exists());
}

#[test]
fn compression_decodes_with_a_default_decoder_and_hashes_the_file() {
    let dir = TempDir::new("art-zstd");
    let part = dir.path().join("x.part");
    let (tx, rx) = tokio::sync::mpsc::channel(4);
    // Repetitive data more than a window apart is what long matching is for.
    let block: Vec<u8> = (0..1_000_000u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    let worker = std::thread::spawn({
        let part = part.clone();
        move || compress(&part, rx)
    });
    for _ in 0..3 {
        tx.blocking_send(Some(Bytes::from(block.clone()))).unwrap();
    }
    tx.blocking_send(None).unwrap();
    let (digest, size, read) = worker.join().unwrap().unwrap();
    let file = std::fs::read(&part).unwrap();
    assert_eq!(size, file.len() as u64);
    assert_eq!(read, 3_000_000);
    assert_eq!(digest, format!("sha256:{}", hex(&Sha256::digest(&file))));
    assert!(file.len() < 1_200_000, "repeats found: {}", file.len());
    // A decoder with default limits (what `zstd -dc` on a server uses) reads it.
    let plain = zstd::stream::decode_all(&file[..]).unwrap();
    assert_eq!(plain.len(), 3_000_000);
    assert_eq!(&plain[2_000_000..], &block[..]);
}

#[test]
fn an_export_that_stops_early_is_an_error() {
    let dir = TempDir::new("art-early");
    let (tx, rx) = tokio::sync::mpsc::channel(4);
    tx.blocking_send(Some(Bytes::from_static(b"partial")))
        .unwrap();
    drop(tx);
    assert!(compress(&dir.path().join("y.part"), rx).is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_digest_keeps_one_row() {
    let dir = TempDir::new("art-row");
    let db = Database::open(dir.path()).unwrap();
    let digest = format!("sha256:{}", "cd".repeat(32));
    let a = record(&db, Kind::ImageTarball, &digest, 10, Path::new("/x"))
        .await
        .unwrap();
    let b = record(&db, Kind::ImageTarball, &digest, 10, Path::new("/y"))
        .await
        .unwrap();
    assert_eq!(a, b);
    let (n, path): (i64, String) = db
        .read(|c| {
            c.query_row("SELECT count(*), max(local_path) FROM artifacts", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
        })
        .await
        .unwrap();
    assert_eq!((n, path.as_str()), (1, "/y"));
}

/// Against a real runtime running Linux containers: the probe image is saved, the file
/// decodes to a tar `docker load` would accept, saving again reuses the file and row, and a
/// cancel leaves nothing behind.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_image_is_saved_compressed() {
    let detected = detect(&Search::system(), None).await;
    let Some((i, docker)) = detected.selected.clone() else {
        eprintln!("no container runtime: skipped");
        return;
    };
    let info = detected.reports[i].info.clone().unwrap();
    if info.os != "linux" {
        eprintln!("{} runs {} containers: skipped", info.product, info.os);
        return;
    }
    let platform = platform(&info.os, &info.arch);
    let token = CancelToken::new();
    let image = ensure(&docker, &probe_image(), &platform, &token, &|_| {})
        .await
        .unwrap();
    let dir = TempDir::new("art-real");
    let db = Database::open(dir.path()).unwrap();
    let store = Store::open(dir.path()).unwrap();
    let seen = std::sync::atomic::AtomicU64::new(0);
    let progress = |n: u64| seen.store(n, std::sync::atomic::Ordering::Relaxed);
    let a = save_image(
        &docker,
        &db,
        &store,
        &image.reference,
        Some(&platform),
        &token,
        &progress,
    )
    .await
    .unwrap();
    let file = std::fs::read(&a.path).unwrap();
    assert_eq!(a.size, file.len() as u64);
    assert_eq!(a.digest, format!("sha256:{}", hex(&Sha256::digest(&file))));
    let tar = zstd::stream::decode_all(&file[..]).unwrap();
    assert_eq!(
        seen.load(std::sync::atomic::Ordering::Relaxed),
        tar.len() as u64
    );
    // A tar with a `manifest.json`, as `docker load` expects (ustar magic at offset 257).
    assert_eq!(&tar[257..262], b"ustar");
    let has_manifest = tar.chunks(512).any(|h| h.starts_with(b"manifest.json\0"));
    assert!(has_manifest, "no manifest.json in the export");
    eprintln!("{} bytes exported, {} stored", tar.len(), a.size);
    // The decoded file loads back into the runtime.
    let mut load = docker.import_image(
        bollard::query_parameters::ImportImageOptions {
            quiet: true,
            ..Default::default()
        },
        bollard::body_full(tar.into()),
        None,
    );
    while let Some(r) = load.next().await {
        r.unwrap();
    }

    let b = save_image(
        &docker,
        &db,
        &store,
        &image.reference,
        Some(&platform),
        &token,
        &|_| {},
    )
    .await
    .unwrap();
    if b.digest == a.digest {
        assert_eq!(b.id, a.id, "same bytes, same row");
    }
    let stored = std::fs::read_dir(dir.path().join("artefacts/sha256"))
        .unwrap()
        .count();
    assert!(stored <= 2);
    assert_eq!(
        std::fs::read_dir(dir.path().join("artefacts/tmp"))
            .unwrap()
            .count(),
        0
    );

    let cancelled = CancelToken::new();
    cancelled.cancel(crate::cancel::CancelReason::User);
    let e = save_image(
        &docker,
        &db,
        &store,
        &image.reference,
        None,
        &cancelled,
        &|_| {},
    )
    .await
    .unwrap_err();
    assert_eq!(e.data["code"], "JOB_CANCELLED");
    let e = save_image(
        &docker,
        &db,
        &store,
        "veltrix.local/missing:none",
        None,
        &token,
        &|_| {},
    )
    .await
    .unwrap_err();
    assert_eq!(e.data["code"], "RUNTIME_IMAGE_SAVE_FAILED", "{e:?}");
    assert_eq!(
        std::fs::read_dir(dir.path().join("artefacts/tmp"))
            .unwrap()
            .count(),
        0
    );
}
