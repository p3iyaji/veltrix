//! Composer version constraints, as `composer/semver` 3.6.0 reads them (`VersionParser`,
//! `Constraint`, PHP's `version_compare`), for PHP and Composer packages (Catalogue Spec §9.2).
//!
//! Owner decision 2026-12-09: branch constraints (`dev-main`, `master`) and aliases
//! (`1.0.x-dev as 1.0.0`) give [`ParseError::Unsupported`]; stability flags (`@dev`) are read
//! and otherwise ignored, as for runtime versions. Numeric branches such as `3.x-dev` are
//! versions (`3.9999999.9999999.9999999-dev`) and are kept.

use std::cmp::Ordering;
use std::sync::OnceLock;

use regex::Regex;

use super::ParseError;
use super::interval::{Bound, IntervalSet};

/// Composer's modifier: a stability, its number, and `-dev`.
const MODIFIER: &str =
    r"[._-]?(?:(stable|beta|b|RC|alpha|a|patch|pl|p)((?:[.-]?\d+)*)?)?([.-]?dev)?";

fn re(cell: &'static OnceLock<Regex>, pattern: impl FnOnce() -> String) -> &'static Regex {
    cell.get_or_init(|| Regex::new(&pattern()).unwrap_or_else(|_| never()))
}

/// A regex that matches nothing, should a pattern above ever fail to compile (they're fixed,
/// and tested).
fn never() -> Regex {
    #[allow(clippy::trivial_regex)]
    Regex::new(r"[^\s\S]").unwrap_or_else(|_| unreachable!())
}

/// A captured group, or `""` when it didn't take part (as PHP gives it).
fn g<'t>(c: &regex::Captures<'t>, i: usize) -> &'t str {
    c.get(i).map_or("", |m| m.as_str())
}

/// PHP's `empty()` on a captured string: `""` and `"0"` are empty.
fn empty(s: &str) -> bool {
    s.is_empty() || s == "0"
}

fn invalid(what: &str) -> ParseError {
    ParseError::Invalid(what.to_owned())
}

/// A normalised Composer version (`1.2.0.0`, `1.2.0.0-beta2`, `2010.01.02`), ordered as PHP's
/// `version_compare` orders them.
#[derive(Debug, Clone)]
pub struct Version(pub String);

impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Version {}
impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        version_compare(&self.0, &other.0)
    }
}

/// PHP's canonical form for `version_compare`: `-`, `_` and `+` become `.`, and a `.` goes
/// between digits and non-digits.
fn canonical(v: &str) -> String {
    let is_dig = |c: char| c.is_ascii_digit();
    let is_ndig = |c: char| !c.is_ascii_digit() && c != '.';
    let mut out = String::with_capacity(v.len() * 2);
    let mut chars = v.chars();
    let Some(first) = chars.next() else {
        return out;
    };
    out.push(first);
    let mut lp = first;
    for p in chars {
        let last = out.chars().last().unwrap_or('.');
        if matches!(p, '-' | '_' | '+') {
            if last != '.' {
                out.push('.');
            }
        } else if (is_ndig(lp) && is_dig(p)) || (is_dig(lp) && is_ndig(p)) {
            if last != '.' {
                out.push('.');
            }
            out.push(p);
        } else if !p.is_ascii_alphanumeric() {
            if last != '.' {
                out.push('.');
            }
        } else {
            out.push(p);
        }
        lp = p;
    }
    out
}

/// PHP's order of special version forms; `#` stands for a number.
fn special(form: &str) -> i32 {
    const FORMS: &[(&str, i32)] = &[
        ("dev", 0),
        ("alpha", 1),
        ("a", 1),
        ("beta", 2),
        ("b", 2),
        ("RC", 3),
        ("rc", 3),
        ("#", 4),
        ("pl", 5),
        ("p", 5),
    ];
    FORMS
        .iter()
        .find(|(name, _)| form.starts_with(name))
        .map_or(-6, |(_, order)| *order)
}

fn cmp_special(a: &str, b: &str) -> Ordering {
    special(a).cmp(&special(b))
}

