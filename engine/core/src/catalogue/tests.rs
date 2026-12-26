//! Bundles built from the example in `schemas/catalogue/v1/examples/bundle`, signed with keys
//! generated here.
use super::*;
use ring::signature::{Ed25519KeyPair, KeyPair};

const EXAMPLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../schemas/catalogue/v1/examples/bundle"
);

struct Key {
    id: &'static str,
    pair: Ed25519KeyPair,
}

impl Key {
    fn new(id: &'static str) -> Self {
        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        Self {
            id,
            pair: Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap(),
        }
    }

    fn trusted(&self) -> (&'static str, [u8; 32]) {
        let mut k = [0u8; 32];
        k.copy_from_slice(self.pair.public_key().as_ref());
        (self.id, k)
    }
}

/// A copy of the example bundle in a fresh folder, with `change` applied to its parsed files.
fn bundle_dir(t: &crate::test_support::TempDir, name: &str) -> PathBuf {
    let dir = t.path().join(name);
    for f in BUNDLE_FILES {
        let to = dir.join(f);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(Path::new(EXAMPLE).join(f), to).unwrap();
    }
    dir
}

fn edit(dir: &Path, file: &str, change: impl FnOnce(&mut Value)) {
    let path = dir.join(file);
    let mut doc: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    change(&mut doc);
    std::fs::write(&path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
}

/// Writes manifest.json for `dir`'s files (then `change`), and signs it with `key`.
fn seal(dir: &Path, key: &Key, version: &str, sequence: u64, change: impl FnOnce(&mut Value)) {
    let files: serde_json::Map<String, Value> = BUNDLE_FILES
        .iter()
        .map(|f| {
            let bytes = std::fs::read(dir.join(f)).unwrap();
            (
                (*f).to_owned(),
                json!(format!("sha256:{}", sha256_hex(&bytes))),
            )
        })
        .collect();
    let mut manifest = json!({
        "schema_version": 1,
        "version": version,
        "sequence": sequence,
        "published_at": "2026-12-09T10:00:00Z",
        "expires_at": "2027-03-09T10:00:00Z",
        "min_engine": "0.1.0",
        "key_id": key.id,
        "files": files,
    });
    change(&mut manifest);
    let bytes = serde_json::to_vec_pretty(&manifest).unwrap();
    std::fs::write(dir.join("manifest.json"), &bytes).unwrap();
    std::fs::write(
        dir.join("manifest.json.sig"),
        key.pair.sign(&bytes).as_ref(),
    )
    .unwrap();
}

/// `dir` as a tar.zst at `out`.
fn pack(dir: &Path, out: &Path) {
    let file = std::fs::File::create(out).unwrap();
    let enc = zstd::stream::write::Encoder::new(file, 3)
        .unwrap()
        .auto_finish();
    let mut tar = tar::Builder::new(enc);
    for name in files_in(dir).unwrap() {
        tar.append_path_with_name(dir.join(&name), &name).unwrap();
    }
    tar.into_inner().unwrap();
}

fn invalid(r: Result<Verified, Error>) -> Vec<String> {
    match r {
        Err(Error::Invalid(p)) => p,
        other => panic!("expected Invalid, got {other:?}"),
    }
}

#[test]
fn the_example_bundle_verifies_once_signed() {
    let t = crate::test_support::TempDir::new("cat-verify");
    let key = Key::new("test-2026a");
    let dir = bundle_dir(&t, "b");
    seal(&dir, &key, "2026.12.1", 5, |_| {});
    let v = verify(&dir, &[key.trusted()]).unwrap();
    assert_eq!(v.version, "2026.12.1");
    assert_eq!(v.sequence, 5);
    assert_eq!(v.published_at, "2026-12-09T10:00:00.000Z");
    assert_eq!(v.expires_at, "2027-03-09T10:00:00.000Z");
    assert_eq!(v.manifest_sha256.len(), 64);
    // A key this test made isn't one the engine trusts.
    assert_eq!(
        TRUSTED_KEYS.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        ["veltrix-catalogue-2026a", "veltrix-catalogue-2026b"]
    );
    assert!(matches!(
        verify(&dir, TRUSTED_KEYS),
        Err(Error::Untrusted(_))
    ));
}

#[test]
fn signatures_are_checked_first() {
    let t = crate::test_support::TempDir::new("cat-sig");
    let key = Key::new("test-2026a");
    let other = Key::new("test-2026a");
    let dir = bundle_dir(&t, "b");
    seal(&dir, &key, "2026.12.1", 1, |_| {});
    // Another key with the same ID: the signature doesn't verify.
    assert!(matches!(
        verify(&dir, &[other.trusted()]),
        Err(Error::Untrusted(_))
    ));
    // An unknown key ID.
    let stranger = Key::new("someone-else");
    assert!(matches!(
        verify(&dir, &[stranger.trusted()]),
        Err(Error::Untrusted(_))
    ));
    // A manifest changed after signing, even validly.
    let mut m = std::fs::read(dir.join("manifest.json")).unwrap();
    m.push(b'\n');
    std::fs::write(dir.join("manifest.json"), m).unwrap();
    assert!(matches!(
        verify(&dir, &[key.trusted()]),
        Err(Error::Untrusted(_))
    ));
    std::fs::remove_file(dir.join("manifest.json.sig")).unwrap();
    assert!(matches!(
        verify(&dir, &[key.trusted()]),
        Err(Error::Untrusted(_))
    ));
}

#[test]
fn newer_formats_and_engines_are_refused() {
    let t = crate::test_support::TempDir::new("cat-new");
    let key = Key::new("k");
    let dir = bundle_dir(&t, "b");
    seal(&dir, &key, "2026.12.1", 1, |m| {
        m["schema_version"] = json!(2)
    });
    let e = verify(&dir, &[key.trusted()]).unwrap_err();
    assert_eq!(e.code(), "CATALOGUE_TOO_NEW");
    assert!(e.to_string().contains("update VELTRIX"));
    // min_engine, compared as versions; development builds (0.0.0) take any bundle.
    assert!(engine_too_old("0.1.0", "0.2.0"));
    assert!(engine_too_old("0.9.9", "0.10.0"));
    assert!(!engine_too_old("0.10.0", "0.9.9"));
    assert!(!engine_too_old("1.2.3", "1.2.3"));
    assert!(!engine_too_old("1.2.3-beta.1", "1.2.3"));
    assert!(!engine_too_old("0.0.0", "99.0.0"));
}

#[test]
fn hashes_files_schemas_and_rules_are_checked() {
    let t = crate::test_support::TempDir::new("cat-content");
    let key = Key::new("k");
    let keys = [key.trusted()];

    // A file changed after sealing.
    let dir = bundle_dir(&t, "hash");
    seal(&dir, &key, "2026.12.1", 1, |_| {});
    std::fs::write(dir.join("NOTICE"), "changed").unwrap();
    assert_eq!(invalid(verify(&dir, &keys)), ["NOTICE: hash doesn't match"]);
    // An extra file.
    seal(&dir, &key, "2026.12.1", 1, |_| {});
    std::fs::write(dir.join("extra.json"), "{}").unwrap();
    assert_eq!(
        invalid(verify(&dir, &keys)),
        ["extra.json: not in the manifest"]
    );

    // A manifest that doesn't match its schema.
    let dir = bundle_dir(&t, "manifest");
    seal(&dir, &key, "2026.12.1", 1, |m| m["sequence"] = json!(0));
    assert!(invalid(verify(&dir, &keys))[0].starts_with("manifest.json: /sequence"));

    // A file that doesn't match its schema, correctly hashed and signed.
    let dir = bundle_dir(&t, "schema");
    edit(&dir, "images.json", |i| {
        i["catalogue:node-24"]["platforms"]
            .as_object_mut()
            .unwrap()
            .remove("linux/arm64");
    });
    seal(&dir, &key, "2026.12.1", 1, |_| {});
    let p = invalid(verify(&dir, &keys));
    assert!(
        p.iter()
            .any(|p| p.starts_with("images.json: /catalogue:node-24/platforms")),
        "{p:?}"
    );

    // A known issue with an unknown fact, and a recommended preview (if / then).
    let dir = bundle_dir(&t, "deep");
    edit(&dir, "known-issues.json", |k| {
        k[0]["when"] = json!({ "weather": "rain" })
    });
    edit(&dir, "runtimes/php.json", |r| {
        r["versions"][1]["status"] = json!("preview")
    });
    seal(&dir, &key, "2026.12.1", 1, |_| {});
    let p = invalid(verify(&dir, &keys));
    assert!(
        p.iter()
            .any(|p| p.starts_with("known-issues.json: /0/when")),
        "{p:?}"
    );
    assert!(
        p.iter()
            .any(|p| p.starts_with("runtimes/php.json: /versions/1/recommended")),
        "{p:?}"
    );

    // Rules across files: an unpinned image, two recommended versions.
    let dir = bundle_dir(&t, "rules");
    edit(&dir, "runtimes/node.json", |r| {
        r["versions"][0]["images"]["runtime"] = json!("catalogue:node-99")
    });
    edit(&dir, "services/mysql.json", |s| {
        s["versions"][0]["status"] = json!("lts");
        s["versions"][0]["recommended"] = json!(true);
    });
    seal(&dir, &key, "2026.12.1", 1, |_| {});
    assert_eq!(
        invalid(verify(&dir, &keys)),
        [
            "runtimes/node.json 22: catalogue:node-99 isn't in images.json",
            "services/mysql.json: more than one recommended version",
        ]
    );
}

#[test]
fn archives_hold_only_the_bundles_files() {
    let t = crate::test_support::TempDir::new("cat-unpack");
    let key = Key::new("k");
    let dir = bundle_dir(&t, "b");
    seal(&dir, &key, "2026.12.1", 1, |_| {});
    let good = t.path().join("good.tar.zst");
    pack(&dir, &good);
    unpack(&good, &t.path().join("out")).unwrap();
    assert!(verify(&t.path().join("out"), &[key.trusted()]).is_ok());

    let with = |name: &str, build: &dyn Fn(&mut tar::Builder<Vec<u8>>)| {
        let mut b = tar::Builder::new(Vec::new());
        build(&mut b);
        let raw = b.into_inner().unwrap();
        let path = t.path().join(name);
        std::fs::write(&path, zstd::encode_all(raw.as_slice(), 3).unwrap()).unwrap();
        let r = unpack(&path, &t.path().join(format!("{name}-out")));
        assert!(matches!(r, Err(Error::Archive(_))), "{name}: {r:?}");
    };
    let file = |b: &mut tar::Builder<Vec<u8>>, name: &str, body: &[u8]| {
        let mut h = tar::Header::new_gnu();
        h.set_size(body.len() as u64);
        h.set_mode(0o644);
        h.set_entry_type(tar::EntryType::Regular);
        b.append_data(&mut h, name, body).unwrap();
    };
    with("unknown", &|b| file(b, "evil.sh", b"x"));
    with("twice", &|b| {
        file(b, "NOTICE", b"a");
        file(b, "NOTICE", b"b");
    });
    with("link", &|b| {
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        b.append_link(&mut h, "images.json", "/etc/passwd").unwrap();
    });
    with("dotdot", &|b| {
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Regular);
        h.set_size(1);
        let name = b"../images.json";
        h.as_old_mut().name[..name.len()].copy_from_slice(name);
        h.set_cksum();
        b.append(&h, &b"x"[..]).unwrap();
    });
    with("big", &|b| {
        file(b, "NOTICE", &vec![b'a'; (MAX_FILE + 1) as usize])
    });
    let not_zstd = t.path().join("plain.tar");
    std::fs::write(&not_zstd, b"not an archive").unwrap();
    assert!(matches!(
        unpack(&not_zstd, &t.path().join("p")),
        Err(Error::Archive(_))
    ));
}

