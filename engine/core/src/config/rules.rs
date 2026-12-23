//! Semantic rules for a commit's `.veltrix/` files (Config Spec §6, §7; E13-03).
//!
//! JSON Schema checks each file's structure ([`super::schema`]). These rules check what a schema
//! can't: names that must match across files, the pipeline's graph, and facts outside the files
//! (the repository, the catalogue, Git branches). [`check`] runs both, in one pass, over every
//! file of a commit, and reports **all** findings (§6.6).
//!
//! **Outside facts are optional** (owner decision 2026-12-09). A [`Context`] may lack the
//! repository, the catalogue or the branch list; the rules that need a missing part are skipped
//! and listed in [`Report::not_checked`], so readiness can say what wasn't checked.
//!
//! The rules read the files as JSON values, not the generated types: every finding needs the
//! JSON Pointer of the node it is about.

mod dependencies;
pub(crate) mod environments;
mod general;
mod pipeline;
mod project;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::schema::{self, Kind};
use super::{Finding, Severity};

/// `.veltrix/project.json`.
pub const PROJECT: &str = ".veltrix/project.json";
/// `.veltrix/dependencies.json`.
pub const DEPENDENCIES: &str = ".veltrix/dependencies.json";
/// `.veltrix/pipeline.json`.
pub const PIPELINE: &str = ".veltrix/pipeline.json";

/// The file of environment `name`.
pub fn environment_file(name: &str) -> String {
    format!(".veltrix/environments/{name}.json")
}

/// What a rule needs beyond the `.veltrix/` files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Needs {
    Files,
    /// The repository's files at the commit ([`Repo`]).
    Repository,
    /// The catalogue ([`Catalogue`]).
    Catalogue,
    /// The repository's branches.
    Branches,
}

/// A semantic rule (Config Spec §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    pub id: &'static str,
    pub severity: Severity,
    /// Links to the guided-mode explanation (FR-15).
    pub explanation_id: &'static str,
    pub needs: Needs,
}

const fn rule(
    id: &'static str,
    severity: Severity,
    explanation_id: &'static str,
    needs: Needs,
) -> Rule {
    Rule {
        id,
        severity,
        explanation_id,
        needs,
    }
}

use Needs::{Branches, Catalogue as Cat, Files, Repository};
use Severity::{Error as E, Warning as W};

/// Every rule of Config Spec §6, in its order.
pub const RULES: &[Rule] = &[
    // G001's `..` check needs only the files; its symbolic-link check needs the repository.
    rule("G001", E, "config.path_escapes", Files),
    rule("G002", E, "config.schema_too_new", Files),
    rule("G003", E, "config.bad_bytes", Files),
    rule("G004", E, "config.too_large", Files),
    rule("G005", E, "config.file_missing", Files),
    rule("R001", E, "config.project.duplicate_name", Files),
    rule("R002", E, "config.project.migration_task", Files),
    rule("R003", E, "config.project.package_manager_missing", Files),
    rule("R004", E, "config.project.frontend_without_node", Files),
    rule("R005", E, "config.project.build_script_missing", Files),
    rule("R006", E, "config.project.dockerfile_missing", Repository),
    rule("R007", W, "config.project.migrations_never_run", Files),
    rule(
        "D001",
        E,
        "config.dependencies.constraint_unsatisfied",
        Files,
    ),
    rule("D002", E, "config.dependencies.not_in_catalogue", Cat),
    rule("D003", W, "config.dependencies.end_of_life", Cat),
    rule("D004", E, "config.dependencies.catalogue_too_new", Cat),
    rule("D005", E, "config.dependencies.service_names", Files),
    rule("D006", E, "config.dependencies.runtime_missing", Files),
    rule("D007", W, "config.dependencies.unknown_extension", Cat),
    rule("D008", W, "config.dependencies.manifest_drift", Repository),
    rule("E001", E, "config.environment.name_mismatch", Files),
    rule("E002", E, "config.environment.duplicate_secret", Files),
    rule("E003", E, "config.environment.variable_and_secret", Files),
    rule("E004", E, "config.environment.promote_from", Files),
    rule("E005", E, "config.environment.unknown_worker", Files),
    rule("E006", E, "config.environment.unknown_service", Files),
    rule(
        "E007",
        E,
        "config.environment.connection_secret_managed",
        Files,
    ),
    rule("E008", E, "config.environment.deploy_method", Files),
    rule("E009", E, "config.environment.primary_domain", Files),
    rule("E010", E, "config.environment.tls_none", Files),
    rule("E011", E, "config.environment.secret_undeclared", Files),
    rule("E012", E, "config.environment.key_drift_against", Files),
    rule("E013", W, "config.environment.production_relaxed", Files),
    rule("E014", W, "config.environment.variable_looks_secret", Files),
    rule("P001", E, "config.pipeline.duplicate_stage", Files),
    rule("P002", E, "config.pipeline.unknown_dependency", Files),
    rule("P003", E, "config.pipeline.cycle", Files),
    rule("P004", E, "config.pipeline.image_missing", Files),
    rule("P005", E, "config.pipeline.duplicate_service", Files),
    rule("P006", E, "config.pipeline.cache_overlap", Files),
    rule("P007", E, "config.pipeline.env_and_secret", Files),
    rule("P008", E, "config.pipeline.artefact_not_produced", Files),
    rule("P009", E, "config.pipeline.release_from", Files),
    rule("P010", E, "config.pipeline.secret_undeclared", Files),
    rule("P011", E, "config.pipeline.deployment_without_build", Files),
    rule("P012", E, "config.pipeline.environment_missing", Files),
    rule("P013", E, "config.pipeline.release_ambiguous", Files),
    rule("P014", W, "config.pipeline.promotion_not_in_run", Files),
    rule("P015", E, "config.pipeline.duplicate_deployment", Files),
    rule("P016", E, "config.pipeline.build_type", Files),
    rule("P017", E, "config.pipeline.approvals_required", Files),
    rule("P018", E, "config.pipeline.deployment_status", Files),
    rule("P019", W, "config.pipeline.network_widened", Files),
    rule("P020", W, "config.pipeline.image_unpinned", Files),
    rule(
        "P021",
        W,
        "config.pipeline.branch_matches_nothing",
        Branches,
    ),
    rule("P022", W, "config.pipeline.target_not_in_catalogue", Cat),
    rule("P023", E, "config.pipeline.cron_invalid", Files),
];

