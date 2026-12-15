//! The security-sensitive configuration gate (Engine Spec §6.5, SR-02, T-CFG-2; E13-06).
//!
//! A pulled commit or a compromised page could change `.veltrix/` so that the next automatic
//! run sends a secret somewhere new. So the engine keeps, per project, the **last approved
//! configuration hash** (`config_approvals`; its parsed form is the snapshot for that hash,
//! E13-05), and compares each configuration with it:
//!
//! - [`changes`] lists the **sensitive changes** between two parsed configurations: a stage
//!   gains a secret or its exposure widens (`as: file`, `build_secrets`); a stage with secrets
//!   gets `egress`, a new image outside the catalogue, or new commands while it has egress; an
//!   environment's `target`, `promote_from` or `domains` change, or a production policy is
//!   relaxed; new pipeline-scoped secrets; new paths whose committed-secret findings are
//!   ignored (`security.secret_scan.ignore`, E18-07).
//! - [`review`] compares a project's configuration with its last approved one. A project with
//!   no approval yet is compared with an empty configuration, so its first review lists every
//!   sensitive part (owner decision 2026-12-09).
//! - [`gate`] is what runs and editor writes call: no sensitive changes → proceed, and the
//!   hash becomes the approved one; otherwise held, with the changes, until the user approves
//!   them in a native dialog ([`approve`], `project.config.approve`).
//!
//! Approval is of a **configuration hash** (owner decision 2026-12-09): it covers any commit
//! whose `.veltrix/` files are the same, byte for byte.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

use super::drift::{self, Status};
use super::rules::environments::relaxed;
use super::rules::{PIPELINE, PROJECT, items};
use crate::audit::{self, AuditEvent};
use crate::db::{Database, DbError};

/// Parsed configuration files, path → value (as [`drift::snapshot`] gives them).
pub type Config = BTreeMap<String, Value>;

/// One sensitive change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// What kind of change: `stage_secret_added`, `secret_exposure_widened`,
    /// `egress_with_secrets`, `image_outside_catalogue`, `commands_with_egress`,
    /// `environment_target`, `environment_promote_from`, `environment_domains`,
    /// `production_policy_relaxed`, `pipeline_secret_added`, `secret_scan_ignore_added`.
    pub kind: &'static str,
    pub file: String,
    /// RFC 6901 JSON Pointer to what changed, in the new configuration.
    pub pointer: String,
    /// What changed, in plain language. Names only: files hold no secret values.
    pub message: String,
}

impl Change {
    fn new(kind: &'static str, file: &str, pointer: String, message: String) -> Self {
        Self {
            kind,
            file: file.to_owned(),
            pointer,
            message,
        }
    }

    pub fn json(&self) -> Value {
        json!({
            "kind": self.kind,
            "file": self.file,
            "pointer": self.pointer,
            "message": self.message,
        })
    }
}

/// The network a stage gets when it doesn't say (Engine Spec §11.2).
fn network(stage: &Value) -> &str {
    if let Some(n) = stage["network"].as_str() {
        return n;
    }
    match stage["type"].as_str().unwrap_or_default() {
        "dependency_install"
        | "vulnerability_audit"
        | "static_build"
        | "compatibility_check"
        | "image_build" => "egress",
        "test" | "custom" => "internal",
        _ => "none",
    }
}

/// How widely a secret reaches a stage, from narrowest: as a variable, as a file, into the
/// image build.
fn reach(how: &str) -> u8 {
    match how {
        "env" => 0,
        "file" => 1,
        _ => 2,
    }
}

/// A stage's secrets: name → `env`, `file` or `build` (`build_secrets`).
fn stage_secrets(stage: &Value) -> BTreeMap<&str, &str> {
    let mut out = BTreeMap::new();
    for s in items(stage, "secrets") {
        if let Some(name) = s.as_str() {
            out.insert(name, "env");
        } else if let Some(name) = s["name"].as_str() {
            out.insert(name, s["as"].as_str().unwrap_or("env"));
        }
    }
    for s in items(stage, "build_secrets") {
        if let Some(name) = s.as_str() {
            out.insert(name, "build");
        }
    }
    out
}

