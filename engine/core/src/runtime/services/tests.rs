use std::sync::Mutex;

use super::*;
use crate::runtime::container::{Exit, Network, Spec, run_with_secrets};
use crate::test_support::TempDir;

const D: &str = "sha256:1111111111111111111111111111111111111111111111111111111111111111";

/// A catalogue `images.json` with fake pins, for the unit tests.
fn fake_catalogue() -> Value {
    let entry = |r: &str| json!({ "ref": r, "index_digest": D, "platforms": { "linux/amd64": D, "linux/arm64": D } });
    json!({
        "catalogue:postgresql-17": entry("docker.io/library/postgres:17-bookworm"),
        "catalogue:mysql-8.4": entry("docker.io/library/mysql:8.4"),
        "catalogue:redis-7.4": entry("docker.io/library/redis:7.4-bookworm"),
    })
}

fn req(name: &str, image: &str, env: &[(&str, &str)]) -> Requested {
    Requested {
        name: name.into(),
        image: image.into(),
        env: env
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect(),
    }
}

fn no_protect() -> impl Fn(&str, &SecretString) -> bool + Send + Sync {
    |_: &str, _: &SecretString| true
}

#[test]
fn a_stage_lists_its_services() {
    let r = requested(&json!([
        { "name": "database", "image": "catalogue:postgresql-17", "env": { "POSTGRES_DB": "testing", "N": 1 } },
        { "name": "cache", "image": "catalogue:redis-7.4" },
        { "image": "no-name" }
    ]));
    assert_eq!(r.len(), 2);
    assert_eq!(r[0].env["POSTGRES_DB"], "testing");
    assert_eq!(r[0].env["N"], "1");
    assert!(r[1].env.is_empty());
}

#[test]
fn images_are_catalogue_or_pinned() {
    let c = fake_catalogue();
    assert!(matches!(
        resolve_image("catalogue:postgresql-17", Some(&c)),
        Ok(ImageRef::Catalogue { id, .. }) if id == "postgresql-17"
    ));
    let pinned = format!("docker.io/library/postgres:17@{D}");
    assert_eq!(
        resolve_image(&pinned, Some(&c)).unwrap(),
        ImageRef::Pinned(pinned.clone())
    );
    for bad in [
        "catalogue:postgresql-99",
        "postgres:17",
        "docker.io/library/postgres:17@sha256:abc",
        "-x@sha256:1111111111111111111111111111111111111111111111111111111111111111",
    ] {
        let e = resolve_image(bad, Some(&c)).unwrap_err();
        assert_eq!(e.data["code"], "RUNTIME_PROFILE_REFUSED", "{bad}");
    }
    assert!(
        resolve_image("catalogue:redis-7.4", None).is_err(),
        "no catalogue"
    );
    assert_eq!(engine_of("postgresql-17"), Some("postgresql"));
    assert_eq!(engine_of("mariadb-11.4"), Some("mariadb"));
    assert_eq!(engine_of("node-24"), None);
}

#[test]
fn the_password_goes_into_a_service_url_once() {
    let p = "0123abcd";
    assert_eq!(
        url_with_password("postgresql://postgres@database:5432/testing", "database", p).as_deref(),
        Some("postgresql://postgres:0123abcd@database:5432/testing")
    );
    assert_eq!(
        url_with_password("mysql://root@database/testing", "database", p).as_deref(),
        Some("mysql://root:0123abcd@database/testing")
    );
    for (url, svc) in [
        (
            "postgresql://postgres:own@database:5432/testing",
            "database",
        ),
        ("postgresql://postgres@other:5432/testing", "database"),
        ("file:./test.db", "database"),
        ("postgresql://database:5432/testing", "database"),
    ] {
        assert_eq!(url_with_password(url, svc, p), None, "{url}");
    }
    let a = password().unwrap();
    let b = password().unwrap();
    assert_eq!(a.len(), 32);
    assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(a, b);
}

