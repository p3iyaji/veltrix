use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::*;
use crate::test_support::TempDir;

fn bundle() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/catalogue/v1/examples/bundle")
}

fn copy_dir(from: &Path, to: &Path) {
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let t = to.join(p.file_name().unwrap());
        if p.is_dir() {
            std::fs::create_dir_all(&t).unwrap();
            copy_dir(&p, &t);
        } else {
            std::fs::create_dir_all(to).unwrap();
            std::fs::copy(&p, &t).unwrap();
        }
    }
}

/// An older catalogue, `2026.12.0`: PHP 8.3's latest patch one behind, and `edit` applied to
/// its PHP file.
fn older(t: &TempDir, edit: impl Fn(&mut Value)) -> PathBuf {
    let dir = t.path().join("old-catalogue");
    copy_dir(&bundle(), &dir);
    let php = dir.join("runtimes/php.json");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&php).unwrap()).unwrap();
    for line in v["versions"].as_array_mut().unwrap() {
        if line["version"] == "8.3" {
            line["latest_patch"] = json!("8.3.27");
        }
    }
    edit(&mut v);
    std::fs::write(&php, v.to_string()).unwrap();
    let m = dir.join("manifest.json");
    let mut manifest: Value = serde_json::from_slice(&std::fs::read(&m).unwrap()).unwrap();
    manifest["version"] = json!("2026.12.0");
    std::fs::write(&m, manifest.to_string()).unwrap();
    dir
}

async fn db(t: &TempDir, old: &Path) -> Database {
    let (db, _) = crate::compat::store::tests::db_with_project(&t.path().join("data")).await;
    let (head, old) = (
        bundle().to_string_lossy().into_owned(),
        old.to_string_lossy().into_owned(),
    );
    db.write(move |tx| {
        tx.execute(
            "INSERT INTO catalogue_versions (version, sequence, published_at, expires_at, key_id,
               manifest_sha256, local_path, is_head, source, fetched_at)
             VALUES ('2026.12.1', 2, 't', 't', 'k', 'h', ?1, 1, 'baseline', 't'),
                    ('2026.12.0', 1, 't', 't', 'k', 'h', ?2, 0, 'baseline', 't')",
            [head, old],
        )
        .map(drop)
    })
    .await
    .unwrap();
    db
}

fn app(dir: &Path, php_constraint: &str) {
    std::fs::create_dir_all(dir.join(".veltrix")).unwrap();
    std::fs::write(
        dir.join(PATH),
        serde_json::to_string_pretty(&json!({
            "schema_version": 1,
            "catalogue_version": "2026.12.0",
            "runtimes": {
                "php": { "constraint": php_constraint, "constraint_source": "composer.json", "selected": "8.3" },
                "node": { "constraint": ">=20", "constraint_source": "package.json", "selected": "22", "update_policy": "manual" }
            },
            "php_extensions": ["pdo_mysql"],
            "services": [
                { "name": "mysql", "engine": "mysql", "version": "8.0", "role": "primary_database" },
                { "name": "redis", "engine": "redis", "version": "7.4", "role": "queue" },
                { "name": "local", "engine": "sqlite", "version": "3", "role": "database", "managed": false }
            ]
        }))
        .unwrap(),
    )
    .unwrap();
}

fn read(dir: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(dir.join(PATH)).unwrap()).unwrap()
}

fn proposal<'a>(v: &'a Value, kind: &str, key: &str) -> Option<&'a Value> {
    v["proposals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["kind"] == kind && p["key"] == key)
}

