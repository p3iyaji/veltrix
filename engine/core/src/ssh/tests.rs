use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

use russh::server::{self, Msg, Session};
use russh::{Channel, ChannelId};

fn key(alg: Algorithm) -> PrivateKey {
    PrivateKey::random(&mut rand::rng(), alg).unwrap()
}

/// What the test server counts.
#[derive(Default)]
struct Counts {
    connections: AtomicUsize,
    auth_attempts: AtomicUsize,
}

/// A test server: accepts `allowed`; `exec` answers by the command line it gets: `'exit' 'N'`
/// exits with N, `'fail'` writes to stderr and exits 3, `'cat'` echoes stdin, anything else is
/// echoed back as stdout so quoting can be checked byte for byte.
#[derive(Clone)]
struct TestServer {
    allowed: PublicKey,
    counts: Arc<Counts>,
    command: Arc<Mutex<HashMap<ChannelId, Vec<u8>>>>,
    stdin: Arc<Mutex<HashMap<ChannelId, Vec<u8>>>>,
}

impl server::Handler for TestServer {
    type Error = russh::Error;

    async fn auth_publickey(
        &mut self,
        _: &str,
        key: server::VerifiedPublicKey<'_>,
    ) -> Result<server::Auth, Self::Error> {
        self.counts.auth_attempts.fetch_add(1, Ordering::SeqCst);
        Ok(if key.public_key.key_data() == self.allowed.key_data() {
            server::Auth::Accept
        } else {
            server::Auth::reject()
        })
    }

    async fn auth_publickey_offered(
        &mut self,
        _: &str,
        _: server::PublicKeyOffer<'_>,
    ) -> Result<server::Auth, Self::Error> {
        self.counts.auth_attempts.fetch_add(1, Ordering::SeqCst);
        Ok(server::Auth::Accept)
    }

    async fn channel_open_session(
        &mut self,
        _: Channel<Msg>,
        reply: server::ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.channel_success(channel)?;
        self.command.lock().unwrap().insert(channel, data.to_vec());
        Ok(())
    }

    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        self.stdin
            .lock()
            .unwrap()
            .entry(channel)
            .or_default()
            .extend_from_slice(data);
        Ok(())
    }

    async fn channel_eof(
        &mut self,
        channel: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let command = self
            .command
            .lock()
            .unwrap()
            .remove(&channel)
            .unwrap_or_default();
        let stdin = self
            .stdin
            .lock()
            .unwrap()
            .remove(&channel)
            .unwrap_or_default();
        let text = String::from_utf8_lossy(&command).into_owned();
        let status = if let Some(code) = text
            .strip_prefix("'exit' '")
            .and_then(|r| r.strip_suffix('\''))
        {
            code.parse().unwrap_or(255)
        } else if text == "'fail'" {
            session.extended_data(channel, 1, b"oops\n".to_vec())?;
            3
        } else if text == "'cat'" {
            session.data(channel, stdin)?;
            0
        } else {
            session.data(channel, command)?;
            0
        };
        session.exit_status_request(channel, status)?;
        session.eof(channel)?;
        session.close(channel)?;
        Ok(())
    }
}

/// Serves `host_key` on a local port until the test ends; the server accepts `allowed`.
async fn serve(
    host_key: PrivateKey,
    allowed: PublicKey,
    host_algorithms: Option<Vec<Algorithm>>,
) -> (Target, Arc<Counts>) {
    let mut config = server::Config::default();
    config.inactivity_timeout = None;
    config.auth_rejection_time = Duration::from_millis(10);
    config.auth_rejection_time_initial = Some(Duration::from_millis(0));
    config.keys.push(host_key);
    if let Some(algs) = host_algorithms {
        config.preferred.key = Cow::Owned(algs);
    }
    let config = Arc::new(config);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let counts = Arc::new(Counts::default());
    let handler = TestServer {
        allowed,
        counts: Arc::clone(&counts),
        command: Arc::default(),
        stdin: Arc::default(),
    };
    let c = Arc::clone(&counts);
    tokio::spawn(async move {
        loop {
            let Ok((socket, _)) = listener.accept().await else {
                return;
            };
            c.connections.fetch_add(1, Ordering::SeqCst);
            let (config, h) = (Arc::clone(&config), handler.clone());
            tokio::spawn(async move {
                if let Ok(session) = server::run_stream(config, socket, h).await {
                    let _ = session.await;
                }
            });
        }
    });
    (
        Target {
            host: "127.0.0.1".into(),
            port,
            user: "deploy".into(),
        },
        counts,
    )
}