/// The rule `id`.
pub fn find(id: &str) -> Option<&'static Rule> {
    RULES.iter().find(|r| r.id == id)
}

/// The repository's files at the commit being checked.
pub trait Repo {
    /// The bytes of the file at `path` (from the repository root, `/` between names), if it is
    /// a file.
    fn read(&self, path: &str) -> Option<Vec<u8>>;
    /// Whether anything is at `path`.
    fn exists(&self, path: &str) -> bool;
    /// Whether `path`, with symbolic links resolved, lies outside the repository.
    fn outside(&self, path: &str) -> bool;
}

/// A repository checked out in a directory.
#[derive(Debug, Clone)]
pub struct DirRepo {
    root: PathBuf,
}

impl DirRepo {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn at(&self, path: &str) -> PathBuf {
        path.split('/')
            .filter(|p| !p.is_empty() && *p != ".")
            .fold(self.root.clone(), |acc, p| acc.join(p))
    }
}

impl Repo for DirRepo {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let p = self.at(path);
        if p.is_file() {
            std::fs::read(p).ok()
        } else {
            None
        }
    }

    fn exists(&self, path: &str) -> bool {
        self.at(path).symlink_metadata().is_ok()
    }

    fn outside(&self, path: &str) -> bool {
        let Ok(root) = self.root.canonicalize() else {
            return false;
        };
        // Resolve the deepest part of the path that exists; what follows it can't be a link.
        let mut p = self.at(path);
        loop {
            if p.symlink_metadata().is_ok() {
                return match p.canonicalize() {
                    Ok(real) => !real.starts_with(&root),
                    // A link to nowhere: outside when it points outside on its face.
                    Err(_) => std::fs::read_link(&p).is_ok_and(|t| {
                        let target = p.parent().map_or(t.clone(), |d| d.join(&t));
                        t.is_absolute() || !lexically_inside(&target, &self.root)
                    }),
                };
            }
            if !p.pop() || p == self.root {
                return false;
            }
        }
    }
}

/// Whether `path`, with `..` applied without touching the disk, stays inside `root`.
fn lexically_inside(path: &Path, root: &Path) -> bool {
    let Ok(rest) = path.strip_prefix(root) else {
        return false;
    };
    let mut depth: i64 = 0;
    for c in rest.components() {
        match c {
            std::path::Component::ParentDir => depth -= 1,
            std::path::Component::Normal(_) => depth += 1,
            _ => {}
        }
        if depth < 0 {
            return false;
        }
    }
    true
}