/// The images a stage runs: its own (or the pipeline's default) and its service containers.
fn images<'a>(stage: &'a Value, pipeline: &'a Value) -> BTreeSet<&'a str> {
    let mut out = BTreeSet::new();
    if let Some(i) = stage["image"]
        .as_str()
        .or_else(|| pipeline["defaults"]["image"].as_str())
    {
        out.insert(i);
    }
    for s in items(stage, "services") {
        if let Some(i) = s["image"].as_str() {
            out.insert(i);
        }
    }
    out
}

fn from_catalogue(image: &str) -> bool {
    image.starts_with("catalogue:")
}

fn how(exposure: &str) -> &'static str {
    match exposure {
        "file" => " as a file",
        "build" => " in the image build",
        _ => "",
    }
}

/// The sensitive changes from `before` (none: an empty configuration) to `after`.
pub fn changes(before: Option<&Config>, after: &Config) -> Vec<Change> {
    let empty = Config::new();
    let before = before.unwrap_or(&empty);
    let mut out = Vec::new();
    pipeline(before.get(PIPELINE), after.get(PIPELINE), &mut out);
    project(before.get(PROJECT), after.get(PROJECT), &mut out);
    for (path, env) in after {
        if path.starts_with(".veltrix/environments/") {
            environment(path, before.get(path), env, &mut out);
        }
    }
    out
}

/// New `security.secret_scan.ignore` paths: findings there would no longer block (E18-07).
fn project(before: Option<&Value>, after: Option<&Value>, out: &mut Vec<Change>) {
    let Some(after) = after else { return };
    let ignored = |v: Option<&Value>| -> Vec<String> {
        v.and_then(|v| v.pointer("/security/secret_scan/ignore"))
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|p| p.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    };
    let had = ignored(before);
    for (i, path) in ignored(Some(after)).iter().enumerate() {
        if !had.contains(path) {
            out.push(Change::new(
                "secret_scan_ignore_added",
                PROJECT,
                format!("/security/secret_scan/ignore/{i}"),
                format!("Committed secrets under {path} would no longer be reported as a problem."),
            ));
        }
    }
}