#[test]
fn the_configuration() {
    let c = config();
    assert_eq!(c.keepalive_interval, Some(Duration::from_secs(30)));
    assert_eq!(c.keepalive_max, 3);
    let names: Vec<&str> = c.preferred.key.iter().map(|a| a.as_str()).collect();
    assert_eq!(
        names,
        [
            "ssh-ed25519",
            "ecdsa-sha2-nistp256",
            "rsa-sha2-512",
            "rsa-sha2-256"
        ]
    );
    // No SHA-1 anywhere in what's offered.
    assert!(!names.contains(&"ssh-rsa"));
    assert!(c.preferred.mac.iter().all(|m| !m.as_ref().contains("sha1")));
    let kex: Vec<&str> = c.preferred.kex.iter().map(|k| k.as_ref()).collect();
    assert_eq!(kex[0], "mlkem768x25519-sha256", "{kex:?}");
    assert!(kex.contains(&"curve25519-sha256"));
    assert!(
        kex.iter().all(|k| !k.contains("diffie-hellman-group")),
        "{kex:?}"
    );
    assert_eq!(POOL_MAX, 2);
    assert_eq!(IDLE_CLOSE, Duration::from_secs(300));
}

#[test]
fn arguments_are_quoted_for_the_shell() {
    assert_eq!(quote("plain"), "'plain'");
    assert_eq!(quote("it's"), r"'it'\''s'");
    assert_eq!(command_line(&["docker", "load"]), "'docker' 'load'");
}

#[tokio::test]
async fn an_unknown_or_changed_host_key_is_refused_before_authentication() {
    let host = key(Algorithm::Ed25519);
    let fingerprint = host.public_key().fingerprint(HashAlg::Sha256).to_string();
    let user = key(Algorithm::Ed25519);
    let (target, counts) = serve(host, user.public_key().clone(), None).await;
    let user = Arc::new(user);

    // Nothing pinned: the key's type and fingerprint, for the trust dialog.
    match connect(&target, &HostKeys::default(), Arc::clone(&user)).await {
        Err(SshError::HostKeyUnknown(k)) => {
            assert_eq!(k.fingerprint, fingerprint);
            assert_eq!(
                (k.key_type.as_str(), k.algorithm.as_str()),
                ("Ed25519", "ssh-ed25519")
            );
        }
        other => panic!("{other:?}"),
    }
    // Another key pinned.
    let other = key(Algorithm::Ed25519)
        .public_key()
        .fingerprint(HashAlg::Sha256)
        .to_string();
    match connect(&target, &HostKeys(vec![other.clone()]), Arc::clone(&user)).await {
        Err(SshError::HostKeyChanged { presented, pinned }) => {
            assert_eq!(presented.fingerprint, fingerprint);
            assert_eq!(pinned, [other]);
        }
        other => panic!("{other:?}"),
    }
    // No credential was ever offered.
    assert_eq!(counts.auth_attempts.load(Ordering::SeqCst), 0);
    let e: RpcError =
        SshError::HostKeyUnknown(ServerKey::of(&key(Algorithm::Ed25519).public_key().clone()))
            .into();
    assert_eq!(e.data["code"], "SSH_HOSTKEY_UNKNOWN");
    assert!(
        e.data["details"]["fingerprint"]
            .as_str()
            .unwrap()
            .starts_with("SHA256:")
    );
}

