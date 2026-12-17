use std::path::PathBuf;
use std::sync::Mutex;

use secrecy::SecretString;

use super::*;
use crate::test_support::TempDir;

fn bundle() -> Catalogue {
    Catalogue::from_dir(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../schemas/catalogue/v1/examples/bundle"),
    )
    .unwrap()
}

fn example(file: &str) -> Value {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../schemas/veltrix/v1/examples/laravel")
        .join(file);
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}

fn targets(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn targets_replace_the_selections() {
    let cat = bundle();
    let deps = example("dependencies.json");
    let (d, changes) =
        retarget(&deps, &targets(&[("php", "8.3"), ("mysql", "8.0")]), &cat).unwrap();
    assert_eq!(d["runtimes"]["php"]["selected"], "8.3");
    assert_eq!(d["services"][0]["version"], "8.0");
    assert_eq!(d["services"][1]["version"], "7.4", "untouched");
    assert_eq!(
        changes,
        [
            Change {
                what: "mysql".into(),
                from: "8.4".into(),
                to: "8.0".into()
            },
            Change {
                what: "php".into(),
                from: "8.4".into(),
                to: "8.3".into()
            },
        ]
    );
    // A patch on the same line changes no image.
    let (_, changes) = retarget(&deps, &targets(&[("php", "8.4.15")]), &cat).unwrap();
    assert!(changes.is_empty());
    // Nothing the app uses, or not a version.
    for bad in [
        &[("python", "3.13")][..],
        &[("php", "8.4; rm -rf /")][..],
        &[("cache", "7")][..],
    ] {
        let e = retarget(&deps, &targets(bad), &cat).unwrap_err();
        assert_eq!(e.data["code"], "COMPAT_TARGET_UNKNOWN", "{bad:?}");
    }
    let node_only = json!({ "runtimes": { "node": { "selected": "24" } }, "services": [] });
    let e = retarget(&node_only, &targets(&[("php", "8.4")]), &cat).unwrap_err();
    assert!(e.message.contains("doesn't use php"), "{}", e.message);
}

#[test]
fn catalogue_images_move_to_the_targets() {
    let changes = [
        Change {
            what: "php".into(),
            from: "8.4".into(),
            to: "8.3".into(),
        },
        Change {
            what: "node".into(),
            from: "24".into(),
            to: "22".into(),
        },
        Change {
            what: "mysql".into(),
            from: "8.4".into(),
            to: "8.0".into(),
        },
    ];
    for (from, to) in [
        ("catalogue:php-8.4-cli", "catalogue:php-8.3-cli"),
        ("catalogue:php-8.4-fpm", "catalogue:php-8.3-fpm"),
        (
            "catalogue:frankenphp-1-php8.4",
            "catalogue:frankenphp-1-php8.3",
        ),
        ("catalogue:node-24", "catalogue:node-22"),
        ("catalogue:node-24-alpine", "catalogue:node-22-alpine"),
        ("catalogue:mysql-8.4", "catalogue:mysql-8.0"),
        // Not these.
        ("catalogue:php-8.44-cli", "catalogue:php-8.44-cli"),
        ("catalogue:node-240", "catalogue:node-240"),
        ("catalogue:mariadb-8.4", "catalogue:mariadb-8.4"),
        ("catalogue:composer-2", "catalogue:composer-2"),
        (
            "docker.io/library/php@sha256:00",
            "docker.io/library/php@sha256:00",
        ),
    ] {
        assert_eq!(retarget_id(from, &changes), to, "{from}");
    }
}

#[test]
fn the_dockerfile_gets_the_target_images() {
    let cat = bundle();
    let img = |id: &str| Image::from_catalogue(&cat.images, id).unwrap().reference;
    let text = format!(
        "FROM {} AS base\nCOPY --from={} /usr/bin/composer /usr/local/bin/\nFROM {} AS assets\nFROM base\n",
        img("catalogue:frankenphp-1-php8.4"),
        img("catalogue:composer-2"),
        img("catalogue:node-24"),
    );
    let changes = [Change {
        what: "php".into(),
        from: "8.4".into(),
        to: "8.3".into(),
    }];
    let swapped = swap_dockerfile(&text, &cat.images, &changes).unwrap();
    assert!(swapped.contains(&img("catalogue:frankenphp-1-php8.3")));
    assert!(!swapped.contains(&img("catalogue:frankenphp-1-php8.4")));
    assert!(
        swapped.contains(&img("catalogue:composer-2")),
        "other images stay"
    );
    assert!(swapped.contains(&img("catalogue:node-24")));
    // A Dockerfile without the catalogue's pins can't be moved.
    assert_eq!(
        swap_dockerfile("FROM php:8.4-cli\n", &cat.images, &changes),
        None
    );
}

fn request<'a>(
    worktree: &'a Path,
    project: &'a Value,
    deps: &'a Value,
    pipeline: Option<&'a Value>,
    catalogue: &'a Catalogue,
    targets: &'a BTreeMap<String, String>,
    vars: &'a BTreeMap<String, String>,
) -> Request<'a> {
    Request {
        worktree,
        commit: "a1b2c3d4e5f60718293a4b5c6d7e8f9011223344",
        project,
        dependencies: deps,
        pipeline,
        catalogue,
        targets,
        test_commands: None,
        variables: vars,
        force: false,
        previous: &[],
        production: false,
        today: "2026-12-17",
        project_id: None,
    }
}

