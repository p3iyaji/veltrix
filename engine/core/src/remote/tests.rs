use super::*;
use crate::ssh::testing::{Cleanup, docker};
use std::sync::Mutex;
use std::time::Duration;

fn roots() -> Vec<String> {
    vec!["/srv/veltrix".into(), "/var/www/shop".into()]
}

fn params(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

#[test]
fn paths_must_be_absolute_normalised_and_under_a_root() {
    let r = roots();
    assert!(path_allowed("/srv/veltrix", &r).is_ok());
    assert!(path_allowed("/srv/veltrix/shop/releases/42", &r).is_ok());
    assert!(path_allowed("/var/www/shop/.env", &r).is_ok());
    for bad in [
        "srv/veltrix/x",              // relative
        "/srv/veltrix/../etc/passwd", // escapes
        "/srv/veltrix/./x",
        "/srv/veltrix//x",
        "/srv/veltrix/x/",
        "/srv/veltrixer/x", // a look-alike prefix
        "/etc/passwd",
        "/srv/veltrix/a\nb", // control character
        "",
    ] {
        assert!(path_allowed(bad, &r).is_err(), "{bad:?}");
    }
}

#[test]
fn every_action_is_well_formed() {
    let mut names = std::collections::HashSet::new();
    for a in ACTIONS {
        assert!(names.insert(a.name), "{} twice", a.name);
        if let Command::Argv(parts) = a.command {
            for p in parts {
                if let Part::Param(n) = p {
                    assert!(
                        a.params.iter().any(|d| d.name == *n),
                        "{}: {n} not declared",
                        a.name
                    );
                }
            }
        }
        if let Some(v) = a.verify {
            assert_eq!(
                find(v).map(|x| x.class),
                Some(Class::Read),
                "{}: verify {v}",
                a.name
            );
        }
    }
}

#[test]
fn argv_is_exact_and_parameters_are_typed() {
    let ctx = Context::new(roots());
    let (_, argv, sudo) = prepare(
        &ctx,
        "fs.free_space",
        &params(json!({ "path": "/srv/veltrix" })),
        false,
        false,
    )
    .unwrap();
    assert_eq!(argv, ["df", "-Pk", "--", "/srv/veltrix"]);
    assert!(!sudo);
    // A script gets its parameters as separate arguments, never spliced in.
    let mut ctx = Context::new(roots());
    ctx.authority = Some(Authority::ChangePlan([1; 16]));
    let hostile = "/srv/veltrix/it's \"x\" $(id) `uname`; rm -rf ~";
    let (_, argv, sudo) = prepare(
        &ctx,
        "fs.mkdir",
        &params(json!({ "path": hostile, "mode": "750" })),
        true,
        false,
    )
    .unwrap();
    assert_eq!(&argv[..2], ["sh", "-c"]);
    assert!(!argv[2].contains("rm -rf") && !argv[2].contains("$(id)"));
    assert_eq!(&argv[3..], ["veltrix", hostile, "750"]);
    assert!(sudo);

    // Refusals, before anything is sent.
    let code = |r: Result<(&'static Action, Vec<String>, bool), RpcError>| {
        r.unwrap_err().data["code"].as_str().unwrap().to_owned()
    };
    assert_eq!(
        code(prepare(&ctx, "fs.rm_everything", &Map::new(), false, false)),
        "REMOTE_ACTION_UNKNOWN"
    );
    assert_eq!(
        code(prepare(
            &ctx,
            "fs.free_space",
            &params(json!({ "path": "/etc" })),
            false,
            false
        )),
        "REMOTE_ACTION_INVALID"
    );
    assert_eq!(
        code(prepare(&ctx, "fs.free_space", &Map::new(), false, false)),
        "REMOTE_ACTION_INVALID"
    );
    assert_eq!(
        code(prepare(
            &ctx,
            "fs.free_space",
            &params(json!({ "path": "/srv/veltrix", "cmd": "id" })),
            false,
            false
        )),
        "REMOTE_ACTION_INVALID"
    );
    assert_eq!(
        code(prepare(
            &ctx,
            "fs.mkdir",
            &params(json!({ "path": "/srv/veltrix/x", "mode": "u+rwx" })),
            false,
            false
        )),
        "REMOTE_ACTION_INVALID"
    );
    assert_eq!(
        code(prepare(
            &ctx,
            "fs.mkdir",
            &params(json!({ "path": "/srv/veltrix/x", "mode": "0999" })),
            false,
            false
        )),
        "REMOTE_ACTION_INVALID"
    );
    assert_eq!(
        code(prepare(
            &ctx,
            "fs.write_file",
            &params(json!({ "path": "/srv/veltrix/x", "mode": "644" })),
            false,
            false
        )),
        "REMOTE_ACTION_INVALID"
    );
    assert_eq!(
        code(prepare(
            &ctx,
            "fs.free_space",
            &params(json!({ "path": "/srv/veltrix" })),
            true,
            false
        )),
        "REMOTE_ACTION_INVALID"
    );
    assert_eq!(
        code(prepare(
            &ctx,
            "inspect.os_release",
            &Map::new(),
            false,
            true
        )),
        "REMOTE_ACTION_INVALID"
    );
    // A change without an approved plan or deployment.
    let plain = Context::new(roots());
    assert_eq!(
        code(prepare(
            &plain,
            "fs.mkdir",
            &params(json!({ "path": "/srv/veltrix/x", "mode": "750" })),
            false,
            false
        )),
        "REMOTE_ACTION_NOT_APPROVED"
    );
}

#[test]
fn other_parameter_kinds() {
    const ACT: Action = Action {
        name: "test.kinds",
        class: Class::Read,
        sudo: Sudo::Never,
        params: &[
            Param {
                name: "service",
                kind: ParamKind::Ident,
            },
            Param {
                name: "port",
                kind: ParamKind::Int { min: 1, max: 65535 },
            },
            Param {
                name: "signal",
                kind: ParamKind::Choice(&["HUP", "TERM"]),
            },
        ],
        command: Command::Argv(&[
            Part::Param("service"),
            Part::Param("port"),
            Part::Param("signal"),
        ]),
        stdin: false,
        input: None,
        idempotent: true,
        verify: None,
    };
    let ok = argv(
        &ACT,
        &params(json!({ "service": "web-1", "port": 8080, "signal": "HUP" })),
        &roots(),
    )
    .unwrap();
    assert_eq!(ok, ["web-1", "8080", "HUP"]);
    for bad in [
        json!({ "service": "Web", "port": 8080, "signal": "HUP" }),
        json!({ "service": "-rf", "port": 8080, "signal": "HUP" }),
        json!({ "service": "a;b", "port": 8080, "signal": "HUP" }),
        json!({ "service": "web", "port": 0, "signal": "HUP" }),
        json!({ "service": "web", "port": "80", "signal": "HUP" }),
        json!({ "service": "web", "port": 80, "signal": "KILL" }),
    ] {
        assert!(argv(&ACT, &params(bad.clone()), &roots()).is_err(), "{bad}");
    }
}

/// The proving set against the distribution's OpenSSH 10 and sudo (Debian 13) in a container:
/// reads, the change gate, passwordless and password sudo, atomic writes, failures by exit
/// status, masked stderr (E25-05).
#[tokio::test(flavor = "multi_thread")]
async fn a_real_server_runs_the_actions() {
    if docker(&["info", "--format", "{{.OSType}}"], None).as_deref() != Some("linux") {
        eprintln!("skipped: no Docker running Linux containers");
        return;
    }
    let dockerfile = "FROM debian:trixie-slim\n\
        RUN apt-get update && apt-get install -y --no-install-recommends openssh-server sudo \
          && rm -rf /var/lib/apt/lists/* && mkdir -p /run/sshd /srv/veltrix \
          && useradd -m -s /bin/sh deploy && useradd -m -s /bin/sh admin \
          && echo 'deploy ALL=(ALL) NOPASSWD: ALL' > /etc/sudoers.d/deploy \
          && echo 'admin ALL=(ALL) ALL' > /etc/sudoers.d/admin && chmod 440 /etc/sudoers.d/*\n";
    let tag = format!("veltrix-test-sshd-actions:{}", std::process::id());
    docker(&["build", "-q", "-t", &tag, "-"], Some(dockerfile)).expect("the sshd image builds");
    let user_key = crate::ssh::testing::key();
    let authorized = user_key.public_key().to_openssh().unwrap();
    let mut pw_bytes = [0u8; 18];
    crate::ipc::secret::os_random(&mut pw_bytes).unwrap();
    let pw: String = pw_bytes.iter().map(|b| format!("{b:02x}")).collect();
    let script = "for u in deploy admin; do mkdir -p /home/$u/.ssh && printf '%s\\n' \"$KEY\" > /home/$u/.ssh/authorized_keys \
        && chown -R $u /home/$u/.ssh && chmod 700 /home/$u/.ssh; done \
        && echo \"admin:$PW\" | chpasswd && ssh-keygen -A && exec /usr/sbin/sshd -D -e";
    let (key_env, pw_env) = (format!("KEY={authorized}"), format!("PW={pw}"));
    let container = docker(
        &[
            "run",
            "-d",
            "-p",
            "127.0.0.1::22",
            "-e",
            &key_env,
            "-e",
            &pw_env,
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
    let mut fingerprint = String::new();
    for _ in 0..50 {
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
            if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    let pinned = crate::ssh::HostKeys(vec![fingerprint]);
    let key = std::sync::Arc::new(user_key);
    let target = |user: &str| crate::ssh::Target {
        host: "127.0.0.1".into(),
        port,
        user: user.into(),
    };
    let logged: Arc<Mutex<Vec<String>>> = Arc::default();
    let context = |authority: Option<Authority>, password: Option<String>| {
        let logged = Arc::clone(&logged);
        let mut c = Context::new(vec!["/srv/veltrix".into()]);
        c.authority = authority;
        c.sudo_password = password.map(SecretString::from);
        c.log = Some(Box::new(move |s: &str| {
            logged.lock().unwrap().push(s.to_owned())
        }));
        c
    };

    // Reads as deploy.
    let deploy = crate::ssh::connect(&target("deploy"), &pinned, std::sync::Arc::clone(&key))
        .await
        .unwrap();
    let mut ctx = context(None, None);
    let os = run(
        &deploy,
        &mut ctx,
        "inspect.os_release",
        &Map::new(),
        false,
        None,
    )
    .await
    .unwrap();
    assert!(String::from_utf8_lossy(&os.stdout).contains("ID=debian"));
    let df = run(
        &deploy,
        &mut ctx,
        "fs.free_space",
        &params(json!({ "path": "/srv/veltrix" })),
        false,
        None,
    )
    .await
    .unwrap();
    assert!(String::from_utf8_lossy(&df.stdout).lines().count() >= 2);
    // A change without an authority never reaches the server.
    let e = run(
        &deploy,
        &mut ctx,
        "fs.mkdir",
        &params(json!({ "path": "/srv/veltrix/app", "mode": "750" })),
        true,
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(e.data["code"], "REMOTE_ACTION_NOT_APPROVED");
    assert!(
        docker(
            &["exec", &container, "test", "-e", "/srv/veltrix/app"],
            None
        )
        .is_none()
    );

    // Passwordless sudo, with a hostile but allowed name created literally.
    let mut ctx = context(Some(Authority::ChangePlan([1; 16])), None);
    let hostile = "/srv/veltrix/it's \"x\" $(id) `uname`; echo pwned";
    run(
        &deploy,
        &mut ctx,
        "fs.mkdir",
        &params(json!({ "path": hostile, "mode": "750" })),
        true,
        None,
    )
    .await
    .unwrap();
    assert_eq!(ctx.passwordless_sudo, Some(true));
    let listed = docker(&["exec", &container, "ls", "/srv/veltrix"], None).unwrap();
    assert!(
        listed.contains("it's \"x\" $(id) `uname`; echo pwned"),
        "{listed}"
    );
    assert!(docker(&["exec", &container, "test", "-e", "/pwned"], None).is_none());

    // An atomic write with any bytes, its mode, then read back.
    let file = format!("{hostile}/config.env");
    let content: Vec<u8> = (0u8..=255).chain(b"\nline two\n".iter().copied()).collect();
    run(
        &deploy,
        &mut ctx,
        "fs.write_file",
        &params(json!({ "path": file, "mode": "640" })),
        true,
        Some(&content),
    )
    .await
    .unwrap();
    let back = run(
        &deploy,
        &mut ctx,
        "fs.read_file",
        &params(json!({ "path": file })),
        true,
        None,
    )
    .await
    .unwrap();
    assert_eq!(back.stdout, content);
    let mode = docker(&["exec", &container, "stat", "-c", "%a", &file], None).unwrap();
    assert_eq!(mode, "640");
    let leftovers = docker(
        &[
            "exec",
            &container,
            "sh",
            "-c",
            "ls -a \"$1\" | grep -c veltrix-tmp || true",
            "sh",
            hostile,
        ],
        None,
    )
    .unwrap();
    assert_eq!(leftovers, "0");
    // A failure is the exit status; stderr is logged.
    let e = run(
        &deploy,
        &mut ctx,
        "fs.read_file",
        &params(json!({ "path": "/srv/veltrix/missing" })),
        false,
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(e.data["code"], "REMOTE_ACTION_FAILED");
    assert!(e.data["details"]["exit_status"].as_u64().unwrap() > 0);
    deploy.close().await;

    // admin's sudo asks for a password: refused without one, works with the plan's, masked.
    let admin = crate::ssh::connect(&target("admin"), &pinned, std::sync::Arc::clone(&key))
        .await
        .unwrap();
    let mut ctx = context(Some(Authority::ChangePlan([2; 16])), None);
    let e = run(
        &admin,
        &mut ctx,
        "fs.mkdir",
        &params(json!({ "path": "/srv/veltrix/by-admin", "mode": "755" })),
        true,
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(e.data["code"], "SSH_PERMISSION_DENIED");
    assert_eq!(ctx.passwordless_sudo, Some(false));
    let mut ctx = context(Some(Authority::ChangePlan([2; 16])), Some(pw.clone()));
    run(
        &admin,
        &mut ctx,
        "fs.mkdir",
        &params(json!({ "path": "/srv/veltrix/by-admin", "mode": "755" })),
        true,
        None,
    )
    .await
    .unwrap();
    assert!(
        docker(
            &["exec", &container, "test", "-d", "/srv/veltrix/by-admin"],
            None
        )
        .is_some()
    );
    // The password goes in with content too, and the content still arrives intact.
    run(
        &admin,
        &mut ctx,
        "fs.write_file",
        &params(json!({ "path": "/srv/veltrix/by-admin/f", "mode": "600" })),
        true,
        Some(b"hello\n"),
    )
    .await
    .unwrap();
    assert_eq!(
        docker(
            &["exec", &container, "cat", "/srv/veltrix/by-admin/f"],
            None
        )
        .unwrap(),
        "hello"
    );
    // A wrong password fails by exit status; nothing logged contains the real one.
    let mut ctx = context(
        Some(Authority::ChangePlan([2; 16])),
        Some("wrong-password".into()),
    );
    ctx.passwordless_sudo = Some(false);
    let e = run(
        &admin,
        &mut ctx,
        "fs.mkdir",
        &params(json!({ "path": "/srv/veltrix/nope", "mode": "755" })),
        true,
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(e.data["code"], "REMOTE_ACTION_FAILED");
    admin.close().await;
    let all = logged.lock().unwrap().join("\n");
    assert!(!all.contains(&pw), "{all}");
    assert!(!all.contains("wrong-password"), "{all}");
}

/// The OpenPGP v4 fingerprint of an armoured key's primary key: SHA-1 over 0x99, the
/// two-byte length and the public-key packet body (RFC 4880 §12.2).
fn openpgp_fingerprint(armoured: &[u8]) -> String {
    use sha1::Digest;
    let text = std::str::from_utf8(armoured).unwrap();
    let body: String = text
        .lines()
        .skip_while(|l| !l.is_empty())
        .skip(1)
        .take_while(|l| !l.starts_with('=') && !l.starts_with("-----"))
        .collect();
    let bytes = crate::runtime::build::base64_decode(&body).unwrap();
    let (tag, header, len) = match bytes[0] {
        // Old format: tag in bits 5..2, length type in bits 1..0.
        b if b & 0xC0 == 0x80 => match b & 0x03 {
            0 => ((b >> 2) & 0x0F, 2, bytes[1] as usize),
            1 => (
                (b >> 2) & 0x0F,
                3,
                u16::from_be_bytes([bytes[1], bytes[2]]) as usize,
            ),
            _ => panic!("unexpected length type"),
        },
        // New format with a two-octet length.
        b if b & 0xC0 == 0xC0 && (192..224).contains(&bytes[1]) => (
            b & 0x3F,
            3,
            ((bytes[1] as usize - 192) << 8) + bytes[2] as usize + 192,
        ),
        b => panic!("unexpected packet header {b:#x}"),
    };
    assert_eq!(tag, 6, "the first packet is the public key");
    let packet = &bytes[header..header + len];
    assert_eq!(packet[0], 4, "a version 4 key");
    let mut h = sha1::Sha1::new();
    h.update([0x99]);
    h.update((len as u16).to_be_bytes());
    h.update(packet);
    h.finalize().iter().map(|b| format!("{b:02X}")).collect()
}

#[test]
fn the_built_in_docker_keys_have_the_fingerprints_docker_publishes() {
    assert_eq!(
        openpgp_fingerprint(DOCKER_APT_KEY.bytes),
        DOCKER_APT_FINGERPRINT
    );
    assert_eq!(
        openpgp_fingerprint(DOCKER_RPM_KEY.bytes),
        DOCKER_RPM_FINGERPRINT
    );
    // And each label shows the fingerprint it pins.
    for (key, fpr) in [
        (DOCKER_APT_KEY, DOCKER_APT_FINGERPRINT),
        (DOCKER_RPM_KEY, DOCKER_RPM_FINGERPRINT),
    ] {
        assert!(key.label.replace(' ', "").contains(fpr), "{}", key.label);
    }
}

#[test]
fn built_in_content_is_never_given_by_the_caller() {
    let mut ctx = Context::new(roots());
    ctx.authority = Some(Authority::ChangePlan([0; 16]));
    for name in [
        "docker.repo_apt",
        "docker.repo_dnf",
        "docker.repo_apt_present",
    ] {
        let a = find(name).unwrap();
        assert!(a.input.is_some() && !a.stdin, "{name}");
        let sudo = true;
        assert!(
            prepare(&ctx, name, &Map::new(), sudo, true).is_err(),
            "{name}"
        );
        assert!(
            prepare(&ctx, name, &Map::new(), sudo, false).is_ok(),
            "{name}"
        );
    }
    // A privileged change action's verify is a read action that a privileged step can run.
    for a in ACTIONS
        .iter()
        .filter(|a| a.name.starts_with("docker.") && a.sudo != Sudo::Never)
    {
        if let Some(v) = a.verify {
            let v = find(v).unwrap();
            assert_eq!(v.class, Class::Read, "{}", a.name);
            assert_ne!(v.sudo, Sudo::Never, "{}", a.name);
        }
    }
}

#[test]
fn image_references_must_be_pinned_by_digest() {
    let d = "a".repeat(64);
    for ok in [
        format!("docker.io/library/caddy:2.11.9@sha256:{d}"),
        format!("docker.io/library/caddy@sha256:{d}"),
        format!("registry.example.com:5000/team/app:V1_2@sha256:{d}"),
    ] {
        assert!(image_ref_ok(&ok), "{ok}");
    }
    for bad in [
        "docker.io/library/caddy:2.11.9".to_owned(),
        format!("docker.io/library/caddy@sha256:{}", "A".repeat(64)),
        format!("docker.io/library/caddy@sha256:{}", "a".repeat(63)),
        format!("Docker.io/caddy@sha256:{d}"),
        format!("-x/caddy@sha256:{d}"),
        format!("docker.io/../caddy@sha256:{d}"),
        format!("docker.io/caddy:bad tag@sha256:{d}"),
        format!("docker.io/caddy;rm -rf /@sha256:{d}"),
    ] {
        assert!(!image_ref_ok(&bad), "{bad}");
    }
}

#[test]
fn the_edge_files_are_fixed_and_written_for_the_deploy_user() {
    let text = std::str::from_utf8(EDGE_CADDYFILE.bytes).unwrap();
    assert!(text.contains("admin localhost:2019"));
    assert!(text.contains("import sites/*.caddy"));
    let mut ctx = Context::new(roots());
    ctx.authority = Some(Authority::ChangePlan([0; 16]));
    let image = format!("docker.io/library/caddy:2.11.9@sha256:{}", "b".repeat(64));
    let (_, argv, _) = prepare(
        &ctx,
        "edge.write_compose",
        &params(json!({ "user": "veltrix", "image": image })),
        true,
        false,
    )
    .unwrap();
    // The script, then the parameters as separate arguments.
    assert_eq!(&argv[argv.len() - 2..], ["veltrix", image.as_str()]);
    assert!(argv[2].contains("cap_drop: [ALL]") && argv[2].contains("65532:$g"));
    // An image without a digest is refused before anything is sent.
    assert!(
        prepare(
            &ctx,
            "edge.write_compose",
            &params(json!({ "user": "veltrix", "image": "docker.io/library/caddy:2" })),
            true,
            false,
        )
        .is_err()
    );
}
