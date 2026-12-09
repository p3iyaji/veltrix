use std::collections::BTreeMap;

use serde_json::json;

use super::*;
use crate::config::rules::Context;
use crate::test_support::TempDir;

fn examples() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/veltrix/v1/examples")
}

/// Copies example `name` into `<dir>/.veltrix/`.
fn copy_example(name: &str, dir: &Path) {
    let from = examples().join(name);
    let mut todo = vec![(from, dir.join(".veltrix"))];
    while let Some((src, dst)) = todo.pop() {
        std::fs::create_dir_all(&dst).unwrap();
        for e in std::fs::read_dir(&src).unwrap() {
            let e = e.unwrap();
            if e.file_type().unwrap().is_dir() {
                todo.push((e.path(), dst.join(e.file_name())));
            } else {
                std::fs::copy(e.path(), dst.join(e.file_name())).unwrap();
            }
        }
    }
}

#[test]
fn the_hash_follows_the_spec_formula() {
    let mut files = BTreeMap::new();
    files.insert(".veltrix/project.json".to_owned(), b"{}".to_vec());
    files.insert(".veltrix/environments/b.json".to_owned(), b"1".to_vec());
    files.insert(
        ".veltrix/ui/pipeline.layout.json".to_owned(),
        b"ignored".to_vec(),
    );
    let line = |p: &str, b: &[u8]| format!("{p}\0{}\n", hex(b));
    // Sorted by path in byte order: `environments/` before `project.json`.
    let text = line(".veltrix/environments/b.json", b"1") + &line(".veltrix/project.json", b"{}");
    assert_eq!(config_hash(&files), hex(text.as_bytes()));
    assert_eq!(config_hash(&files).len(), 64);
    // ui/ doesn't count; formatting does.
    files.insert(
        ".veltrix/ui/pipeline.layout.json".to_owned(),
        b"changed".to_vec(),
    );
    assert_eq!(config_hash(&files), hex(text.as_bytes()));
    files.insert(".veltrix/project.json".to_owned(), b"{ }".to_vec());
    assert_ne!(config_hash(&files), hex(text.as_bytes()));
    // A known value, so other tools can check theirs.
    let mut one = BTreeMap::new();
    one.insert(".veltrix/project.json".to_owned(), b"{}\n".to_vec());
    assert_eq!(
        config_hash(&one),
        hex(format!(".veltrix/project.json\0{}\n", hex(b"{}\n")).as_bytes())
    );
}

#[test]
fn the_folder_is_read_as_it_is_on_disk() {
    let tmp = TempDir::new("drift-read");
    assert_eq!(read_folder(tmp.path()).unwrap(), None);
    copy_example("laravel", tmp.path());
    std::fs::create_dir_all(tmp.path().join(".veltrix/ui")).unwrap();
    std::fs::write(tmp.path().join(".veltrix/ui/pipeline.layout.json"), b"{}").unwrap();
    std::fs::write(tmp.path().join(".veltrix/NOTES.md"), b"notes").unwrap();
    let folder = read_folder(tmp.path()).unwrap().unwrap();
    let paths: Vec<&str> = folder.files.keys().map(String::as_str).collect();
    assert_eq!(
        paths,
        [
            ".veltrix/NOTES.md",
            ".veltrix/dependencies.json",
            ".veltrix/environments/production.json",
            ".veltrix/environments/staging.json",
            ".veltrix/pipeline.json",
            ".veltrix/project.json",
            ".veltrix/templates.lock",
        ]
    );
    assert!(!folder.more);
    // A huge file is read only up to the limit, so it is still refused.
    std::fs::write(
        tmp.path().join(".veltrix/pipeline.json"),
        vec![b' '; 3 << 20],
    )
    .unwrap();
    let folder = read_folder(tmp.path()).unwrap().unwrap();
    assert_eq!(folder.files[".veltrix/pipeline.json"].len(), (1 << 20) + 1);
}

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    let tmp = TempDir::new("drift-link");
    let outside = tmp.path().join("outside.json");
    std::fs::write(&outside, br#"{"schema_version":1}"#).unwrap();
    std::fs::create_dir_all(tmp.path().join("p/.veltrix")).unwrap();
    std::os::unix::fs::symlink(&outside, tmp.path().join("p/.veltrix/project.json")).unwrap();
    let folder = read_folder(&tmp.path().join("p")).unwrap().unwrap();
    assert_eq!(
        folder.files[".veltrix/project.json"],
        outside.to_string_lossy().as_bytes()
    );
    let status = check(&folder, &Context::default());
    assert!(
        status
            .findings
            .iter()
            .any(|f| f.rule == "S:json" && f.file == ".veltrix/project.json")
    );
}

