//! The pre-build secret scan (Engine Spec §11.5; SR-06, T-JOB-6; E18-07, owner decisions
//! 2026-12-15).
//!
//! Before `image_build`, `static_build` or a release-directory export, the engine looks
//! through the commit's files (the run's worktree, which holds committed files only) for
//! secrets that would end up in an image or a log:
//!
//! - **Private keys:** PEM and OpenSSH private-key headers (RSA, EC, DSA, OpenSSH, PKCS#8,
//!   encrypted PKCS#8, PGP). A committed private key **blocks production**.
//! - **Known token formats:** prefixed tokens with fixed shapes ([`RULES`]): AWS access key IDs,
//!   GitHub, GitLab, Slack, Stripe live keys, Google API keys, npm, PyPI, Docker Hub,
//!   SendGrid, OpenAI and Anthropic keys. A warning.
//! - **Tracked `.env` files:** `.env` and `.env.*`, except `.env.example`, `.env.sample`,
//!   `.env.dist` and `.env.testing`. A warning.
//!
//! Bounds: up to [`MAX_FILES`] files; files over [`MAX_FILE`] bytes and binaries (a NUL in the
//! first 8 KB) are skipped and counted; `.git`, `vendor` and `node_modules` aren't entered;
//! symbolic links aren't followed. **Values never leave the scanner:** a finding names the
//! file, the line and the rule, with only the rule's fixed prefix as a hint.
//!
//! Paths matching the project's `security.secret_scan.ignore` globs (`.veltrix/project.json`)
//! are still reported, marked `ignored`, and never count against the check.

use std::path::Path;

use globset::{Glob, GlobSet, GlobSetBuilder};
use regex::Regex;
use serde_json::{Value, json};

/// The most files scanned.
pub const MAX_FILES: usize = 50_000;
/// Larger files are skipped.
pub const MAX_FILE: u64 = 1024 * 1024;
/// How much of a file is checked for a NUL (binary).
const SNIFF: usize = 8 * 1024;
/// Folders never entered.
const SKIP_DIRS: &[&str] = &[".git", "vendor", "node_modules"];
/// `.env.*` files that are meant to be committed.
const ENV_TEMPLATES: &[&str] = &[".env.example", ".env.sample", ".env.dist", ".env.testing"];

/// One detection rule: its ID, what it finds, the hint shown, and its pattern.
#[derive(Debug)]
pub struct Rule {
    pub id: &'static str,
    pub what: &'static str,
    pub hint: &'static str,
    pub pattern: &'static str,
}

/// The private-key rule's ID: its findings block production.
pub const PRIVATE_KEY: &str = "private_key";

pub const RULES: &[Rule] = &[
    Rule {
        id: PRIVATE_KEY,
        what: "a private key",
        hint: "-----BEGIN … PRIVATE KEY-----",
        pattern: r"-----BEGIN (?:RSA |EC |DSA |OPENSSH |ENCRYPTED |PGP )?PRIVATE KEY(?: BLOCK)?-----",
    },
    Rule {
        id: "aws_access_key_id",
        what: "an AWS access key ID",
        hint: "AKIA…",
        pattern: r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b",
    },
    Rule {
        id: "github_token",
        what: "a GitHub token",
        hint: "ghp_…",
        pattern: r"\b(?:gh[pousr]_[A-Za-z0-9]{36}|github_pat_[A-Za-z0-9_]{82})\b",
    },
    Rule {
        id: "gitlab_token",
        what: "a GitLab token",
        hint: "glpat-…",
        pattern: r"\bglpat-[A-Za-z0-9_-]{20}\b",
    },
    Rule {
        id: "slack_token",
        what: "a Slack token",
        hint: "xox…",
        pattern: r"\bxox[abprs]-[A-Za-z0-9-]{10,}\b",
    },
    Rule {
        id: "stripe_live_key",
        what: "a Stripe live key",
        hint: "sk_live_…",
        pattern: r"\b[rs]k_live_[A-Za-z0-9]{24,}\b",
    },
    Rule {
        id: "google_api_key",
        what: "a Google API key",
        hint: "AIza…",
        pattern: r"\bAIza[0-9A-Za-z_-]{35}\b",
    },
    Rule {
        id: "npm_token",
        what: "an npm token",
        hint: "npm_…",
        pattern: r"\bnpm_[A-Za-z0-9]{36}\b",
    },
    Rule {
        id: "pypi_token",
        what: "a PyPI token",
        hint: "pypi-…",
        pattern: r"\bpypi-AgEIcHlwaS5vcmc[A-Za-z0-9_-]{50,}",
    },
    Rule {
        id: "docker_hub_token",
        what: "a Docker Hub token",
        hint: "dckr_pat_…",
        pattern: r"\bdckr_pat_[A-Za-z0-9_-]{27,}",
    },
    Rule {
        id: "sendgrid_key",
        what: "a SendGrid key",
        hint: "SG.…",
        pattern: r"\bSG\.[A-Za-z0-9_-]{22}\.[A-Za-z0-9_-]{43}\b",
    },
    Rule {
        id: "openai_key",
        what: "an OpenAI key",
        hint: "sk-…",
        pattern: r"\bsk-(?:proj-|svcacct-|admin-)?[A-Za-z0-9_-]{20,}T3BlbkFJ[A-Za-z0-9_-]{20,}",
    },
    Rule {
        id: "anthropic_key",
        what: "an Anthropic key",
        hint: "sk-ant-…",
        pattern: r"\bsk-ant-(?:api03|admin01)-[A-Za-z0-9_-]{80,}",
    },
];

