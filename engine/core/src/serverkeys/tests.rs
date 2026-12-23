use super::*;
use crate::hostkeys::Server;
use crate::ssh::testing::{Cleanup, docker};
use crate::test_support::TempDir;
use russh::keys::ssh_key::private::{EcdsaKeypair, KeypairData, RsaKeypair};

fn rsa(bits: usize) -> PrivateKey {
    let pair = RsaKeypair::random(&mut rand::rng(), bits).unwrap();
    PrivateKey::new(KeypairData::Rsa(pair), "").unwrap()
}

#[test]
fn allowed_keys() {
    assert!(check(&generate().unwrap()).is_ok());
    assert_eq!(key_type(&generate().unwrap()), "Ed25519");
    let p256 = PrivateKey::random(
        &mut rand::rng(),
        Algorithm::Ecdsa {
            curve: EcdsaCurve::NistP256,
        },
    )
    .unwrap();
    assert!(check(&p256).is_ok());
    let p384 =
        PrivateKey::from(EcdsaKeypair::random(&mut rand::rng(), EcdsaCurve::NistP384).unwrap());
    let e = check(&p384).unwrap_err();
    assert_eq!(e.data["code"], "SSH_KEY_REFUSED");
    assert!(e.message.contains("P-256"), "{}", e.message);
    // RSA below 3072 bits: servers accept it, VELTRIX doesn't (§10.3).
    let e = check(&rsa(2048)).unwrap_err();
    assert!(
        e.message.contains("at least 3072 bits; this one has 2048"),
        "{}",
        e.message
    );
    assert!(check(&rsa(3072)).is_ok());
}

#[test]
fn encrypted_and_unreadable_files() {
    let key = generate().unwrap();
    let encrypted = key.encrypt(&mut rand::rng(), "correct horse").unwrap();
    let text = encrypted
        .to_openssh(russh::keys::ssh_key::LineEnding::LF)
        .unwrap();
    let e = parse(&text, None).unwrap_err();
    assert_eq!(
        (
            e.data["code"].as_str(),
            e.data["details"]["passphrase_needed"].as_bool()
        ),
        (Some("SSH_KEY_PASSPHRASE"), Some(true))
    );
    let wrong = SecretString::from("wrong".to_owned());
    assert_eq!(
        parse(&text, Some(&wrong)).unwrap_err().data["code"],
        "SSH_KEY_PASSPHRASE"
    );
    let right = SecretString::from("correct horse".to_owned());
    let back = parse(&text, Some(&right)).unwrap();
    assert_eq!(back.public_key().key_data(), key.public_key().key_data());
    // Not a key at all, or far too large.
    assert_eq!(
        parse("hello", None).unwrap_err().data["code"],
        "SSH_KEY_REFUSED"
    );
    assert_eq!(
        parse(&"a".repeat(MAX_KEY_FILE + 1), None).unwrap_err().data["code"],
        "SSH_KEY_REFUSED"
    );
}

struct Setup {
    _t: TempDir,
    db: Arc<Database>,
    vault: Vault,
}

async fn setup(name: &str) -> Setup {
    let t = TempDir::new(name);
    let db = Arc::new(Database::open(t.path()).unwrap());
    let keys = crate::vault::FileKeyStore::new(t.path().join("test-vault.key"));
    let vault = Vault::open(t.path(), &keys).unwrap();
    Setup { _t: t, db, vault }
}

async fn add_server(db: &Database, n: u8, port: u16, admin: Option<&str>) -> Server {
    let admin_s = admin.map(str::to_owned);
    db.write(move |tx| {
        tx.execute(
            "INSERT INTO servers (id, label, host, port, admin_user, created_at) VALUES (?1, ?2, '127.0.0.1', ?3, ?4, 't')",
            rusqlite::params![[n; 16].as_slice(), format!("server-{n}"), port, admin_s],
        )
        .map(drop)
    })
    .await
    .unwrap();
    crate::hostkeys::server(db, [n; 16]).await.unwrap()
}

