//! `.veltrix/` configuration files (Configuration Schemas Specification; E13).
//!
//! - [`strict_json`]: reading a file strictly (§3.1; E13-01).
//! - [`schema`]: validating it against its schema (§6, §7, §10; E13-02).
//! - [`rules`]: the semantic rules across a commit's files, and [`rules::check`], which runs
//!   everything (§6; E13-03).
//! - [`versions`] and [`write`]: schema versions, upgrades, and writing files canonically
//!   (§3.9, §4; E13-04).
//! - [`drift`]: the configuration hash, the snapshot cache, and checking the working folder
//!   (§3.8; Engine Spec §9.2; E13-05).
//! - [`sensitive`]: the security-sensitive configuration gate (Engine Spec §6.5; E13-06).
//! - [`Finding`]: a problem in a file, in the shape §7 gives for IPC results and the editor.

pub mod drift;
pub mod rules;
pub mod schema;
pub mod sensitive;
pub mod strict_json;
pub mod versions;
pub mod write;
/// Types for the configuration files, generated from `schemas/veltrix/v1` by cargo-typify
/// through a shape-only bundle (`pnpm generate:config`; owner decision 2026-12-09). Don't edit.
/// They describe the shape only: validation uses the real schemas ([`schema`]).
#[rustfmt::skip]
#[allow(
    missing_docs,
    missing_debug_implementations,
    unused,
    clippy::all,
    clippy::pedantic,
    clippy::unwrap_used,
    clippy::expect_used
)]
pub mod types;

use serde_json::{Value, json};

/// How serious a finding is: an error blocks the run (or the save); a warning is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

/// A problem in a configuration file (Config Spec §7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// `.veltrix/pipeline.json`.
    pub file: String,
    /// RFC 6901 JSON Pointer to the node (`""` for the whole file).
    pub pointer: String,
    /// `G003`, `P010`, or `S:<keyword>` for structural errors (`S:json` for invalid JSON).
    pub rule: String,
    pub severity: Severity,
    /// What's wrong, in plain language. Never holds secret values.
    pub message: String,
    /// Links to the guided-mode explanation (FR-15).
    pub explanation_id: String,
    /// An unambiguous fix, when there is one.
    pub fix: Option<Value>,
}

impl Finding {
    /// Whether it blocks.
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    pub fn error(
        file: &str,
        pointer: impl Into<String>,
        rule: &str,
        explanation_id: &str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            file: file.to_owned(),
            pointer: pointer.into(),
            rule: rule.to_owned(),
            severity: Severity::Error,
            message: message.into(),
            explanation_id: explanation_id.to_owned(),
            fix: None,
        }
    }

    /// The finding as JSON (Config Spec §7).
    pub fn json(&self) -> Value {
        let mut v = json!({
            "file": self.file,
            "pointer": self.pointer,
            "rule": self.rule,
            "severity": match self.severity { Severity::Error => "error", Severity::Warning => "warning" },
            "message": self.message,
            "explanation_id": self.explanation_id,
        });
        if let (Some(fix), Some(o)) = (&self.fix, v.as_object_mut()) {
            o.insert("fix".into(), fix.clone());
        }
        v
    }
}

/// `key` as one JSON Pointer reference token (`~` → `~0`, `/` → `~1`).
pub fn pointer_token(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}
