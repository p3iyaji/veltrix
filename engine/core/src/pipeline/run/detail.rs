//! One run in detail (`pipeline.run.get`; UX S-10; E22-02, owner decisions 2026-12-19): the run
//! (number, state and why, trigger, branch, commit, times, the release it produced), the
//! pipeline as it was (the stored snapshot for the run's configuration hash, else
//! `pipeline.json` at its commit), and every stage with its state: from the run's final result
//! once it has finished, else from its step jobs so far (`pending` for those not started).

use serde_json::{Value, json};

use super::{db_error, uuid_string};
use crate::db::Database;
use crate::ipc::jsonrpc::RpcError;

/// The run's row, joined with its job and release; `None` when `project` has no such run.
pub async fn run_row(
    db: &Database,
    project: [u8; 16],
    run: [u8; 16],
) -> Result<Option<Value>, RpcError> {
    db.read(move |c| {
        use rusqlite::OptionalExtension;
        c.query_row(
            "SELECT r.number, r.state, r.trigger_type, r.ref_name, r.commit_sha, r.config_hash,
                    r.pipeline_name, r.created_at, j.started_at, r.finished_at, j.result, j.error,
                    rel.id, rel.rid, rel.digest, rel.smoke_test, rel.platform,
                    (SELECT reason FROM state_transitions
                      WHERE entity_type = 'pipeline_run' AND entity_id = r.id
                      ORDER BY at DESC, rowid DESC LIMIT 1),
                    r.trigger_detail
               FROM pipeline_runs r
               JOIN jobs j ON j.id = r.id
               LEFT JOIN releases rel ON rel.id = r.release_id
              WHERE r.id = ?1 AND r.project_id = ?2",
            rusqlite::params![run.as_slice(), project.as_slice()],
            |r| {
                let parsed = |i: usize| -> rusqlite::Result<Value> {
                    Ok(r.get::<_, Option<String>>(i)?
                        .and_then(|t| serde_json::from_str(&t).ok())
                        .unwrap_or(Value::Null))
                };
                let release = match r.get::<_, Option<Vec<u8>>>(12)? {
                    Some(id) => json!({
                        "release_id": uuid_string(&<[u8; 16]>::try_from(id).unwrap_or([0; 16])),
                        "rid": r.get::<_, String>(13)?,
                        "digest": r.get::<_, String>(14)?,
                        "smoke_test": r.get::<_, String>(15)?,
                        "platform": r.get::<_, String>(16)?,
                    }),
                    None => Value::Null,
                };
                Ok(json!({
                    "run_id": uuid_string(&run),
                    "number": r.get::<_, i64>(0)?,
                    "state": r.get::<_, String>(1)?,
                    "reason": r.get::<_, Option<String>>(17)?,
                    "trigger": r.get::<_, String>(2)?,
                    "branch": r.get::<_, Option<String>>(3)?,
                    "commit": r.get::<_, String>(4)?,
                    "config_hash": r.get::<_, String>(5)?,
                    "pipeline_name": r.get::<_, String>(6)?,
                    "created_at": r.get::<_, String>(7)?,
                    "started_at": r.get::<_, Option<String>>(8)?,
                    "finished_at": r.get::<_, Option<String>>(9)?,
                    "release": release,
                    // A re-run's run and the stages it ran (E22-05).
                    "rerun_of": r
                        .get::<_, Option<String>>(18)?
                        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                        .filter(|d| d["rerun_of"].is_string())
                        .map(|d| json!({ "run_id": d["rerun_of"], "number": d["number"], "only": d["only"] }))
                        .unwrap_or(Value::Null),
                    "result": parsed(10)?,
                    "error": parsed(11)?,
                }))
            },
        )
        .optional()
    })
    .await
    .map_err(db_error)
}

/// The run's step jobs so far, by stage ID.
async fn steps(db: &Database, run: [u8; 16]) -> Result<Vec<Value>, RpcError> {
    db.read(move |c| {
        let mut stmt = c.prepare(
            "SELECT pj.stage_id, pj.id, pj.state, pj.exit_code, j.started_at, j.finished_at,
                    j.result, j.error
               FROM pipeline_jobs pj JOIN jobs j ON j.id = pj.id
              WHERE pj.run_id = ?1
              ORDER BY pj.attempt",
        )?;
        stmt.query_map([run.as_slice()], |r| {
            let id: Vec<u8> = r.get(1)?;
            let parsed = |i: usize| -> rusqlite::Result<Value> {
                Ok(r.get::<_, Option<String>>(i)?
                    .and_then(|t| serde_json::from_str(&t).ok())
                    .unwrap_or(Value::Null))
            };
            Ok(json!({
                "stage_id": r.get::<_, String>(0)?,
                "job_id": uuid_string(&<[u8; 16]>::try_from(id).unwrap_or([0; 16])),
                "state": r.get::<_, String>(2)?,
                "exit_code": r.get::<_, Option<i64>>(3)?,
                "started_at": r.get::<_, Option<String>>(4)?,
                "finished_at": r.get::<_, Option<String>>(5)?,
                "result": parsed(6)?,
                "error": parsed(7)?,
            }))
        })?
        .collect()
    })
    .await
    .map_err(db_error)
}