#[tokio::test]
async fn keys_are_stored_in_the_vault_and_replaced_explicitly() {
    let s = setup("serverkeys-store").await;
    let server = add_server(&s.db, 1, 22, Some("ubuntu")).await;
    assert!(current(&s.db, server.id).await.unwrap().is_none());
    let key = generate().unwrap();
    let stored = store(
        &s.db,
        &s.vault,
        &server,
        &key,
        "server.key.generate",
        false,
        [9; 16],
    )
    .await
    .unwrap();
    assert_eq!(stored.key_type, "Ed25519");
    assert!(stored.public_key.starts_with("ssh-ed25519 "));
    assert_eq!(
        current(&s.db, server.id).await.unwrap(),
        Some(stored.clone())
    );
    // Only the public part is outside the vault.
    let private_text = key
        .to_openssh(russh::keys::ssh_key::LineEnding::LF)
        .unwrap();
    let credentials: Vec<String> = s
        .db
        .read(|c| {
            let mut st = c.prepare("SELECT label || ' ' || coalesce(public_part, '') || ' ' || coalesce(fingerprint, '') FROM credentials")?;
            let rows = st.query_map([], |r| r.get(0))?.filter_map(Result::ok).collect();
            Ok(rows)
        })
        .await
        .unwrap();
    assert!(credentials.iter().all(|c| !c.contains("PRIVATE KEY")));
    assert!(!private_text.is_empty());
    // Loaded back for a purpose, audited without the value.
    let loaded = load(&s.db, &s.vault, server.id, "inspect").await.unwrap();
    assert_eq!(loaded.public_key().key_data(), key.public_key().key_data());

    // A second key needs replace; the old credential is revoked.
    let e = store(
        &s.db,
        &s.vault,
        &server,
        &generate().unwrap(),
        "server.key.generate",
        false,
        [9; 16],
    )
    .await
    .unwrap_err();
    assert_eq!(e.data["code"], "SERVER_KEY_EXISTS");
    let newer = store(
        &s.db,
        &s.vault,
        &server,
        &generate().unwrap(),
        "server.key.import",
        true,
        [9; 16],
    )
    .await
    .unwrap();
    assert_eq!(
        current(&s.db, server.id)
            .await
            .unwrap()
            .unwrap()
            .fingerprint,
        newer.fingerprint
    );
    let revoked: i64 =
        s.db.read(|c| {
            c.query_row(
                "SELECT count(*) FROM credentials WHERE revoked_at IS NOT NULL",
                [],
                |r| r.get(0),
            )
        })
        .await
        .unwrap();
    assert_eq!(revoked, 1);
    let actions: Vec<(String, String)> =
        s.db.read(|c| {
            let mut st = c.prepare("SELECT action, data FROM audit_logs ORDER BY seq")?;
            let rows = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .filter_map(Result::ok)
                .collect();
            Ok(rows)
        })
        .await
        .unwrap();
    let names: Vec<&str> = actions.iter().map(|(a, _)| a.as_str()).collect();
    assert_eq!(
        names,
        ["server.key.generate", "secret.access", "server.key.import"]
    );
    assert!(actions.iter().all(|(_, d)| !d.contains("PRIVATE")));
    assert!(actions[1].1.contains("\"purpose\":\"inspect\""));
}

#[tokio::test]
async fn install_needs_a_login_user_a_key_and_a_pinned_host_key() {
    let s = setup("serverkeys-guards").await;
    let password = || SecretString::from("one-time".to_owned());
    let nobody = add_server(&s.db, 1, 22, None).await;
    assert_eq!(
        install(&s.db, &s.vault, &nobody, password())
            .await
            .unwrap_err()
            .data["code"],
        "SERVER_NO_LOGIN_USER"
    );
    let port = crate::ssh::testing::serve(crate::ssh::testing::key()).await;
    let server = add_server(&s.db, 2, port, Some("ubuntu")).await;
    assert_eq!(
        install(&s.db, &s.vault, &server, password())
            .await
            .unwrap_err()
            .data["code"],
        "SERVER_KEY_MISSING"
    );
    store(
        &s.db,
        &s.vault,
        &server,
        &generate().unwrap(),
        "server.key.generate",
        false,
        [9; 16],
    )
    .await
    .unwrap();
    // Nothing pinned: refused at the host key, before the password is sent.
    assert_eq!(
        install(&s.db, &s.vault, &server, password())
            .await
            .unwrap_err()
            .data["code"],
        "SSH_HOSTKEY_UNKNOWN"
    );
}

