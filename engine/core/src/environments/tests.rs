use super::*;
use crate::test_support::TempDir;

#[test]
fn names_follow_the_identifier_rule() {
    for ok in ["staging", "production", "eu-2", "a"] {
        assert!(name_ok(ok), "{ok}");
    }
    let long = "a".repeat(64);
    for bad in ["", "Staging", "2nd", "-x", "a_b", "../x", long.as_str()] {
        assert!(!name_ok(bad), "{bad}");
    }
}

#[test]
fn defaults_follow_the_config_spec_table() {
    let p = defaults("production");
    assert_eq!(p["require_approval"], true);
    assert_eq!(p["approval_expires"], "24h");
    assert_eq!(p["tests_not_run"], "block");
    assert_eq!(p["vulnerabilities"]["block_at"], "critical");
    assert_eq!(p["destructive_migrations"], "require_approval_and_backup");
    assert_eq!(p["backup_before_migrations"], true);
    let s = defaults("staging");
    assert_eq!(s["require_approval"], false);
    assert_eq!(s["tests_not_run"], "warn");
    assert_eq!(s["unknown_risk_migrations"], "warn");
    let l = defaults("local");
    assert_eq!(l["approval_expires"], Value::Null);
    assert_eq!(l["missing_secrets"], "warn");
    assert_eq!(defaults("testing")["tests_failed"], "block");
    assert_eq!(defaults("development")["tests_failed"], "warn");
}

#[tokio::test]
async fn a_target_means_its_bound_server_else_the_one_with_its_label() {
    let t = TempDir::new("env-binding");
    let db = Database::open(t.path()).unwrap();
    db.write(|tx| {
        tx.execute(
            "INSERT INTO workspaces (id, name, created_at) VALUES (?1, 'w', 't')",
            [[7u8; 16].as_slice()],
        )?;
        tx.execute(
            "INSERT INTO repositories (id, path, created_at) VALUES (?1, '/r', 't')",
            [[8u8; 16].as_slice()],
        )?;
        tx.execute(
            "INSERT INTO projects (id, workspace_id, repository_id, name, slug, created_at) VALUES (?1, ?2, ?3, 'Shop', 'shop', 't')",
            rusqlite::params![[9u8; 16].as_slice(), [7u8; 16].as_slice(), [8u8; 16].as_slice()],
        )?;
        for (id, label) in [(1u8, "web-1"), (2u8, "web-2")] {
            tx.execute(
                "INSERT INTO servers (id, label, host, admin_user, created_at) VALUES (?1, ?2, ?3, 'root', 't')",
                rusqlite::params![[id; 16].as_slice(), label, format!("{label}.example.com")],
            )?;
        }
        Ok(())
    })
    .await
    .unwrap();
    let p = [9u8; 16];
    // By label.
    let b = binding(&db, p, "web-1").await.unwrap().unwrap();
    assert_eq!((b.label.as_str(), b.how), ("web-1", "label"));
    // No server with that label; local means this computer.
    assert_eq!(binding(&db, p, "production").await.unwrap(), None);
    assert_eq!(binding(&db, p, "local").await.unwrap(), None);
    // Bound explicitly: wins over the label; unbinding falls back.
    bind(&db, p, "web-1", Some([2; 16]), "t".into())
        .await
        .unwrap();
    let b = binding(&db, p, "web-1").await.unwrap().unwrap();
    assert_eq!(
        (b.label.as_str(), b.how, b.host.as_str()),
        ("web-2", "bound", "web-2.example.com")
    );
    bind(&db, p, "production", Some([1; 16]), "t".into())
        .await
        .unwrap();
    assert_eq!(
        binding(&db, p, "production").await.unwrap().unwrap().label,
        "web-1"
    );
    bind(&db, p, "web-1", None, "t".into()).await.unwrap();
    assert_eq!(
        binding(&db, p, "web-1").await.unwrap().unwrap().how,
        "label"
    );
    // A removed server means nothing.
    db.write(|tx| {
        tx.execute(
            "UPDATE servers SET removed_at = 't' WHERE id = ?1",
            [[1u8; 16].as_slice()],
        )
        .map(drop)
    })
    .await
    .unwrap();
    assert_eq!(binding(&db, p, "web-1").await.unwrap(), None);
    assert_eq!(binding(&db, p, "production").await.unwrap(), None);
}

#[test]
fn files_are_listed_by_kind_then_name() {
    let t = TempDir::new("env-read");
    let dir = t.path().join(".veltrix/environments");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, kind) in [
        ("staging", "staging"),
        ("prod", "production"),
        ("dev", "development"),
        ("eu", "production"),
    ] {
        std::fs::write(
            dir.join(format!("{name}.json")),
            format!(r#"{{"name":"{name}","kind":"{kind}"}}"#),
        )
        .unwrap();
    }
    std::fs::write(dir.join("broken.json"), "{").unwrap();
    std::fs::write(dir.join("Bad Name.json"), "{}").unwrap();
    std::fs::write(dir.join("notes.txt"), "x").unwrap();
    let all = read_all(t.path());
    let names: Vec<_> = all.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["eu", "prod", "staging", "dev", "broken"]);
    assert_eq!(all[4].1.as_ref().unwrap_err(), "isn't valid JSON");
}