const ACTIVE: &[&str] = &[
    "queued",
    "preparing",
    "running",
    "waiting_approval",
    "cancelling",
];

/// Every stage of `pipeline` with its state in run `row` (see the module docs).
pub async fn stages(db: &Database, row: &Value, pipeline: &Value) -> Result<Vec<Value>, RpcError> {
    let run = crate::ipc::secret::parse_uuid(row["run_id"].as_str().unwrap_or(""))
        .ok_or_else(|| super::internal("a run needs its ID"))?;
    let jobs = steps(db, run).await?;
    // The run's verdict lists every stage once it has finished.
    let final_stages = row["result"]["stages"]
        .as_array()
        .or(row["error"]["data"]["details"]["stages"].as_array())
        .cloned()
        .unwrap_or_default();
    let active = ACTIVE.contains(&row["state"].as_str().unwrap_or(""));
    let out = pipeline["stages"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| {
            let id = s["id"].as_str().unwrap_or("");
            let step = jobs.iter().rev().find(|j| j["stage_id"] == id);
            let done = final_stages.iter().find(|f| f["id"] == id);
            let state = match (done, step) {
                (Some(d), _) => d["state"].as_str().unwrap_or("unknown").to_owned(),
                (None, Some(j)) => j["state"].as_str().unwrap_or("unknown").to_owned(),
                (None, None) if active => "pending".to_owned(),
                (None, None) => "not_run".to_owned(),
            };
            let reason = done
                .and_then(|d| d["reason"].as_str())
                .map(str::to_owned)
                .or_else(|| step.and_then(|j| j["error"]["message"].as_str().map(str::to_owned)));
            json!({
                "id": id,
                "name": s["name"].as_str().unwrap_or(id),
                "type": s["type"],
                "depends_on": s["depends_on"].as_array().cloned().unwrap_or_default(),
                "state": state,
                "reason": reason,
                "job_id": step.map(|j| j["job_id"].clone()),
                "started_at": step.map(|j| j["started_at"].clone()),
                "finished_at": step.map(|j| j["finished_at"].clone()),
                "exit_code": step.map(|j| j["exit_code"].clone()),
                "summary": step.and_then(|j| {
                    j["result"]["reports"]["summary"]
                        .as_str()
                        .or(j["error"]["data"]["details"]["reports"]["summary"].as_str())
                        .map(str::to_owned)
                }),
            })
        })
        .map(|mut v| {
            // Nulls rather than missing keys, for one shape.
            for k in ["job_id", "started_at", "finished_at", "exit_code"] {
                if v[k].is_null() {
                    v[k] = Value::Null;
                }
            }
            v
        })
        .collect();
    Ok(out)
}

/// The run's test reports (E20-05) by stage, in the order they were stored: `{stage_id, kind:
/// junit|coverage, summary}`, the summary as the step parsed it.
pub async fn reports(db: &Database, run: [u8; 16]) -> Result<Vec<Value>, RpcError> {
    db.read(move |c| {
        let mut stmt = c.prepare(
            "SELECT pj.stage_id, tr.format, tr.summary
               FROM test_reports tr JOIN pipeline_jobs pj ON pj.id = tr.pipeline_job_id
              WHERE pj.run_id = ?1
              ORDER BY tr.created_at, tr.rowid",
        )?;
        stmt.query_map([run.as_slice()], |r| {
            Ok(json!({
                "stage_id": r.get::<_, String>(0)?,
                "kind": r.get::<_, String>(1)?,
                "summary": serde_json::from_str::<Value>(&r.get::<_, String>(2)?).unwrap_or(Value::Null),
            }))
        })?
        .collect()
    })
    .await
    .map_err(db_error)
}

/// The finished run before `number` on the same branch in `project` (E22-04): `{run_id,
/// number, state}`, for comparing test results; `None` when there's none.
pub async fn previous(
    db: &Database,
    project: [u8; 16],
    number: i64,
    branch: Option<String>,
) -> Result<Option<Value>, RpcError> {
    db.read(move |c| {
        use rusqlite::OptionalExtension;
        c.query_row(
            "SELECT id, number, state FROM pipeline_runs
              WHERE project_id = ?1 AND number < ?2 AND ref_name IS ?3
                AND state IN ('succeeded', 'failed')
              ORDER BY number DESC LIMIT 1",
            rusqlite::params![project.as_slice(), number, branch],
            |r| {
                let id: Vec<u8> = r.get(0)?;
                Ok(json!({
                    "run_id": uuid_string(&<[u8; 16]>::try_from(id).unwrap_or([0; 16])),
                    "number": r.get::<_, i64>(1)?,
                    "state": r.get::<_, String>(2)?,
                }))
            },
        )
        .optional()
    })
    .await
    .map_err(db_error)
}
