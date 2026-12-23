use super::*;
use crate::ssh::testing::{Cleanup, docker};
use crate::test_support::TempDir;

/// An area's output as the `run` helper prints it.
fn area(cmds: &[(&str, &str, i32)]) -> HashMap<String, Section> {
    let mut text = String::new();
    for (n, out, code) in cmds {
        text.push_str(&format!("### {n}\n{out}\n### {n} exit {code}\n"));
    }
    sections(&text)
}

const GIB_S: u64 = 1024 * 1024 * 1024;

/// Ubuntu 24.04 with Docker, sudo without a password, port 80 held by nginx, ufw active.
fn ubuntu() -> Raw {
    let mut raw = Raw::default();
    raw.areas.insert("inspect.system".into(), (area(&[
        ("os_release", "PRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\nNAME=\"Ubuntu\"\nVERSION_ID=\"24.04\"\nID=ubuntu\nID_LIKE=debian", 0),
        ("arch", "x86_64", 0),
        ("kernel", "6.8.0-45-generic", 0),
        ("cpus", "2", 0),
        ("meminfo", "MemTotal:        4012312 kB\nMemFree:          812312 kB\nSwapTotal:       2097148 kB", 0),
        ("df_root", "Filesystem 1-blocks Used Available Capacity Mounted on\n/dev/vda1 85899345920 21474836480 64424509440 26% /", 0),
        ("df_srv", "Filesystem 1-blocks Used Available Capacity Mounted on\n/dev/vda1 85899345920 21474836480 64424509440 26% /", 0),
    ]), false));
    raw.areas
        .insert("inspect.time".into(), (area(&[("ntp", "yes", 0)]), false));
    raw.areas.insert(
        "inspect.users".into(),
        (
            area(&[
                ("user", "root", 0),
                ("groups", "root", 0),
                ("veltrix", "", 2),
                ("sudo_n", "", 0),
            ]),
            false,
        ),
    );
    raw.areas.insert("inspect.docker".into(), (area(&[
        ("version", "27.3.1 1.47", 0),
        ("compose", "2.29.7", 0),
        ("info", "/var/lib/docker|[\"name=apparmor\",\"name=seccomp,profile=builtin\",\"name=cgroupns\"]", 0),
        ("edge", "", 1),
        ("df_data", "Filesystem 1-blocks Used Available Capacity Mounted on\n/dev/vda1 85899345920 21474836480 7516192768 26% /", 0),
    ]), true));
    raw.areas.insert("inspect.ports".into(), (area(&[(
        "ss",
        "LISTEN 0 511 0.0.0.0:80 0.0.0.0:* users:((\"nginx\",pid=812,fd=6),(\"nginx\",pid=811,fd=6))\nLISTEN 0 4096 0.0.0.0:22 0.0.0.0:* users:((\"sshd\",pid=700,fd=3))",
        0,
    )]), true));
    raw.areas.insert(
        "inspect.services".into(),
        (
            area(&[
                ("svc_nginx", "active", 0),
                ("svc_apache2", "inactive", 3),
                ("svc_httpd", "inactive", 4),
                ("svc_caddy", "inactive", 4),
                ("svc_mysql", "inactive", 4),
                ("svc_mariadb", "inactive", 4),
                ("svc_postgresql", "active", 0),
                ("svc_redis-server", "inactive", 4),
                ("svc_redis", "inactive", 4),
                ("nginx_sites", "default", 0),
            ]),
            false,
        ),
    );
    raw.areas.insert("inspect.firewall".into(), (area(&[
        ("ufw", "Status: active\n\nTo                         Action      From\n--                         ------      ----\n22/tcp                     ALLOW       Anywhere\n80/tcp                     ALLOW       Anywhere", 0),
        ("firewalld", "", 127), ("firewalld_ports", "", 127), ("firewalld_services", "", 127),
    ]), true));
    raw.areas.insert(
        "inspect.security".into(),
        (
            area(&[
                ("selinux", "", 127),
                (
                    "sshd",
                    "port 22\npermitrootlogin without-password\npasswordauthentication yes",
                    0,
                ),
            ]),
            true,
        ),
    );
    raw.areas.insert(
        "inspect.php".into(),
        (area(&[("php_v", "", 127), ("php_m", "", 127)]), false),
    );
    raw.areas.insert(
        "inspect.veltrix".into(),
        (area(&[("apps", "", 2), ("states", "", 2)]), false),
    );
    raw
}

