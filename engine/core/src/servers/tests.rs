use super::*;
use crate::ssh::testing::{Cleanup, docker};
use crate::test_support::TempDir;
use std::sync::Arc;
use std::time::Duration;

#[test]
fn labels_hosts_and_users() {
    for ok in ["web-1", "prod-db", "a"] {
        assert!(label_ok(ok), "{ok}");
    }
    for bad in ["Web", "1web", "-web", "web_1", "local", "", &"a".repeat(64)] {
        assert!(!label_ok(bad), "{bad}");
    }
    for ok in [
        "203.0.113.10",
        "2001:db8::1",
        "example.com",
        "web-1.example.org",
        "localhost",
    ] {
        assert!(host_ok(ok), "{ok}");
    }
    for bad in [
        "https://example.com",
        "root@example.com",
        "example.com:22",
        "exa mple.com",
        "-bad.example.com",
        "",
        "a..b",
    ] {
        assert!(!host_ok(bad), "{bad}");
    }
    for ok in ["root", "ubuntu", "_svc", "deploy-1"] {
        assert!(user_ok(ok), "{ok}");
    }
    for bad in ["Root", "1user", "us er", "", "u;id"] {
        assert!(!user_ok(bad), "{bad}");
    }
    assert_eq!(
        os_release("PRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\nID=debian\nVERSION_ID=\"13\"\n"),
        (
            Some("debian".into()),
            Some("13".into()),
            Some("Debian GNU/Linux 13 (trixie)".into())
        )
    );
    assert_eq!(
        (arch("x86_64\n"), arch("aarch64"), arch("riscv64")),
        (Some("x86_64"), Some("arm64"), None)
    );
}

