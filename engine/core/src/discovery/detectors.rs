//! Declarative detectors (Discovery Spec §6; E14-02, owner decisions 2026-12-10).
//!
//! Packs describe what to look for as JSON (`packs/<pack>/detectors/*.json`), embedded in the
//! engine at compile time and checked against `schemas/discovery/v1/detector.schema.json` and
//! by [`Detector::parse`] (patterns anchored and bounded, globs and pointers valid). A detector
//! applies when its `applies_when` holds, then emits facts: a fixed `value` when its `when`
//! holds, or a value read `from` a file.
//!
//! **Matchers** read only files in the [`Index`], within its limits:
//! - `file`: a path or glob exists;
//! - `json` / `toml` / `yaml`: the value at a JSON Pointer exists, equals a value, or (a
//!   string) matches a pattern; as `from`, that value;
//! - `text`: an anchored pattern matches in the first 1 MiB of a file; as `from`, the first
//!   capture;
//! - `lock`: a lock-file parser (E14-03) finds a package; as `from`, its resolved version;
//! - `env_example`: a variable is named in an env example file; as `from`, its example value;
//! - `any` / `all` / `not`.
//!
//! Each fact records where it came from (file, pointer, line), the detector, and the
//! confidence. A detector that runs past its time, or a file that can't be read, adds a note
//! rather than stopping discovery.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{Duration, Instant};

use globset::GlobBuilder;
use regex::{Regex, RegexBuilder};
use serde::Deserialize;
use serde_json::{Value, json};

use super::index::{Category, Index};
use super::{env, formats, yaml};

/// The detector schema.
pub const SCHEMA: &str = include_str!("../../../../schemas/discovery/v1/detector.schema.json");

/// Every detector shipped with the engine: (path, JSON).
pub const BUILT_IN: &[(&str, &str)] = &[
    (
        "packs/core/detectors/node-runtime.json",
        include_str!("../../../../packs/core/detectors/node-runtime.json"),
    ),
    (
        "packs/core/detectors/php-runtime.json",
        include_str!("../../../../packs/core/detectors/php-runtime.json"),
    ),
    (
        "packs/core/detectors/unsupported.json",
        include_str!("../../../../packs/core/detectors/unsupported.json"),
    ),
    (
        "packs/laravel/detectors/extensions.json",
        include_str!("../../../../packs/laravel/detectors/extensions.json"),
    ),
    (
        "packs/laravel/detectors/framework.json",
        include_str!("../../../../packs/laravel/detectors/framework.json"),
    ),
    (
        "packs/laravel/detectors/frontend.json",
        include_str!("../../../../packs/laravel/detectors/frontend.json"),
    ),
    (
        "packs/laravel/detectors/http.json",
        include_str!("../../../../packs/laravel/detectors/http.json"),
    ),
    (
        "packs/laravel/detectors/processes.json",
        include_str!("../../../../packs/laravel/detectors/processes.json"),
    ),
    (
        "packs/laravel/detectors/quality.json",
        include_str!("../../../../packs/laravel/detectors/quality.json"),
    ),
    (
        "packs/laravel/detectors/runtime.json",
        include_str!("../../../../packs/laravel/detectors/runtime.json"),
    ),
    (
        "packs/laravel/detectors/services.json",
        include_str!("../../../../packs/laravel/detectors/services.json"),
    ),
    (
        "packs/nodejs/detectors/backend.json",
        include_str!("../../../../packs/nodejs/detectors/backend.json"),
    ),
    (
        "packs/nodejs/detectors/framework.json",
        include_str!("../../../../packs/nodejs/detectors/framework.json"),
    ),
    (
        "packs/nodejs/detectors/quality.json",
        include_str!("../../../../packs/nodejs/detectors/quality.json"),
    ),
];