#[test]
fn stages_come_from_the_pipeline_at_the_targets() {
    let t = TempDir::new("l2-stages");
    let cat = bundle();
    let (project, deps, pipeline) = (
        example("project.json"),
        example("dependencies.json"),
        example("pipeline.json"),
    );
    let tg = targets(&[("php", "8.3"), ("mysql", "8.0")]);
    let vars = BTreeMap::new();
    let mut r = request(t.path(), &project, &deps, Some(&pipeline), &cat, &tg, &vars);
    let (d, changes) = retarget(&deps, &tg, &cat).unwrap();
    let s = stages(&r, t.path(), &d, &changes);
    let ids: Vec<(&str, JobType, &str)> = s
        .iter()
        .map(|s| (s.id.as_str(), s.job, s.image.as_str()))
        .collect();
    assert_eq!(
        ids,
        [
            (
                "install",
                JobType::DependencyInstall,
                "catalogue:php-8.3-cli"
            ),
            (
                "static-analysis",
                JobType::StaticAnalysis,
                "catalogue:php-8.3-cli"
            ),
            ("tests", JobType::Test, "catalogue:php-8.3-cli"),
        ],
        "audits, builds and deployments aren't Level 2's"
    );
    assert_eq!(s[0].dependency_dirs, ["vendor", "node_modules"]);
    assert_eq!(s[2].services[0].image, "catalogue:mysql-8.0");
    assert_eq!(s[2].env["DB_HOST"], "mysql");
    assert_eq!(
        s[2].commands,
        ["php artisan test --log-junit=reports/junit.xml"]
    );

    // A compatibility stage's commands replace the tests'.
    let own = ["php artisan test --testsuite=Feature".to_owned()];
    r.test_commands = Some(&own);
    let s = stages(&r, t.path(), &d, &changes);
    assert_eq!(s[2].commands, own);
}

