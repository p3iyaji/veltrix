use std::sync::Mutex;

use super::*;
use crate::runtime::build::{Output, Tool};
use crate::test_support::TempDir;

const D: &str = "sha256:1111111111111111111111111111111111111111111111111111111111111111";

fn example(name: &str, file: &str) -> Value {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../schemas/veltrix/v1/examples")
        .join(name)
        .join(file);
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}

fn fake_catalogue() -> Value {
    let entry = |r: &str| json!({ "ref": r, "index_digest": D, "platforms": { "linux/amd64": D, "linux/arm64": D } });
    json!({
        "catalogue:mysql-8.4": entry("docker.io/library/mysql:8.4"),
        "catalogue:postgresql-17": entry("docker.io/library/postgres:17-bookworm"),
        "catalogue:redis-7.4": entry("docker.io/library/redis:7.4-bookworm"),
    })
}

#[test]
fn a_laravel_app_gets_its_services_a_key_and_production_settings() {
    let vars = BTreeMap::from([
        ("APP_NAME".to_owned(), "Example".to_owned()),
        ("DB_HOST".to_owned(), "prod-db.example.com".to_owned()),
    ]);
    let p = plan(
        &example("laravel", "project.json"),
        &example("laravel", "dependencies.json"),
        &vars,
        Some(&fake_catalogue()),
    )
    .unwrap()
    .unwrap();
    let names: Vec<&str> = p
        .services
        .services
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(names, ["mysql", "redis"]);
    let e = &p.env;
    assert_eq!(e["APP_NAME"], "Example", "the environment's variables");
    assert_eq!(e["DB_HOST"], "mysql", "the throw-away service wins");
    assert_eq!(e["DB_PORT"], "3306");
    assert_eq!(e["DB_CONNECTION"], "mysql");
    assert_eq!(
        (e["DB_DATABASE"].as_str(), e["DB_USERNAME"].as_str()),
        ("smoke", "root")
    );
    let generated = p.services.services[0].env["MYSQL_ROOT_PASSWORD"]
        .expose_secret()
        .to_owned();
    assert_eq!(e["DB_PASSWORD"], generated);
    assert_eq!(
        (e["REDIS_HOST"].as_str(), e["REDIS_PORT"].as_str()),
        ("redis", "6379")
    );
    assert_eq!(e["APP_KEY"].len(), 32);
    assert_eq!(
        (e["APP_ENV"].as_str(), e["APP_DEBUG"].as_str()),
        ("production", "false")
    );
    assert_eq!(
        p.migrate.as_deref(),
        Some(
            &[
                "php".to_owned(),
                "artisan".into(),
                "migrate".into(),
                "--force".into()
            ][..]
        )
    );
    assert_eq!(p.web_command, None, "the image's own command");
    assert_eq!(p.port, 8080);
    assert_eq!(p.health.path, "/up");
    assert_eq!(p.health.expected, [200]);
    assert_eq!(
        (p.health.retries, p.health.start_period),
        (12, Duration::from_secs(10))
    );
    assert_eq!(p.sqlite_dir, None);
}

#[test]
fn a_node_app_gets_a_database_url_with_the_password() {
    let p = plan(
        &example("nextjs", "project.json"),
        &example("nextjs", "dependencies.json"),
        &BTreeMap::new(),
        Some(&fake_catalogue()),
    )
    .unwrap()
    .unwrap();
    let pw = p.services.services[0].env["POSTGRES_PASSWORD"]
        .expose_secret()
        .to_owned();
    assert_eq!(
        p.env["DATABASE_URL"],
        format!("postgresql://postgres:{pw}@postgres:5432/smoke")
    );
    assert_eq!(p.env["REDIS_URL"], "redis://redis:6379");
    assert_eq!(
        (p.env["PORT"].as_str(), p.env["HOST"].as_str()),
        ("3000", "0.0.0.0")
    );
    assert_eq!(p.env["NODE_ENV"], "production");
    assert!(!p.env.contains_key("APP_KEY"));
    assert_eq!(
        p.migrate.as_ref().unwrap()[..2],
        ["pnpm".to_owned(), "exec".into()]
    );
    assert_eq!(p.health.path, "/api/health");
}