/// How long one detector may take (§4).
pub const DETECTOR_TIME: Duration = Duration::from_secs(10);
/// How much of a file the `text` matcher reads (§6.1).
pub const TEXT_LIMIT: usize = 1 << 20;
/// Longest pattern a detector may use.
pub const MAX_PATTERN: usize = 500;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Detector {
    /// For editors; ignored.
    #[serde(default, rename = "$schema")]
    pub schema: Option<String>,
    pub id: String,
    pub version: String,
    pub pack: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub applies_when: Option<Matcher>,
    pub facts: Vec<FactRule>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactRule {
    pub fact: String,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub from: Option<Matcher>,
    #[serde(default)]
    pub when: Option<Matcher>,
    pub confidence: Confidence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    High,
    Medium,
    Low,
}

impl Confidence {
    fn as_str(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValueAt {
    pub file: String,
    pub pointer: String,
    #[serde(default)]
    pub exists: Option<bool>,
    #[serde(default)]
    pub equals: Option<Value>,
    #[serde(default)]
    pub matches: Option<String>,
    /// An anchored pattern: the value is the sorted list of the keys of the object at
    /// `pointer` that match it, each its first capture if it has one (`^ext-(.+)$` → `intl`);
    /// no match, no value (E15-01).
    #[serde(default)]
    pub keys: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextMatch {
    pub file: String,
    pub pattern: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockQuery {
    pub parser: String,
    pub package: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvQuery {
    pub name: String,
    /// One file; by default every env example file in the index.
    #[serde(default)]
    pub file: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Matcher {
    File(String),
    Json(ValueAt),
    Toml(ValueAt),
    Yaml(ValueAt),
    Text(TextMatch),
    Lock(LockQuery),
    EnvExample(EnvQuery),
    Any(Vec<Matcher>),
    All(Vec<Matcher>),
    Not(Box<Matcher>),
}

/// What a lock-file parser found (E14-03).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockHit {
    pub version: String,
    pub file: String,
    pub line: Option<usize>,
    /// For list queries (`composer_lock` `ext-*`, E15-01): the values, given as the fact's
    /// value instead of `version`.
    pub list: Option<Vec<String>>,
}

/// Lock-file parsers, by name (`composer_lock`, `npm_lock`, …).
pub trait LockParsers {
    /// Whether this parser exists.
    fn has(&self, parser: &str) -> bool;
    /// `package` as the lock files in `index` resolve it: `Ok(None)` if they don't have it,
    /// `Err` if a lock file couldn't be read (the run notes it).
    fn query(&self, index: &Index, parser: &str, package: &str) -> Result<Option<LockHit>, String>;
    /// What a re-run compares to know whether `parser`'s input changed (E14-07): a hash of
    /// the lock file and manifest it would read. Empty when there's nothing to compare.
    fn fingerprint(&self, _index: &Index, _parser: &str) -> String {
        String::new()
    }
}

/// No lock-file parsers: every `lock` query finds nothing, and the run notes it (until E14-03).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoLockParsers;

impl LockParsers for NoLockParsers {
    fn has(&self, _: &str) -> bool {
        false
    }
    fn query(&self, _: &Index, _: &str, _: &str) -> Result<Option<LockHit>, String> {
        Ok(None)
    }
}

/// A fact (§6.3).
#[derive(Debug, Clone, PartialEq)]
pub struct Fact {
    pub fact: String,
    pub value: Value,
    pub file: Option<String>,
    pub pointer: Option<String>,
    pub line: Option<usize>,
    /// `id@version`.
    pub detector: String,
    pub confidence: Confidence,
}

impl Fact {
    /// A fact as [`Fact::json`] wrote it.
    pub fn from_json(v: &Value) -> Option<Self> {
        let confidence = match v["confidence"].as_str()? {
            "high" => Confidence::High,
            "medium" => Confidence::Medium,
            "low" => Confidence::Low,
            _ => return None,
        };
        let src = &v["source"];
        Some(Self {
            fact: v["fact"].as_str()?.to_owned(),
            value: v["value"].clone(),
            file: src["file"].as_str().map(str::to_owned),
            pointer: src["pointer"].as_str().map(str::to_owned),
            line: src["line"].as_u64().map(|l| l as usize),
            detector: v["detector"].as_str()?.to_owned(),
            confidence,
        })
    }

    pub fn json(&self) -> Value {
        let source = self.file.as_ref().map(|f| {
            let mut s = json!({ "file": f });
            if let Some(p) = &self.pointer {
                s["pointer"] = json!(p);
            }
            if let Some(l) = self.line {
                s["line"] = json!(l);
            }
            s
        });
        json!({
            "fact": self.fact,
            "value": self.value,
            "source": source,
            "detector": self.detector,
            "confidence": self.confidence.as_str(),
        })
    }
}

/// Something a run couldn't do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub detector: String,
    pub message: String,
}

/// What the detectors found.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Found {
    pub facts: Vec<Fact>,
    pub notes: Vec<Note>,
}

fn valid_pointer(p: &str) -> bool {
    p.is_empty()
        || (p.starts_with('/') && !p.contains("~2") && {
            let mut ok = true;
            let b = p.as_bytes();
            for (i, c) in b.iter().enumerate() {
                if *c == b'~' && !matches!(b.get(i + 1), Some(b'0' | b'1')) {
                    ok = false;
                }
            }
            ok
        })
}

/// A pattern as a detector may use it: anchored (`^…`, optionally after inline flags such as
/// `(?m)`), at most [`MAX_PATTERN`] characters, compiled with a size limit. Rust's `regex`
/// is linear-time, so no pattern can backtrack catastrophically.
pub fn pattern(p: &str) -> Result<Regex, String> {
    if p.len() > MAX_PATTERN {
        return Err(format!(
            "the pattern is longer than {MAX_PATTERN} characters"
        ));
    }
    let mut rest = p;
    while let Some(r) = rest.strip_prefix("(?") {
        let Some(end) = r.find(')') else { break };
        if !r[..end]
            .chars()
            .all(|c| matches!(c, 'i' | 'm' | 's' | 'x' | 'U' | '-'))
        {
            break;
        }
        rest = &r[end + 1..];
    }
    if !rest.starts_with('^') {
        return Err(format!("the pattern `{p}` must be anchored with ^"));
    }
    RegexBuilder::new(p)
        .size_limit(1 << 20)
        .dfa_size_limit(1 << 20)
        .build()
        .map_err(|e| e.to_string())
}

fn check(m: &Matcher, errs: &mut Vec<String>, at: &str) {
    let path_ok =
        |f: &str| !f.is_empty() && !f.starts_with('/') && !f.split('/').any(|p| p == "..");
    match m {
        Matcher::File(f) => {
            if !path_ok(f) {
                errs.push(format!(
                    "{at}: `{f}` must be a relative path inside the project"
                ));
            } else if let Err(e) = GlobBuilder::new(f).literal_separator(true).build() {
                errs.push(format!("{at}: `{f}`: {e}"));
            }
        }
        Matcher::Json(v) | Matcher::Toml(v) | Matcher::Yaml(v) => {
            if !path_ok(&v.file) {
                errs.push(format!(
                    "{at}: `{}` must be a relative path inside the project",
                    v.file
                ));
            }
            if !valid_pointer(&v.pointer) {
                errs.push(format!("{at}: `{}` isn't a JSON Pointer", v.pointer));
            }
            if let Some(p) = &v.matches
                && let Err(e) = pattern(p)
            {
                errs.push(format!("{at}: {e}"));
            }
            if let Some(p) = &v.keys
                && let Err(e) = pattern(p)
            {
                errs.push(format!("{at}: {e}"));
            }
        }
        Matcher::Text(t) => {
            if !path_ok(&t.file) {
                errs.push(format!(
                    "{at}: `{}` must be a relative path inside the project",
                    t.file
                ));
            }
            if let Err(e) = pattern(&t.pattern) {
                errs.push(format!("{at}: {e}"));
            }
        }
        Matcher::Lock(_) | Matcher::EnvExample(_) => {}
        Matcher::Any(ms) | Matcher::All(ms) => {
            if ms.is_empty() {
                errs.push(format!("{at}: an empty combinator"));
            }
            for (i, m) in ms.iter().enumerate() {
                check(m, errs, &format!("{at}/{i}"));
            }
        }
        Matcher::Not(m) => check(m, errs, &format!("{at}/not")),
    }
}

impl Detector {
    /// Reads and checks a detector: its schema, then what the schema can't say.
    pub fn parse(text: &str) -> Result<Self, Vec<String>> {
        let raw: Value = serde_json::from_str(text).map_err(|e| vec![e.to_string()])?;
        let schema: Value = serde_json::from_str(SCHEMA).map_err(|e| vec![e.to_string()])?;
        let problems: Vec<String> = crate::validate::validate(&schema, &schema, &raw)
            .into_iter()
            .map(|v| {
                format!(
                    "{} {}",
                    if v.path.is_empty() { "/" } else { &v.path },
                    v.message
                )
            })
            .collect();
        if !problems.is_empty() {
            return Err(problems);
        }
        let d: Self = serde_json::from_value(raw).map_err(|e| vec![e.to_string()])?;
        let mut errs = Vec::new();
        if !d.id.starts_with(&format!("{}.", d.pack)) {
            errs.push(format!(
                "the id `{}` must start with the pack, `{}.`",
                d.id, d.pack
            ));
        }
        if let Some(m) = &d.applies_when {
            check(m, &mut errs, "/applies_when");
        }
        for (i, f) in d.facts.iter().enumerate() {
            let at = format!("/facts/{i}");
            if f.value.is_some() == f.from.is_some() {
                errs.push(format!("{at}: give exactly one of `value` and `from`"));
            }
            if f.value.is_some() && f.when.is_none() {
                errs.push(format!("{at}: a fixed `value` needs a `when`"));
            }
            if let Some(m) = &f.from {
                if matches!(
                    m,
                    Matcher::Any(_) | Matcher::All(_) | Matcher::Not(_) | Matcher::File(_)
                ) {
                    errs.push(format!("{at}/from: reads a value only from json, toml, yaml, text, lock or env_example"));
                }
                check(m, &mut errs, &format!("{at}/from"));
            }
            if let Some(m) = &f.when {
                check(m, &mut errs, &format!("{at}/when"));
            }
        }
        if errs.is_empty() { Ok(d) } else { Err(errs) }
    }

    /// `id@version`.
    pub fn name(&self) -> String {
        format!("{}@{}", self.id, self.version)
    }
}

/// The built-in detectors, read and checked.
pub fn built_in() -> Result<Vec<Detector>, String> {
    BUILT_IN
        .iter()
        .map(|(path, text)| Detector::parse(text).map_err(|e| format!("{path}: {}", e.join("; "))))
        .collect()
}

/// A parsed file, as a matcher sees it.
#[derive(Debug, Clone)]
enum Doc {
    Value {
        value: Value,
        lines: Option<BTreeMap<String, usize>>,
    },
    Text(String),
}

/// Where a matcher matched, and the value it read.
#[derive(Debug, Clone, PartialEq)]
struct Hit {
    file: Option<String>,
    pointer: Option<String>,
    line: Option<usize>,
    value: Value,
}

impl Hit {
    fn bare() -> Self {
        Self {
            file: None,
            pointer: None,
            line: None,
            value: Value::Null,
        }
    }
}

/// One run of the detectors over an index.
struct Run<'a> {
    index: &'a Index,
    locks: &'a dyn LockParsers,
    /// Parsed files by (format, path); `Err` notes why a file couldn't be read.
    docs: HashMap<(&'static str, String), Result<Doc, String>>,
    notes: Vec<Note>,
    detector: String,
    deadline: Instant,
}

impl Run<'_> {
    fn note(&mut self, message: String) {
        let n = Note {
            detector: self.detector.clone(),
            message,
        };
        if !self.notes.contains(&n) {
            self.notes.push(n);
        }
    }

    fn doc(&mut self, format: &'static str, path: &str) -> Option<Doc> {
        let key = (format, path.to_owned());
        if !self.docs.contains_key(&key) {
            let parsed = match self.index.get(path) {
                None => Err(String::new()),
                Some(e) if e.too_large => Err(format!("`{path}` is too large to read")),
                Some(_) => match self.index.read(path) {
                    None => Err(format!("`{path}` couldn't be read")),
                    Some(bytes) => parse(format, &bytes)
                        .map_err(|e| format!("`{path}` couldn't be read as {format}: {e}")),
                },
            };
            self.docs.insert(key.clone(), parsed);
        }
        match self.docs.get(&key) {
            Some(Ok(d)) => Some(d.clone()),
            Some(Err(e)) if !e.is_empty() => {
                let e = e.clone();
                self.note(e);
                None
            }
            _ => None,
        }
    }

    /// Evaluates `m`: where it matched, or `None`.
    fn eval(&mut self, m: &Matcher) -> Option<Hit> {
        if Instant::now() >= self.deadline {
            return None;
        }
        match m {
            Matcher::File(f) => {
                if self.index.get(f).is_some() {
                    return Some(Hit {
                        file: Some(f.clone()),
                        ..Hit::bare()
                    });
                }
                let glob = GlobBuilder::new(f)
                    .literal_separator(true)
                    .build()
                    .ok()?
                    .compile_matcher();
                self.index
                    .entries
                    .iter()
                    .find(|e| glob.is_match(&e.path))
                    .map(|e| Hit {
                        file: Some(e.path.clone()),
                        ..Hit::bare()
                    })
            }
            Matcher::Json(v) => self.value_at("json", v),
            Matcher::Toml(v) => self.value_at("toml", v),
            Matcher::Yaml(v) => self.value_at("yaml", v),
            Matcher::Text(t) => {
                let Some(Doc::Text(text)) = self.doc("text", &t.file) else {
                    return None;
                };
                let re = pattern(&t.pattern).ok()?;
                let caps = re.captures(&text)?;
                let m = caps.get(1).or_else(|| caps.get(0))?;
                let line = text[..m.start()].matches('\n').count() + 1;
                Some(Hit {
                    file: Some(t.file.clone()),
                    pointer: None,
                    line: Some(line),
                    value: Value::String(m.as_str().to_owned()),
                })
            }
            Matcher::Lock(q) => {
                if !self.locks.has(&q.parser) {
                    self.note(format!(
                        "the {} lock-file parser isn't available yet",
                        q.parser
                    ));
                    return None;
                }
                match self.locks.query(self.index, &q.parser, &q.package) {
                    Ok(found) => found.map(|h| Hit {
                        file: Some(h.file),
                        pointer: None,
                        line: h.line,
                        value: h.list.map_or(Value::String(h.version), Value::from),
                    }),
                    Err(e) => {
                        self.note(e);
                        None
                    }
                }
            }
            Matcher::EnvExample(q) => {
                let files: Vec<String> = match &q.file {
                    Some(f) => vec![f.clone()],
                    None => self
                        .index
                        .entries
                        .iter()
                        .filter(|e| e.category == Category::EnvExample)
                        .map(|e| e.path.clone())
                        .collect(),
                };
                for f in files {
                    // Only example files: a real `.env` keeps its values to itself.
                    if self
                        .index
                        .get(&f)
                        .is_none_or(|e| e.category != Category::EnvExample)
                    {
                        continue;
                    }
                    let Some(Doc::Text(text)) = self.doc("text", &f) else {
                        continue;
                    };
                    if let Some(v) = env::parse(&text, false)
                        .into_iter()
                        .find(|v| v.name == q.name)
                    {
                        return Some(Hit {
                            file: Some(f),
                            pointer: None,
                            line: Some(v.line),
                            value: Value::String(v.value.unwrap_or_default()),
                        });
                    }
                }
                None
            }
            Matcher::Any(ms) => ms.iter().find_map(|m| self.eval(m)),
            Matcher::All(ms) => {
                let mut first = None;
                for m in ms {
                    let h = self.eval(m)?;
                    first.get_or_insert(h);
                }
                first
            }
            Matcher::Not(m) => match self.eval(m) {
                Some(_) => None,
                None => Some(Hit::bare()),
            },
        }
    }

    fn value_at(&mut self, format: &'static str, v: &ValueAt) -> Option<Hit> {
        let Some(Doc::Value { value, lines }) = self.doc(format, &v.file) else {
            return None;
        };
        let found = value.pointer(&v.pointer);
        // The keys that match, as a sorted list.
        let listed = match &v.keys {
            Some(p) => {
                let re = pattern(p).ok()?;
                let mut keys: Vec<String> = found?
                    .as_object()?
                    .keys()
                    .filter_map(|k| {
                        let c = re.captures(k)?;
                        Some(c.get(1).or_else(|| c.get(0))?.as_str().to_owned())
                    })
                    .collect();
                if keys.is_empty() {
                    return None;
                }
                keys.sort();
                keys.dedup();
                Some(Value::from(keys))
            }
            None => None,
        };
        let ok = match (found, v.exists, &v.equals, &v.matches) {
            (None, Some(false), _, _) => true,
            (None, _, _, _) => false,
            (Some(_), Some(false), _, _) => false,
            (Some(x), _, Some(want), _) => x == want,
            (Some(x), _, _, Some(p)) => x
                .as_str()
                .is_some_and(|s| pattern(p).is_ok_and(|re| re.is_match(s))),
            (Some(_), _, _, _) => true,
        };
        if !ok {
            return None;
        }
        let line = match (format, &lines) {
            ("yaml", Some(l)) => l.get(&v.pointer).copied(),
            ("json", _) => self
                .index
                .read(&v.file)
                .and_then(|b| formats::json_line(&b, &v.pointer)),
            _ => None,
        };
        Some(Hit {
            file: Some(v.file.clone()),
            pointer: Some(v.pointer.clone()),
            line,
            value: listed.unwrap_or_else(|| found.cloned().unwrap_or(Value::Null)),
        })
    }
}

fn parse(format: &str, bytes: &[u8]) -> Result<Doc, String> {
    match format {
        "json" => formats::json(bytes).map(|value| Doc::Value { value, lines: None }),
        "toml" => {
            let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
            formats::toml(text).map(|value| Doc::Value { value, lines: None })
        }
        "yaml" => {
            let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
            yaml::parse(text).map(|p| Doc::Value {
                value: p.value,
                lines: Some(p.lines),
            })
        }
        _ => {
            let cut = &bytes[..bytes.len().min(TEXT_LIMIT)];
            Ok(Doc::Text(String::from_utf8_lossy(cut).into_owned()))
        }
    }
}

/// Runs `detectors` over `index`, each within [`DETECTOR_TIME`] (`time` in tests).
pub fn run(
    index: &Index,
    detectors: &[Detector],
    locks: &dyn LockParsers,
    time: Duration,
) -> Found {
    run_incremental(index, detectors, locks, time, &BTreeMap::new()).0
}

/// What a detector found in one run, and what its input was (E14-07).
#[derive(Debug, Clone, PartialEq)]
pub struct Cached {
    /// A hash of every file the detector reads (and of lock parsers' inputs).
    pub fingerprint: String,
    pub facts: Vec<Fact>,
    pub notes: Vec<String>,
}

impl Cached {
    pub fn json(&self) -> Value {
        json!({
            "fingerprint": self.fingerprint,
            "facts": self.facts.iter().map(Fact::json).collect::<Vec<_>>(),
            "notes": self.notes,
        })
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            fingerprint: v["fingerprint"].as_str()?.to_owned(),
            facts: v["facts"]
                .as_array()?
                .iter()
                .map(Fact::from_json)
                .collect::<Option<_>>()?,
            notes: v["notes"]
                .as_array()?
                .iter()
                .filter_map(|n| n.as_str().map(str::to_owned))
                .collect(),
        })
    }
}

/// The files `m` reads (paths and globs expanded against `index`), and the lock parsers it asks.
fn inputs(
    m: &Matcher,
    index: &Index,
    files: &mut BTreeSet<String>,
    parsers: &mut BTreeSet<String>,
) {
    match m {
        Matcher::File(f) => {
            files.insert(f.clone());
            if let Ok(g) = GlobBuilder::new(f).literal_separator(true).build() {
                let g = g.compile_matcher();
                files.extend(
                    index
                        .entries
                        .iter()
                        .filter(|e| g.is_match(&e.path))
                        .map(|e| e.path.clone()),
                );
            }
        }
        Matcher::Json(v) | Matcher::Toml(v) | Matcher::Yaml(v) => {
            files.insert(v.file.clone());
        }
        Matcher::Text(t) => {
            files.insert(t.file.clone());
        }
        Matcher::Lock(q) => {
            parsers.insert(q.parser.clone());
        }
        Matcher::EnvExample(q) => match &q.file {
            Some(f) => {
                files.insert(f.clone());
            }
            None => files.extend(
                index
                    .entries
                    .iter()
                    .filter(|e| e.category == Category::EnvExample)
                    .map(|e| e.path.clone()),
            ),
        },
        Matcher::Any(ms) | Matcher::All(ms) => {
            for m in ms {
                inputs(m, index, files, parsers);
            }
        }
        Matcher::Not(m) => inputs(m, index, files, parsers),
    }
}

/// A hash of what `d` reads in `index`: each file's path and content (or that it's missing or
/// too large), and each lock parser's input.
pub fn fingerprint(d: &Detector, index: &Index, locks: &dyn LockParsers) -> String {
    use sha2::Digest;
    let mut files = BTreeSet::new();
    let mut parsers = BTreeSet::new();
    let rules = d.applies_when.iter().chain(
        d.facts
            .iter()
            .flat_map(|f| f.when.iter().chain(f.from.iter())),
    );
    for m in rules {
        inputs(m, index, &mut files, &mut parsers);
    }
    let mut h = sha2::Sha256::new();
    h.update(d.name().as_bytes());
    for f in &files {
        h.update(b"\0file\0");
        h.update(f.as_bytes());
        h.update(b"\0");
        match index.get(f) {
            None => h.update(b"missing"),
            Some(e) if e.too_large => h.update(format!("too_large:{}", e.size).as_bytes()),
            Some(_) => match index.read(f) {
                Some(bytes) => h.update(sha2::Sha256::digest(&bytes)),
                None => h.update(b"unreadable"),
            },
        }
    }
    for p in &parsers {
        h.update(b"\0lock\0");
        h.update(p.as_bytes());
        h.update(locks.fingerprint(index, p).as_bytes());
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Runs `detectors`, reusing what `previous` holds for a detector whose input hasn't changed
/// (Discovery Spec §16: only detectors whose input files changed are re-run). Returns what was
/// found and what to keep for the next run.
pub fn run_incremental(
    index: &Index,
    detectors: &[Detector],
    locks: &dyn LockParsers,
    time: Duration,
    previous: &BTreeMap<String, Cached>,
) -> (Found, BTreeMap<String, Cached>) {
    let mut r = Run {
        index,
        locks,
        docs: HashMap::new(),
        notes: Vec::new(),
        detector: String::new(),
        deadline: Instant::now(),
    };
    let mut found = Found::default();
    let mut cache = BTreeMap::new();
    for d in detectors {
        let name = d.name();
        let fp = fingerprint(d, index, locks);
        let this = match previous.get(&name) {
            Some(c) if c.fingerprint == fp => c.clone(),
            _ => {
                r.detector.clone_from(&name);
                r.deadline = Instant::now() + time;
                let before = r.notes.len();
                let facts = run_one(&mut r, d, time);
                let notes = r.notes.drain(before..).map(|n| n.message).collect();
                Cached {
                    fingerprint: fp,
                    facts,
                    notes,
                }
            }
        };
        found.facts.extend(this.facts.iter().cloned());
        found.notes.extend(this.notes.iter().map(|m| Note {
            detector: name.clone(),
            message: m.clone(),
        }));
        cache.insert(name, this);
    }
    (found, cache)
}

/// One detector's facts.
fn run_one(r: &mut Run<'_>, d: &Detector, time: Duration) -> Vec<Fact> {
    let mut facts = Vec::new();
    if let Some(gate) = &d.applies_when
        && r.eval(gate).is_none()
    {
        return facts;
    }
    for rule in &d.facts {
        if Instant::now() >= r.deadline {
            r.note(format!(
                "stopped after {} s; its remaining facts are missing",
                time.as_secs()
            ));
            break;
        }
        let when = match &rule.when {
            None => Some(Hit::bare()),
            Some(m) => r.eval(m),
        };
        let Some(when) = when else { continue };
        let hit = match (&rule.value, &rule.from) {
            (Some(v), _) => Some(Hit {
                value: v.clone(),
                ..when
            }),
            (None, Some(m)) => r.eval(m),
            (None, None) => None,
        };
        if let Some(h) = hit {
            facts.push(Fact {
                fact: rule.fact.clone(),
                value: h.value,
                file: h.file,
                pointer: h.pointer,
                line: h.line,
                detector: d.name(),
                confidence: rule.confidence,
            });
        }
    }
    facts
}

#[cfg(test)]
mod tests;