#[test]
fn without_a_pipeline_the_defaults_apply() {
    let t = TempDir::new("l2-defaults");
    let cat = bundle();
    std::fs::write(
        t.path().join("package.json"),
        r#"{ "scripts": { "test": "node --test" } }"#,
    )
    .unwrap();
    std::fs::write(t.path().join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
    let project =
        json!({ "app": { "language": "node", "framework": "fastify", "type": "server" } });
    let deps = json!({ "runtimes": { "node": { "selected": "24" } }, "services": [] });
    let tg = targets(&[("node", "22")]);
    let vars = BTreeMap::new();
    let r = request(t.path(), &project, &deps, None, &cat, &tg, &vars);
    let (d, changes) = retarget(&deps, &tg, &cat).unwrap();
    let s = stages(&r, t.path(), &d, &changes);
    let got: Vec<(&str, &str, Vec<String>)> = s
        .iter()
        .map(|s| (s.id.as_str(), s.image.as_str(), s.commands.clone()))
        .collect();
    assert_eq!(
        got,
        [
            (
                "install-node",
                "catalogue:node-22",
                vec!["corepack pnpm install --frozen-lockfile".to_owned()]
            ),
            (
                "tests",
                "catalogue:node-22",
                vec!["corepack pnpm test".to_owned()]
            ),
        ]
    );

    // Laravel: Composer, then php artisan test on SQLite in memory.
    let project = example("project.json");
    let deps = json!({ "runtimes": { "php": { "selected": "8.4" } }, "services": [] });
    std::fs::remove_file(t.path().join("package.json")).unwrap();
    let r = request(t.path(), &project, &deps, None, &cat, &tg, &vars);
    let s = stages(&r, t.path(), &deps, &[]);
    assert_eq!(s.len(), 2);
    assert_eq!(
        s[0].commands,
        ["composer install --no-interaction --prefer-dist --no-progress"]
    );
    assert_eq!(s[1].image, "catalogue:php-8.4-cli");
    assert!(s[1].commands[0].ends_with("php artisan test"));
    assert_eq!(s[1].env["DB_DATABASE"], ":memory:");
}

fn step(name: &'static str, status: &'static str) -> smoke::Step {
    smoke::Step {
        name,
        status,
        detail: format!("{name} {status}"),
        log: vec!["line".into()],
    }
}

fn statuses(r: &Report) -> Vec<(String, Status)> {
    r.checks.iter().map(|c| (c.id.clone(), c.status)).collect()
}

fn empty_report() -> Report {
    Report {
        level: 2,
        catalogue_version: "2026.12.1".into(),
        targets: BTreeMap::new(),
        summary: Summary::default(),
        checks: Vec::new(),
    }
}

use super::super::Summary;

#[test]
fn smoke_steps_become_checks() {
    let s = |n: &str| (n.to_owned(), Status::Passed);
    let mut r = empty_report();
    smoke_checks(
        &smoke::Report {
            outcome: smoke::Outcome::Passed,
            steps: vec![
                step("services", "passed"),
                step("migrate", "passed"),
                step("rollback", "passed"),
                step("web", "passed"),
                step("health", "passed"),
            ],
            cause: None,
        },
        &mut r,
    );
    assert_eq!(
        statuses(&r),
        [s("L2-migrate"), s("L2-rollback"), s("L2-boot")]
    );

    // A broken down(): a warning, the boot still passes.
    let mut r = empty_report();
    smoke_checks(
        &smoke::Report {
            outcome: smoke::Outcome::Passed,
            steps: vec![
                step("migrate", "passed"),
                step("rollback", "warning"),
                step("web", "passed"),
                step("health", "passed"),
            ],
            cause: None,
        },
        &mut r,
    );
    assert_eq!(r.checks[1].status, Status::Warning);
    assert!(r.checks[1].message.contains("down()"));
    assert_eq!(r.checks[2].status, Status::Passed);

    // Migrations fail: the boot isn't run.
    let mut r = empty_report();
    smoke_checks(
        &smoke::Report {
            outcome: smoke::Outcome::Failed,
            steps: vec![step("services", "passed"), step("migrate", "failed")],
            cause: Some("the migrations don't run".into()),
        },
        &mut r,
    );
    assert_eq!(
        statuses(&r),
        [
            ("L2-migrate".into(), Status::Failed),
            ("L2-rollback".into(), Status::NotRun),
            ("L2-boot".into(), Status::NotRun)
        ]
    );

    // No migrations, and the health check fails.
    let mut r = empty_report();
    smoke_checks(
        &smoke::Report {
            outcome: smoke::Outcome::Failed,
            steps: vec![
                step("migrate", "skipped"),
                step("web", "passed"),
                step("health", "failed"),
            ],
            cause: Some("the app answers 500".into()),
        },
        &mut r,
    );
    assert_eq!(r.checks[0].status, Status::NotRun);
    assert_eq!(r.checks[2].status, Status::Failed);
    assert!(r.checks[2].message.contains("answers 500"));
    assert_eq!(r.checks[2].explanation_id, "compat.l2_boot");
}

#[derive(Default)]
struct Captured(Mutex<Vec<String>>);

impl Output for Captured {
    fn line(&self, _: Stream, line: &str) {
        self.0.lock().unwrap().push(line.to_owned());
    }
    fn protect(&self, _: &str, _: &SecretString) -> bool {
        true
    }
}

fn labels(n: u8) -> Labels {
    let mut id = crate::ipc::secret::uuid_v7_bytes().unwrap();
    id[15] = n;
    Labels {
        install: "test-install-l2".into(),
        job: id,
        run: Some(id),
        project: None,
    }
}

/// Level 1 fails: Level 2's steps are not run, without touching the runtime.
#[tokio::test]
async fn level_1_failures_skip_level_2() {
    let t = TempDir::new("l2-gate");
    std::fs::write(
        t.path().join("composer.json"),
        r#"{ "require": { "php": "<8.4" } }"#,
    )
    .unwrap();
    let cat = bundle();
    let project = json!({ "app": { "language": "php", "framework": "laravel", "type": "server" } });
    let deps = json!({ "runtimes": { "php": { "selected": "8.4" } }, "services": [] });
    let tg = BTreeMap::new();
    let vars = BTreeMap::new();
    let r = request(t.path(), &project, &deps, None, &cat, &tg, &vars);
    // Nothing listens here: any runtime call would fail the test.
    let docker =
        Docker::connect_with_http("http://127.0.0.1:9", 5, bollard::API_DEFAULT_VERSION).unwrap();
    let host = Host {
        memory_total: 1 << 33,
        ncpu: 4,
        native_linux: false,
        uid_gid: None,
        podman_machine: false,
    };
    let tool = Tool::Buildx(PathBuf::from("/nonexistent/docker"));
    let out = Captured::default();
    let l = labels(1);
    let token = CancelToken::new();
    let env = Env {
        docker: &docker,
        host: &host,
        tool: &tool,
        endpoint: "unix:///nonexistent",
        worktrees: t.path(),
        derived: t.path(),
        platform: "linux/arm64",
        dns: None,
        labels: &l,
        token: &token,
        out: &out,
    };
    let report = run(&env, &r).await.unwrap();
    assert_eq!(report.level, 2);
    assert_eq!(
        report.checks("L1-001").next().unwrap().status,
        Status::Failed
    );
    for (id, _) in STEPS {
        let c = report.checks(id).next().unwrap();
        assert_eq!(
            (c.status, c.message.as_str()),
            (Status::NotRun, "Skipped because Level 1 failed")
        );
    }
    assert!(!ran(&report));
    assert_eq!(report.summary.not_run, 6);
}

#[tokio::test]
async fn reports_are_stored_and_reused_by_key() {
    let t = TempDir::new("l2-cache");
    let db = Database::open(t.path()).unwrap();
    let project: [u8; 16] = [3; 16];
    db.write(|tx| {
        tx.execute_batch(
            "INSERT INTO workspaces VALUES (X'01010101010101010101010101010101', 'W', 't', NULL);
             INSERT INTO repositories (id, path, created_at)
               VALUES (X'02020202020202020202020202020202', '/r', 't');
             INSERT INTO projects (id, workspace_id, repository_id, name, slug, created_at)
               VALUES (X'03030303030303030303030303030303', X'01010101010101010101010101010101',
                       X'02020202020202020202020202020202', 'App', 'app', 't');",
        )
    })
    .await
    .unwrap();
    let mut report = empty_report();
    report.targets = targets(&[("php", "8.3"), ("mysql", "8.4")]);
    report.checks = vec![
        check(
            "L1-001",
            Status::Passed,
            "ok".into(),
            json!({ "runtime": "php" }),
            "runtime_constraint",
        ),
        check(
            "L2-install",
            Status::Passed,
            "installed".into(),
            json!({ "stages": [] }),
            "l2_install",
        ),
        Check {
            fix: Some(json!({ "kind": "suggest", "text": "t" })),
            ..check(
                "L2-tests",
                Status::Failed,
                "red".into(),
                Value::Null,
                "l2_tests",
            )
        },
    ];
    report.summary = super::super::summarise(&report.checks);
    let key = Key::new(project, "abc123", &report);
    assert_eq!(key.targets, r#"{"mysql":"8.4","php":"8.3"}"#);
    assert_eq!(lookup(&db, &key).await.unwrap(), None);
    store(
        &db,
        &key,
        &"0".repeat(64),
        None,
        &report,
        "2026-12-17T10:00:00.000Z".into(),
    )
    .await
    .unwrap();
    let back = lookup(&db, &key).await.unwrap().unwrap();
    assert_eq!(back, report);
    // Another commit, other targets or another catalogue: not reused.
    for other in [
        Key {
            commit: "def456".into(),
            ..key.clone()
        },
        Key {
            targets: r#"{"mysql":"8.4","php":"8.4"}"#.into(),
            ..key.clone()
        },
        Key {
            catalogue_version: "2027.01.1".into(),
            ..key.clone()
        },
    ] {
        assert_eq!(lookup(&db, &other).await.unwrap(), None);
    }
    // The newest wins.
    let mut newer = report.clone();
    newer.checks.truncate(2);
    newer.summary = super::super::summarise(&newer.checks);
    store(
        &db,
        &key,
        &"0".repeat(64),
        None,
        &newer,
        "2026-12-17T11:00:00.000Z".into(),
    )
    .await
    .unwrap();
    assert_eq!(lookup(&db, &key).await.unwrap().unwrap(), newer);
}

// ---- A real run ----

/// The example bundle with real Node.js images (its own digests are illustrative), looked up
/// 2026-12-17.
fn real_bundle() -> Catalogue {
    let mut cat = bundle();
    for (id, tag, index, amd64, arm64) in [
        (
            "catalogue:node-22",
            "22-bookworm-slim",
            "sha256:bb1bfa8eeb0ecbb463fc52f1b689d147b73f53cc57ab6cf0d22eb27504e27070",
            "sha256:7d44e1134e45410e9d513b5b0ca605e0d5b2140eee40fcf77e85f3dded87e4ce",
            "sha256:f4e1c2b3f87c1fb0b5f1799f6b59dab1a847c6ad300d9476b2ccf2b7ae3b4313",
        ),
        (
            "catalogue:node-24",
            "24-bookworm-slim",
            "sha256:115c0283a4266dd3efe6c0cd3841738842d8fd66fb8b4fd2eebbaee2ff7d27b8",
            "sha256:987aaf3d2df4ec9686fff519d7a4f88b30843b1eed8576c14a045db49fcced96",
            "sha256:e373d4d34685f44f7e8882ac378dc02e897f0592653dfd0ae70f7a3a6eaf5ef6",
        ),
    ] {
        cat.images[id] = json!({
            "ref": format!("docker.io/library/node:{tag}"),
            "index_digest": index,
            "platforms": { "linux/amd64": amd64, "linux/arm64": arm64 },
        });
    }
    cat
}

/// A tiny Node.js app that needs no package downloads: a test script, a TypeScript-free web
/// server answering `/up`, and the generated-style Dockerfile pinned to the catalogue's
/// Node.js 24 image.
fn node_app(dir: &Path, cat: &Catalogue, test_exit: u8) {
    let node24 = Image::from_catalogue(&cat.images, "catalogue:node-24")
        .unwrap()
        .reference;
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(
        dir.join("package.json"),
        format!(r#"{{ "name": "tiny", "version": "1.0.0", "private": true, "engines": {{ "node": ">=20" }}, "scripts": {{ "test": "node -e \"console.log(process.version); process.exit({test_exit})\"" }} }}"#),
    )
    .unwrap();
    std::fs::write(
        dir.join("package-lock.json"),
        r#"{ "name": "tiny", "version": "1.0.0", "lockfileVersion": 3, "requires": true, "packages": { "": { "name": "tiny", "version": "1.0.0", "engines": { "node": ">=20" } } } }"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("server.js"),
        "require('http').createServer((q, s) => { s.writeHead(q.url === '/up' ? 200 : 404); s.end(process.version); }).listen(8080, '0.0.0.0');\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Dockerfile"),
        format!("FROM {node24}\nWORKDIR /app\nCOPY package.json server.js ./\nUSER node\nCMD [\"node\", \"server.js\"]\n"),
    )
    .unwrap();
}

/// Level 2 of the tiny app against Node.js 22 (selected: 24): the install, the tests and the
/// boot in images for 22, the Dockerfile's pin swapped. Then a failing test. Nothing is left
/// on the runtime.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_app_is_tested_at_the_target() {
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
        return;
    }
    let Some(tool) = Tool::find(&info.product, &report.candidate.url).await else {
        eprintln!("no build CLI: skipped");
        return;
    };
    let host = Host::of(&docker, &info.product).await.unwrap();
    let platform = crate::runtime::image::platform(&info.os, &info.arch);
    let t = TempDir::new("l2-real");
    let worktrees = t.path().join("worktrees");
    let derived = t.path().join("derived");
    let cat = real_bundle();
    let project = json!({
        "app": { "language": "node", "framework": "node-generic", "type": "server" },
        "processes": { "web": { "port": 8080, "health_check": { "path": "/up", "interval": "1s", "retries": 10, "start_period": "1s", "timeout": "2s" } } }
    });
    let deps = json!({ "runtimes": { "node": { "selected": "24" } }, "services": [] });
    let tg = targets(&[("node", "22")]);
    let vars = BTreeMap::new();

    for (n, test_exit) in [(1u8, 0u8), (2, 1)] {
        let wt = worktrees.join(format!("run{n}"));
        node_app(&wt, &cat, test_exit);
        let r = request(&wt, &project, &deps, None, &cat, &tg, &vars);
        let out = Captured::default();
        let l = labels(n);
        let token = CancelToken::new();
        let env = Env {
            docker: &docker,
            host: &host,
            tool: &tool,
            endpoint: &report.candidate.url,
            worktrees: &worktrees,
            derived: &derived,
            platform: &platform,
            dns: None,
            labels: &l,
            token: &token,
            out: &out,
        };
        let got = run(&env, &r)
            .await
            .unwrap_or_else(|e| panic!("{e:?}\n{}", out.0.lock().unwrap().join("\n")));
        let log = out.0.lock().unwrap().join("\n");
        let l2: Vec<(String, Status)> = statuses(&got)
            .into_iter()
            .filter(|(id, _)| id.starts_with("L2-"))
            .collect();
        let tests = if test_exit == 0 {
            Status::Passed
        } else {
            Status::Failed
        };
        assert_eq!(
            l2,
            [
                ("L2-install".into(), Status::Passed),
                ("L2-static".into(), Status::NotRun),
                ("L2-tests".into(), tests),
                ("L2-migrate".into(), Status::NotRun),
                ("L2-rollback".into(), Status::NotRun),
                ("L2-boot".into(), Status::Passed),
            ],
            "{:#}\n{log}",
            got.json()
        );
        assert_eq!(got.targets["node"], "22");
        // The tests ran on Node.js 22, and so did the app.
        let tests_log =
            got.checks("L2-tests").next().unwrap().evidence["stages"][0]["log"].to_string();
        assert!(tests_log.contains("v22."), "{tests_log}");
        assert!(
            std::fs::read_to_string(wt.join("Dockerfile"))
                .unwrap()
                .contains(
                    &Image::from_catalogue(&cat.images, "catalogue:node-22")
                        .unwrap()
                        .reference
                )
        );
        // Nothing of the run is left.
        let left = docker
            .list_containers(Some(bollard::query_parameters::ListContainersOptions {
                all: true,
                filters: Some(std::collections::HashMap::from([(
                    "label".to_owned(),
                    vec![format!(
                        "dev.veltrix.run={}",
                        crate::ipc::secret::uuid_string(&l.job)
                    )],
                )])),
                ..Default::default()
            }))
            .await
            .unwrap();
        assert!(left.is_empty(), "{left:?}");
        let vols = docker
            .list_volumes(Some(bollard::query_parameters::ListVolumesOptions {
                filters: Some(std::collections::HashMap::from([(
                    "label".to_owned(),
                    vec![format!(
                        "dev.veltrix.run={}",
                        crate::ipc::secret::uuid_string(&l.job)
                    )],
                )])),
            }))
            .await
            .unwrap();
        assert!(vols.volumes.unwrap_or_default().is_empty());
    }
}