/// Compares two numbers written in digits, however long.
fn cmp_digits(a: &str, b: &str) -> Ordering {
    let a = a.trim_start_matches('0');
    let b = b.trim_start_matches('0');
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

/// PHP's `version_compare($a, $b)`.
pub fn version_compare(a: &str, b: &str) -> Ordering {
    let (ca, cb) = (canonical(a), canonical(b));
    let mut pa = ca.split('.').peekable();
    let mut pb = cb.split('.').peekable();
    let digit = |s: &str| s.starts_with(|c: char| c.is_ascii_digit());
    loop {
        match (pa.next(), pb.next()) {
            (Some(x), Some(y)) => {
                let ord = match (digit(x), digit(y)) {
                    (true, true) => cmp_digits(x, y),
                    (false, false) => cmp_special(x, y),
                    (true, false) => cmp_special("#N#", y),
                    (false, true) => cmp_special(x, "#N#"),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(x), None) => {
                return if digit(x) {
                    Ordering::Greater
                } else {
                    version_compare(&pa_rest(x, pa), "#N#")
                };
            }
            (None, Some(y)) => {
                return if digit(y) {
                    Ordering::Less
                } else {
                    version_compare("#N#", &pa_rest(y, pb))
                };
            }
            (None, None) => return Ordering::Equal,
        }
    }
}

/// The rest of a split version from `first` on, joined again.
fn pa_rest<'a>(first: &'a str, rest: impl Iterator<Item = &'a str>) -> String {
    std::iter::once(first)
        .chain(rest)
        .collect::<Vec<_>>()
        .join(".")
}

fn expand_stability(s: &str) -> String {
    match s.to_lowercase().as_str() {
        "a" => "alpha".into(),
        "b" => "beta".into(),
        "p" | "pl" => "patch".into(),
        "rc" => "RC".into(),
        other => other.into(),
    }
}

/// `VersionParser::normalize`: `1.2` → `1.2.0.0`, `v1.0.0-rc1` → `1.0.0.0-RC1`.
pub fn normalize(version: &str) -> Result<String, ParseError> {
    static ALIAS: OnceLock<Regex> = OnceLock::new();
    static FLAG: OnceLock<Regex> = OnceLock::new();
    static BUILD: OnceLock<Regex> = OnceLock::new();
    static CLASSICAL: OnceLock<Regex> = OnceLock::new();
    static DATE: OnceLock<Regex> = OnceLock::new();
    static DEV_SUFFIX: OnceLock<Regex> = OnceLock::new();
    let mut v = version.trim().to_owned();
    if re(&ALIAS, || r"^([^,\s]+) +as +([^,\s]+)$".into()).is_match(&v) {
        return Err(ParseError::Unsupported(format!("the alias {v:?}")));
    }
    if let Some(m) = re(&FLAG, || r"(?i)@(?:stable|RC|beta|alpha|dev)$".into()).find(&v) {
        v.truncate(m.start());
    }
    if matches!(v.as_str(), "master" | "trunk" | "default") || v.to_lowercase().starts_with("dev-")
    {
        return Err(ParseError::Unsupported(format!("the branch {v:?}")));
    }
    if let Some(c) = re(&BUILD, || r"^([^,\s+]+)\+[^\s]+$".into()).captures(&v) {
        v = g(&c, 1).to_owned();
    }
    let classical = re(&CLASSICAL, || {
        format!(r"(?i)^v?(\d{{1,5}})(\.\d+)?(\.\d+)?(\.\d+)?{MODIFIER}$")
    });
    let date = re(&DATE, || {
        format!(r"(?i)^v?(\d{{4}}(?:[.:-]?\d{{2}}){{1,6}}(?:[.:-]?\d{{1,3}}){{0,2}}){MODIFIER}$")
    });
    let (mut out, stab, num, dev) = if let Some(c) = classical.captures(&v) {
        let part = |i| {
            let s = g(&c, i);
            if s.is_empty() {
                ".0".to_owned()
            } else {
                s.to_owned()
            }
        };
        (
            format!("{}{}{}{}", g(&c, 1), part(2), part(3), part(4)),
            g(&c, 5).to_owned(),
            g(&c, 6).to_owned(),
            g(&c, 7).to_owned(),
        )
    } else if let Some(c) = date.captures(&v) {
        (
            g(&c, 1)
                .chars()
                .map(|ch| if ch.is_ascii_digit() { ch } else { '.' })
                .collect(),
            g(&c, 2).to_owned(),
            g(&c, 3).to_owned(),
            g(&c, 4).to_owned(),
        )
    } else {
        if let Some(c) = re(&DEV_SUFFIX, || r"(?i)^(.*?)[.-]?dev$".into()).captures(&v) {
            let branch = normalize_branch(g(&c, 1));
            if !branch.contains("dev-") {
                return Ok(branch);
            }
        }
        return Err(invalid(&format!("invalid version string {version:?}")));
    };
    if !empty(&stab) {
        if stab == "stable" {
            return Ok(out);
        }
        out.push('-');
        out.push_str(&expand_stability(&stab));
        out.push_str(num.trim_start_matches(['.', '-']));
    }
    if !empty(&dev) {
        out.push_str("-dev");
    }
    Ok(out)
}

/// `VersionParser::normalizeBranch`: `2.1.x` → `2.1.9999999.9999999-dev`; other names become
/// `dev-<name>`.
fn normalize_branch(name: &str) -> String {
    static NUMERIC: OnceLock<Regex> = OnceLock::new();
    let name = name.trim();
    let numeric = re(&NUMERIC, || {
        r"(?i)^v?(\d+)(\.(?:\d+|[xX*]))?(\.(?:\d+|[xX*]))?(\.(?:\d+|[xX*]))?$".into()
    });
    match numeric.captures(name) {
        Some(c) => {
            let mut v = String::new();
            for i in 1..5 {
                let part = g(&c, i);
                if part.is_empty() {
                    v.push_str(".x");
                } else {
                    v.push_str(&part.replace(['*', 'X'], "x"));
                }
            }
            format!("{}-dev", v.replace('x', "9999999"))
        }
        None => format!("dev-{name}"),
    }
}

/// `VersionParser::parseStability` for a normalised version.
fn stability(version: &str) -> &'static str {
    static MOD: OnceLock<Regex> = OnceLock::new();
    if version.starts_with("dev-") || version.ends_with("-dev") {
        return "dev";
    }
    let lower = version.to_lowercase();
    let m = re(&MOD, || format!(r"(?i){MODIFIER}(?:\+.*)?$"));
    if let Some(c) = m.captures(&lower) {
        if !empty(g(&c, 3)) {
            return "dev";
        }
        match g(&c, 1) {
            "beta" | "b" => return "beta",
            "alpha" | "a" => return "alpha",
            "rc" => return "RC",
            _ => {}
        }
    }
    "stable"
}

