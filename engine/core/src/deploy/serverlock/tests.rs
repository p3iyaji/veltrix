use std::time::Duration;

use super::*;
use crate::remote;
use crate::ssh::testing::{Cleanup, docker};

pub(crate) const ROOT: &str = "/srv/veltrix/shop/staging";

fn dep(id: [u8; 16]) -> Deployment {
    Deployment {
        id,
        project: [9; 16],
        slug: "shop".into(),
        environment: "staging".into(),
        environment_id: [5; 16],
        env_kind: "staging".into(),
        server: Some([1; 16]),
        release: [30; 16],
        rid: "20261230-101500-aaaaaaaa".into(),
        digest: format!("sha256:{}", "d".repeat(64)),
        platform: "linux/amd64".into(),
        method: "compose".into(),
        app_root: ROOT.into(),
    }
}

fn me() -> Holder {
    Holder {
        machine_label: "test-mbp".into(),
        machine_id: "sha256:0123".into(),
        os_user: "ada".into(),
    }
}

fn lock(id: &str, expires: i64) -> String {
    format!(
        r#"{{"version":1,"deployment_id":"{id}","project":"shop","environment":"staging","holder":{{"machine_label":"other-mbp","machine_id":"sha256:9","os_user":"bo"}},"veltrix_version":"0.1.0","step":"transferring","acquired_at":10,"refreshed_at":20,"expires_at":{expires}}}"#
    )
}

#[test]
fn the_content_is_the_lock_file_without_its_times() {
    let id = [0xab; 16];
    let body = content(&dep(id), &me(), "locking");
    assert!(!body.ends_with('}'), "{body}");
    // The remote actions find a lock by this exact text.
    assert!(
        body.contains(&format!("\"deployment_id\":\"{}\"", uuid_string(&id))),
        "{body}"
    );
    let full = format!("{body},\"acquired_at\":1,\"refreshed_at\":2,\"expires_at\":3}}");
    let l: LockFile = serde_json::from_str(&full).unwrap();
    assert_eq!(l.version, 1);
    assert_eq!(l.deployment_id, uuid_string(&id));
    assert_eq!(
        (l.project.as_str(), l.environment.as_str()),
        ("shop", "staging")
    );
    assert_eq!(l.holder, me());
    assert_eq!(l.step, "locking");
    assert_eq!(l.veltrix_version, crate::ENGINE_VERSION);
    assert_eq!((l.acquired_at, l.refreshed_at, l.expires_at), (1, 2, 3));
}

#[test]
fn reads_are_parsed_and_classified_by_server_time() {
    assert_eq!(parse_read("1767000000\n").unwrap(), (1_767_000_000, None));
    let ours = uuid_string(&[1; 16]);
    let theirs = uuid_string(&[2; 16]);
    let out = format!("1767000000\n{}\n", lock(&theirs, 1_767_000_000));
    let (now, raw) = parse_read(&out).unwrap();
    assert_eq!(now, 1_767_000_000);
    assert!(parse_read("not a time\n").is_err());

    assert_eq!(classify(now, None, &ours), Seen::Free);
    // Expired only after `expires_at`, by the server's clock.
    assert!(
        matches!(classify(now, raw.as_deref(), &ours), Seen::Fresh(l) if l.holder.machine_label == "other-mbp")
    );
    assert!(matches!(
        classify(now + 1, raw.as_deref(), &ours),
        Seen::Stale(_)
    ));
    assert!(matches!(
        classify(now + 1, raw.as_deref(), &theirs),
        Seen::Ours(_)
    ));
    assert!(matches!(classify(now, Some("{oops"), &ours), Seen::Unreadable(r) if r == "{oops"));
}

#[test]
fn the_timings_are_the_specified_ones() {
    let t = Timing::default();
    assert_eq!(t.ttl, 600);
    assert_eq!(t.refresh, Duration::from_secs(120));
    assert_eq!(t.poll, Duration::from_secs(30));
    assert_eq!(t.wait, Duration::from_secs(15 * 60));
}

#[tokio::test]
async fn the_holder_is_this_machine_without_hardware_ids() {
    let t = crate::test_support::TempDir::new("lock-holder");
    let db = Database::open(t.path()).unwrap();
    let h = holder(&db).await;
    assert!(!h.machine_label.is_empty());
    assert!(!h.os_user.is_empty());
    // A hash of the engine's random install ID, the same every time.
    assert!(h.machine_id.starts_with("sha256:"), "{h:?}");
    assert_eq!(holder(&db).await.machine_id, h.machine_id);
}

