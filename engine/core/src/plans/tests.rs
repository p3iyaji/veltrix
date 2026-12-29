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
    let e = create(
        &s.machines,
        &s.db,
        None,
        [1; 16],
        "veltrix-root",
        &Map::new(),
    )
    .await
    .unwrap_err();
    assert_eq!(e.data["code"], "SERVER_NOT_INSPECTED");
    let e = create(
        &s.machines,
        &s.db,
        None,
        [1; 16],
        "make-coffee",
        &Map::new(),
    )
    .await
    .unwrap_err();
    assert_eq!(e.data["code"], "CHANGE_PLAN_TEMPLATE_UNKNOWN");
    let report = crate::inspect::store(&s.db, [1; 16], None, facts())
        .await
        .unwrap();

    let p = create(
        &s.machines,
        &s.db,
        None,
        [1; 16],
        "veltrix-root",
        &Map::new(),
    )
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
    let again = create(
        &s.machines,
        &s.db,
        None,
        [1; 16],
        "veltrix-root",
        &Map::new(),
    )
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
    let third = create(
        &s.machines,
        &s.db,
        None,
        [1; 16],
        "veltrix-root",
        &Map::new(),
    )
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
    let p = create(&machines, &db, None, [1; 16], "veltrix-root", &Map::new())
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
    let p = create(&machines, &db, None, [1; 16], "veltrix-root", &Map::new())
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
    let p = create(&machines, &db, None, [1; 16], "veltrix-root", &Map::new())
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
    let p = create(&machines, &db, None, [2; 16], "veltrix-root", &Map::new())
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
    let p = create(&machines, &db, None, [2; 16], "veltrix-root", &Map::new())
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

// ---- bootstrap (E26-03) ----

fn bootstrap_params() -> Map<String, Value> {
    let key = crate::ssh::testing::key();
    let public = key.public_key().to_openssh().unwrap();
    let public: String = public.split(' ').take(2).collect::<Vec<_>>().join(" ");
    let mut p = Map::new();
    p.insert("user".into(), json!("veltrix"));
    p.insert("key".into(), json!(public));
    p
}

#[test]
fn bootstrap_creates_the_deploy_user_and_proves_it() {
    let t = template("bootstrap").unwrap();
    assert!(t.deploy_key);
    let params = bootstrap_params();
    let key = params["key"].as_str().unwrap().to_owned();

    // No Docker yet: no docker group step.
    let steps = (t.steps)(&json!({ "docker": { "installed": false } }), &params).unwrap();
    let keys: Vec<_> = steps.iter().map(|s| s.key).collect();
    assert_eq!(keys, ["user.create", "user.key", "srv.owned", "user.login"]);
    let previews: Vec<String> = steps.iter().map(|s| preview(s).unwrap()).collect();
    assert_eq!(
        previews[0],
        "sudo 'useradd' '--create-home' '--user-group' '--shell' '/bin/bash' '--' 'veltrix'"
    );
    assert!(
        previews[1].starts_with("sudo 'sh' '-c' 'set -e;"),
        "{}",
        previews[1]
    );
    assert!(
        previews[1].ends_with(&format!("'veltrix' 'veltrix' '{key}'")),
        "{}",
        previews[1]
    );
    assert!(
        previews[2].ends_with("'veltrix' '/srv/veltrix' 'veltrix' '750'"),
        "{}",
        previews[2]
    );
    assert_eq!(
        previews[3],
        "ssh veltrix@<server> true   # with the deploy key"
    );
    assert!(
        steps[..3]
            .iter()
            .all(|s| s.privileged && s.verify.is_some())
    );
    assert!(!steps[3].privileged);

    // A Docker host: the docker group too, disclosed and high risk.
    let steps = (t.steps)(&json!({ "docker": { "installed": true } }), &params).unwrap();
    let docker = steps.iter().find(|s| s.key == "user.docker").unwrap();
    assert_eq!(docker.risk, "high");
    assert!(
        docker.description.contains("effectively root"),
        "{}",
        docker.description
    );
    assert_eq!(
        preview(docker).unwrap(),
        "sudo 'sh' '-c' 'usermod -aG \"$2\" -- \"$1\"' 'veltrix' 'veltrix' 'docker'"
    );
    assert_eq!(
        steps.last().unwrap().key,
        "user.login",
        "the proof comes last"
    );

    // The dialog puts the proof under the deploy user, not the login user.
    let plan = Plan {
        id: [1; 16],
        server: [2; 16],
        template: "bootstrap".into(),
        purpose: t.purpose.into(),
        inspection_hash: "h".into(),
        plan_hash: "p".into(),
        state: "proposed".into(),
        approval: None,
        steps: steps
            .iter()
            .map(|s| json!({ "description": s.description, "action": s.action, "privileged": s.privileged, "commands_preview": [preview(s).unwrap()] }))
            .collect(),
    };
    let d = dialog("web-1", &plan);
    assert!(!d.contains("As the login user:"), "{d}");
    assert!(
        d.find("Then, as the deploy user:").unwrap() > d.find("With administrator rights").unwrap()
    );
}

