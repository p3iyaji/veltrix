//! Approval gates (`manual_approval` stages; Config Spec §5.4; E20-06, owner decisions
//! 2026-12-18).
//!
//! - A gate is a `pipeline.gate` job under its run, like a step, but it holds no slot and runs
//!   no container. It records a pending approval (`approvals`, subject `pipeline_gate`, the
//!   gate job's ID) bound to the project, run, stage, commit and configuration hash, then
//!   waits in `waiting_approval` (reason `pipeline_gate`). While any gate waits, the run waits
//!   too; neither's clock runs while waiting (owner decision), so a gate can wait its full
//!   24 hours.
//! - [`approve`] (`pipeline.gate.approve {run_id, stage_id}`, high-risk: the core confirms in
//!   a native dialog the engine writes, [`dialog`]) and [`reject`] (`pipeline.gate.reject`, no
//!   dialog) decide it once, and are audited. Approved, the gate succeeds and the approval is
//!   used up (`consumed`). Rejected, or undecided after [`GATE_WAIT`] (`expired`), the gate
//!   fails (`PIPELINE_GATE_REJECTED`, `PIPELINE_GATE_EXPIRED`): stages after it are skipped
//!   and the run fails, while `on_failure` and `always` stages still run. `allow_failure`
//!   doesn't apply to gates. Cancelling the run closes its pending gates (`invalidated`).
//! - `self_approval: forbidden` can't be met while the person who starts runs is the only one
//!   who can approve (the MVP), so such gates are refused (`PIPELINE_GATE_SELF_APPROVAL`).
//! - [`list`] (`pipeline.gate.list`) gives a project's gates that are waiting.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use super::{Shared, db_error, internal, now, uuid_string};
use crate::approvals;
use crate::cancel::Cancelled;
use crate::ipc::jsonrpc::RpcError;
use crate::joblogs::Stream;
use crate::jobs::{JobContext, JobFuture, JobRunner, Resource, Submission};

pub const GATE_KIND: &str = "pipeline.gate";
/// How long a gate waits for a decision before it expires (owner decision, 2026-12-18).
pub const GATE_WAIT: Duration = Duration::from_secs(24 * 60 * 60);
/// The gate job's limit for its own work; waiting doesn't count.
const GATE_TIME: Duration = Duration::from_secs(10 * 60);
/// How often a waiting gate looks at its approval.
const LOOK: Duration = Duration::from_millis(1200);

/// Runs `pipeline.gate` jobs.
pub struct GateRunner(pub Arc<Shared>);

impl std::fmt::Debug for GateRunner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GateRunner")
    }
}

impl JobRunner for GateRunner {
    fn kind(&self) -> &'static str {
        GATE_KIND
    }

    /// No slot: waiting for a person holds nothing back.
    fn resources(&self, _: &Submission) -> Vec<Resource> {
        Vec::new()
    }

    fn timeout(&self) -> Duration {
        GATE_TIME
    }

    fn retriable(&self, _job: &Submission) -> bool {
        false
    }

    fn run(&self, ctx: JobContext) -> JobFuture {
        let shared = Arc::clone(&self.0);
        Box::pin(async move { gate(&shared, &ctx).await })
    }
}

/// Milliseconds since the epoch as RFC 3339 (UTC, milliseconds), as `now()` writes.
fn at_ms(ms: u64) -> String {
    crate::instance::rfc3339_utc_millis(ms)
}

