use super::*;
use crate::test_support::TempDir;

/// A project with releases: two on main (an hour apart) and one on a feature branch.
pub(crate) async fn seed(db: &Database, sbom: Option<&std::path::Path>) {
    let sbom = sbom.map(|p| p.to_string_lossy().into_owned());
    db.write(move |tx| {
        tx.execute("INSERT INTO workspaces (id, name, created_at) VALUES (?1, 'w', 't')", [[7u8; 16].as_slice()])?;
        tx.execute("INSERT INTO repositories (id, path, created_at) VALUES (?1, '/r', 't')", [[8u8; 16].as_slice()])?;
        tx.execute(
            "INSERT INTO projects (id, workspace_id, repository_id, name, slug, created_at) VALUES (?1, ?2, ?3, 'Shop', 'shop', 't')",
            rusqlite::params![[9u8; 16].as_slice(), [7u8; 16].as_slice(), [8u8; 16].as_slice()],
        )?;
        tx.execute(
            "INSERT INTO artifacts (id, digest, kind, size, local_path, created_at, last_used_at) VALUES (?1, 'sha256:sb', 'sbom', 10, ?2, 't', 't')",
            rusqlite::params![[6u8; 16].as_slice(), sbom],
        )?;
        tx.execute(
            "INSERT INTO config_snapshots (config_hash, schema_versions, parsed, created_at) VALUES ('cfg1', '{}', ?1, 't')",
            [serde_json::json!({
                ".veltrix/dependencies.json": {
                    "runtimes": { "php": { "selected": "8.4" }, "node": { "selected": "22" } },
                    "services": [{ "name": "mysql", "engine": "mysql", "version": "8.4" }, { "name": "cache", "engine": "redis", "version": "7.4" }],
                }
            })
            .to_string()],
        )?;
        for (n, (branch, at, sha, rid, sbom_id)) in [
            ("main", "2026-12-29T09:00:00.000Z", "a".repeat(40), "20261229-090000-aaaaaaaa", None),
            ("feature", "2026-12-29T09:30:00.000Z", "b".repeat(40), "20261229-093000-bbbbbbbb", None),
            ("main", "2026-12-29T10:00:00.000Z", "c".repeat(40), "20261229-100000-cccccccc", Some([6u8; 16])),
        ]
        .into_iter()
        .enumerate()
        {
            let run = [n as u8 + 20; 16];
            tx.execute(
                "INSERT INTO jobs (id, kind, state, input_hash, input, correlation_id, created_at) VALUES (?1, 'pipeline.run', 'succeeded', 'h', '{}', ?1, ?2)",
                rusqlite::params![run.as_slice(), at],
            )?;
            tx.execute(
                "INSERT INTO pipeline_runs (id, project_id, number, trigger_type, ref_name, commit_sha, config_hash, pipeline_name, state, created_at)
                 VALUES (?1, ?2, ?3, 'manual', ?4, ?5, 'cfg1', 'CI', 'succeeded', ?6)",
                rusqlite::params![run.as_slice(), [9u8; 16].as_slice(), n as i64 + 1, branch, sha, at],
            )?;
            tx.execute(
                "INSERT INTO releases (id, project_id, rid, run_id, commit_sha, config_hash, dependencies_hash, catalogue_version,
                   digest, digest_kind, platform, resolved_images, sbom_artifact_id, smoke_test, author, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'cfg1', 'dep1', '2026.12.1', ?6, 'image_id', 'linux/amd64', '[]', ?7, 'passed', 'Ada <ada@example.com>', ?8)",
                rusqlite::params![[n as u8 + 30; 16].as_slice(), [9u8; 16].as_slice(), rid, run.as_slice(), sha,
                    format!("sha256:{}", "d".repeat(64)), sbom_id.map(|s| s.to_vec()), at],
            )?;
        }
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn releases_are_listed_newest_first_with_their_previous_build() {
    let t = TempDir::new("releases-list");
    let db = Database::open(t.path()).unwrap();
    seed(&db, None).await;
    let p = [9u8; 16];
    let all = list(&db, p).await.unwrap();
    let rids: Vec<_> = all.iter().map(|r| r["rid"].as_str().unwrap()).collect();
    assert_eq!(
        rids,
        [
            "20261229-100000-cccccccc",
            "20261229-093000-bbbbbbbb",
            "20261229-090000-aaaaaaaa"
        ]
    );
    assert_eq!(all[0]["run_number"], 3);
    assert_eq!(all[0]["branch"], "main");
    assert_eq!(all[0]["sbom"], true);
    assert_eq!(all[1]["sbom"], false);
    // The previous build on the same branch, skipping the feature branch's.
    let latest = one(&db, p, "20261229-100000-cccccccc")
        .await
        .unwrap()
        .unwrap();
    let prev = previous(&db, p, &latest).await.unwrap().unwrap();
    assert_eq!(prev["rid"], "20261229-090000-aaaaaaaa");
    let first = one(&db, p, "20261229-090000-aaaaaaaa")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(previous(&db, p, &first).await.unwrap(), None);
    assert_eq!(one(&db, p, "20261229-000000-00000000").await.unwrap(), None);
    // The versions it was built with, from the configuration snapshot.
    let deps = dependencies(&db, "cfg1").await.unwrap();
    assert_eq!(
        deps,
        vec![
            json!({ "kind": "runtime", "name": "node", "version": "22" }),
            json!({ "kind": "runtime", "name": "php", "version": "8.4" }),
            json!({ "kind": "service", "name": "mysql", "version": "8.4" }),
            json!({ "kind": "service", "name": "cache (redis)", "version": "7.4" }),
        ]
    );
    assert!(dependencies(&db, "pruned").await.unwrap().is_empty());
}

#[test]
fn release_ids_are_checked() {
    for ok in ["20261229-100000-cccccccc", "20261229-100000-3f2a91c0"] {
        assert!(rid_ok(ok), "{ok}");
    }
    for bad in [
        "",
        "x",
        "2026122-100000-cc",
        "20261229-100000-",
        "20261229-100000-zz",
        "../20261229-100000-cc",
    ] {
        assert!(!rid_ok(bad), "{bad}");
    }
}