fn v<'a>(vs: &'a [Value], id: &str) -> (&'a str, &'a str) {
    let x = vs
        .iter()
        .find(|x| x["id"] == id)
        .unwrap_or_else(|| panic!("no verdict {id}: {vs:?}"));
    (
        x["verdict"].as_str().unwrap(),
        x["detail"].as_str().unwrap(),
    )
}

#[test]
fn sections_keep_output_and_exit_status() {
    let s =
        sections("### a\nline 1\nline 2\n\n### a exit 0\n### b\n\n### b exit 127\n### c\nno end");
    assert_eq!(
        s["a"],
        Section {
            out: "line 1\nline 2".into(),
            exit: 0
        }
    );
    assert!(s["b"].absent() && !s["b"].ok());
    assert!(!s.contains_key("c"), "an unfinished section isn't a result");
}

#[test]
fn ubuntu_facts_and_verdicts() {
    let f = facts(&ubuntu());
    assert_eq!(f["system"]["os_id"], "ubuntu");
    assert_eq!(f["system"]["memory_bytes"], 4012312u64 * 1024);
    assert_eq!(f["docker"]["version"], "27.3.1");
    assert_eq!(f["docker"]["rootless"], false);
    assert_eq!(
        f["ports"]["80"],
        json!({ "in_use": true, "process": "nginx" })
    );
    assert_eq!(
        f["ports"]["443"],
        json!({ "in_use": false, "process": null })
    );
    assert_eq!(f["web"]["nginx"], "active");
    assert_eq!(f["databases"]["postgresql"], "active");
    assert_eq!(f["firewall"]["open"], json!(["22/tcp", "80/tcp"]));
    assert_eq!(f["security"]["ssh_password_auth"], "yes");
    assert_eq!(f["unknown"], json!([]));
    let vs = verdicts(&f);
    assert_eq!(v(&vs, "os").0, "passed");
    assert_eq!(v(&vs, "memory").0, "passed");
    assert_eq!(v(&vs, "disk_root").0, "passed");
    assert_eq!(
        v(&vs, "disk_docker"),
        (
            "warning",
            "7.0 GiB free on Docker's data folder; 10 GiB or more is recommended."
        )
    );
    assert_eq!(
        v(&vs, "docker"),
        ("passed", "Docker 27.3.1 with Compose 2.29.7.")
    );
    assert_eq!(
        v(&vs, "port_80"),
        (
            "failed",
            "Port 80 is held by nginx; a takeover plan comes later."
        )
    );
    assert_eq!(v(&vs, "port_443").0, "passed");
    assert_eq!(v(&vs, "clock").0, "passed");
    assert_eq!(v(&vs, "veltrix_user").0, "warning");
    assert_eq!(v(&vs, "sudo").0, "passed");
    // ufw allows 80 but not 443.
    assert_eq!(v(&vs, "firewall").0, "warning");
}