#[tokio::test]
async fn a_pinned_server_runs_commands_exactly() {
    let host = key(Algorithm::Ed25519);
    let pinned = HostKeys(vec![
        host.public_key().fingerprint(HashAlg::Sha256).to_string(),
    ]);
    let user = key(Algorithm::Ed25519);
    let (target, _) = serve(host, user.public_key().clone(), None).await;
    let c = connect(&target, &pinned, Arc::new(user)).await.unwrap();
    // Hybrid post-quantum key exchange with the ring backend.
    assert_eq!(c.negotiated.kex, "mlkem768x25519-sha256");
    assert_eq!(c.negotiated.host_key, "ssh-ed25519");
    assert!(!c.negotiated.mac.contains("sha1"));

    // A hostile argument arrives as one quoted word, byte for byte.
    let hostile = "it's a \"test\" $(id) `uname` ; rm -rf / && echo *";
    let out = c.exec(&["echo", hostile], None).await.unwrap();
    assert_eq!(out.status, Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        command_line(&["echo", hostile])
    );
    // Exit status and stderr, kept apart.
    let out = c.exec(&["exit", "7"], None).await.unwrap();
    assert_eq!(out.status, Some(7));
    let out = c.exec(&["fail"], None).await.unwrap();
    assert_eq!(
        (out.status, out.stdout.as_slice(), out.stderr.as_slice()),
        (Some(3), &b""[..], &b"oops\n"[..])
    );
    // Stdin.
    let out = c.exec(&["cat"], Some(b"file contents\n")).await.unwrap();
    assert_eq!(out.stdout, b"file contents\n");
    c.close().await;
}

#[tokio::test]
async fn key_types_and_refused_algorithms() {
    let user = key(Algorithm::Ed25519);
    // ECDSA P-256 host key.
    let host = key(Algorithm::Ecdsa {
        curve: EcdsaCurve::NistP256,
    });
    let pinned = HostKeys(vec![
        host.public_key().fingerprint(HashAlg::Sha256).to_string(),
    ]);
    let (target, _) = serve(host, user.public_key().clone(), None).await;
    let c = connect(&target, &pinned, Arc::new(user.clone()))
        .await
        .unwrap();
    assert_eq!(c.server_key.key_type, "ECDSA P-256");
    c.close().await;

    // RSA host key: signatures with SHA-2, never ssh-rsa.
    let host = key(Algorithm::Rsa { hash: None });
    let pinned = HostKeys(vec![
        host.public_key().fingerprint(HashAlg::Sha256).to_string(),
    ]);
    let (target, _) = serve(host.clone(), user.public_key().clone(), None).await;
    let c = connect(&target, &pinned, Arc::new(user.clone()))
        .await
        .unwrap();
    assert_eq!(c.negotiated.host_key, "rsa-sha2-512");
    assert!(
        c.server_key.key_type.starts_with("RSA "),
        "{}",
        c.server_key.key_type
    );
    // The key's own algorithm is ssh-rsa even with SHA-2 signatures (§10.3).
    assert_eq!(c.server_key.algorithm, "ssh-rsa");
    c.close().await;

    // A server that only signs with ssh-rsa (SHA-1): no common algorithm, refused.
    let (target, counts) = serve(
        host,
        user.public_key().clone(),
        Some(vec![Algorithm::Rsa { hash: None }]),
    )
    .await;
    assert!(matches!(
        connect(&target, &pinned, Arc::new(user.clone())).await,
        Err(SshError::Unreachable(_))
    ));
    assert_eq!(counts.auth_attempts.load(Ordering::SeqCst), 0);

    // A key the server doesn't accept.
    let host = key(Algorithm::Ed25519);
    let pinned = HostKeys(vec![
        host.public_key().fingerprint(HashAlg::Sha256).to_string(),
    ]);
    let (target, _) = serve(host, key(Algorithm::Ed25519).public_key().clone(), None).await;
    assert_eq!(
        connect(&target, &pinned, Arc::new(user)).await.unwrap_err(),
        SshError::AuthFailed
    );
}

