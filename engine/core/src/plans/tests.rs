use super::*;
use crate::ssh::testing::{Cleanup, docker};
use crate::test_support::TempDir;

#[test]
fn templates_render_their_exact_commands() {
    let t = template("veltrix-root").unwrap();
    let steps = (t.steps)(&json!({}), &Map::new()).unwrap();
    assert_eq!(steps.len(), 1);
    let p = preview(&steps[0]).unwrap();
    assert!(p.starts_with("sudo 'sh' '-c' 'mkdir -p -- \"$1\" && chmod \"$2\" \"$1\"' 'veltrix' '/srv/veltrix' '755'"), "{p}");
    assert!(template("nope").is_none());
    let plan = Plan {
        id: [1; 16],
        server: [2; 16],
        template: "veltrix-root".into(),
        purpose: t.purpose.into(),
        inspection_hash: "h".into(),
        plan_hash: "p".into(),
        state: "proposed".into(),
        approval: None,
        steps: vec![
            json!({ "description": "Create /srv/veltrix", "privileged": true, "commands_preview": [p] }),
            json!({ "description": "Read a file", "privileged": false, "commands_preview": ["'cat' '/x'"] }),
        ],
    };
    let d = dialog("web-1", &plan);
    assert!(
        d.starts_with("Apply \"Create the folder VELTRIX keeps apps in (/srv/veltrix)\" to web-1?"),
        "{d}"
    );
    let admin = d.find("With administrator rights (sudo):").unwrap();
    let user = d.find("As the login user:").unwrap();
    assert!(
        admin < d.find("• Create /srv/veltrix").unwrap()
            && user < d.find("• Read a file").unwrap()
            && admin < user,
        "{d}"
    );
    assert!(d.contains("nothing is undone automatically"));
}

struct Setup {
    _t: TempDir,
    db: Arc<Database>,
    machines: StateMachines,
}

async fn setup(name: &str) -> Setup {
    let t = TempDir::new(name);
    let db = Arc::new(Database::open(t.path()).unwrap());
    let machines = StateMachines::new(Arc::clone(&db), None);
    db.write(|tx| tx.execute("INSERT INTO servers (id, label, host, admin_user, created_at) VALUES (?1, 'web-1', 'example.com', 'root', 't')", [[1u8; 16].as_slice()]).map(drop))
        .await
        .unwrap();
    Setup {
        _t: t,
        db,
        machines,
    }
}

fn facts() -> Value {
    json!({ "system": { "os_id": "debian", "os_version": "13", "arch": "x86_64" }, "users": {}, "docker": {}, "ports": {}, "web": {}, "databases": {}, "firewall": {}, "security": {}, "php": {}, "veltrix": {} })
}