#[test]
fn debian_without_sudo_is_unknown_where_it_must_be() {
    let mut raw = ubuntu();
    raw.areas.insert("inspect.system".into(), (area(&[
        ("os_release", "PRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\nVERSION_ID=\"13\"\nID=debian", 0),
        ("arch", "aarch64", 0), ("kernel", "6.12.0", 0), ("cpus", "1", 0),
        ("meminfo", "MemTotal:        1004312 kB\nSwapTotal:             0 kB", 0),
        ("df_root", "Filesystem 1-blocks Used Available Capacity Mounted on\n/dev/vda1 10737418240 8589934592 2147483648 80% /", 0),
        ("df_srv", "", 1),
    ]), false));
    raw.areas.insert(
        "inspect.users".into(),
        (
            area(&[
                ("user", "admin", 0),
                ("groups", "admin", 0),
                ("veltrix", "veltrix:x:999:999::/home/veltrix:/bin/sh", 0),
                ("sudo_n", "", 1),
            ]),
            false,
        ),
    );
    // Without sudo: docker refused (not in the group), ss without process names, no ufw or sshd -T.
    raw.areas.insert(
        "inspect.docker".into(),
        (
            area(&[
                ("version", "", 1),
                ("compose", "", 1),
                ("info", "", 1),
                ("edge", "", 1),
            ]),
            false,
        ),
    );
    raw.areas.insert(
        "inspect.ports".into(),
        (
            area(&[("ss", "LISTEN 0 511 0.0.0.0:443 0.0.0.0:*", 0)]),
            false,
        ),
    );
    raw.areas.insert(
        "inspect.firewall".into(),
        (
            area(&[
                ("ufw", "ERROR: You need to be root to run this script", 1),
                ("firewalld", "", 127),
                ("firewalld_ports", "", 127),
                ("firewalld_services", "", 127),
            ]),
            false,
        ),
    );
    raw.areas.insert(
        "inspect.security".into(),
        (area(&[("selinux", "", 127), ("sshd", "", 1)]), false),
    );
    raw.areas
        .insert("inspect.time".into(), (area(&[("ntp", "", 127)]), false));
    let f = facts(&raw);
    assert_eq!(
        (f["system"]["os_id"].as_str(), f["system"]["arch"].as_str()),
        (Some("debian"), Some("arm64"))
    );
    assert_eq!(f["docker"]["installed"], Value::Null);
    assert_eq!(
        f["ports"]["443"],
        json!({ "in_use": true, "process": null })
    );
    let unknown: Vec<&str> = f["unknown"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["fact"].as_str().unwrap())
        .collect();
    for fact in [
        "docker",
        "ports.process",
        "firewall.ufw",
        "security.sshd",
        "time.synced",
    ] {
        assert!(unknown.contains(&fact), "{fact} not unknown: {unknown:?}");
    }
    let vs = verdicts(&f);
    assert_eq!(v(&vs, "os").0, "passed");
    assert_eq!(v(&vs, "memory").0, "failed");
    assert_eq!(v(&vs, "disk_root").0, "failed");
    assert_eq!(v(&vs, "docker").0, "unknown");
    assert_eq!(v(&vs, "port_443").0, "unknown");
    assert_eq!(v(&vs, "port_80").0, "passed");
    assert_eq!(v(&vs, "clock").0, "unknown");
    assert_eq!(v(&vs, "veltrix_user").0, "passed");
    assert_eq!(v(&vs, "sudo").0, "unknown");
    assert_eq!(v(&vs, "firewall").0, "unknown");
}

#[test]
fn alma_with_firewalld_and_selinux_and_other_systems() {
    let mut raw = ubuntu();
    raw.areas.insert("inspect.system".into(), (area(&[
        ("os_release", "NAME=\"AlmaLinux\"\nVERSION_ID=\"9.5\"\nID=\"almalinux\"\nPRETTY_NAME=\"AlmaLinux 9.5 (Teal Serval)\"", 0),
        ("arch", "x86_64", 0), ("meminfo", "MemTotal: 1904312 kB", 0),
        ("df_root", "Filesystem 1-blocks Used Available Capacity Mounted on\n/dev/sda1 53687091200 10737418240 42949672960 20% /", 0),
    ]), false));
    raw.areas.insert(
        "inspect.firewall".into(),
        (
            area(&[
                ("ufw", "", 127),
                ("firewalld", "running", 0),
                ("firewalld_ports", "8080/tcp", 0),
                (
                    "firewalld_services",
                    "cockpit dhcpv6-client http https ssh",
                    0,
                ),
            ]),
            true,
        ),
    );
    raw.areas.insert(
        "inspect.security".into(),
        (
            area(&[
                ("selinux", "Enforcing", 0),
                ("sshd", "permitrootlogin yes\npasswordauthentication no", 0),
            ]),
            true,
        ),
    );
    raw.areas
        .insert("inspect.ports".into(), (area(&[("ss", "", 0)]), true));
    let f = facts(&raw);
    assert_eq!(f["security"]["selinux"], "Enforcing");
    let vs = verdicts(&f);
    assert_eq!(v(&vs, "os"), ("passed", "almalinux 9.5 is supported."));
    assert_eq!(v(&vs, "memory").0, "warning");
    assert_eq!(v(&vs, "firewall").0, "passed");
    // Other versions and systems.
    let mut g = f.clone();
    g["system"]["os_id"] = json!("ubuntu");
    g["system"]["os_version"] = json!("20.04");
    assert_eq!(v(&verdicts(&g), "os").0, "warning");
    g["system"]["os_id"] = json!("fedora");
    g["system"]["os_version"] = json!("41");
    assert_eq!(v(&verdicts(&g), "os").0, "failed");
    // Docker missing, or without Compose, or too old.
    g["docker"] = json!({ "installed": false });
    assert_eq!(v(&verdicts(&g), "docker").0, "failed");
    g["docker"] = json!({ "installed": true, "version": "27.0.1", "compose": null });
    assert!(v(&verdicts(&g), "docker").1.contains("no Compose plugin"));
    g["docker"] = json!({ "installed": true, "version": "20.10.24", "compose": "2.1" });
    assert!(v(&verdicts(&g), "docker").1.contains("older than 24"));
    // VELTRIX's own edge proxy holding the ports.
    g["docker"]["edge_network"] = json!(true);
    g["ports"]["443"] = json!({ "in_use": true, "process": "docker-proxy" });
    assert_eq!(v(&verdicts(&g), "port_443").0, "passed");
}