/// The rule for a tracked `.env` file.
pub const ENV_FILE: &str = "tracked_env_file";

/// One finding. It never holds the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub rule: &'static str,
    /// Relative, with `/`.
    pub file: String,
    /// 1-based; `None` for a whole file (`.env`).
    pub line: Option<usize>,
    pub message: String,
    /// The rule's fixed prefix, never the value.
    pub hint: &'static str,
    /// Under a `security.secret_scan.ignore` path.
    pub ignored: bool,
}

/// The readiness result (Deployment Spec §10, "Committed secrets").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Passed,
    /// Tokens or `.env` files: a warning everywhere.
    Warning,
    /// A private key: blocks production, a warning elsewhere.
    Failed,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Warning => "warning",
            Self::Failed => "failed",
        }
    }
}

/// What a scan found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub status: Status,
    pub findings: Vec<Finding>,
    pub files: usize,
    /// Over [`MAX_FILE`], or binary.
    pub skipped: usize,
    /// Stopped at [`MAX_FILES`].
    pub truncated: bool,
}

impl Report {
    /// Whether production must stop (a private key that isn't ignored).
    pub fn blocks_production(&self) -> bool {
        self.status == Status::Failed
    }

    pub fn json(&self) -> Value {
        json!({
            "status": self.status.as_str(),
            "blocks_production": self.blocks_production(),
            "files": self.files,
            "skipped": self.skipped,
            "truncated": self.truncated,
            "findings": self.findings.iter().map(|f| json!({
                "rule": f.rule,
                "file": f.file,
                "line": f.line,
                "message": f.message,
                "hint": f.hint,
                "ignored": f.ignored,
            })).collect::<Vec<_>>(),
        })
    }
}

/// The project's ignore globs (`.veltrix/project.json` `security.secret_scan.ignore`). Globs
/// that don't parse are left out (the schema allows any string).
pub fn ignore_set(project: Option<&Value>) -> GlobSet {
    let mut b = GlobSetBuilder::new();
    for g in project
        .and_then(|p| p.pointer("/security/secret_scan/ignore"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if let Ok(glob) = Glob::new(g) {
            b.add(glob);
        }
    }
    b.build().unwrap_or_else(|_| GlobSet::empty())
}

fn compiled() -> Vec<(&'static Rule, Regex)> {
    RULES
        .iter()
        .filter_map(|r| Regex::new(r.pattern).ok().map(|re| (r, re)))
        .collect()
}

/// Whether a file name is a `.env` file that shouldn't be committed.
pub fn is_env_file(name: &str) -> bool {
    (name == ".env" || name.starts_with(".env.")) && !ENV_TEMPLATES.contains(&name)
}

/// The findings in `text` (one file's contents), as `file`.
pub fn scan_text(file: &str, text: &str, ignore: &GlobSet) -> Vec<Finding> {
    let rules = compiled();
    let ignored = ignore.is_match(file);
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        for (rule, re) in &rules {
            if re.is_match(line) {
                out.push(Finding {
                    rule: rule.id,
                    file: file.to_owned(),
                    line: Some(n + 1),
                    message: format!("{file} line {} holds what looks like {}.", n + 1, rule.what),
                    hint: rule.hint,
                    ignored,
                });
            }
        }
    }
    out
}

/// Scans the files under `root` (a run's worktree). `project` is the commit's parsed
/// `.veltrix/project.json`, for its ignore list.
pub fn scan(root: &Path, project: Option<&Value>) -> std::io::Result<Report> {
    let ignore = ignore_set(project);
    let mut report = Report {
        status: Status::Passed,
        findings: Vec::new(),
        files: 0,
        skipped: 0,
        truncated: false,
    };
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(&dir)?.filter_map(Result::ok).collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for e in entries {
            let Ok(kind) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                if !SKIP_DIRS.contains(&name.as_str()) {
                    stack.push(path);
                }
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            if report.files >= MAX_FILES {
                report.truncated = true;
                break;
            }
            report.files += 1;
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            if is_env_file(&name) {
                report.findings.push(Finding {
                    rule: ENV_FILE,
                    file: rel.clone(),
                    line: None,
                    message: format!("{rel} is committed; .env files usually hold secrets."),
                    hint: ".env",
                    ignored: ignore.is_match(&rel),
                });
            }
            let Ok(meta) = e.metadata() else { continue };
            if meta.len() > MAX_FILE {
                report.skipped += 1;
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            if bytes[..bytes.len().min(SNIFF)].contains(&0) {
                report.skipped += 1;
                continue;
            }
            let text = String::from_utf8_lossy(&bytes);
            report.findings.extend(scan_text(&rel, &text, &ignore));
        }
        if report.truncated {
            break;
        }
    }
    report
        .findings
        .sort_by(|a, b| (&a.file, a.line, a.rule).cmp(&(&b.file, b.line, b.rule)));
    let live = report.findings.iter().filter(|f| !f.ignored);
    report.status = live.fold(Status::Passed, |s, f| match (s, f.rule) {
        (_, PRIVATE_KEY) | (Status::Failed, _) => Status::Failed,
        _ => Status::Warning,
    });
    Ok(report)
}

#[cfg(test)]
mod tests;