#[test]
fn databases_get_a_generated_password_and_the_stage_gets_it_masked() {
    let c = fake_catalogue();
    let stage_env = BTreeMap::from([(
        "DATABASE_URL".to_owned(),
        "postgresql://postgres@database:5432/testing".to_owned(),
    )]);
    let protected = Mutex::new(Vec::<String>::new());
    let protect = |n: &str, _: &SecretString| {
        protected.lock().unwrap().push(n.to_owned());
        true
    };
    let p = plan(
        &[
            req(
                "database",
                "catalogue:postgresql-17",
                &[("POSTGRES_DB", "testing")],
            ),
            req("cache", "catalogue:redis-7.4", &[]),
        ],
        Some(&c),
        &stage_env,
        &protect,
    )
    .unwrap();
    let db = &p.services[0];
    let generated = db.env["POSTGRES_PASSWORD"].expose_secret().to_owned();
    assert_eq!(generated.len(), 32);
    assert_eq!(db.env["POSTGRES_DB"].expose_secret(), "testing");
    assert_eq!(
        db.health.as_ref().map(|(t, d)| (t[1].as_str(), *d)),
        Some(("pg_isready", Duration::from_secs(60)))
    );
    let stage: Vec<(&str, String)> = p
        .stage
        .iter()
        .map(|s| (s.name.as_str(), s.value.expose_secret().to_owned()))
        .collect();
    assert_eq!(
        stage,
        [
            ("DB_PASSWORD", generated.clone()),
            (
                "DATABASE_URL",
                format!("postgresql://postgres:{generated}@database:5432/testing")
            ),
        ]
    );
    assert!(p.stage.iter().all(|s| !s.as_file));
    assert_eq!(*protected.lock().unwrap(), ["DATABASE_PASSWORD"]);
    // Redis: no credentials, its own health check.
    assert!(p.services[1].env.is_empty());
    assert_eq!(p.services[1].health.as_ref().unwrap().0[1], "redis-cli");
}

#[test]
fn a_pipeline_that_manages_credentials_keeps_them() {
    let c = fake_catalogue();
    for env in [
        vec![("MYSQL_ROOT_PASSWORD", "own")],
        vec![("MYSQL_ALLOW_EMPTY_PASSWORD", "yes")],
    ] {
        let p = plan(
            &[req("database", "catalogue:mysql-8.4", &env)],
            Some(&c),
            &BTreeMap::new(),
            &no_protect(),
        )
        .unwrap();
        assert_eq!(p.services[0].env.len(), 1, "{env:?}");
        assert!(p.stage.is_empty(), "{env:?}");
    }
    // A pinned image outside the catalogue: no pack, so no password and no health check.
    let p = plan(
        &[req(
            "database",
            &format!("docker.io/library/postgres:17@{D}"),
            &[],
        )],
        Some(&c),
        &BTreeMap::new(),
        &no_protect(),
    )
    .unwrap();
    assert!(p.services[0].env.is_empty() && p.services[0].health.is_none() && p.stage.is_empty());
    // Two services can't share a name.
    let e = plan(
        &[
            req("database", "catalogue:redis-7.4", &[]),
            req("database", "catalogue:redis-7.4", &[]),
        ],
        Some(&c),
        &BTreeMap::new(),
        &no_protect(),
    )
    .unwrap_err();
    assert_eq!(e.data["code"], "RUNTIME_PROFILE_REFUSED");
}

// ---- With a real runtime ---------------------------------------------------------------------

