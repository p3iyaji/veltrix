//! Resolving facts into a proposed profile (Discovery Spec §7, §8; E14-04, owner decisions
//! 2026-12-10).
//!
//! - **Provenance** comes from where a fact was read: a lock file is `detected` (lock), a
//!   manifest or version file is `detected` (manifest), anything else, or no file, is
//!   `inferred`. A previously confirmed value is `user`. Detectors can't claim more authority
//!   than their source has.
//! - **Precedence** (§8.1): `user` > lock > manifest > `inferred` > `default`. The highest rank
//!   wins; a disagreement at that rank gives **candidates** and no value. A lower-ranked
//!   disagreement lowers `high` confidence to `medium` (§7.2).
//! - **Confirmation** (§7.3): a field needs it when it conflicts, when its confidence is below
//!   `high` and it affects production, or when a value comes from an env example.
//! - **Runtimes** (§8.2): every PHP or Node.js constraint is intersected; an exact pin
//!   (`config.platform.php`, `.nvmrc`, …) wins if it fits. An empty intersection, or a pin
//!   outside it, is a conflict. With the catalogue, the version is selected by E12-05's rules;
//!   without one it stays open, with a note.
//! - **Language and app type** (§8.3): `composer.json` means PHP, `package.json` Node.js; a
//!   Laravel (or other PHP framework) project's `package.json` is frontend tooling, not the
//!   app's language. PHP apps are servers.
//!
//! Every other fact key becomes a field by the generic rules, so packs (E15, E16) add fields
//! without new resolver code.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::detectors::{Confidence, Fact};
use super::index::{Category, Index};
use crate::selection::{self, Sourced, Subject};
use crate::versions::{composer, npm};

/// Where a value comes from, weakest first (§7.1, §8.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Provenance {
    Default,
    Inferred,
    /// Detected in a manifest or version file.
    Manifest,
    /// Detected in a lock file.
    Lock,
    /// Set or confirmed by the user.
    User,
}

impl Provenance {
    /// As the profile states it (§7.1): both detected kinds are `detected`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Inferred => "inferred",
            Self::Manifest | Self::Lock => "detected",
            Self::User => "user",
        }
    }
}

fn rank(c: Confidence) -> u8 {
    match c {
        Confidence::Low => 0,
        Confidence::Medium => 1,
        Confidence::High => 2,
    }
}

fn confidence_str(c: Confidence) -> &'static str {
    match c {
        Confidence::High => "high",
        Confidence::Medium => "medium",
        Confidence::Low => "low",
    }
}

/// Where a fact was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub file: Option<String>,
    pub pointer: Option<String>,
    pub line: Option<usize>,
    pub detector: String,
}

impl Source {
    /// As §17's `because` gives it.
    fn json(&self) -> Value {
        json!({
            "source": { "file": self.file, "pointer": self.pointer, "line": self.line },
            "detector": self.detector,
        })
    }
}

/// One value a field could take.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub value: Value,
    pub provenance: Provenance,
    pub confidence: Confidence,
    pub sources: Vec<Source>,
}

/// A field of the proposed profile.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// `None` when candidates conflict, or nothing decides it.
    pub value: Option<Value>,
    pub provenance: Provenance,
    pub confidence: Confidence,
    pub sources: Vec<Source>,
    /// The values at the deciding rank and below, when there is more than one.
    pub candidates: Vec<Candidate>,
    pub requires_confirmation: bool,
    /// Why confirmation is required.
    pub reasons: Vec<String>,
}

impl Field {
    pub(crate) fn confirm(&mut self, reason: impl Into<String>) {
        self.requires_confirmation = true;
        let r = reason.into();
        if !self.reasons.contains(&r) {
            self.reasons.push(r);
        }
    }

