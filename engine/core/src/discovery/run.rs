//! The discovery job and its result (Discovery Spec §3, §17; E14-05, owner decisions
//! 2026-12-10).
//!
//! - [`discover`] runs steps 1–3 of §3 on a project folder: the file index (E14-01), the
//!   detectors (E14-02) with the lock-file parsers (E14-03), and resolution (E14-04). It is
//!   deterministic: the same files, packs and catalogue give the same result.
//! - [`result`] gives §17's format: the run, `HEAD` and the dirty flag, the versions, a
//!   summary, every field with its evidence (`because`), what needs confirming, warnings and
//!   skipped files. `proposal` is empty until the packs build the files (E15/E16).
//! - [`store`] keeps each run as a `project_profile_versions` row; [`latest`] reads it back
//!   for `discovery.profile.get`.
//! - [`DiscoveryRunner`] is the `discovery.run` job: it reads `HEAD` and the dirty flag
//!   through the engine's hardened Git wrapper (E07; repository settings that could run
//!   programs are off unless the repository is trusted), and the installed catalogue.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rusqlite::{OptionalExtension, params};
use serde_json::{Map, Value, json};

use super::detectors::{self, Detector, Found};
use super::index::{self, Category, Index, Limits};
use super::parsers::Parsers;
use super::resolve::{self, Input, Profile};
use crate::db::{Database, DbError};
use crate::ipc::jsonrpc::RpcError;
use crate::joblogs::Stream;
use crate::jobs::{JobContext, JobFuture, JobRunner, Resource, Submission};
use crate::selection::Subject;

/// The job kind.
pub const KIND: &str = "discovery.run";
/// A whole run's limit (§4).
pub const RUN_TIME: Duration = Duration::from_secs(5 * 60);

/// What one run found.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub index: Index,
    pub found: Found,
    pub profile: Profile,
    /// The monorepo, when the project is its top folder (§8.4; E14-06).
    pub monorepo: Option<Value>,
    /// What each detector found, and from what, for the next run to reuse (E14-07).
    pub cache: BTreeMap<String, detectors::Cached>,
    /// A fingerprint of discovery's input files ([`inputs_fingerprint`]).
    pub inputs: String,
}

/// Most app candidates whose own detectors are run.
pub const MAX_CANDIDATES: usize = 50;

/// The monorepo at the project's folder (the repository's top), its candidates' frameworks,
/// and the `project.root` field that asks which app the project is.
fn monorepo(
    top: &Path,
    index: &Index,
    detectors: &[Detector],
    deadline: Instant,
) -> Option<(Value, resolve::Field)> {
    let ws = super::monorepo::detect(index)?;
    let mut frameworks = BTreeMap::new();
    let mut candidates = Vec::new();
    for c in ws.candidates().take(MAX_CANDIDATES) {
        let dir = top.join(&c.path);
        let Ok(sub) = index::index(
            top,
            &dir,
            &Limits {
                deadline: Some(deadline),
                ..Limits::default()
            },
        ) else {
            continue;
        };
        let found = detectors::run(
            &sub,
            detectors,
            &Parsers::for_project(top.to_path_buf(), &c.path),
            detectors::DETECTOR_TIME,
        );
        let facts: Vec<&detectors::Fact> = found
            .facts
            .iter()
            .filter(|f| f.fact == "framework")
            .collect();
        if let Some(v) = resolve::field("framework", &sub, &facts, None).value {
            frameworks.insert(c.path.clone(), v);
        }
        let manifest = if c.kind == "php" {
            "composer.json"
        } else {
            "package.json"
        };
        candidates.push(resolve::Candidate {
            value: Value::String(c.path.clone()),
            provenance: resolve::Provenance::Manifest,
            confidence: detectors::Confidence::Medium,
            sources: vec![resolve::Source {
                file: Some(format!("{}/{manifest}", c.path)),
                pointer: None,
                line: None,
                detector: "monorepo".into(),
            }],
        });
    }
    let field = resolve::Field {
        value: None,
        provenance: resolve::Provenance::Manifest,
        confidence: detectors::Confidence::Medium,
        sources: Vec::new(),
        candidates,
        requires_confirmation: true,
        reasons: vec![format!(
            "this is a monorepo ({}): choose which app this project is; others can be added as their own projects",
            ws.tools.join(", ")
        )],
    };
    Some((ws.json(&frameworks), field))
}