#[test]
fn too_many_files_are_reported_not_read() {
    let tmp = TempDir::new("drift-many");
    std::fs::create_dir_all(tmp.path().join(".veltrix/extra")).unwrap();
    for i in 0..=MAX_FILES {
        std::fs::write(tmp.path().join(format!(".veltrix/extra/{i:04}.txt")), b"x").unwrap();
    }
    let folder = read_folder(tmp.path()).unwrap().unwrap();
    assert!(folder.more);
    assert_eq!(folder.files.len(), MAX_FILES);
    let status = check(&folder, &Context::default());
    assert_eq!(status.findings[0].explanation_id, "config.too_many_files");
    assert!(!status.valid());
}

#[test]
fn a_valid_folder_gets_a_snapshot_and_an_invalid_one_blocks_runs() {
    let tmp = TempDir::new("drift-check");
    copy_example("laravel", tmp.path());
    let folder = read_folder(tmp.path()).unwrap().unwrap();
    let ok = check(&folder, &Context::default());
    assert!(ok.valid(), "{:?}", ok.findings);
    assert_eq!(ok.hash, config_hash(&folder.files));
    let (parsed, versions) = ok.snapshot.clone().unwrap();
    assert_eq!(parsed.len(), 6);
    assert_eq!(parsed[".veltrix/pipeline.json"]["name"], "Laravel CI/CD");
    assert_eq!(versions[".veltrix/project.json"], 1);
    assert!(require_valid(&ok).is_ok());
    assert_eq!(ok.json()["state"], "valid");

    // Edited outside VELTRIX: a semantic error. Still parsed, so still a snapshot.
    let mut pipeline: Value =
        serde_json::from_slice(&folder.files[".veltrix/pipeline.json"]).unwrap();
    pipeline["stages"][5]["environment"] = json!("qa");
    std::fs::write(
        tmp.path().join(".veltrix/pipeline.json"),
        serde_json::to_vec(&pipeline).unwrap(),
    )
    .unwrap();
    let folder = read_folder(tmp.path()).unwrap().unwrap();
    let bad = check(&folder, &Context::default());
    assert!(!bad.valid());
    assert_ne!(bad.hash, ok.hash);
    assert!(bad.snapshot.is_some());
    let e = require_valid(&bad).unwrap_err();
    assert_eq!(e.data["code"], "VALIDATION_CONFIG_INVALID");
    assert_eq!(e.data["details"]["config_hash"], bad.hash.as_str());
    assert_eq!(e.data["details"]["findings"][0]["rule"], "P012");
    assert_eq!(
        e.message,
        "The configuration has 1 error; runs are blocked until it's fixed."
    );
    let j = bad.json();
    assert_eq!(
        (j["state"].as_str(), j["errors"].as_u64()),
        (Some("invalid"), Some(1))
    );

    // A structural error: no snapshot.
    std::fs::write(tmp.path().join(".veltrix/pipeline.json"), b"{").unwrap();
    let broken = check(
        &read_folder(tmp.path()).unwrap().unwrap(),
        &Context::default(),
    );
    assert!(broken.snapshot.is_none());
    assert!(!broken.valid());
}

#[tokio::test]
async fn results_are_recorded_for_the_project() {
    let tmp = TempDir::new("drift-db");
    std::fs::create_dir_all(tmp.path().join("data")).unwrap();
    let db = crate::db::Database::open(&tmp.path().join("data")).unwrap();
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
    copy_example("laravel", &tmp.path().join("app"));
    let folder = read_folder(&tmp.path().join("app")).unwrap().unwrap();
    let status = check(&folder, &Context::default());
    record(&db, project, &status, "2026-12-09T10:00:00.000Z".into())
        .await
        .unwrap();
    record(&db, project, &status, "2026-12-09T10:01:00.000Z".into())
        .await
        .unwrap();

    let cached = snapshot(&db, &status.hash).await.unwrap().unwrap();
    assert_eq!(cached, status.snapshot.clone().unwrap().0);
    assert_eq!(snapshot(&db, "0".repeat(64).as_str()).await.unwrap(), None);
    let (hash, valid, rows): (String, i64, i64) = db
        .read(move |c| {
            c.query_row(
                "SELECT p.last_config_hash, p.config_valid,
                        (SELECT count(*) FROM config_validations v WHERE v.project_id = p.id)
                 FROM projects p WHERE p.id = ?1",
                [project.as_slice()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
        })
        .await
        .unwrap();
    assert_eq!(
        (hash, valid, rows),
        (status.hash.clone(), 1, 1),
        "one row per working folder"
    );
}