#[tokio::test]
async fn the_head_moves_only_forward_and_revocations_come_from_it() {
    let t = crate::test_support::TempDir::new("cat-head");
    let db = Database::open(t.path()).unwrap();
    let catalogue = t.path().join("catalogue");
    std::fs::create_dir_all(&catalogue).unwrap();
    let key = Key::new("k");
    let keys = [key.trusted()];
    let archive = |version: &str, sequence: u64, change: &dyn Fn(&Path)| {
        let dir = bundle_dir(&t, &format!("src-{version}-{sequence}"));
        change(&dir);
        seal(&dir, &key, version, sequence, |_| {});
        let out = t.path().join(format!("{version}-{sequence}.tar.zst"));
        pack(&dir, &out);
        out
    };
    assert_eq!(head(&db).await.unwrap(), None);
    assert!(revocations(&db).await.unwrap().is_empty());

    let first = archive("2026.12.1", 10, &|_| {});
    install(&db, &catalogue, &first, Source::Baseline, &keys)
        .await
        .unwrap();
    let h = head(&db).await.unwrap().unwrap();
    assert_eq!(
        (h.version.as_str(), h.sequence, h.source.as_str()),
        ("2026.12.1", 10, "baseline")
    );
    assert!(h.path.join("runtimes/php.json").is_file());
    // Installing it again changes nothing.
    install(&db, &catalogue, &first, Source::Baseline, &keys)
        .await
        .unwrap();

    // Equal or lower sequences can't become the head.
    for (v, seq) in [("2026.12.2", 10), ("2026.11.9", 9)] {
        let a = archive(v, seq, &|_| {});
        let e = install(&db, &catalogue, &a, Source::Download, &keys)
            .await
            .unwrap_err();
        assert_eq!(
            e,
            Error::Rollback {
                sequence: seq,
                head: 10
            }
        );
    }
    // A pinned older bundle for an old build is installed beside the head.
    let old = archive("2026.11.1", 3, &|_| {});
    install(&db, &catalogue, &old, Source::Archive, &keys)
        .await
        .unwrap();
    assert_eq!(head(&db).await.unwrap().unwrap().version, "2026.12.1");
    assert!(catalogue.join("2026.11.1/manifest.json").is_file());

    // A newer one becomes the head; its revocations apply.
    let newer = archive("2026.12.3", 11, &|d| {
        edit(d, "revocations.json", |r| {
            r.as_array_mut().unwrap().push(json!({
                "catalogue_version": "2026.11.1",
                "reason": "Wrong digest",
                "severity": "critical"
            }));
        });
    });
    install(&db, &catalogue, &newer, Source::Download, &keys)
        .await
        .unwrap();
    let h = head(&db).await.unwrap().unwrap();
    assert_eq!((h.version.as_str(), h.sequence), ("2026.12.3", 11));
    let list = revocations(&db).await.unwrap();
    assert_eq!(list.len(), 3);
    let r = revoked(&list, None, Some("2026.11.1")).unwrap();
    assert_eq!(r.severity, "critical");
    assert!(revoked(&list, Some("sha256:0000"), None).is_none());
    // Only one head.
    let heads: i64 = db
        .read(|c| {
            c.query_row(
                "SELECT count(*) FROM catalogue_versions WHERE is_head = 1",
                [],
                |r| r.get(0),
            )
        })
        .await
        .unwrap();
    assert_eq!(heads, 1);

    // A refused bundle leaves nothing behind.
    let bad = archive("2026.12.4", 12, &|_| {});
    let e = install(&db, &catalogue, &bad, Source::Download, &[])
        .await
        .unwrap_err();
    assert_eq!(e.code(), "CATALOGUE_UNTRUSTED");
    assert!(!catalogue.join("2026.12.4").exists());
    let leftovers: Vec<_> = std::fs::read_dir(&catalogue)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with(".incoming"))
        .collect();
    assert!(leftovers.is_empty());
}

