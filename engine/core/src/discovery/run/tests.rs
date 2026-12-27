use std::path::Path;

use serde_json::json;

use super::*;
use crate::test_support::TempDir;

fn write(root: &Path, path: &str, text: &str) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn app(t: &TempDir) -> PathBuf {
    let r = t.path().join("shop");
    write(
        &r,
        "composer.json",
        "{\n  \"require\": {\n    \"php\": \"^8.3\"\n  }\n}\n",
    );
    write(
        &r,
        "package.json",
        "{ \"engines\": { \"node\": \">=20\" } }",
    );
    write(&r, ".nvmrc", "22\n");
    write(&r, "composer.lock", "{");
    r
}

fn later() -> Instant {
    Instant::now() + RUN_TIME
}

#[test]
fn a_run_is_deterministic_and_in_the_results_format() {
    let t = TempDir::new("run-result");
    let r = app(&t);
    let ds = detectors::built_in().unwrap();
    let packs = pack_versions(&ds);
    assert_eq!(
        packs,
        BTreeMap::from([
            ("core".to_owned(), "1.1.0".to_owned()),
            ("laravel".to_owned(), "1.1.0".to_owned()),
            ("nodejs".to_owned(), "1.0.0".to_owned())
        ])
    );
    let repo = Repository {
        head: Some("a1b2c3".into()),
        dirty: true,
        problem: None,
    };
    let one = result(
        "run-1",
        &repo,
        "0.1.0",
        &packs,
        None,
        &discover(&r, &r, &ds, None, &BTreeMap::new(), later()).unwrap(),
    );
    let two = result(
        "run-1",
        &repo,
        "0.1.0",
        &packs,
        None,
        &discover(&r, &r, &ds, None, &BTreeMap::new(), later()).unwrap(),
    );
    assert_eq!(one, two, "the same files give the same result");
    assert!(
        crate::validate::validate_ipc("DiscoveryProfileGetResult", &one).is_empty(),
        "{:?}",
        crate::validate::validate_ipc("DiscoveryProfileGetResult", &one)
    );
    assert_eq!(
        (one["head"].as_str(), one["dirty"].as_bool()),
        (Some("a1b2c3"), Some(true))
    );
    assert_eq!(
        one["versions"],
        json!({ "engine": "0.1.0", "packs": { "core": "1.1.0", "laravel": "1.1.0", "nodejs": "1.0.0" }, "catalogue": null })
    );
    assert_eq!(one["proposal"], json!({}));
    let php = &one["fields"]["runtime.php.constraint"];
    assert_eq!(php["value"], "^8.3");
    assert_eq!(
        php["because"][0],
        json!({ "source": { "file": "composer.json", "pointer": "/require/php", "line": 3 }, "detector": "core.php-runtime@1.1.0" })
    );
    // Both manifests and no framework pack yet: the language is asked; no catalogue: so are
    // the versions.
    let confirm: Vec<&str> = one["requires_confirmation"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        confirm.contains(&"app.language") && confirm.contains(&"runtime.node.selected"),
        "{confirm:?}"
    );
    let codes: Vec<&str> = one["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|w| w["code"].as_str())
        .collect();
    assert!(codes.contains(&"DISCOVERY_NOTE"), "{codes:?}");
    assert!(
        one["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["message"]
                .as_str()
                .unwrap_or_default()
                .contains("No catalogue is installed")),
        "{}",
        one["warnings"]
    );
    assert_eq!(
        one["index"]["manifests"],
        json!(
            ["composer.json", "package.json", ".nvmrc"]
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
        )
    );
}

#[test]
fn skipped_files_and_partial_runs_are_reported() {
    let t = TempDir::new("run-skipped");
    let r = app(&t);
    write(&r, "storage/huge.json", &" ".repeat((5 << 20) + 1));
    #[cfg(unix)]
    std::os::unix::fs::symlink(t.path(), r.join("outside")).unwrap();
    let repo = Repository {
        problem: Some("Git isn't installed".into()),
        ..Repository::default()
    };
    let o = discover(
        &r,
        &r,
        &detectors::built_in().unwrap(),
        None,
        &BTreeMap::new(),
        later(),
    )
    .unwrap();
    let v = result(
        "run-2",
        &repo,
        "0.1.0",
        &BTreeMap::new(),
        Some("2026.12.1"),
        &o,
    );
    let skipped: Vec<(&str, &str)> = v["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["path"].as_str().unwrap(), s["reason"].as_str().unwrap()))
        .collect();
    assert!(
        skipped.contains(&("storage/huge.json", "size_limit")),
        "{skipped:?}"
    );
    #[cfg(unix)]
    assert!(
        skipped.contains(&("outside", "link_outside")),
        "{skipped:?}"
    );
    assert_eq!(v["warnings"][0]["code"], "DISCOVERY_NO_GIT");
    assert_eq!(v["warnings"][0]["explanation_id"], "discovery.no_git");
    assert_eq!(v["head"], Value::Null);
    // Out of time before it starts: partial, and said so.
    let o = discover(
        &r,
        &r,
        &detectors::built_in().unwrap(),
        None,
        &BTreeMap::new(),
        Instant::now(),
    )
    .unwrap();
    let v = result(
        "run-3",
        &Repository::default(),
        "0.1.0",
        &BTreeMap::new(),
        None,
        &o,
    );
    assert!(
        v["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["code"] == "DISCOVERY_PARTIAL")
    );
}

async fn database(t: &TempDir, repo: &Path) -> Arc<Database> {
    std::fs::create_dir_all(t.path().join("data")).unwrap();
    let db = Arc::new(Database::open(&t.path().join("data")).unwrap());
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
    db
}

#[tokio::test]
async fn runs_are_stored_as_profile_versions() {
    let t = TempDir::new("run-store");
    let r = app(&t);
    let db = database(&t, &r).await;
    let project = [3; 16];
    assert_eq!(latest(&db, project, None).await.unwrap(), None);
    let o = discover(
        &r,
        &r,
        &detectors::built_in().unwrap(),
        None,
        &BTreeMap::new(),
        later(),
    )
    .unwrap();
    let first = result(
        "0190f6a0-0000-7000-8000-000000000001",
        &Repository::default(),
        "0.1.0",
        &BTreeMap::new(),
        None,
        &o,
    );
    store(
        &db,
        project,
        [1; 16],
        &first,
        json!([{ "fact": "x" }]),
        "2026-12-10T10:00:00.000Z".into(),
    )
    .await
    .unwrap();
    let mut second = first.clone();
    second["run_id"] = json!("second");
    store(
        &db,
        project,
        [2; 16],
        &second,
        json!({}),
        "2026-12-10T10:05:00.000Z".into(),
    )
    .await
    .unwrap();
    assert_eq!(latest(&db, project, None).await.unwrap(), Some(second));
    assert_eq!(
        latest(&db, project, Some([1; 16])).await.unwrap(),
        Some(first)
    );
    assert_eq!(latest(&db, [9; 16], None).await.unwrap(), None);
    let (head, facts): (Option<String>, String) = db
        .read(|c| {
            c.query_row(
                "SELECT head_sha, facts FROM project_profile_versions WHERE id = ?1",
                [[1u8; 16].as_slice()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
        })
        .await
        .unwrap();
    assert_eq!((head, facts.as_str()), (None, "[{\"fact\":\"x\"}]"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_job_reads_git_runs_discovery_and_stores_the_result() {
    use crate::git::cli::{GitCli, Repo, Trust};
    let t = TempDir::new("run-job");
    let r = app(&t);
    let git = match crate::git::detect(&crate::git::Search::system()).await {
        crate::git::Detection::Ready(g) => g,
        other => panic!("tests need Git 2.34+: {other:?}"),
    };
    let cli = GitCli::new(git.path.clone(), t.path().join("no-hooks")).unwrap();
    let state = Arc::new(crate::git::GitState::new());
    state.set(crate::git::Detection::Ready(git));
    state.set_cli(cli.clone());
    let token = crate::cancel::CancelToken::new();
    let full = Repo::new(&r, Trust::Full);
    cli.command(&full, "init")
        .flag("-q")
        .writes()
        .run(&token)
        .await
        .unwrap();
    let db = database(&t, &r).await;

    let lifecycle = crate::lifecycle::Lifecycle::new();
    lifecycle.mark_ready();
    let runner: Arc<dyn JobRunner> = Arc::new(DiscoveryRunner {
        database: Arc::clone(&db),
        git: state,
    });
    let jobs = crate::jobs::Scheduler::new(
        Arc::clone(&db),
        lifecycle,
        None,
        vec![runner],
        crate::jobs::Limits::default(),
    );
    let s = submission([3; 16]).unwrap();
    let id = s.id;
    jobs.submit(s).await.unwrap();
    let job = loop {
        let j = jobs.get(id).await.unwrap().unwrap();
        if j["finished_at"].is_string() {
            break j;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(job["state"], "succeeded", "{job}");
    assert_eq!(
        job["result"]["run_id"],
        crate::ipc::secret::uuid_string(&id)
    );
    let stored = latest(&db, [3; 16], None).await.unwrap().unwrap();
    // No commits yet, and every file is new: no HEAD, and dirty.
    assert_eq!(
        (stored["head"].clone(), stored["dirty"].clone()),
        (Value::Null, json!(true))
    );
    assert!(
        stored["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .all(|w| w["code"] != "DISCOVERY_NO_GIT"),
        "{}",
        stored["warnings"]
    );
    assert_eq!(stored["fields"]["runtime.php.constraint"]["value"], "^8.3");
    assert_eq!(
        stored["baseline"],
        Value::Null,
        "a first run has nothing to compare with"
    );

    // composer.json changes: the next run proposes the difference against the last run.
    write(
        &r,
        "composer.json",
        "{\n  \"require\": {\n    \"php\": \"^8.4\"\n  }\n}\n",
    );
    let s2 = submission([3; 16]).unwrap();
    let id2 = s2.id;
    jobs.submit(s2).await.unwrap();
    loop {
        let j = jobs.get(id2).await.unwrap().unwrap();
        if j["finished_at"].is_string() {
            assert_eq!(j["state"], "succeeded", "{j}");
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let second = latest(&db, [3; 16], None).await.unwrap().unwrap();
    assert_eq!(second["baseline"], "previous_run");
    let change = second["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["field"] == "runtime.php.constraint")
        .unwrap()
        .clone();
    assert_eq!(
        (
            change["from"].clone(),
            change["to"].clone(),
            change["kind"].clone()
        ),
        (json!("^8.3"), json!("^8.4"), json!("changed"))
    );
    assert!(
        crate::validate::validate_ipc("DiscoveryProfileGetResult", &second).is_empty(),
        "{:?}",
        crate::validate::validate_ipc("DiscoveryProfileGetResult", &second)
    );
}

#[test]
fn unchanged_detectors_are_reused_and_changed_ones_re_run() {
    let t = TempDir::new("run-incremental");
    let r = app(&t);
    let ds = detectors::built_in().unwrap();
    let first = discover(&r, &r, &ds, None, &BTreeMap::new(), later()).unwrap();
    assert_eq!(first.cache.len(), detectors::built_in().unwrap().len());
    // Nothing changed: every detector's result comes from the cache, the same facts.
    let again = discover_with(&r, &r, &ds, None, &BTreeMap::new(), &first.cache, later()).unwrap();
    assert_eq!(again.found.facts, first.found.facts);
    assert_eq!(again.cache, first.cache);
    // A planted cache proves reuse: an unchanged input keeps it, a changed one re-runs.
    let mut planted = first.cache.clone();
    for c in planted.values_mut() {
        c.facts.clear();
    }
    let reused = discover_with(&r, &r, &ds, None, &BTreeMap::new(), &planted, later()).unwrap();
    assert!(
        reused.found.facts.is_empty(),
        "both detectors reused the planted results"
    );
    write(
        &r,
        "composer.json",
        "{\n  \"require\": {\n    \"php\": \"^8.4\"\n  }\n}\n",
    );
    let changed = discover_with(&r, &r, &ds, None, &BTreeMap::new(), &planted, later()).unwrap();
    let php: Vec<&str> = changed
        .found
        .facts
        .iter()
        .filter(|f| f.fact == "runtime.php.constraint")
        .filter_map(|f| f.value.as_str())
        .collect();
    assert_eq!(php, ["^8.4"], "the PHP detector re-ran");
    assert!(
        !changed
            .found
            .facts
            .iter()
            .any(|f| f.fact.starts_with("runtime.node")),
        "the Node.js one didn't"
    );
}

#[test]
fn the_input_fingerprint_follows_manifests_not_source_files() {
    let t = TempDir::new("run-inputs");
    let r = app(&t);
    write(&r, "src/main.php", "<?php");
    let fp = |r: &Path| inputs_fingerprint(r, r, &index::index(r, r, &Limits::default()).unwrap());
    let before = fp(&r);
    write(&r, "src/main.php", "<?php echo 1;");
    assert_eq!(fp(&r), before, "a source file doesn't re-run discovery");
    write(
        &r,
        "composer.json",
        "{ \"require\": { \"php\": \"^8.4\", \"ext-intl\": \"*\" } }",
    );
    assert_ne!(fp(&r), before, "a manifest does");
}

#[test]
fn changes_are_diffs_from_the_baseline() {
    let t = TempDir::new("run-changes");
    let r = app(&t);
    let ds = detectors::built_in().unwrap();
    let o = discover(&r, &r, &ds, None, &BTreeMap::new(), later()).unwrap();
    let base: BTreeMap<String, Value> = [
        ("runtime.php.constraint".to_owned(), json!("^8.2")),
        ("services.cache".to_owned(), json!("redis")),
    ]
    .into();
    let c = changes(&base, false, &o.profile, &o.index);
    let by: BTreeMap<&str, &Change> = c.iter().map(|c| (c.field.as_str(), c)).collect();
    assert_eq!(
        (
            by["runtime.php.constraint"].kind,
            by["runtime.php.constraint"].to.clone()
        ),
        ("changed", json!("^8.3"))
    );
    assert_eq!(by["services.cache"].kind, "removed");
    assert_eq!(by["runtime.node.constraint"].kind, "new");
    // Against confirmed values, a difference is drift.
    let confirmed = changes(&base, true, &o.profile, &o.index);
    assert!(confirmed.iter().all(|c| c.kind == "drift"));
    // The evidence follows what the source file holds.
    let ev = by["runtime.php.constraint"].evidence_hash.clone();
    write(
        &r,
        "composer.json",
        "{\n  \"require\": {\n    \"php\": \"^8.3\"\n  },\n  \"name\": \"x/y\"\n}\n",
    );
    let o2 = discover(&r, &r, &ds, None, &BTreeMap::new(), later()).unwrap();
    let c2 = changes(&base, false, &o2.profile, &o2.index);
    let ev2 = &c2
        .iter()
        .find(|c| c.field == "runtime.php.constraint")
        .unwrap()
        .evidence_hash;
    assert_ne!(&ev, ev2);
}

#[tokio::test]
async fn dismissed_changes_stay_away_until_the_evidence_changes() {
    let t = TempDir::new("run-dismiss");
    let r = app(&t);
    let db = database(&t, &r).await;
    let ds = detectors::built_in().unwrap();
    let o = discover(&r, &r, &ds, None, &BTreeMap::new(), later()).unwrap();
    let base: BTreeMap<String, Value> =
        [("runtime.php.constraint".to_owned(), json!("^8.2"))].into();
    let c = changes(&base, false, &o.profile, &o.index);
    let php = c
        .iter()
        .find(|c| c.field == "runtime.php.constraint")
        .unwrap()
        .clone();
    dismiss(
        &db,
        [3; 16],
        php.field.clone(),
        &php.to,
        php.evidence_hash.clone(),
        "t".into(),
    )
    .await
    .unwrap();
    let (kept, dismissed) = undismissed(&db, [3; 16], c.clone()).await.unwrap();
    assert_eq!(dismissed, 1);
    assert!(kept.iter().all(|k| k.field != "runtime.php.constraint"));
    // New evidence (the file changed): proposed again.
    let mut moved = php.clone();
    moved.evidence_hash = "f".repeat(64);
    let (kept, dismissed) = undismissed(&db, [3; 16], vec![moved]).await.unwrap();
    assert_eq!((kept.len(), dismissed), (1, 0));
}

#[tokio::test]
async fn staleness_compares_inputs_with_the_last_run() {
    let t = TempDir::new("run-stale");
    let r = app(&t);
    let db = database(&t, &r).await;
    assert_eq!(
        stale(&db, [3; 16], r.clone(), r.clone()).await.unwrap(),
        None,
        "no run yet"
    );
    let o = discover(
        &r,
        &r,
        &detectors::built_in().unwrap(),
        None,
        &BTreeMap::new(),
        later(),
    )
    .unwrap();
    let v = result(
        "run",
        &Repository::default(),
        "0.1.0",
        &BTreeMap::new(),
        None,
        &o,
    );
    store(
        &db,
        [3; 16],
        [1; 16],
        &v,
        json!({}),
        "2026-12-10T10:00:00.000Z".into(),
    )
    .await
    .unwrap();
    assert_eq!(
        stale(&db, [3; 16], r.clone(), r.clone()).await.unwrap(),
        Some(false)
    );
    write(
        &r,
        "package.json",
        "{ \"engines\": { \"node\": \">=22\" } }",
    );
    assert_eq!(
        stale(&db, [3; 16], r.clone(), r.clone()).await.unwrap(),
        Some(true)
    );
    assert!(!running(&db, [3; 16]).await.unwrap());
}

#[tokio::test]
async fn answers_are_saved_as_a_new_version_and_kept_by_re_runs() {
    let t = TempDir::new("run-answers");
    let r = app(&t);
    let db = database(&t, &r).await;
    let project = [3; 16];
    let o = discover(
        &r,
        &r,
        &detectors::built_in().unwrap(),
        None,
        &BTreeMap::new(),
        later(),
    )
    .unwrap();
    let run = result(
        "0190f6a0-0000-7000-8000-000000000001",
        &Repository::default(),
        "0.1.0",
        &BTreeMap::new(),
        None,
        &o,
    );
    store(
        &db,
        project,
        [1; 16],
        &run,
        json!([]),
        "2026-12-10T10:00:00.000Z".into(),
    )
    .await
    .unwrap();
    let asked: Vec<String> = run["requires_confirmation"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    assert!(!asked.is_empty(), "the test app asks something");
    let now = || "2026-12-10T10:01:00.000Z".to_owned();

    // Every question needs an answer.
    match save_answers(
        &db,
        project,
        [1; 16],
        serde_json::Map::new(),
        [7; 16],
        now(),
    )
    .await
    {
        Err(AnswerError::Missing(m)) => assert_eq!(m, asked),
        other => panic!("{other:?}"),
    }
    // Only fields the run has.
    let mut wrong = serde_json::Map::new();
    wrong.insert("no.such.field".into(), json!(1));
    assert!(matches!(
        save_answers(&db, project, [1; 16], wrong, [7; 16], now()).await,
        Err(AnswerError::UnknownField(f)) if f == "no.such.field"
    ));
    // Only runs of this project.
    assert!(matches!(
        save_answers(
            &db,
            [9; 16],
            [1; 16],
            serde_json::Map::new(),
            [7; 16],
            now()
        )
        .await,
        Err(AnswerError::NotFound)
    ));

    // Answer each question: the first candidate if there is one, else "not needed".
    let mut given = serde_json::Map::new();
    for k in &asked {
        let f = &run["fields"][k];
        let v = f["candidates"][0]["value"].clone();
        given.insert(k.clone(), if v.is_null() { f["value"].clone() } else { v });
    }
    let saved = save_answers(&db, project, [1; 16], given.clone(), [7; 16], now())
        .await
        .unwrap();
    assert_eq!(saved["answered"], asked.len());
    let latest_v = latest(&db, project, None).await.unwrap().unwrap();
    assert_eq!(latest_v["run_id"], saved["run_id"]);
    assert_eq!(latest_v["requires_confirmation"], json!([]));
    for k in &asked {
        assert_eq!(latest_v["fields"][k]["provenance"], "user", "{k}");
        assert_eq!(latest_v["fields"][k]["value"], given[k], "{k}");
    }
    // The run itself is unchanged (proposals are frozen).
    assert_eq!(
        latest(&db, project, Some([1; 16])).await.unwrap(),
        Some(run.clone())
    );

    // A re-run keeps the answers.
    // Blank runtime versions (no catalogue in this test) aren't answers a re-run keeps.
    let previous = answers(&db, project).await.unwrap();
    let kept: Vec<&String> = asked
        .iter()
        .filter(|k| !(is_runtime_selection(k) && given[k.as_str()].is_null()))
        .collect();
    assert_eq!(previous.keys().collect::<Vec<_>>(), kept);
    let again = discover(
        &r,
        &r,
        &detectors::built_in().unwrap(),
        None,
        &previous,
        later(),
    )
    .unwrap();
    let again = result(
        "again",
        &Repository::default(),
        "0.1.0",
        &BTreeMap::new(),
        None,
        &again,
    );
    for k in previous.keys() {
        assert_eq!(again["fields"][k]["provenance"], "user", "{k}");
        assert_eq!(again["fields"][k]["value"], previous[k], "{k}");
    }
}

#[tokio::test]
async fn a_version_is_confirmed_once_with_its_files_hash() {
    let t = TempDir::new("run-confirm");
    let r = app(&t);
    let db = database(&t, &r).await;
    let project = [3; 16];
    assert_eq!(state(&db, project).await.unwrap(), None);
    let o = discover(
        &r,
        &r,
        &detectors::built_in().unwrap(),
        None,
        &BTreeMap::new(),
        later(),
    )
    .unwrap();
    let mut run = result(
        "0190f6a0-0000-7000-8000-000000000001",
        &Repository::default(),
        "0.1.0",
        &BTreeMap::new(),
        None,
        &o,
    );
    run["requires_confirmation"] = json!([]);
    store(
        &db,
        project,
        [1; 16],
        &run,
        json!([]),
        "2026-12-14T10:00:00.000Z".into(),
    )
    .await
    .unwrap();
    assert_eq!(
        state(&db, project).await.unwrap(),
        Some(([1; 16], 0, false))
    );
    assert!(
        confirm(
            &db,
            project,
            [1; 16],
            "abc".into(),
            "2026-12-14T10:01:00.000Z".into()
        )
        .await
        .unwrap()
    );
    assert_eq!(state(&db, project).await.unwrap(), Some(([1; 16], 0, true)));
    // Once only: a second confirmation changes nothing.
    assert!(
        !confirm(
            &db,
            project,
            [1; 16],
            "def".into(),
            "2026-12-14T10:02:00.000Z".into()
        )
        .await
        .unwrap()
    );
    // Not another project's.
    assert!(
        !confirm(&db, [9; 16], [1; 16], "x".into(), "t".into())
            .await
            .unwrap()
    );
}

#[test]
fn only_runtime_version_choices_count_as_selections() {
    assert!(is_runtime_selection("runtime.php.selected"));
    assert!(is_runtime_selection("runtime.node.selected"));
    assert!(!is_runtime_selection("runtime.php.constraint"));
    assert!(!is_runtime_selection("runtime..selected"));
    assert!(!is_runtime_selection("runtime.a.b.selected"));
    assert!(!is_runtime_selection("services.database.selected"));
}

#[tokio::test]
async fn a_blank_runtime_version_answer_isnt_kept_by_re_runs() {
    let t = TempDir::new("run-blank-version");
    let r = app(&t);
    let db = database(&t, &r).await;
    let project = [3; 16];
    // What a result made without a catalogue, answered, looks like: no PHP version to choose,
    // recorded as the user's (blank) answer, next to an answer that does count.
    let run = json!({
        "run_id": "0190f6a0-0000-7000-8000-000000000002",
        "versions": { "catalogue": null },
        "requires_confirmation": [],
        "fields": {
            "runtime.php.selected": { "value": null, "provenance": "user" },
            "runtime.node.selected": { "value": "24", "provenance": "user" },
            "services.database": { "value": null, "provenance": "user" },
            "app.framework": { "value": "laravel", "provenance": "detected" },
        },
    });
    store(
        &db,
        project,
        [1; 16],
        &run,
        json!([]),
        "2026-12-25T21:37:50.000Z".into(),
    )
    .await
    .unwrap();
    let previous = answers(&db, project).await.unwrap();
    assert_eq!(
        previous.keys().map(String::as_str).collect::<Vec<_>>(),
        ["runtime.node.selected", "services.database"],
        "a blank PHP version is dropped; a chosen version and a deliberate \"none\" stay"
    );
}