/// One comparison: `op` is `==`, `!=`, `<`, `<=`, `>` or `>=`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leaf {
    pub op: &'static str,
    pub version: String,
}

/// A parsed constraint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Constraint {
    /// Any version (`*`).
    All,
    Leaf(Leaf),
    And(Vec<Constraint>),
    Or(Vec<Constraint>),
}

fn leaf(op: &str, version: String) -> Constraint {
    let op = match op {
        "=" | "==" | "" => "==",
        "!=" | "<>" => "!=",
        "<" => "<",
        "<=" => "<=",
        ">" => ">",
        _ => ">=",
    };
    Constraint::Leaf(Leaf { op, version })
}

impl Constraint {
    /// The versions it allows.
    pub fn to_set(&self) -> IntervalSet<Version> {
        match self {
            Self::All => IntervalSet::all(),
            Self::Leaf(l) => {
                let v = Version(l.version.clone());
                match l.op {
                    "==" => IntervalSet::exactly(v),
                    "!=" => IntervalSet::except(v),
                    "<" => IntervalSet::range(Bound::Unbounded, Bound::Excluded(v)),
                    "<=" => IntervalSet::range(Bound::Unbounded, Bound::Included(v)),
                    ">" => IntervalSet::range(Bound::Excluded(v), Bound::Unbounded),
                    _ => IntervalSet::range(Bound::Included(v), Bound::Unbounded),
                }
            }
            Self::And(cs) => cs
                .iter()
                .fold(IntervalSet::all(), |acc, c| acc.intersect(&c.to_set())),
            Self::Or(cs) => cs
                .iter()
                .fold(IntervalSet::empty(), |acc, c| acc.union(&c.to_set())),
        }
    }