#[test]
fn a_head_past_its_expiry_is_out_of_date() {
    let h = Head {
        version: "2026.12.1".into(),
        sequence: 1,
        published_at: "2026-12-09T10:00:00.000Z".into(),
        expires_at: "2027-03-09T10:00:00.000Z".into(),
        key_id: "k".into(),
        source: "baseline".into(),
        path: PathBuf::new(),
    };
    assert!(!h.expired("2027-03-09T09:59:59.999Z"));
    assert!(h.expired("2027-03-09T10:00:00.000Z"));
    assert_eq!(h.json("2027-04-01T00:00:00.000Z")["expired"], true);
}

#[tokio::test]
async fn the_baseline_installs_once_and_never_replaces_a_newer_head() {
    let t = crate::test_support::TempDir::new("cat-baseline");
    let db = Database::open(t.path()).unwrap();
    let dir = t.path().join("catalogue");
    let key = Key::new("veltrix-catalogue-test");
    let keys = [key.trusted()];
    let archive = |name: &str, version: &str, sequence: u64| {
        let b = bundle_dir(&t, name);
        seal(&b, &key, version, sequence, |_| {});
        let out = t.path().join(format!("{name}.tar.zst"));
        pack(&b, &out);
        std::fs::read(out).unwrap()
    };
    let baseline = archive("baseline", "2026.12.1", 1);

    let v = install_baseline(&db, &dir, &baseline, &keys)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((v.version.as_str(), v.sequence), ("2026.12.1", 1));
    let h = head(&db).await.unwrap().unwrap();
    assert_eq!(
        (h.version.as_str(), h.source.as_str()),
        ("2026.12.1", "baseline")
    );
    // Again (every start): nothing changes, and no temporary file is left.
    assert!(
        install_baseline(&db, &dir, &baseline, &keys)
            .await
            .unwrap()
            .is_some()
    );
    let left: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, vec![std::ffi::OsString::from("2026.12.1")]);

    // A newer, downloaded head stays the head.
    let newer = t.path().join("newer.tar.zst");
    std::fs::write(&newer, archive("newer", "2027.1.1", 2)).unwrap();
    install(&db, &dir, &newer, Source::Download, &keys)
        .await
        .unwrap();
    assert!(
        install_baseline(&db, &dir, &baseline, &keys)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(head(&db).await.unwrap().unwrap().version, "2027.1.1");

    // A baseline signed by an untrusted key is refused.
    let stranger = Key::new("veltrix-catalogue-test");
    std::fs::create_dir_all(t.path().join("other")).unwrap();
    let other = Database::open(&t.path().join("other")).unwrap();
    assert_eq!(
        install_baseline(
            &other,
            &t.path().join("c2"),
            &baseline,
            &[stranger.trusted()]
        )
        .await
        .unwrap_err()
        .code(),
        "CATALOGUE_UNTRUSTED"
    );
}

