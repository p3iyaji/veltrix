//! Vulnerability audit results (FR-16; Deployment Spec §10 "Vulnerability audit"; E18-08,
//! owner decisions 2026-12-15).
//!
//! A `vulnerability_audit` stage writes its tool's JSON to its `reports.audit` files (the
//! proposed pipelines write `reports/audit/<name>.json`). [`evaluate`] reads them:
//!
//! - **Formats** ([`parse`], told apart by their content): `composer audit --format=json`;
//!   `npm audit --json` (report version 2); `pnpm audit --json` and other npm-6-style reports;
//!   `yarn audit --json` (Yarn 1, one JSON object per line); `yarn npm audit --json` (Yarn 2+,
//!   one object per line).
//! - **Findings** by severity: critical, high, moderate, low, info, or unknown. Composer's
//!   `medium` is `moderate`, as `block_at` names it. An advisory without a severity is shown
//!   as unknown and **counts as high** (owner decision).
//! - **Policy:** the environment's `vulnerabilities.block_at` (`critical`, `high`,
//!   `moderate`, `low` or `never`) decides what fails the check; anything else found is a
//!   warning.
//! - **Not run, never passed:** no report, or one that can't be read (the tool failed, or
//!   printed something else), makes the result `not_run`, while what could be read is still
//!   listed.
//! - **Out-of-support frameworks:** when the catalogue says the app's framework version is
//!   past support, a warning says its advisories may never be fixed within that major version.
//!   Advisories still follow `block_at` (owner decision).

use serde_json::{Value, json};

/// How serious an advisory is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Info,
    Low,
    Moderate,
    High,
    Critical,
    /// The tool gave none.
    Unknown,
}

impl Severity {
    pub fn parse(s: Option<&str>) -> Severity {
        match s.map(str::to_ascii_lowercase).as_deref() {
            Some("critical") => Self::Critical,
            Some("high") => Self::High,
            Some("moderate" | "medium") => Self::Moderate,
            Some("low") => Self::Low,
            Some("info" | "informational" | "none") => Self::Info,
            _ => Self::Unknown,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Low => "low",
            Self::Moderate => "moderate",
            Self::High => "high",
            Self::Critical => "critical",
            Self::Unknown => "unknown",
        }
    }

    /// The order findings are listed in: unknown after high.
    fn order(self) -> u8 {
        match self {
            Self::Info => 0,
            Self::Low => 1,
            Self::Moderate => 2,
            Self::Unknown => 3,
            Self::High => 4,
            Self::Critical => 5,
        }
    }

    /// Its rank against `block_at`: an unknown severity counts as high.
    fn rank(self) -> u8 {
        match self {
            Self::Info => 0,
            Self::Low => 1,
            Self::Moderate => 2,
            Self::High | Self::Unknown => 3,
            Self::Critical => 4,
        }
    }
}

/// One advisory affecting one package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub package: String,
    /// The advisory's ID (`GHSA-…`, `PKSA-…`, npm's number), or its URL.
    pub advisory: String,
    pub title: String,
    pub severity: Severity,
    pub url: Option<String>,
    /// The affected versions, as the tool wrote them.
    pub affected: Option<String>,
    pub cves: Vec<String>,
}

/// Which tool wrote a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Composer,
    Npm,
    /// pnpm, or npm's version-6 report.
    NpmLegacy,
    Yarn,
    YarnBerry,
}

impl Tool {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Composer => "composer",
            Self::Npm => "npm",
            Self::NpmLegacy => "pnpm",
            Self::Yarn => "yarn",
            Self::YarnBerry => "yarn-berry",
        }
    }
}

fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().filter_map(text).collect())
        .unwrap_or_default()
}

/// An npm-6-style advisory (pnpm, Yarn 1).
fn legacy_advisory(a: &Value) -> Option<Finding> {
    let package = text(&a["module_name"])?;
    Some(Finding {
        advisory: text(&a["github_advisory_id"])
            .or_else(|| text(&a["id"]))
            .or_else(|| text(&a["url"]))
            .unwrap_or_default(),
        title: text(&a["title"]).unwrap_or_default(),
        severity: Severity::parse(a["severity"].as_str()),
        url: text(&a["url"]),
        affected: text(&a["vulnerable_versions"]),
        cves: strings(&a["cves"]),
        package,
    })
}

/// Reads one report. `Err` says why it isn't an audit report this module knows.
pub fn parse(report: &str) -> Result<(Tool, Vec<Finding>), String> {
    let report = report.trim();
    if report.is_empty() {
        return Err("the report is empty (the audit didn't run, or printed nothing)".into());
    }
    if let Ok(v) = serde_json::from_str::<Value>(report) {
        return parse_document(&v);
    }
    // One JSON object per line: Yarn.
    let lines: Vec<Value> = report
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()
        .map_err(|_| "the report isn't JSON".to_owned())?;
    parse_lines(&lines)
}

