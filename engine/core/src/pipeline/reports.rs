//! Test reports (UX W-5; Config Spec §5.4 `reports`; E20-05, owner decisions 2026-12-18).
//!
//! A stage's `reports.junit` and `reports.coverage` globs (from the app's root) name the files
//! its tools write. After the stage ends, passed or failed, the files that match and were
//! written during it are read:
//!
//! - **JUnit XML** ([`junit`]): every `testcase`, wherever it's nested, counts once: passed,
//!   failed (`failure`), errored (`error`) or skipped (`skipped`). Durations are the cases'
//!   `time`, else the top suite's; PHPUnit's `assertions` are added up when present. Up to
//!   [`FAILED_LISTED`] failed or errored cases are listed with the first line of their message.
//! - **Coverage** ([`coverage`], told apart by content): Clover XML (the project's `metrics`:
//!   statements and conditionals), Cobertura XML (the root's `lines-*` and `branches-*`, else its
//!   rates), and lcov text (`LF`/`LH` and `BRF`/`BRH` summed over files). Lines, and branches when
//!   the report has them.
//! - XML is read with `quick-xml`, which never expands entities or fetches a DTD; a report
//!   larger than [`MAX_REPORT`] or that can't be read is noted as unreadable and never fails the
//!   stage. The tool's exit code alone decides that.
//! - Each report becomes a `test_reports` row, and its guided summary ([`Junit::text`],
//!   [`Coverage::text`]) the line the run screen shows: "214 passed · 0 failed · 512
//!   assertions · 1m05".

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use serde::Serialize;

/// Largest report read.
pub const MAX_REPORT: u64 = 50 * 1024 * 1024;
/// Failed tests listed per report.
pub const FAILED_LISTED: usize = 50;

/// One failed or errored test.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Failed {
    pub name: String,
    pub class: Option<String>,
    /// `failure` or `error`.
    pub kind: &'static str,
    /// The first line of its message, at most 200 characters.
    pub message: Option<String>,
}

/// A JUnit report's counts.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Junit {
    pub tests: u64,
    pub passed: u64,
    pub failures: u64,
    pub errors: u64,
    pub skipped: u64,
    pub assertions: Option<u64>,
    pub duration_ms: Option<u64>,
    pub failed: Vec<Failed>,
}

/// `1m05`, `42s`, `1h02m`.
pub fn duration_text(ms: u64) -> String {
    let s = ms / 1000;
    match s {
        0..=59 => format!("{s}s"),
        60..=3599 => format!("{}m{:02}", s / 60, s % 60),
        _ => format!("{}h{:02}m", s / 3600, (s % 3600) / 60),
    }
}

fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

impl Junit {
    /// The guided summary: `214 passed · 0 failed · 3 skipped · 512 assertions · 1m05`.
    pub fn text(&self) -> String {
        let mut parts = vec![
            format!("{} passed", thousands(self.passed)),
            format!(
                "{} failed",
                thousands(self.failures.saturating_add(self.errors))
            ),
        ];
        if self.skipped > 0 {
            parts.push(format!("{} skipped", thousands(self.skipped)));
        }
        if let Some(a) = self.assertions {
            parts.push(format!("{} assertions", thousands(a)));
        }
        if let Some(ms) = self.duration_ms {
            parts.push(duration_text(ms));
        }
        parts.join(" · ")
    }
}

/// A coverage report's totals.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Coverage {
    /// `clover`, `cobertura` or `lcov`.
    pub format: &'static str,
    pub lines_covered: u64,
    pub lines_total: u64,
    pub branches_covered: Option<u64>,
    pub branches_total: Option<u64>,
}

fn percent(covered: u64, total: u64) -> Option<f64> {
    (total > 0).then(|| (covered as f64 * 1000.0 / total as f64).round() / 10.0)
}

impl Coverage {
    pub fn lines_percent(&self) -> Option<f64> {
        percent(self.lines_covered, self.lines_total)
    }

    pub fn branches_percent(&self) -> Option<f64> {
        percent(self.branches_covered?, self.branches_total?)
    }

    /// The guided summary: `Lines 84.2% (1,203 of 1,429) · branches 71.0%`.
    pub fn text(&self) -> String {
        let mut s = match self.lines_percent() {
            Some(p) => format!(
                "Lines {p:.1}% ({} of {})",
                thousands(self.lines_covered),
                thousands(self.lines_total)
            ),
            None => "No lines measured".to_owned(),
        };
        if let Some(b) = self.branches_percent() {
            s.push_str(&format!(" · branches {b:.1}%"));
        }
        s
    }
}

fn attr(e: &BytesStart<'_>, name: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == name)
        .map(|a| {
            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map(|v| v.into_owned())
                .unwrap_or_else(|_| a.value.clone().into_owned())
        })
}

fn number(e: &BytesStart<'_>, name: &str) -> Option<u64> {
    attr(e, name)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|f| f.is_finite() && *f >= 0.0)
        .map(|f| f as u64)
}