async fn gate(shared: &Shared, ctx: &JobContext) -> Result<Value, RpcError> {
    let run_id = ctx
        .input
        .get("run_id")
        .and_then(Value::as_str)
        .and_then(crate::ipc::secret::parse_uuid)
        .ok_or_else(|| internal("a gate needs its run"))?;
    let stage_id = ctx
        .input
        .get("stage_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let run = shared
        .context(&run_id)
        .ok_or_else(|| internal("the gate's run isn't running"))?;
    let stage = run.pipeline["stages"]
        .as_array()
        .and_then(|a| a.iter().find(|s| s["id"] == stage_id.as_str()))
        .cloned()
        .ok_or_else(|| internal(format!("the run has no stage {stage_id}")))?;
    let scheduler = shared.scheduler()?;
    let (gate_id, corr) = (ctx.id, run_id);

    // The approval: one per gate job, kept if the job runs again.
    let (number, config_hash): (i64, String) = shared
        .database
        .read(move |c| {
            c.query_row(
                "SELECT number, config_hash FROM pipeline_runs WHERE id = ?1",
                [run_id.as_slice()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
        })
        .await
        .map_err(db_error)?;
    let bindings = json!({
        "project_id": uuid_string(&run.project),
        "run_id": uuid_string(&run_id),
        "run_number": number,
        "stage_id": stage_id,
        "commit": run.commit.as_str(),
        "config_hash": config_hash,
    });
    let requested = crate::idempotency::now_millis();
    let expires_at =
        at_ms(requested.saturating_add(u64::try_from(GATE_WAIT.as_millis()).unwrap_or(0)));
    let project = run.project;
    let audit_data = json!({
        "run_id": uuid_string(&run_id), "run_number": number, "stage_id": stage_id,
        "commit": run.commit.as_str(), "expires_at": expires_at,
    });
    // The approval: one per gate job, kept if the job runs again (E24-01).
    let approval = approvals::request(
        &shared.machines,
        &shared.database,
        approvals::NewApproval {
            subject_type: "pipeline_gate",
            subject_id: gate_id,
            bindings: bindings.clone(),
            expires_at: Some(expires_at),
            project: Some(project),
            action: "pipeline.gate.request",
            data: audit_data,
            correlation_id: corr,
        },
    )
    .await?;
    let _ = shared
        .database
        .write(move |tx| {
            tx.execute(
                "UPDATE pipeline_jobs SET state = 'waiting_approval' WHERE id = ?1",
                [gate_id.as_slice()],
            )
            .map(drop)
        })
        .await;
    let name = stage["name"].as_str().unwrap_or(stage_id.as_str());
    ctx.log(
        Stream::System,
        Some(&stage_id),
        &format!("{name}: waiting for approval (Approve or Reject; expires after 24 hours)"),
    );
    scheduler
        .wait_for_approval(gate_id, "pipeline_gate", corr)
        .await?;

    // Wait for a decision, the expiry or a cancel; then back to running to finish.
    let expired = || {
        ctx.log(
            Stream::System,
            Some(&stage_id),
            &format!("{name}: nobody decided within 24 hours, so it expired"),
        );
        RpcError::veltrix(
            "PIPELINE_GATE_EXPIRED",
            format!("{name} wasn't approved within 24 hours"),
            json!({ "approval_id": uuid_string(&approval), "stage_id": stage_id }),
        )
    };
    let outcome = loop {
        if let Some(reason) = ctx.token.reason() {
            approvals::invalidate(
                &shared.machines,
                &shared.database,
                approval,
                "the run was cancelled",
                corr,
            )
            .await?;
            break Err(Cancelled { reason }.into());
        }
        let d = approvals::get(&shared.database, approval)
            .await?
            .ok_or_else(|| internal("the gate's approval is gone"))?;
        match d.state.as_str() {
            // Used once, for exactly what it was given for (E24-01).
            "approved" | "consumed" => {
                if d.state == "approved" {
                    approvals::consume(
                        &shared.machines,
                        &shared.database,
                        approval,
                        &bindings,
                        corr,
                    )
                    .await?;
                }
                ctx.log(
                    Stream::System,
                    Some(&stage_id),
                    &format!("{name}: approved"),
                );
                break Ok(json!({
                    "approval_id": uuid_string(&approval),
                    "decision": "approved",
                    "decided_at": d.decided_at,
                }));
            }
            "rejected" => {
                ctx.log(
                    Stream::System,
                    Some(&stage_id),
                    &format!("{name}: rejected"),
                );
                break Err(RpcError::veltrix(
                    "PIPELINE_GATE_REJECTED",
                    format!("{name} was rejected"),
                    json!({
                        "approval_id": uuid_string(&approval),
                        "stage_id": stage_id,
                        "decided_at": d.decided_at,
                    }),
                ));
            }
            // Expired by the sweep, or overdue now.
            "expired" => break Err(expired()),
            "pending" if d.overdue(&now()) => {
                approvals::expire(&shared.machines, &shared.database, approval, corr).await?;
                break Err(expired());
            }
            "pending" => tokio::time::sleep(LOOK).await,
            other => {
                break Err(internal(format!("the gate's approval is {other}")));
            }
        }
    };
    scheduler.end_wait(gate_id, corr).await?;
    outcome
}

/// A gate waiting for a decision.
struct Waiting {
    approval: [u8; 16],
    gate_job: [u8; 16],
    run_id: [u8; 16],
    number: i64,
    stage_id: String,
    commit: String,
    ref_name: Option<String>,
    requested_at: String,
    expires_at: Option<String>,
    project_name: String,
}

const WAITING: &str = "SELECT a.id, pj.id, r.id, r.number, pj.stage_id, r.commit_sha, r.ref_name,
        a.requested_at, a.expires_at, p.name
   FROM approvals a
   JOIN pipeline_jobs pj ON pj.id = a.subject_id
   JOIN pipeline_runs r ON r.id = pj.run_id
   JOIN jobs j ON j.id = pj.id
   JOIN projects p ON p.id = r.project_id
  WHERE a.subject_type = 'pipeline_gate' AND a.state = 'pending'
    AND j.state = 'waiting_approval'";

fn waiting_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Waiting> {
    let id = |v: Vec<u8>| <[u8; 16]>::try_from(v).unwrap_or([0; 16]);
    Ok(Waiting {
        approval: id(r.get(0)?),
        gate_job: id(r.get(1)?),
        run_id: id(r.get(2)?),
        number: r.get(3)?,
        stage_id: r.get(4)?,
        commit: r.get(5)?,
        ref_name: r.get(6)?,
        requested_at: r.get(7)?,
        expires_at: r.get(8)?,
        project_name: r.get(9)?,
    })
}

/// The stage of a run that is still running, as its configuration has it.
fn stage_of(shared: &Shared, run: &[u8; 16], stage_id: &str) -> Value {
    shared
        .context(run)
        .and_then(|c| {
            c.pipeline["stages"]
                .as_array()
                .and_then(|a| a.iter().find(|s| s["id"] == stage_id))
                .cloned()
        })
        .unwrap_or(Value::Null)
}

/// `pipeline.gate.list`: `project`'s gates waiting for a decision, oldest first.
pub async fn list(shared: &Shared, project: [u8; 16]) -> Result<Value, RpcError> {
    let rows: Vec<Waiting> = shared
        .database
        .read(move |c| {
            let mut q = c.prepare(&format!(
                "{WAITING} AND r.project_id = ?1 ORDER BY a.requested_at"
            ))?;
            q.query_map([project.as_slice()], waiting_row)?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .await
        .map_err(db_error)?;
    let gates: Vec<Value> = rows
        .iter()
        .map(|w| {
            let stage = stage_of(shared, &w.run_id, &w.stage_id);
            json!({
                "approval_id": uuid_string(&w.approval),
                "gate_job_id": uuid_string(&w.gate_job),
                "run_id": uuid_string(&w.run_id),
                "run_number": w.number,
                "stage_id": w.stage_id,
                "stage_name": stage["name"].as_str().unwrap_or(&w.stage_id),
                "instructions": stage["approval"]["instructions"],
                "self_approval": stage["approval"]["self_approval"].as_str().unwrap_or("allowed_when_solo"),
                "commit": w.commit,
                "ref": w.ref_name,
                "requested_at": w.requested_at,
                "expires_at": w.expires_at,
            })
        })
        .collect();
    Ok(json!({ "gates": gates }))
}

/// A run held for a configuration review: project, its name, configuration hash, run, number,
/// created, commit and ref.
type HeldRun = (
    Vec<u8>,
    String,
    String,
    Vec<u8>,
    i64,
    String,
    String,
    Option<String>,
);

/// `approval.list` (UX S-22; E24-02, owner decisions 2026-12-23): everything waiting for a
/// decision, across projects, oldest first. Each item is a waiting gate (`pipeline_gate`) or a
/// project's configuration review that runs are held for (`config_review`, one per project and
/// configuration hash, with the runs it holds).
pub async fn queue(shared: &Shared) -> Result<Value, RpcError> {
    let gates: Vec<(Waiting, Vec<u8>)> = shared
        .database
        .read(|c| {
            let mut q = c.prepare(&format!(
                "{} ORDER BY a.requested_at",
                WAITING.replacen("SELECT a.id,", "SELECT r.project_id, a.id,", 1)
            ))?;
            q.query_map([], |r| {
                let project: Vec<u8> = r.get(0)?;
                // The rest is a `Waiting` row, one column along.
                let id = |v: Vec<u8>| <[u8; 16]>::try_from(v).unwrap_or([0; 16]);
                Ok((
                    Waiting {
                        approval: id(r.get(1)?),
                        gate_job: id(r.get(2)?),
                        run_id: id(r.get(3)?),
                        number: r.get(4)?,
                        stage_id: r.get(5)?,
                        commit: r.get(6)?,
                        ref_name: r.get(7)?,
                        requested_at: r.get(8)?,
                        expires_at: r.get(9)?,
                        project_name: r.get(10)?,
                    },
                    project,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
        })
        .await
        .map_err(db_error)?;
    let mut items: Vec<Value> = gates
        .into_iter()
        .map(|(w, project)| {
            let stage = stage_of(shared, &w.run_id, &w.stage_id);
            json!({
                "kind": "pipeline_gate",
                "project_id": <[u8; 16]>::try_from(project).map(|p| uuid_string(&p)).unwrap_or_default(),
                "project_name": w.project_name,
                "requested_at": w.requested_at,
                "expires_at": w.expires_at,
                "approval_id": uuid_string(&w.approval),
                "run_id": uuid_string(&w.run_id),
                "run_number": w.number,
                "stage_id": w.stage_id,
                "stage_name": stage["name"].as_str().unwrap_or(&w.stage_id),
                "instructions": stage["approval"]["instructions"],
                "self_approval": stage["approval"]["self_approval"].as_str().unwrap_or("allowed_when_solo"),
                "commit": w.commit,
                "ref": w.ref_name,
                "config_hash": null,
                "runs": [],
            })
        })
        .collect();
    // Runs held for a configuration review (E13-06): one item per project and configuration.
    let held: Vec<HeldRun> = shared
        .database
        .read(|c| {
            let mut q = c.prepare(
                "SELECT r.project_id, p.name, r.config_hash, r.id, r.number, r.created_at, r.commit_sha, r.ref_name
                   FROM pipeline_runs r
                   JOIN projects p ON p.id = r.project_id
                  WHERE r.state = 'waiting_approval'
                    AND (SELECT reason FROM state_transitions
                          WHERE entity_type = 'pipeline_run' AND entity_id = r.id
                          ORDER BY at DESC, rowid DESC LIMIT 1) = 'config_review'
                  ORDER BY r.created_at",
            )?;
            q.query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
        })
        .await
        .map_err(db_error)?;
    let mut reviews: Vec<Value> = Vec::new();
    for (project, name, hash, run, number, created, commit, reference) in held {
        let project = <[u8; 16]>::try_from(project)
            .map(|p| uuid_string(&p))
            .unwrap_or_default();
        let run = <[u8; 16]>::try_from(run)
            .map(|r| uuid_string(&r))
            .unwrap_or_default();
        let entry = json!({ "run_id": run, "number": number });
        if let Some(item) = reviews
            .iter_mut()
            .find(|i| i["project_id"] == project.as_str() && i["config_hash"] == hash.as_str())
        {
            if let Some(runs) = item["runs"].as_array_mut() {
                runs.push(entry);
            }
            continue;
        }
        reviews.push(json!({
            "kind": "config_review",
            "project_id": project,
            "project_name": name,
            "requested_at": created,
            "expires_at": null,
            "approval_id": null,
            "run_id": null,
            "run_number": null,
            "stage_id": null,
            "stage_name": null,
            "instructions": null,
            "self_approval": null,
            "commit": commit,
            "ref": reference,
            "config_hash": hash,
            "runs": [entry],
        }));
    }
    items.extend(reviews);
    items.sort_by(|a, b| a["requested_at"].as_str().cmp(&b["requested_at"].as_str()));
    Ok(json!({ "count": items.len(), "items": items }))
}

/// The waiting gate of `stage_id` in `run_id` (in `project`), or `PIPELINE_GATE_NOT_WAITING`.
async fn find(
    shared: &Shared,
    project: [u8; 16],
    run_id: [u8; 16],
    stage_id: &str,
) -> Result<(Waiting, Value), RpcError> {
    let sid = stage_id.to_owned();
    let row: Option<Waiting> = shared
        .database
        .read(move |c| {
            let mut q = c.prepare(&format!(
                "{WAITING} AND r.project_id = ?1 AND r.id = ?2 AND pj.stage_id = ?3"
            ))?;
            let mut rows = q.query_map(
                rusqlite::params![project.as_slice(), run_id.as_slice(), sid],
                waiting_row,
            )?;
            rows.next().transpose()
        })
        .await
        .map_err(db_error)?;
    let Some(w) = row else {
        return Err(RpcError::veltrix(
            "PIPELINE_GATE_NOT_WAITING",
            format!("{stage_id} isn't waiting for a decision in that run"),
            json!({ "run_id": uuid_string(&run_id), "stage_id": stage_id }),
        ));
    };
    if w.expires_at.as_deref().is_some_and(|e| e <= now().as_str()) {
        return Err(RpcError::veltrix(
            "PIPELINE_GATE_NOT_WAITING",
            format!("{stage_id} has expired"),
            json!({ "run_id": uuid_string(&run_id), "stage_id": stage_id, "reason": "expired" }),
        ));
    }
    let stage = stage_of(shared, &run_id, stage_id);
    Ok((w, stage))
}

fn printable(s: &str, max: usize) -> String {
    let mut t: String = s
        .chars()
        .take(max)
        .map(|c| if c.is_control() { '\u{fffd}' } else { c })
        .collect();
    if s.chars().count() > max {
        t.push('…');
    }
    t
}

/// The native dialog's text for approving a gate: what is approved, where, and the stage's
/// instructions. Control characters are replaced and every part is capped.
fn dialog(w: &Waiting, stage: &Value) -> String {
    let name = stage["name"].as_str().unwrap_or(&w.stage_id);
    let mut text = format!(
        "Approve “{}” in run #{} of {}?\n\nCommit {}",
        printable(name, 100),
        w.number,
        printable(&w.project_name, 100),
        &w.commit[..w.commit.len().min(12)],
    );
    if let Some(r) = &w.ref_name {
        text.push_str(&format!(" on {}", printable(r, 100)));
    }
    text.push_str(". The stages after it will run.");
    if let Some(i) = stage["approval"]["instructions"].as_str() {
        text.push_str(&format!("\n\n{}", printable(i, 500)));
    }
    text
}

fn ids(input: &serde_json::Map<String, Value>) -> Result<([u8; 16], String), RpcError> {
    let run = input
        .get("run_id")
        .and_then(Value::as_str)
        .and_then(crate::ipc::secret::parse_uuid)
        .ok_or_else(|| {
            RpcError::invalid_params(
                "run_id must be a UUID",
                &[("/input/run_id".into(), "must be a lowercase UUID".into())],
            )
        })?;
    let stage = input
        .get("stage_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    Ok((run, stage))
}

/// What approving asks the user to confirm: the dialog's text, bound to the approval and its
/// bindings.
pub async fn approve_requirement(
    shared: &Shared,
    project: [u8; 16],
    input: &serde_json::Map<String, Value>,
) -> Result<crate::confirm::Requirement, RpcError> {
    let (run, stage_id) = ids(input)?;
    let (w, stage) = find(shared, project, run, &stage_id).await?;
    self_approval(&stage, &stage_id)?;
    let hash: String = {
        let a = w.approval;
        shared
            .database
            .read(move |c| {
                c.query_row(
                    "SELECT binding_hash FROM approvals WHERE id = ?1",
                    [a.as_slice()],
                    |r| r.get(0),
                )
            })
            .await
            .map_err(db_error)?
    };
    Ok(crate::confirm::Requirement::new(dialog(&w, &stage))
        .bind("approval_id", json!(uuid_string(&w.approval)))
        .bind("binding_hash", json!(hash)))
}

fn self_approval(stage: &Value, stage_id: &str) -> Result<(), RpcError> {
    if stage["approval"]["self_approval"] == "forbidden" {
        return Err(RpcError::veltrix(
            "PIPELINE_GATE_SELF_APPROVAL",
            format!(
                "{stage_id} can't be approved by the person who started the run, and nobody else can approve yet"
            ),
            json!({ "stage_id": stage_id }),
        ));
    }
    Ok(())
}

/// Records a decision on the waiting gate, with an audit event.
async fn decide(
    shared: &Shared,
    project: [u8; 16],
    input: &serde_json::Map<String, Value>,
    approved: bool,
    device_auth: Option<bool>,
    correlation_id: Option<[u8; 16]>,
) -> Result<Value, RpcError> {
    let (run, stage_id) = ids(input)?;
    let (w, stage) = find(shared, project, run, &stage_id).await?;
    if approved {
        self_approval(&stage, &stage_id)?;
    }
    let approval = w.approval;
    let action = if approved {
        "pipeline.gate.approve"
    } else {
        "pipeline.gate.reject"
    };
    let data = json!({
        "run_id": uuid_string(&w.run_id), "run_number": w.number, "stage_id": stage_id,
        "commit": w.commit,
    });
    // Decided once, through the approval lifecycle (E24-01).
    let decided = approvals::decide(
        &shared.machines,
        &shared.database,
        approval,
        approvals::Decision {
            approve: approved,
            native_dialog: approved,
            device_auth,
            action,
            data,
            project: Some(project),
            correlation_id: correlation_id.unwrap_or(approval),
        },
    )
    .await;
    let a = match decided {
        Ok(a) => a,
        Err(approvals::ApprovalError::AlreadyDecided(_)) => {
            return Err(RpcError::veltrix(
                "PIPELINE_GATE_NOT_WAITING",
                format!("{stage_id} was decided in the meantime"),
                json!({ "run_id": uuid_string(&run), "stage_id": stage_id }),
            ));
        }
        Err(approvals::ApprovalError::Expired) => {
            return Err(RpcError::veltrix(
                "PIPELINE_GATE_EXPIRED",
                format!("{stage_id} wasn't approved within 24 hours"),
                json!({ "approval_id": uuid_string(&approval), "stage_id": stage_id }),
            ));
        }
        Err(e) => return Err(e.into()),
    };
    Ok(json!({
        "approval_id": uuid_string(&approval),
        "decision": a.state,
        "decided_at": a.decided_at,
    }))
}

/// `pipeline.gate.approve {run_id, stage_id}` (high-risk; the core has confirmed it).
pub async fn approve(
    shared: &Shared,
    project: [u8; 16],
    input: &serde_json::Map<String, Value>,
    device_auth: Option<bool>,
    correlation_id: Option<[u8; 16]>,
) -> Result<Value, RpcError> {
    decide(shared, project, input, true, device_auth, correlation_id).await
}

/// `pipeline.gate.reject {run_id, stage_id}` (no dialog).
pub async fn reject(
    shared: &Shared,
    project: [u8; 16],
    input: &serde_json::Map<String, Value>,
    correlation_id: Option<[u8; 16]>,
) -> Result<Value, RpcError> {
    decide(shared, project, input, false, None, correlation_id).await
}