/// Real pins (looked up 2026-12-15; the same index digests as `fixtures/laravel/boot-images.json`).
fn real_catalogue() -> Value {
    json!({
        "catalogue:postgresql-17": {
            "ref": "docker.io/library/postgres:17-bookworm",
            "index_digest": "sha256:1eff563f6c868b9b433566e9f3cf6e5c79fbd3b95bf70ec7277d376cdbfc50d7",
            "platforms": {
                "linux/amd64": "sha256:c7a16500f728a9c09731e772f228ee7a29615585e8019772f05b620522f62d03",
                "linux/arm64": "sha256:f3f92abad8b8105cb7e2bb5d76433640025be3221ce9758ba0ebcf0e115a73a9"
            }
        },
        "catalogue:redis-7.4": {
            "ref": "docker.io/library/redis:7.4-bookworm",
            "index_digest": "sha256:6b645a37f49b0546582468706b32e71a8b7fbb5ba4583d0f9e27a8004716b738",
            "platforms": {
                "linux/amd64": "sha256:db5f4f7bb77caf012de2902f3b4667ff020a9e6b67e4216a027b58f72ba90eb4",
                "linux/arm64": "sha256:df04e13396da9c0e281d6aa446c9546050659f4d57c1b6b1bc5010822da37020"
            }
        }
    })
}

/// PostgreSQL with a generated password and Redis start on the run's internal network and are
/// healthy before the stage; the stage reaches both by name, logs in with the password it was
/// given (not an empty one), and nothing is left afterwards.
#[tokio::test(flavor = "multi_thread")]
async fn real_services_start_healthy_with_throw_away_credentials() {
    let detected = crate::test_support::test_runtime().await;
    let Some((i, docker)) = detected.selected.clone() else {
        eprintln!("no container runtime: skipped");
        return;
    };
    let Some(info) = detected.reports[i].info.clone() else {
        return;
    };
    if info.os != "linux" {
        eprintln!("{} runs {} containers: skipped", info.product, info.os);
        return;
    }
    let host = Host::of(&docker, &info.product).await.unwrap();
    let platform = crate::runtime::image::platform(&info.os, &info.arch);
    let dir = TempDir::new("services-real");
    let worktrees = dir.path().join("worktrees");
    std::fs::create_dir_all(&worktrees).unwrap();
    let run = crate::ipc::secret::uuid_v7_bytes().unwrap();
    let labels = Labels {
        install: "test-install-services".into(),
        job: run,
        run: Some(run),
        project: None,
    };
    let networks = crate::runtime::container::create_run_networks(&docker, &labels)
        .await
        .unwrap();
    let catalogue = real_catalogue();
    let stage_env = BTreeMap::from([(
        "DATABASE_URL".to_owned(),
        "postgresql://postgres@database:5432/testing".to_owned(),
    )]);
    let p = plan(
        &[
            req(
                "database",
                "catalogue:postgresql-17",
                &[("POSTGRES_DB", "testing")],
            ),
            req("cache", "catalogue:redis-7.4", &[]),
        ],
        Some(&catalogue),
        &stage_env,
        &no_protect(),
    )
    .unwrap();
    let token = CancelToken::new();
    let log_lines = Mutex::new(Vec::<String>::new());
    let log = |l: &str| log_lines.lock().unwrap().push(l.to_owned());
    let started = start(
        &docker, &host, &worktrees, &p, &networks, None, &labels, &platform, &token, &log,
    )
    .await
    .unwrap_or_else(|e| panic!("{e:?}\n{}", log_lines.lock().unwrap().join("\n")));
    assert_eq!(started.containers.len(), 2);
    let logged = log_lines.lock().unwrap().join("\n");
    assert!(logged.contains("the service database is ready"), "{logged}");
    assert!(logged.contains("the service cache is ready"), "{logged}");

    // The stage: the same postgres image as a client, on the internal network, with the
    // password delivered as a secret. A wrong (empty) password must fail.
    let pg_image = match &p.services[0].image {
        ImageRef::Catalogue { pinned, .. } => pinned.reference(),
        ImageRef::Pinned(r) => r.clone(),
    };
    let check = "PGPASSWORD=\"$DB_PASSWORD\" psql -h database -U postgres -d testing -tAc 'select 40+2'; \
                 PGPASSWORD= psql -h database -U postgres -d testing -tAc 'select 1' >/dev/null 2>&1 && echo empty-accepted || echo empty-refused; \
                 psql \"$DATABASE_URL\" -tAc 'select 7'; \
                 (exec 3<>/dev/tcp/cache/6379 && printf 'PING\\r\\n' >&3 && head -c 7 <&3) 2>/dev/null || echo no-cache";
    let stage = Spec {
        image: pg_image,
        cmd: vec!["bash".into(), "-c".into(), check.into()],
        env: vec![],
        workdir: None,
        mounts: vec![],
        network: Network::Internal(networks.internal.clone()),
        extra_caps: vec![],
        memory: None,
        nano_cpus: None,
        labels: Labels {
            job: [0x61; 16],
            ..labels.clone()
        },
        dns: None,
    };
    let lines = Mutex::new(Vec::<String>::new());
    let exit = run_with_secrets(
        &docker,
        &stage,
        &host,
        &worktrees,
        &format!("veltrix-test-svc-stage-{}", uuid_string(&run)),
        &p.stage,
        &token,
        &|_, l| lines.lock().unwrap().push(l.to_owned()),
    )
    .await
    .unwrap();
    let text = lines.into_inner().unwrap().join("\n");
    stop(&docker, &started).await;
    let _ = crate::runtime::container::remove_labelled(&docker, "test-install-services", run).await;
    assert_eq!(exit, Exit::Code(0), "{text}");
    let out: Vec<&str> = text.lines().map(str::trim).collect();
    assert!(
        out.contains(&"42"),
        "logged in with the generated password: {text}"
    );
    assert!(out.contains(&"empty-refused"), "{text}");
    assert!(out.contains(&"7"), "DATABASE_URL carries it: {text}");
    assert!(text.contains("+PONG"), "reaches Redis by name: {text}");
    for name in &started.containers {
        assert!(
            docker
                .inspect_container(
                    name,
                    None::<bollard::query_parameters::InspectContainerOptions>
                )
                .await
                .is_err(),
            "{name} removed"
        );
    }
}