#[tokio::test]
async fn a_plan_is_proposed_decided_once_or_expires() {
    let s = setup("plans-life").await;
    let e = create(&s.machines, &s.db, [1; 16], "veltrix-root", &Map::new())
        .await
        .unwrap_err();
    assert_eq!(e.data["code"], "SERVER_NOT_INSPECTED");
    let e = create(&s.machines, &s.db, [1; 16], "make-coffee", &Map::new())
        .await
        .unwrap_err();
    assert_eq!(e.data["code"], "CHANGE_PLAN_TEMPLATE_UNKNOWN");
    let report = crate::inspect::store(&s.db, [1; 16], None, facts())
        .await
        .unwrap();

    let p = create(&s.machines, &s.db, [1; 16], "veltrix-root", &Map::new())
        .await
        .unwrap();
    let errors = crate::validate::validate_ipc("ChangeplanCreateResult", &p);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        (p["state"].as_str(), p["approval"]["state"].as_str()),
        (Some("proposed"), Some("pending"))
    );
    assert_eq!(p["based_on_inspection_hash"], report.hash.as_str());
    assert_eq!(p["steps"][0]["privileged"], true);
    assert!(
        p["steps"][0]["commands_preview"][0]
            .as_str()
            .unwrap()
            .starts_with("sudo ")
    );
    let id = crate::ipc::secret::parse_uuid(p["plan_id"].as_str().unwrap()).unwrap();
    // The same inputs give the same plan hash.
    let again = create(&s.machines, &s.db, [1; 16], "veltrix-root", &Map::new())
        .await
        .unwrap();
    assert_eq!(again["plan_hash"], p["plan_hash"]);

    // Approved once; then it can't be decided again, and it's ready to apply.
    let p = decide(&s.machines, &s.db, id, true, Some(false))
        .await
        .unwrap();
    assert_eq!(
        (p["state"].as_str(), p["approval"]["state"].as_str()),
        (Some("approved"), Some("approved"))
    );
    assert_eq!(
        decide(&s.machines, &s.db, id, false, None)
            .await
            .unwrap_err()
            .data["code"],
        "CHANGE_PLAN_NOT_PROPOSED"
    );
    assert_eq!(
        ready(&s.machines, &s.db, id).await.unwrap().state,
        "approved"
    );

    // Rejected.
    let other = crate::ipc::secret::parse_uuid(again["plan_id"].as_str().unwrap()).unwrap();
    assert_eq!(
        decide(&s.machines, &s.db, other, false, None)
            .await
            .unwrap()["state"],
        "rejected"
    );
    assert_eq!(
        ready(&s.machines, &s.db, other).await.unwrap_err().data["code"],
        "CHANGE_PLAN_NOT_APPROVED"
    );

    // Not approved within 24 hours: expired.
    let third = create(&s.machines, &s.db, [1; 16], "veltrix-root", &Map::new())
        .await
        .unwrap();
    let approval =
        crate::ipc::secret::parse_uuid(third["approval"]["approval_id"].as_str().unwrap()).unwrap();
    s.db.write(move |tx| {
        tx.execute(
            "UPDATE approvals SET expires_at = '2000-01-01T00:00:00.000Z' WHERE id = ?1",
            [approval.as_slice()],
        )
        .map(drop)
    })
    .await
    .unwrap();
    let third_id = crate::ipc::secret::parse_uuid(third["plan_id"].as_str().unwrap()).unwrap();
    assert_eq!(
        get(&s.machines, &s.db, third_id).await.unwrap()["state"],
        "expired"
    );
    let l = list(&s.machines, &s.db, [1; 16]).await.unwrap();
    let states: Vec<&str> = l["plans"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["state"].as_str().unwrap())
        .collect();
    assert_eq!(states, ["expired", "rejected", "approved"]);
    // Steps can't be changed once stored.
    assert!(
        s.db.write(|tx| tx
            .execute("UPDATE change_plan_steps SET action = 'fs.rm'", [])
            .map(drop))
            .await
            .is_err()
    );
}

