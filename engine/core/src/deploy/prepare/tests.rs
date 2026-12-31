use std::sync::atomic::{AtomicBool, Ordering};

use secrecy::SecretString;

use super::*;
use crate::config::rules::{DEPENDENCIES, PROJECT as PROJECT_FILE};
use crate::deploy::tests::{PROJECT, Setup, keys, setup_steps};
use crate::deploy::{environment_row, serverlock, submission};
use crate::remote::{argv, find};
use crate::ssh::testing::{Cleanup, docker};
use crate::test_support::TempDir;

const ROOT: &str = "/srv/veltrix/shop/staging";

fn container(service: &str, state: &str, health: &str, restarts: u64) -> Container {
    Container {
        service: service.into(),
        state: state.into(),
        health: health.into(),
        restarts,
        image: "redis:7.4.12".into(),
    }
}

#[test]
fn containers_are_read_from_docker() {
    let c = containers("mysql running healthy 0 mysql:8.4.13@sha256:ab\nweb exited none 4 x\n");
    let c = c.unwrap();
    assert_eq!(c[0].service, "mysql");
    assert_eq!(c[0].image, "mysql:8.4.13@sha256:ab");
    assert_eq!((c[1].state.as_str(), c[1].restarts), ("exited", 4));
    assert!(containers("").unwrap().is_empty());
    assert!(containers("mysql running").is_err());
}

#[test]
fn a_service_stays_on_its_version_line() {
    let ok =
        |running: &str, line: &str| same_line(running, "docker.io/library/mysql:x@sha256:1", line);
    assert!(ok("docker.io/library/mysql:8.4.13@sha256:ab", "8.4"));
    assert!(ok("docker.io/library/mysql:8.4", "8.4"));
    assert!(ok("docker.io/library/mysql:8.4-oracle", "8.4"));
    assert!(!ok("docker.io/library/mysql:8.0.46@sha256:ab", "8.4"));
    assert!(!ok("docker.io/library/mysql:8.40.1", "8.4"));
    assert!(!ok("docker.io/library/mariadb:8.4.1", "8.4"));
    assert!(!ok("docker.io/library/mysql", "8.4"));
    // A registry's port isn't a tag.
    assert!(same_line("reg:5000/pg:17.2", "reg:5000/pg:17.9", "17"));
}

#[test]
fn services_are_waited_for_until_healthy_or_hopeless() {
    let first = BTreeMap::from([("db".to_owned(), 5)]);
    let look = |c: Container| waiting_for(&["db"], &[c], &first).map(|w| w.len());
    assert_eq!(look(container("db", "running", "healthy", 5)), Ok(0));
    assert_eq!(look(container("db", "running", "starting", 5)), Ok(1));
    assert_eq!(look(container("db", "restarting", "none", 7)), Ok(1));
    // Restarts from before this deployment don't count.
    assert_eq!(look(container("db", "restarting", "none", 8)), Err("db"));
    assert_eq!(look(container("db", "running", "unhealthy", 5)), Err("db"));
    assert_eq!(look(container("other", "running", "healthy", 0)), Ok(1));
}

#[test]
fn what_the_server_misses_is_named() {
    assert!(
        problems("docker=28.1\ncompose=2.40\nedge=true\nedge_network=yes\nsites=yes").is_empty()
    );
    let p = problems("docker=28.1\ncompose=\nedge=false\nedge_network=yes\nsites=");
    assert_eq!(p.len(), 3, "{p:?}");
    let p = problems("docker=\ncompose=\nedge=\nedge_network=\nsites=");
    assert_eq!(
        p.len(),
        1,
        "without Docker nothing else can be known: {p:?}"
    );
}

