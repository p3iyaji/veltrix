//! Git hook triggers (Engine Spec §13; E23-02, E23-05): what `trigger.fire` does when an
//! installed hook calls the engine.
//!
//! The repository named by the hook is matched to the active projects whose repository it is
//! (several, for a repository with more than one project root). For each, the pipeline at HEAD
//! decides: a run (trigger `git_hook`, detail `{event}`) starts only when a `git_hook` trigger
//! lists the event and, if it has `branches`, one matches the current branch. Nothing starts
//!
//! - on a detached HEAD (a rebase calls `post-commit` for every commit it replays),
//! - for a commit with the `Veltrix-Generated: true` trailer (loop protection, E23-05),
//! - when the configuration at HEAD isn't valid.
//!
//! Concurrency and the configuration-review hold apply as for any run. Every firing is logged.

use std::path::Path;

use serde_json::{Value, json};

use super::branch_matches;
use super::run::{Rerun, Shared, start_with};
use crate::cancel::CancelToken;
use crate::git::cli::{RepoPath, Rev};
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::uuid_string;

/// Whether `pipeline` has a `git_hook` trigger for `event` on `branch`.
pub fn matches(pipeline: &Value, event: &str, branch: &str) -> bool {
    pipeline["triggers"].as_array().is_some_and(|ts| {
        ts.iter().any(|t| {
            t["type"] == "git_hook"
                && t["events"]
                    .as_array()
                    .is_some_and(|es| es.iter().any(|e| e == event))
                && t["branches"].as_array().is_none_or(|bs| {
                    bs.iter()
                        .filter_map(Value::as_str)
                        .any(|p| branch_matches(p, branch))
                })
        })
    })
}

/// The active projects in the repository at `repo` (compared after resolving links): `(id,
/// repository path, root)`.
async fn projects_at(
    shared: &Shared,
    repo: &Path,
) -> Result<Vec<([u8; 16], String, String)>, RpcError> {
    let Ok(want) = std::fs::canonicalize(repo) else {
        return Ok(Vec::new());
    };
    Ok(active_projects(shared)
        .await?
        .into_iter()
        .filter(|(_, path, _)| std::fs::canonicalize(path).is_ok_and(|p| p == want))
        .collect())
}

/// Every active project: `(id, repository path, root)`, oldest first.
pub async fn active_projects(shared: &Shared) -> Result<Vec<([u8; 16], String, String)>, RpcError> {
    let rows: Vec<([u8; 16], String, String)> = shared
        .database
        .read(|c| {
            let mut st = c.prepare(
                "SELECT p.id, r.path, p.root FROM projects p
                   JOIN repositories r ON r.id = p.repository_id
                  WHERE p.status = 'active' ORDER BY p.created_at",
            )?;
            let rows = st
                .query_map([], |r| {
                    let id: Vec<u8> = r.get(0)?;
                    Ok((id, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
                })?
                .filter_map(Result::ok)
                .filter_map(|(id, path, root)| Some((<[u8; 16]>::try_from(id).ok()?, path, root)))
                .collect();
            Ok(rows)
        })
        .await
        .map_err(|e| RpcError::veltrix(e.code(), e.to_string(), json!({})))?;
    Ok(rows)
}

/// `trigger.fire {repo, event}`.
pub async fn fire(shared: &Shared, repo: &str, event: &str) -> Result<Value, RpcError> {
    let projects = projects_at(shared, Path::new(repo)).await?;
    if projects.is_empty() {
        tracing::info!(event, "git hook ignored: not a project's repository");
        return Ok(outcome("not_a_project", Vec::new()));
    }
    let cli = shared.git.cli()?;
    let token = CancelToken::new();
    let mut runs = Vec::new();
    let mut reason = "no_matching_trigger";
    for (project, path, root) in projects {
        let (r, _) = crate::git::trust::open(&cli, &shared.database, Path::new(&path)).await?;
        let branches = cli
            .branches(&r, &token)
            .await
            .map_err(|e| RpcError::veltrix(e.code(), e.to_string(), json!({})))?;
        let Some(branch) = branches
            .iter()
            .find(|b| b.current)
            .and_then(|b| b.name.strip_prefix("refs/heads/").map(str::to_owned))
        else {
            tracing::info!(event, "git hook ignored: HEAD isn't on a branch");
            reason = "detached_head";
            continue;
        };
        let commit = cli
            .resolve(&r, &Rev::Head, &token)
            .await
            .map_err(|e| RpcError::veltrix(e.code(), e.to_string(), json!({})))?;
        if cli.generated(&r, &commit, &token).await.unwrap_or(false) {
            tracing::info!(
                event,
                commit = commit.as_str(),
                "git hook ignored: a commit VELTRIX made"
            );
            reason = "generated_commit";
            continue;
        }
        let file = if root == "." {
            ".veltrix/pipeline.json".to_owned()
        } else {
            format!("{}/.veltrix/pipeline.json", root.trim_end_matches('/'))
        };
        let pipeline = match RepoPath::new(&file) {
            Ok(p) => cli
                .file_at(&r, &commit, &p, &token)
                .await
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok()),
            Err(_) => None,
        };
        if !pipeline
            .as_ref()
            .is_some_and(|p| matches(p, event, &branch))
        {
            tracing::info!(
                event,
                branch,
                "git hook ignored: no git_hook trigger for it"
            );
            continue;
        }
        let started = start_with(
            shared,
            project,
            Some(&branch),
            None,
            Rerun {
                plan_trigger: Some("git_hook".into()),
                detail: Some(json!({ "event": event })),
                ..Rerun::default()
            },
        )
        .await;
        match started {
            Ok(v) if v["skipped"] == true => {
                tracing::info!(event, branch, "git hook run skipped (concurrency: skip)");
                if reason != "started" {
                    reason = "skipped";
                }
            }
            Ok(v) => {
                tracing::info!(event, branch, number = %v["number"], "git hook started a run");
                reason = "started";
                runs.push(json!({
                    "project_id": uuid_string(&project),
                    "run_id": v["run_id"],
                    "number": v["number"],
                }));
            }
            Err(e) if e.data["code"] == "VALIDATION_CONFIG_INVALID" => {
                tracing::info!(
                    event,
                    branch,
                    "git hook ignored: the configuration isn't valid"
                );
                if reason != "started" {
                    reason = "invalid_config";
                }
            }
            Err(e) => return Err(e),
        }
    }
    Ok(outcome(reason, runs))
}

fn outcome(reason: &str, runs: Vec<Value>) -> Value {
    json!({ "started": !runs.is_empty(), "reason": reason, "runs": runs })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trigger_matches_its_events_and_branches() {
        let p = json!({"triggers": [
            {"type": "manual"},
            {"type": "git_hook", "events": ["post-commit"], "branches": ["main", "release/*"]},
            {"type": "git_hook", "events": ["pre-push"]}
        ]});
        assert!(matches(&p, "post-commit", "main"));
        assert!(matches(&p, "post-commit", "release/1.2"));
        assert!(!matches(&p, "post-commit", "feature/x"));
        assert!(!matches(&p, "post-merge", "main"));
        // No branches: any branch.
        assert!(matches(&p, "pre-push", "feature/x"));
        assert!(!matches(&json!({}), "post-commit", "main"));
        assert!(!matches(
            &json!({"triggers": [{"type": "git_poll", "branches": ["main"]}]}),
            "post-commit",
            "main"
        ));
    }
}