fn parse_document(v: &Value) -> Result<(Tool, Vec<Finding>), String> {
    // A one-line Yarn report is a whole JSON document too.
    if v.get("type").is_some() || v.get("children").is_some() {
        return parse_lines(std::slice::from_ref(v));
    }
    if v.get("error").is_some() && v.get("vulnerabilities").is_none() {
        return Err(format!(
            "the audit reported an error: {}",
            text(&v["error"]["summary"]).unwrap_or_else(|| "see the job log".into())
        ));
    }
    // npm 7+.
    if let Some(vulns) = v.get("vulnerabilities").and_then(Value::as_object)
        && (v.get("auditReportVersion").is_some() || v.get("advisories").is_none())
    {
        let mut out = Vec::new();
        for (name, entry) in vulns {
            for via in entry["via"].as_array().into_iter().flatten() {
                // A string means "through another package", which has its own entry.
                if !via.is_object() {
                    continue;
                }
                out.push(Finding {
                    package: text(&via["name"]).unwrap_or_else(|| name.clone()),
                    advisory: text(&via["url"])
                        .and_then(|u| u.rsplit('/').next().map(str::to_owned))
                        .or_else(|| text(&via["source"]))
                        .unwrap_or_default(),
                    title: text(&via["title"]).unwrap_or_default(),
                    severity: Severity::parse(
                        via["severity"].as_str().or(entry["severity"].as_str()),
                    ),
                    url: text(&via["url"]),
                    affected: text(&via["range"]),
                    cves: Vec::new(),
                });
            }
        }
        return Ok((Tool::Npm, dedup(out)));
    }
    match v.get("advisories") {
        // Composer: package → [advisory]. No advisories is an empty array (PHP's empty map).
        Some(Value::Array(a)) if a.is_empty() && v.get("metadata").is_none() => {
            Ok((Tool::Composer, Vec::new()))
        }
        Some(Value::Object(m))
            if m.values().all(Value::is_array) && v.get("metadata").is_none() =>
        {
            let mut out = Vec::new();
            for (package, list) in m {
                for a in list.as_array().into_iter().flatten() {
                    out.push(Finding {
                        package: text(&a["packageName"]).unwrap_or_else(|| package.clone()),
                        advisory: text(&a["advisoryId"])
                            .or_else(|| text(&a["link"]))
                            .unwrap_or_default(),
                        title: text(&a["title"]).unwrap_or_default(),
                        severity: Severity::parse(a["severity"].as_str()),
                        url: text(&a["link"]),
                        affected: text(&a["affectedVersions"]),
                        cves: text(&a["cve"]).into_iter().collect(),
                    });
                }
            }
            Ok((Tool::Composer, dedup(out)))
        }
        // pnpm and npm 6: id → advisory.
        Some(Value::Object(m)) => Ok((
            Tool::NpmLegacy,
            dedup(m.values().filter_map(legacy_advisory).collect()),
        )),
        Some(Value::Array(_)) => Ok((Tool::NpmLegacy, Vec::new())),
        _ => Err("the report isn't a composer, npm, pnpm or Yarn audit".into()),
    }
}

fn parse_lines(lines: &[Value]) -> Result<(Tool, Vec<Finding>), String> {
    // Yarn 1: typed lines.
    if lines.iter().any(|l| l.get("type").is_some()) {
        let mut out = Vec::new();
        let mut summary = false;
        for l in lines {
            match l["type"].as_str() {
                Some("auditAdvisory") => {
                    if let Some(f) = legacy_advisory(&l["data"]["advisory"]) {
                        out.push(f);
                    }
                }
                Some("auditSummary") => summary = true,
                _ => {}
            }
        }
        if !summary && out.is_empty() {
            return Err("the Yarn report has no audit summary".into());
        }
        return Ok((Tool::Yarn, dedup(out)));
    }
    // Yarn 2+: {value: package, children: {ID, Issue, URL, Severity, …}}.
    let mut out = Vec::new();
    for l in lines {
        let (Some(package), Some(c)) = (text(&l["value"]), l.get("children")) else {
            return Err("the Yarn report has a line this module doesn't know".into());
        };
        out.push(Finding {
            package,
            advisory: text(&c["ID"])
                .or_else(|| text(&c["URL"]))
                .unwrap_or_default(),
            title: text(&c["Issue"]).unwrap_or_default(),
            severity: Severity::parse(c["Severity"].as_str()),
            url: text(&c["URL"]),
            affected: text(&c["Vulnerable Versions"]),
            cves: Vec::new(),
        });
    }
    Ok((Tool::YarnBerry, dedup(out)))
}