#[test]
fn the_actions_take_only_names_and_paths_under_the_app_root() {
    let roots = vec![ROOT.to_owned()];
    let id = uuid_string(&[7; 16]);
    let begin = |root: &str, rid: &str| {
        let p = param(&[("root", root), ("rid", rid), ("id", &id)]);
        argv(find("release.remove").unwrap(), &p, &roots)
    };
    assert!(begin(ROOT, "20261230-101500-aaaaaaaa").is_ok());
    for (root, rid) in [
        ("/srv", "a"),
        (ROOT, ".."),
        (ROOT, "a/b"),
        (ROOT, ""),
        (ROOT, "-rf"),
    ] {
        assert!(begin(root, rid).is_err(), "{root} {rid}");
    }
    // Docker names made of several identifiers may be longer than one.
    let long = format!("{}-data", "a".repeat(150));
    let volume = |name: &str| {
        let p = param(&[("name", name), ("slug", "shop"), ("environment", "staging")]);
        argv(find("docker.volume_ensure").unwrap(), &p, &roots)
    };
    assert!(volume(&long).is_ok());
    assert!(volume(&"a".repeat(201)).is_err());
    assert!(volume("a b").is_err());
}

// ---------------------------------------------------------------- a real server

/// Whether the deployment fails after its last step.
static FAIL: AtomicBool = AtomicBool::new(false);

/// S4 to S7, then a stand-in for the steps that come later: it fails, or it ends the
/// deployment (which only succeeds from `health_checking`).
fn then_one_more(_: &Deployment) -> Option<Vec<Step>> {
    let fail = FAIL.load(Ordering::SeqCst);
    let mut list = steps();
    list.push(Step {
        key: if fail {
            "release_tasks.before"
        } else {
            "health.external"
        },
        phase: if fail { "migrating" } else { "health_checking" },
        run: Arc::new(move |_| {
            Box::pin(async move {
                if fail {
                    Err(RpcError::veltrix(
                        "REMOTE_ACTION_FAILED",
                        "a task failed",
                        json!({}),
                    ))
                } else {
                    Ok(json!({}))
                }
            })
        }),
        verify: Arc::new(|_| Box::pin(async { Ok(json!({})) })),
        undo: None,
        undo_partial: false,
        idempotent: false,
        safe_point: true,
    });
    Some(list)
}

struct Server {
    container: String,
    s: Setup,
    digest: String,
    platform: &'static str,
    release: [u8; 16],
}

const RID: &str = "20261230-121500-";

impl Server {
    fn rid(&self) -> String {
        format!("{RID}{}", &self.digest[7..15])
    }

    /// Runs `script` on the server as root.
    fn sh(&self, script: &str) -> Option<String> {
        docker(&["exec", &self.container, "sh", "-c", script], None)
    }

    /// Deploys, and waits for the end.
    async fn deploy(&self, fail: bool) -> Value {
        FAIL.store(fail, Ordering::SeqCst);
        let env = environment_row(&self.s.db, PROJECT, "staging", "staging")
            .await
            .unwrap();
        let id = crate::ipc::secret::uuid_v7_bytes().unwrap();
        let d = Deployment {
            id,
            project: PROJECT,
            slug: "shop".into(),
            environment: "staging".into(),
            environment_id: env,
            env_kind: "staging".into(),
            server: Some([1; 16]),
            release: self.release,
            rid: self.rid(),
            digest: self.digest.clone(),
            platform: self.platform.into(),
            method: "compose".into(),
            app_root: ROOT.into(),
        };
        let file = std::fs::read_to_string(self.s.file("staging")).unwrap();
        self.s
            .scheduler
            .submit(submission(&d, &file))
            .await
            .unwrap();
        for _ in 0..600 {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let job = self.s.scheduler.get(id).await.unwrap().unwrap();
            if matches!(
                job["state"].as_str(),
                Some("succeeded" | "failed" | "cancelled")
            ) {
                break;
            }
        }
        let r = self.s.wait(id, &["succeeded", "failed", "cancelled"]).await;
        assert_eq!(
            self.sh(&format!("ls {ROOT}/.veltrix/deploy.lock 2>/dev/null; true"))
                .as_deref(),
            Some(""),
            "the lock is released"
        );
        for secret in ["p'w$1 x", "k3y-value", "-----CERT-----"] {
            assert!(!r.to_string().contains(secret), "a secret in {r}");
        }
        r
    }

