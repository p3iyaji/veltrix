//! Version selection (Catalogue Spec §10, §9.3; E12-05): a pure function of the constraints
//! and a catalogue runtime or service file, so it's reproducible and testable.
//!
//! 1. Every constraint is parsed in the subject's syntax (Composer for PHP and services, npm
//!    for Node). An exact pin (`config.platform.php`, `.nvmrc`) is reduced to the catalogue's
//!    granularity and becomes a wildcard on that line (`8.2.*`, `22.x`), so pins and ranges are
//!    intersected alike (Discovery Spec §8.2).
//! 2. A catalogue line satisfies the constraints when its `latest_patch` satisfies each one
//!    (§9.3), with a warning when a constraint excludes the line's first patch.
//! 3. Candidates: lines that satisfy every constraint and aren't `eol`; `eol` lines only if
//!    nothing else does, with an error-level warning.
//! 4. Order (owner decision 2026-12-09, as §10): recommended first, then status preference
//!    (§4.3), then newest.
//! 5. Services: a version hint (an existing Compose image tag) is used if the catalogue
//!    supports it and the constraints allow it; otherwise it's noted and the order above picks.
//! 6. Nothing fits → a conflict naming a minimal set of constraints that can't hold together,
//!    each with where it came from; or, if they can, the constraints no catalogue line meets.

use std::cmp::Ordering;

use serde_json::Value;

use crate::versions::{ParseError, composer, npm};

/// How a subject's constraints are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Syntax {
    Composer,
    Npm,
}

/// One version line of a runtime or service in the catalogue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// `8.4`, `24`.
    pub version: String,
    /// `8.4.15`; services may have none, then the line itself is used.
    pub latest_patch: Option<String>,
    pub status: String,
    pub recommended: bool,
}

/// A runtime or service, as the catalogue describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    pub id: String,
    pub syntax: Syntax,
    /// `minor` (`8.4`) or `major` (`24`).
    pub granularity: String,
    pub lines: Vec<Line>,
}

impl Subject {
    /// From a catalogue `runtimes/*.json` or `services/*.json` file (schemas/catalogue/v1).
    pub fn from_catalogue(file: &Value) -> Option<Self> {
        let id = file["id"].as_str()?.to_owned();
        let syntax = if file["constraint_syntax"] == "npm" {
            Syntax::Npm
        } else {
            Syntax::Composer
        };
        let lines = file["versions"]
            .as_array()?
            .iter()
            .map(|v| {
                Some(Line {
                    version: v["version"].as_str()?.to_owned(),
                    latest_patch: v["latest_patch"].as_str().map(str::to_owned),
                    status: v["status"].as_str()?.to_owned(),
                    recommended: v["recommended"] == true,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            id,
            syntax,
            granularity: file["granularity"].as_str().unwrap_or("minor").to_owned(),
            lines,
        })
    }

    /// How much a status is preferred (lower first): §4.3.
    fn rank(&self, status: &str) -> u8 {
        match status {
            "active" | "active_lts" | "lts" => 0,
            "security" | "maintenance_lts" | "supported" => 1,
            "preview" | "current" | "innovation" => 2,
            _ => 3,
        }
    }
}

/// A constraint and where it came from (`composer.json require.php`, `.nvmrc`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sourced {
    pub text: String,
    pub source: String,
}

/// What selection is given.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Request {
    /// Ranges from manifests and lock files (`^8.2`, `>=20`).
    pub constraints: Vec<Sourced>,
    /// Exact versions that fix the line (`config.platform.php: 8.2.15`, `.nvmrc: 22`).
    pub pins: Vec<Sourced>,
    /// A service version already in use (`mysql:8.0` in a Compose file).
    pub hint: Option<Sourced>,
}

/// Something the user should know about the selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    /// Only end-of-life lines satisfy the constraints (error level).
    EndOfLife { line: String },
    /// The line gets security fixes only.
    SecurityOnly { line: String },
    /// A constraint excludes some patches of the line (`>=8.4.10`); the pinned catalogue's
    /// patch satisfies it.
    PartialLine { line: String, constraint: Sourced },
    /// The hint isn't a supported catalogue line, or the constraints exclude it.
    HintNotUsed { hint: Sourced },
}

