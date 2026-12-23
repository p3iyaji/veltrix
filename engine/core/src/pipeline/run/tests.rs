use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use super::*;
use crate::git::cli::{GitCli, Trust};
use crate::test_support::TempDir;

fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/veltrix/v1/examples/nextjs")
}

fn bundle() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/catalogue/v1/examples/bundle")
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let t = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy(&p, &t);
        } else {
            std::fs::copy(&p, &t).unwrap();
        }
    }
}

fn leak(s: &str) -> &'static str {
    Box::leak(s.to_owned().into_boxed_str())
}

async fn git(cli: &GitCli, repo: &Path, args: &[&str]) {
    let mut c = cli
        .command(&Repo::new(repo, Trust::Full), leak(args[0]))
        .writes();
    for a in &args[1..] {
        c = c.flag(leak(a));
    }
    c.run(&CancelToken::new()).await.unwrap();
}

/// The tiny pipeline: a stage of each kind of outcome.
fn pipeline(tests_exit: u8) -> Value {
    json!({ "schema_version": 1, "name": "Tiny", "defaults": { "image": "catalogue:node-24" }, "stages": [
        { "id": "install", "type": "dependency_install", "cache": ["node_modules"], "commands": ["npm ci --no-audit --no-fund"] },
        { "id": "tests", "type": "test", "depends_on": ["install"], "commands": [
            "mkdir -p reports",
            "printf '<testsuite name=\"t\" time=\"9\"><testcase name=\"a\" time=\"0.5\"/><testcase name=\"b\" time=\"1\"><failure message=\"boom\"/></testcase></testsuite>' > reports/junit.xml",
            "printf 'SF:a\\nLF:4\\nLH:3\\nend_of_record\\n' > reports/lcov.info",
            format!("node -e \"require('fs').writeFileSync('ran-tests', process.version); process.exit({tests_exit})\"")
        ], "reports": { "junit": ["reports/junit.xml"], "coverage": ["reports/*.info"] } },
        { "id": "lint", "type": "static_analysis", "depends_on": ["install"], "allow_failure": true, "commands": [
            "echo '<testsuite name=\"lint\"><testcase name=\"style\"/></testsuite>' > reports/lint.xml",
            "exit 3"
        ], "reports": { "junit": ["reports/lint.xml"] } },
        { "id": "notify", "type": "custom", "depends_on": ["lint"], "when": { "status": "on_failure" }, "commands": ["echo never"] },
        { "id": "cleanup", "type": "custom", "depends_on": ["tests"], "when": { "status": "always" }, "commands": ["echo always"] },
        { "id": "nightly", "type": "custom", "depends_on": ["install"], "when": { "events": ["schedule"] }, "commands": ["echo nightly"] },
        { "id": "build", "type": "image_build", "depends_on": ["tests", "lint"] },
        { "id": "after", "type": "custom", "depends_on": ["build"], "commands": ["echo after"] }
    ] })
}

struct Fixture {
    t: TempDir,
    repo: PathBuf,
    cli: GitCli,
    db: Arc<Database>,
    shared: Arc<Shared>,
    jobs: Arc<Scheduler>,
    bus: Arc<crate::events::EventBus>,
}

const PROJECT: [u8; 16] = [3; 16];

/// A repository with the example Next.js configuration and the tiny pipeline committed, a
/// database that knows it, the catalogue at `catalogue`, and the runners.
async fn fixture(
    name: &str,
    catalogue: &Path,
    runtime: Arc<RuntimeState>,
    app: impl Fn(&Path),
) -> Fixture {
    let t = TempDir::new(name);
    let detected = match crate::git::detect(&crate::git::Search::system()).await {
        crate::git::Detection::Ready(g) => g,
        other => panic!("tests need Git 2.34+: {other:?}"),
    };
    let cli = GitCli::new(detected.path.clone(), t.path().join("no-hooks")).unwrap();
    let state = Arc::new(GitState::new());
    state.set(crate::git::Detection::Ready(detected));
    state.set_cli(cli.clone());
    let repo = t.path().join("tiny");
    app(&repo);
    copy(&examples(), &repo.join(".veltrix"));
    let mut deps: Value =
        serde_json::from_slice(&std::fs::read(repo.join(".veltrix/dependencies.json")).unwrap())
            .unwrap();
    deps["catalogue_version"] = json!("2026.12.1");
    deps["runtimes"]["node"]["selected"] = json!("24");
    deps["services"] = json!([]);
    std::fs::write(
        repo.join(".veltrix/dependencies.json"),
        serde_json::to_string_pretty(&deps).unwrap(),
    )
    .unwrap();
    std::fs::write(
        repo.join(".veltrix/pipeline.json"),
        serde_json::to_string_pretty(&pipeline(0)).unwrap(),
    )
    .unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.name", "Test"],
        &["config", "user.email", "test@example.com"],
        &["config", "commit.gpgsign", "false"],
        &["add", "-A"],
        &["commit", "-q", "-m", "first"],
    ] {
        git(&cli, &repo, args).await;
    }
    let data = t.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let db = Arc::new(Database::open(&data).unwrap());
    let (path, cat) = (
        repo.to_string_lossy().into_owned(),
        catalogue.to_string_lossy().into_owned(),
    );
    db.write(move |tx| {
        tx.execute_batch("INSERT INTO workspaces VALUES (X'01010101010101010101010101010101', 'W', 't', NULL);")?;
        tx.execute(
            "INSERT INTO repositories (id, path, created_at) VALUES (X'02020202020202020202020202020202', ?1, 't')",
            [path],
        )?;
        tx.execute_batch(
            "INSERT INTO projects (id, workspace_id, repository_id, name, slug, created_at)
               VALUES (X'03030303030303030303030303030303', X'01010101010101010101010101010101',
                       X'02020202020202020202020202020202', 'Tiny', 'tiny', 't');",
        )?;
        tx.execute(
            "INSERT INTO catalogue_versions (version, sequence, published_at, expires_at, key_id,
               manifest_sha256, local_path, is_head, source, fetched_at)
             VALUES ('2026.12.1', 1, 't', 't', 'k', 'h', ?1, 1, 'baseline', 't')",
            [cat],
        )
        .map(drop)
    })
    .await
    .unwrap();
    let bus = crate::events::EventBus::new("test-epoch".into());
    let shared = Shared::new(
        Arc::clone(&db),
        state,
        runtime,
        Arc::new(VaultState::Unavailable(
            crate::vault::VaultError::KeychainUnavailable("test".into()),
        )),
        data,
        "test-install-runs".into(),
        Some(Arc::clone(&bus)),
    );
    let lifecycle = crate::lifecycle::Lifecycle::new();
    lifecycle.mark_ready();
    let jobs = crate::jobs::Scheduler::new(
        Arc::clone(&db),
        lifecycle,
        None,
        vec![
            Arc::new(RunRunner(Arc::clone(&shared))),
            Arc::new(StepRunner(Arc::clone(&shared))),
            Arc::new(super::gate::GateRunner(Arc::clone(&shared))),
        ],
        crate::jobs::Limits::default(),
    );
    shared.attach(&jobs);
    Fixture {
        t,
        repo,
        cli,
        db,
        shared,
        jobs,
        bus,
    }
}

async fn run_state(db: &Database, id: [u8; 16]) -> String {
    db.read(move |c| {
        c.query_row(
            "SELECT state FROM pipeline_runs WHERE id = ?1",
            [id.as_slice()],
            |r| r.get(0),
        )
    })
    .await
    .unwrap()
}