/// A service that can't become healthy fails with its log lines, and is removed.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_service_that_exits_is_reported_and_removed() {
    let detected = crate::test_support::test_runtime().await;
    let Some((i, docker)) = detected.selected.clone() else {
        return;
    };
    let Some(info) = detected.reports[i].info.clone() else {
        return;
    };
    if info.os != "linux" {
        return;
    }
    let host = Host::of(&docker, &info.product).await.unwrap();
    let platform = crate::runtime::image::platform(&info.os, &info.arch);
    let dir = TempDir::new("services-bad");
    let worktrees = dir.path().join("worktrees");
    std::fs::create_dir_all(&worktrees).unwrap();
    let run = crate::ipc::secret::uuid_v7_bytes().unwrap();
    let labels = Labels {
        install: "test-install-services".into(),
        job: run,
        run: Some(run),
        project: None,
    };
    let networks = crate::runtime::container::create_run_networks(&docker, &labels)
        .await
        .unwrap();
    // PostgreSQL refuses to start when it's told to use password authentication with no
    // password at all.
    let p = plan(
        &[req(
            "database",
            "catalogue:postgresql-17",
            &[("POSTGRES_HOST_AUTH_METHOD", "scram-sha-256")],
        )],
        Some(&real_catalogue()),
        &BTreeMap::new(),
        &no_protect(),
    )
    .unwrap();
    let e = start(
        &docker,
        &host,
        &worktrees,
        &p,
        &networks,
        None,
        &labels,
        &platform,
        &CancelToken::new(),
        &|_| {},
    )
    .await
    .unwrap_err();
    let _ = crate::runtime::container::remove_labelled(&docker, "test-install-services", run).await;
    assert_eq!(e.data["code"], "RUNTIME_SERVICE_UNHEALTHY", "{e:?}");
    assert!(
        e.data["details"]["log"]
            .as_array()
            .is_some_and(|l| !l.is_empty()),
        "{e:?}"
    );
    assert!(
        docker
            .inspect_container(
                &container_name(&labels, "database"),
                None::<bollard::query_parameters::InspectContainerOptions>
            )
            .await
            .is_err()
    );
}