/// The selected line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub line: String,
    pub latest_patch: Option<String>,
    pub warnings: Vec<Warning>,
}

/// Why nothing could be selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// A constraint or pin can't be read.
    Invalid {
        constraint: Sourced,
        message: String,
    },
    /// These constraints can't all hold: no version at all satisfies them together (a minimal
    /// set: drop any one and the rest can).
    Conflict { constraints: Vec<Sourced> },
    /// They can hold, but no catalogue line meets these (a minimal set).
    NotInCatalogue { constraints: Vec<Sourced> },
}

/// A parsed constraint in either syntax.
enum Parsed {
    Composer(composer::Constraint),
    Npm(npm::Range),
}

impl Parsed {
    fn parse(syntax: Syntax, text: &str) -> Result<Self, ParseError> {
        Ok(match syntax {
            Syntax::Composer => Self::Composer(composer::parse(text)?),
            Syntax::Npm => Self::Npm(npm::parse(text)?),
        })
    }

    /// Whether `version` (a full version) satisfies it.
    fn allows(&self, version: &str) -> bool {
        match self {
            Self::Composer(c) => composer::normalize(version).is_ok_and(|v| c.matches(&v)),
            Self::Npm(r) => npm::Version::parse(version).is_ok_and(|v| r.test(&v)),
        }
    }
}

/// Whether no version satisfies all of `cs` together.
fn unsatisfiable(cs: &[&Parsed]) -> bool {
    match cs.first() {
        None => false,
        Some(Parsed::Composer(_)) => {
            let mut set = composer::Constraint::All.to_set();
            for c in cs {
                if let Parsed::Composer(c) = c {
                    set = set.intersect(&c.to_set());
                }
            }
            set.is_empty()
        }
        Some(Parsed::Npm(_)) => {
            let mut set: Option<npm::Set> = None;
            for c in cs {
                if let Parsed::Npm(r) = c {
                    let s = r.to_set();
                    set = Some(match set {
                        None => s,
                        Some(acc) => acc.intersect(&s),
                    });
                }
            }
            set.is_some_and(|s| s.is_empty())
        }
    }
}

/// A full version for a line's comparisons: its latest patch, or the line padded with zeros.
fn full(line: &str, patch: Option<&str>) -> String {
    match patch {
        Some(p) => p.to_owned(),
        None => first_patch(line),
    }
}

/// The line's first patch: `8.4` → `8.4.0`, `24` → `24.0.0`.
fn first_patch(line: &str) -> String {
    let parts = line.split('.').count();
    let mut v = line.to_owned();
    for _ in parts..3 {
        v.push_str(".0");
    }
    v
}

/// Reduces an exact version to the subject's line (`8.2.15` → `8.2`, `v22.11.0` → `22`).
fn line_of(subject: &Subject, pin: &str) -> Option<String> {
    let pin = pin.trim().trim_start_matches(['v', 'V']);
    let nums: Vec<&str> = pin.split(['.', '-', '+']).take(3).collect();
    if nums.is_empty() || nums.iter().take(1).any(|n| n.parse::<u64>().is_err()) {
        return None;
    }
    let keep = if subject.granularity == "major" { 1 } else { 2 };
    let parts: Vec<&str> = nums.iter().take(keep).copied().collect();
    if parts.iter().any(|n| n.parse::<u64>().is_err()) {
        return None;
    }
    Some(parts.join("."))
}

/// A pin as a constraint on its whole line.
fn pin_constraint(subject: &Subject, pin: &Sourced) -> Result<Sourced, Problem> {
    let line = line_of(subject, &pin.text).ok_or_else(|| Problem::Invalid {
        constraint: pin.clone(),
        message: format!("{} isn't an exact version", pin.text),
    })?;
    let text = match subject.syntax {
        Syntax::Composer => format!("{line}.*"),
        Syntax::Npm => format!("{line}.x"),
    };
    Ok(Sourced {
        text,
        source: pin.source.clone(),
    })
}

fn newest_first(a: &str, b: &str) -> Ordering {
    composer::version_compare(b, a)
}

