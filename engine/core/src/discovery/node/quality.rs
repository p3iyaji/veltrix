//! Tests and quality tools for Node.js apps (Discovery Spec §10.7; E16-06, owner decision
//! 2026-12-10), from the `nodejs.quality` detector's signals. The fields name the script or
//! tool; the pipeline (E16-06) turns them into commands for the package manager.
//!
//! - `tests.script`: `test`, when the `test` script isn't npm's placeholder (high).
//! - `tests.framework`: `vitest`, `jest` or `mocha` from the dependencies. Without a test
//!   script, the pipeline runs the framework itself (medium).
//! - `quality.lint`: `lint`, when there's a `lint` script.
//! - `quality.typecheck`: `typecheck` when there's such a script, else `tsc` when TypeScript is
//!   a dependency and `tsconfig.json` exists.
//! - Playwright and Cypress need browsers: a note, not a stage.

use serde_json::{Value, json};

use super::super::detectors::{Confidence, Fact};
use super::super::resolve::{Field, Profile, Provenance, Source};

fn signal<'a>(facts: &'a [Fact], key: &str) -> Vec<&'a Fact> {
    let k = format!("signal.node.{key}");
    facts.iter().filter(|f| f.fact == k).collect()
}

fn field(value: Value, confidence: Confidence, from: &[&Fact]) -> Field {
    Field {
        value: Some(value),
        provenance: Provenance::Manifest,
        confidence,
        sources: from
            .iter()
            .map(|f| Source {
                file: f.file.clone(),
                pointer: f.pointer.clone(),
                line: f.line,
                detector: f.detector.clone(),
            })
            .collect(),
        candidates: Vec::new(),
        requires_confirmation: false,
        reasons: Vec::new(),
    }
}

/// npm's `test` script before anyone writes one.
fn placeholder(script: &str) -> bool {
    script.contains("no test specified")
}

/// Adds the test and quality fields for a Node.js app.
pub fn propose(facts: &[Fact], p: &mut Profile) {
    let node = p
        .fields
        .get("app.language")
        .and_then(|f| f.value.as_ref())
        .and_then(Value::as_str)
        == Some("node");
    if !node {
        return;
    }
    let script = signal(facts, "test_script");
    let real = script
        .iter()
        .find(|f| f.value.as_str().is_some_and(|s| !placeholder(s)));
    let runners = signal(facts, "test_runner");
    if let Some(f) = real {
        p.fields.insert(
            "tests.script".into(),
            field(json!("test"), Confidence::High, &[f]),
        );
    }
    if let Some(r) = runners.first() {
        let confidence = if real.is_some() {
            Confidence::High
        } else {
            Confidence::Medium
        };
        p.fields.insert(
            "tests.framework".into(),
            field(r.value.clone(), confidence, &[r]),
        );
    }
    for e in signal(facts, "e2e") {
        if let Some(name) = e.value.as_str() {
            p.notes.push(format!(
                "{name} tests need browsers, so they aren't in the default pipeline: add a stage for them in advanced mode."
            ));
        }
    }
    if let Some(f) = signal(facts, "lint_script").first() {
        p.fields.insert(
            "quality.lint".into(),
            field(json!("lint"), Confidence::High, &[f]),
        );
    }
    if let Some(f) = signal(facts, "typecheck_script").first() {
        p.fields.insert(
            "quality.typecheck".into(),
            field(json!("typecheck"), Confidence::High, &[f]),
        );
    } else if let Some(f) = signal(facts, "typescript").first() {
        p.fields.insert(
            "quality.typecheck".into(),
            field(json!("tsc"), Confidence::High, &[f]),
        );
    }
}

#[cfg(test)]
mod tests;