    fn environment(&self, motd: &str) {
        std::fs::write(
            self.s.file("staging"),
            json!({
                "schema_version": 1, "name": "staging", "kind": "staging", "target": "web-1",
                "deploy": { "method": "compose" },
                "domains": [{ "host": "staging.example.com", "primary": true }],
                "variables": { "DB_DATABASE": "shop", "DB_USERNAME": "shop", "MOTD": motd },
                "secrets": [{ "name": "APP_KEY" }, { "name": "DB_PASSWORD" }, { "name": "CERT", "as": "file" }],
            })
            .to_string(),
        )
        .unwrap();
    }

    async fn postgres(&self, version: &str) {
        let project: Value = serde_json::from_str(include_str!(
            "../../../../../schemas/veltrix/v1/examples/laravel/project.json"
        ))
        .unwrap();
        let snapshot = json!({ PROJECT_FILE: project, DEPENDENCIES: { "services": [
            { "name": "db", "engine": "postgresql", "version": version, "role": "primary_database" },
            { "name": "redis", "engine": "redis", "version": "7.4", "role": "queue" },
        ]}});
        self.s
            .db
            .write(move |tx| {
                tx.execute(
                    "INSERT OR REPLACE INTO config_snapshots (config_hash, schema_versions, parsed, created_at) VALUES ('cfg1', '{}', ?1, 't')",
                    [snapshot.to_string()],
                )
                .map(drop)
            })
            .await
            .unwrap();
    }

    fn services(&self) -> String {
        self.sh("docker ps -a --no-trunc --format '{{.Names}} {{.ID}}' --filter label=com.docker.compose.project=shop-staging-svc | sort")
            .unwrap()
    }

    /// The database, over the app network with the app's login.
    fn sql(&self, password: &str, sql: &str) -> Option<String> {
        docker(
            &[
                "exec",
                "-e",
                &format!("PGPASSWORD={password}"),
                &self.container,
                "docker",
                "exec",
                "-e",
                "PGPASSWORD",
                "shop-staging-svc-db-1",
                "sh",
                "-c",
                "psql -h \"$(hostname -i)\" -U shop -d shop -tAc \"$1\"",
                "sh",
                sql,
            ],
            None,
        )
    }
}