#[test]
fn the_deploy_key_param_takes_only_a_public_key() {
    let params = bootstrap_params();
    let good = params["key"].as_str().unwrap();
    assert!(crate::remote::ssh_public_key_ok(good));
    for bad in [
        format!("{good} comment"),
        format!("{good}\nssh-ed25519 AAAA"),
        format!("{good}; rm -rf /"),
        "ssh-dss AAAAB3NzaC1kc3M=".to_owned(),
        "ssh-ed25519 not-base64!".to_owned(),
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5".to_owned(),
        String::new(),
    ] {
        assert!(!crate::remote::ssh_public_key_ok(&bad), "{bad:?}");
        let mut p = params.clone();
        p.insert("key".into(), json!(bad));
        let t = template("bootstrap").unwrap();
        let steps = (t.steps)(&json!({}), &p).unwrap();
        assert!(preview(&steps[1]).is_err(), "{bad:?}");
    }
}

#[tokio::test]
async fn a_bootstrap_plan_makes_and_keeps_one_deploy_key() {
    let s = setup("plans-bootstrap-key").await;
    crate::inspect::store(&s.db, [1; 16], None, facts())
        .await
        .unwrap();
    let keys = crate::vault::FileKeyStore::new(s._t.path().join("test-vault.key"));
    let vault = crate::vault::Vault::open(s._t.path(), &keys).unwrap();
    // The request can't name the user or the key.
    let mut bad = Map::new();
    bad.insert("key".into(), json!("ssh-ed25519 AAAA"));
    let e = create(&s.machines, &s.db, Some(&vault), [1; 16], "bootstrap", &bad)
        .await
        .unwrap_err();
    assert_eq!(e.data["code"], "CHANGE_PLAN_PARAM_INVALID");
    // Without the vault: refused, since the key lives there.
    let e = create(&s.machines, &s.db, None, [1; 16], "bootstrap", &Map::new())
        .await
        .unwrap_err();
    assert_eq!(e.data["code"], "VAULT_NOT_OPENED");

    let p = create(
        &s.machines,
        &s.db,
        Some(&vault),
        [1; 16],
        "bootstrap",
        &Map::new(),
    )
    .await
    .unwrap();
    let deploy = crate::serverkeys::current_for(&s.db, [1; 16], crate::serverkeys::Role::Deploy)
        .await
        .unwrap()
        .expect("a deploy key");
    assert!(
        crate::serverkeys::current(&s.db, [1; 16])
            .await
            .unwrap()
            .is_none(),
        "the admin key is separate"
    );
    let body = deploy.public_key.split(' ').nth(1).unwrap().to_owned();
    assert!(
        p["steps"][1]["commands_preview"][0]
            .as_str()
            .unwrap()
            .contains(&body)
    );
    // A second plan reuses it.
    create(
        &s.machines,
        &s.db,
        Some(&vault),
        [1; 16],
        "bootstrap",
        &Map::new(),
    )
    .await
    .unwrap();
    let again = crate::serverkeys::current_for(&s.db, [1; 16], crate::serverkeys::Role::Deploy)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(again.fingerprint, deploy.fingerprint);
}