/// The baseline built into this engine verifies against the engine's own trusted keys.
#[cfg(veltrix_baseline)]
#[test]
fn the_built_in_baseline_verifies_with_the_trusted_keys() {
    let t = crate::test_support::TempDir::new("cat-built-in");
    let archive = t.path().join("baseline.tar.zst");
    std::fs::write(&archive, BASELINE.unwrap()).unwrap();
    let dir = t.path().join("unpacked");
    unpack(&archive, &dir).unwrap();
    let v = verify(&dir, TRUSTED_KEYS).unwrap();
    assert!(TRUSTED_KEYS.iter().any(|(id, _)| *id == v.key_id));
}

/// A bundle signed and packed by `catalogue/tools` (keys.mjs, sign, pack.mjs) with a throwaway
/// key whose private half was discarded: the offline tools and the engine agree on the
/// signature, the manifest bytes and the archive format.
#[test]
fn a_bundle_from_the_offline_tools_verifies() {
    const PUBLIC: &str = "c7b2f7f34762e76ba345364b903255ecca78e0b2afde0af2a9b67ecf7cda9725";
    let mut key = [0u8; 32];
    for (i, b) in key.iter_mut().enumerate() {
        *b = u8::from_str_radix(&PUBLIC[i * 2..i * 2 + 2], 16).unwrap();
    }
    let t = crate::test_support::TempDir::new("cat-interop");
    let archive =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/catalogue/testdata/interop.tar.zst");
    let dir = t.path().join("unpacked");
    unpack(&archive, &dir).unwrap();
    let v = verify(&dir, &[("veltrix-catalogue-interop", key)]).unwrap();
    assert_eq!(
        (v.version.as_str(), v.key_id.as_str()),
        ("2026.12.1", "veltrix-catalogue-interop")
    );
    let mut other = key;
    other[0] ^= 1;
    assert!(matches!(
        verify(&dir, &[("veltrix-catalogue-interop", other)]),
        Err(Error::Untrusted(_))
    ));
}