/// Runs discovery on the project folder `dir`, inside the repository whose top folder is `top`.
pub fn discover(
    top: &Path,
    dir: &Path,
    detectors: &[Detector],
    runtimes: Option<&BTreeMap<String, Subject>>,
    previous: &BTreeMap<String, Value>,
    deadline: Instant,
) -> std::io::Result<Outcome> {
    discover_with(
        top,
        dir,
        detectors,
        runtimes,
        previous,
        &BTreeMap::new(),
        deadline,
    )
}

/// [`discover`], reusing `cache` (the last run's) for detectors whose input files haven't
/// changed (Discovery Spec §16; E14-07).
pub fn discover_with(
    top: &Path,
    dir: &Path,
    detectors: &[Detector],
    runtimes: Option<&BTreeMap<String, Subject>>,
    previous: &BTreeMap<String, Value>,
    cache: &BTreeMap<String, detectors::Cached>,
    deadline: Instant,
) -> std::io::Result<Outcome> {
    let index = index::index(
        top,
        dir,
        &Limits {
            deadline: Some(deadline),
            ..Limits::default()
        },
    )?;
    let parsers = Parsers::for_project(top.to_path_buf(), &relative_root(top, dir));
    let (found, cache) =
        detectors::run_incremental(&index, detectors, &parsers, detectors::DETECTOR_TIME, cache);
    let inputs = inputs_fingerprint(top, dir, &index);
    let mut profile = resolve::resolve(&Input {
        facts: &found.facts,
        index: &index,
        previous,
        runtimes,
    });
    // The Node.js package manager, which may live at the repository top (E16-01).
    super::node::propose(
        top,
        &relative_root(top, dir),
        &index,
        previous,
        &mut profile,
    );
    // Workers, migrations and services, which use the package manager (E16-04).
    super::node::backend::propose(&found.facts, &mut profile);
    // Tests and quality tools (E16-06).
    super::node::quality::propose(&found.facts, &mut profile);
    // Build, start, port and health, which use the package manager (E16-03).
    super::node::web::propose(&index, &mut profile);
    // Existing Docker, CI and deploy files as hints, after the packs (E14-09).
    super::hints::propose(&index, &mut profile);
    // Environment variables last: managed names follow the proposed services (E15-03).
    super::envvars::propose(&index, &mut profile);
    let mut mono = None;
    if relative_root(top, dir).is_empty()
        && let Some((json, field)) = monorepo(top, &index, detectors, deadline)
    {
        profile.fields.insert("project.root".into(), field);
        mono = Some(json);
    }
    Ok(Outcome {
        index,
        found,
        profile,
        monorepo: mono,
        cache,
        inputs,
    })
}

/// The kinds of file whose change re-runs discovery (§16).
const INPUTS: [Category; 4] = [
    Category::Manifest,
    Category::Lock,
    Category::FrameworkConfig,
    Category::EnvExample,
];

/// A cheap fingerprint of discovery's input files (§16): manifests, lock files, framework
/// configuration and env examples, by path, size and last change, plus the repository top's
/// lock files for an app in a sub-folder. Opening a project compares it with the last run's,
/// without reading the files.
pub fn inputs_fingerprint(top: &Path, dir: &Path, index: &Index) -> String {
    use sha2::Digest;
    let stamp = |m: Option<std::time::SystemTime>| {
        m.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos())
    };
    let mut h = sha2::Sha256::new();
    for e in index
        .entries
        .iter()
        .filter(|e| INPUTS.contains(&e.category))
    {
        h.update(
            format!(
                "{}\0{}\0{}\n",
                e.path,
                e.size,
                stamp(index.modified(&e.path))
            )
            .as_bytes(),
        );
    }
    if !relative_root(top, dir).is_empty() {
        for f in [
            "composer.lock",
            "package-lock.json",
            "npm-shrinkwrap.json",
            "pnpm-lock.yaml",
            "yarn.lock",
        ] {
            if let Ok(m) = top.join(f).symlink_metadata()
                && m.is_file()
            {
                h.update(
                    format!("top/{f}\0{}\0{}\n", m.len(), stamp(m.modified().ok())).as_bytes(),
                );
            }
        }
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// A proposed change since the baseline (§16).
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub field: String,
    pub from: Value,
    pub to: Value,
    /// `new`, `changed`, `removed`, or `drift` (against a confirmed value).
    pub kind: &'static str,
    /// A hash of the evidence for `to`: the files behind it and what they hold. A dismissal
    /// lasts until it changes.
    pub evidence_hash: String,
    /// A hash of `to`.
    pub value_hash: String,
}