/// Ubuntu with systemd, sshd, Docker and Compose in a privileged container; the deploy user in
/// the docker group, its key and host key recorded, and an app image as the release.
async fn server(vault: &Arc<crate::vault::VaultState>) -> (Server, Vec<Cleanup>) {
    let pid = std::process::id();
    let app = format!("veltrix-test-prepare-app:{pid}");
    docker(
        &["build", "-q", "-t", &app, "-"],
        Some("FROM busybox:1.37\nRUN head -c 300000 /dev/urandom > /blob\n"),
    )
    .expect("the app image builds");
    let digest = docker(&["image", "inspect", "--format", "{{.Id}}", &app], None).unwrap();
    let arch = docker(&["info", "--format", "{{.Architecture}}"], None).unwrap();
    let (platform, server_arch) = if arch == "x86_64" {
        ("linux/amd64", "x86_64")
    } else {
        ("linux/arm64", "arm64")
    };
    let dockerfile = "FROM ubuntu:24.04\nRUN apt-get update && apt-get install -y --no-install-recommends \
        systemd systemd-sysv openssh-server docker.io docker-compose-v2 ca-certificates zstd && rm -rf /var/lib/apt/lists/* \
        && systemctl enable ssh docker && useradd -m -s /bin/sh -G docker veltrix && useradd -m other \
        && install -d -o veltrix -g veltrix -m 750 /srv/veltrix /srv/veltrix/_edge /srv/veltrix/_edge/sites\nSTOPSIGNAL SIGRTMIN+3\n";
    let tag = format!("veltrix-test-prepare-server:{pid}");
    docker(&["build", "-q", "-t", &tag, "-"], Some(dockerfile)).expect("the server image builds");
    let container = docker(
        &[
            "run",
            "-d",
            "--privileged",
            "--tmpfs",
            "/run",
            "--tmpfs",
            "/run/lock",
            "-v",
            "/var/lib/docker",
            "-v",
            "/var/lib/containerd",
            "-p",
            "127.0.0.1::22",
            &tag,
            "/sbin/init",
        ],
        None,
    )
    .expect("the server starts");
    let cleanup = vec![
        Cleanup {
            container: container.clone(),
            image: tag,
        },
        Cleanup {
            container: "veltrix-test-prepare-none".into(),
            image: app,
        },
    ];
    let key = crate::ssh::testing::key();
    let public = key.public_key().to_openssh().unwrap();
    docker(
        &[
            "exec", &container, "sh", "-c",
            "install -d -o veltrix -g veltrix -m 700 /home/veltrix/.ssh && printf '%s\\n' \"$1\" > /home/veltrix/.ssh/authorized_keys && chown veltrix:veltrix /home/veltrix/.ssh/authorized_keys",
            "sh", &public,
        ],
        None,
    )
    .unwrap();
    let port: u16 = docker(&["port", &container, "22/tcp"], None)
        .and_then(|o| o.lines().next()?.rsplit(':').next()?.parse().ok())
        .unwrap();
    let mut up = false;
    for _ in 0..150 {
        if crate::ssh::probe("127.0.0.1", port).await.is_ok()
            && docker(
                &["exec", &container, "docker", "info", "-f", "{{.ID}}"],
                None,
            )
            .is_some()
        {
            up = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(up, "sshd and Docker answer");

    let s = setup_steps(
        "deploy-prepare",
        Some(Arc::clone(vault)),
        serverlock::Timing::default(),
        then_one_more,
    )
    .await;
    s.runtime
        .set(crate::runtime::detect(&crate::runtime::Search::system(), None).await);
    let release = [32u8; 16];
    let rid = format!("{RID}{}", &digest[7..15]);
    let facts = json!({
        "users": { "veltrix_user": true },
        "docker": { "installed": true, "compose": "2.40.0", "version": "28.5.1", "edge_network": true },
        "ports": { "80": { "in_use": true, "process": "docker-proxy" }, "443": { "in_use": true, "process": "docker-proxy" } },
    })
    .to_string();
    let (d, bundle) = (
        digest.clone(),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../catalogue/bundles/2026.12.1"
        ),
    );
    s.db.write(move |tx| {
        tx.execute(
            "INSERT INTO releases (id, project_id, rid, run_id, commit_sha, config_hash, dependencies_hash, catalogue_version,
               digest, digest_kind, platform, resolved_images, smoke_test, author, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'cfg1', 'dep1', '2026.12.1', ?6, 'image_id', ?7, '[]', 'passed', 'Ada', 't')",
            rusqlite::params![release.as_slice(), PROJECT.as_slice(), rid, [20u8; 16].as_slice(), "a".repeat(40), d, platform],
        )?;
        tx.execute(
            "INSERT INTO catalogue_versions (version, sequence, published_at, expires_at, key_id, manifest_sha256, local_path, is_head, source, fetched_at)
             VALUES ('2026.12.1', 1, 't', 't', 'k', 'm', ?1, 1, 'baseline', 't')",
            [bundle],
        )?;
        tx.execute(
            "INSERT INTO servers (id, label, host, port, admin_user, arch, created_at) VALUES (?1, 'web-1', '127.0.0.1', ?2, 'veltrix', ?3, 't')",
            rusqlite::params![[1u8; 16].as_slice(), port, server_arch],
        )?;
        tx.execute(
            "INSERT INTO inspection_reports (id, server_id, scope, facts, inspection_hash, verdicts, created_at)
             VALUES (?1, ?2, 'full', ?3, 'h', '{}', 't')",
            rusqlite::params![[2u8; 16].as_slice(), [1u8; 16].as_slice(), facts],
        )
        .map(drop)
    })
    .await
    .unwrap();
    let crate::vault::VaultState::Ready(v) = vault.as_ref() else {
        unreachable!()
    };
    let row = crate::hostkeys::server(&s.db, [1; 16]).await.unwrap();
    crate::serverkeys::store_for(
        &s.db,
        v,
        &row,
        &key,
        "server.deploy_key.generate",
        false,
        PROJECT,
        crate::serverkeys::Role::Deploy,
    )
    .await
    .unwrap();
    let probe = crate::ssh::probe("127.0.0.1", port).await.unwrap();
    crate::hostkeys::pin(
        &s.db,
        [1; 16],
        &probe,
        PROJECT,
        crate::hostkeys::How::Confirmed,
    )
    .await
    .unwrap();
    (
        Server {
            container,
            s,
            digest,
            platform,
            release,
        },
        cleanup,
    )
}