async fn finished(jobs: &Scheduler, id: [u8; 16]) -> Value {
    for _ in 0..3000 {
        let j = jobs.get(id).await.unwrap().unwrap();
        if j["finished_at"].is_string() {
            return j;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (children, _) = jobs
        .list(crate::jobs::ListFilter {
            limit: 50,
            ..Default::default()
        })
        .await
        .unwrap();
    panic!(
        "the job didn't finish: {:#}\n{:#}",
        jobs.get(id).await.unwrap().unwrap(),
        json!(children)
    );
}

async fn approve_current(f: &Fixture) {
    let token = CancelToken::new();
    let (repo, _) = crate::git::trust::open(&f.cli, &f.db, &f.repo)
        .await
        .unwrap();
    let head = f
        .cli
        .resolve(&repo, &crate::git::cli::Rev::Head, &token)
        .await
        .unwrap();
    let (_, status) = checked(
        &f.db,
        &f.cli,
        &repo,
        &head,
        "",
        &["main".to_owned()],
        &token,
    )
    .await
    .unwrap();
    let review = crate::config::sensitive::review(&f.db, PROJECT, &status)
        .await
        .unwrap()
        .unwrap_or_else(|| panic!("not valid: {:#?}", status.findings));
    crate::config::sensitive::approve(&f.db, PROJECT, &review, None, now())
        .await
        .unwrap();
}

/// A first configuration is held until approved; then the run goes on (and here fails, with no
/// container runtime). An invalid configuration doesn't start.
#[tokio::test(flavor = "multi_thread")]
async fn runs_are_held_for_review_and_released_by_approval() {
    let f = fixture("run-held", &bundle(), Arc::new(RuntimeState::new()), |r| {
        std::fs::create_dir_all(r).unwrap();
        std::fs::write(
            r.join("package.json"),
            r#"{ "engines": { "node": ">=20 <25" } }"#,
        )
        .unwrap();
    })
    .await;
    // The project's topic follows its runs' states (E22-01).
    let mut events = f.bus.connect("runs-list");
    f.bus
        .subscribe(
            "runs-list",
            &[(format!("project/{}", uuid_string(&PROJECT)), None)],
        )
        .unwrap();
    let r = start(&f.shared, PROJECT, None, None).await.unwrap();
    assert!(
        crate::validate::validate_ipc("PipelineRunStartResult", &r).is_empty(),
        "{:?}",
        crate::validate::validate_ipc("PipelineRunStartResult", &r)
    );
    assert_eq!(r["number"], 1);
    let id = crate::ipc::secret::parse_uuid(r["run_id"].as_str().unwrap()).unwrap();
    let mut held = false;
    for _ in 0..100 {
        // The run's row moves first, then its job.
        if run_state(&f.db, id).await == "waiting_approval"
            && f.jobs.get(id).await.unwrap().unwrap()["state"] == "waiting_approval"
        {
            held = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(held, "the run waits for the first review");
    assert_eq!(
        f.jobs.get(id).await.unwrap().unwrap()["state"],
        "waiting_approval"
    );
    // The approvals queue lists the review (E24-02), with the run it holds.
    let q = gate::queue(&f.shared).await.unwrap();
    let errors = crate::validate::validate_ipc("ApprovalListResult", &q);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(q["count"], 1);
    let item = &q["items"][0];
    assert_eq!(
        (item["kind"].as_str(), item["project_name"].as_str()),
        (Some("config_review"), Some("Tiny"))
    );
    assert_eq!(
        item["runs"],
        json!([{ "run_id": r["run_id"], "number": 1 }])
    );
    approve_current(&f).await;
    let job = finished(&f.jobs, id).await;
    assert_eq!(job["state"], "failed", "{job}");
    assert_eq!(job["error"]["data"]["code"], "RUNTIME_NOT_FOUND", "{job}");
    assert_eq!(run_state(&f.db, id).await, "failed");

    // Numbers go up; an invalid configuration is refused before anything starts.
    std::fs::write(
        f.repo.join(".veltrix/pipeline.json"),
        r#"{ "schema_version": 1, "name": "x", "stages": [{ "id": "a", "type": "nope" }] }"#,
    )
    .unwrap();
    git(&f.cli, &f.repo, &["add", "-A"]).await;
    git(&f.cli, &f.repo, &["commit", "-q", "-m", "broken"]).await;
    let e = start(&f.shared, PROJECT, None, None).await.unwrap_err();
    assert_eq!(e.data["code"], "VALIDATION_CONFIG_INVALID");
    git(&f.cli, &f.repo, &["revert", "--no-edit", "HEAD"]).await;
    let again = start(&f.shared, PROJECT, None, None).await.unwrap();
    assert_eq!(again["number"], 2);
    let id2 = crate::ipc::secret::parse_uuid(again["run_id"].as_str().unwrap()).unwrap();
    finished(&f.jobs, id2).await;

    // pipeline.run.list (E22-01): newest first, with the branch, filters and pages.
    let all = list(&f.db, PROJECT, vec![], None, None, None, 50)
        .await
        .unwrap();
    assert!(
        crate::validate::validate_ipc("PipelineRunListResult", &all).is_empty(),
        "{all:#}"
    );
    let runs = all["runs"].as_array().unwrap();
    assert_eq!(
        runs.iter()
            .map(|r| r["number"].as_i64().unwrap())
            .collect::<Vec<_>>(),
        [2, 1]
    );
    assert_eq!(runs[0]["branch"], "main");
    assert_eq!(runs[0]["trigger"], "manual");
    assert_eq!(runs[0]["state"], "failed");
    assert!(runs[0]["started_at"].is_string() && runs[0]["finished_at"].is_string());
    assert_eq!(all["next_before"], Value::Null);
    let page = list(&f.db, PROJECT, vec![], None, None, None, 1)
        .await
        .unwrap();
    assert_eq!(page["runs"][0]["number"], 2);
    assert_eq!(page["next_before"], 2);
    let older = list(&f.db, PROJECT, vec![], None, None, Some(2), 1)
        .await
        .unwrap();
    assert_eq!(older["runs"][0]["number"], 1);
    for (states, branch, trigger, n) in [
        (vec!["failed".to_owned()], None, None, 2),
        (vec!["succeeded".to_owned()], None, None, 0),
        (vec![], Some("main".to_owned()), None, 2),
        (vec![], Some("other".to_owned()), None, 0),
        (vec![], None, Some("schedule".to_owned()), 0),
    ] {
        let r = list(&f.db, PROJECT, states, branch, trigger, None, 50)
            .await
            .unwrap();
        assert_eq!(r["runs"].as_array().unwrap().len(), n);
    }
    // pipeline.run.get (E22-02): the run, the pipeline from its stored snapshot, its stages.
    let row = detail::run_row(&f.db, PROJECT, id2).await.unwrap().unwrap();
    assert_eq!(row["number"], 2);
    assert_eq!(row["state"], "failed");
    assert_eq!(row["reason"], "RUNTIME_NOT_FOUND");
    assert!(row["error"]["message"].is_string());
    assert!(
        detail::run_row(&f.db, [9; 16], id2)
            .await
            .unwrap()
            .is_none(),
        "another project's"
    );
    let snapshot = crate::config::drift::snapshot(&f.db, row["config_hash"].as_str().unwrap())
        .await
        .unwrap()
        .unwrap();
    let pipeline = snapshot[crate::config::rules::PIPELINE].clone();
    let stages = detail::stages(&f.db, &row, &pipeline).await.unwrap();
    assert_eq!(stages.len(), pipeline["stages"].as_array().unwrap().len());
    // It failed before any stage started.
    assert!(
        stages.iter().all(|st| st["state"] == "not_run"),
        "{stages:#?}"
    );
    assert_eq!(stages[1]["depends_on"], json!(["install"]));

    let mut seen = Vec::new();
    while let Some(e) = events.try_next() {
        seen.push((
            e.kind.clone(),
            e.data["number"].as_i64().unwrap_or(0),
            e.data["state"].as_str().unwrap_or("").to_owned(),
        ));
    }
    for want in [
        (1, "queued"),
        (1, "waiting_approval"),
        (1, "failed"),
        (2, "queued"),
        (2, "failed"),
    ] {
        assert!(
            seen.iter()
                .any(|(k, n, st)| k == "run" && *n == want.0 && st == want.1),
            "{want:?} not in {seen:?}"
        );
    }
    drop(f.t);
}

/// The DAG on a real runtime: every kind of stage outcome, a shared workspace, the run's
/// verdict; then a failing test fails the run. Nothing is left on the runtime but the
/// project's package cache, which the test removes.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_run_executes_the_dag() {
    let detected = crate::test_support::test_runtime().await;
    let Some((i, docker)) = detected.selected.clone() else {
        eprintln!("no container runtime: skipped");
        return;
    };
    let Some(info) = detected.reports[i].info.clone() else {
        return;
    };
    if info.os != "linux"
        || Tool::find(&info.product, &detected.reports[i].candidate.url)
            .await
            .is_none()
    {
        eprintln!("no Linux runtime with a build CLI: skipped");
        return;
    }
    // The catalogue with real Node.js images.
    let tmp = TempDir::new("run-real-catalogue");
    let cat_dir = tmp.path().join("catalogue");
    copy(&bundle(), &cat_dir);
    let real = crate::compat::level2::tests::real_bundle();
    std::fs::write(cat_dir.join("images.json"), real.images.to_string()).unwrap();
    let runtime = Arc::new(RuntimeState::new());
    runtime.set(detected.clone());
    let f = fixture("run-real", &cat_dir, runtime, |r| {
        crate::compat::level2::tests::node_app(r, &real, 0)
    })
    .await;
    crate::runtime::check::store(
        &f.db,
        json!({
            "runtime": { "product": info.product, "version": info.version, "api_version": info.api_version },
            "capabilities": [{ "id": "dns_isolation", "status": "passed" }],
        }),
    )
    .await
    .unwrap();
    approve_current(&f).await;

    let r = start(&f.shared, PROJECT, None, None).await.unwrap();
    let id = crate::ipc::secret::parse_uuid(r["run_id"].as_str().unwrap()).unwrap();
    let job = finished(&f.jobs, id).await;
    assert_eq!(job["state"], "succeeded", "{job:#}");
    assert_eq!(run_state(&f.db, id).await, "succeeded");
    let result = &job["result"];
    let state = |sid: &str| {
        result["stages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == sid)
            .unwrap()
            .clone()
    };
    assert_eq!(state("install")["state"], "succeeded");
    assert_eq!(state("tests")["state"], "succeeded");
    assert_eq!(
        (
            state("lint")["state"].as_str(),
            state("lint")["reason"].as_str()
        ),
        (Some("failed"), Some("allowed to fail"))
    );
    assert_eq!(
        state("notify")["reason"],
        "runs only when an earlier stage fails"
    );
    assert_eq!(state("cleanup")["state"], "succeeded");
    assert_eq!(
        state("nightly")["reason"],
        "runs only when started by schedule, not manual"
    );
    // The image builds (E20-07); the example's health check (port 3000) doesn't match the tiny
    // app, so its smoke test fails: a warning, not a failure.
    assert_eq!(state("build")["state"], "succeeded");
    assert!(
        state("build")["reason"]
            .as_str()
            .is_some_and(|r| r.contains("smoke test")),
        "{:#}",
        state("build")
    );
    assert_eq!(state("after")["state"], "succeeded");
    let release = rows_job(&f, id, "build").await["result"]["release"].clone();
    assert_eq!(release["platform"], "linux/amd64");
    assert_eq!(release["platform_assumed"], true);
    let _ = docker
        .remove_image(
            release["digest"].as_str().unwrap(),
            Some(bollard::query_parameters::RemoveImageOptions {
                force: true,
                ..Default::default()
            }),
            None,
        )
        .await;
    assert_eq!(result["incomplete"], json!([]));
    assert_eq!(result["warnings"], json!(["lint", "build"]));
    // The steps are jobs under the run, recorded in pipeline_jobs.
    let rows: Vec<(String, String, Option<i64>)> = f
        .db
        .read(move |c| {
            let mut s = c.prepare("SELECT stage_id, state, exit_code FROM pipeline_jobs WHERE run_id = ?1 ORDER BY stage_id")?;
            s.query_map([id.as_slice()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect()
        })
        .await
        .unwrap();
    assert_eq!(
        rows,
        [
            ("after".to_owned(), "succeeded".to_owned(), Some(0)),
            ("build".into(), "succeeded".into(), None),
            ("cleanup".into(), "succeeded".into(), Some(0)),
            ("install".into(), "succeeded".into(), Some(0)),
            ("lint".into(), "failed".into(), Some(3)),
            ("tests".into(), "succeeded".into(), Some(0)),
        ]
    );
    // Test reports (E20-05): the tests' JUnit and lcov, and lint's JUnit written into the
    // writable reports folder over its read-only workspace, though it failed.
    type Row = (String, String, Option<i64>, Option<i64>, String);
    let reports: Vec<Row> = f
        .db
        .read(move |c| {
            let mut s = c.prepare(
                "SELECT j.stage_id, t.format, t.tests, t.failures, t.summary FROM test_reports t
                 JOIN pipeline_jobs j ON j.id = t.pipeline_job_id WHERE j.run_id = ?1 ORDER BY j.stage_id, t.format",
            )?;
            s.query_map([id.as_slice()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
                .collect()
        })
        .await
        .unwrap();
    let got: Vec<(&str, &str, Option<i64>, Option<i64>)> = reports
        .iter()
        .map(|r| (r.0.as_str(), r.1.as_str(), r.2, r.3))
        .collect();
    assert_eq!(
        got,
        [
            ("lint", "junit", Some(1), Some(0)),
            ("tests", "coverage", None, None),
            ("tests", "junit", Some(2), Some(1))
        ]
    );
    let tests_job = rows_job(&f, id, "tests").await;
    assert_eq!(
        tests_job["result"]["reports"]["summary"],
        "1 passed · 1 failed · 1s · Lines 75.0% (3 of 4)"
    );
    assert_eq!(
        tests_job["result"]["reports"]["junit"][0]["failed"][0]["message"],
        "boom"
    );
    let lint_job = rows_job(&f, id, "lint").await;
    assert_eq!(
        lint_job["error"]["data"]["details"]["reports"]["summary"],
        "1 passed · 0 failed"
    );
    assert_eq!(
        lint_job["error"]["data"]["message"],
        "lint exited with 3: 1 passed · 0 failed."
    );
    let worktree = f
        .shared
        .data
        .join("worktrees")
        .join(uuid_string(&PROJECT))
        .join(uuid_string(&id));
    assert!(!worktree.exists(), "the worktree goes");

    // A failing test fails the run; what depends on it is skipped, `always` still runs.
    std::fs::write(
        f.repo.join(".veltrix/pipeline.json"),
        serde_json::to_string_pretty(&pipeline(1)).unwrap(),
    )
    .unwrap();
    git(&f.cli, &f.repo, &["add", "-A"]).await;
    git(&f.cli, &f.repo, &["commit", "-q", "-m", "red"]).await;
    let r2 = start(&f.shared, PROJECT, Some("main"), None).await.unwrap();
    let id2 = crate::ipc::secret::parse_uuid(r2["run_id"].as_str().unwrap()).unwrap();
    let job2 = finished(&f.jobs, id2).await;
    assert_eq!(job2["state"], "failed", "{job2:#}");
    assert_eq!(job2["error"]["data"]["code"], "PIPELINE_RUN_FAILED");
    let stages = &job2["error"]["data"]["details"]["stages"];
    let st = |sid: &str| {
        stages
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == sid)
            .unwrap()
            .clone()
    };
    assert_eq!(st("tests")["state"], "failed");
    assert_eq!(st("cleanup")["state"], "succeeded");
    assert_eq!(st("build")["reason"], "an earlier stage failed");
    assert_eq!(run_state(&f.db, id2).await, "failed");

    // Its test reports, and the previous run on main to compare with (E22-04).
    let reports = detail::reports(&f.db, id2).await.unwrap();
    let kinds: Vec<(String, String)> = reports
        .iter()
        .map(|r| {
            (
                r["stage_id"].as_str().unwrap().to_owned(),
                r["kind"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert!(
        kinds.contains(&("tests".to_owned(), "junit".to_owned())),
        "{kinds:?}"
    );
    assert!(
        kinds.contains(&("tests".to_owned(), "coverage".to_owned())),
        "{kinds:?}"
    );
    let junit = reports
        .iter()
        .find(|r| r["stage_id"] == "tests" && r["kind"] == "junit")
        .unwrap();
    assert_eq!(junit["summary"]["failed"][0]["name"], "b");
    assert_eq!(junit["summary"]["failed"][0]["message"], "boom");
    let previous = detail::previous(&f.db, PROJECT, 2, Some("main".into()))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(previous["number"], 1);
    assert_eq!(previous["state"], "succeeded");
    assert!(
        detail::previous(&f.db, PROJECT, 1, Some("main".into()))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        detail::previous(&f.db, PROJECT, 2, Some("other".into()))
            .await
            .unwrap()
            .is_none()
    );

    // Nothing of either run is left.
    for run in [id, id2] {
        let left = docker
            .list_containers(Some(bollard::query_parameters::ListContainersOptions {
                all: true,
                filters: Some(std::collections::HashMap::from([(
                    "label".to_owned(),
                    vec![format!("dev.veltrix.run={}", uuid_string(&run))],
                )])),
                ..Default::default()
            }))
            .await
            .unwrap();
        assert!(left.is_empty(), "{left:?}");
    }
    let _ = docker
        .remove_volume(
            &cache::volume(&PROJECT, cache::Manager::Npm),
            None::<bollard::query_parameters::RemoveVolumeOptions>,
        )
        .await;
}

/// Artefacts on a real runtime (E20-03): per-producer workspaces, inherited ones without
/// `consumes`, a clean checkout with only a named artefact restored, and a static build
/// archived with its digest.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_run_passes_artefacts() {
    let detected = crate::test_support::test_runtime().await;
    let Some((i, docker)) = detected.selected.clone() else {
        eprintln!("no container runtime: skipped");
        return;
    };
    let Some(info) = detected.reports[i].info.clone() else {
        return;
    };
    if info.os != "linux"
        || Tool::find(&info.product, &detected.reports[i].candidate.url)
            .await
            .is_none()
    {
        eprintln!("no Linux runtime with a build CLI: skipped");
        return;
    }
    let tmp = TempDir::new("run-artefacts-catalogue");
    let cat_dir = tmp.path().join("catalogue");
    copy(&bundle(), &cat_dir);
    let real = crate::compat::level2::tests::real_bundle();
    std::fs::write(cat_dir.join("images.json"), real.images.to_string()).unwrap();
    let runtime = Arc::new(RuntimeState::new());
    runtime.set(detected.clone());
    let f = fixture("run-artefacts", &cat_dir, runtime, |r| {
        crate::compat::level2::tests::node_app(r, &real, 0)
    })
    .await;
    let p = json!({ "schema_version": 1, "name": "Artefacts", "defaults": { "image": "catalogue:node-24" }, "stages": [
        { "id": "install", "type": "dependency_install", "commands": ["echo yes > installed"],
          "artifacts": { "produces": ["workspace"] } },
        { "id": "assets", "type": "custom", "depends_on": ["install"], "commands": [
            "test -f installed", "mkdir -p dist", "echo hello > dist/index.html", "echo yes > assets-marker"
          ], "artifacts": { "consumes": ["workspace"], "produces": ["workspace", { "name": "site", "path": "dist" }] } },
        { "id": "tests", "type": "test", "depends_on": ["assets"], "commands": [
            "test -f installed", "test -f assets-marker", "echo yes > tests-wrote"
          ], "artifacts": { "consumes": ["workspace"] } },
        { "id": "lint", "type": "custom", "depends_on": ["install"], "commands": [
            "test -f installed", "test ! -e assets-marker", "test ! -e tests-wrote"
          ] },
        { "id": "fresh", "type": "custom", "depends_on": ["assets"], "commands": [
            "test -f dist/index.html", "test ! -e installed", "test ! -e assets-marker"
          ], "artifacts": { "consumes": ["site"] } },
        { "id": "site", "type": "static_build", "depends_on": ["assets"], "output": "dist",
          "commands": ["test -f dist/index.html"], "artifacts": { "consumes": ["workspace"] } }
    ] });
    std::fs::write(
        f.repo.join(".veltrix/pipeline.json"),
        serde_json::to_string_pretty(&p).unwrap(),
    )
    .unwrap();
    // A static build needs a static app (P016).
    let pj = f.repo.join(".veltrix/project.json");
    let mut project: Value = serde_json::from_slice(&std::fs::read(&pj).unwrap()).unwrap();
    project["app"] = json!({ "language": "node", "framework": "vite-static", "type": "static" });
    project["build"] = json!({ "script": "build", "static_output": "dist" });
    project["processes"] = json!({});
    if let Some(o) = project.as_object_mut() {
        o.remove("migrations");
    }
    std::fs::write(&pj, serde_json::to_string_pretty(&project).unwrap()).unwrap();
    // …and static environments.
    std::fs::remove_dir_all(f.repo.join(".veltrix/environments")).unwrap();
    copy(
        &examples().with_file_name("vite-spa").join("environments"),
        &f.repo.join(".veltrix/environments"),
    );
    git(&f.cli, &f.repo, &["add", "-A"]).await;
    git(&f.cli, &f.repo, &["commit", "-q", "-m", "artefacts"]).await;
    crate::runtime::check::store(
        &f.db,
        json!({
            "runtime": { "product": info.product, "version": info.version, "api_version": info.api_version },
            "capabilities": [{ "id": "dns_isolation", "status": "passed" }],
        }),
    )
    .await
    .unwrap();
    approve_current(&f).await;

    let r = start(&f.shared, PROJECT, None, None).await.unwrap();
    let id = crate::ipc::secret::parse_uuid(r["run_id"].as_str().unwrap()).unwrap();
    let job = finished(&f.jobs, id).await;
    assert_eq!(job["state"], "succeeded", "{job:#}");
    let states: Vec<(String, String)> = job["result"]["stages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["id"].as_str().unwrap().to_owned(),
                s["state"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert!(states.iter().all(|(_, st)| st == "succeeded"), "{states:?}");
    assert_eq!(job["result"]["incomplete"], json!([]));
    // The static build's archive is in the artefact store.
    let site: Value =
        f.db.read(move |c| {
            c.query_row(
                "SELECT j.id FROM pipeline_jobs j WHERE j.run_id = ?1 AND j.stage_id = 'site'",
                [id.as_slice()],
                |r| r.get::<_, Vec<u8>>(0),
            )
        })
        .await
        .map(|v| json!(v))
        .unwrap();
    let step = <[u8; 16]>::try_from(serde_json::from_value::<Vec<u8>>(site).unwrap()).unwrap();
    let step_job = f.jobs.get(step).await.unwrap().unwrap();
    let digest = step_job["result"]["archive"]["digest"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(digest.starts_with("sha256:"), "{step_job:#}");
    assert_eq!(step_job["result"]["archive"]["files"], 1);
    let hex = digest.trim_start_matches("sha256:");
    assert!(f.shared.data.join("artefacts/sha256").join(hex).exists());
    // It's the run's release (E20-07), with its archive and SBOM linked.
    let release = &step_job["result"]["release"];
    assert_eq!(release["digest"], digest.as_str());
    assert_eq!(release["digest_kind"], "archive_sha256");
    assert_eq!(release["smoke_test"], "not_run");
    let rel = crate::ipc::secret::parse_uuid(release["release_id"].as_str().unwrap()).unwrap();
    let roles: Vec<String> =
        f.db.read(move |c| {
            let mut q = c.prepare(
                "SELECT role FROM release_artifacts WHERE release_id = ?1 ORDER BY role",
            )?;
            q.query_map([rel.as_slice()], |r| r.get(0))?.collect()
        })
        .await
        .unwrap();
    assert_eq!(roles, ["archive", "sbom"]);
    // The workspace copies are gone, and so is everything on the runtime.
    let project_dir = f.shared.data.join("worktrees").join(uuid_string(&PROJECT));
    let left: Vec<_> = std::fs::read_dir(&project_dir)
        .map(|d| d.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
    let vols = docker
        .list_volumes(Some(bollard::query_parameters::ListVolumesOptions {
            filters: Some(std::collections::HashMap::from([(
                "label".to_owned(),
                vec![format!("dev.veltrix.run={}", uuid_string(&id))],
            )])),
        }))
        .await
        .unwrap();
    assert!(vols.volumes.unwrap_or_default().is_empty());
}

async fn commit_pipeline(f: &Fixture, concurrency: Option<&str>) {
    let mut p = pipeline(0);
    if let Some(c) = concurrency {
        p["concurrency"] = json!(c);
    }
    std::fs::write(
        f.repo.join(".veltrix/pipeline.json"),
        serde_json::to_string_pretty(&p).unwrap(),
    )
    .unwrap();
    git(&f.cli, &f.repo, &["add", "-A"]).await;
    git(
        &f.cli,
        &f.repo,
        &[
            "commit",
            "-q",
            "-m",
            leak(&format!("concurrency {concurrency:?}")),
        ],
    )
    .await;
}

async fn wait_run(db: &Database, id: [u8; 16], state: &str) {
    for _ in 0..200 {
        if run_state(db, id).await == state {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("run never reached {state}: {}", run_state(db, id).await);
}

fn run_id(r: &Value) -> [u8; 16] {
    crate::ipc::secret::parse_uuid(r["run_id"].as_str().unwrap()).unwrap()
}

/// Concurrency (E20-04), with a run held for approval as the active one: `queue` waits,
/// `skip` records a skipped job, `cancel_previous` cancels every active run.
#[tokio::test(flavor = "multi_thread")]
async fn concurrency_queues_skips_or_cancels() {
    let f = fixture(
        "run-concurrency",
        &bundle(),
        Arc::new(RuntimeState::new()),
        |r| {
            std::fs::create_dir_all(r).unwrap();
            std::fs::write(
                r.join("package.json"),
                r#"{ "engines": { "node": ">=20 <25" } }"#,
            )
            .unwrap();
        },
    )
    .await;
    // Run 1: held for the first review.
    let first = start(&f.shared, PROJECT, None, None).await.unwrap();
    assert_eq!(
        (first["skipped"].as_bool(), first["cancelled"].clone()),
        (Some(false), json!([]))
    );
    let one = run_id(&first);
    wait_run(&f.db, one, "waiting_approval").await;

    // queue (the default): run 2 waits its turn.
    let second = start(&f.shared, PROJECT, None, None).await.unwrap();
    let two = run_id(&second);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(run_state(&f.db, two).await, "queued");

    // skip: a skipped job, no run.
    commit_pipeline(&f, Some("skip")).await;
    let skipped = start(&f.shared, PROJECT, None, None).await.unwrap();
    assert!(
        crate::validate::validate_ipc("PipelineRunStartResult", &skipped).is_empty(),
        "{:?}",
        crate::validate::validate_ipc("PipelineRunStartResult", &skipped)
    );
    assert_eq!(
        (skipped["state"].as_str(), skipped["skipped"].as_bool()),
        (Some("skipped"), Some(true))
    );
    assert_eq!(skipped["run_id"], Value::Null);
    assert_eq!(skipped["active_run"], first["run_id"]);
    let job_id = crate::ipc::secret::parse_uuid(skipped["job_id"].as_str().unwrap()).unwrap();
    let job = f.jobs.get(job_id).await.unwrap().unwrap();
    assert_eq!(job["state"], "skipped");
    assert_eq!(job["result"]["active_run"], first["run_id"]);
    let rows: i64 =
        f.db.read(move |c| {
            c.query_row(
                "SELECT COUNT(*) FROM pipeline_runs WHERE id = ?1",
                [job_id.as_slice()],
                |r| r.get(0),
            )
        })
        .await
        .unwrap();
    assert_eq!(rows, 0);

    // cancel_previous: runs 1 (held) and 2 (queued) go, with the reason recorded.
    commit_pipeline(&f, Some("cancel_previous")).await;
    let third = start(&f.shared, PROJECT, None, None).await.unwrap();
    let cancelled: Vec<i64> = third["cancelled"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["number"].as_i64().unwrap())
        .collect();
    assert_eq!(cancelled, [1, 2]);
    assert_eq!(third["number"], 3);
    for id in [one, two] {
        wait_run(&f.db, id, "cancelled").await;
        let reason: Option<String> = f
            .db
            .read(move |c| {
                c.query_row(
                    "SELECT reason FROM state_transitions WHERE entity_type = 'pipeline_run' AND entity_id = ?1 AND to_state = 'cancelled'",
                    [id.as_slice()],
                    |r| r.get(0),
                )
            })
            .await
            .unwrap();
        assert_eq!(
            reason.as_deref(),
            Some("replaced by a newer run (concurrency: cancel_previous)")
        );
        assert_eq!(finished(&f.jobs, id).await["state"], "cancelled");
    }
    // Run 3 goes on (held for its own review).
    let three = run_id(&third);
    wait_run(&f.db, three, "waiting_approval").await;
    f.jobs.cancel(three, three).await.unwrap();
    wait_run(&f.db, three, "cancelled").await;
}

/// The step job of `stage` in run `run`.
async fn rows_job(f: &Fixture, run: [u8; 16], stage: &'static str) -> Value {
    let step: Vec<u8> =
        f.db.read(move |c| {
            c.query_row(
                "SELECT id FROM pipeline_jobs WHERE run_id = ?1 AND stage_id = ?2",
                rusqlite::params![run.as_slice(), stage],
                |r| r.get(0),
            )
        })
        .await
        .unwrap();
    f.jobs
        .get(<[u8; 16]>::try_from(step).unwrap())
        .await
        .unwrap()
        .unwrap()
}

/// A pipeline with an approval gate between two stages, and a stage for when it fails.
fn gated(self_approval: &str) -> Value {
    json!({ "schema_version": 1, "name": "Gated", "defaults": { "image": "catalogue:node-24" }, "stages": [
        { "id": "hello", "type": "custom", "commands": ["echo hello"] },
        { "id": "approve", "name": "Ship it", "type": "manual_approval", "depends_on": ["hello"],
          "allow_failure": true,
          "approval": { "self_approval": self_approval, "instructions": "Check staging first." } },
        { "id": "after", "type": "custom", "depends_on": ["approve"], "commands": ["echo after"] },
        { "id": "rescue", "type": "custom", "depends_on": ["approve"], "when": { "status": "on_failure" }, "commands": ["echo rescue"] }
    ] })
}

async fn commit_gated(f: &Fixture, self_approval: &str) {
    std::fs::write(
        f.repo.join(".veltrix/pipeline.json"),
        serde_json::to_string_pretty(&gated(self_approval)).unwrap(),
    )
    .unwrap();
    git(&f.cli, &f.repo, &["add", "-A"]).await;
    git(
        &f.cli,
        &f.repo,
        &[
            "commit",
            "-q",
            "-m",
            leak(&format!("gated {self_approval}")),
        ],
    )
    .await;
    approve_current(f).await;
}

/// The gate of a run once it waits, from `pipeline.gate.list`.
async fn waiting_gate(f: &Fixture, run: [u8; 16]) -> Value {
    for _ in 0..600 {
        let l = gate::list(&f.shared, PROJECT).await.unwrap();
        if let Some(g) = l["gates"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["run_id"] == uuid_string(&run))
        {
            return g.clone();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!(
        "the run's gate never waited: {}",
        run_state(&f.db, run).await
    );
}

fn gate_input(run: [u8; 16]) -> serde_json::Map<String, Value> {
    json!({ "run_id": uuid_string(&run), "stage_id": "approve" })
        .as_object()
        .cloned()
        .unwrap()
}

async fn approval_row(f: &Fixture, id: &str) -> (String, Option<i64>) {
    let id = crate::ipc::secret::parse_uuid(id).unwrap();
    f.db.read(move |c| {
        c.query_row(
            "SELECT state, native_dialog FROM approvals WHERE id = ?1",
            [id.as_slice()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    })
    .await
    .unwrap()
}

fn stage_of(job: &Value, sid: &str) -> Value {
    let stages = if job["result"]["stages"].is_array() {
        &job["result"]["stages"]
    } else {
        &job["error"]["data"]["details"]["stages"]
    };
    stages
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == sid)
        .unwrap()
        .clone()
}

/// Approval gates on a real runtime (E20-06): approved, the run goes on; rejected or expired,
/// the stages after it are skipped and the run fails (`allow_failure` doesn't apply); a cancel
/// closes the gate; `self_approval: forbidden` can't be approved.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_run_waits_at_gates() {
    let detected = crate::test_support::test_runtime().await;
    let Some((i, docker)) = detected.selected.clone() else {
        eprintln!("no container runtime: skipped");
        return;
    };
    let Some(info) = detected.reports[i].info.clone() else {
        return;
    };
    if info.os != "linux"
        || Tool::find(&info.product, &detected.reports[i].candidate.url)
            .await
            .is_none()
    {
        eprintln!("no Linux runtime with a build CLI: skipped");
        return;
    }
    let tmp = TempDir::new("run-gate-catalogue");
    let cat_dir = tmp.path().join("catalogue");
    copy(&bundle(), &cat_dir);
    let real = crate::compat::level2::tests::real_bundle();
    std::fs::write(cat_dir.join("images.json"), real.images.to_string()).unwrap();
    let runtime = Arc::new(RuntimeState::new());
    runtime.set(detected.clone());
    let f = fixture("run-gate", &cat_dir, runtime, |r| {
        crate::compat::level2::tests::node_app(r, &real, 0)
    })
    .await;
    crate::runtime::check::store(
        &f.db,
        json!({
            "runtime": { "product": info.product, "version": info.version, "api_version": info.api_version },
            "capabilities": [{ "id": "dns_isolation", "status": "passed" }],
        }),
    )
    .await
    .unwrap();
    commit_gated(&f, "allowed_when_solo").await;

    // 1. Approved: the run waits (its clock stopped), then goes on.
    let one = run_id(&start(&f.shared, PROJECT, None, None).await.unwrap());
    let g = waiting_gate(&f, one).await;
    assert_eq!(g["stage_name"], "Ship it");
    assert_eq!(g["instructions"], "Check staging first.");
    assert_eq!(g["run_number"], 1);
    // The approvals queue lists the gate (E24-02).
    let q = gate::queue(&f.shared).await.unwrap();
    let errors = crate::validate::validate_ipc("ApprovalListResult", &q);
    assert!(errors.is_empty(), "{errors:?}");
    let item = q["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["kind"] == "pipeline_gate")
        .unwrap();
    assert_eq!(item["approval_id"], g["approval_id"]);
    assert_eq!(
        (
            item["stage_name"].as_str(),
            item["instructions"].as_str(),
            item["run_number"].as_i64()
        ),
        (Some("Ship it"), Some("Check staging first."), Some(1))
    );
    wait_run(&f.db, one, "waiting_approval").await;
    // The run's row moves first, then its job.
    let mut job_waits = false;
    for _ in 0..100 {
        if f.jobs.get(one).await.unwrap().unwrap()["state"] == "waiting_approval" {
            job_waits = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(job_waits, "the run's job waits for the gate too");
    // The run's detail while it waits (E22-02): why it's held, and each stage's state so far.
    let row = detail::run_row(&f.db, PROJECT, one).await.unwrap().unwrap();
    assert_eq!(row["reason"], "pipeline_gate");
    let states = |stages: &[Value]| -> Vec<(String, String)> {
        stages
            .iter()
            .map(|st| {
                (
                    st["id"].as_str().unwrap().to_owned(),
                    st["state"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    };
    let pipeline = gated("allowed_when_solo");
    let waiting = detail::stages(&f.db, &row, &pipeline).await.unwrap();
    assert_eq!(
        states(&waiting),
        [
            ("hello".to_owned(), "succeeded".to_owned()),
            ("approve".into(), "waiting_approval".into()),
            ("after".into(), "pending".into()),
            ("rescue".into(), "pending".into())
        ]
    );
    assert!(waiting[0]["job_id"].is_string() && waiting[0]["exit_code"] == 0);
    let req = gate::approve_requirement(&f.shared, PROJECT, &gate_input(one))
        .await
        .unwrap();
    assert!(
        req.summary
            .starts_with("Approve “Ship it” in run #1 of Tiny?")
            && req.summary.ends_with("Check staging first."),
        "{}",
        req.summary
    );
    assert_eq!(req.binds["approval_id"], g["approval_id"]);
    let d = gate::approve(&f.shared, PROJECT, &gate_input(one), Some(true), None)
        .await
        .unwrap();
    assert_eq!(d["decision"], "approved");
    let job = finished(&f.jobs, one).await;
    assert_eq!(job["state"], "succeeded", "{job:#}");
    assert_eq!(stage_of(&job, "approve")["state"], "succeeded");
    assert_eq!(stage_of(&job, "after")["state"], "succeeded");
    assert_eq!(stage_of(&job, "rescue")["state"], "skipped");
    // Once finished, from the run's verdict, with the reason for what didn't run.
    let row = detail::run_row(&f.db, PROJECT, one).await.unwrap().unwrap();
    let done = detail::stages(&f.db, &row, &pipeline).await.unwrap();
    assert_eq!(
        states(&done),
        [
            ("hello".to_owned(), "succeeded".to_owned()),
            ("approve".into(), "succeeded".into()),
            ("after".into(), "succeeded".into()),
            ("rescue".into(), "skipped".into())
        ]
    );
    assert_eq!(done[3]["reason"], "runs only when an earlier stage fails");
    assert_eq!(
        approval_row(&f, g["approval_id"].as_str().unwrap()).await,
        ("consumed".to_owned(), Some(1))
    );
    let audited: i64 =
        f.db.read(|c| {
            c.query_row(
                "SELECT count(*) FROM audit_logs WHERE action IN ('pipeline.gate.request', 'pipeline.gate.approve')",
                [],
                |r| r.get(0),
            )
        })
        .await
        .unwrap();
    assert_eq!(audited, 2);
    // Decided once.
    let e = gate::reject(&f.shared, PROJECT, &gate_input(one), None)
        .await
        .unwrap_err();
    assert_eq!(e.data["code"], "PIPELINE_GATE_NOT_WAITING");

    // 2. Rejected: what follows is skipped, on_failure runs, the run fails.
    let two = run_id(&start(&f.shared, PROJECT, None, None).await.unwrap());
    waiting_gate(&f, two).await;
    let d = gate::reject(&f.shared, PROJECT, &gate_input(two), None)
        .await
        .unwrap();
    assert_eq!(d["decision"], "rejected");
    let job = finished(&f.jobs, two).await;
    assert_eq!(job["state"], "failed", "{job:#}");
    assert_eq!(stage_of(&job, "after")["state"], "skipped");
    assert_eq!(stage_of(&job, "rescue")["state"], "succeeded");
    assert_eq!(
        rows_job(&f, two, "approve").await["error"]["data"]["code"],
        "PIPELINE_GATE_REJECTED"
    );

    // 3. Undecided until it expires.
    let three = run_id(&start(&f.shared, PROJECT, None, None).await.unwrap());
    let g = waiting_gate(&f, three).await;
    let a = crate::ipc::secret::parse_uuid(g["approval_id"].as_str().unwrap()).unwrap();
    f.db.write(move |tx| {
        tx.execute(
            "UPDATE approvals SET expires_at = '2000-01-01T00:00:00.000Z' WHERE id = ?1",
            [a.as_slice()],
        )
        .map(drop)
    })
    .await
    .unwrap();
    let job = finished(&f.jobs, three).await;
    assert_eq!(job["state"], "failed", "{job:#}");
    assert_eq!(
        rows_job(&f, three, "approve").await["error"]["data"]["code"],
        "PIPELINE_GATE_EXPIRED"
    );
    assert_eq!(
        approval_row(&f, g["approval_id"].as_str().unwrap()).await.0,
        "expired"
    );

    // 4. Forbidden self-approval can't be approved; cancelling the run closes the gate.
    commit_gated(&f, "forbidden").await;
    let four = run_id(&start(&f.shared, PROJECT, None, None).await.unwrap());
    let g = waiting_gate(&f, four).await;
    let e = gate::approve_requirement(&f.shared, PROJECT, &gate_input(four))
        .await
        .unwrap_err();
    assert_eq!(e.data["code"], "PIPELINE_GATE_SELF_APPROVAL");
    f.jobs.cancel(four, four).await.unwrap();
    let job = finished(&f.jobs, four).await;
    assert_eq!(job["state"], "cancelled", "{job:#}");
    wait_run(&f.db, four, "cancelled").await;
    assert_eq!(
        approval_row(&f, g["approval_id"].as_str().unwrap()).await.0,
        "invalidated"
    );

    for run in [one, two, three, four] {
        let left = docker
            .list_containers(Some(bollard::query_parameters::ListContainersOptions {
                all: true,
                filters: Some(std::collections::HashMap::from([(
                    "label".to_owned(),
                    vec![format!("dev.veltrix.run={}", uuid_string(&run))],
                )])),
                ..Default::default()
            }))
            .await
            .unwrap();
        assert!(left.is_empty(), "{left:?}");
    }
}

/// Releases on a real runtime (E20-07): an image build for an inspected server's platform,
/// smoke-tested, with its SBOM, recorded with every FR-10 field and tagged so cleanup keeps it.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_run_creates_a_release() {
    let detected = crate::test_support::test_runtime().await;
    let Some((i, docker)) = detected.selected.clone() else {
        eprintln!("no container runtime: skipped");
        return;
    };
    let Some(info) = detected.reports[i].info.clone() else {
        return;
    };
    if info.os != "linux"
        || Tool::find(&info.product, &detected.reports[i].candidate.url)
            .await
            .is_none()
    {
        eprintln!("no Linux runtime with a build CLI: skipped");
        return;
    }
    let tmp = TempDir::new("run-release-catalogue");
    let cat_dir = tmp.path().join("catalogue");
    copy(&bundle(), &cat_dir);
    let real = crate::compat::level2::tests::real_bundle();
    std::fs::write(cat_dir.join("images.json"), real.images.to_string()).unwrap();
    let runtime = Arc::new(RuntimeState::new());
    runtime.set(detected.clone());
    let f = fixture("run-release", &cat_dir, runtime, |r| {
        crate::compat::level2::tests::node_app(r, &real, 0)
    })
    .await;
    crate::runtime::check::store(
        &f.db,
        json!({
            "runtime": { "product": info.product, "version": info.version, "api_version": info.api_version },
            "capabilities": [{ "id": "dns_isolation", "status": "passed" }],
        }),
    )
    .await
    .unwrap();
    // The tiny app's web process, and a build deployed to staging.
    let mut project: Value =
        serde_json::from_slice(&std::fs::read(f.repo.join(".veltrix/project.json")).unwrap())
            .unwrap();
    project["processes"] = json!({ "web": { "port": 8080, "health_check": {
        "path": "/up", "interval": "1s", "retries": 20, "start_period": "1s", "timeout": "2s" } } });
    project.as_object_mut().unwrap().remove("migrations");
    std::fs::write(
        f.repo.join(".veltrix/project.json"),
        serde_json::to_string_pretty(&project).unwrap(),
    )
    .unwrap();
    std::fs::write(
        f.repo.join(".veltrix/pipeline.json"),
        serde_json::to_string_pretty(&json!({ "schema_version": 1, "name": "Release", "stages": [
            { "id": "build", "type": "image_build" },
            { "id": "staging", "type": "deployment", "environment": "staging", "depends_on": ["build"] }
        ] }))
        .unwrap(),
    )
    .unwrap();
    git(&f.cli, &f.repo, &["add", "-A"]).await;
    git(&f.cli, &f.repo, &["commit", "-q", "-m", "release"]).await;
    approve_current(&f).await;
    // Staging's target, web-1, is an inspected server of this machine's architecture.
    let platform = crate::runtime::image::platform(&info.os, &info.arch);
    let arch = if platform == "linux/arm64" {
        "arm64"
    } else {
        "x86_64"
    };
    f.db.write(move |tx| {
        tx.execute(
            "INSERT INTO servers (id, label, host, arch, created_at)
             VALUES (X'05050505050505050505050505050505', 'web-1', 'web-1.example.com', ?1, 't')",
            [arch],
        )
        .map(drop)
    })
    .await
    .unwrap();

    let id = run_id(&start(&f.shared, PROJECT, None, None).await.unwrap());
    let job = finished(&f.jobs, id).await;
    assert_eq!(
        job["state"],
        "succeeded",
        "{:#}",
        rows_job(&f, id, "build").await["error"]
    );
    assert_eq!(stage_of(&job, "build")["state"], "succeeded");
    assert_eq!(stage_of(&job, "build")["reason"], Value::Null, "no warning");
    assert_eq!(stage_of(&job, "staging")["state"], "not_run");
    let build = rows_job(&f, id, "build").await;
    let release = &build["result"]["release"];
    assert_eq!(release["platform"], platform);
    assert_eq!(release["platform_assumed"], false);
    assert_eq!(release["smoke_test"], "passed", "{build:#}");
    assert_eq!(release["author"], "Test <test@example.com>");
    let digest = release["digest"].as_str().unwrap().to_owned();
    let rid = release["rid"].as_str().unwrap().to_owned();
    assert!(digest.starts_with("sha256:"));
    assert!(rid.ends_with(&digest[7..15]), "{rid} {digest}");

    // The release row, the run's link to it, and its SBOM.
    let rel = crate::ipc::secret::parse_uuid(release["release_id"].as_str().unwrap()).unwrap();
    type R = (
        String,
        String,
        String,
        String,
        String,
        String,
        Option<Vec<u8>>,
        String,
        Option<Vec<u8>>,
    );
    let row: R = f
        .db
        .read(move |c| {
            c.query_row(
                "SELECT r.digest, r.digest_kind, r.platform, r.catalogue_version, r.resolved_images,
                        r.commit_sha, r.sbom_artifact_id, r.smoke_test, p.release_id
                   FROM releases r JOIN pipeline_runs p ON p.id = r.run_id WHERE r.id = ?1",
                [rel.as_slice()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?)),
            )
        })
        .await
        .unwrap();
    assert_eq!(
        (row.0.as_str(), row.1.as_str(), row.2.as_str()),
        (digest.as_str(), "image_id", platform.as_str())
    );
    assert_eq!(row.3, "2026.12.1");
    assert!(row.4.contains("catalogue:node-24"), "{}", row.4);
    assert_eq!(row.5, release["commit"].as_str().unwrap());
    assert!(row.6.is_some());
    assert_eq!(row.7, "passed");
    assert_eq!(row.8.as_deref(), Some(rel.as_slice()));

    // Tagged, so cleanup keeps it; this test removes it.
    let tag = format!("veltrix.local/tiny:{rid}");
    let image = docker
        .inspect_image(&tag, None::<bollard::query_parameters::InspectImageOptions>)
        .await
        .unwrap();
    assert_eq!(image.id.as_deref(), Some(digest.as_str()));
    let _ = docker
        .remove_image(
            &digest,
            Some(bollard::query_parameters::RemoveImageOptions {
                force: true,
                ..Default::default()
            }),
            None,
        )
        .await;
}

/// Re-running failed stages on a real runtime (E22-05): only the failed stage and what feeds
/// it run again, at the same commit; the stage that passed is reused, and the new run says
/// which run it re-runs.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_rerun_runs_only_what_failed() {
    let detected = crate::test_support::test_runtime().await;
    let Some((i, _docker)) = detected.selected.clone() else {
        eprintln!("no container runtime: skipped");
        return;
    };
    let Some(info) = detected.reports[i].info.clone() else {
        return;
    };
    if info.os != "linux"
        || Tool::find(&info.product, &detected.reports[i].candidate.url)
            .await
            .is_none()
    {
        eprintln!("no Linux runtime with a build CLI: skipped");
        return;
    }
    let tmp = TempDir::new("run-rerun-catalogue");
    let cat_dir = tmp.path().join("catalogue");
    copy(&bundle(), &cat_dir);
    let real = crate::compat::level2::tests::real_bundle();
    std::fs::write(cat_dir.join("images.json"), real.images.to_string()).unwrap();
    let runtime = Arc::new(RuntimeState::new());
    runtime.set(detected.clone());
    let f = fixture("run-rerun", &cat_dir, runtime, |r| {
        crate::compat::level2::tests::node_app(r, &real, 0)
    })
    .await;
    crate::runtime::check::store(
        &f.db,
        json!({
            "runtime": { "product": info.product, "version": info.version, "api_version": info.api_version },
            "capabilities": [{ "id": "dns_isolation", "status": "passed" }],
        }),
    )
    .await
    .unwrap();
    let pipeline = json!({ "schema_version": 1, "name": "Rerun", "defaults": { "image": "catalogue:node-24" }, "stages": [
        { "id": "prepare", "type": "custom", "commands": ["echo prepared > prepared.txt"] },
        { "id": "flaky", "type": "custom", "depends_on": ["prepare"], "commands": ["test -f prepared.txt", "exit 4"] },
        { "id": "steady", "type": "custom", "depends_on": ["prepare"], "commands": ["echo steady"] }
    ] });
    std::fs::write(
        f.repo.join(".veltrix/pipeline.json"),
        serde_json::to_string_pretty(&pipeline).unwrap(),
    )
    .unwrap();
    git(&f.cli, &f.repo, &["add", "-A"]).await;
    git(&f.cli, &f.repo, &["commit", "-q", "-m", "rerun"]).await;
    approve_current(&f).await;

    let first = run_id(&start(&f.shared, PROJECT, None, None).await.unwrap());
    assert_eq!(finished(&f.jobs, first).await["state"], "failed");
    let row = detail::run_row(&f.db, PROJECT, first)
        .await
        .unwrap()
        .unwrap();
    let verdict = detail::stages(&f.db, &row, &pipeline).await.unwrap();
    let picked = rerun::stages(&pipeline, &verdict);
    assert_eq!(picked, ["prepare", "flaky"]);

    // A new commit on the branch doesn't change what the re-run runs.
    git(
        &f.cli,
        &f.repo,
        &["commit", "-q", "--allow-empty", "-m", "later"],
    )
    .await;
    let r = start_with(
        &f.shared,
        PROJECT,
        Some(row["commit"].as_str().unwrap()),
        None,
        Rerun {
            of: Some((first, 1)),
            plan_trigger: Some("manual".into()),
            branch: Some("main".into()),
            stages: Some(picked),
            detail: None,
        },
    )
    .await
    .unwrap();
    let second = run_id(&r);
    let job = finished(&f.jobs, second).await;
    assert_eq!(job["state"], "failed", "{job:#}");
    let states: Vec<(String, String)> = job["error"]["data"]["details"]["stages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["id"].as_str().unwrap().to_owned(),
                s["state"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        states,
        [
            ("prepare".to_owned(), "succeeded".to_owned()),
            ("flaky".into(), "failed".into()),
            ("steady".into(), "reused".into())
        ]
    );
    let again = detail::run_row(&f.db, PROJECT, second)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(again["trigger"], "rerun");
    assert_eq!(again["commit"], row["commit"]);
    assert_eq!(again["branch"], "main");
    assert_eq!(again["rerun_of"]["number"], 1);
    assert_eq!(again["rerun_of"]["only"], json!(["prepare", "flaky"]));
    let shown = detail::stages(&f.db, &again, &pipeline).await.unwrap();
    assert_eq!(shown[2]["reason"], "passed in run #1");
}

/// Git hook triggers (E23-02, E23-05): a run starts only for a matching event and branch, and
/// never for a commit VELTRIX made, a detached HEAD or a folder that isn't a project's.
#[tokio::test(flavor = "multi_thread")]
async fn git_hooks_start_runs_only_when_a_trigger_matches() {
    use crate::pipeline::triggers::fire;
    let f = fixture(
        "run-git-hooks",
        &bundle(),
        Arc::new(RuntimeState::new()),
        |r| {
            std::fs::create_dir_all(r).unwrap();
            std::fs::write(
                r.join("package.json"),
                r#"{ "engines": { "node": ">=20 <25" } }"#,
            )
            .unwrap();
        },
    )
    .await;
    let repo = f.repo.to_string_lossy().into_owned();
    let valid = |v: &Value| {
        let errors = crate::validate::validate_ipc("TriggerFireResult", v);
        assert!(errors.is_empty(), "{errors:?}");
    };

    // No triggers in the pipeline yet.
    let r = fire(&f.shared, &repo, "post-commit").await.unwrap();
    valid(&r);
    assert_eq!(
        (r["started"].as_bool(), r["reason"].as_str()),
        (Some(false), Some("no_matching_trigger"))
    );

    // A post-commit trigger on main.
    let mut p = pipeline(0);
    p["triggers"] =
        json!([{ "type": "git_hook", "events": ["post-commit"], "branches": ["main"] }]);
    std::fs::write(
        f.repo.join(".veltrix/pipeline.json"),
        serde_json::to_string_pretty(&p).unwrap(),
    )
    .unwrap();
    git(&f.cli, &f.repo, &["add", "-A"]).await;
    git(&f.cli, &f.repo, &["commit", "-q", "-m", "hooks"]).await;
    let r = fire(&f.shared, &repo, "post-commit").await.unwrap();
    valid(&r);
    assert_eq!(
        (r["started"].as_bool(), r["reason"].as_str()),
        (Some(true), Some("started"))
    );
    let run = &r["runs"][0];
    assert_eq!(run["project_id"], crate::ipc::secret::uuid_string(&PROJECT));
    let id = crate::ipc::secret::parse_uuid(run["run_id"].as_str().unwrap()).unwrap();
    let (kind, detail, branch): (String, Option<String>, Option<String>) =
        f.db.read(move |c| {
            c.query_row(
                "SELECT trigger_type, trigger_detail, ref_name FROM pipeline_runs WHERE id = ?1",
                [id.as_slice()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
        })
        .await
        .unwrap();
    assert_eq!(kind, "git_hook");
    assert_eq!(
        serde_json::from_str::<Value>(&detail.unwrap()).unwrap(),
        json!({ "event": "post-commit" })
    );
    assert_eq!(branch.as_deref(), Some("main"));
    // Held for its first configuration review, as any run is.
    wait_run(&f.db, id, "waiting_approval").await;

    // Another event, or another branch: nothing.
    let r = fire(&f.shared, &repo, "post-merge").await.unwrap();
    assert_eq!(r["reason"], "no_matching_trigger");
    git(&f.cli, &f.repo, &["checkout", "-q", "-b", "feature/x"]).await;
    let r = fire(&f.shared, &repo, "post-commit").await.unwrap();
    assert_eq!(r["reason"], "no_matching_trigger");
    git(&f.cli, &f.repo, &["checkout", "-q", "main"]).await;

    // A commit VELTRIX made (E23-05).
    std::fs::write(f.repo.join("generated.txt"), "x\n").unwrap();
    git(&f.cli, &f.repo, &["add", "-A"]).await;
    git(
        &f.cli,
        &f.repo,
        &[
            "commit",
            "-q",
            "-m",
            "Add VELTRIX configuration",
            "-m",
            "Veltrix-Generated: true",
        ],
    )
    .await;
    let r = fire(&f.shared, &repo, "post-commit").await.unwrap();
    valid(&r);
    assert_eq!(
        (r["started"].as_bool(), r["reason"].as_str()),
        (Some(false), Some("generated_commit"))
    );

    // A detached HEAD (a rebase replaying commits).
    git(&f.cli, &f.repo, &["checkout", "-q", "--detach"]).await;
    let r = fire(&f.shared, &repo, "post-commit").await.unwrap();
    assert_eq!(r["reason"], "detached_head");
    git(&f.cli, &f.repo, &["checkout", "-q", "main"]).await;

    // Not a project's repository.
    let elsewhere = f.t.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let r = fire(&f.shared, &elsewhere.to_string_lossy(), "post-commit")
        .await
        .unwrap();
    valid(&r);
    assert_eq!(r["reason"], "not_a_project");
    let r = fire(&f.shared, "/no/such/folder", "post-commit")
        .await
        .unwrap();
    assert_eq!(r["reason"], "not_a_project");

    f.jobs.cancel(id, id).await.unwrap();
    wait_run(&f.db, id, "cancelled").await;
}

/// Plain Git for polling set-up (clones and pushes through local paths).
fn plain_git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A run's id, trigger type, ref, commit and trigger detail.
type RunRow = (Vec<u8>, String, Option<String>, String, Option<String>);

/// Remote-branch polling (E23-03, E23-05): a baseline first, then a fetched run for each new
/// commit (never for a commit VELTRIX made), local branches untouched, and failures counted.
#[tokio::test(flavor = "multi_thread")]
async fn polling_records_a_baseline_then_runs_new_commits() {
    use crate::pipeline::poll::Poller;
    let f = fixture(
        "run-polling",
        &bundle(),
        Arc::new(RuntimeState::new()),
        |r| {
            std::fs::create_dir_all(r).unwrap();
            std::fs::write(
                r.join("package.json"),
                r#"{ "engines": { "node": ">=20 <25" } }"#,
            )
            .unwrap();
        },
    )
    .await;
    let mut p = pipeline(0);
    p["triggers"] = json!([{ "type": "git_poll", "branches": ["main"], "interval": "1m" }]);
    std::fs::write(
        f.repo.join(".veltrix/pipeline.json"),
        serde_json::to_string_pretty(&p).unwrap(),
    )
    .unwrap();
    git(&f.cli, &f.repo, &["add", "-A"]).await;
    git(&f.cli, &f.repo, &["commit", "-q", "-m", "poll"]).await;
    let base = f.t.path().to_path_buf();
    let origin = base.join("origin.git");
    plain_git(
        &base,
        &[
            "clone",
            "-q",
            "--bare",
            &f.repo.to_string_lossy(),
            &origin.to_string_lossy(),
        ],
    );
    plain_git(
        &f.repo,
        &["remote", "add", "origin", &origin.to_string_lossy()],
    );
    let other = base.join("other");
    plain_git(
        &base,
        &[
            "clone",
            "-q",
            &origin.to_string_lossy(),
            &other.to_string_lossy(),
        ],
    );
    for (k, v) in [
        ("user.name", "Other"),
        ("user.email", "other@example.com"),
        ("commit.gpgsign", "false"),
    ] {
        plain_git(&other, &["config", k, v]);
    }
    let local_main = plain_git(&f.repo, &["rev-parse", "main"]);
    let runs = |db: Arc<Database>| async move {
        db.read(|c| {
            let mut st = c.prepare("SELECT id, trigger_type, ref_name, commit_sha, trigger_detail FROM pipeline_runs ORDER BY number")?;
            let rows: Vec<RunRow> = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
                .filter_map(Result::ok)
                .collect();
            Ok(rows)
        })
        .await
        .unwrap()
    };
    let poller = Poller::new(Arc::clone(&f.shared));

    // The first check: a baseline, no run.
    poller.tick(Some(PROJECT)).await.unwrap();
    assert!(runs(Arc::clone(&f.db)).await.is_empty());
    let status = poller
        .status(PROJECT, &f.repo.to_string_lossy(), ".")
        .await
        .unwrap();
    let errors = crate::validate::validate_ipc("TriggerStatusResult", &status);
    assert!(errors.is_empty(), "{errors:?}");
    let t = &status["triggers"][0];
    assert_eq!(
        (
            t["remote"].as_str(),
            t["interval_seconds"].as_u64(),
            t["failures"].as_u64()
        ),
        (Some("origin"), Some(60), Some(0))
    );
    assert_eq!(t["seen"][0]["branch"], "main");
    assert_eq!(t["seen"][0]["commit"], local_main.as_str());
    assert!(t["next_check_at"].is_string() && t["last_checked_at"].is_string());

    // Nothing new: nothing runs.
    poller.tick(Some(PROJECT)).await.unwrap();
    assert!(runs(Arc::clone(&f.db)).await.is_empty());

    // A new commit pushed by someone else: fetched and run, planned for main.
    std::fs::write(other.join("feature.txt"), "x\n").unwrap();
    plain_git(&other, &["add", "-A"]);
    plain_git(&other, &["commit", "-q", "-m", "feature"]);
    plain_git(&other, &["push", "-q", "origin", "main"]);
    let new = plain_git(&other, &["rev-parse", "HEAD"]);
    poller.tick(Some(PROJECT)).await.unwrap();
    let rows = runs(Arc::clone(&f.db)).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    let (id, kind, reference, commit, detail) = &rows[0];
    assert_eq!(
        (kind.as_str(), reference.as_deref(), commit.as_str()),
        ("git_poll", Some("main"), new.as_str())
    );
    assert_eq!(
        serde_json::from_str::<Value>(detail.as_deref().unwrap()).unwrap(),
        json!({ "remote": "origin", "branch": "main" })
    );
    // Only the remote-tracking ref moved; the local branch and the folder didn't.
    assert_eq!(
        plain_git(&f.repo, &["rev-parse", "refs/remotes/origin/main"]),
        new
    );
    assert_eq!(plain_git(&f.repo, &["rev-parse", "main"]), local_main);
    assert!(!f.repo.join("feature.txt").exists());
    let id: [u8; 16] = id.as_slice().try_into().unwrap();
    wait_run(&f.db, id, "waiting_approval").await;

    // A commit VELTRIX made: seen, not run.
    std::fs::write(other.join("generated.txt"), "x\n").unwrap();
    plain_git(&other, &["add", "-A"]);
    plain_git(
        &other,
        &[
            "commit",
            "-q",
            "-m",
            "Update VELTRIX configuration",
            "-m",
            "Veltrix-Generated: true",
        ],
    );
    plain_git(&other, &["push", "-q", "origin", "main"]);
    let generated = plain_git(&other, &["rev-parse", "HEAD"]);
    poller.tick(Some(PROJECT)).await.unwrap();
    assert_eq!(runs(Arc::clone(&f.db)).await.len(), 1);
    let status = poller
        .status(PROJECT, &f.repo.to_string_lossy(), ".")
        .await
        .unwrap();
    assert_eq!(
        status["triggers"][0]["seen"][0]["commit"],
        generated.as_str()
    );
    assert!(status["triggers"][0]["seen"][0]["last_run_at"].is_string());

    // A remote that doesn't exist: the failure is counted and shown.
    p["triggers"] = json!([{ "type": "git_poll", "remote": "nowhere", "branches": ["main"] }]);
    std::fs::write(
        f.repo.join(".veltrix/pipeline.json"),
        serde_json::to_string_pretty(&p).unwrap(),
    )
    .unwrap();
    git(&f.cli, &f.repo, &["add", "-A"]).await;
    git(&f.cli, &f.repo, &["commit", "-q", "-m", "bad remote"]).await;
    poller.tick(Some(PROJECT)).await.unwrap();
    let status = poller
        .status(PROJECT, &f.repo.to_string_lossy(), ".")
        .await
        .unwrap();
    let t = &status["triggers"][0];
    assert_eq!(
        (t["remote"].as_str(), t["failures"].as_u64()),
        (Some("nowhere"), Some(1))
    );
    assert!(t["last_error"].is_string(), "{t}");

    f.jobs.cancel(id, id).await.unwrap();
    wait_run(&f.db, id, "cancelled").await;
}

/// Local schedules (E23-04): the first look records the next moment; an on-time moment runs;
/// moments passed while off are counted and notified, and `catch_up: once` runs once.
#[tokio::test(flavor = "multi_thread")]
async fn schedules_run_on_time_and_count_missed_runs() {
    use crate::pipeline::poll::Poller;
    use jiff::Timestamp;
    let f = fixture(
        "run-schedules",
        &bundle(),
        Arc::new(RuntimeState::new()),
        |r| {
            std::fs::create_dir_all(r).unwrap();
            std::fs::write(
                r.join("package.json"),
                r#"{ "engines": { "node": ">=20 <25" } }"#,
            )
            .unwrap();
        },
    )
    .await;
    let mut p = pipeline(0);
    p["triggers"] = json!([
        { "type": "schedule", "cron": "0 3 * * *" },
        { "type": "schedule", "cron": "30 4 * * *", "catch_up": "once" }
    ]);
    std::fs::write(
        f.repo.join(".veltrix/pipeline.json"),
        serde_json::to_string_pretty(&p).unwrap(),
    )
    .unwrap();
    git(&f.cli, &f.repo, &["add", "-A"]).await;
    git(&f.cli, &f.repo, &["commit", "-q", "-m", "schedules"]).await;
    // New York: 03:00 EST is 08:00Z, 04:30 is 09:30Z.
    let tz = jiff::tz::TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap();
    let at = |s: &str| s.parse::<Timestamp>().unwrap();
    let poller = Poller::new(Arc::clone(&f.shared));
    let runs = |db: Arc<Database>| async move {
        db.read(|c| {
            let mut st = c.prepare(
                "SELECT id, trigger_type, trigger_detail FROM pipeline_runs ORDER BY number",
            )?;
            let rows: Vec<(Vec<u8>, String, Option<String>)> = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .filter_map(Result::ok)
                .collect();
            Ok(rows)
        })
        .await
        .unwrap()
    };
    let status = |poller: Arc<Poller>, repo: PathBuf| async move {
        poller
            .status(PROJECT, &repo.to_string_lossy(), ".")
            .await
            .unwrap()
    };

    // First look: the next moments, no run.
    poller
        .tick_at(Some(PROJECT), at("2026-12-23T07:00:00Z"), &tz)
        .await
        .unwrap();
    assert!(runs(Arc::clone(&f.db)).await.is_empty());
    let st = status(Arc::clone(&poller), f.repo.clone()).await;
    let errors = crate::validate::validate_ipc("TriggerStatusResult", &st);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(st["schedules"][0]["next_run_at"], "2026-12-23T08:00:00Z");
    assert_eq!(st["schedules"][1]["next_run_at"], "2026-12-23T09:30:00Z");
    assert_eq!(
        (
            st["schedules"][0]["missed"].as_i64(),
            st["schedules"][1]["catch_up"].as_bool()
        ),
        (Some(0), Some(true))
    );

    // Not yet due: nothing.
    poller
        .tick_at(Some(PROJECT), at("2026-12-23T07:59:50Z"), &tz)
        .await
        .unwrap();
    assert!(runs(Arc::clone(&f.db)).await.is_empty());

    // On time (30 s late): a run, for that moment.
    poller
        .tick_at(Some(PROJECT), at("2026-12-23T08:00:30Z"), &tz)
        .await
        .unwrap();
    let rows = runs(Arc::clone(&f.db)).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1, "schedule");
    assert_eq!(
        serde_json::from_str::<Value>(rows[0].2.as_deref().unwrap()).unwrap(),
        json!({ "cron": "0 3 * * *", "scheduled_for": "2026-12-23T08:00:00Z", "catch_up": false })
    );
    let st = status(Arc::clone(&poller), f.repo.clone()).await;
    assert_eq!(st["schedules"][0]["next_run_at"], "2026-12-24T08:00:00Z");
    assert!(st["schedules"][0]["last_run_at"].is_string());

    // Off from before 09:30Z on the 23rd until noon on the 26th.
    poller
        .tick_at(Some(PROJECT), at("2026-12-26T12:00:00Z"), &tz)
        .await
        .unwrap();
    let rows = runs(Arc::clone(&f.db)).await;
    // The 03:00 schedule missed the 24th, 25th and 26th and doesn't catch up; the 04:30 one
    // missed the 23rd to the 26th and runs once.
    assert_eq!(rows.len(), 2, "{rows:?}");
    let detail: Value = serde_json::from_str(rows[1].2.as_deref().unwrap()).unwrap();
    assert_eq!(
        (detail["cron"].as_str(), detail["catch_up"].as_bool()),
        (Some("30 4 * * *"), Some(true))
    );
    assert_eq!(detail["scheduled_for"], "2026-12-26T09:30:00Z");
    let st = status(Arc::clone(&poller), f.repo.clone()).await;
    assert_eq!(st["schedules"][0]["missed"], 3);
    assert_eq!(st["schedules"][1]["missed"], 4);
    assert_eq!(st["schedules"][0]["next_run_at"], "2026-12-27T08:00:00Z");
    let notices: Vec<(String, String)> =
        f.db.read(|c| {
            let mut st = c.prepare("SELECT kind, title FROM notifications ORDER BY created_at")?;
            let rows = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .filter_map(Result::ok)
                .collect();
            Ok(rows)
        })
        .await
        .unwrap();
    assert_eq!(notices.len(), 2, "{notices:?}");
    assert!(notices.iter().all(|(k, _)| k == "schedule_missed"));
    assert!(notices[0].1.contains("missed 3 run(s)"), "{notices:?}");

    let ids: Vec<[u8; 16]> = runs(Arc::clone(&f.db))
        .await
        .iter()
        .map(|(id, _, _)| id.as_slice().try_into().unwrap())
        .collect();
    for id in &ids {
        f.jobs.cancel(*id, *id).await.unwrap();
    }
    for id in ids {
        assert_eq!(finished(&f.jobs, id).await["state"], "cancelled");
    }
}