#[tokio::test]
async fn versions_choices_and_proposals_by_policy() {
    let t = TempDir::new("deps-get");
    let old = older(&t, |_| {});
    let db = db(&t, &old).await;
    let dir = t.path().join("app");
    app(&dir, "^8.2");

    let got = get(&db, &dir, false).await.unwrap();
    assert!(
        crate::validate::validate_ipc("DependenciesGetResult", &got).is_empty(),
        "{:?}",
        crate::validate::validate_ipc("DependenciesGetResult", &got)
    );
    assert_eq!(
        got["catalogue"],
        json!({ "named": "2026.12.0", "newest": "2026.12.1", "named_installed": true })
    );
    let php = &got["runtimes"][0];
    assert_eq!(
        (
            php["id"].as_str(),
            php["line"].as_str(),
            php["status"].as_str()
        ),
        (Some("php"), Some("8.3"), Some("security"))
    );
    assert_eq!(php["constraint_source"], "composer.json");
    assert_eq!(php["update_policy"], "patch");
    let versions: Vec<(&str, bool)> = php["choices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["version"].as_str().unwrap(),
                c["allowed"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(versions, [("8.3", true), ("8.4", true)]);
    let mysql = &got["services"][0];
    assert_eq!(
        (mysql["status"].as_str(), mysql["update_policy"].as_str()),
        (Some("eol"), Some("manual"))
    );
    let to84 = mysql["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["version"] == "8.4")
        .unwrap();
    assert!(to84["upgrade_in_place"].is_boolean());
    assert_eq!(got["services"][2]["engine"], "sqlite");
    assert!(
        got["services"][2].get("choices").is_none(),
        "SQLite has no versions to choose"
    );

    // patch: the newer catalogue for PHP 8.3's newer patch; mysql 8.0 is end of life, so it
    // gets a proposal even with the manual policy; no minor proposal for PHP.
    let cat = proposal(&got, "catalogue", "catalogue_version").unwrap();
    assert_eq!(
        (cat["from"].as_str(), cat["to"].as_str()),
        (Some("2026.12.0"), Some("2026.12.1"))
    );
    assert!(
        cat["reason"]
            .as_str()
            .unwrap()
            .contains("PHP 8.3.27 → 8.3.28"),
        "{cat}"
    );
    let eol = proposal(&got, "service", "mysql").unwrap();
    assert_eq!(
        (eol["from"].as_str(), eol["to"].as_str()),
        (Some("8.0"), Some("8.4"))
    );
    assert_eq!(eol["level2_recommended"], true);
    assert!(proposal(&got, "runtime", "php").is_none());
    assert!(proposal(&got, "runtime", "node").is_none());

    // Check for updates: every policy as minor.
    let checked = get(&db, &dir, true).await.unwrap();
    let minor = proposal(&checked, "runtime", "php").unwrap();
    assert_eq!(
        (minor["from"].as_str(), minor["to"].as_str()),
        (Some("8.3"), Some("8.4"))
    );
    let node = proposal(&checked, "runtime", "node").unwrap();
    assert_eq!(node["to"], "24");
    assert!(
        proposal(&checked, "service", "redis").is_none(),
        "nothing newer"
    );

    // A constraint that excludes 8.4: not allowed, never proposed.
    app(&dir, "<8.4");
    let narrow = get(&db, &dir, true).await.unwrap();
    let allowed: Vec<bool> = narrow["runtimes"][0]["choices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["allowed"].as_bool().unwrap())
        .collect();
    assert_eq!(allowed, [true, false]);
    assert!(proposal(&narrow, "runtime", "php").is_none());

    // Up to date: no catalogue proposal.
    let mut deps = read(&dir);
    deps["catalogue_version"] = json!("2026.12.1");
    std::fs::write(dir.join(PATH), deps.to_string()).unwrap();
    assert!(
        proposal(
            &get(&db, &dir, false).await.unwrap(),
            "catalogue",
            "catalogue_version"
        )
        .is_none()
    );

    // Not set up, or no catalogue.
    let e = get(&db, &t.path().join("nothing"), false)
        .await
        .unwrap_err();
    assert_eq!(e.data["code"], "COMPAT_NOT_CONFIGURED");
    let (empty, _) = crate::compat::store::tests::db_with_project(&t.path().join("data2")).await;
    let e = get(&empty, &dir, false).await.unwrap_err();
    assert_eq!(e.data["code"], "COMPAT_NO_CATALOGUE");
}

fn changes(v: Value) -> Changes {
    Changes::from_input(&v.as_object().cloned().unwrap_or_else(Map::new))
}

#[tokio::test]
async fn versions_are_written_valid_and_checked() {
    let t = TempDir::new("deps-set");
    // The older catalogue lacks PHP 8.4.
    let old = older(&t, |v| {
        v["versions"]
            .as_array_mut()
            .unwrap()
            .retain(|l| l["version"] != "8.4");
    });
    let db = db(&t, &old).await;
    let dir = t.path().join("app");
    app(&dir, "^8.2");
    let code = |e: RpcError| e.data["code"].as_str().unwrap_or_default().to_owned();

    // A service upgrade and a policy: written, the catalogue stays.
    let r = set(
        &db,
        &dir,
        &changes(json!({ "services": { "mysql": "8.4" }, "update_policy": { "php": "minor" } })),
    )
    .await
    .unwrap();
    assert!(crate::validate::validate_ipc("DependenciesSetResult", &r).is_empty());
    assert_eq!(
        (r["changed"].as_bool(), r["catalogue_moved"].as_bool()),
        (Some(true), Some(false))
    );
    let d = read(&dir);
    assert_eq!(d["services"][0]["version"], "8.4");
    assert_eq!(d["runtimes"]["php"]["update_policy"], "minor");
    assert_eq!(d["catalogue_version"], "2026.12.0");
    assert_eq!(
        d["runtimes"]["php"]["constraint_source"], "composer.json",
        "the rest is kept"
    );

    // PHP 8.4 isn't in the named catalogue: it moves to the newest.
    let r = set(&db, &dir, &changes(json!({ "runtimes": { "php": "8.4" } })))
        .await
        .unwrap();
    assert_eq!(
        (
            r["catalogue_moved"].as_bool(),
            r["catalogue_version"].as_str()
        ),
        (Some(true), Some("2026.12.1"))
    );
    assert_eq!(read(&dir)["runtimes"]["php"]["selected"], "8.4");

    // The same again: nothing changes.
    let r = set(&db, &dir, &changes(json!({ "runtimes": { "php": "8.4" } })))
        .await
        .unwrap();
    assert_eq!(r["changed"], false);

    // Refused.
    for bad in [
        json!({ "runtimes": { "php": "9.9" } }),
        json!({ "runtimes": { "python": "3.13" } }),
        json!({ "services": { "cache": "7.4" } }),
        json!({ "services": { "local": "3" } }),
        json!({ "update_policy": { "mysql": "minor" } }),
        json!({ "update_policy": { "php": "always" } }),
        json!({ "catalogue_version": "2027.01.1" }),
    ] {
        let e = set(&db, &dir, &changes(bad.clone())).await.unwrap_err();
        assert_eq!(code(e), "COMPAT_VERSION_INVALID", "{bad}");
    }
    app(&dir, "<8.4");
    let e = set(&db, &dir, &changes(json!({ "runtimes": { "php": "8.4" } })))
        .await
        .unwrap_err();
    assert_eq!(
        code(e),
        "COMPAT_VERSION_INVALID",
        "the constraint excludes it"
    );
    // An installed catalogue can be chosen.
    let r = set(
        &db,
        &dir,
        &changes(json!({ "catalogue_version": "2026.12.1" })),
    )
    .await
    .unwrap();
    assert_eq!(r["catalogue_version"], "2026.12.1");
}