/// One catalogue bundle's runtimes and PHP extensions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    pub version: String,
    /// `runtimes/<id>.json` by id (`php`, `node`).
    pub runtimes: BTreeMap<String, Value>,
    /// `php-extensions.json`.
    pub php_extensions: Value,
}

impl Bundle {
    /// The bundle unpacked in `dir` (already verified, E12-02).
    pub fn from_dir(dir: &Path) -> Option<Self> {
        let read = |name: &str| -> Option<Value> {
            serde_json::from_slice(&std::fs::read(dir.join(name)).ok()?).ok()
        };
        let manifest = read("manifest.json")?;
        let mut runtimes = BTreeMap::new();
        for id in ["php", "node"] {
            if let Some(v) = read(&format!("runtimes/{id}.json")) {
                runtimes.insert(id.to_owned(), v);
            }
        }
        Some(Self {
            version: manifest["version"].as_str()?.to_owned(),
            runtimes,
            php_extensions: read("php-extensions.json").unwrap_or(Value::Null),
        })
    }

    /// The catalogue's entry for line `line` of runtime `id`.
    fn line(&self, id: &str, line: &str) -> Option<&Value> {
        self.runtimes
            .get(id)?
            .get("versions")?
            .as_array()?
            .iter()
            .find(|v| v["version"] == line)
    }

    /// `selected` (`8.4`, `8.4.15`, `22`) reduced to a line of runtime `id`.
    fn line_of(&self, id: &str, selected: &str) -> Option<String> {
        let keep = match self.runtimes.get(id)?.get("granularity")?.as_str()? {
            "major" => 1,
            _ => 2,
        };
        let parts: Vec<&str> = selected.split(['-', '+']).next()?.split('.').collect();
        (parts.len() >= keep).then(|| parts[..keep].join("."))
    }
}

/// The catalogue, as far as the rules need it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalogue {
    /// The newest catalogue version this engine has (D004).
    pub newest: String,
    /// The bundle `dependencies.json` names, if this engine has it.
    pub named: Option<Bundle>,
}

/// What the rules may look at besides the `.veltrix/` files.
#[derive(Default)]
pub struct Context<'a> {
    /// The repository at the commit; without it R006, D008 and G001's symbolic-link check
    /// aren't run.
    pub repo: Option<&'a dyn Repo>,
    /// Without it D002, D003, D004, D007 and P022 aren't run.
    pub catalogue: Option<&'a Catalogue>,
    /// The repository's branch names; without them P021 isn't run.
    pub branches: Option<&'a [String]>,
    /// Today as `YYYY-MM-DD`, for end-of-life dates (D003).
    pub today: String,
    /// Whether a run is being started: `pipeline.json` is then required (G005).
    pub for_run: bool,
}

impl std::fmt::Debug for Context<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Context")
            .field("repo", &self.repo.is_some())
            .field("catalogue", &self.catalogue)
            .field("branches", &self.branches)
            .field("today", &self.today)
            .field("for_run", &self.for_run)
            .finish()
    }
}

/// A rule that wasn't run, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotChecked {
    pub rule: &'static str,
    pub reason: String,
}

/// The result of checking a commit's configuration.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    /// Every finding: structural first, file by file, then the semantic rules.
    pub findings: Vec<Finding>,
    pub not_checked: Vec<NotChecked>,
}

impl Report {
    /// Whether nothing blocks: no errors.
    pub fn passes(&self) -> bool {
        self.findings.iter().all(|f| f.severity != Severity::Error)
    }

    pub fn json(&self) -> Value {
        json!({
            "findings": self.findings.iter().map(Finding::json).collect::<Vec<_>>(),
            "not_checked": self.not_checked.iter()
                .map(|n| json!({ "rule": n.rule, "reason": n.reason }))
                .collect::<Vec<_>>(),
        })
    }
}

/// The files the rules see: those that passed the structural checks.
pub(crate) struct Cx<'a> {
    pub project: Option<&'a Value>,
    pub deps: Option<&'a Value>,
    pub pipeline: Option<&'a Value>,
    /// Valid environment files, by name.
    pub envs: BTreeMap<&'a str, &'a Value>,
    /// Every environment file present, valid or not.
    pub env_names: BTreeSet<&'a str>,
    pub ctx: &'a Context<'a>,
    pub out: Vec<Finding>,
}