fn seconds(e: &BytesStart<'_>, name: &str) -> Option<u64> {
    attr(e, name)
        .and_then(|v| v.trim().replace(',', "").parse::<f64>().ok())
        .filter(|f| f.is_finite() && *f >= 0.0)
        .map(|f| (f * 1000.0).round() as u64)
}

fn first_line(s: &str) -> Option<String> {
    let line = s.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(line.chars().take(200).collect())
}

/// A test case while it's read.
struct Case {
    name: String,
    class: Option<String>,
    /// `failure`, `error` or `skipped`; `None` for passed.
    outcome: Option<&'static str>,
    message: Option<String>,
    /// Its message comes from the text of its `failure` or `error`.
    want_text: bool,
}

/// Reads a JUnit XML report.
pub fn junit(bytes: &[u8]) -> Result<Junit, String> {
    // Text isn't trimmed: a failure's message comes in pieces around entity references.
    let mut reader = Reader::from_reader(bytes);
    let mut out = Junit::default();
    let mut assertions: Option<u64> = None;
    let mut case_time: Option<u64> = None;
    let mut suite_time: Option<u64> = None;
    let mut depth_suites = 0usize;
    // The case being read.
    let mut case: Option<Case> = None;
    let mut seen_root = false;
    let mut text = String::new();
    let mut open = 0usize;
    let mut buf = Vec::new();
    loop {
        let ev = reader
            .read_event_into(&mut buf)
            .map_err(|e| e.to_string())?;
        let (e, empty) = match &ev {
            Event::Start(e) => (Some(e.clone()), false),
            Event::Empty(e) => (Some(e.clone()), true),
            Event::End(end) => {
                open = open.saturating_sub(1);
                match end.name().as_ref() {
                    "failure" | "error" => {
                        if let Some(c) = case.as_mut()
                            && c.want_text
                        {
                            c.message = first_line(&std::mem::take(&mut text));
                            c.want_text = false;
                        }
                    }
                    "testcase" => finish_case(&mut out, case.take()),
                    "testsuite" | "testsuites" => depth_suites = depth_suites.saturating_sub(1),
                    _ => {}
                }
                buf.clear();
                continue;
            }
            Event::DocType(_) => return Err("the report declares a DTD, which isn't read".into()),
            Event::Eof => break,
            // A failure's text, when it has no message attribute: gathered until it ends
            // (entity references arrive as their own events).
            Event::Text(t) => {
                if case.as_ref().is_some_and(|c| c.want_text) {
                    text.push_str(&t.html_content());
                }
                buf.clear();
                continue;
            }
            Event::CData(t) => {
                if case.as_ref().is_some_and(|c| c.want_text) {
                    text.push_str(&t.html_content());
                }
                buf.clear();
                continue;
            }
            Event::GeneralRef(r) => {
                if case.as_ref().is_some_and(|c| c.want_text) {
                    match r.resolve_char_ref() {
                        Ok(Some(ch)) => text.push(ch),
                        _ => text.push_str(
                            quick_xml::escape::resolve_predefined_entity(r).unwrap_or(""),
                        ),
                    }
                }
                buf.clear();
                continue;
            }
            _ => {
                buf.clear();
                continue;
            }
        };
        if let Some(e) = e {
            let name = e.name().as_ref().to_owned();
            if !empty {
                open += 1;
            }
            if !seen_root {
                seen_root = true;
                if name != "testsuites" && name != "testsuite" {
                    return Err("not a JUnit report (no testsuites or testsuite)".into());
                }
            }
            match name.as_str() {
                "testsuites" | "testsuite" => {
                    if depth_suites == 0 && suite_time.is_none() {
                        suite_time = seconds(&e, "time");
                    }
                    if !empty {
                        depth_suites += 1;
                    }
                }
                "testcase" => {
                    if let Some(t) = seconds(&e, "time") {
                        case_time = Some(case_time.unwrap_or(0).saturating_add(t));
                    }
                    if let Some(a) = number(&e, "assertions") {
                        assertions = Some(assertions.unwrap_or(0).saturating_add(a));
                    }
                    let c = Case {
                        name: attr(&e, "name").unwrap_or_default(),
                        class: attr(&e, "classname").or_else(|| attr(&e, "class")),
                        outcome: None,
                        message: None,
                        want_text: false,
                    };
                    if empty {
                        finish_case(&mut out, Some(c));
                    } else {
                        case = Some(c);
                    }
                }
                "failure" | "error" | "skipped" => {
                    if let Some(c) = case.as_mut() {
                        let kind: &'static str = match name.as_str() {
                            "failure" => "failure",
                            "error" => "error",
                            _ => "skipped",
                        };
                        // A failure or error outweighs a skip.
                        if c.outcome.is_none() || c.outcome == Some("skipped") {
                            c.outcome = Some(kind);
                        }
                        if c.message.is_none() {
                            c.message = attr(&e, "message").as_deref().and_then(first_line);
                        }
                        c.want_text = !empty && c.message.is_none();
                        text.clear();
                    }
                }
                _ => {}
            }
        }
        buf.clear();
    }
    if !seen_root {
        return Err("the report is empty".into());
    }
    if open > 0 {
        return Err("the report ends before its elements are closed".into());
    }
    out.assertions = assertions;
    out.duration_ms = case_time.or(suite_time);
    Ok(out)
}