fn dedup(mut v: Vec<Finding>) -> Vec<Finding> {
    v.sort_by(|a, b| {
        (b.severity.order(), &a.package, &a.advisory).cmp(&(
            a.severity.order(),
            &b.package,
            &b.advisory,
        ))
    });
    v.dedup_by(|a, b| a.package == b.package && a.advisory == b.advisory);
    v
}

/// The readiness result (FR-16: never `passed` without a report).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Passed,
    Warning,
    /// At or above `block_at`.
    Failed,
    NotRun,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Warning => "warning",
            Self::Failed => "failed",
            Self::NotRun => "not_run",
        }
    }
}

/// The app's framework, when the catalogue says its version is past support.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutOfSupport {
    /// `Laravel 11`.
    pub framework: String,
    /// When support ended, if known.
    pub since: Option<String>,
}

/// The vulnerability audit check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub status: Status,
    pub findings: Vec<Finding>,
    /// Report files read, and the tool that wrote each.
    pub read: Vec<(String, &'static str)>,
    /// Report files that couldn't be read, and why.
    pub unreadable: Vec<(String, String)>,
    /// Warnings beside the findings (an out-of-support framework).
    pub notes: Vec<String>,
    /// The policy applied.
    pub block_at: String,
}

impl Report {
    /// Findings per severity, most serious first.
    pub fn counts(&self) -> Vec<(&'static str, usize)> {
        [
            Severity::Critical,
            Severity::High,
            Severity::Unknown,
            Severity::Moderate,
            Severity::Low,
            Severity::Info,
        ]
        .into_iter()
        .map(|s| {
            (
                s.as_str(),
                self.findings.iter().filter(|f| f.severity == s).count(),
            )
        })
        .filter(|(_, n)| *n > 0)
        .collect()
    }

    pub fn json(&self) -> Value {
        json!({
            "status": self.status.as_str(),
            "block_at": self.block_at,
            "counts": self.counts().into_iter().map(|(s, n)| (s.to_owned(), json!(n))).collect::<serde_json::Map<_, _>>(),
            "findings": self.findings.iter().map(|f| json!({
                "package": f.package,
                "advisory": f.advisory,
                "title": f.title,
                "severity": f.severity.as_str(),
                "url": f.url,
                "affected": f.affected,
                "cves": f.cves,
            })).collect::<Vec<_>>(),
            "reports": self.read.iter().map(|(f, t)| json!({ "file": f, "tool": t })).collect::<Vec<_>>(),
            "unreadable": self.unreadable.iter().map(|(f, why)| json!({ "file": f, "why": why })).collect::<Vec<_>>(),
            "notes": self.notes,
        })
    }
}

/// The threshold `block_at` names; `None` for `never`.
fn threshold(block_at: &str) -> Option<u8> {
    match block_at {
        "critical" => Some(4),
        "high" => Some(3),
        "moderate" => Some(2),
        "low" => Some(1),
        _ => None,
    }
}

/// Judges a stage's audit `reports` (file name, contents) against `block_at`.
pub fn evaluate(
    reports: &[(String, String)],
    block_at: &str,
    out_of_support: Option<&OutOfSupport>,
) -> Report {
    let mut r = Report {
        status: Status::Passed,
        findings: Vec::new(),
        read: Vec::new(),
        unreadable: Vec::new(),
        notes: Vec::new(),
        block_at: block_at.to_owned(),
    };
    for (file, contents) in reports {
        match parse(contents) {
            Ok((tool, f)) => {
                r.read.push((file.clone(), tool.as_str()));
                r.findings.extend(f);
            }
            Err(why) => r.unreadable.push((file.clone(), why)),
        }
    }
    r.findings = dedup(std::mem::take(&mut r.findings));
    if let Some(o) = out_of_support {
        r.notes.push(format!(
            "{} is out of support{}: its advisories may never be fixed within this major version. Upgrade to a supported version.",
            o.framework,
            o.since.as_ref().map(|d| format!(" (since {d})")).unwrap_or_default()
        ));
    }
    let blocks =
        threshold(block_at).is_some_and(|t| r.findings.iter().any(|f| f.severity.rank() >= t));
    r.status = if reports.is_empty() || !r.unreadable.is_empty() {
        Status::NotRun
    } else if blocks {
        Status::Failed
    } else if !r.findings.is_empty() || !r.notes.is_empty() {
        Status::Warning
    } else {
        Status::Passed
    };
    r
}

#[cfg(test)]
mod tests;