/// Steps S4 to S7 as real deployments to a real server (E29-03 part 2). Runs when
/// `VELTRIX_TEST_DOCKER_HOST` names `ubuntu` (CI's Linux engine job): it downloads PostgreSQL
/// and Redis on the server.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_server_is_prepared_and_put_back() {
    let wanted = std::env::var("VELTRIX_TEST_DOCKER_HOST").unwrap_or_default();
    if !wanted.split(',').any(|w| w.trim() == "ubuntu") {
        eprintln!("skipped: set VELTRIX_TEST_DOCKER_HOST=ubuntu to run it");
        return;
    }
    let t = TempDir::new("deploy-prepare-vault");
    let store = crate::vault::FileKeyStore::new(t.path().join("test-vault.key"));
    let vault = Arc::new(crate::vault::VaultState::Ready(
        crate::vault::Vault::open(t.path(), &store).unwrap(),
    ));
    let (srv, _cleanup) = server(&vault).await;
    let crate::vault::VaultState::Ready(v) = vault.as_ref() else {
        unreachable!()
    };
    let scope = crate::secrets::Scope::Environment("staging".into());
    let set = |name: &'static str, value: &'static str| {
        let (db, scope) = (Arc::clone(&srv.s.db), scope.clone());
        async move {
            let value = SecretString::from(value.to_owned());
            crate::secrets::set(&db, v, PROJECT, &scope, name, &value, [3; 16])
                .await
                .unwrap();
        }
    };
    set("APP_KEY", "k3y-value").await;
    set("DB_PASSWORD", "p'w$1 x").await;
    set("CERT", "-----CERT-----\nabc\n").await;
    srv.environment("one");
    srv.postgres("17").await;
    let rid = srv.rid();
    let image = format!(
        "docker image inspect -f x veltrix.local/shop:{rid} >/dev/null 2>&1 && echo yes || echo no"
    );
    let left = format!(
        "ls -d {ROOT}/releases/{rid} {ROOT}/env/{rid}.env {ROOT}/secrets/{rid} /srv/veltrix/_edge/sites/* 2>/dev/null | wc -l"
    );

    // 1. No edge proxy: refused before anything is sent.
    let d = srv.deploy(false).await;
    assert_eq!(d["failure_code"], "DEPLOY_SERVER_NOT_READY", "{d}");
    assert_eq!(keys(&d), ["server.check failed"]);
    assert_eq!(srv.sh(&image).as_deref(), Some("no"));
    srv.sh("docker network create veltrix-edge && docker run -d --name veltrix-edge --network veltrix-edge busybox:1.37 sleep infinity")
        .expect("an edge container");

    // 2. A failure after S7: everything of this release is gone again, the services stay.
    let d = srv.deploy(true).await;
    assert_eq!(
        keys(&d),
        [
            "server.check succeeded",
            "transfer.image succeeded",
            "config.write succeeded",
            "services.ensure succeeded",
            "release_tasks.before failed",
            "config.write undone",
            "transfer.image undone",
        ],
        "{d}"
    );
    assert_eq!(srv.sh(&left).as_deref(), Some("0"));
    assert_eq!(srv.sh(&image).as_deref(), Some("no"));
    let services = srv.services();
    assert_eq!(services.lines().count(), 2, "{services}");
    assert!(
        srv.sql(
            "p'w$1 x",
            "CREATE TABLE kept (n int); INSERT INTO kept VALUES (42)"
        )
        .is_some()
    );
    assert!(
        srv.sql("wrong", "SELECT 1").is_none(),
        "the password is checked"
    );

    // 3. It goes through: the files are the deploy user's, private where they must be.
    let d = srv.deploy(false).await;
    assert_eq!(d["state"], "succeeded", "{d}");
    let stat = srv
        .sh(&format!(
            "cd {ROOT} && stat -c '%n %a %U' releases/{rid} releases/{rid}/compose.yaml env env/{rid}.env env/services.env secrets secrets/{rid} secrets/{rid}/CERT services/compose.yaml /srv/veltrix/_edge/sites/*"
        ))
        .unwrap();
    assert_eq!(
        stat.lines().collect::<Vec<_>>(),
        [
            format!("releases/{rid} 750 veltrix"),
            format!("releases/{rid}/compose.yaml 640 veltrix"),
            "env 700 veltrix".into(),
            format!("env/{rid}.env 600 veltrix"),
            "env/services.env 600 veltrix".into(),
            "secrets 700 veltrix".into(),
            format!("secrets/{rid} 700 veltrix"),
            format!("secrets/{rid}/CERT 444 veltrix"),
            "services/compose.yaml 640 veltrix".into(),
            "/srv/veltrix/_edge/sites/shop-staging.caddy.next 640 veltrix".into(),
        ]
    );
    assert!(
        srv.sh(&format!("su other -c 'cat {ROOT}/secrets/{rid}/CERT'"))
            .is_none(),
        "another server user can't read a file secret"
    );
    assert_eq!(srv.services(), services, "the services weren't touched");
    assert_eq!(
        srv.sql("p'w$1 x", "SELECT n FROM kept").as_deref(),
        Some("42")
    );
    // The release's own Compose file finds its network, volumes and env file.
    assert!(
        srv.sh(&format!(
            "su veltrix -c 'cd {ROOT}/releases/{rid} && docker compose config -q'"
        ))
        .is_some()
    );

    // 4. The same release again, with other settings, then a failure: the folder is from an
    // earlier deployment and the image was there, so both stay. A changed password doesn't
    // restart the database, nor change it there.
    srv.environment("two");
    set("DB_PASSWORD", "another-password").await;
    let d = srv.deploy(true).await;
    assert_eq!(d["failure_code"], "REMOTE_ACTION_FAILED", "{d}");
    assert_eq!(
        srv.sh(&format!("grep -c two {ROOT}/env/{rid}.env"))
            .as_deref(),
        Some("1")
    );
    assert_eq!(srv.sh(&image).as_deref(), Some("yes"));
    assert_eq!(srv.services(), services);
    assert_eq!(
        srv.sql("p'w$1 x", "SELECT n FROM kept").as_deref(),
        Some("42")
    );

    // 5. A database version change is refused, and nothing restarts.
    srv.postgres("16").await;
    let d = srv.deploy(false).await;
    assert_eq!(d["failure_code"], "DEPLOY_SERVER_NOT_READY", "{d}");
    assert_eq!(srv.services(), services);
    srv.postgres("17").await;

    // 6. A service that keeps crashing stops it, and this release's files go.
    srv.sh("docker stop shop-staging-svc-redis-1 && echo broken > \"$(docker volume inspect -f '{{.Mountpoint}}' shop-staging-redis-data)/appendonlydir/appendonly.aof.manifest\"")
        .unwrap();
    let d = srv.deploy(false).await;
    assert_eq!(d["failure_code"], "DEPLOY_SERVICE_UNHEALTHY", "{d}");
    assert_eq!(
        srv.sql("p'w$1 x", "SELECT n FROM kept").as_deref(),
        Some("42")
    );

    // 7. The running release is never replaced in place.
    srv.sh(&format!(
        "docker run -d --label com.docker.compose.project=shop-staging-{} --label com.docker.compose.service=web busybox:1.37 sleep infinity",
        &srv.digest[7..15]
    ))
    .unwrap();
    let d = srv.deploy(false).await;
    assert_eq!(d["failure_code"], "DEPLOY_RELEASE_RUNNING", "{d}");
    assert_eq!(keys(&d), ["server.check failed"]);
}