#[test]
fn sqlite_gets_a_volume_and_static_sites_are_not_run() {
    let mut deps = example("laravel", "dependencies.json");
    deps["services"] =
        json!([{ "name": "sqlite", "engine": "sqlite", "role": "primary_database" }]);
    let p = plan(
        &example("laravel", "project.json"),
        &deps,
        &BTreeMap::new(),
        Some(&fake_catalogue()),
    )
    .unwrap()
    .unwrap();
    assert!(p.services.services.is_empty());
    assert_eq!(p.sqlite_dir, Some("/app/database/data"));
    assert_eq!(p.env["DB_CONNECTION"], "sqlite");
    assert_eq!(p.env["DB_DATABASE"], "/app/database/data/database.sqlite");

    let why = plan(
        &example("vite-spa", "project.json"),
        &json!({}),
        &BTreeMap::new(),
        None,
    )
    .unwrap()
    .unwrap_err();
    assert!(why.contains("static"), "{why}");
    assert_eq!(Report::not_run(&why).json()["outcome"], "not_run");
}

#[test]
fn the_health_check_and_probe() {
    let h = Health::from_project(&json!({
        "path": "/up", "expected_status": [200, 204], "timeout": "3s",
        "interval": "2s", "retries": 4, "start_period": "1m30s"
    }));
    assert_eq!(h.start_period, Duration::from_secs(90));
    assert_eq!(h.expected, [200, 204]);
    let s = probe_script(&h, 8080);
    assert!(s.starts_with("sleep 90;"), "{s}");
    assert!(s.contains("http://web:8080/up"), "{s}");
    assert!(s.contains("\" 200 204 \""), "{s}");
    assert!(s.contains("-T 3"), "{s}");
    let d = Health::from_project(&Value::Null);
    assert_eq!(
        (d.path.as_str(), d.retries, d.expected.clone()),
        ("/", 12, vec![200])
    );
    assert!(safe_path("/up") && safe_path("/api/health?x=1"));
    assert!(!safe_path("/up';rm -rf /;'") && !safe_path("up") && !safe_path("/a b"));
}

// ---- With a real runtime ---------------------------------------------------------------------

#[derive(Default)]
struct Captured(Mutex<Vec<String>>);

impl Output for Captured {
    fn line(&self, _: crate::joblogs::Stream, line: &str) {
        self.0.lock().unwrap().push(line.to_owned());
    }
    fn protect(&self, _: &str, _: &secrecy::SecretString) -> bool {
        true
    }
}

/// A tiny "app" image: PostgreSQL's client, busybox (the static musl build, which runs on any
/// libc) for a web server. `app-migrate` creates a
/// table with the credentials it was given (`app-rollback` drops it); `app-web` refuses to start without that table,
/// then serves `/up`.
const APP_DOCKERFILE: &str = r#"FROM docker.io/library/postgres:17-bookworm@sha256:1eff563f6c868b9b433566e9f3cf6e5c79fbd3b95bf70ec7277d376cdbfc50d7
COPY --from=docker.io/library/busybox:1.37-musl@sha256:76e21d467a658d1a75691e72c2d0c093473635a8ae3a8eb4f7bd5b26954d5f7f /bin/busybox /usr/local/bin/busybox
RUN mkdir -p /www && echo ok > /www/up \
 && printf '#!/bin/sh\nexec psql "postgresql://$DB_USERNAME:$DB_PASSWORD@$DB_HOST:$DB_PORT/$DB_DATABASE" -v ON_ERROR_STOP=1 -c "create table smoke_ok (x int)"\n' > /usr/local/bin/app-migrate \
 && printf '#!/bin/sh\npsql "postgresql://$DB_USERNAME:$DB_PASSWORD@$DB_HOST:$DB_PORT/$DB_DATABASE" -v ON_ERROR_STOP=1 -c "select * from smoke_ok" || exit 3\nexec busybox httpd -f -p 8080 -h /www\n' > /usr/local/bin/app-web \
 && printf '#!/bin/sh\nexec psql "postgresql://$DB_USERNAME:$DB_PASSWORD@$DB_HOST:$DB_PORT/$DB_DATABASE" -v ON_ERROR_STOP=1 -c "drop table smoke_ok"\n' > /usr/local/bin/app-rollback \
 && chmod 755 /usr/local/bin/app-migrate /usr/local/bin/app-web /usr/local/bin/app-rollback