    pub fn json(&self) -> Value {
        json!({
            "value": self.value,
            "provenance": self.provenance.as_str(),
            "confidence": confidence_str(self.confidence),
            "because": self.sources.iter().map(Source::json).collect::<Vec<_>>(),
            "candidates": self.candidates.iter().map(|c| json!({
                "value": c.value,
                "provenance": c.provenance.as_str(),
                "confidence": confidence_str(c.confidence),
                "because": c.sources.iter().map(Source::json).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "requires_confirmation": self.requires_confirmation,
            "reasons": self.reasons,
        })
    }
}

/// The proposed profile.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Profile {
    pub fields: BTreeMap<String, Field>,
    pub notes: Vec<String>,
    /// Warnings with their catalogue codes, from packs (`DISCOVERY_OCTANE_UNSUPPORTED`).
    pub warnings: Vec<(String, String)>,
    /// Proposed changes to the app's own files (trusted proxies, E15-08).
    pub code_changes: Vec<super::proxies::CodeChange>,
}

impl Profile {
    /// The fields that need the user's confirmation (§7.3).
    pub fn requires_confirmation(&self) -> Vec<&str> {
        self.fields
            .iter()
            .filter(|(_, f)| f.requires_confirmation)
            .map(|(k, _)| k.as_str())
            .collect()
    }

    pub fn json(&self) -> Value {
        json!({
            "fields": self.fields.iter().map(|(k, f)| (k.clone(), f.json())).collect::<serde_json::Map<_, _>>(),
            "requires_confirmation": self.requires_confirmation(),
            "notes": self.notes,
        })
    }
}

/// Fields that change what runs in production (§7.3), by prefix.
pub const PRODUCTION_FIELDS: &[&str] = &[
    "app.type",
    "database",
    "services",
    "processes",
    "release_tasks",
    "migrations",
    "web.",
    "build.static_output",
];

fn affects_production(key: &str) -> bool {
    PRODUCTION_FIELDS.iter().any(|p| {
        key == p.trim_end_matches('.') || key.starts_with(p) || key.starts_with(&format!("{p}."))
    })
}

/// What resolution reads.
#[derive(Debug)]
pub struct Input<'a> {
    pub facts: &'a [Fact],
    pub index: &'a Index,
    /// Values the user confirmed in an earlier profile, by field.
    pub previous: &'a BTreeMap<String, Value>,
    /// The catalogue's runtimes (`php`, `node`), when a catalogue is installed.
    pub runtimes: Option<&'a BTreeMap<String, Subject>>,
}

fn provenance(index: &Index, fact: &Fact) -> Provenance {
    // A file outside the project folder (the repository top's lock file, E14-06) is classified
    // by its name.
    let category = fact.file.as_deref().map(|f| {
        index
            .get(f)
            .map_or_else(|| super::index::classify(f), |e| e.category)
    });
    match category {
        Some(Category::Lock) => Provenance::Lock,
        Some(Category::Manifest) => Provenance::Manifest,
        _ => Provenance::Inferred,
    }
}

fn source(f: &Fact) -> Source {
    Source {
        file: f.file.clone(),
        pointer: f.pointer.clone(),
        line: f.line,
        detector: f.detector.clone(),
    }
}

/// The candidates among `facts`, one per distinct value, strongest first.
fn candidates(index: &Index, facts: &[&Fact]) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = Vec::new();
    for f in facts {
        let p = provenance(index, f);
        match out.iter_mut().find(|c| c.value == f.value) {
            Some(c) => {
                c.provenance = c.provenance.max(p);
                if rank(f.confidence) > rank(c.confidence) {
                    c.confidence = f.confidence;
                }
                c.sources.push(source(f));
            }
            None => out.push(Candidate {
                value: f.value.clone(),
                provenance: p,
                confidence: f.confidence,
                sources: vec![source(f)],
            }),
        }
    }
    out.sort_by(|a, b| {
        b.provenance
            .cmp(&a.provenance)
            .then(rank(b.confidence).cmp(&rank(a.confidence)))
    });
    out
}