/// The whole install against the distribution's OpenSSH 10 (Debian 13) in a container: a
/// password login, the key added once with safe permissions, then a key login (E25-03).
#[tokio::test(flavor = "multi_thread")]
async fn a_real_install_with_a_one_time_password() {
    if docker(&["info", "--format", "{{.OSType}}"], None).as_deref() != Some("linux") {
        eprintln!("skipped: no Docker running Linux containers");
        return;
    }
    let dockerfile = "FROM debian:trixie-slim\n\
        RUN apt-get update && apt-get install -y --no-install-recommends openssh-server \
          && rm -rf /var/lib/apt/lists/* && mkdir -p /run/sshd && useradd -m -s /bin/sh admin\n";
    let tag = format!("veltrix-test-sshd-install:{}", std::process::id());
    docker(&["build", "-q", "-t", &tag, "-"], Some(dockerfile)).expect("the sshd image builds");
    let mut pw_bytes = [0u8; 18];
    crate::ipc::secret::os_random(&mut pw_bytes).unwrap();
    let pw: String = pw_bytes.iter().map(|b| format!("{b:02x}")).collect();
    let env = format!("PW={pw}");
    let container = docker(
        &["run", "-d", "-p", "127.0.0.1::22", "-e", &env, &tag, "sh", "-c",
          "echo \"admin:$PW\" | chpasswd && ssh-keygen -A && exec /usr/sbin/sshd -D -e -o PasswordAuthentication=yes"],
        None,
    )
    .expect("the sshd container starts");
    let _cleanup = Cleanup {
        container: container.clone(),
        image: tag,
    };
    let out = docker(&["port", &container, "22/tcp"], None).unwrap();
    let port: u16 = out
        .lines()
        .next()
        .unwrap()
        .rsplit(':')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    for _ in 0..50 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
            && docker(
                &[
                    "exec",
                    &container,
                    "test",
                    "-f",
                    "/etc/ssh/ssh_host_ed25519_key.pub",
                ],
                None,
            )
            .is_some()
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;

    let s = setup("serverkeys-real").await;
    let server = add_server(&s.db, 1, port, Some("admin")).await;
    let probe = crate::ssh::probe("127.0.0.1", port).await.unwrap();
    crate::hostkeys::pin(
        &s.db,
        server.id,
        &probe,
        [9; 16],
        crate::hostkeys::How::Confirmed,
    )
    .await
    .unwrap();
    let stored = store(
        &s.db,
        &s.vault,
        &server,
        &generate().unwrap(),
        "server.key.generate",
        false,
        [9; 16],
    )
    .await
    .unwrap();

    // A wrong password: refused.
    let e = install(
        &s.db,
        &s.vault,
        &server,
        SecretString::from("wrong".to_owned()),
    )
    .await
    .unwrap_err();
    assert_eq!(e.data["code"], "SSH_AUTH_FAILED");
    // The right one: added, then proven with the key.
    let r = install(&s.db, &s.vault, &server, SecretString::from(pw.clone()))
        .await
        .unwrap();
    assert_eq!(
        r,
        json!({ "installed": true, "already_present": false, "verified": true, "user": "admin" })
    );
    let keys = docker(
        &[
            "exec",
            &container,
            "cat",
            "/home/admin/.ssh/authorized_keys",
        ],
        None,
    )
    .unwrap();
    assert_eq!(keys, stored.public_key);
    let modes = docker(
        &[
            "exec",
            &container,
            "stat",
            "-c",
            "%a",
            "/home/admin/.ssh",
            "/home/admin/.ssh/authorized_keys",
        ],
        None,
    )
    .unwrap();
    assert_eq!(modes.split_whitespace().collect::<Vec<_>>(), ["700", "600"]);
    // Again: already there, not duplicated.
    let r = install(&s.db, &s.vault, &server, SecretString::from(pw.clone()))
        .await
        .unwrap();
    assert_eq!(r["already_present"], true);
    let keys = docker(
        &[
            "exec",
            &container,
            "cat",
            "/home/admin/.ssh/authorized_keys",
        ],
        None,
    )
    .unwrap();
    assert_eq!(keys.lines().count(), 1);
    // The audit never holds the password.
    let data: Vec<String> =
        s.db.read(|c| {
            let mut st = c.prepare("SELECT data FROM audit_logs")?;
            let rows = st
                .query_map([], |r| r.get(0))?
                .filter_map(Result::ok)
                .collect();
            Ok(rows)
        })
        .await
        .unwrap();
    assert!(data.iter().all(|d| !d.contains(&pw)));
    assert!(data.iter().any(|d| d.contains("\"verified\":true")));
}