#[test]
fn the_lock_actions_stay_under_the_app_root() {
    let roots = vec![ROOT.to_owned()];
    let id = uuid_string(&[1; 16]);
    let ok = |name: &str, p: Value| {
        remote::argv(remote::find(name).unwrap(), p.as_object().unwrap(), &roots)
    };
    assert!(ok("lock.read", json!({ "root": ROOT })).is_ok());
    assert!(
        ok(
            "lock.acquire",
            json!({ "root": ROOT, "id": id, "ttl": 600 })
        )
        .is_ok()
    );
    assert!(
        ok(
            "lock.acquire",
            json!({ "root": "/srv/veltrix/other", "id": id, "ttl": 600 })
        )
        .is_err()
    );
    assert!(
        ok(
            "lock.acquire",
            json!({ "root": ROOT, "id": "../x", "ttl": 600 })
        )
        .is_err()
    );
    assert!(ok("lock.acquire", json!({ "root": ROOT, "id": id, "ttl": 0 })).is_err());
    assert!(
        ok(
            "lock.refresh",
            json!({ "root": ROOT, "id": id, "ttl": 600, "acquired": 5 })
        )
        .is_ok()
    );
    assert!(ok("lock.release", json!({ "root": ROOT, "id": id })).is_ok());
    assert!(
        ok(
            "lock.take_over",
            json!({ "root": ROOT, "id": id, "expires": 5 })
        )
        .is_ok()
    );
    assert!(
        ok(
            "lock.take_over",
            json!({ "root": ROOT, "id": id, "expires": "5; rm" })
        )
        .is_err()
    );
    // Changes need an approved deployment; none of them uses sudo.
    for name in [
        "lock.acquire",
        "lock.refresh",
        "lock.release",
        "lock.take_over",
    ] {
        let a = remote::find(name).unwrap();
        assert_eq!(a.class, remote::Class::Change, "{name}");
        assert_eq!(a.sudo, remote::Sudo::Never, "{name}");
    }
}

/// A Debian server with sshd and the deploy user `veltrix`, for the real tests.
pub(crate) struct Sshd {
    pub container: String,
    pub port: u16,
    pub pinned: HostKeys,
    pub key: Arc<russh::keys::PrivateKey>,
    _cleanup: Cleanup,
}

impl Sshd {
    /// Runs `script` in the server as the deploy user (`$1` = `arg`).
    pub fn sh(&self, script: &str, arg: &str) -> Option<String> {
        docker(
            &[
                "exec",
                "-u",
                "veltrix",
                &self.container,
                "sh",
                "-c",
                script,
                "sh",
                arg,
            ],
            None,
        )
    }

    pub fn target(&self) -> Target {
        Target {
            host: "127.0.0.1".into(),
            port: self.port,
            user: "veltrix".into(),
        }
    }

    fn remote(&self, root: &str, id: [u8; 16]) -> Remote {
        Remote::new(
            self.target(),
            self.pinned.clone(),
            Arc::clone(&self.key),
            root.into(),
            id,
        )
    }
}