fn finish_case(out: &mut Junit, case: Option<Case>) {
    let Some(Case {
        name,
        class,
        outcome,
        message,
        ..
    }) = case
    else {
        return;
    };
    out.tests += 1;
    match outcome {
        Some("failure") => out.failures += 1,
        Some("error") => out.errors += 1,
        Some(_) => out.skipped += 1,
        None => out.passed += 1,
    }
    if let Some(kind @ ("failure" | "error")) = outcome
        && out.failed.len() < FAILED_LISTED
    {
        out.failed.push(Failed {
            name,
            class,
            kind,
            message,
        });
    }
}

/// Reads a coverage report: Clover XML, Cobertura XML or lcov.
pub fn coverage(bytes: &[u8]) -> Result<Coverage, String> {
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    if bytes.get(start) == Some(&b'<') {
        xml_coverage(bytes)
    } else {
        lcov(bytes)
    }
}

fn xml_coverage(bytes: &[u8]) -> Result<Coverage, String> {
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut root: Option<String> = None;
    let mut depth = 0usize;
    let mut project_depth: Option<usize> = None;
    loop {
        let ev = reader
            .read_event_into(&mut buf)
            .map_err(|e| e.to_string())?;
        match &ev {
            Event::DocType(_) => return Err("the report declares a DTD, which isn't read".into()),
            Event::Eof => break,
            Event::End(_) => depth = depth.saturating_sub(1),
            Event::Start(e) | Event::Empty(e) => {
                let name = e.name().as_ref().to_owned();
                if root.is_none() {
                    if name != "coverage" {
                        return Err("not a Clover or Cobertura report (no coverage element)".into());
                    }
                    root = Some(name.clone());
                    // Cobertura: the totals are on the root.
                    if let (Some(lc), Some(lv)) =
                        (number(e, "lines-covered"), number(e, "lines-valid"))
                    {
                        return Ok(Coverage {
                            format: "cobertura",
                            lines_covered: lc,
                            lines_total: lv,
                            branches_covered: number(e, "branches-covered"),
                            branches_total: number(e, "branches-valid").filter(|t| *t > 0),
                        });
                    }
                    if let Some(rate) = attr(e, "line-rate").and_then(|r| r.parse::<f64>().ok()) {
                        // Rates only: as covered out of 1000.
                        let branch = attr(e, "branch-rate").and_then(|r| r.parse::<f64>().ok());
                        return Ok(Coverage {
                            format: "cobertura",
                            lines_covered: (rate.clamp(0.0, 1.0) * 1000.0).round() as u64,
                            lines_total: 1000,
                            branches_covered: branch
                                .map(|b| (b.clamp(0.0, 1.0) * 1000.0).round() as u64),
                            branches_total: branch.map(|_| 1000),
                        });
                    }
                    continue;
                }
                let here = depth;
                if matches!(ev, Event::Start(_)) {
                    depth += 1;
                }
                match name.as_str() {
                    "project" => project_depth = Some(here),
                    // The project's own metrics, not a file's or a package's.
                    "metrics" if project_depth.is_some_and(|p| here == p + 1) => {
                        let total = number(e, "statements").unwrap_or(0);
                        let covered = number(e, "coveredstatements").unwrap_or(0);
                        let bt = number(e, "conditionals").filter(|t| *t > 0);
                        return Ok(Coverage {
                            format: "clover",
                            lines_covered: covered,
                            lines_total: total,
                            branches_covered: bt.and(number(e, "coveredconditionals")),
                            branches_total: bt,
                        });
                    }
                    // A file's or package's metrics come before the project's only in broken
                    // reports; they're never the totals.
                    _ => {}
                }
            }
            _ => {}
        }
        buf.clear();
    }
    Err("the coverage report has no totals".into())
}

fn lcov(bytes: &[u8]) -> Result<Coverage, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "an lcov report must be text".to_owned())?;
    let mut c = Coverage {
        format: "lcov",
        ..Coverage::default()
    };
    let (mut bf, mut bh, mut any, mut branches) = (0u64, 0u64, false, false);
    for line in text.lines() {
        let line = line.trim();
        let num = |p: &str| {
            line.strip_prefix(p)
                .and_then(|v| v.trim().parse::<u64>().ok())
        };
        if let Some(n) = num("LF:") {
            c.lines_total = c.lines_total.saturating_add(n);
            any = true;
        } else if let Some(n) = num("LH:") {
            c.lines_covered = c.lines_covered.saturating_add(n);
        } else if let Some(n) = num("BRF:") {
            bf = bf.saturating_add(n);
            branches = true;
        } else if let Some(n) = num("BRH:") {
            bh = bh.saturating_add(n);
        }
    }
    if !any {
        return Err("not an lcov report (no LF lines)".into());
    }
    if branches && bf > 0 {
        c.branches_total = Some(bf);
        c.branches_covered = Some(bh);
    }
    Ok(c)
}

#[cfg(test)]
mod tests;