fn pipeline(before: Option<&Value>, after: Option<&Value>, out: &mut Vec<Change>) {
    let Some(after) = after else { return };
    let null = Value::Null;
    let before = before.unwrap_or(&null);
    let file = PIPELINE;

    // New pipeline-scoped secrets.
    let had: BTreeSet<&str> = items(before, "secrets")
        .iter()
        .filter_map(|s| s["name"].as_str())
        .collect();
    for (i, s) in items(after, "secrets").iter().enumerate() {
        if let Some(name) = s["name"].as_str()
            && !had.contains(name)
        {
            out.push(Change::new(
                "pipeline_secret_added",
                file,
                format!("/secrets/{i}"),
                format!("The pipeline declares a new secret, {name}."),
            ));
        }
    }

    let old: BTreeMap<&str, &Value> = items(before, "stages")
        .iter()
        .filter_map(|s| Some((s["id"].as_str()?, s)))
        .collect();
    for (i, stage) in items(after, "stages").iter().enumerate() {
        let at = format!("/stages/{i}");
        let id = stage["id"].as_str().unwrap_or_default();
        let was = old.get(id).copied();
        let secrets = stage_secrets(stage);
        let had = was.map(stage_secrets).unwrap_or_default();

        for (name, exposure) in &secrets {
            match had.get(name) {
                None => out.push(Change::new(
                    "stage_secret_added",
                    file,
                    at.clone(),
                    format!("Stage '{id}' now receives secret {name}{}.", how(exposure)),
                )),
                Some(before) if reach(exposure) > reach(before) => out.push(Change::new(
                    "secret_exposure_widened",
                    file,
                    at.clone(),
                    format!(
                        "Stage '{id}' now receives secret {name}{} (before:{}).",
                        how(exposure),
                        match how(before) {
                            "" => " as a variable",
                            h => h,
                        }
                    ),
                )),
                Some(_) => {}
            }
        }
        if secrets.is_empty() {
            continue;
        }
        let egress = network(stage) == "egress";
        // What the stage could already do with secrets, before.
        let had_egress = was.is_some_and(|w| !had.is_empty() && network(w) == "egress");
        if egress && !had_egress {
            out.push(Change::new(
                "egress_with_secrets",
                file,
                at.clone(),
                format!("Stage '{id}' receives secrets and can now reach the internet."),
            ));
        }
        let before_images = was.map(|w| images(w, before)).unwrap_or_default();
        for image in images(stage, after) {
            if !from_catalogue(image) && !before_images.contains(image) {
                out.push(Change::new(
                    "image_outside_catalogue",
                    file,
                    at.clone(),
                    format!("Stage '{id}' receives secrets and now runs image {image}, which isn't from the catalogue."),
                ));
            }
        }
        if let Some(w) = was
            && egress
            && had_egress
        {
            let old_commands: BTreeSet<&str> = items(w, "commands")
                .iter()
                .filter_map(Value::as_str)
                .collect();
            let new: Vec<&str> = items(stage, "commands")
                .iter()
                .filter_map(Value::as_str)
                .filter(|c| !old_commands.contains(c))
                .collect();
            if !new.is_empty() {
                out.push(Change::new(
                    "commands_with_egress",
                    file,
                    format!("{at}/commands"),
                    format!(
                        "Stage '{id}' receives secrets, can reach the internet, and has new commands: {}.",
                        new.iter().map(|c| format!("`{}`", short(c))).collect::<Vec<_>>().join(", ")
                    ),
                ));
            }
        }
    }
}

/// A command cut for a dialog line.
fn short(c: &str) -> String {
    let one_line: String = c
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    if one_line.chars().count() > 80 {
        format!("{}…", one_line.chars().take(80).collect::<String>())
    } else {
        one_line
    }
}