    /// Whether the normalised `version` satisfies it (`Constraint::matchSpecific`).
    pub fn matches(&self, version: &str) -> bool {
        match self {
            Self::All => true,
            Self::Leaf(l) => {
                let o = version_compare(version, &l.version);
                match l.op {
                    "==" => o == Ordering::Equal,
                    "!=" => o != Ordering::Equal,
                    "<" => o == Ordering::Less,
                    "<=" => o != Ordering::Greater,
                    ">" => o == Ordering::Greater,
                    _ => o != Ordering::Less,
                }
            }
            Self::And(cs) => cs.iter().all(|c| c.matches(version)),
            Self::Or(cs) => cs.iter().any(|c| c.matches(version)),
        }
    }
}

/// `Semver::satisfies($version, $constraints)`.
pub fn satisfies(version: &str, constraints: &str) -> Result<bool, ParseError> {
    let v = normalize(version)?;
    Ok(parse(constraints)?.matches(&v))
}

/// Splits on Composer's AND separators (a comma or spaces), as `parseConstraints` does with
/// `(?<!^|as|[=>< ,]) *(?<!-)[, ](?!-) *(?!,|as|$)`.
fn split_and(s: &str) -> Vec<&str> {
    let b = s.as_bytes();
    let n = b.len();
    let mut out = Vec::new();
    let (mut piece, mut p) = (0, 0);
    while p < n {
        if let Some(end) = separator_at(b, p) {
            out.push(&s[piece..p]);
            piece = end;
            p = end.max(p + 1);
        } else {
            p += 1;
        }
    }
    out.push(&s[piece..]);
    out
}

/// If a separator match starts at `p`, where it ends.
fn separator_at(b: &[u8], p: usize) -> Option<usize> {
    let n = b.len();
    if p == 0 || matches!(b[p - 1], b'=' | b'>' | b'<' | b' ' | b',') {
        return None;
    }
    if p >= 2 && &b[p - 2..p] == b"as" {
        return None;
    }
    let spaces = b[p..].iter().take_while(|c| **c == b' ').count();
    for k in (0..=spaces).rev() {
        let q = p + k;
        if q >= n || !matches!(b[q], b',' | b' ') {
            continue;
        }
        if q > 0 && b[q - 1] == b'-' {
            continue;
        }
        if b.get(q + 1) == Some(&b'-') {
            continue;
        }
        let after = b[q + 1..].iter().take_while(|c| **c == b' ').count();
        for m in (0..=after).rev() {
            let r = q + 1 + m;
            if r == n || b[r] == b',' || b[r..].starts_with(b"as") {
                continue;
            }
            return Some(r);
        }
    }
    None
}

/// `VersionParser::parseConstraints`.
pub fn parse(constraints: &str) -> Result<Constraint, ParseError> {
    static OR: OnceLock<Regex> = OnceLock::new();
    let trimmed = constraints.trim();
    let mut groups = Vec::new();
    for or in re(&OR, || r"\s*\|\|?\s*".into()).split(trimmed) {
        let ands = split_and(or);
        let mut parts = Vec::new();
        for a in ands {
            parts.extend(parse_one(a)?);
        }
        groups.push(if parts.len() == 1 {
            parts.remove(0)
        } else {
            Constraint::And(parts)
        });
    }
    Ok(if groups.len() == 1 {
        groups.remove(0)
    } else {
        Constraint::Or(groups)
    })
}

/// `manipulateVersionString`: pads after `position` with zeros, adding `increment` at it.
fn manipulate(parts: [&str; 5], position: usize, increment: u64) -> String {
    let mut m: Vec<String> = parts.iter().map(|s| (*s).to_owned()).collect();
    for i in (1..=4).rev() {
        if i > position {
            m[i] = "0".into();
        } else if i == position && increment > 0 {
            let n: u64 = m[i].parse().unwrap_or(0);
            m[i] = (n + increment).to_string();
        }
    }
    format!("{}.{}.{}.{}", m[1], m[2], m[3], m[4])
}

const VERSION: &str = r"v?(\d+)(?:\.(\d+))?(?:\.(\d+))?(?:\.(\d+))?(?:";

fn version_regex() -> String {
    format!(r"{VERSION}{MODIFIER}|\.([xX*][.-]?dev))(?:\+[^\s]+)?")
}

