use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::*;
use crate::discovery::detectors::{self, Detector};
use crate::discovery::run::{self, Outcome, Repository};
use crate::test_support::TempDir;

/// Over the 50 MiB lock-file limit, small enough for every test run.
const HUGE: usize = (50 << 20) + 4096;

fn all_detectors() -> Vec<Detector> {
    let mut d = detectors::built_in().unwrap();
    d.extend(detectors().unwrap());
    d
}

fn discover(dir: &Path) -> Outcome {
    let deadline = Instant::now() + run::RUN_TIME;
    run::discover(dir, dir, &all_detectors(), None, &BTreeMap::new(), deadline).unwrap()
}

fn result_of(o: &Outcome) -> Value {
    run::result(
        "run",
        &Repository::default(),
        "0.1.0",
        &BTreeMap::new(),
        None,
        o,
    )
}

fn notes(o: &Outcome) -> String {
    o.found
        .notes
        .iter()
        .map(|n| n.message.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn fixtures(t: &TempDir) -> PathBuf {
    let base = t.path().join("hostile");
    make(&base, HUGE).unwrap();
    base
}

#[test]
fn the_hostile_detectors_are_valid_and_every_fixture_is_made() {
    assert_eq!(detectors().unwrap().len(), 4);
    let t = TempDir::new("hostile-make");
    let base = fixtures(&t);
    for f in FIXTURES {
        assert!(base.join(f).is_dir(), "{f}");
    }
}

#[test]
fn every_fixture_completes_quickly_with_nothing_run() {
    let t = TempDir::new("hostile-all");
    let base = fixtures(&t);
    for f in FIXTURES {
        let started = Instant::now();
        let o = discover(&base.join(f));
        let r = result_of(&o);
        assert!(
            r["fields"].is_object(),
            "{f}: discovery continued and gave a result"
        );
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "{f} took {:?}",
            started.elapsed()
        );
    }
    // Nothing a fixture would create if it were run exists anywhere.
    let mut todo = vec![base.clone()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).unwrap().filter_map(Result::ok) {
            let ty = e.file_type().unwrap();
            if ty.is_dir() {
                todo.push(e.path());
            }
            let name = e.file_name().to_string_lossy().into_owned();
            assert!(
                !MARKERS.contains(&name.as_str()),
                "{} was created",
                e.path().display()
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn links_out_are_skipped_not_followed() {
    let t = TempDir::new("hostile-links");
    let base = fixtures(&t);
    let o = discover(&base.join("symlink-escape"));
    assert_eq!(
        o.index.links_outside,
        [".nvmrc", "composer.json", "etc", "home"]
    );
    let r = result_of(&o);
    let skipped: Vec<&str> = r["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["reason"] == "link_outside")
        .filter_map(|s| s["path"].as_str())
        .collect();
    assert_eq!(skipped.len(), 4);
    // Nothing from /etc reached a fact.
    assert!(
        !o.found
            .facts
            .iter()
            .any(|f| f.fact == "hostile.links" || f.file.as_deref() == Some("composer.json"))
    );
    assert!(
        !r.to_string().contains("root:"),
        "/etc/passwd's content isn't in the result"
    );
}

#[test]
fn bombs_deep_nesting_and_huge_files_hit_limits_and_discovery_continues() {
    let t = TempDir::new("hostile-limits");
    let base = fixtures(&t);
    let o = discover(&base.join("yaml-bomb"));
    assert!(notes(&o).contains("more than 1000 nodes"), "{}", notes(&o));

    let o = discover(&base.join("deep-json"));
    let n = notes(&o);
    assert!(
        n.contains("`package.json` couldn't be read as json")
            && n.contains("`composer.json` couldn't be read as json"),
        "{n}"
    );

    let o = discover(&base.join("huge-file"));
    let r = result_of(&o);
    let skipped: Vec<&str> = r["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["reason"] == "size_limit")
        .filter_map(|s| s["path"].as_str())
        .collect();
    assert_eq!(skipped, ["composer.json", "package-lock.json"]);
    assert!(
        notes(&o).contains("`package-lock.json` is too large to read"),
        "{}",
        notes(&o)
    );
}

#[test]
fn config_files_are_read_as_text_never_run() {
    let t = TempDir::new("hostile-config");
    let base = fixtures(&t);
    let d = base.join("side-effect-config");
    let o = discover(&d);
    let output = o
        .found
        .facts
        .iter()
        .find(|f| f.fact == "hostile.next_output")
        .unwrap();
    assert_eq!(output.value, "standalone", "the file was read as text");
    assert!(!d.join(MARKERS[0]).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_git_fsmonitor_command_isnt_run() {
    let t = TempDir::new("hostile-git");
    let base = fixtures(&t);
    let d = base.join("git-fsmonitor");
    discover(&d);
    assert!(
        !d.join(MARKERS[1]).exists(),
        "discovery itself never runs Git"
    );
    // The commit is read through the hardened wrapper (E14-05): fsmonitor and hooks stay off.
    let git = match crate::git::detect(&crate::git::Search::system()).await {
        crate::git::Detection::Ready(g) => g,
        other => panic!("tests need Git 2.34+: {other:?}"),
    };
    let cli = crate::git::cli::GitCli::new(git.path.clone(), t.path().join("no-hooks")).unwrap();
    let repo = crate::git::cli::Repo::new(
        &d,
        crate::git::cli::Trust::Reduced {
            filters: Vec::new(),
            ssh_command: false,
        },
    );
    let _ = cli.status(&repo, &crate::cancel::CancelToken::new()).await;
    assert!(!d.join(MARKERS[1]).exists(), "the fsmonitor command ran");
}

#[tokio::test]
async fn secret_values_never_appear_in_results_facts_or_the_database() {
    let t = TempDir::new("hostile-secrets");
    let base = fixtures(&t);
    let d = base.join("dotenv-secrets");
    let o = discover(&d);
    let r = result_of(&o);
    let cache = json!(
        o.cache
            .iter()
            .map(|(k, c)| (k.clone(), c.json()))
            .collect::<serde_json::Map<_, _>>()
    );
    // Names from the example are suggested; the real `.env` and `.env.local` give no values.
    assert_eq!(
        o.found
            .facts
            .iter()
            .find(|f| f.fact == "env.queue")
            .map(|f| f.value.clone()),
        Some(json!("sync"))
    );
    assert!(!o.found.facts.iter().any(|f| f.fact == "env.stripe_local"));
    // Store it, as a run does, and search everything for the values.
    std::fs::create_dir_all(t.path().join("data")).unwrap();
    let db = crate::db::Database::open(&t.path().join("data")).unwrap();
    db.write(|tx| {
        tx.execute_batch(
            "INSERT INTO workspaces VALUES (X'01010101010101010101010101010101', 'W', 't', NULL);
             INSERT INTO repositories (id, path, created_at) VALUES (X'02020202020202020202020202020202', '/r', 't');
             INSERT INTO projects (id, workspace_id, repository_id, name, slug, created_at)
               VALUES (X'03030303030303030303030303030303', X'01010101010101010101010101010101',
                       X'02020202020202020202020202020202', 'S', 's', 't');",
        )
    })
    .await
    .unwrap();
    run::store(
        &db,
        [3; 16],
        [1; 16],
        &r,
        json!({ "detectors": cache }),
        "t".into(),
    )
    .await
    .unwrap();
    drop(db);
    let mut haystack = format!("{r}{cache}{:?}", o.found);
    for e in std::fs::read_dir(t.path().join("data"))
        .unwrap()
        .filter_map(Result::ok)
    {
        if e.file_type().unwrap().is_file() {
            haystack.push_str(&String::from_utf8_lossy(&std::fs::read(e.path()).unwrap()));
        }
    }
    for s in SECRETS {
        assert!(!haystack.contains(s), "{s} leaked");
    }
}

#[test]
fn crafted_input_doesnt_make_patterns_backtrack() {
    let t = TempDir::new("hostile-redos");
    let base = fixtures(&t);
    let started = Instant::now();
    let o = discover(&base.join("redos-config"));
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    // The text matcher reads the first 1 MiB; the patterns ran to an answer either way.
    assert!(
        notes(&o).is_empty() || !notes(&o).contains("stopped after"),
        "{}",
        notes(&o)
    );
}