/// A field from facts by the generic rules (§7, §8.1).
pub fn field(key: &str, index: &Index, facts: &[&Fact], previous: Option<&Value>) -> Field {
    let all = candidates(index, facts);
    if let Some(v) = previous {
        // A confirmed value stands; detected values that differ are shown, not applied
        // (re-discovery proposes them as diffs, E14-07).
        return Field {
            value: Some(v.clone()),
            provenance: Provenance::User,
            confidence: Confidence::High,
            sources: Vec::new(),
            candidates: all.into_iter().filter(|c| c.value != *v).collect(),
            requires_confirmation: false,
            reasons: Vec::new(),
        };
    }
    let mut f = Field {
        value: None,
        provenance: Provenance::Default,
        confidence: Confidence::Low,
        sources: Vec::new(),
        candidates: Vec::new(),
        requires_confirmation: false,
        reasons: Vec::new(),
    };
    let Some(top) = all.first() else {
        return f;
    };
    let at_top: Vec<&Candidate> = all
        .iter()
        .filter(|c| c.provenance == top.provenance)
        .collect();
    f.provenance = top.provenance;
    if at_top.len() > 1 {
        f.candidates = all.clone();
        f.confidence = Confidence::Low;
        f.confirm(format!(
            "{} sources disagree: {}",
            at_top.len(),
            at_top
                .iter()
                .map(|c| c.value.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    } else {
        f.value = Some(top.value.clone());
        f.sources = top.sources.clone();
        f.confidence = top.confidence;
        if all.len() > 1 {
            // A weaker source says otherwise: a minor conflict.
            f.candidates = all.clone();
            if f.confidence == Confidence::High {
                f.confidence = Confidence::Medium;
            }
        }
    }
    if affects_production(key) && f.confidence != Confidence::High {
        f.confirm("it affects production and isn't certain");
    }
    let from_env_example = all.iter().flat_map(|c| &c.sources).any(|s| {
        s.file
            .as_deref()
            .and_then(|p| index.get(p))
            .is_some_and(|e| e.category == Category::EnvExample)
    });
    if from_env_example {
        f.confirm("it comes from an env example and would become a production value");
    }
    f
}

/// Whether `pin` (an exact version or a line) fits `constraint` for runtime `lang`.
fn fits(lang: &str, pin: &str, constraint: &str) -> Option<bool> {
    let line = pin.split(['-', '+']).next()?.split('.').count() < 3;
    if lang == "php" {
        let c = composer::parse(constraint).ok()?;
        if line {
            let l = composer::parse(&format!("{pin}.*")).ok()?;
            Some(!l.to_set().intersect(&c.to_set()).is_empty())
        } else {
            Some(c.matches(&composer::normalize(pin).ok()?))
        }
    } else {
        let r = npm::parse(constraint).ok()?;
        if line {
            Some(npm::intersects(&npm::parse(&format!("{pin}.x")).ok()?, &r))
        } else {
            Some(r.test(&npm::Version::parse(pin).ok()?))
        }
    }
}

/// Whether `constraints` (for runtime `lang`) can all hold together; `None` if one can't be read.
fn satisfiable(lang: &str, constraints: &[&str]) -> Option<bool> {
    if lang == "php" {
        let mut set = composer::Constraint::All.to_set();
        for c in constraints {
            set = set.intersect(&composer::parse(c).ok()?.to_set());
        }
        Some(!set.is_empty())
    } else {
        let mut set: Option<npm::Set> = None;
        for c in constraints {
            let s = npm::parse(c).ok()?.to_set();
            set = Some(match set {
                None => s,
                Some(a) => a.intersect(&s),
            });
        }
        Some(set.is_none_or(|s| !s.is_empty()))
    }
}

/// An exact version a version file or platform setting gives (`v22.11.0` → `22.11.0`), or
/// `None` for aliases such as `lts/*` or `node`.
fn exact(v: &str) -> Option<String> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    (v.starts_with(|c: char| c.is_ascii_digit())
        && v.chars().all(|c| c.is_ascii_digit() || c == '.'))
    .then(|| v.to_owned())
}

/// Runtime `lang`'s constraint, pin and selected version (§8.2).
fn runtime(lang: &str, input: &Input<'_>, by_key: &BTreeMap<&str, Vec<&Fact>>, p: &mut Profile) {
    let label = if lang == "php" { "PHP" } else { "Node.js" };
    let key = |k: &str| format!("runtime.{lang}.{k}");
    let get = |k: &str| by_key.get(key(k).as_str()).cloned().unwrap_or_default();
    let constraints = get("constraint");
    // Pins, strongest first: the platform setting, then version files.
    let mut pins: Vec<&Fact> = get("platform");
    pins.extend(get("version_file"));
    let pins: Vec<(&Fact, String)> = pins
        .into_iter()
        .filter_map(|f| {
            let v = exact(f.value.as_str()?)?;
            Some((f, v))
        })
        .collect();

    // The constraint: every source intersected.
    let texts: Vec<&str> = constraints
        .iter()
        .filter_map(|f| f.value.as_str())
        .collect();
    let mut cf = field(
        &key("constraint"),
        input.index,
        &constraints,
        input.previous.get(&key("constraint")),
    );
    if !texts.is_empty() && cf.provenance != Provenance::User {
        let mut distinct: Vec<&str> = texts.clone();
        distinct.sort_unstable();
        distinct.dedup();
        cf.candidates.clear();
        cf.reasons.clear();
        cf.requires_confirmation = false;
        cf.sources = constraints.iter().map(|f| source(f)).collect();
        cf.provenance = constraints
            .iter()
            .map(|f| provenance(input.index, f))
            .max()
            .unwrap_or(Provenance::Inferred);
        cf.confidence = constraints
            .iter()
            .map(|f| f.confidence)
            .min_by_key(|c| rank(*c))
            .unwrap_or(Confidence::Low);
        match satisfiable(lang, &distinct) {
            Some(true) => cf.value = Some(Value::String(distinct.join(" "))),
            Some(false) => {
                cf.value = None;
                cf.candidates = candidates(input.index, &constraints);
                cf.confirm(format!(
                    "the {label} constraints can't all hold: {}",
                    distinct.join(", ")
                ));
            }
            None => {
                cf.value = None;
                cf.candidates = candidates(input.index, &constraints);
                cf.confirm(format!("a {label} constraint can't be read"));
            }
        }
    }
    let joined = cf.value.as_ref().and_then(Value::as_str).map(str::to_owned);
    if !constraints.is_empty() || cf.provenance == Provenance::User {
        p.fields.insert(key("constraint"), cf);
    }

    // The pin: the strongest that fits the constraint.
    let mut pin_field = None;
    if let Some((f, v)) = pins.first() {
        let pin_facts: Vec<&Fact> = pins.iter().map(|(f, _)| *f).collect();
        let mut pf = field(
            &key("pin"),
            input.index,
            &[f],
            input.previous.get(&key("pin")),
        );
        if pf.provenance != Provenance::User {
            pf.value = Some(Value::String(v.clone()));
            let others: Vec<&String> = pins.iter().map(|(_, v)| v).filter(|o| *o != v).collect();
            if !others.is_empty() {
                pf.candidates = candidates(input.index, &pin_facts);
                if pf.confidence == Confidence::High {
                    pf.confidence = Confidence::Medium;
                }
            }
            if let Some(c) = &joined
                && fits(lang, v, c) == Some(false)
            {
                pf.value = None;
                pf.candidates = candidates(input.index, &pin_facts);
                pf.confirm(format!("{label} {v} doesn't satisfy {c}"));
            }
        }
        pin_field = pf.value.as_ref().and_then(Value::as_str).map(str::to_owned);
        p.fields.insert(key("pin"), pf);
    }

    // The selected version: the catalogue chooses within the constraint, or takes the pin.
    let mut sel = Field {
        value: None,
        provenance: if pin_field.is_some() {
            Provenance::Manifest
        } else {
            Provenance::Default
        },
        confidence: Confidence::High,
        sources: Vec::new(),
        candidates: Vec::new(),
        requires_confirmation: false,
        reasons: Vec::new(),
    };
    if let Some(v) = input.previous.get(&key("selected")) {
        sel.value = Some(v.clone());
        sel.provenance = Provenance::User;
    } else if let Some(subject) = input.runtimes.and_then(|r| r.get(lang)) {
        let request = selection::Request {
            constraints: joined
                .iter()
                .map(|c| Sourced {
                    text: c.clone(),
                    source: key("constraint"),
                })
                .collect(),
            pins: pin_field
                .iter()
                .map(|v| Sourced {
                    text: v.clone(),
                    source: key("pin"),
                })
                .collect(),
            hint: None,
        };
        match selection::select(subject, &request) {
            Ok(s) => {
                sel.value = Some(Value::String(s.line.clone()));
                for w in &s.warnings {
                    if let selection::Warning::EndOfLife { line } = w {
                        sel.confirm(format!("{label} {line} is past end of life"));
                    }
                }
            }
            Err(e) => sel.confirm(format!(
                "the catalogue has no {label} version for this: {e:?}"
            )),
        }
    } else {
        sel.confirm("no catalogue is installed, so no version could be selected");
        p.notes.push(format!(
            "No catalogue is installed: the {label} version isn't selected."
        ));
    }
    p.fields.insert(key("selected"), sel);
}

/// PHP frameworks: their `package.json` is frontend tooling (§8.3).
const PHP_FRAMEWORKS: &[&str] = &["laravel", "php-generic", "symfony"];

/// Resolves `input` into a proposed profile.
pub fn resolve(input: &Input<'_>) -> Profile {
    let mut by_key: BTreeMap<&str, Vec<&Fact>> = BTreeMap::new();
    for f in input.facts {
        by_key.entry(f.fact.as_str()).or_default().push(f);
    }
    let mut p = Profile::default();

    // Language and app type (§8.3).
    let php = input.index.get("composer.json").is_some();
    let node = input.index.get("package.json").is_some();
    let framework = field(
        "framework",
        input.index,
        by_key.get("framework").map_or(&[][..], Vec::as_slice),
        input.previous.get("framework"),
    );
    // A Node.js framework, by §10.3's ordered rules, when no pack's `framework` fact decides
    // (E16-02).
    let node_choice =
        if node && framework.value.is_none() && framework.provenance != Provenance::User {
            super::node::framework(&by_key)
        } else {
            None
        };
    let framework = match &node_choice {
        Some(c) => c.framework.clone(),
        None => framework,
    };
    let php_framework = framework
        .value
        .as_ref()
        .and_then(Value::as_str)
        .is_some_and(|f| PHP_FRAMEWORKS.contains(&f));
    let mut lang = Field {
        value: None,
        provenance: Provenance::Manifest,
        confidence: Confidence::High,
        sources: Vec::new(),
        candidates: Vec::new(),
        requires_confirmation: false,
        reasons: Vec::new(),
    };
    let manifest = |file: &str, value: &str| Candidate {
        value: Value::String(value.to_owned()),
        provenance: Provenance::Manifest,
        confidence: Confidence::High,
        sources: vec![Source {
            file: Some(file.to_owned()),
            pointer: None,
            line: None,
            detector: "resolver".into(),
        }],
    };
    if let Some(v) = input.previous.get("app.language") {
        lang.value = Some(v.clone());
        lang.provenance = Provenance::User;
    } else {
        match (php, node) {
            (true, false) => lang.value = Some(json!("php")),
            (false, true) => lang.value = Some(json!("node")),
            // Both manifests: the framework decides (§8.3 rules 2 and 3).
            (true, true) if php_framework => lang.value = Some(json!("php")),
            (true, true) if framework.value.is_some() => lang.value = Some(json!("node")),
            (true, true) => {
                lang.candidates = vec![
                    manifest("composer.json", "php"),
                    manifest("package.json", "node"),
                ];
                lang.confidence = Confidence::Low;
                lang.confirm("both composer.json and package.json are here, and no framework decides which is the app");
            }
            (false, false) => {
                lang.provenance = Provenance::Default;
                lang.confidence = Confidence::Low;
                lang.confirm("no composer.json or package.json was found");
            }
        }
        if let Some(v) = lang.value.as_ref().and_then(Value::as_str) {
            let file = if v == "php" {
                "composer.json"
            } else {
                "package.json"
            };
            lang.sources = manifest(file, v).sources;
        }
    }
    let language = lang
        .value
        .as_ref()
        .and_then(Value::as_str)
        .map(str::to_owned);
    p.fields.insert("app.language".into(), lang);
    if framework.value.is_some()
        || !framework.candidates.is_empty()
        || framework.requires_confirmation
        || framework.provenance == Provenance::User
    {
        p.fields.insert("framework".into(), framework);
    }
    if language.as_deref() == Some("php") && node {
        p.fields.insert(
            "build.frontend_tooling".into(),
            Field {
                value: Some(json!("node")),
                provenance: Provenance::Manifest,
                confidence: Confidence::High,
                sources: manifest("package.json", "node").sources,
                candidates: Vec::new(),
                requires_confirmation: false,
                reasons: Vec::new(),
            },
        );
    }
    // App type: the packs' facts, or a PHP app's only kind.
    let types = by_key.get("app.type").cloned().unwrap_or_default();
    let mut app_type = field(
        "app.type",
        input.index,
        &types,
        input.previous.get("app.type"),
    );
    if let Some(c) = &node_choice
        && app_type.provenance != Provenance::User
    {
        app_type = c.app_type.clone();
        if let Some(b) = &c.build_script {
            p.fields.insert("build.script".into(), b.clone());
        }
        p.warnings.extend(c.warnings.iter().cloned());
    }
    if language.is_none() {
        p.warnings
            .extend(super::node::unsupported_languages(&by_key, node));
    }
    if app_type.value.is_none()
        && app_type.candidates.is_empty()
        && language.as_deref() == Some("php")
    {
        app_type = Field {
            value: Some(json!("server")),
            provenance: Provenance::Inferred,
            confidence: Confidence::High,
            sources: Vec::new(),
            candidates: Vec::new(),
            requires_confirmation: false,
            reasons: Vec::new(),
        };
    }
    if app_type.value.is_some() || !app_type.candidates.is_empty() || app_type.requires_confirmation
    {
        p.fields.insert("app.type".into(), app_type);
    }

    // Runtimes (§8.2): the app's language, Node.js as frontend tooling, and both while the
    // language is still to be chosen.
    let mut langs = BTreeSet::new();
    if let Some(l) = &language {
        langs.insert(l.clone());
    }
    if php && language.is_none() {
        langs.insert("php".to_owned());
    }
    if node {
        langs.insert("node".to_owned());
    }
    for l in &langs {
        runtime(l, input, &by_key, &mut p);
    }

    // Everything else, by the generic rules.
    for (key, facts) in &by_key {
        if *key == "framework"
            || *key == "app.type"
            || key.starts_with("signal.")
            || (key.starts_with("runtime.php.") || key.starts_with("runtime.node."))
            || p.fields.contains_key(*key)
        {
            continue;
        }
        p.fields.insert(
            (*key).to_owned(),
            field(key, input.index, facts, input.previous.get(*key)),
        );
    }
    // The framework's pack proposes processes and services (E15-02).
    if p.fields.get("framework").and_then(|f| f.value.as_ref()) == Some(&json!("laravel")) {
        super::laravel::propose(&mut p);
        // Trusted proxies and the CSRF rename (E15-08).
        super::proxies::propose(input.index, &mut p);
    }
    // Environment variables and secrets (E15-03).
    super::envvars::propose(input.index, &mut p);
    p
}

#[cfg(test)]
mod tests;
