use std::collections::BTreeMap;

use serde_json::json;

use super::*;
use crate::compat::Summary;
use crate::test_support::TempDir;

pub(crate) async fn db_with_project(dir: &std::path::Path) -> (Database, [u8; 16]) {
    std::fs::create_dir_all(dir).unwrap();
    let db = Database::open(dir).unwrap();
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
    (db, [3; 16])
}

fn check(id: &str, status: Status) -> Check {
    Check {
        id: id.into(),
        status,
        message: format!("{id} message"),
        evidence: json!({ "file": "composer.lock" }),
        explanation_id: "compat.test".into(),
        fix: None,
    }
}

fn report(level: u8, targets: &[(&str, &str)], checks: Vec<Check>) -> Report {
    Report {
        level,
        catalogue_version: "2026.12.1".into(),
        targets: targets
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect::<BTreeMap<_, _>>(),
        summary: summarise(&checks),
        checks,
    }
}

#[tokio::test]
async fn reports_round_trip_and_are_listed_newest_first() {
    let t = TempDir::new("compat-store");
    let (db, project) = db_with_project(t.path()).await;
    let mut with_fix = check("L1-002", Status::Failed);
    with_fix.fix = Some(json!({ "kind": "suggest", "text": "Update it." }));
    let one = report(
        1,
        &[("php", "8.4")],
        vec![
            check("L1-001", Status::Passed),
            with_fix,
            Check {
                evidence: Value::Null,
                ..check("L1-013", Status::NotRun)
            },
        ],
    );
    let a = put(
        &db,
        project,
        None,
        "h1",
        None,
        &one,
        "2026-12-17T10:00:00.000Z".into(),
    )
    .await
    .unwrap();
    let two = report(
        2,
        &[("php", "8.3"), ("mysql", "8.4")],
        vec![check("L2-install", Status::Passed)],
    );
    let b = put(
        &db,
        project,
        Some("abc"),
        "h2",
        None,
        &two,
        "2026-12-17T11:00:00.000Z".into(),
    )
    .await
    .unwrap();

    let got = get(&db, project, a).await.unwrap().unwrap();
    assert_eq!(got.report, one);
    assert_eq!(
        (got.commit.as_deref(), got.config_hash.as_str()),
        (None, "h1")
    );
    let json = got.json();
    assert_eq!(json["id"], uuid_string(&a));
    assert_eq!(
        json["summary"],
        json!({ "passed": 1, "failed": 1, "warning": 0, "not_run": 1, "unknown": 0 })
    );
    assert_eq!(json["checks"][1]["fix"]["text"], "Update it.");
    assert!(json.get("limits").is_none(), "Level 1 has none");
    assert_eq!(
        get(&db, project, b).await.unwrap().unwrap().json()["limits"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    // Another project can't read it.
    assert_eq!(get(&db, [9; 16], a).await.unwrap(), None);

    assert_eq!(latest(&db, project, 1).await.unwrap().unwrap().id, a);
    assert_eq!(latest(&db, project, 2).await.unwrap().unwrap().id, b);
    let all: Vec<[u8; 16]> = list(&db, project, None, 10)
        .await
        .unwrap()
        .iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(all, [b, a]);
    let ones = list(&db, project, Some(1), 10).await.unwrap();
    assert_eq!(ones.len(), 1);
    assert_eq!(
        ones[0].summary_json()["summary"],
        json!({ "passed": 1, "failed": 1, "warning": 0, "not_run": 1, "unknown": 0 }),
        "the stored counts, without reading the checks"
    );
    assert_eq!(list(&db, project, None, 1).await.unwrap().len(), 1);
}

#[tokio::test]
async fn level_2_reports_are_found_by_commit_targets_and_catalogue() {
    let t = TempDir::new("compat-store-l2");
    let (db, project) = db_with_project(t.path()).await;
    let r = report(
        2,
        &[("php", "8.3"), ("mysql", "8.4")],
        vec![check("L2-install", Status::Passed)],
    );
    let key = crate::compat::level2::targets_key(&r);
    assert_eq!(key, r#"{"mysql":"8.4","php":"8.3"}"#);
    assert_eq!(
        find_level2(&db, project, "abc", "2026.12.1", &key)
            .await
            .unwrap(),
        None
    );
    let id = put(
        &db,
        project,
        Some("abc"),
        "h",
        None,
        &r,
        "2026-12-17T10:00:00.000Z".into(),
    )
    .await
    .unwrap();
    assert_eq!(
        find_level2(&db, project, "abc", "2026.12.1", &key)
            .await
            .unwrap()
            .unwrap()
            .id,
        id
    );
    for (commit, cat, targets) in [
        ("def", "2026.12.1", key.as_str()),
        ("abc", "2027.01.1", key.as_str()),
        ("abc", "2026.12.1", r#"{"mysql":"8.4","php":"8.4"}"#),
    ] {
        assert_eq!(
            find_level2(&db, project, commit, cat, targets)
                .await
                .unwrap(),
            None
        );
    }
    // A Level 1 report with the same commit isn't a Level 2 one.
    let one = report(
        1,
        &[("php", "8.3"), ("mysql", "8.4")],
        vec![check("L1-001", Status::Passed)],
    );
    put(
        &db,
        project,
        Some("abc"),
        "h",
        None,
        &one,
        "2026-12-17T12:00:00.000Z".into(),
    )
    .await
    .unwrap();
    assert_eq!(
        find_level2(&db, project, "abc", "2026.12.1", &key)
            .await
            .unwrap()
            .unwrap()
            .id,
        id
    );
    let _ = Summary::default();
}
