//! The golden corpus (Discovery Spec §19.1 and §19.3; E15-07, owner decisions 2026-12-10).
//!
//! Every `fixtures/<name>/expected.json` names the fields discovery must propose, the fields that
//! must ask for confirmation (`ambiguous`), the warning codes, and the proposed changes to the
//! app's own files (`code_changes`: id and file). Fields that depend on the
//! installed catalogue (`runtime.*.selected`) and the catalogue notes are left out.
//!
//! The targets are §19.3's: at least 95 % of fields right across the corpus, and every ambiguous
//! field asked. Stricter still, every field must be right unless `known_wrong` names it with a
//! reason, so a regression can't hide inside the 5 %.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::Value;

use super::detectors;
use super::run;

fn corpus() -> Vec<(String, PathBuf)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(&root)
        .unwrap()
        .filter_map(|e| {
            let p = e.ok()?.path();
            let name = p.file_name()?.to_string_lossy().into_owned();
            p.join("expected.json").is_file().then_some((name, p))
        })
        .collect();
    out.sort();
    out
}

fn discover(dir: &Path) -> Value {
    let deadline = Instant::now() + run::RUN_TIME;
    let o = run::discover(
        dir,
        dir,
        &detectors::built_in().unwrap(),
        None,
        &BTreeMap::new(),
        deadline,
    )
    .unwrap();
    run::result(
        "golden",
        &run::Repository::default(),
        "0.1.0",
        &BTreeMap::new(),
        None,
        &o,
    )
}

#[test]
fn the_golden_corpus_meets_the_accuracy_targets() {
    let corpus = corpus();
    let laravel = corpus
        .iter()
        .filter(|(n, _)| n.starts_with("laravel-"))
        .count();
    assert!(laravel >= 5, "the five Laravel fixtures of §19.1");

    let (mut total, mut right) = (0usize, 0usize);
    let mut problems = Vec::new();
    for (name, dir) in &corpus {
        let expected: Value =
            serde_json::from_slice(&std::fs::read(dir.join("expected.json")).unwrap()).unwrap();
        let result = discover(dir);
        let fields = &result["fields"];
        let known_wrong = expected["known_wrong"]
            .as_object()
            .cloned()
            .unwrap_or_default();

        for (key, want) in expected["fields"].as_object().unwrap() {
            total += 1;
            let got = &fields[key]["value"];
            if got == want {
                right += 1;
                if known_wrong.contains_key(key) {
                    problems.push(format!(
                        "{name}: {key} is right now; take it out of known_wrong"
                    ));
                }
            } else if !known_wrong.contains_key(key) {
                problems.push(format!("{name}: {key} is {got}, expected {want}"));
            }
        }
        // Nothing proposed beyond what's expected (other than the catalogue's choices).
        for key in fields.as_object().unwrap().keys() {
            if !key.ends_with(".selected") && expected["fields"].get(key).is_none() {
                problems.push(format!("{name}: {key} isn't in expected.json"));
            }
        }
        let asked: Vec<&str> = result["requires_confirmation"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        for key in expected["ambiguous"].as_array().unwrap() {
            let key = key.as_str().unwrap();
            if !asked.contains(&key) {
                problems.push(format!("{name}: {key} must ask for confirmation"));
            }
        }
        let mut warnings: Vec<&str> = result["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|w| w["code"].as_str())
            .filter(|c| *c != "DISCOVERY_NOTE")
            .collect();
        warnings.sort_unstable();
        warnings.dedup();
        let want: Vec<&str> = expected["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        if warnings != want {
            problems.push(format!("{name}: warnings {warnings:?}, expected {want:?}"));
        }
        // Proposed changes to the app's own files: which, and to which file.
        let changes: Vec<(&Value, &Value)> = result["code_changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| (&c["id"], &c["file"]))
            .collect();
        let want_changes: Vec<(&Value, &Value)> = expected["code_changes"]
            .as_array()
            .map(|a| a.iter().map(|c| (&c["id"], &c["file"])).collect())
            .unwrap_or_default();
        if changes != want_changes {
            problems.push(format!(
                "{name}: code changes {changes:?}, expected {want_changes:?}"
            ));
        }
    }
    let accuracy = right as f64 / total as f64;
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(
        accuracy >= 0.95,
        "{right} of {total} fields right ({:.1} %)",
        accuracy * 100.0
    );
}

#[test]
fn no_fixture_holds_a_real_env_file() {
    // Fixtures are committed: only example env files, never values that could be real.
    for (name, dir) in corpus() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let f = entry.unwrap().file_name().to_string_lossy().into_owned();
            assert!(!f.starts_with(".env") || f == ".env.example", "{name}/{f}");
        }
    }
}