#[test]
fn the_hash_follows_what_plans_depend_on() {
    let f = facts(&ubuntu());
    let h = inspection_hash(&f);
    assert_eq!(h.len(), 64);
    // Free space, memory, the clock and the kernel change on their own: same hash.
    let mut g = f.clone();
    g["system"]["disk"]["/"]["free"] = json!(1);
    g["system"]["memory_bytes"] = json!(1);
    g["system"]["kernel"] = json!("6.9");
    g["time"]["synced"] = json!(false);
    assert_eq!(inspection_hash(&g), h);
    // What a plan relies on changes it.
    g["docker"]["installed"] = json!(false);
    assert_ne!(inspection_hash(&g), h);
    let mut g = f.clone();
    g["ports"]["443"]["in_use"] = json!(true);
    assert_ne!(inspection_hash(&g), h);
    let _ = GIB_S;
}

#[tokio::test]
async fn reports_are_stored_and_trimmed() {
    let t = TempDir::new("inspect-store");
    let db = Arc::new(Database::open(t.path()).unwrap());
    db.write(|tx| {
        tx.execute("INSERT INTO servers (id, label, host, created_at) VALUES (?1, 'web-1', 'example.com', 't')", [[1u8; 16].as_slice()]).map(drop)
    })
    .await
    .unwrap();
    assert_eq!(
        latest(&db, [1; 16]).await.unwrap(),
        json!({ "report": null })
    );
    for _ in 0..12 {
        store(&db, [1; 16], None, facts(&ubuntu())).await.unwrap();
    }
    let n: i64 = db
        .read(|c| c.query_row("SELECT count(*) FROM inspection_reports", [], |r| r.get(0)))
        .await
        .unwrap();
    assert_eq!(n, KEEP);
    let r = latest(&db, [1; 16]).await.unwrap();
    let errors = crate::validate::validate_ipc("ServerInspectionGetResult", &r);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        r["report"]["inspection_hash"],
        inspection_hash(&facts(&ubuntu()))
    );
}