fn input(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

#[tokio::test]
async fn servers_are_added_listed_and_removed() {
    let t = TempDir::new("servers-crud");
    let db = Arc::new(Database::open(t.path()).unwrap());
    let fp = format!("SHA256:{}", "A".repeat(43));
    let s = add(&db, &input(json!({ "label": "web-1", "host": "203.0.113.10", "login_user": "ubuntu", "expected_fingerprint": fp }))).await.unwrap();
    let errors = crate::validate::validate_ipc("ServerAddResult", &s);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        (s["port"].as_i64(), s["host_key"].clone(), s["key"].clone()),
        (Some(22), Value::Null, Value::Null)
    );
    assert_eq!(s["expected_fingerprint"], fp.as_str());
    let code =
        |r: Result<Value, RpcError>| r.unwrap_err().data["code"].as_str().unwrap().to_owned();
    assert_eq!(
        code(
            add(
                &db,
                &input(json!({ "label": "web-1", "host": "203.0.113.11", "login_user": "root" }))
            )
            .await
        ),
        "SERVER_LABEL_TAKEN"
    );
    assert_eq!(
        code(
            add(
                &db,
                &input(json!({ "label": "Web 2", "host": "x.example.com", "login_user": "root" }))
            )
            .await
        ),
        "PROTOCOL_INVALID_PARAMS"
    );
    assert_eq!(
        code(
            add(
                &db,
                &input(
                    json!({ "label": "web-2", "host": "root@x.example.com", "login_user": "root" })
                )
            )
            .await
        ),
        "PROTOCOL_INVALID_PARAMS"
    );
    assert_eq!(code(add(&db, &input(json!({ "label": "web-2", "host": "x.example.com", "login_user": "root", "expected_fingerprint": "abc" }))).await), "PROTOCOL_INVALID_PARAMS");
    add(&db, &input(json!({ "label": "db-1", "host": "db.example.org", "port": 2222, "login_user": "root" }))).await.unwrap();
    let l = list(&db).await.unwrap();
    crate::validate::validate_ipc("ServerListResult", &l);
    let labels: Vec<&str> = l["servers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["label"].as_str().unwrap())
        .collect();
    assert_eq!(labels, ["db-1", "web-1"]);

    // In use by a project's target: refused.
    let id = crate::ipc::secret::parse_uuid(s["server_id"].as_str().unwrap()).unwrap();
    db.write(move |tx| {
        tx.execute_batch("INSERT INTO workspaces VALUES (X'01010101010101010101010101010101', 'W', 't', NULL);
            INSERT INTO repositories (id, path, created_at) VALUES (X'02020202020202020202020202020202', '/r', 't');
            INSERT INTO projects (id, workspace_id, repository_id, name, slug, created_at)
              VALUES (X'03030303030303030303030303030303', X'01010101010101010101010101010101', X'02020202020202020202020202020202', 'Shop', 'shop', 't');")?;
        tx.execute(
            "INSERT INTO deploy_targets (project_id, target_name, server_id, bound_at) VALUES (X'03030303030303030303030303030303', 'production', ?1, 't')",
            [id.as_slice()],
        )
        .map(drop)
    })
    .await
    .unwrap();
    let e = remove(&db, id).await.unwrap_err();
    assert_eq!(e.data["code"], "SERVER_IN_USE");
    assert!(e.message.contains("Shop (production)"), "{}", e.message);
    db.write(|tx| tx.execute("DELETE FROM deploy_targets", []).map(drop))
        .await
        .unwrap();
    // Removed: gone from the list, its label free again, kept in the table.
    assert_eq!(remove(&db, id).await.unwrap(), json!({ "removed": true }));
    let labels: Vec<String> = list(&db).await.unwrap()["servers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["label"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(labels, ["db-1"]);
    add(
        &db,
        &input(json!({ "label": "web-1", "host": "203.0.113.12", "login_user": "ubuntu" })),
    )
    .await
    .unwrap();
    let kept: i64 = db
        .read(|c| {
            c.query_row(
                "SELECT count(*) FROM servers WHERE removed_at IS NOT NULL",
                [],
                |r| r.get(0),
            )
        })
        .await
        .unwrap();
    assert_eq!(kept, 1);
    assert_eq!(code(one(&db, id).await), "SERVER_NOT_FOUND");
}

/// The whole flow on OpenSSH 10 (Debian 13) in a container: add, generate a key, trust the
/// host key, install the key with a password, check the connection (E25-06).
#[tokio::test(flavor = "multi_thread")]
async fn a_real_server_is_added_end_to_end() {
    if docker(&["info", "--format", "{{.OSType}}"], None).as_deref() != Some("linux") {
        eprintln!("skipped: no Docker running Linux containers");
        return;
    }
    let dockerfile = "FROM debian:trixie-slim\n\
        RUN apt-get update && apt-get install -y --no-install-recommends openssh-server \
          && rm -rf /var/lib/apt/lists/* && mkdir -p /run/sshd && useradd -m -s /bin/sh admin\n";
    let tag = format!("veltrix-test-sshd-add:{}", std::process::id());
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

    let t = TempDir::new("servers-real");
    let db = Arc::new(Database::open(t.path()).unwrap());
    let keys = crate::vault::FileKeyStore::new(t.path().join("test-vault.key"));
    let vault = crate::vault::Vault::open(t.path(), &keys).unwrap();
    let s = add(
        &db,
        &input(
            json!({ "label": "web-1", "host": "127.0.0.1", "port": port, "login_user": "admin" }),
        ),
    )
    .await
    .unwrap();
    let id = crate::ipc::secret::parse_uuid(s["server_id"].as_str().unwrap()).unwrap();
    let server = crate::hostkeys::server(&db, id).await.unwrap();
    crate::serverkeys::store(
        &db,
        &vault,
        &server,
        &crate::serverkeys::generate().unwrap(),
        "server.key.generate",
        false,
        [9; 16],
    )
    .await
    .unwrap();
    let probe = crate::ssh::probe("127.0.0.1", port).await.unwrap();
    crate::hostkeys::pin(&db, id, &probe, [9; 16], crate::hostkeys::How::Confirmed)
        .await
        .unwrap();
    crate::serverkeys::install(&db, &vault, &server, secrecy::SecretString::from(pw))
        .await
        .unwrap();

    let r = check(&db, &vault, id).await.unwrap();
    let errors = crate::validate::validate_ipc("ServerCheckResult", &r);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        (r["os_id"].as_str(), r["os_version"].as_str()),
        (Some("debian"), Some("13"))
    );
    assert!(r["arch"].is_string(), "{r}");
    assert_eq!(r["kex"], "mlkem768x25519-sha256");
    let listed = &list(&db).await.unwrap()["servers"][0];
    assert_eq!(
        (
            listed["os_id"].as_str(),
            listed["host_key"]["key_type"].as_str(),
            listed["key"]["key_type"].as_str()
        ),
        (Some("debian"), Some("Ed25519"), Some("Ed25519"))
    );
}
