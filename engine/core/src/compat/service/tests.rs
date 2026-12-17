use std::sync::Arc;

use serde_json::{Map, Value, json};

use super::*;
use crate::test_support::TempDir;

#[test]
fn submissions_check_the_commit() {
    let mut input = Map::new();
    input.insert("commit".into(), json!("HEAD~1"));
    let e = submission([3; 16], input).unwrap_err();
    assert_eq!(e.data["code"], "VALIDATION_SCHEMA");
    let mut input = Map::new();
    input.insert("commit".into(), json!("a".repeat(40)));
    input.insert("targets".into(), json!({ "php": "8.3" }));
    let s = submission([3; 16], input).unwrap();
    assert_eq!((s.kind.as_str(), s.project_id), (KIND, Some([3; 16])));
}

#[test]
fn earlier_versions_and_paths() {
    let deps = json!({ "services": [
        { "name": "db", "engine": "mysql", "version": "8.4" },
        { "name": "broken" }
    ] });
    let p = previous_of(&deps, "the last commit");
    assert_eq!(p.len(), 1);
    assert_eq!(
        (
            p[0].name.as_str(),
            p[0].engine.as_str(),
            p[0].version.as_str(),
            p[0].from.as_str()
        ),
        ("db", "mysql", "8.4", "the last commit")
    );
    assert_eq!(
        dependencies_path(".").unwrap().as_str(),
        ".veltrix/dependencies.json"
    );
    assert_eq!(
        dependencies_path("apps/web/").unwrap().as_str(),
        "apps/web/.veltrix/dependencies.json"
    );
}

