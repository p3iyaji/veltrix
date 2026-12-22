//! Which stages a "re-run failed stages" runs (E22-05, owner decisions 2026-12-22). A run's
//! workspaces and artefacts go when it ends, so a stage that runs again needs again whatever
//! fed it:
//! - the stages that failed (failed, timed out, cancelled or interrupted), and every stage after
//!   them;
//! - for each of those, the stages it takes its input from: with `consumes`, the nearest
//!   ancestor producing `workspace` and the producer of each named artefact it uses; with no
//!   `consumes`, its dependencies (it inherits its nearest dependency's workspace);
//! - approval gates before any of them (an approval belongs to its run), which need no input
//!   themselves; a deployment's build (its `release_from`, or its nearest building ancestor).
//!
//! Stages left out passed in the run re-run, and count as passed in the new one.

use std::collections::{BTreeSet, VecDeque};

use serde_json::Value;

const FAILED: &[&str] = &["failed", "timed_out", "cancelled", "interrupted"];

fn deps(stage: &Value) -> Vec<String> {
    stage["depends_on"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| d.as_str().map(str::to_owned))
        .collect()
}

fn produces(stage: &Value, what: &str) -> bool {
    stage["artifacts"]["produces"]
        .as_array()
        .is_some_and(|a| a.iter().any(|p| p == what || p["name"] == what))
}

