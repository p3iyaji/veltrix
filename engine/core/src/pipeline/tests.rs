use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::json;

use super::*;
use crate::git::cli::Trust;
use crate::test_support::TempDir;

#[test]
fn branch_globs() {
    for (p, b, want) in [
        ("main", "main", true),
        ("main", "mainline", false),
        ("release/*", "release/1.2", true),
        ("release/*", "release/1/hotfix", false),
        ("release/**", "release/1/hotfix", true),
        ("*", "feature/x", false),
        ("**", "feature/x", true),
        ("feat-*-x", "feat-abc-x", true),
    ] {
        assert_eq!(branch_matches(p, b), want, "{p} {b}");
    }
}

#[test]
fn the_plan_orders_the_dag_and_decides_known_conditions() {
    let pipeline = json!({ "stages": [
        { "id": "install", "type": "dependency_install", "commands": ["x"] },
        { "id": "tests", "type": "test", "depends_on": ["install"], "commands": ["x"], "allow_failure": true },
        { "id": "lint", "type": "static_analysis", "depends_on": ["install"], "commands": ["x"], "when": { "status": "always" } },
        { "id": "build", "type": "image_build", "depends_on": ["tests", "lint"] },
        { "id": "nightly", "type": "custom", "depends_on": ["install"], "commands": ["x"], "when": { "events": ["schedule"] } },
        { "id": "staging", "type": "deployment", "depends_on": ["build"], "environment": "staging", "when": { "branches": ["main", "release/*"], "paths_changed": ["src/**"] } }
    ] });
    let p = plan(&pipeline, Some("main"), "manual");
    assert_eq!(
        p["layers"],
        json!([
            ["install"],
            ["tests", "lint", "nightly"],
            ["build"],
            ["staging"]
        ])
    );
    let stage = |p: &Value, id: &str| {
        p["stages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(stage(&p, "tests")["allow_failure"], true);
    assert_eq!(stage(&p, "lint")["deferred"], json!(["status"]));
    let nightly = stage(&p, "nightly");
    assert_eq!(nightly["decision"], "skipped");
    assert_eq!(
        nightly["reason"],
        "runs only when started by schedule, not manual"
    );
    let staging = stage(&p, "staging");
    assert_eq!(
        (staging["decision"].as_str(), staging["layer"].as_u64()),
        (Some("planned"), Some(3))
    );
    assert_eq!(staging["deferred"], json!(["paths_changed"]));

    assert_eq!(
        stage(&plan(&pipeline, Some("release/2.0"), "manual"), "staging")["decision"],
        "planned"
    );
    let feature = stage(&plan(&pipeline, Some("feature/x"), "schedule"), "staging");
    assert_eq!(
        feature["reason"],
        "runs only on branches main, release/*, not feature/x"
    );
    assert_eq!(
        stage(&plan(&pipeline, Some("feature/x"), "schedule"), "nightly")["decision"],
        "planned"
    );
    let detached = stage(&plan(&pipeline, None, "manual"), "staging");
    assert_eq!(
        detached["reason"],
        "runs only on branches main, release/*, and this commit isn't on a branch"
    );
}

#[test]
fn a_commit_seen_by_the_rules() {
    let entries = [
        TreeEntry {
            path: "composer.json".into(),
            symlink: false,
            oid: "a".into(),
        },
        TreeEntry {
            path: "apps/web/Dockerfile".into(),
            symlink: false,
            oid: "b".into(),
        },
        TreeEntry {
            path: "apps/web/out".into(),
            symlink: true,
            oid: "c".into(),
        },
        TreeEntry {
            path: "apps/web/in".into(),
            symlink: true,
            oid: "d".into(),
        },
        TreeEntry {
            path: "apps/abs".into(),
            symlink: true,
            oid: "e".into(),
        },
    ];
    let mut r = CommitRepo::new(&entries);
    r.blobs.insert("composer.json".into(), b"{}".to_vec());
    r.blobs
        .insert("apps/web/out".into(), b"../../../etc".to_vec());
    r.blobs.insert("apps/web/in".into(), b"../web".to_vec());
    r.blobs.insert("apps/abs".into(), b"/etc".to_vec());
    assert_eq!(r.read("./composer.json"), Some(b"{}".to_vec()));
    assert_eq!(
        r.read("apps/web/Dockerfile"),
        None,
        "only what was read from Git"
    );
    assert!(r.exists("apps/web/Dockerfile") && r.exists("apps/web") && r.exists("apps"));
    assert!(!r.exists("apps/api"));
    assert!(r.outside("apps/web/out"));
    assert!(r.outside("apps/web/out/passwd"));
    assert!(!r.outside("apps/web/in/Dockerfile"));
    assert!(r.outside("apps/abs"));
    assert!(r.outside("../x"));
    assert!(!r.outside("apps/web/Dockerfile"));
}

// ---- pipeline.plan on a real repository ----

fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/veltrix/v1/examples/laravel")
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

async fn git(cli: &GitCli, repo: &Path, args: &[&str]) {
    // The wrapper takes engine-written (static) arguments; these are the test's own.
    let mut c = cli
        .command(&Repo::new(repo, Trust::Full), leak(args[0]))
        .writes();
    for a in &args[1..] {
        c = c.flag(leak(a));
    }
    c.run(&CancelToken::new()).await.unwrap();
}

fn leak(s: &str) -> &'static str {
    Box::leak(s.to_owned().into_boxed_str())
}

#[tokio::test(flavor = "multi_thread")]
async fn plans_come_from_the_commit() {
    let t = TempDir::new("pipeline-plan");
    let detected = match crate::git::detect(&crate::git::Search::system()).await {
        crate::git::Detection::Ready(g) => g,
        other => panic!("tests need Git 2.34+: {other:?}"),
    };
    let cli = GitCli::new(detected.path.clone(), t.path().join("no-hooks")).unwrap();
    let state = Arc::new(GitState::new());
    state.set(crate::git::Detection::Ready(detected));
    state.set_cli(cli.clone());
    let repo = t.path().join("shop");
    copy(&examples(), &repo.join(".veltrix"));
    std::fs::write(
        repo.join("composer.json"),
        r#"{ "require": { "php": "^8.3" } }"#,
    )
    .unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.name", "Test"],
        &["config", "user.email", "test@example.com"],
        &["config", "commit.gpgsign", "false"],
        &["add", "-A"],
        &["commit", "-q", "-m", "first"],
        &["branch", "feature/x"],
    ] {
        git(&cli, &repo, args).await;
    }
    let db = Database::open(t.path()).unwrap();
    let path = repo.to_string_lossy().into_owned();
    db.write(move |tx| {
        tx.execute_batch("INSERT INTO workspaces VALUES (X'01010101010101010101010101010101', 'W', 't', NULL);")?;
        tx.execute(
            "INSERT INTO repositories (id, path, created_at) VALUES (X'02020202020202020202020202020202', ?1, 't')",
            [path],
        )?;
        tx.execute_batch(
            "INSERT INTO projects (id, workspace_id, repository_id, name, slug, created_at)
               VALUES (X'03030303030303030303030303030303', X'01010101010101010101010101010101',
                       X'02020202020202020202020202020202', 'Shop', 'shop', 't');",
        )
    })
    .await
    .unwrap();
    let project = [3; 16];

    // HEAD on main: valid, hashed as the committed files, the first review pending.
    let p = preview(&db, &state, project, None, "manual").await.unwrap();
    assert!(
        crate::validate::validate_ipc("PipelinePlanResult", &p).is_empty(),
        "{:?}",
        crate::validate::validate_ipc("PipelinePlanResult", &p)
    );
    assert_eq!(p["valid"], true, "{:#}", p["findings"]);
    assert_eq!(p["branch"], "main");
    assert_eq!(p["pipeline_name"], "Laravel CI/CD");
    let folder = drift::read_folder(&repo).unwrap().unwrap();
    assert_eq!(p["config_hash"], drift::config_hash(&folder.files));
    assert_eq!(
        (p["gate"]["needed"].as_bool(), p["gate"]["first"].as_bool()),
        (Some(true), Some(true))
    );
    let ids: Vec<&str> = p["stages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        [
            "install",
            "static-analysis",
            "audit",
            "tests",
            "build",
            "staging",
            "approval",
            "production"
        ]
    );
    let staging = p["stages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "staging")
        .unwrap();
    assert_eq!(staging["decision"], "planned");
    let approved = crate::config::sensitive::approved_hash(&db, project)
        .await
        .unwrap();
    assert_eq!(approved, None, "planning approves nothing");

    // Another branch, and a commit ID: staging (main only) is skipped.
    let f = preview(&db, &state, project, Some("feature/x"), "git_poll")
        .await
        .unwrap();
    assert_eq!(
        (f["branch"].as_str(), f["trigger"].as_str()),
        (Some("feature/x"), Some("git_poll"))
    );
    let staging = f["stages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "staging")
        .unwrap();
    assert_eq!(staging["decision"], "skipped");
    let by_id = preview(
        &db,
        &state,
        project,
        Some(p["commit"].as_str().unwrap()),
        "manual",
    )
    .await
    .unwrap();
    assert_eq!(by_id["branch"], Value::Null);

    // Uncommitted edits don't count: the plan is the commit's.
    std::fs::write(repo.join(".veltrix/pipeline.json"), "{ broken").unwrap();
    let again = preview(&db, &state, project, None, "manual").await.unwrap();
    assert_eq!(again["config_hash"], p["config_hash"]);
    assert_eq!(again["valid"], true);

    // A broken committed configuration: its findings, no stages.
    git(&cli, &repo, &["add", "-A"]).await;
    git(&cli, &repo, &["commit", "-q", "-m", "broken"]).await;
    let broken = preview(&db, &state, project, None, "manual").await.unwrap();
    assert_eq!(broken["valid"], false);
    assert!(!broken["findings"].as_array().unwrap().is_empty());
    assert_eq!(broken["stages"], json!([]));
    assert!(crate::validate::validate_ipc("PipelinePlanResult", &broken).is_empty());

    // Unknown refs and triggers.
    let e = preview(&db, &state, project, Some("nope"), "manual")
        .await
        .unwrap_err();
    assert!(
        e.data["code"].as_str().unwrap().starts_with("GIT_"),
        "{e:?}"
    );
    let e = preview(&db, &state, project, None, "cron")
        .await
        .unwrap_err();
    assert_eq!(e.data["code"], "VALIDATION_SCHEMA");
}
