//! Validating `.veltrix/` files against their schemas (Config Spec §6, §7, §10; E13-02).
//!
//! The schemas in `schemas/veltrix/v1` are embedded and checked with the engine's own
//! validator (owner decisions 2026-12-09: it supports `unevaluatedProperties`, and the schemas'
//! patterns avoid lookahead), the same files Ajv checks in CI.
//!
//! - **Which schema** follows from the path: `project.json`, `dependencies.json`,
//!   `pipeline.json`, `environments/<name>.json`, `templates.lock`.
//! - **G002:** a `schema_version` newer than this engine reads is reported on its own, saying a
//!   newer VELTRIX is needed, rather than as a list of unknown fields.
//! - **Structural errors** become findings with rule `S:<keyword>` and a plain message; an
//!   unknown field suggests the closest allowed name (§7).

use serde_json::Value;

use super::{Finding, strict_json};
use crate::validate::{self, Violation};

/// The `schema_version` this engine reads, for every file type.
pub const SCHEMA_VERSION: u64 = 1;

const SCHEMAS: &[(&str, &str)] = &[
    (
        "common.schema.json",
        include_str!("../../../../schemas/veltrix/v1/common.schema.json"),
    ),
    (
        "project.schema.json",
        include_str!("../../../../schemas/veltrix/v1/project.schema.json"),
    ),
    (
        "dependencies.schema.json",
        include_str!("../../../../schemas/veltrix/v1/dependencies.schema.json"),
    ),
    (
        "pipeline.schema.json",
        include_str!("../../../../schemas/veltrix/v1/pipeline.schema.json"),
    ),
    (
        "environment.schema.json",
        include_str!("../../../../schemas/veltrix/v1/environment.schema.json"),
    ),
    (
        "templates-lock.schema.json",
        include_str!("../../../../schemas/veltrix/v1/templates-lock.schema.json"),
    ),
];

fn schemas() -> &'static [(&'static str, Value)] {
    static PARSED: std::sync::OnceLock<Vec<(&'static str, Value)>> = std::sync::OnceLock::new();
    PARSED.get_or_init(|| {
        SCHEMAS
            .iter()
            .map(|(n, t)| (*n, serde_json::from_str(t).unwrap_or(Value::Bool(false))))
            .collect()
    })
}

/// The kinds of `.veltrix/` file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Project,
    Dependencies,
    Pipeline,
    Environment,
    TemplatesLock,
}

impl Kind {
    /// The kind of the file at `path` (relative to the project, `/` between names, such as
    /// `.veltrix/environments/production.json`), if it is a configuration file.
    pub fn of(path: &str) -> Option<Self> {
        let rest = path.strip_prefix(".veltrix/")?;
        Some(match rest {
            "project.json" => Self::Project,
            "dependencies.json" => Self::Dependencies,
            "pipeline.json" => Self::Pipeline,
            "templates.lock" => Self::TemplatesLock,
            r => {
                let name = r.strip_prefix("environments/")?.strip_suffix(".json")?;
                if name.is_empty() || name.contains('/') {
                    return None;
                }
                Self::Environment
            }
        })
    }

    fn schema(self) -> &'static str {
        match self {
            Self::Project => "project.schema.json",
            Self::Dependencies => "dependencies.schema.json",
            Self::Pipeline => "pipeline.schema.json",
            Self::Environment => "environment.schema.json",
            Self::TemplatesLock => "templates-lock.schema.json",
        }
    }
}

/// Reads and validates the configuration file at `path` (Config Spec §3.1, §6.1 G002, §10):
/// its value if it is valid, else every finding.
pub fn load(path: &str, bytes: &[u8]) -> Result<Value, Vec<Finding>> {
    let value = strict_json::parse(path, bytes).map_err(|f| vec![*f])?;
    let findings = validate(path, &value);
    if findings.is_empty() {
        Ok(value)
    } else {
        Err(findings)
    }
}

/// Validates `value`, the contents of the configuration file at `path`, against its schema.
/// A path that isn't a configuration file gives one finding.
pub fn validate(path: &str, value: &Value) -> Vec<Finding> {
    let Some(kind) = Kind::of(path) else {
        return vec![Finding::error(
            path,
            "",
            "S:file",
            "config.unknown_file",
            "This isn't a VELTRIX configuration file.",
        )];
    };
    if let Some(n) = value.get("schema_version").and_then(Value::as_u64)
        && n > SCHEMA_VERSION
    {
        return vec![Finding::error(
            path,
            "/schema_version",
            "G002",
            "config.schema_too_new",
            format!(
                "This file uses schema version {n}, written by a newer VELTRIX. This version reads up to {SCHEMA_VERSION}: update VELTRIX to use it."
            ),
        )];
    }
    let all = schemas();
    let docs: Vec<(&str, &Value)> = all.iter().map(|(n, v)| (*n, v)).collect();
    let schema = all
        .iter()
        .find(|(n, _)| *n == kind.schema())
        .map_or(&Value::Null, |(_, v)| v);
    let mut findings: Vec<Finding> = validate::validate_in(&docs, schema, value)
        .into_iter()
        .map(|v| finding(path, &v))
        .collect();
    // One finding per place and rule: alternatives that all fail say the same thing.
    findings.dedup_by(|a, b| a.pointer == b.pointer && a.rule == b.rule && a.message == b.message);
    findings
}

/// The last token of a pointer, unescaped: the field or index it names.
fn last_token(pointer: &str) -> String {
    pointer
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .replace("~1", "/")
        .replace("~0", "~")
}

/// A violation as a finding, in plain language.
fn finding(path: &str, v: &Violation) -> Finding {
    let keyword = if v.keyword.is_empty() {
        "schema"
    } else {
        v.keyword.as_str()
    };
    let field = last_token(&v.path);
    let message = match keyword {
        "additionalProperties" | "unevaluatedProperties" => {
            let mut m = format!("Unknown field `{field}`.");
            if let Some(near) = closest(&field, &v.allowed) {
                m.push_str(&format!(" Did you mean `{near}`?"));
            }
            m
        }
        "required" => format!("`{field}` is required."),
        _ if v.path.is_empty() => format!("The file {}.", v.message),
        _ => format!("`{field}` {}.", v.message),
    };
    let mut f = Finding::error(
        path,
        v.path.clone(),
        &format!("S:{keyword}"),
        "config.schema",
        message,
    );
    if matches!(keyword, "additionalProperties" | "unevaluatedProperties")
        && let Some(near) = closest(&field, &v.allowed)
    {
        // Renaming is unambiguous when one allowed name is clearly meant.
        f.fix = Some(serde_json::json!({ "kind": "rename", "pointer": v.path, "to": near }));
    }
    f
}

/// The allowed name closest to `name`, if it is close enough to be a typo: at most 2 edits,
/// and fewer than a third of its length.
fn closest(name: &str, allowed: &[String]) -> Option<String> {
    allowed
        .iter()
        .map(|a| (edits(name, a), a))
        .filter(|(d, a)| *d <= 2 && *d * 3 < a.chars().count().max(name.chars().count()))
        .min_by_key(|(d, a)| (*d, (*a).clone()))
        .map(|(_, a)| a.clone())
}

/// Levenshtein distance between `a` and `b`, by characters.
fn edits(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != *cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests;