impl Change {
    pub fn json(&self) -> Value {
        json!({
            "field": self.field,
            "from": self.from,
            "to": self.to,
            "kind": self.kind,
            "evidence_hash": self.evidence_hash,
        })
    }
}

fn sha(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The changes from `baseline` (field → value; `confirmed` says whether the user confirmed
/// them) to `profile`. Confirmed values are never changed: a difference is proposed, as
/// `drift`.
pub fn changes(
    baseline: &BTreeMap<String, Value>,
    confirmed: bool,
    profile: &Profile,
    index: &Index,
) -> Vec<Change> {
    let mut keys: std::collections::BTreeSet<&String> = baseline.keys().collect();
    keys.extend(profile.fields.keys());
    let mut out = Vec::new();
    for key in keys {
        let from = baseline.get(key).cloned().unwrap_or(Value::Null);
        let field = profile.fields.get(key);
        let to = field.and_then(|f| f.value.clone()).unwrap_or(Value::Null);
        if from == to {
            continue;
        }
        let kind = match (&from, &to) {
            _ if confirmed => "drift",
            (Value::Null, _) => "new",
            (_, Value::Null) => "removed",
            _ => "changed",
        };
        // The evidence: each source file with what it holds now.
        let mut evidence = Vec::new();
        for s in field.map(|f| f.sources.as_slice()).unwrap_or_default() {
            let content = s
                .file
                .as_deref()
                .and_then(|p| index.read(p))
                .map(|b| sha(&b));
            evidence.push(json!([s.file, s.pointer, s.line, content]));
        }
        out.push(Change {
            field: key.clone(),
            evidence_hash: sha(Value::Array(evidence).to_string().as_bytes()),
            value_hash: sha(to.to_string().as_bytes()),
            from,
            to,
            kind,
        });
    }
    out
}

/// `dir`'s path from `top` (`apps/web`), `""` when it is the top.
pub fn relative_root(top: &Path, dir: &Path) -> String {
    let (Ok(t), Ok(d)) = (top.canonicalize(), dir.canonicalize()) else {
        return String::new();
    };
    d.strip_prefix(&t)
        .map(|r| {
            r.components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_default()
}

/// Each pack's version: the newest of its detectors' versions.
pub fn pack_versions(detectors: &[Detector]) -> BTreeMap<String, String> {
    let key = |v: &str| -> Vec<u64> { v.split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    for d in detectors {
        let e = out
            .entry(d.pack.clone())
            .or_insert_with(|| d.version.clone());
        if key(&d.version) > key(e) {
            e.clone_from(&d.version);
        }
    }
    out
}

/// Where the run started from.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Repository {
    pub head: Option<String>,
    pub dirty: bool,
    /// Why `HEAD` couldn't be read, if it couldn't.
    pub problem: Option<String>,
}

fn warning(code: &str, message: impl Into<String>) -> Value {
    json!({
        "code": code,
        "explanation_id": crate::ipc::catalogue::entry(code).map_or("discovery.note", |e| e.explanation_id.as_str()),
        "message": message.into(),
    })
}

/// The result of a run, in §17's format.
pub fn result(
    run_id: &str,
    repo: &Repository,
    engine: &str,
    packs: &BTreeMap<String, String>,
    catalogue: Option<&str>,
    o: &Outcome,
) -> Value {
    let field = |k: &str| {
        o.profile
            .fields
            .get(k)
            .and_then(|f| f.value.clone())
            .unwrap_or(Value::Null)
    };
    let framework_version = ["framework.version_locked", "framework.version"]
        .iter()
        .map(|k| field(k))
        .find(|v| !v.is_null())
        .unwrap_or(Value::Null);
    let mut warnings: Vec<Value> = Vec::new();
    if let Some(p) = &repo.problem {
        warnings.push(warning(
            "DISCOVERY_NO_GIT",
            format!("The commit couldn't be read: {p}"),
        ));
    }
    if let Some(p) = o.index.partial {
        warnings.push(warning(
            "DISCOVERY_PARTIAL",
            match p {
                index::Partial::TooManyFiles => {
                    "The project has more files than discovery reads; the rest weren't looked at."
                }
                index::Partial::TimedOut => {
                    "Discovery ran out of time; the files it didn't reach weren't looked at."
                }
            },
        ));
    }
    for n in &o.found.notes {
        let mut w = warning("DISCOVERY_NOTE", n.message.clone());
        w["detector"] = json!(n.detector);
        warnings.push(w);
    }
    for n in &o.profile.notes {
        warnings.push(warning("DISCOVERY_NOTE", n.clone()));
    }
    for (code, message) in &o.profile.warnings {
        warnings.push(warning(code, message.clone()));
    }
    let mut skipped: Vec<Value> = o
        .index
        .entries
        .iter()
        .filter(|e| e.too_large)
        .map(|e| json!({ "path": e.path, "reason": "size_limit" }))
        .collect();
    skipped.extend(
        o.index
            .links_outside
            .iter()
            .map(|p| json!({ "path": p, "reason": "link_outside" })),
    );
    json!({
        "run_id": run_id,
        "head": repo.head,
        "dirty": repo.dirty,
        "versions": { "engine": engine, "packs": packs, "catalogue": catalogue },
        "summary": {
            "language": field("app.language"),
            "framework": field("framework"),
            "framework_version": framework_version,
            "app_type": field("app.type"),
        },
        "fields": o.profile.fields.iter().map(|(k, f)| (k.clone(), f.json())).collect::<Map<_, _>>(),
        "requires_confirmation": o.profile.requires_confirmation(),
        "proposal": {},
        "code_changes": o.profile.code_changes.iter().map(super::proxies::CodeChange::json).collect::<Vec<_>>(),
        "warnings": warnings,
        "skipped": skipped,
        "index": o.index.summary(),
        "monorepo": o.monorepo,
        "inputs": { "fingerprint": o.inputs },
        "baseline": null,
        "changes": [],
        "dismissed": 0,
    })
}

/// Keeps a run as a profile version of `project`.
pub async fn store(
    database: &Database,
    project: [u8; 16],
    job: [u8; 16],
    result: &Value,
    facts: Value,
    now: String,
) -> Result<(), DbError> {
    let head = result["head"].as_str().map(str::to_owned);
    let dirty = i64::from(result["dirty"] == true);
    let engine = result["versions"]["engine"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let packs = result["versions"]["packs"].to_string();
    let catalogue = result["versions"]["catalogue"]
        .as_str()
        .unwrap_or("none")
        .to_owned();
    let confirm = result["requires_confirmation"].to_string();
    let proposal = result.to_string();
    let facts = facts.to_string();
    database
        .write(move |tx| {
            tx.execute(
                "INSERT INTO project_profile_versions
                   (id, project_id, job_id, head_sha, dirty, engine_version, pack_versions,
                    catalogue_version, facts, proposal, requires_confirmation, created_at)
                 VALUES (?1, ?2, ?1, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    job.as_slice(),
                    project.as_slice(),
                    head,
                    dirty,
                    engine,
                    packs,
                    catalogue,
                    facts,
                    proposal,
                    confirm,
                    now
                ],
            )?;
            Ok(())
        })
        .await
}

/// The latest run of `project` (or run `run`), as [`result`] gave it.
pub async fn latest(
    database: &Database,
    project: [u8; 16],
    run: Option<[u8; 16]>,
) -> Result<Option<Value>, DbError> {
    database
        .read(move |c| {
            let text: Option<String> = match run {
                Some(id) => c
                    .query_row(
                        "SELECT proposal FROM project_profile_versions WHERE project_id = ?1 AND id = ?2",
                        params![project.as_slice(), id.as_slice()],
                        |r| r.get(0),
                    )
                    .optional()?,
                None => c
                    .query_row(
                        "SELECT proposal FROM project_profile_versions WHERE project_id = ?1
                         ORDER BY created_at DESC, rowid DESC LIMIT 1",
                        [project.as_slice()],
                        |r| r.get(0),
                    )
                    .optional()?,
            };
            let mut v: Option<Value> = text.and_then(|t| serde_json::from_str(&t).ok());
            // Runs stored before E15-08 have no code changes.
            if let Some(Value::Object(m)) = v.as_mut() {
                m.entry("code_changes").or_insert_with(|| json!([]));
            }
            Ok(v)
        })
        .await
}

/// Why answers couldn't be saved.
#[derive(Debug)]
pub enum AnswerError {
    /// No such run for the project.
    NotFound,
    /// An answer names a field the run doesn't have.
    UnknownField(String),
    /// Fields that need an answer and didn't get one.
    Missing(Vec<String>),
    Db(DbError),
}

impl From<DbError> for AnswerError {
    fn from(e: DbError) -> Self {
        AnswerError::Db(e)
    }
}

/// The user's answers to a run's questions (Discovery Spec §15; E17-01, owner decisions
/// 2026-12-10), kept as a new profile version: the run's result with each answered field set to
/// the answer, `user` provenance, high confidence and nothing left to confirm. Unanswered
/// fields are accepted as proposed. Every field the run asks about must be answered (`null`
/// means "not needed").
///
/// The version isn't *confirmed*: `confirmed_at` and the written files' hash are set together,
/// once, when E17-03 writes the files. Re-runs keep the answers ([`answers`]).
pub async fn save_answers(
    database: &Database,
    project: [u8; 16],
    run: [u8; 16],
    answers: serde_json::Map<String, Value>,
    id: [u8; 16],
    now: String,
) -> Result<Value, AnswerError> {
    database
        .write(move |tx| {
            let row: Option<(String, String)> = tx
                .query_row(
                    "SELECT facts, proposal FROM project_profile_versions
                     WHERE project_id = ?1 AND id = ?2",
                    params![project.as_slice(), run.as_slice()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((facts, proposal)) = row else {
                return Ok(Err(AnswerError::NotFound));
            };
            let mut result: Value = serde_json::from_str(&proposal).unwrap_or(Value::Null);
            let Some(fields) = result["fields"].as_object_mut() else {
                return Ok(Err(AnswerError::NotFound));
            };
            if let Some(unknown) = answers.keys().find(|k| !fields.contains_key(*k)) {
                return Ok(Err(AnswerError::UnknownField(unknown.clone())));
            }
            let missing: Vec<String> = fields
                .iter()
                .filter(|(k, f)| f["requires_confirmation"] == true && !answers.contains_key(*k))
                .map(|(k, _)| k.clone())
                .collect();
            if !missing.is_empty() {
                return Ok(Err(AnswerError::Missing(missing)));
            }
            for (k, v) in &answers {
                if let Some(f) = fields.get_mut(k) {
                    f["value"] = v.clone();
                    f["provenance"] = json!("user");
                    f["confidence"] = json!("high");
                    f["requires_confirmation"] = json!(false);
                    f["reasons"] = json!([]);
                }
            }
            let id_text = crate::ipc::secret::uuid_string(&id);
            result["run_id"] = json!(id_text);
            result["requires_confirmation"] = json!([]);
            tx.execute(
                "INSERT INTO project_profile_versions
                   (id, project_id, job_id, head_sha, dirty, engine_version, pack_versions,
                    catalogue_version, facts, proposal, requires_confirmation, created_at)
                 SELECT ?1, project_id, job_id, head_sha, dirty, engine_version, pack_versions,
                        catalogue_version, ?2, ?3, '[]', ?4
                 FROM project_profile_versions WHERE id = ?5",
                params![
                    id.as_slice(),
                    facts,
                    result.to_string(),
                    now,
                    run.as_slice()
                ],
            )?;
            Ok(Ok(json!({ "run_id": id_text, "answered": answers.len() })))
        })
        .await?
}

/// The user's own values (`user` provenance) in the project's latest profile version: what a
/// re-run keeps (E17-01).
pub async fn answers(
    database: &Database,
    project: [u8; 16],
) -> Result<BTreeMap<String, Value>, DbError> {
    database
        .read(move |c| {
            let text: Option<String> = c
                .query_row(
                    "SELECT proposal FROM project_profile_versions WHERE project_id = ?1
                     ORDER BY created_at DESC, rowid DESC LIMIT 1",
                    [project.as_slice()],
                    |r| r.get(0),
                )
                .optional()?;
            let v: Value = text
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or(Value::Null);
            Ok(v["fields"]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(_, f)| f["provenance"] == "user")
                // A blank runtime version was no choice: it's what a result made without a
                // catalogue could only record. The re-run picks from the catalogue instead.
                .filter(|(k, f)| !(is_runtime_selection(k) && f["value"].is_null()))
                .map(|(k, f)| (k.clone(), f["value"].clone()))
                .collect())
        })
        .await
}

/// `runtime.<language>.selected`: the version chosen from the catalogue.
fn is_runtime_selection(field: &str) -> bool {
    field
        .strip_prefix("runtime.")
        .and_then(|r| r.strip_suffix(".selected"))
        .is_some_and(|lang| !lang.is_empty() && !lang.contains('.'))
}

/// The project's latest profile version: its ID, how many fields it still asks about, and
/// whether it's confirmed (E17-03).
pub async fn state(
    database: &Database,
    project: [u8; 16],
) -> Result<Option<([u8; 16], usize, bool)>, DbError> {
    database
        .read(move |c| {
            let row: Option<(Vec<u8>, String, bool)> = c
                .query_row(
                    "SELECT id, requires_confirmation, confirmed_at IS NOT NULL
                     FROM project_profile_versions WHERE project_id = ?1
                     ORDER BY created_at DESC, rowid DESC LIMIT 1",
                    [project.as_slice()],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            Ok(row.and_then(|(id, asked, confirmed)| {
                let id: [u8; 16] = id.try_into().ok()?;
                let n = serde_json::from_str::<Value>(&asked)
                    .ok()?
                    .as_array()
                    .map_or(0, Vec::len);
                Some((id, n, confirmed))
            }))
        })
        .await
}

/// Confirms a profile version with the configuration hash of the files written for it
/// (E17-03). The two are set together, once (the table's trigger): `false` if it was already
/// confirmed.
pub async fn confirm(
    database: &Database,
    project: [u8; 16],
    run: [u8; 16],
    config_hash: String,
    now: String,
) -> Result<bool, DbError> {
    database
        .write(move |tx| {
            let n = tx.execute(
                "UPDATE project_profile_versions SET confirmed_at = ?1, confirmed_config_hash = ?2
                 WHERE project_id = ?3 AND id = ?4 AND confirmed_at IS NULL",
                params![now, config_hash, project.as_slice(), run.as_slice()],
            )?;
            Ok(n == 1)
        })
        .await
}

/// What re-discovery compares with (§16; owner decision 2026-12-10): the latest confirmed
/// profile's values when there is one (`true`), else the latest run's (`false`).
pub async fn baseline(
    database: &Database,
    project: [u8; 16],
) -> Result<Option<(BTreeMap<String, Value>, bool)>, DbError> {
    database
        .read(move |c| {
            let row: Option<(String, bool)> = c
                .query_row(
                    "SELECT proposal, confirmed_at IS NOT NULL FROM project_profile_versions
                     WHERE project_id = ?1
                     ORDER BY confirmed_at IS NOT NULL DESC, created_at DESC, rowid DESC LIMIT 1",
                    [project.as_slice()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            Ok(row.and_then(|(text, confirmed)| {
                let v: Value = serde_json::from_str(&text).ok()?;
                let fields = v["fields"]
                    .as_object()?
                    .iter()
                    .map(|(k, f)| (k.clone(), f["value"].clone()))
                    .collect();
                Some((fields, confirmed))
            }))
        })
        .await
}

/// The latest run's detector cache, and its input fingerprint.
pub async fn last_run(
    database: &Database,
    project: [u8; 16],
) -> Result<Option<(BTreeMap<String, detectors::Cached>, String)>, DbError> {
    database
        .read(move |c| {
            let row: Option<(String, String)> = c
                .query_row(
                    "SELECT facts, proposal FROM project_profile_versions WHERE project_id = ?1
                     ORDER BY created_at DESC, rowid DESC LIMIT 1",
                    [project.as_slice()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            Ok(row.map(|(facts, proposal)| {
                let facts: Value = serde_json::from_str(&facts).unwrap_or(Value::Null);
                let cache = facts["detectors"]
                    .as_object()
                    .map(|o| {
                        o.iter()
                            .filter_map(|(k, v)| {
                                Some((k.clone(), detectors::Cached::from_json(v)?))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let proposal: Value = serde_json::from_str(&proposal).unwrap_or(Value::Null);
                let inputs = proposal["inputs"]["fingerprint"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
                (cache, inputs)
            }))
        })
        .await
}

/// `changes` without those the user dismissed with the same value and evidence; and how many
/// were dismissed.
pub async fn undismissed(
    database: &Database,
    project: [u8; 16],
    changes: Vec<Change>,
) -> Result<(Vec<Change>, usize), DbError> {
    database
        .read(move |c| {
            let mut kept = Vec::new();
            let mut dismissed = 0;
            for ch in changes {
                let hit: Option<()> = c
                    .query_row(
                        "SELECT 1 FROM discovery_dismissals
                         WHERE project_id = ?1 AND field = ?2 AND value_hash = ?3 AND evidence_hash = ?4",
                        params![project.as_slice(), ch.field, ch.value_hash, ch.evidence_hash],
                        |_| Ok(()),
                    )
                    .optional()?;
                if hit.is_some() {
                    dismissed += 1;
                } else {
                    kept.push(ch);
                }
            }
            Ok((kept, dismissed))
        })
        .await
}

/// Remembers that the user dismissed proposing `value` for `field` on this evidence (§16).
pub async fn dismiss(
    database: &Database,
    project: [u8; 16],
    field: String,
    value: &Value,
    evidence_hash: String,
    now: String,
) -> Result<(), DbError> {
    let value_hash = sha(value.to_string().as_bytes());
    database
        .write(move |tx| {
            tx.execute(
                "INSERT OR IGNORE INTO discovery_dismissals
                   (project_id, field, value_hash, evidence_hash, dismissed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![project.as_slice(), field, value_hash, evidence_hash, now],
            )?;
            Ok(())
        })
        .await
}

/// Whether the project's discovery inputs changed since its last run: `None` without a run,
/// or when the walk couldn't finish quickly. Cheap: no file is read (§16).
pub async fn stale(
    database: &Database,
    project: [u8; 16],
    top: PathBuf,
    dir: PathBuf,
) -> Result<Option<bool>, DbError> {
    let Some((_, last)) = last_run(database, project).await? else {
        return Ok(None);
    };
    let now = tokio::task::spawn_blocking(move || {
        let limits = Limits {
            deadline: Some(Instant::now() + Duration::from_secs(2)),
            ..Limits::default()
        };
        let index = index::index(&top, &dir, &limits).ok()?;
        // A partial walk can't tell: don't start a run on it.
        index
            .partial
            .is_none()
            .then(|| inputs_fingerprint(&top, &dir, &index))
    })
    .await
    .ok()
    .flatten();
    Ok(now.map(|fp| fp != last))
}

/// Whether a discovery run for `project` is queued or running.
pub async fn running(database: &Database, project: [u8; 16]) -> Result<bool, DbError> {
    database
        .read(move |c| {
            c.query_row(
                "SELECT 1 FROM jobs WHERE kind = ?1 AND project_id = ?2 AND finished_at IS NULL LIMIT 1",
                params![KIND, project.as_slice()],
                |_| Ok(()),
            )
            .optional()
            .map(|r| r.is_some())
        })
        .await
}

/// The installed catalogue's runtimes and version, if one is installed.
async fn catalogue(database: &Database) -> (Option<BTreeMap<String, Subject>>, Option<String>) {
    let Ok(Some(head)) = crate::catalogue::head(database).await else {
        return (None, None);
    };
    let mut runtimes = BTreeMap::new();
    for lang in ["php", "node"] {
        let file = head.path.join("runtimes").join(format!("{lang}.json"));
        if let Some(s) = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| Subject::from_catalogue(&v))
        {
            runtimes.insert(lang.to_owned(), s);
        }
    }
    (Some(runtimes), Some(head.version))
}

/// `HEAD` and whether the project folder has uncommitted changes, through the hardened Git
/// wrapper with the trust the repository has.
async fn repository(
    git: &crate::git::GitState,
    database: &Database,
    top: &Path,
    root: &str,
) -> Repository {
    let cli = match git.cli() {
        Ok(c) => c,
        Err(e) => {
            return Repository {
                problem: Some(e.message),
                ..Repository::default()
            };
        }
    };
    let token = crate::cancel::CancelToken::new();
    let (repo, _) = match crate::git::trust::open(&cli, database, top).await {
        Ok(r) => r,
        Err(e) => {
            return Repository {
                problem: Some(e.message),
                ..Repository::default()
            };
        }
    };
    match cli.status(&repo, &token).await {
        Ok(status) => Repository {
            head: status.branch.oid.clone(),
            dirty: status.entries.iter().any(|e| {
                use crate::git::cli::StatusEntry as E;
                match e {
                    E::Changed { path, .. }
                    | E::Renamed { path, .. }
                    | E::Unmerged { path, .. }
                    | E::Untracked { path } => crate::projects::in_root(root, path),
                    E::Ignored { .. } => false,
                }
            }),
            problem: None,
        },
        Err(e) => Repository {
            problem: Some(e.to_string()),
            ..Repository::default()
        },
    }
}

/// The `discovery.run` job (Engine Spec §6.3: discovery has 5 minutes).
pub struct DiscoveryRunner {
    pub database: Arc<Database>,
    pub git: Arc<crate::git::GitState>,
}

impl std::fmt::Debug for DiscoveryRunner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DiscoveryRunner")
    }
}

/// A `discovery.run` job for `project`.
pub fn submission(project: [u8; 16]) -> Result<Submission, RpcError> {
    let id = crate::ipc::secret::uuid_v7_bytes()
        .map_err(|e| RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({})))?;
    let mut s = Submission::new(id, KIND, Map::new());
    s.project_id = Some(project);
    Ok(s)
}

fn internal(e: impl std::fmt::Display) -> RpcError {
    RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({}))
}

impl JobRunner for DiscoveryRunner {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn resources(&self, _job: &Submission) -> Vec<Resource> {
        vec![Resource::Discovery]
    }

    fn timeout(&self) -> Duration {
        RUN_TIME
    }

    fn run(&self, ctx: JobContext) -> JobFuture {
        let (database, git) = (Arc::clone(&self.database), Arc::clone(&self.git));
        Box::pin(async move {
            let project_id = ctx
                .project_id
                .ok_or_else(|| internal("a discovery run needs a project"))?;
            let project = crate::projects::get_one(&database, project_id)
                .await
                .map_err(internal)?
                .ok_or_else(|| {
                    RpcError::veltrix("PROJECT_NOT_FOUND", "that project doesn't exist", json!({}))
                })?;
            let top = PathBuf::from(project["repository"].as_str().unwrap_or_default());
            let dir = PathBuf::from(project["path"].as_str().unwrap_or_default());
            let root = project["root"].as_str().unwrap_or(".").to_owned();
            ctx.log(
                Stream::System,
                Some("git"),
                "Reading the commit and uncommitted changes",
            );
            let repo = repository(&git, &database, &top, &root).await;
            let (runtimes, catalogue_version) = catalogue(&database).await;
            let detectors = detectors::built_in().map_err(internal)?;
            let packs = pack_versions(&detectors);
            ctx.log(
                Stream::System,
                Some("discover"),
                "Indexing files, running detectors and resolving",
            );
            ctx.token.checkpoint()?;
            let deadline = Instant::now() + RUN_TIME;
            let base = baseline(&database, project_id).await.map_err(internal)?;
            let cache = last_run(&database, project_id)
                .await
                .map_err(internal)?
                .map(|(c, _)| c)
                .unwrap_or_default();
            // The user's answers stand in every re-run (E17-01).
            let previous = answers(&database, project_id).await.map_err(internal)?;
            let outcome = tokio::task::spawn_blocking(move || {
                discover_with(
                    &top,
                    &dir,
                    &detectors,
                    runtimes.as_ref(),
                    &previous,
                    &cache,
                    deadline,
                )
            })
            .await
            .map_err(internal)?
            .map_err(|_| {
                RpcError::veltrix(
                    "PROJECT_FOLDER_NOT_FOUND",
                    "the project folder can't be read",
                    json!({}),
                )
            })?;
            let run_id = crate::ipc::secret::uuid_string(&ctx.id);
            let mut r = result(
                &run_id,
                &repo,
                crate::ENGINE_VERSION,
                &packs,
                catalogue_version.as_deref(),
                &outcome,
            );
            if let Some((fields, confirmed)) = &base {
                let all = changes(fields, *confirmed, &outcome.profile, &outcome.index);
                let (kept, dismissed) = undismissed(&database, project_id, all)
                    .await
                    .map_err(internal)?;
                r["baseline"] = json!(if *confirmed {
                    "confirmed"
                } else {
                    "previous_run"
                });
                r["changes"] = Value::Array(kept.iter().map(Change::json).collect());
                r["dismissed"] = json!(dismissed);
            }
            let facts = json!({
                "detectors": outcome
                    .cache
                    .iter()
                    .map(|(k, c)| (k.clone(), c.json()))
                    .collect::<Map<_, _>>(),
            });
            store(
                &database,
                project_id,
                ctx.id,
                &r,
                facts,
                crate::catalogue::now(),
            )
            .await
            .map_err(internal)?;
            let confirm = r["requires_confirmation"].as_array().map_or(0, Vec::len);
            ctx.log(
                Stream::System,
                Some("discover"),
                &format!(
                    "{} fields; {confirm} need confirming",
                    outcome.profile.fields.len()
                ),
            );
            Ok(
                json!({ "run_id": run_id, "fields": outcome.profile.fields.len(), "requires_confirmation": confirm }),
            )
        })
    }
}

#[cfg(test)]
mod tests;