#[test]
fn the_trusted_keys_match_their_published_fingerprints() {
    // The fingerprints `catalogue/tools/keygen.mjs` printed when each key was made offline
    // (`catalogue/SIGNING.md`; recorded on TRUSTED_KEYS), as hex: SHA-256 of the raw key.
    // 2026a: SHA256:ivIfkCgYvF86zu5ffHgkQw9Ktxmz+UZtW52/NLsOm8s
    // 2026b: SHA256:iGU1qqKTuAHQ8C+4paJfNps0qWi6BvIOzNYTnuvC2dU
    let expected = [
        (
            "veltrix-catalogue-2026a",
            "8af21f902818bc5f3aceee5f7c7824430f4ab719b3f9466d5b9dbf34bb0e9bcb",
        ),
        (
            "veltrix-catalogue-2026b",
            "886535aaa293b801d0f02fb8a5a25f369b34a968ba06f20eccd6139eebc2d9d5",
        ),
    ];
    assert_eq!(TRUSTED_KEYS.len(), expected.len());
    for ((id, key), (want_id, want)) in TRUSTED_KEYS.iter().zip(expected) {
        assert_eq!(*id, want_id);
        let digest = ring::digest::digest(&ring::digest::SHA256, key);
        let got: String = digest.as_ref().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(got, want, "{id}");
    }
}