"#;

fn app_project(migrate: &str, health: &str) -> Value {
    json!({
        "app": { "language": "php", "framework": "laravel", "type": "server" },
        "processes": {
            "web": {
                "command": ["/usr/local/bin/app-web"],
                "port": 8080,
                "health_check": { "path": health, "interval": "1s", "retries": 5, "start_period": "1s", "timeout": "2s" }
            },
            "release_tasks": [{ "name": "migrate", "command": [migrate] }]
        },
        "migrations": { "tool": "laravel", "release_task": "migrate" }
    })
}

fn real_catalogue() -> Value {
    json!({
        "catalogue:postgresql-17": {
            "ref": "docker.io/library/postgres:17-bookworm",
            "index_digest": "sha256:1eff563f6c868b9b433566e9f3cf6e5c79fbd3b95bf70ec7277d376cdbfc50d7",
            "platforms": {
                "linux/amd64": "sha256:c7a16500f728a9c09731e772f228ee7a29615585e8019772f05b620522f62d03",
                "linux/arm64": "sha256:f3f92abad8b8105cb7e2bb5d76433640025be3221ce9758ba0ebcf0e115a73a9"
            }
        }
    })
}

/// Builds the tiny app, then smoke-tests it: passing; a migration that fails; a health path
/// that doesn't answer 200. Nothing is left on the runtime but the image, which is removed.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_image_is_smoke_tested() {
    let detected = crate::test_support::test_runtime().await;
    let Some((i, docker)) = detected.selected.clone() else {
        eprintln!("no container runtime: skipped");
        return;
    };
    let report = &detected.reports[i];
    let Some(info) = report.info.clone() else {
        return;
    };
    if info.os != "linux" {
        eprintln!("{} runs {} containers: skipped", info.product, info.os);
        return;
    }
    let Some(tool) = Tool::find(&info.product, &report.candidate.url).await else {
        eprintln!("no build CLI: skipped");
        return;
    };
    let host = Host::of(&docker, &info.product).await.unwrap();
    let platform = crate::runtime::image::platform(&info.os, &info.arch);
    let dir = TempDir::new("smoke-real");
    let worktrees = dir.path().join("worktrees");
    let ctx = worktrees.join("app");
    std::fs::create_dir_all(&ctx).unwrap();
    std::fs::write(ctx.join("Dockerfile"), APP_DOCKERFILE).unwrap();
    let install = "test-install-smoke";
    let job = crate::ipc::secret::uuid_v7_bytes().unwrap();
    let tag = format!("veltrix.local/test-smoke:{}", uuid_string(&job));
    let labels = Labels {
        install: install.into(),
        job,
        run: None,
        project: None,
    };
    let out = Captured::default();
    crate::runtime::build::build(
        &tool,
        &report.candidate.url,
        &worktrees,
        &crate::runtime::build::Request {
            context: &ctx,
            dockerfile: None,
            platform: &platform,
            tag: Some(&tag),
            secrets: &[],
            no_cache: false,
            labels: &labels,
        },
        &CancelToken::new(),
        &out,
    )
    .await
    .unwrap_or_else(|e| panic!("{e:?}\n{}", out.0.lock().unwrap().join("\n")));

    let deps = json!({ "services": [{ "name": "database", "engine": "postgresql", "version": "17", "role": "primary_database" }] });
    let run_with = |project: Value, n: u8, rollback: Option<Vec<String>>| {
        let (docker, host, worktrees, tag, platform, deps) = (
            docker.clone(),
            host.clone(),
            worktrees.clone(),
            tag.clone(),
            platform.clone(),
            deps.clone(),
        );
        async move {
            let mut id = crate::ipc::secret::uuid_v7_bytes().unwrap();
            id[15] = n;
            let labels = Labels {
                install: install.into(),
                job: id,
                run: Some(id),
                project: None,
            };
            let catalogue = real_catalogue();
            let mut p = plan(&project, &deps, &BTreeMap::new(), Some(&catalogue))
                .unwrap()
                .unwrap();
            p.rollback = rollback;
            let r = super::run(
                &docker,
                &host,
                &worktrees,
                &tag,
                &p,
                &labels,
                &platform,
                None,
                &CancelToken::new(),
                &|_| {},
            )
            .await
            .unwrap();
            // Nothing of this smoke test is left.
            let left = docker
                .list_containers(Some(bollard::query_parameters::ListContainersOptions {
                    all: true,
                    filters: Some(HashMap::from([(
                        "label".to_owned(),
                        vec![format!("dev.veltrix.run={}", uuid_string(&id))],
                    )])),
                    ..Default::default()
                }))
                .await
                .unwrap();
            assert!(left.is_empty(), "{left:?}");
            r
        }
    };

    let ok = run_with(app_project("/usr/local/bin/app-migrate", "/up"), 1, None).await;
    assert_eq!(ok.outcome, Outcome::Passed, "{:#}", ok.json());
    let names: Vec<(&str, &str)> = ok.steps.iter().map(|s| (s.name, s.status)).collect();
    assert_eq!(
        names,
        [
            ("services", "passed"),
            ("migrate", "passed"),
            ("web", "passed"),
            ("health", "passed")
        ]
    );

    // The rollback check (Level 2): migrating again over an existing table fails, which is a
    // warning; the web still starts and the smoke test passes.
    let rolled = run_with(
        app_project("/usr/local/bin/app-migrate", "/up"),
        4,
        Some(vec!["/bin/true".into()]),
    )
    .await;
    assert_eq!(rolled.outcome, Outcome::Passed, "{:#}", rolled.json());
    let step = rolled.steps.iter().find(|s| s.name == "rollback").unwrap();
    assert_eq!(step.status, "warning", "{:#}", rolled.json());
    assert!(
        step.detail.contains("migrate again exited"),
        "{}",
        step.detail
    );
    let dropped = run_with(
        app_project("/usr/local/bin/app-migrate", "/up"),
        5,
        Some(vec!["/usr/local/bin/app-rollback".into()]),
    )
    .await;
    let names: Vec<(&str, &str)> = dropped.steps.iter().map(|s| (s.name, s.status)).collect();
    assert_eq!(
        names,
        [
            ("services", "passed"),
            ("migrate", "passed"),
            ("rollback", "passed"),
            ("web", "passed"),
            ("health", "passed")
        ],
        "{:#}",
        dropped.json()
    );

    let run = |project: Value, n: u8| run_with(project, n, None);
    let bad_migrate = run(app_project("/bin/false", "/up"), 2).await;
    assert_eq!(bad_migrate.outcome, Outcome::Failed);
    assert_eq!(bad_migrate.steps.last().unwrap().name, "migrate");

    let bad_health = run(app_project("/usr/local/bin/app-migrate", "/missing"), 3).await;
    assert_eq!(
        bad_health.outcome,
        Outcome::Failed,
        "{:#}",
        bad_health.json()
    );
    let last = bad_health.steps.last().unwrap();
    assert_eq!(last.name, "health");
    assert!(last.detail.contains("404"), "{:#}", bad_health.json());

    let _ = docker
        .remove_image(
            &tag,
            Some(bollard::query_parameters::RemoveImageOptions {
                force: true,
                ..Default::default()
            }),
            None,
        )
        .await;
}