/// Real inspections of Ubuntu 24.04, Debian 13 and AlmaLinux 9 containers running sshd
/// (Docker Desktop, Linux CI): no systemd, Docker or sudo there, so those facts come back
/// absent or Unknown, never as a failed inspection.
#[tokio::test(flavor = "multi_thread")]
async fn real_ubuntu_debian_and_alma() {
    if docker(&["info", "--format", "{{.OSType}}"], None).as_deref() != Some("linux") {
        eprintln!("skipped: no Docker running Linux containers");
        return;
    }
    let distros: &[(&str, &str, &str)] = &[
        (
            "ubuntu",
            "ubuntu:24.04",
            "apt-get update && apt-get install -y --no-install-recommends openssh-server && rm -rf /var/lib/apt/lists/*",
        ),
        (
            "debian",
            "debian:trixie-slim",
            "apt-get update && apt-get install -y --no-install-recommends openssh-server && rm -rf /var/lib/apt/lists/*",
        ),
        (
            "almalinux",
            "almalinux:9",
            "dnf -y install openssh-server && dnf clean all",
        ),
    ];
    for (id, image, install) in distros {
        let dockerfile = format!(
            "FROM {image}\nRUN {install} && mkdir -p /run/sshd && useradd -m -s /bin/sh admin\n"
        );
        let tag = format!("veltrix-test-inspect-{id}:{}", std::process::id());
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
        let mut fingerprint = String::new();
        for _ in 0..80 {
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
        let target = crate::ssh::Target {
            host: "127.0.0.1".into(),
            port,
            user: "admin".into(),
        };
        if *id == "debian" {
            // The job's own path once: the key from the vault, the pinned host key, a stored report.
            let t = TempDir::new("inspect-real-job");
            let db = Arc::new(Database::open(t.path()).unwrap());
            let keys = crate::vault::FileKeyStore::new(t.path().join("test-vault.key"));
            let vault = crate::vault::VaultState::Ready(
                crate::vault::Vault::open(t.path(), &keys).unwrap(),
            );
            let p = port;
            db.write(move |tx| {
                tx.execute(
                    "INSERT INTO servers (id, label, host, port, admin_user, created_at) VALUES (?1, 'web-1', '127.0.0.1', ?2, 'admin', 't')",
                    rusqlite::params![[1u8; 16].as_slice(), p],
                )
                .map(drop)
            })
            .await
            .unwrap();
            let server = crate::hostkeys::server(&db, [1; 16]).await.unwrap();
            let crate::vault::VaultState::Ready(v) = &vault else {
                unreachable!()
            };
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
            let logged = Mutex::new(Vec::<String>::new());
            let log = |_: Stream, line: &str| logged.lock().unwrap().push(line.to_owned());
            let mut steps = 0;
            let report = inspect(
                &db,
                &vault,
                [1; 16],
                None,
                &log,
                |_, _| steps += 1,
                &crate::cancel::CancelToken::new(),
            )
            .await
            .unwrap();
            assert_eq!(steps, AREAS.len());
            assert_eq!(report.facts["system"]["os_id"], "debian");
            assert_eq!(
                latest(&db, [1; 16]).await.unwrap()["report"]["inspection_hash"],
                report.hash
            );
            assert!(
                logged
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|l| l.starts_with("Connecting to web-1 as admin"))
            );
        }
        let conn = crate::ssh::connect(
            &target,
            &crate::ssh::HostKeys(vec![fingerprint]),
            Arc::new(key),
        )
        .await
        .unwrap();
        let mut seen = Vec::new();
        let raw = read(
            &conn,
            None,
            |_, a| seen.push(a.to_owned()),
            &crate::cancel::CancelToken::new(),
        )
        .await
        .unwrap();
        conn.close().await;
        assert_eq!(seen.len(), AREAS.len());
        let f = facts(&raw);
        assert_eq!(f["system"]["os_id"], *id, "{id}: {f:#}");
        assert!(f["system"]["arch"].is_string(), "{id}");
        assert!(f["system"]["memory_bytes"].as_u64().unwrap() > 0, "{id}");
        assert_eq!(f["users"]["user"], "admin");
        assert_eq!(
            f["docker"]["installed"], false,
            "{id}: no Docker in the container"
        );
        let vs = verdicts(&f);
        assert_eq!(v(&vs, "docker").0, "failed", "{id}");
        assert_eq!(v(&vs, "os").0, "passed", "{id}");
        // No systemd: services can't be checked, which is Unknown, not inactive.
        assert_eq!(f["web"]["nginx"], Value::Null, "{id}");
        assert!(
            f["unknown"]
                .as_array()
                .unwrap()
                .iter()
                .any(|u| u["fact"] == "services"),
            "{id}"
        );
        assert_eq!(v(&vs, "sudo").0, "unknown", "{id}");
        assert_eq!(inspection_hash(&f).len(), 64);
    }
}