fn environment(file: &str, before: Option<&Value>, env: &Value, out: &mut Vec<Change>) {
    let null = Value::Null;
    let was = before.unwrap_or(&null);
    let name = env["name"].as_str().unwrap_or_default();

    if env["target"] != was["target"] {
        let to = env["target"].as_str().unwrap_or_default();
        let message = match was["target"].as_str() {
            Some(from) => {
                format!("Environment '{name}' now deploys to target '{to}' (before: '{from}').")
            }
            None => format!("Environment '{name}' deploys to target '{to}'."),
        };
        out.push(Change::new(
            "environment_target",
            file,
            "/target".into(),
            message,
        ));
    }
    let promote = |v: &Value| v["deploy"]["promote_from"].as_str().map(str::to_owned);
    if promote(env) != promote(was) {
        let message = match (promote(env), promote(was)) {
            (Some(to), Some(from)) => {
                format!("Environment '{name}' now promotes from '{to}' (before: '{from}').")
            }
            (Some(to), None) => format!("Environment '{name}' promotes from '{to}'."),
            (None, _) => format!(
                "Environment '{name}' no longer requires promotion from another environment."
            ),
        };
        out.push(Change::new(
            "environment_promote_from",
            file,
            "/deploy/promote_from".into(),
            message,
        ));
    }
    let hosts = |v: &Value| -> Vec<String> {
        items(v, "domains")
            .iter()
            .filter_map(|d| {
                let h = d["host"].as_str()?;
                Some(if d["primary"] == true {
                    format!("{h} (primary)")
                } else {
                    h.to_owned()
                })
            })
            .collect()
    };
    let (now, then) = (hosts(env), hosts(was));
    if now != then {
        let list = |l: &[String]| {
            if l.is_empty() {
                "none".to_owned()
            } else {
                l.join(", ")
            }
        };
        let message = if before.is_some() {
            format!(
                "Domains of '{name}' are now {} (before: {}).",
                list(&now),
                list(&then)
            )
        } else {
            format!("Environment '{name}' serves {}.", list(&now))
        };
        out.push(Change::new(
            "environment_domains",
            file,
            "/domains".into(),
            message,
        ));
    }
    if env["kind"] == "production" {
        let already: BTreeSet<String> = if was["kind"] == "production" {
            relaxed(was).into_iter().map(|(p, _)| p).collect()
        } else {
            BTreeSet::new()
        };
        for (pointer, what) in relaxed(env) {
            if !already.contains(&pointer) {
                out.push(Change::new(
                    "production_policy_relaxed",
                    file,
                    pointer,
                    format!("Production environment '{name}' relaxes a default: {what}."),
                ));
            }
        }
    }
    // An environment secret mounted as a file reaches further than a variable.
    let old_as: BTreeMap<&str, &str> = items(was, "secrets")
        .iter()
        .filter_map(|s| Some((s["name"].as_str()?, s["as"].as_str().unwrap_or("env"))))
        .collect();
    for (i, s) in items(env, "secrets").iter().enumerate() {
        if let Some(n) = s["name"].as_str()
            && s["as"] == "file"
            && old_as.get(n).is_some_and(|a| *a != "file")
        {
            out.push(Change::new(
                "secret_exposure_widened",
                file,
                format!("/secrets/{i}/as"),
                format!("Environment '{name}' now mounts secret {n} as a file."),
            ));
        }
    }
}

/// Where a project's configuration stands against its last approval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review {
    pub config_hash: String,
    /// The last approved hash, if the project has one.
    pub approved_hash: Option<String>,
    /// No approval yet: compared with an empty configuration.
    pub first: bool,
    pub changes: Vec<Change>,
}

impl Review {
    /// Whether the user must approve before runs use this configuration.
    pub fn needed(&self) -> bool {
        !self.changes.is_empty()
    }

    pub fn json(&self) -> Value {
        json!({
            "config_hash": self.config_hash,
            "approved_hash": self.approved_hash,
            "first": self.first,
            "changes": self.changes.iter().map(Change::json).collect::<Vec<_>>(),
        })
    }
}

/// The project's last approved configuration hash.
pub async fn approved_hash(
    database: &Database,
    project_id: [u8; 16],
) -> Result<Option<String>, DbError> {
    database
        .read(move |c| {
            c.query_row(
                "SELECT config_hash FROM config_approvals WHERE project_id = ?1
                 ORDER BY approved_at DESC, rowid DESC LIMIT 1",
                [project_id.as_slice()],
                |r| r.get(0),
            )
            .optional()
        })
        .await
}

/// Compares `status` (a checked configuration with its parsed files) with the project's last
/// approved configuration. `None` if the files couldn't all be read (nothing to compare).
pub async fn review(
    database: &Database,
    project_id: [u8; 16],
    status: &Status,
) -> Result<Option<Review>, DbError> {
    let Some((after, _)) = &status.snapshot else {
        return Ok(None);
    };
    let approved = approved_hash(database, project_id).await?;
    if approved.as_deref() == Some(status.hash.as_str()) {
        return Ok(Some(Review {
            config_hash: status.hash.clone(),
            approved_hash: approved,
            first: false,
            changes: Vec::new(),
        }));
    }
    // An approval whose snapshot was pruned is compared like a first review: everything
    // sensitive is listed again.
    let before = match &approved {
        Some(h) => drift::snapshot(database, h).await?,
        None => None,
    };
    Ok(Some(Review {
        config_hash: status.hash.clone(),
        first: approved.is_none(),
        approved_hash: approved,
        changes: changes(before.as_ref(), after),
    }))
}