/// Without a container runtime the job fails before it checks anything out.
#[tokio::test(flavor = "multi_thread")]
async fn the_job_needs_a_runtime() {
    let t = TempDir::new("compat-job");
    let (db, project) = crate::compat::store::tests::db_with_project(t.path()).await;
    let db = Arc::new(db);
    let lifecycle = crate::lifecycle::Lifecycle::new();
    lifecycle.mark_ready();
    let runner: Arc<dyn JobRunner> = Arc::new(Level2Runner {
        database: Arc::clone(&db),
        git: Arc::new(GitState::new()),
        runtime: Arc::new(RuntimeState::new()),
        data: t.path().to_path_buf(),
        install: "test-install".into(),
    });
    let jobs = crate::jobs::Scheduler::new(
        Arc::clone(&db),
        lifecycle,
        None,
        vec![runner],
        crate::jobs::Limits::default(),
    );
    let s = submission(project, Map::new()).unwrap();
    let id = s.id;
    jobs.submit(s).await.unwrap();
    let job = loop {
        let j = jobs.get(id).await.unwrap().unwrap();
        if j["finished_at"].is_string() {
            break j;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(job["state"], "failed", "{job}");
    assert_eq!(job["error"]["data"]["code"], "RUNTIME_NOT_FOUND", "{job}");
    assert!(!t.path().join("worktrees").exists());
    let _: Value = job;
}

/// The `compat.level2` job end to end on a real runtime: a commit of a tiny Node.js app tested
/// at Node.js 22, stored, its worktree removed; the same request again comes from the cache.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_level2_job_runs_and_is_reused() {
    use crate::git::cli::{GitCli, Repo, Trust};
    let detected = crate::test_support::test_runtime().await;
    let Some((i, _)) = detected.selected.clone() else {
        eprintln!("no container runtime: skipped");
        return;
    };
    let Some(info) = detected.reports[i].info.clone() else {
        return;
    };
    if info.os != "linux"
        || crate::runtime::build::Tool::find(&info.product, &detected.reports[i].candidate.url)
            .await
            .is_none()
    {
        eprintln!("no Linux runtime with a build CLI: skipped");
        return;
    }
    let t = TempDir::new("compat-job-real");
    let data = t.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let db = Arc::new(Database::open(&data).unwrap());

    // The catalogue: the example bundle with real Node.js images.
    let cat = crate::compat::level2::tests::real_bundle();
    let cat_dir = t.path().join("catalogue");
    let src = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../schemas/catalogue/v1/examples/bundle");
    for entry in walk(&src) {
        let rel = entry.strip_prefix(&src).unwrap();
        let to = cat_dir.join(rel);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(&entry, &to).unwrap();
    }
    std::fs::write(cat_dir.join("images.json"), cat.images.to_string()).unwrap();

    // The app, committed.
    let repo = t.path().join("tiny");
    crate::compat::level2::tests::node_app(&repo, &cat, 0);
    std::fs::create_dir_all(repo.join(".veltrix")).unwrap();
    std::fs::write(
        repo.join(".veltrix/project.json"),
        json!({ "schema_version": 1,
            "app": { "language": "node", "framework": "node-generic", "type": "server" },
            "processes": { "web": { "port": 8080, "health_check": { "path": "/up", "interval": "1s", "retries": 10, "start_period": "1s", "timeout": "2s" } } } })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        repo.join(".veltrix/dependencies.json"),
        json!({ "schema_version": 1, "catalogue_version": "2026.12.1",
            "runtimes": { "node": { "selected": "24" } }, "services": [] })
        .to_string(),
    )
    .unwrap();
    let git = match crate::git::detect(&crate::git::Search::system()).await {
        crate::git::Detection::Ready(g) => g,
        other => panic!("tests need Git 2.34+: {other:?}"),
    };
    let cli = GitCli::new(git.path.clone(), t.path().join("no-hooks")).unwrap();
    let state = Arc::new(GitState::new());
    state.set(crate::git::Detection::Ready(git));
    state.set_cli(cli.clone());
    let full = Repo::new(&repo, Trust::Full);
    let token = CancelToken::new();
    for args in [
        &["init", "-q"][..],
        &["config", "user.name", "Test"],
        &["config", "user.email", "test@example.com"],
        &["config", "commit.gpgsign", "false"],
        &["add", "-A"],
        &["commit", "-q", "-m", "first"],
    ] {
        let mut c = cli.command(&full, args[0]).writes();
        for a in &args[1..] {
            c = c.flag(a);
        }
        c.run(&token).await.unwrap();
    }

    let (repo_path, cat_path) = (
        repo.to_string_lossy().into_owned(),
        cat_dir.to_string_lossy().into_owned(),
    );
    db.write(move |tx| {
        tx.execute_batch("INSERT INTO workspaces VALUES (X'01010101010101010101010101010101', 'W', 't', NULL);")?;
        tx.execute(
            "INSERT INTO repositories (id, path, created_at) VALUES (X'02020202020202020202020202020202', ?1, 't')",
            [repo_path],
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
            [cat_path],
        )
        .map(drop)
    })
    .await
    .unwrap();
    // The runtime's capability check found no DNS leak.
    crate::runtime::check::store(
        &db,
        json!({
            "runtime": { "product": info.product, "version": info.version, "api_version": info.api_version },
            "capabilities": [{ "id": "dns_isolation", "status": "passed" }],
        }),
    )
    .await
    .unwrap();
    let runtime = Arc::new(RuntimeState::new());
    runtime.set(detected.clone());

    let lifecycle = crate::lifecycle::Lifecycle::new();
    lifecycle.mark_ready();
    let runner: Arc<dyn JobRunner> = Arc::new(Level2Runner {
        database: Arc::clone(&db),
        git: state,
        runtime,
        data: data.clone(),
        install: "test-install-l2-job".into(),
    });
    let jobs = crate::jobs::Scheduler::new(
        Arc::clone(&db),
        lifecycle,
        None,
        vec![runner],
        crate::jobs::Limits::default(),
    );
    let run = |jobs: Arc<crate::jobs::Scheduler>| async move {
        let mut input = Map::new();
        input.insert("targets".into(), json!({ "node": "22" }));
        let s = submission([3; 16], input).unwrap();
        let id = s.id;
        jobs.submit(s).await.unwrap();
        loop {
            let j = jobs.get(id).await.unwrap().unwrap();
            if j["finished_at"].is_string() {
                break (id, j);
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    };
    let jobs = Arc::new(jobs);
    let (id, job) = run(Arc::clone(&jobs)).await;
    assert_eq!(job["state"], "succeeded", "{job}");
    let r = &job["result"];
    assert_eq!(r["cached"], false);
    assert_eq!(r["job_id"], crate::ipc::secret::uuid_string(&id));
    let status = |id: &str| {
        r["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap()["status"]
            .clone()
    };
    assert_eq!(
        (status("L2-install"), status("L2-tests"), status("L2-boot")),
        (json!("passed"), json!("passed"), json!("passed")),
        "{r:#}"
    );
    assert_eq!(r["targets"]["node"], "22");
    assert!(
        !data
            .join("worktrees")
            .join(crate::ipc::secret::uuid_string(&[3; 16]))
            .join(crate::ipc::secret::uuid_string(&id))
            .exists(),
        "the job's worktree is removed"
    );
    let stored = crate::compat::store::latest(&db, [3; 16], 2)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.job_id, Some(id));

    // The same commit, targets and catalogue: the stored report.
    let (_, again) = run(Arc::clone(&jobs)).await;
    assert_eq!(again["state"], "succeeded", "{again}");
    assert_eq!(again["result"]["cached"], true);
    assert_eq!(again["result"]["id"], r["id"]);

    // The project's package cache stays by design (E18-03); the test's goes.
    let docker = detected.selected.clone().unwrap().1;
    let _ = docker
        .remove_volume(
            &crate::runtime::cache::volume(&[3; 16], crate::runtime::cache::Manager::Npm),
            None::<bollard::query_parameters::RemoveVolumeOptions>,
        )
        .await;
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}