#[tokio::test]
async fn the_pool_limits_reuses_closes_idle_and_audits() {
    let host = key(Algorithm::Ed25519);
    let pinned = HostKeys(vec![
        host.public_key().fingerprint(HashAlg::Sha256).to_string(),
    ]);
    let user = Arc::new(key(Algorithm::Ed25519));
    let (target, counts) = serve(host, user.public_key().clone(), None).await;
    let t = crate::test_support::TempDir::new("ssh-pool");
    let db = Arc::new(Database::open(t.path()).unwrap());
    let pool = Pool::with_idle_close(Some(Arc::clone(&db)), Duration::from_millis(300));
    let server = [7; 16];
    let open = || connect(&target, &pinned, Arc::clone(&user));

    let a = pool.get(server, "inspect", open).await.unwrap();
    let b = pool.get(server, "inspect", open).await.unwrap();
    assert_eq!(counts.connections.load(Ordering::SeqCst), 2);
    // A third waits while two are in use.
    let third = tokio::time::timeout(
        Duration::from_millis(300),
        pool.get(server, "inspect", open),
    )
    .await;
    assert!(third.is_err(), "the pool allows only 2 per server");
    // Returned, then reused: no new connection.
    drop(a);
    assert_eq!(pool.idle(server), 1);
    let c = pool.get(server, "deploy", open).await.unwrap();
    assert_eq!(counts.connections.load(Ordering::SeqCst), 2);
    assert_eq!(c.exec(&["exit", "0"], None).await.unwrap().status, Some(0));
    drop((b, c));
    assert_eq!(pool.idle(server), 2);
    // Closed after the idle limit.
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(pool.reap().await, 2);
    assert_eq!(pool.idle(server), 0);

    // Each new connection is audited with the server's ID and purpose, not its address.
    let rows: Vec<(String, Vec<u8>, String)> = db
        .read(|c| {
            let mut st =
                c.prepare("SELECT action, subject_id, data FROM audit_logs ORDER BY seq")?;
            let rows = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .filter_map(Result::ok)
                .collect();
            Ok(rows)
        })
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|(a, s, _)| a == "ssh.connect" && s.as_slice() == server)
    );
    assert!(
        rows.iter().all(|(_, _, d)| !d.contains("127.0.0.1")),
        "{rows:?}"
    );
    assert!(rows[0].2.contains("\"purpose\":\"inspect\""));
}

/// Runs `docker` with `args`; `None` when it isn't there or fails.
fn docker(args: &[&str], stdin: Option<&str>) -> Option<String> {
    use std::io::Write;
    let mut cmd = std::process::Command::new("docker");
    cmd.args(args)
        .stdin(if stdin.is_some() {
            std::process::Stdio::piped()
        } else {
            std::process::Stdio::null()
        })
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn().ok()?;
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        pipe.write_all(text.as_bytes()).ok()?;
    }
    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        eprintln!("docker {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// Removes the container and image when the test ends, however it ends.
struct Cleanup {
    container: String,
    image: String,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = docker(&["rm", "-f", &self.container], None);
        let _ = docker(&["rmi", &self.image], None);
    }
}