impl<'a> Cx<'a> {
    /// Records a finding of rule `id`; returns it, to add a fix.
    pub fn hit(
        &mut self,
        file: &str,
        pointer: impl Into<String>,
        id: &str,
        message: impl Into<String>,
    ) -> &mut Finding {
        let (severity, explanation) = find(id).map_or((Severity::Error, "config"), |r| {
            (r.severity, r.explanation_id)
        });
        self.out.push(Finding {
            file: file.to_owned(),
            pointer: pointer.into(),
            rule: id.to_owned(),
            severity,
            message: message.into(),
            explanation_id: explanation.to_owned(),
            fix: None,
        });
        let last = self.out.len() - 1;
        &mut self.out[last]
    }

    /// The project root inside the repository (`project.json` → `root`), `""` for the top.
    pub fn root(&self) -> String {
        let root = self.project.and_then(|p| p["root"].as_str()).unwrap_or(".");
        normalise("", root).unwrap_or_default()
    }

    /// The app's language, framework and type.
    pub fn app(&self, field: &str) -> Option<&'a str> {
        self.project?.get("app")?.get(field)?.as_str()
    }
}

/// `path` joined to `base` with `.` and `..` applied, or `None` if it climbs above the top.
pub(crate) fn normalise(base: &str, path: &str) -> Option<String> {
    if path.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = base.split('/').filter(|p| !p.is_empty()).collect();
    for p in path.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

/// `key` in a pointer.
pub(crate) fn tok(key: &str) -> String {
    super::pointer_token(key)
}

/// The array at `v[key]`, or none.
pub(crate) fn items<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Checks a commit's configuration: every file under `.veltrix/` (path from the repository
/// root, `/` between names → bytes). Reads each strictly, validates it against its schema, then
/// runs the semantic rules on the files that are structurally valid.
pub fn check(files: &BTreeMap<String, Vec<u8>>, ctx: &Context<'_>) -> Report {
    let mut findings = Vec::new();
    let mut valid: BTreeMap<&str, Value> = BTreeMap::new();
    for (path, bytes) in files {
        if path.starts_with(".veltrix/ui/") || Kind::of(path).is_none() {
            continue;
        }
        match schema::load(path, bytes) {
            Ok(v) => {
                valid.insert(path, v);
            }
            Err(f) => findings.extend(f),
        }
    }
    let env_name = |p: &str| -> Option<String> {
        (Kind::of(p) == Some(Kind::Environment)).then(|| {
            p.trim_start_matches(".veltrix/environments/")
                .trim_end_matches(".json")
                .to_owned()
        })
    };
    let env_names: Vec<(String, &str)> = files
        .keys()
        .filter_map(|p| env_name(p).map(|n| (n, p.as_str())))
        .collect();
    let mut cx = Cx {
        project: valid.get(PROJECT),
        deps: valid.get(DEPENDENCIES),
        pipeline: valid.get(PIPELINE),
        envs: env_names
            .iter()
            .filter_map(|(n, p)| valid.get(p).map(|v| (n.as_str(), v)))
            .collect(),
        env_names: env_names.iter().map(|(n, _)| n.as_str()).collect(),
        ctx,
        out: Vec::new(),
    };
    general::check(&mut cx, files);
    project::check(&mut cx);
    dependencies::check(&mut cx);
    environments::check(&mut cx);
    pipeline::check(&mut cx);
    findings.extend(cx.out);
    Report {
        findings,
        not_checked: not_checked(ctx, valid.get(DEPENDENCIES)),
    }
}

/// The rules the context can't support.
fn not_checked(ctx: &Context<'_>, deps: Option<&Value>) -> Vec<NotChecked> {
    let mut out = Vec::new();
    let mut skip = |rule: &'static str, reason: &str| {
        out.push(NotChecked {
            rule,
            reason: reason.to_owned(),
        });
    };
    if ctx.repo.is_none() {
        let reason = "The repository's files weren't available.";
        skip(
            "G001",
            &format!("{reason} Symbolic links weren't followed."),
        );
        skip("R006", reason);
        skip("D008", reason);
    }
    match ctx.catalogue {
        None => {
            for r in ["D002", "D003", "D004", "D007", "P022"] {
                skip(r, "No catalogue is installed.");
            }
        }
        Some(c) if c.named.is_none() => {
            let named = deps
                .and_then(|d| d["catalogue_version"].as_str())
                .unwrap_or("named in dependencies.json");
            for r in ["D002", "D003", "D007", "P022"] {
                skip(
                    r,
                    &format!("Catalogue {named} isn't stored on this computer."),
                );
            }
        }
        Some(_) => {}
    }
    if ctx.branches.is_none() {
        skip("P021", "The repository's branches weren't available.");
    }
    out
}

#[cfg(test)]
mod tests;