/// Selects a line of `subject` for `request` (Catalogue Spec §10).
pub fn select(subject: &Subject, request: &Request) -> Result<Selection, Problem> {
    // What each parsed constraint is to the user: the pin as written, not its wildcard.
    let mut all: Vec<Sourced> = request.constraints.clone();
    let mut texts: Vec<String> = request.constraints.iter().map(|c| c.text.clone()).collect();
    for pin in &request.pins {
        texts.push(pin_constraint(subject, pin)?.text);
        all.push(pin.clone());
    }
    let mut parsed = Vec::with_capacity(all.len());
    for (c, text) in all.iter().zip(&texts) {
        parsed.push(
            Parsed::parse(subject.syntax, text).map_err(|e| Problem::Invalid {
                constraint: c.clone(),
                message: e.to_string(),
            })?,
        );
    }
    let fits = |line: &Line, which: &[usize]| {
        let v = full(&line.version, line.latest_patch.as_deref());
        which.iter().all(|i| parsed[*i].allows(&v))
    };
    let every: Vec<usize> = (0..parsed.len()).collect();
    let satisfying: Vec<&Line> = subject.lines.iter().filter(|l| fits(l, &every)).collect();

    if satisfying.is_empty() {
        let refs: Vec<&Parsed> = parsed.iter().collect();
        let minimal = |bad: &dyn Fn(&[usize]) -> bool| -> Vec<Sourced> {
            // Deletion filter: drop each constraint whose removal keeps the problem.
            let mut keep = every.clone();
            let mut i = 0;
            while i < keep.len() {
                let without: Vec<usize> = keep.iter().copied().filter(|j| *j != keep[i]).collect();
                if bad(&without) {
                    keep = without;
                } else {
                    i += 1;
                }
            }
            keep.into_iter().map(|i| all[i].clone()).collect()
        };
        if unsatisfiable(&refs) {
            return Err(Problem::Conflict {
                constraints: minimal(&|which| {
                    unsatisfiable(&which.iter().map(|i| &parsed[*i]).collect::<Vec<_>>())
                }),
            });
        }
        return Err(Problem::NotInCatalogue {
            constraints: minimal(&|which| !subject.lines.iter().any(|l| fits(l, which))),
        });
    }

    let mut warnings = Vec::new();
    let live: Vec<&Line> = satisfying
        .iter()
        .copied()
        .filter(|l| l.status != "eol")
        .collect();
    let pool = if live.is_empty() { satisfying } else { live };

    // A service hint wins if it's a supported line the constraints allow.
    let hinted = request.hint.as_ref().and_then(|h| {
        let line = line_of(subject, &h.text);
        let found = pool
            .iter()
            .find(|l| Some(&l.version) == line.as_ref() && l.status != "eol")
            .copied();
        if found.is_none() {
            warnings.push(Warning::HintNotUsed { hint: h.clone() });
        }
        found
    });
    let chosen = match hinted {
        Some(l) => l,
        None => {
            let mut ordered = pool.clone();
            ordered.sort_by(|a, b| {
                b.recommended
                    .cmp(&a.recommended)
                    .then(subject.rank(&a.status).cmp(&subject.rank(&b.status)))
                    .then_with(|| newest_first(&a.version, &b.version))
            });
            match ordered.first() {
                Some(l) => *l,
                None => return Err(Problem::NotInCatalogue { constraints: all }),
            }
        }
    };

    if chosen.status == "eol" {
        warnings.push(Warning::EndOfLife {
            line: chosen.version.clone(),
        });
    } else if chosen.status == "security" {
        warnings.push(Warning::SecurityOnly {
            line: chosen.version.clone(),
        });
    }
    let first = first_patch(&chosen.version);
    for (i, c) in parsed.iter().enumerate() {
        if !c.allows(&first) {
            warnings.push(Warning::PartialLine {
                line: chosen.version.clone(),
                constraint: all[i].clone(),
            });
        }
    }
    Ok(Selection {
        line: chosen.version.clone(),
        latest_patch: chosen.latest_patch.clone(),
        warnings,
    })
}

#[cfg(test)]
mod tests;