/// The `php -l` loop, with a stand-in `php` that fails on files containing "BAD": every
/// broken file is listed (names with spaces too), `vendor` is skipped, and the exit code says
/// whether any failed.
#[cfg(unix)]
#[test]
fn php_lint_lists_every_broken_file() {
    use std::os::unix::fs::PermissionsExt;
    let t = TempDir::new("l2-lint");
    let bin = t.path().join("bin");
    let app = t.path().join("app");
    for d in ["app/Http", "vendor/x", "routes", "bin"] {
        std::fs::create_dir_all(if d == "bin" { bin.clone() } else { app.join(d) }).unwrap();
    }
    std::fs::write(bin.join("php"), "#!/bin/sh\nif grep -q BAD \"$2\"; then echo \"PHP Parse error in $2\"; exit 255; fi\necho \"No syntax errors detected in $2\"\n").unwrap();
    std::fs::set_permissions(bin.join("php"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let run = || {
        std::process::Command::new("sh")
            .arg("-c")
            .arg(PHP_LINT)
            .current_dir(&app)
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .output()
            .unwrap()
    };
    std::fs::write(app.join("app/Http/Ok.php"), "<?php\n").unwrap();
    std::fs::write(app.join("vendor/x/Broken.php"), "BAD").unwrap();
    let ok = run();
    assert!(ok.status.success(), "{ok:?}");
    assert!(ok.stdout.is_empty(), "only failures are printed");

    std::fs::write(app.join("routes/web two.php"), "BAD").unwrap();
    std::fs::write(app.join("app/Http/Bad.php"), "BAD").unwrap();
    let bad = run();
    assert!(!bad.status.success());
    let out = String::from_utf8_lossy(&bad.stdout);
    assert!(out.contains("./routes/web two.php"), "{out}");
    assert!(out.contains("./app/Http/Bad.php"), "{out}");
    assert!(!out.contains("vendor"), "{out}");
}