/// The stages to run again, in pipeline order; empty when nothing failed.
pub fn stages(pipeline: &Value, verdict: &[Value]) -> Vec<String> {
    let all: Vec<Value> = pipeline["stages"].as_array().cloned().unwrap_or_default();
    let by_id = |id: &str| all.iter().find(|s| s["id"] == id);
    let state = |id: &str| {
        verdict
            .iter()
            .find(|v| v["id"] == id)
            .and_then(|v| v["state"].as_str())
            .unwrap_or("")
            .to_owned()
    };
    let mut run: BTreeSet<String> = all
        .iter()
        .filter_map(|s| s["id"].as_str())
        .filter(|id| FAILED.contains(&state(id).as_str()))
        .map(str::to_owned)
        .collect();
    if run.is_empty() {
        return Vec::new();
    }
    // Everything after them.
    loop {
        let more: Vec<String> = all
            .iter()
            .filter(|s| {
                let id = s["id"].as_str().unwrap_or("");
                !run.contains(id) && deps(s).iter().any(|d| run.contains(d))
            })
            .filter_map(|s| s["id"].as_str().map(str::to_owned))
            .collect();
        if more.is_empty() {
            break;
        }
        run.extend(more);
    }
    // What feeds them, up to a fixed point.
    let ancestors = |from: &str| -> Vec<String> {
        let mut out = Vec::new();
        let mut queue: VecDeque<String> = by_id(from).map(deps).unwrap_or_default().into();
        let mut seen = BTreeSet::new();
        while let Some(d) = queue.pop_front() {
            if !seen.insert(d.clone()) {
                continue;
            }
            out.push(d.clone());
            if let Some(s) = by_id(&d) {
                queue.extend(deps(s));
            }
        }
        out
    };
    loop {
        let mut add: BTreeSet<String> = BTreeSet::new();
        for id in &run {
            let Some(stage) = by_id(id) else { continue };
            let kind = stage["type"].as_str().unwrap_or("");
            let up = ancestors(id);
            // Gates before it: an approval belongs to its run.
            add.extend(
                up.iter()
                    .filter(|a| by_id(a).is_some_and(|s| s["type"] == "manual_approval"))
                    .cloned(),
            );
            if kind == "manual_approval" {
                continue;
            }
            if kind == "deployment" {
                let build = stage["release_from"]
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| {
                        up.iter()
                            .find(|a| {
                                by_id(a).is_some_and(|s| {
                                    s["type"] == "image_build" || s["type"] == "static_build"
                                })
                            })
                            .cloned()
                    });
                add.extend(build);
                continue;
            }
            match stage["artifacts"]["consumes"].as_array() {
                // No consumes: it inherits its nearest dependency's workspace.
                None => add.extend(
                    deps(stage)
                        .into_iter()
                        .filter(|d| by_id(d).is_some_and(|s| s["type"] != "manual_approval")),
                ),
                Some(items) => {
                    for item in items.iter().filter_map(Value::as_str) {
                        if let Some(p) = up
                            .iter()
                            .find(|a| by_id(a).is_some_and(|s| produces(s, item)))
                        {
                            add.insert(p.clone());
                        }
                    }
                }
            }
        }
        let before = run.len();
        run.extend(add);
        if run.len() == before {
            break;
        }
    }
    all.iter()
        .filter_map(|s| s["id"].as_str())
        .filter(|id| run.contains(*id))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn verdict(states: &[(&str, &str)]) -> Vec<Value> {
        states
            .iter()
            .map(|(id, st)| json!({ "id": id, "state": st }))
            .collect()
    }

    #[test]
    fn failed_stages_after_them_and_what_feeds_them() {
        // No artefacts declared: each stage inherits its dependency's workspace.
        let p = json!({ "stages": [
            { "id": "install", "type": "dependency_install" },
            { "id": "lint", "type": "static_analysis", "depends_on": ["install"] },
            { "id": "tests", "type": "test", "depends_on": ["install"] },
            { "id": "build", "type": "image_build", "depends_on": ["lint", "tests"] },
            { "id": "approve", "type": "manual_approval", "depends_on": ["build"] },
            { "id": "deploy", "type": "deployment", "environment": "staging", "depends_on": ["approve"] }
        ] });
        let v = verdict(&[
            ("install", "succeeded"),
            ("lint", "succeeded"),
            ("tests", "failed"),
            ("build", "skipped"),
            ("approve", "skipped"),
            ("deploy", "skipped"),
        ]);
        // Nothing is declared, so build inherits a dependency's workspace: lint runs again
        // too, and install, which feeds them both.
        assert_eq!(
            stages(&p, &v),
            ["install", "lint", "tests", "build", "approve", "deploy"]
        );
        assert!(
            stages(
                &p,
                &verdict(&[("install", "succeeded"), ("tests", "succeeded")])
            )
            .is_empty()
        );
    }

    #[test]
    fn declared_artefacts_keep_the_rest_from_running() {
        let p = json!({ "stages": [
            { "id": "install", "type": "dependency_install", "artifacts": { "produces": ["workspace"] } },
            { "id": "lint", "type": "static_analysis", "depends_on": ["install"], "artifacts": { "consumes": ["workspace"] } },
            { "id": "assets", "type": "custom", "depends_on": ["install"], "artifacts": { "consumes": ["workspace"], "produces": [{ "name": "site", "path": "dist" }] } },
            { "id": "tests", "type": "test", "depends_on": ["install"], "artifacts": { "consumes": ["workspace"] } },
            { "id": "publish", "type": "custom", "depends_on": ["assets", "tests"], "artifacts": { "consumes": ["site"] } }
        ] });
        let v = verdict(&[
            ("install", "succeeded"),
            ("lint", "succeeded"),
            ("assets", "succeeded"),
            ("tests", "failed"),
            ("publish", "skipped"),
        ]);
        // tests needs install's workspace; publish needs assets' site artefact; lint stays.
        assert_eq!(stages(&p, &v), ["install", "assets", "tests", "publish"]);
        // A timed-out stage counts as failed; a gate before a rerun stage reruns too.
        let p2 = json!({ "stages": [
            { "id": "build", "type": "static_build", "artifacts": { "produces": [{ "name": "site", "path": "dist" }] } },
            { "id": "approve", "type": "manual_approval", "depends_on": ["build"] },
            { "id": "smoke", "type": "custom", "depends_on": ["approve"], "artifacts": { "consumes": ["site"] } }
        ] });
        let v2 = verdict(&[
            ("build", "succeeded"),
            ("approve", "succeeded"),
            ("smoke", "timed_out"),
        ]);
        assert_eq!(stages(&p2, &v2), ["build", "approve", "smoke"]);
    }
}