/// `None` (skipped) without Docker running Linux containers.
pub(crate) async fn sshd(name: &str) -> Option<Sshd> {
    if docker(&["info", "--format", "{{.OSType}}"], None).as_deref() != Some("linux") {
        eprintln!("skipped: no Docker running Linux containers");
        return None;
    }
    let dockerfile = "FROM debian:trixie-slim\n\
        RUN apt-get update && apt-get install -y --no-install-recommends openssh-server \
          && rm -rf /var/lib/apt/lists/* && mkdir -p /run/sshd \
          && useradd -m -s /bin/sh veltrix && install -d -o veltrix -g veltrix -m 750 /srv/veltrix\n";
    let tag = format!("veltrix-test-lock-{name}:{}", std::process::id());
    docker(&["build", "-q", "-t", &tag, "-"], Some(dockerfile)).expect("the sshd image builds");
    let key = crate::ssh::testing::key();
    let authorized = key.public_key().to_openssh().unwrap();
    let script = "mkdir -p /home/veltrix/.ssh && printf '%s\\n' \"$KEY\" > /home/veltrix/.ssh/authorized_keys \
        && chown -R veltrix /home/veltrix/.ssh && chmod 700 /home/veltrix/.ssh \
        && ssh-keygen -A && exec /usr/sbin/sshd -D -e";
    let key_env = format!("KEY={authorized}");
    let container = docker(
        &[
            "run",
            "-d",
            "-p",
            "127.0.0.1::22",
            "-e",
            &key_env,
            &tag,
            "sh",
            "-c",
            script,
        ],
        None,
    )
    .expect("the sshd container starts");
    let cleanup = Cleanup {
        container: container.clone(),
        image: tag,
    };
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
    let mut fingerprint = String::new();
    for _ in 0..100 {
        if let Some(o) = docker(
            &[
                "exec",
                &container,
                "ssh-keygen",
                "-lf",
                "/etc/ssh/ssh_host_ed25519_key.pub",
            ],
            None,
        ) {
            fingerprint = o.split_whitespace().nth(1).unwrap_or_default().to_owned();
            if crate::ssh::probe("127.0.0.1", port).await.is_ok() {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    Some(Sshd {
        container,
        port,
        pinned: HostKeys(vec![fingerprint]),
        key: Arc::new(key),
        _cleanup: cleanup,
    })
}

/// The protocol of §9.2 against a real OpenSSH server: acquire by hard link (one winner when
/// two race), 0600, refresh keeping `acquired_at`, release only our own, a stale lock taken
/// over by rename (one winner, the last 5 kept), and the old holder finding it lost.
#[tokio::test(flavor = "multi_thread")]
async fn the_lock_protocol_on_a_real_server() {
    let Some(s) = sshd("protocol").await else {
        return;
    };
    let (a, b, c, d) = ([0xa1; 16], [0xb2; 16], [0xc3; 16], [0xd4; 16]);
    let (ia, ib, ic, id) = (
        uuid_string(&a),
        uuid_string(&b),
        uuid_string(&c),
        uuid_string(&d),
    );
    let body = |x: [u8; 16], step: &str| content(&dep(x), &me(), step);
    let (mut ra, mut rb, mut rc, mut rd) = (
        s.remote(ROOT, a),
        s.remote(ROOT, b),
        s.remote(ROOT, c),
        s.remote(ROOT, d),
    );
    let dir = format!("{ROOT}/.veltrix");

    // Free, then acquired: 0600, ours; the app root made 750.
    let (now, raw) = ra.read().await.unwrap();
    assert_eq!(classify(now, raw.as_deref(), &ia), Seen::Free);
    let (won, t0) = ra.acquire(&body(a, "locking"), &ia, 600).await.unwrap();
    assert!(won);
    assert_eq!(
        s.sh("stat -c %a \"$1/deploy.lock\"", &dir).as_deref(),
        Some("600")
    );
    assert_eq!(s.sh("stat -c %a \"$1\"", ROOT).as_deref(), Some("750"));
    let (now, raw) = rb.read().await.unwrap();
    let Seen::Fresh(l) = classify(now, raw.as_deref(), &ib) else {
        panic!("{raw:?}")
    };
    assert_eq!(l.deployment_id, ia);
    assert_eq!(
        (l.acquired_at, l.refreshed_at, l.expires_at),
        (t0, t0, t0 + 600)
    );
    assert!(matches!(classify(now, raw.as_deref(), &ia), Seen::Ours(_)));

    // Held: another acquire loses and leaves no temporary file.
    assert!(!rb.acquire(&body(b, "locking"), &ib, 600).await.unwrap().0);
    assert_eq!(s.sh("ls -A \"$1\"", &dir).as_deref(), Some("deploy.lock"));

    // A refresh keeps acquired_at and names the step.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let (ok, t1) = ra
        .refresh(&body(a, "transferring"), &ia, 600, t0)
        .await
        .unwrap();
    assert!(ok);
    let (now, raw) = ra.read().await.unwrap();
    let Seen::Ours(l) = classify(now, raw.as_deref(), &ia) else {
        panic!("{raw:?}")
    };
    assert_eq!(
        (l.acquired_at, l.refreshed_at, l.expires_at),
        (t0, t1, t1 + 600)
    );
    assert!(t1 > t0);
    assert_eq!(l.step, "transferring");
    // Someone else's refresh finds it isn't theirs, and changes nothing.
    assert!(!rb.refresh(&body(b, "x"), &ib, 600, t0).await.unwrap().0);

    // Release removes only our own lock.
    assert!(!rb.release(&ib).await.unwrap());
    assert!(s.sh("test -f \"$1/deploy.lock\"", &dir).is_some());
    assert!(ra.release(&ia).await.unwrap());
    let (now, raw) = rb.read().await.unwrap();
    assert_eq!(classify(now, raw.as_deref(), &ib), Seen::Free);

    // Two acquire at once: exactly one wins.
    let (bc, bd) = (body(c, "locking"), body(d, "locking"));
    let (x, y) = tokio::join!(rc.acquire(&bc, &ic, 600), rd.acquire(&bd, &id, 600));
    let (x, y) = (x.unwrap().0, y.unwrap().0);
    assert!(x ^ y, "exactly one acquirer wins: {x} {y}");
    assert!(
        if x { rc.release(&ic) } else { rd.release(&id) }
            .await
            .unwrap()
    );

    // A stale lock: A's, with a 1-second lifetime.
    let (won, _) = ra.acquire(&body(a, "migrating"), &ia, 1).await.unwrap();
    assert!(won);
    tokio::time::sleep(Duration::from_millis(2200)).await;
    let (now, raw) = rb.read().await.unwrap();
    let Seen::Stale(l) = classify(now, raw.as_deref(), &ib) else {
        panic!("{raw:?}")
    };
    // Only that lock, as seen, is taken over.
    assert_eq!(rb.take_over(&ic, l.expires_at).await.unwrap(), "gone");
    assert_eq!(
        rb.take_over(&ia, l.expires_at + 1).await.unwrap(),
        "changed"
    );
    // Six older stale files; two take over at once: one moves it, the last 5 are kept.
    s.sh(
        "cd \"$1\" && for i in 1 2 3 4 5 6; do printf old > deploy.lock.stale-100$i && touch -d \"2026-01-0$i\" deploy.lock.stale-100$i; done",
        &dir,
    )
    .unwrap();
    let (x, y) = tokio::join!(
        rb.take_over(&ia, l.expires_at),
        rc.take_over(&ia, l.expires_at)
    );
    // The loser finds it gone (or changed, when it went between its two checks).
    let outcomes = [x.unwrap(), y.unwrap()];
    assert_eq!(
        outcomes.iter().filter(|o| *o == "moved").count(),
        1,
        "{outcomes:?}"
    );
    assert_eq!(
        s.sh("ls \"$1\" | grep -c '^deploy.lock.stale-'", &dir)
            .as_deref(),
        Some("5")
    );
    assert_eq!(
        s.sh(
            "grep -l \"$1\" /srv/veltrix/shop/staging/.veltrix/deploy.lock.stale-* | wc -l",
            &ia
        )
        .as_deref(),
        Some("1"),
        "the taken-over lock is kept as evidence"
    );
    // Then acquired as usual; the old holder finds it lost and can't remove it.
    assert!(rb.acquire(&body(b, "locking"), &ib, 600).await.unwrap().0);
    assert!(
        !ra.refresh(&body(a, "migrating"), &ia, 1, t0)
            .await
            .unwrap()
            .0
    );
    assert!(!ra.release(&ia).await.unwrap());
    // A fresh lock isn't taken over.
    let (now, raw) = rc.read().await.unwrap();
    let Seen::Fresh(l) = classify(now, raw.as_deref(), &ic) else {
        panic!("{raw:?}")
    };
    assert_eq!(rc.take_over(&ib, l.expires_at).await.unwrap(), "fresh");
    assert!(rb.release(&ib).await.unwrap());

    // A takeover, a refresh and a release that start while the lock is being replaced wait for
    // it, then leave the new one alone.
    let theirs = format!(
        "{},\"acquired_at\":1,\"refreshed_at\":1,\"expires_at\":9999999999}}",
        body(b, "locking")
    );
    for what in ["take_over", "refresh", "release"] {
        assert!(
            ra.acquire(&body(a, "migrating"), &ia, 1).await.unwrap().0,
            "{what}"
        );
        tokio::time::sleep(Duration::from_millis(2200)).await;
        let (_, raw) = rc.read().await.unwrap();
        let l: LockFile = serde_json::from_str(&raw.unwrap()).unwrap();
        // In the background in the container; `held` says the guard is taken.
        s.sh(
            "cd /srv/veltrix/shop/staging/.veltrix && rm -f held && { (exec 9>deploy.lock.guard; flock 9; touch held; sleep 2; \
             printf '%s' \"$1\" > new; mv -f new deploy.lock) >/dev/null 2>&1 & } && while [ ! -e held ]; do sleep 0.1; done",
            &theirs,
        )
        .unwrap();
        let unchanged = match what {
            "take_over" => rc.take_over(&ia, l.expires_at).await.unwrap() == "gone",
            "refresh" => {
                !ra.refresh(&body(a, "migrating"), &ia, 600, t0)
                    .await
                    .unwrap()
                    .0
            }
            _ => !ra.release(&ia).await.unwrap(),
        };
        assert!(unchanged, "{what} acted on a lock that was replaced");
        let (now, raw) = rb.read().await.unwrap();
        assert!(
            matches!(classify(now, raw.as_deref(), &ib), Seen::Ours(_)),
            "{what}: {raw:?}"
        );
        assert!(rb.release(&ib).await.unwrap(), "{what}");
    }

    // An empty lock file, a dangling link and a folder are in the way: none reads as free.
    for make in [
        ": > \"$1/deploy.lock\"",
        "ln -s nowhere \"$1/deploy.lock\"",
        "mkdir \"$1/deploy.lock\"",
    ] {
        s.sh(make, &dir).unwrap();
        let (now, raw) = ra.read().await.unwrap();
        assert!(
            matches!(classify(now, raw.as_deref(), &ia), Seen::Unreadable(_)),
            "{make}: {raw:?}"
        );
        s.sh("mv -T \"$1/deploy.lock\" \"$1/aside.$(date +%N)\"", &dir)
            .unwrap();
    }
}