/// The whole life on OpenSSH 10 and sudo (Debian 13) in a container: apply, apply again
/// (already satisfied), invalidated when the server changed, a password sudo with the plan's
/// password and with a wrong one.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_plan_is_applied_verified_and_invalidated() {
    if docker(&["info", "--format", "{{.OSType}}"], None).as_deref() != Some("linux") {
        eprintln!("skipped: no Docker running Linux containers");
        return;
    }
    let dockerfile = "FROM debian:trixie-slim\n\
        RUN apt-get update && apt-get install -y --no-install-recommends openssh-server sudo \
          && rm -rf /var/lib/apt/lists/* && mkdir -p /run/sshd \
          && useradd -m -s /bin/sh deploy && useradd -m -s /bin/sh admin \
          && echo 'deploy ALL=(ALL) NOPASSWD: ALL' > /etc/sudoers.d/deploy \
          && echo 'admin ALL=(ALL) ALL' > /etc/sudoers.d/admin && chmod 440 /etc/sudoers.d/*\n";
    let tag = format!("veltrix-test-sshd-plans:{}", std::process::id());
    docker(&["build", "-q", "-t", &tag, "-"], Some(dockerfile)).expect("the sshd image builds");
    let key = crate::ssh::testing::key();
    let mut pw_bytes = [0u8; 18];
    crate::ipc::secret::os_random(&mut pw_bytes).unwrap();
    let pw: String = pw_bytes.iter().map(|b| format!("{b:02x}")).collect();
    let (key_env, pw_env) = (
        format!("KEY={}", key.public_key().to_openssh().unwrap()),
        format!("PW={pw}"),
    );
    let container = docker(
        &["run", "-d", "-p", "127.0.0.1::22", "-e", &key_env, "-e", &pw_env, &tag, "sh", "-c",
          "for u in deploy admin; do mkdir -p /home/$u/.ssh && printf '%s\\n' \"$KEY\" > /home/$u/.ssh/authorized_keys && chown -R $u /home/$u/.ssh && chmod 700 /home/$u/.ssh; done && echo \"admin:$PW\" | chpasswd && ssh-keygen -A && exec /usr/sbin/sshd -D -e"],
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

    let t = TempDir::new("plans-real");
    let db = Arc::new(Database::open(t.path()).unwrap());
    let machines = StateMachines::new(Arc::clone(&db), None);
    let keys = crate::vault::FileKeyStore::new(t.path().join("test-vault.key"));
    let vault =
        crate::vault::VaultState::Ready(crate::vault::Vault::open(t.path(), &keys).unwrap());
    let crate::vault::VaultState::Ready(v) = &vault else {
        unreachable!()
    };
    let probe = crate::ssh::probe("127.0.0.1", port).await.unwrap();
    for (n, user) in [(1u8, "deploy"), (2u8, "admin")] {
        let p = port;
        db.write(move |tx| {
            tx.execute(
                "INSERT INTO servers (id, label, host, port, admin_user, created_at) VALUES (?1, ?2, '127.0.0.1', ?3, ?4, 't')",
                rusqlite::params![[n; 16].as_slice(), format!("server-{n}"), p, user],
            )
            .map(drop)
        })
        .await
        .unwrap();
        let server = crate::hostkeys::server(&db, [n; 16]).await.unwrap();
        crate::serverkeys::store(&db, v, &server, &key, "server.key.import", false, [9; 16])
            .await
            .unwrap();
        crate::hostkeys::pin(
            &db,
            [n; 16],
            &probe,
            [9; 16],
            crate::hostkeys::How::Confirmed,
        )
        .await
        .unwrap();
    }
    // The apply jobs' rows (step outcomes and inspection reports point at their job).
    db.write(|tx| {
        for n in 3u8..=7 {
            tx.execute(
                "INSERT INTO jobs (id, kind, state, input_hash, input, correlation_id, created_at) VALUES (?1, 'changeplan.apply', 'running', 'h', '{}', ?1, 't')",
                [[n; 16].as_slice()],
            )?;
        }
        Ok(())
    })
    .await
    .unwrap();
    let token = crate::cancel::CancelToken::new();
    let log = |_: Stream, _: &str| {};
    let id_of = |v: &Value| crate::ipc::secret::parse_uuid(v["plan_id"].as_str().unwrap()).unwrap();

    // deploy (passwordless sudo): inspect, plan, approve, apply.
    crate::inspect::inspect(&db, &vault, [1; 16], None, &log, |_, _| {}, &token)
        .await
        .unwrap();
    let p = create(&machines, &db, [1; 16], "veltrix-root", &Map::new())
        .await
        .unwrap();
    decide(&machines, &db, id_of(&p), true, None).await.unwrap();
    let r = apply(
        &machines,
        &db,
        &vault,
        id_of(&p),
        [3; 16],
        None,
        &log,
        &token,
    )
    .await
    .unwrap();
    assert_eq!(r["state"], "applied");
    assert_eq!(
        r["steps"],
        json!([{ "key": "srv.root", "outcome": "succeeded" }])
    );
    assert_eq!(
        docker(
            &["exec", &container, "stat", "-c", "%a %U", "/srv/veltrix"],
            None
        )
        .unwrap(),
        "755 root"
    );
    let g = get(&machines, &db, id_of(&p)).await.unwrap();
    assert_eq!(
        (
            g["state"].as_str(),
            g["steps"][0]["outcome"].as_str(),
            g["approval"]["state"].as_str()
        ),
        (Some("applied"), Some("succeeded"), Some("consumed"))
    );
    // A plan can't be applied twice.
    assert_eq!(
        apply(
            &machines,
            &db,
            &vault,
            id_of(&p),
            [3; 16],
            None,
            &log,
            &token
        )
        .await
        .unwrap_err()
        .data["code"],
        "CHANGE_PLAN_NOT_APPROVED"
    );

    // A new plan after a new inspection: already satisfied.
    crate::inspect::inspect(&db, &vault, [1; 16], None, &log, |_, _| {}, &token)
        .await
        .unwrap();
    let p = create(&machines, &db, [1; 16], "veltrix-root", &Map::new())
        .await
        .unwrap();
    decide(&machines, &db, id_of(&p), true, None).await.unwrap();
    let r = apply(
        &machines,
        &db,
        &vault,
        id_of(&p),
        [4; 16],
        None,
        &log,
        &token,
    )
    .await
    .unwrap();
    assert_eq!(r["steps"][0]["outcome"], "already_satisfied");

    // The server changes after approval (a veltrix user appears): invalidated, nothing run.
    let p = create(&machines, &db, [1; 16], "veltrix-root", &Map::new())
        .await
        .unwrap();
    decide(&machines, &db, id_of(&p), true, None).await.unwrap();
    docker(&["exec", &container, "useradd", "-m", "veltrix"], None).unwrap();
    let e = apply(
        &machines,
        &db,
        &vault,
        id_of(&p),
        [5; 16],
        None,
        &log,
        &token,
    )
    .await
    .unwrap_err();
    assert_eq!(e.data["code"], "CHANGE_PLAN_INVALIDATED");
    let g = get(&machines, &db, id_of(&p)).await.unwrap();
    assert_eq!(
        (g["state"].as_str(), g["approval"]["state"].as_str()),
        (Some("invalidated"), Some("invalidated"))
    );
    assert_eq!(g["steps"][0]["outcome"], Value::Null);

    // admin: sudo asks for a password. Removed folder first, so the step has work to do.
    docker(&["exec", &container, "rmdir", "/srv/veltrix"], None).unwrap();
    crate::inspect::inspect(&db, &vault, [2; 16], None, &log, |_, _| {}, &token)
        .await
        .unwrap();
    // A wrong password: the step fails, the plan stops, the failure is recorded.
    let p = create(&machines, &db, [2; 16], "veltrix-root", &Map::new())
        .await
        .unwrap();
    decide(&machines, &db, id_of(&p), true, None).await.unwrap();
    let e = apply(
        &machines,
        &db,
        &vault,
        id_of(&p),
        [6; 16],
        Some(SecretString::from("wrong".to_owned())),
        &log,
        &token,
    )
    .await
    .unwrap_err();
    assert_eq!(e.data["code"], "REMOTE_ACTION_FAILED");
    let g = get(&machines, &db, id_of(&p)).await.unwrap();
    assert_eq!(
        (g["state"].as_str(), g["steps"][0]["outcome"].as_str()),
        (Some("failed"), Some("failed"))
    );
    assert!(docker(&["exec", &container, "test", "-e", "/srv/veltrix"], None).is_none());
    // The right one.
    crate::inspect::inspect(&db, &vault, [2; 16], None, &log, |_, _| {}, &token)
        .await
        .unwrap();
    let p = create(&machines, &db, [2; 16], "veltrix-root", &Map::new())
        .await
        .unwrap();
    decide(&machines, &db, id_of(&p), true, None).await.unwrap();
    let r = apply(
        &machines,
        &db,
        &vault,
        id_of(&p),
        [7; 16],
        Some(SecretString::from(pw.clone())),
        &log,
        &token,
    )
    .await
    .unwrap();
    assert_eq!(r["steps"][0]["outcome"], "succeeded");
    assert!(docker(&["exec", &container, "test", "-d", "/srv/veltrix"], None).is_some());
    // The password is nowhere in the database.
    let dump: Vec<String> = db
        .read(|c| {
            let mut st = c.prepare("SELECT data FROM audit_logs UNION ALL SELECT coalesce(detail, '') FROM change_plan_step_runs UNION ALL SELECT params FROM change_plan_steps")?;
            let rows = st.query_map([], |r| r.get(0))?.filter_map(Result::ok).collect();
            Ok(rows)
        })
        .await
        .unwrap();
    assert!(dump.iter().all(|d| !d.contains(&pw)));
}