/// Records `review`'s configuration as the project's approved one (append-only), with an
/// audit event.
pub async fn approve(
    database: &Database,
    project_id: [u8; 16],
    review: &Review,
    correlation_id: Option<[u8; 16]>,
    now: String,
) -> Result<(), DbError> {
    let id = crate::ipc::secret::uuid_v7_bytes().map_err(DbError::Io)?;
    let hash = review.config_hash.clone();
    let changes = Value::Array(review.changes.iter().map(Change::json).collect());
    let kinds: Vec<&str> = review.changes.iter().map(|c| c.kind).collect();
    let audit_data =
        json!({ "config_hash": hash, "changes": review.changes.len(), "kinds": kinds });
    database
        .write(move |tx| {
            tx.execute(
                "INSERT INTO config_approvals (id, project_id, config_hash, sensitive_changes, approval_id, approved_at)
                 VALUES (?1, ?2, ?3, ?4, NULL, ?5)",
                params![id.as_slice(), project_id.as_slice(), hash, changes.to_string(), now],
            )?;
            let mut event = AuditEvent::new("project.config.approve", audit_data);
            event.subject_type = Some("project".into());
            event.subject_id = Some(project_id);
            event.project_id = Some(project_id);
            event.correlation_id = correlation_id;
            audit::record(tx, &event)?;
            Ok(())
        })
        .await
}

/// What a run (or an editor write) may do with a configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gate {
    /// No sensitive changes: go ahead. The configuration is now the approved one.
    Proceed,
    /// Held until the user approves these changes (`waiting_approval`, reason `config_review`).
    Held(Review),
}

/// The gate (Engine Spec §6.5 steps 2–4), for a configuration that has passed
/// [`drift::require_valid`]. Without parsed files there is nothing to compare, so it holds.
pub async fn gate(
    database: &Database,
    project_id: [u8; 16],
    status: &Status,
    now: String,
) -> Result<Gate, DbError> {
    let Some(review) = review(database, project_id, status).await? else {
        return Ok(Gate::Held(Review {
            config_hash: status.hash.clone(),
            approved_hash: None,
            first: true,
            changes: Vec::new(),
        }));
    };
    if review.needed() {
        return Ok(Gate::Held(review));
    }
    if review.approved_hash.as_deref() != Some(review.config_hash.as_str()) {
        approve(database, project_id, &review, None, now).await?;
    }
    Ok(Gate::Proceed)
}

/// Most changes a confirmation dialog lists; the S-25 screen shows them all.
pub const DIALOG_CHANGES: usize = 15;

/// The native dialog's text for approving `review` in project `name` (engine-written; the
/// page never supplies it).
pub fn dialog(name: &str, review: &Review) -> String {
    let printable = |s: &str, max: usize| -> String {
        let mut t: String = s
            .chars()
            .take(max)
            .map(|c| if c.is_control() { '\u{fffd}' } else { c })
            .collect();
        if s.chars().count() > max {
            t.push('…');
        }
        t
    };
    let mut text = if review.first {
        format!(
            "Approve the configuration of {}?\n\nThis is its first review. These parts decide where secrets go:\n",
            printable(name, 100)
        )
    } else {
        format!(
            "Approve configuration changes in {}?\n\nThey change where secrets can go:\n",
            printable(name, 100)
        )
    };
    for c in review.changes.iter().take(DIALOG_CHANGES) {
        text.push_str(&format!("\n• {}", printable(&c.message, 200)));
    }
    if review.changes.len() > DIALOG_CHANGES {
        text.push_str(&format!(
            "\n…and {} more",
            review.changes.len() - DIALOG_CHANGES
        ));
    }
    text.push_str("\n\nOnly approve changes you made or expected.");
    text
}

#[cfg(test)]
mod tests;