/// The distribution's own OpenSSH (Debian 13, OpenSSH 10.0) in a container, on Docker Desktop
/// and Linux CI; skipped where Docker isn't available (§10.3, spike S3).
#[tokio::test(flavor = "multi_thread")]
async fn a_real_openssh_server() {
    // Linux containers only (GitHub's Windows runners have a Windows-containers daemon).
    if docker(&["info", "--format", "{{.OSType}}"], None).as_deref() != Some("linux") {
        eprintln!("skipped: no Docker running Linux containers");
        return;
    }
    let dockerfile = "FROM debian:trixie-slim\n\
        RUN apt-get update && apt-get install -y --no-install-recommends openssh-server \
          && rm -rf /var/lib/apt/lists/* && mkdir -p /run/sshd && useradd -m -s /bin/sh deploy\n";
    let tag = format!("veltrix-test-sshd:{}", std::process::id());
    docker(&["build", "-q", "-t", &tag, "-"], Some(dockerfile)).expect("the sshd image builds");
    let user = key(Algorithm::Ed25519);
    let authorized = user.public_key().to_openssh().unwrap();
    let script = "mkdir -p /home/deploy/.ssh && printf '%s\\n' \"$KEY\" > /home/deploy/.ssh/authorized_keys \
        && chown -R deploy /home/deploy/.ssh && chmod 700 /home/deploy/.ssh && chmod 600 /home/deploy/.ssh/authorized_keys \
        && ssh-keygen -A && /usr/sbin/sshd -p 2222 -o HostKeyAlgorithms=ssh-rsa -o HostKey=/etc/ssh/ssh_host_rsa_key \
        && exec /usr/sbin/sshd -D -e";
    let env = format!("KEY={authorized}");
    let container = docker(
        &[
            "run",
            "-d",
            "-p",
            "127.0.0.1::22",
            "-p",
            "127.0.0.1::2222",
            "-e",
            &env,
            &tag,
            "sh",
            "-c",
            script,
        ],
        None,
    )
    .expect("the sshd container starts");
    let _cleanup = Cleanup {
        container: container.clone(),
        image: tag.clone(),
    };
    let port = |inner: &str| -> u16 {
        let out = docker(&["port", &container, inner], None).unwrap();
        out.lines()
            .next()
            .unwrap()
            .rsplit(':')
            .next()
            .unwrap()
            .parse()
            .unwrap()
    };
    let (main, rsa_only) = (port("22/tcp"), port("2222/tcp"));
    // sshd takes a moment to listen; its Ed25519 key, as ssh-keygen prints it.
    let mut fingerprint = String::new();
    for _ in 0..50 {
        if let Some(out) = docker(
            &[
                "exec",
                &container,
                "ssh-keygen",
                "-lf",
                "/etc/ssh/ssh_host_ed25519_key.pub",
            ],
            None,
        ) {
            fingerprint = out.split_whitespace().nth(1).unwrap_or_default().to_owned();
            if std::net::TcpStream::connect(("127.0.0.1", main)).is_ok() {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(fingerprint.starts_with("SHA256:"), "{fingerprint}");
    let target = Target {
        host: "127.0.0.1".into(),
        port: main,
        user: "deploy".into(),
    };
    let user = Arc::new(user);

    // First contact: the key ssh-keygen reports, and no authentication yet.
    match connect(&target, &HostKeys::default(), Arc::clone(&user)).await {
        Err(SshError::HostKeyUnknown(k)) => {
            assert_eq!(k.fingerprint, fingerprint);
            assert_eq!(k.key_type, "Ed25519");
        }
        other => panic!("{other:?}"),
    }
    // A probe sees the same key and the algorithm, with no credential (E25-02).
    let p = probe("127.0.0.1", main).await.unwrap();
    assert_eq!(
        (p.key.fingerprint.as_str(), p.negotiated.host_key.as_str()),
        (fingerprint.as_str(), "ssh-ed25519")
    );
    assert!(p.openssh.starts_with("ssh-ed25519 "));
    // Pinned: hybrid post-quantum key exchange with OpenSSH 10, then exact commands.
    let c = connect(
        &target,
        &HostKeys(vec![fingerprint.clone()]),
        Arc::clone(&user),
    )
    .await
    .unwrap();
    assert_eq!(c.negotiated.kex, "mlkem768x25519-sha256");
    assert_eq!(c.negotiated.host_key, "ssh-ed25519");
    let out = c.exec(&["id", "-un"], None).await.unwrap();
    assert_eq!(
        (out.status, String::from_utf8_lossy(&out.stdout).trim()),
        (Some(0), "deploy")
    );
    let hostile = "it's a \"test\" $(id) `uname` ; rm -rf / && echo *";
    let out = c.exec(&["printf", "%s", hostile], None).await.unwrap();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), hostile);
    let out = c
        .exec(&["sh", "-c", "echo bad >&2; exit 5"], None)
        .await
        .unwrap();
    assert_eq!(
        (out.status, out.stderr.as_slice()),
        (Some(5), &b"bad\n"[..])
    );
    let out = c.exec(&["cat"], Some(b"through stdin")).await.unwrap();
    assert_eq!(out.stdout, b"through stdin");
    c.close().await;

    // An sshd that only offers ssh-rsa (SHA-1) host keys: never negotiated.
    let rsa_target = Target {
        port: rsa_only,
        ..target
    };
    let refused = connect(&rsa_target, &HostKeys(vec![fingerprint]), user).await;
    assert!(
        matches!(refused, Err(SshError::Unreachable(_))),
        "{refused:?}"
    );
}