/// `VersionParser::parseConstraint`: one constraint, which may give a lower and upper bound.
fn parse_one(constraint: &str) -> Result<Vec<Constraint>, ParseError> {
    static ALIAS: OnceLock<Regex> = OnceLock::new();
    static FLAG: OnceLock<Regex> = OnceLock::new();
    static REF: OnceLock<Regex> = OnceLock::new();
    static ANY: OnceLock<Regex> = OnceLock::new();
    static TILDE: OnceLock<Regex> = OnceLock::new();
    static CARET: OnceLock<Regex> = OnceLock::new();
    static XRANGE: OnceLock<Regex> = OnceLock::new();
    static HYPHEN: OnceLock<Regex> = OnceLock::new();
    static BASIC: OnceLock<Regex> = OnceLock::new();
    static MOD_SUFFIX: OnceLock<Regex> = OnceLock::new();
    static BRANCHY: OnceLock<Regex> = OnceLock::new();

    let mut c = constraint.to_owned();
    if re(&ALIAS, || r"^([^,\s]+) +as +([^,\s]+)$".into()).is_match(&c) {
        return Err(ParseError::Unsupported(format!("the alias {c:?}")));
    }
    let mut stability_modifier = None;
    if let Some(m) = re(&FLAG, || {
        r"(?i)^([^,\s]*?)@(stable|RC|beta|alpha|dev)$".into()
    })
    .captures(&c)
    {
        let (rest, flag) = (g(&m, 1).to_owned(), g(&m, 2).to_owned());
        if flag != "stable" {
            stability_modifier = Some(flag);
        }
        c = if rest.is_empty() { "*".into() } else { rest };
    }
    if let Some(m) = re(&REF, || r"(?i)^(dev-[^,\s@]+?|[^,\s@]+?\.x-dev)#.+$".into()).captures(&c) {
        c = g(&m, 1).to_owned();
    }
    if let Some(m) = re(&ANY, || r"(?i)^(v)?[xX*](\.[xX*])*$".into()).captures(&c) {
        if !empty(g(&m, 1)) || !empty(g(&m, 2)) {
            return Ok(vec![leaf(">=", "0.0.0.0-dev".into())]);
        }
        return Ok(vec![Constraint::All]);
    }
    let vr = version_regex();

    if let Some(m) = re(&TILDE, || format!(r"(?i)^~>?{vr}$")).captures(&c) {
        if c.starts_with("~>") {
            return Err(invalid(&format!(
                "could not parse version constraint {c}: invalid operator \"~>\", you probably meant \"~\""
            )));
        }
        let mut position = if !g(&m, 4).is_empty() {
            4
        } else if !g(&m, 3).is_empty() {
            3
        } else if !g(&m, 2).is_empty() {
            2
        } else {
            1
        };
        if !empty(g(&m, 8)) {
            position += 1;
        }
        let suffix = if empty(g(&m, 5)) && empty(g(&m, 7)) && empty(g(&m, 8)) {
            "-dev"
        } else {
            ""
        };
        let low = normalize(&format!("{}{suffix}", &c[1..]))?;
        let parts = [g(&m, 0), g(&m, 1), g(&m, 2), g(&m, 3), g(&m, 4)];
        let high = manipulate(parts, (position - 1).max(1), 1) + "-dev";
        return Ok(vec![leaf(">=", low), leaf("<", high)]);
    }

    if let Some(m) = re(&CARET, || format!(r"(?i)^\^{vr}($)")).captures(&c) {
        let position = if g(&m, 1) != "0" || g(&m, 2).is_empty() {
            1
        } else if g(&m, 2) != "0" || g(&m, 3).is_empty() {
            2
        } else {
            3
        };
        let suffix = if empty(g(&m, 5)) && empty(g(&m, 7)) && empty(g(&m, 8)) {
            "-dev"
        } else {
            ""
        };
        let low = normalize(&format!("{}{suffix}", &c[1..]))?;
        let parts = [g(&m, 0), g(&m, 1), g(&m, 2), g(&m, 3), g(&m, 4)];
        let high = manipulate(parts, position, 1) + "-dev";
        return Ok(vec![leaf(">=", low), leaf("<", high)]);
    }

    if let Some(m) = re(&XRANGE, || {
        r"^v?(\d+)(?:\.(\d+))?(?:\.(\d+))?(?:\.[xX*])+$".into()
    })
    .captures(&c)
    {
        let position = if !g(&m, 3).is_empty() {
            3
        } else if !g(&m, 2).is_empty() {
            2
        } else {
            1
        };
        let parts = [g(&m, 0), g(&m, 1), g(&m, 2), g(&m, 3), ""];
        let low = manipulate(parts, position, 0) + "-dev";
        let high = manipulate(parts, position, 1) + "-dev";
        if low == "0.0.0.0-dev" {
            return Ok(vec![leaf("<", high)]);
        }
        return Ok(vec![leaf(">=", low), leaf("<", high)]);
    }

    if let Some(m) = re(&HYPHEN, || {
        format!(r"(?i)^(?P<from>{vr}) +- +(?P<to>{vr})($)")
    })
    .captures(&c)
    {
        let low_suffix = if empty(g(&m, 6)) && empty(g(&m, 8)) && empty(g(&m, 9)) {
            "-dev"
        } else {
            ""
        };
        let low = normalize(g(&m, 1))? + low_suffix;
        let e = |s: &str| s.is_empty();
        let upper = if (!e(g(&m, 12)) && !e(g(&m, 13)))
            || !empty(g(&m, 15))
            || !empty(g(&m, 17))
            || !empty(g(&m, 18))
        {
            leaf("<=", normalize(g(&m, 10))?)
        } else {
            normalize(g(&m, 10))?;
            let parts = ["", g(&m, 11), g(&m, 12), g(&m, 13), g(&m, 14)];
            let position = if e(g(&m, 12)) { 1 } else { 2 };
            leaf("<", manipulate(parts, position, 1) + "-dev")
        };
        return Ok(vec![leaf(">=", low), upper]);
    }

    if let Some(m) = re(&BASIC, || r"^(<>|!=|>=?|<=?|==?)?\s*(.*)".into()).captures(&c) {
        let (op, rest) = (g(&m, 1), g(&m, 2));
        let mut version = match normalize(rest) {
            Ok(v) => v,
            Err(ParseError::Unsupported(e)) => return Err(ParseError::Unsupported(e)),
            Err(e) => {
                // foobar-dev is the branch dev-foobar.
                if rest.ends_with("-dev")
                    && re(&BRANCHY, || r"^[0-9a-zA-Z\-./]+$".into()).is_match(rest)
                {
                    return Err(ParseError::Unsupported(format!("the branch {rest:?}")));
                }
                return Err(invalid(&format!(
                    "could not parse version constraint {c}: {e}"
                )));
            }
        };
        let op_or_eq = if op.is_empty() { "=" } else { op };
        if !matches!(op_or_eq, "==" | "=")
            && let Some(flag) = &stability_modifier
            && stability(&version) == "stable"
        {
            version.push('-');
            version.push_str(flag);
        } else if matches!(op_or_eq, "<" | ">=")
            && !re(&MOD_SUFFIX, || format!(r"(?i)-{MODIFIER}$")).is_match(rest)
            && !rest.starts_with("dev-")
        {
            version.push_str("-dev");
        }
        return Ok(vec![leaf(op_or_eq, version)]);
    }
    Err(invalid(&format!("could not parse version constraint {c}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn php_version_compare_orders_stabilities_and_numbers() {
        let lt = |a: &str, b: &str| version_compare(a, b) == Ordering::Less;
        assert!(lt("1.0.0.0-dev", "1.0.0.0-alpha1"));
        assert!(lt("1.0.0.0-alpha1", "1.0.0.0-beta1"));
        assert!(lt("1.0.0.0-beta1", "1.0.0.0-RC1"));
        assert!(lt("1.0.0.0-RC1", "1.0.0.0"));
        assert!(lt("1.0.0.0", "1.0.0.0-patch1"));
        assert!(lt("1.0.0.0-RC1-dev", "1.0.0.0-RC1"));
        assert!(lt("1.9.0.0", "1.10.0.0"));
        assert_eq!(version_compare("1.0.0.0", "1.0.0.0"), Ordering::Equal);
    }

    #[test]
    fn and_groups_split_like_composers_regex() {
        assert_eq!(split_and(">2.0,<=3.0"), [">2.0", "<=3.0"]);
        assert_eq!(split_and("  > 2.0  ,  <=  3.0 ").len(), 2);
        assert_eq!(split_and("1.0 - 2.0"), ["1.0 - 2.0"]);
        assert_eq!(split_and(">= 1.2"), [">= 1.2"]);
    }
}