/// Bootstrap against Ubuntu 24.04, Debian 13 and AlmaLinux 9 with sshd and sudo: the deploy user,
/// its key, /srv/veltrix 750 owned by it, and a real login as it; applied again, everything is
/// already done.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_bootstrap_on_ubuntu_debian_and_alma() {
    if docker(&["info", "--format", "{{.OSType}}"], None).as_deref() != Some("linux") {
        eprintln!("skipped: no Docker running Linux containers");
        return;
    }
    let distros: &[(&str, &str, &str)] = &[
        (
            "ubuntu",
            "ubuntu:24.04",
            "apt-get update && apt-get install -y --no-install-recommends openssh-server sudo && rm -rf /var/lib/apt/lists/*",
        ),
        (
            "debian",
            "debian:trixie-slim",
            "apt-get update && apt-get install -y --no-install-recommends openssh-server sudo && rm -rf /var/lib/apt/lists/*",
        ),
        (
            "almalinux",
            "almalinux:9",
            "dnf -y install openssh-server sudo && dnf clean all",
        ),
    ];
    for (id, image, install) in distros {
        let dockerfile = format!(
            "FROM {image}\nRUN {install} && mkdir -p /run/sshd && useradd -m -s /bin/sh admin \
             && echo 'admin ALL=(ALL) NOPASSWD: ALL' > /etc/sudoers.d/admin && chmod 440 /etc/sudoers.d/admin\n"
        );
        let tag = format!("veltrix-test-bootstrap-{id}:{}", std::process::id());
        docker(&["build", "-q", "-t", &tag, "-"], Some(&dockerfile))
            .unwrap_or_else(|| panic!("{id} image builds"));
        let key = crate::ssh::testing::key();
        let env = format!("KEY={}", key.public_key().to_openssh().unwrap());
        let container = docker(
            &["run", "-d", "-p", "127.0.0.1::22", "-e", &env, &tag, "sh", "-c",
              "mkdir -p /home/admin/.ssh && printf '%s\\n' \"$KEY\" > /home/admin/.ssh/authorized_keys && chown -R admin /home/admin/.ssh && chmod 700 /home/admin/.ssh && ssh-keygen -A && exec /usr/sbin/sshd -D -e"],
            None,
        )
        .unwrap_or_else(|| panic!("{id} container starts"));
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
        for _ in 0..80 {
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

        let t = TempDir::new(&format!("plans-bootstrap-{id}"));
        let db = Arc::new(Database::open(t.path()).unwrap());
        let machines = StateMachines::new(Arc::clone(&db), None);
        let keys = crate::vault::FileKeyStore::new(t.path().join("test-vault.key"));
        let vault =
            crate::vault::VaultState::Ready(crate::vault::Vault::open(t.path(), &keys).unwrap());
        let crate::vault::VaultState::Ready(v) = &vault else {
            unreachable!()
        };
        let p0 = port;
        db.write(move |tx| {
            tx.execute(
                "INSERT INTO servers (id, label, host, port, admin_user, created_at) VALUES (?1, 'web-1', '127.0.0.1', ?2, 'admin', 't')",
                rusqlite::params![[1u8; 16].as_slice(), p0],
            )?;
            for n in 3u8..=4 {
                tx.execute(
                    "INSERT INTO jobs (id, kind, state, input_hash, input, correlation_id, created_at) VALUES (?1, 'changeplan.apply', 'running', 'h', '{}', ?1, 't')",
                    [[n; 16].as_slice()],
                )?;
            }
            Ok(())
        })
        .await
        .unwrap();
        let server = crate::hostkeys::server(&db, [1; 16]).await.unwrap();
        crate::serverkeys::store(&db, v, &server, &key, "server.key.import", false, [9; 16])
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
        let token = crate::cancel::CancelToken::new();
        let log = |_: Stream, _: &str| {};
        let id_of =
            |v: &Value| crate::ipc::secret::parse_uuid(v["plan_id"].as_str().unwrap()).unwrap();

        crate::inspect::inspect(&db, &vault, [1; 16], None, &log, |_, _| {}, &token)
            .await
            .unwrap();
        let p = create(&machines, &db, Some(v), [1; 16], "bootstrap", &Map::new())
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
        .unwrap_or_else(|e| panic!("{id}: {e:?}"));
        assert_eq!(r["state"], "applied", "{id}");
        assert_eq!(
            r["steps"],
            json!([
                { "key": "user.create", "outcome": "succeeded" },
                { "key": "user.key", "outcome": "succeeded" },
                { "key": "srv.owned", "outcome": "succeeded" },
                { "key": "user.login", "outcome": "succeeded" },
            ]),
            "{id}"
        );
        assert_eq!(
            docker(
                &["exec", &container, "stat", "-c", "%a %U:%G", "/srv/veltrix"],
                None
            )
            .unwrap(),
            "750 veltrix:veltrix",
            "{id}"
        );
        assert_eq!(
            docker(
                &[
                    "exec",
                    &container,
                    "stat",
                    "-c",
                    "%a %U",
                    "/home/veltrix/.ssh",
                    "/home/veltrix/.ssh/authorized_keys"
                ],
                None
            )
            .unwrap(),
            "700 veltrix\n600 veltrix",
            "{id}"
        );

        // Again, after a new inspection: everything already done, and the login still works.
        crate::inspect::inspect(&db, &vault, [1; 16], None, &log, |_, _| {}, &token)
            .await
            .unwrap();
        let p = create(&machines, &db, Some(v), [1; 16], "bootstrap", &Map::new())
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
        assert_eq!(
            r["steps"],
            json!([
                { "key": "user.create", "outcome": "already_satisfied" },
                { "key": "user.key", "outcome": "already_satisfied" },
                { "key": "srv.owned", "outcome": "already_satisfied" },
                { "key": "user.login", "outcome": "succeeded" },
            ]),
            "{id}"
        );
        assert_eq!(
            docker(
                &[
                    "exec",
                    &container,
                    "grep",
                    "-c",
                    "",
                    "/home/veltrix/.ssh/authorized_keys"
                ],
                None
            )
            .unwrap(),
            "1",
            "{id}: the key isn't added twice"
        );
    }
}
