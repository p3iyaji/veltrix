//! npm version ranges, as `node-semver` 7.8.6 reads them with default options (no `loose`, no
//! `includePrerelease`), for Node and npm packages (Catalogue Spec §9.2).
//!
//! A range is rewritten into comparator sets exactly as `Range` does it (hyphen, tilde, caret,
//! x-range and star rewrites), then each set is an interval. node-semver's prerelease rule is
//! kept: a prerelease version satisfies a set only if one of its comparators has a prerelease
//! on the same `major.minor.patch`, so each set also carries those tuples.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::sync::OnceLock;

use regex::{Captures, Regex};

use super::ParseError;
use super::interval::{Bound, IntervalSet};

const MAX_LENGTH: usize = 256;
const MAX_SAFE_BUILD_LENGTH: usize = MAX_LENGTH - 6;

/// JavaScript's whitespace (`\s`, `trim`), which includes U+FEFF.
fn js_ws(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

fn js_trim(s: &str) -> &str {
    s.trim_matches(js_ws)
}

/// `s.trim().split(/\s+/)`, as JavaScript does it.
fn js_words(s: &str) -> Vec<&str> {
    js_trim(s).split(js_ws).filter(|w| !w.is_empty()).collect()
}
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

fn re(cell: &'static OnceLock<Regex>, pattern: impl FnOnce() -> String) -> &'static Regex {
    cell.get_or_init(|| {
        Regex::new(&pattern())
            .unwrap_or_else(|_| Regex::new(r"[^\s\S]").unwrap_or_else(|_| unreachable!()))
    })
}

fn g<'t>(c: &Captures<'t>, i: usize) -> &'t str {
    c.get(i).map_or("", |m| m.as_str())
}

// node-semver's internal/re.js, strict forms.
const NUM: &str = r"0|[1-9]\d*";
const NONNUM: &str = r"\d*[a-zA-Z-][a-zA-Z0-9-]*";
fn prerelease_id() -> String {
    format!("(?:{NONNUM}|{NUM})")
}
fn prerelease() -> String {
    let id = prerelease_id();
    format!(r"(?:-({id}(?:\.{id})*))")
}
const BUILD_ID: &str = r"[a-zA-Z0-9-]+";
fn build() -> String {
    format!(r"(?:\+({BUILD_ID}(?:\.{BUILD_ID})*))")
}
fn main_version() -> String {
    format!(r"({NUM})\.({NUM})\.({NUM})")
}
fn full_plain() -> String {
    format!("v?{}{}?{}?", main_version(), prerelease(), build())
}
const XID: &str = r"0|[1-9]\d*|x|X|\*";
fn xrange_plain() -> String {
    format!(
        r"[v=\s]*({XID})(?:\.({XID})(?:\.({XID})(?:{})?{}?)?)?",
        prerelease(),
        build()
    )
}
const GTLT: &str = r"((?:<|>)?=?)";

/// A version: `major.minor.patch` and prerelease identifiers (build metadata is dropped).
#[derive(Debug, Clone)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Vec<Id>,
}

/// A prerelease identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Id {
    Num(u64),
    Text(String),
}

fn cmp_ids(a: &Id, b: &Id) -> Ordering {
    match (a, b) {
        (Id::Num(x), Id::Num(y)) => x.cmp(y),
        (Id::Num(_), Id::Text(_)) => Ordering::Less,
        (Id::Text(_), Id::Num(_)) => Ordering::Greater,
        (Id::Text(x), Id::Text(y)) => x.cmp(y),
    }
}

impl Version {
    /// Parses a strict SemVer version (`v` prefix and surrounding whitespace allowed).
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        static FULL: OnceLock<Regex> = OnceLock::new();
        if text.len() > MAX_LENGTH {
            return Err(ParseError::Invalid(format!(
                "version is longer than {MAX_LENGTH} characters"
            )));
        }
        let full = re(&FULL, || format!("^{}$", full_plain()));
        let c = full
            .captures(js_trim(text))
            .ok_or_else(|| ParseError::Invalid(format!("invalid version {text:?}")))?;
        let num = |i| -> Result<u64, ParseError> {
            g(&c, i)
                .parse::<u64>()
                .ok()
                .filter(|n| *n <= MAX_SAFE_INTEGER)
                .ok_or_else(|| ParseError::Invalid(format!("invalid version {text:?}")))
        };
        let pre = g(&c, 4);
        Ok(Self {
            major: num(1)?,
            minor: num(2)?,
            patch: num(3)?,
            pre: if pre.is_empty() {
                Vec::new()
            } else {
                pre.split('.')
                    .map(|id| match id.parse::<u64>() {
                        Ok(n) if id.bytes().all(|b| b.is_ascii_digit()) && n < MAX_SAFE_INTEGER => {
                            Id::Num(n)
                        }
                        _ => Id::Text(id.to_owned()),
                    })
                    .collect()
            },
        })
    }

    fn tuple(&self) -> (u64, u64, u64) {
        (self.major, self.minor, self.patch)
    }

    /// The smallest prerelease of this `major.minor.patch` (`x.y.z-0`).
    fn lowest_pre(t: (u64, u64, u64)) -> Self {
        Self {
            major: t.0,
            minor: t.1,
            patch: t.2,
            pre: vec![Id::Num(0)],
        }
    }

    fn release(t: (u64, u64, u64)) -> Self {
        Self {
            major: t.0,
            minor: t.1,
            patch: t.2,
            pre: Vec::new(),
        }
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        for (i, id) in self.pre.iter().enumerate() {
            f.write_str(if i == 0 { "-" } else { "." })?;
            match id {
                Id::Num(n) => write!(f, "{n}")?,
                Id::Text(t) => f.write_str(t)?,
            }
        }
        Ok(())
    }
}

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
        self.tuple().cmp(&other.tuple()).then_with(|| {
            match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (false, true) => Ordering::Less,
                (true, false) => Ordering::Greater,
                (false, false) => {
                    for (a, b) in self.pre.iter().zip(&other.pre) {
                        let o = cmp_ids(a, b);
                        if o != Ordering::Equal {
                            return o;
                        }
                    }
                    self.pre.len().cmp(&other.pre.len())
                }
            }
        })
    }
}

/// One comparator: `op` is `""` (equal), `<`, `<=`, `>` or `>=`; `None` is any version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparator {
    pub op: String,
    pub version: Option<Version>,
}

impl Comparator {
    fn parse(text: &str) -> Result<Self, ParseError> {
        static COMP: OnceLock<Regex> = OnceLock::new();
        let text = js_words(text).join(" ");
        let r = re(&COMP, || format!(r"^{GTLT}\s*({})$|^$", full_plain()));
        let c = r
            .captures(&text)
            .ok_or_else(|| ParseError::Invalid(format!("invalid comparator {text:?}")))?;
        let mut op = g(&c, 1).to_owned();
        if op == "=" {
            op.clear();
        }
        let version = match g(&c, 2) {
            "" => None,
            v => Some(Version::parse(v)?),
        };
        Ok(Self { op, version })
    }

    /// The comparator as node-semver prints it (`>=1.2.3`; empty for any).
    pub fn value(&self) -> String {
        match &self.version {
            None => String::new(),
            Some(v) => format!("{}{v}", self.op),
        }
    }

    fn test(&self, v: &Version) -> bool {
        let Some(b) = &self.version else {
            return true;
        };
        let o = v.cmp(b);
        match self.op.as_str() {
            "<" => o == Ordering::Less,
            "<=" => o != Ordering::Greater,
            ">" => o == Ordering::Greater,
            ">=" => o != Ordering::Less,
            _ => o == Ordering::Equal,
        }
    }

    fn interval(&self) -> IntervalSet<Version> {
        let Some(b) = self.version.clone() else {
            return IntervalSet::all();
        };
        match self.op.as_str() {
            "<" => IntervalSet::range(Bound::Unbounded, Bound::Excluded(b)),
            "<=" => IntervalSet::range(Bound::Unbounded, Bound::Included(b)),
            ">" => IntervalSet::range(Bound::Excluded(b), Bound::Unbounded),
            ">=" => IntervalSet::range(Bound::Included(b), Bound::Unbounded),
            _ => IntervalSet::exactly(b),
        }
    }
}

/// A range: comparator sets, any of which may match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Range {
    pub sets: Vec<Vec<Comparator>>,
}

fn is_x(id: &str) -> bool {
    id.is_empty() || id.eq_ignore_ascii_case("x") || id == "*"
}

fn n(s: &str) -> u64 {
    s.parse().unwrap_or(0)
}

/// `hyphenReplace` (without includePrerelease).
fn hyphen(c: &Captures<'_>) -> String {
    let (from, f_maj, f_min, f_pat) = (g(c, 1), g(c, 2), g(c, 3), g(c, 4));
    let (to, t_maj, t_min, t_pat, t_pre) = (g(c, 7), g(c, 8), g(c, 9), g(c, 10), g(c, 11));
    let from = if is_x(f_maj) {
        String::new()
    } else if is_x(f_min) {
        format!(">={f_maj}.0.0")
    } else if is_x(f_pat) {
        format!(">={f_maj}.{f_min}.0")
    } else {
        // With or without a prerelease (no includePrerelease, so nothing is added).
        format!(">={from}")
    };
    let to = if is_x(t_maj) {
        String::new()
    } else if is_x(t_min) {
        format!("<{}.0.0-0", n(t_maj) + 1)
    } else if is_x(t_pat) {
        format!("<{t_maj}.{}.0-0", n(t_min) + 1)
    } else if !t_pre.is_empty() {
        format!("<={t_maj}.{t_min}.{t_pat}-{t_pre}")
    } else {
        format!("<={to}")
    };
    format!("{from} {to}").trim().to_owned()
}

fn replace_tilde(comp: &str) -> String {
    static TILDE: OnceLock<Regex> = OnceLock::new();
    let r = re(&TILDE, || format!(r"^(?:~>?){}$", xrange_plain()));
    r.replace(comp, |c: &Captures<'_>| {
        let (maj, min, pat, pre) = (g(c, 1), g(c, 2), g(c, 3), g(c, 4));
        if is_x(maj) {
            String::new()
        } else if is_x(min) {
            format!(">={maj}.0.0 <{}.0.0-0", n(maj) + 1)
        } else if is_x(pat) {
            format!(">={maj}.{min}.0 <{maj}.{}.0-0", n(min) + 1)
        } else if !pre.is_empty() {
            format!(">={maj}.{min}.{pat}-{pre} <{maj}.{}.0-0", n(min) + 1)
        } else {
            format!(">={maj}.{min}.{pat} <{maj}.{}.0-0", n(min) + 1)
        }
    })
    .into_owned()
}

fn replace_caret(comp: &str) -> String {
    static CARET: OnceLock<Regex> = OnceLock::new();
    let r = re(&CARET, || format!(r"^(?:\^){}$", xrange_plain()));
    r.replace(comp, |c: &Captures<'_>| {
        let (maj, min, pat, pre) = (g(c, 1), g(c, 2), g(c, 3), g(c, 4));
        let pre_part = if pre.is_empty() {
            String::new()
        } else {
            format!("-{pre}")
        };
        if is_x(maj) {
            String::new()
        } else if is_x(min) {
            format!(">={maj}.0.0 <{}.0.0-0", n(maj) + 1)
        } else if is_x(pat) {
            if maj == "0" {
                format!(">={maj}.{min}.0 <{maj}.{}.0-0", n(min) + 1)
            } else {
                format!(">={maj}.{min}.0 <{}.0.0-0", n(maj) + 1)
            }
        } else if maj == "0" {
            if min == "0" {
                format!(
                    ">={maj}.{min}.{pat}{pre_part} <{maj}.{min}.{}-0",
                    n(pat) + 1
                )
            } else {
                format!(">={maj}.{min}.{pat}{pre_part} <{maj}.{}.0-0", n(min) + 1)
            }
        } else {
            format!(">={maj}.{min}.{pat}{pre_part} <{}.0.0-0", n(maj) + 1)
        }
    })
    .into_owned()
}

fn replace_xrange(comp: &str) -> String {
    static XRANGE: OnceLock<Regex> = OnceLock::new();
    let comp = comp.trim();
    let r = re(&XRANGE, || format!(r"^{GTLT}\s*{}$", xrange_plain()));
    r.replace(comp, |c: &Captures<'_>| {
        let whole = g(c, 0).to_owned();
        let mut gtlt = g(c, 1).to_owned();
        let (maj, min, pat) = (g(c, 2), g(c, 3), g(c, 4));
        if (is_x(maj) && !is_x(min)) || (is_x(min) && !pat.is_empty() && !is_x(pat)) {
            return comp.to_owned();
        }
        let xm_major = is_x(maj);
        let xm = xm_major || is_x(min);
        let xp = xm || is_x(pat);
        if gtlt == "=" && xp {
            gtlt.clear();
        }
        let mut pr = "";
        if xm_major {
            if gtlt == ">" || gtlt == "<" {
                "<0.0.0-0".to_owned()
            } else {
                "*".to_owned()
            }
        } else if !gtlt.is_empty() && xp {
            let (mut big, mut mid, mut small) = (n(maj), if xm { 0 } else { n(min) }, 0u64);
            if gtlt == ">" {
                gtlt = ">=".into();
                if xm {
                    big += 1;
                    mid = 0;
                    small = 0;
                } else {
                    mid += 1;
                    small = 0;
                }
            } else if gtlt == "<=" {
                gtlt = "<".into();
                if xm {
                    big += 1;
                } else {
                    mid += 1;
                }
            }
            if gtlt == "<" {
                pr = "-0";
            }
            format!("{gtlt}{big}.{mid}.{small}{pr}")
        } else if xm {
            format!(">={maj}.0.0 <{}.0.0-0", n(maj) + 1)
        } else if xp {
            format!(">={maj}.{min}.0 <{maj}.{}.0-0", n(min) + 1)
        } else {
            whole
        }
    })
    .into_owned()
}

fn parse_comparator(comp: &str) -> String {
    static BUILD_ONE: OnceLock<Regex> = OnceLock::new();
    static STAR: OnceLock<Regex> = OnceLock::new();
    let comp = re(&BUILD_ONE, build).replace(comp, "").into_owned();
    let each = |s: &str, f: fn(&str) -> String| {
        js_words(s).into_iter().map(f).collect::<Vec<_>>().join(" ")
    };
    let comp = each(&comp, replace_caret);
    let comp = each(&comp, replace_tilde);
    let comp = js_words(&comp)
        .into_iter()
        .map(replace_xrange)
        .collect::<Vec<_>>()
        .join(" ");
    re(&STAR, || r"(<|>)?=?\s*\*".into())
        .replace(js_trim(&comp), "")
        .into_owned()
}

/// `internal/trim-comparator-whitespace.js`: joins an operator to its version (`> 1.2.3` →
/// `>1.2.3`), removing at most one whitespace character after it, exactly as node-semver's
/// scanner does (it differs from its older regex where stripped build metadata left two
/// spaces).
fn trim_comparator_whitespace(range: &str) -> String {
    let c: Vec<char> = range.chars().collect();
    let at = |i: usize| c.get(i).copied();
    let is_ws = |i: usize| at(i).is_some_and(js_ws);
    let is_digit = |i: usize| at(i).is_some_and(|x| x.is_ascii_digit());
    let is_letter = |i: usize| at(i).is_some_and(|x| x.is_ascii_alphabetic());
    let is_ident = |i: usize| is_digit(i) || is_letter(i) || at(i) == Some('-');
    let is_prefix = |i: usize| matches!(at(i), Some('v' | '=')) || is_ws(i);
    let is_start = |i: usize| is_digit(i) || matches!(at(i), Some('x' | 'X' | '*'));
    let digits_end = |start: usize, limit: usize| -> usize {
        if !is_digit(start) {
            return start;
        }
        let mut end = start + 1;
        while is_digit(end) {
            end += 1;
        }
        end.min(start + limit)
    };
    let number_end = |start: usize, loose: bool| -> usize {
        if !loose && at(start) == Some('0') {
            return start + 1;
        }
        digits_end(start, if loose { MAX_LENGTH } else { MAX_LENGTH + 1 })
    };
    let pre_ident_end = |start: usize, loose: bool| -> usize {
        let d = digits_end(start, MAX_LENGTH);
        if is_letter(d) || at(d) == Some('-') {
            let mut end = d + 1;
            let limit = end + MAX_SAFE_BUILD_LENGTH;
            while end < limit && is_ident(end) {
                end += 1;
            }
            return end;
        }
        number_end(start, loose)
    };
    let pre_end = |start: usize, loose: bool| -> usize {
        let hyphen = at(start) == Some('-');
        if !loose && !hyphen {
            return start;
        }
        let id_start = start + usize::from(hyphen);
        let mut end = pre_ident_end(id_start, loose);
        if end == id_start {
            if !loose || !hyphen {
                return start;
            }
            end = pre_ident_end(start, loose);
        }
        while at(end) == Some('.') {
            let next = pre_ident_end(end + 1, loose);
            if next == end + 1 {
                break;
            }
            end = next;
        }
        end
    };
    let build_ident_end = |start: usize| -> usize {
        let mut end = start;
        while end - start < MAX_SAFE_BUILD_LENGTH && is_ident(end) {
            end += 1;
        }
        end
    };
    let build_end = |start: usize| -> usize {
        if at(start) != Some('+') {
            return start;
        }
        let mut end = build_ident_end(start + 1);
        if end == start + 1 {
            return start;
        }
        while at(end) == Some('.') {
            let next = build_ident_end(end + 1);
            if next == end + 1 {
                break;
            }
            end = next;
        }
        end
    };
    let loose_full_end = |start: usize| -> usize {
        let mut end = start;
        for component in 0..3 {
            let next = number_end(end, true);
            if next == end {
                return start;
            }
            end = next;
            if component < 2 {
                if at(end) != Some('.') {
                    return start;
                }
                end += 1;
            }
        }
        build_end(pre_end(end, true))
    };
    let partial_component_end = |start: usize| -> usize {
        if is_digit(start) {
            number_end(start, false)
        } else if is_start(start) {
            start + 1
        } else {
            start
        }
    };
    let partial_end = |start: usize| -> usize {
        let mut end = partial_component_end(start);
        for _ in 0..2 {
            if at(end) != Some('.') {
                return end;
            }
            let next = partial_component_end(end + 1);
            if next == end + 1 {
                return end;
            }
            end = next;
        }
        build_end(pre_end(end, false))
    };
    let version_end = |start: usize| -> usize {
        let full = loose_full_end(start);
        if full != start {
            full
        } else {
            partial_end(start)
        }
    };
    let removable = |start: usize| -> Option<usize> {
        let mut p = start;
        if is_ws(p) {
            p += 1;
        }
        if matches!(at(p), Some('<' | '>')) {
            p += 1;
        }
        if at(p) == Some('=') {
            p += 1;
        }
        is_ws(p).then_some(p)
    };

    let mut result = String::new();
    let (mut copy_from, mut cursor) = (0, 0);
    while cursor < c.len() {
        let match_start = cursor;
        if matches!(at(cursor), Some('<' | '>')) {
            cursor += 1;
        } else if !is_prefix(cursor) && !is_start(cursor) {
            cursor += 1;
            continue;
        }
        while cursor < c.len() && is_prefix(cursor) {
            cursor += 1;
        }
        if !is_start(cursor) {
            continue;
        }
        if let Some(ws) = removable(match_start) {
            result.extend(&c[copy_from..ws]);
            copy_from = ws + 1;
        }
        cursor = version_end(cursor);
    }
    result.extend(&c[copy_from.min(c.len())..]);
    result
}

/// `Range#parseRange` for one `||` part.
fn parse_set(range: &str) -> Result<Vec<Comparator>, ParseError> {
    static BUILD_ALL: OnceLock<Regex> = OnceLock::new();
    static HYPHEN: OnceLock<Regex> = OnceLock::new();
    static TILDE_TRIM: OnceLock<Regex> = OnceLock::new();
    static CARET_TRIM: OnceLock<Regex> = OnceLock::new();
    static GTE0: OnceLock<Regex> = OnceLock::new();
    let x = xrange_plain();
    let range = re(&BUILD_ALL, build).replace_all(range, "").into_owned();
    let range = re(&HYPHEN, || format!(r"^\s*({x})\s+-\s+({x})\s*$"))
        .replace(&range, |c: &Captures<'_>| hyphen(c))
        .into_owned();
    let range = trim_comparator_whitespace(&range);
    let range = re(&TILDE_TRIM, || r"(\s*)(?:~>?)\s+".into())
        .replace_all(&range, "${1}~")
        .into_owned();
    let range = re(&CARET_TRIM, || r"(\s*)(?:\^)\s+".into())
        .replace_all(&range, "${1}^")
        .into_owned();
    let rewritten = range
        .split(' ')
        .map(parse_comparator)
        .collect::<Vec<_>>()
        .join(" ");
    let gte0 = re(&GTE0, || r"^\s*>=\s*0\.0\.0\s*$".into());
    let mut out: Vec<Comparator> = Vec::new();
    let pieces: Vec<&str> = if js_trim(&rewritten).is_empty() {
        vec![""]
    } else {
        js_words(&rewritten)
    };
    for piece in pieces {
        let piece = gte0.replace(js_trim(piece), "").into_owned();
        let comp = Comparator::parse(&piece)?;
        if comp.value() == "<0.0.0-0" {
            return Ok(vec![comp]);
        }
        if !out.iter().any(|c| c.value() == comp.value()) {
            out.push(comp);
        }
    }
    if out.len() > 1 {
        out.retain(|c| c.version.is_some());
    }
    Ok(out)
}

/// Parses a range, as `new Range(range)`.
pub fn parse(range: &str) -> Result<Range, ParseError> {
    let raw = js_words(range).join(" ");
    let mut sets = Vec::new();
    for part in raw.split("||") {
        let set = parse_set(js_trim(part))?;
        if !set.is_empty() {
            sets.push(set);
        }
    }
    if sets.is_empty() {
        return Err(ParseError::Invalid(format!("invalid range {range:?}")));
    }
    if sets.len() > 1 {
        let first = sets[0].clone();
        sets.retain(|s| s[0].value() != "<0.0.0-0");
        if sets.is_empty() {
            sets = vec![first];
        } else if let Some(any) = sets.iter().find(|s| s.len() == 1 && s[0].version.is_none()) {
            sets = vec![any.clone()];
        }
    }
    Ok(Range { sets })
}

impl Range {
    /// The range as node-semver prints it (`>=1.2.3 <2.0.0-0||…`).
    pub fn canonical(&self) -> String {
        self.sets
            .iter()
            .map(|s| {
                s.iter()
                    .map(Comparator::value)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("||")
    }

    /// Whether `v` satisfies the range (`Range#test`, with the prerelease rule).
    pub fn test(&self, v: &Version) -> bool {
        self.sets.iter().any(|set| {
            set.iter().all(|c| c.test(v))
                && (v.pre.is_empty()
                    || set.iter().any(|c| {
                        c.version
                            .as_ref()
                            .is_some_and(|b| !b.pre.is_empty() && b.tuple() == v.tuple())
                    }))
        })
    }

    /// The versions it allows.
    pub fn to_set(&self) -> Set {
        Set {
            pieces: self
                .sets
                .iter()
                .map(|set| Piece {
                    versions: set
                        .iter()
                        .fold(IntervalSet::all(), |acc, c| acc.intersect(&c.interval())),
                    prerelease_of: set
                        .iter()
                        .filter_map(|c| c.version.as_ref())
                        .filter(|v| !v.pre.is_empty())
                        .map(Version::tuple)
                        .collect(),
                })
                .collect(),
        }
    }
}

/// `satisfies(version, range)`: false for an invalid version or range.
pub fn satisfies(version: &str, range: &str) -> bool {
    match (Version::parse(version), parse(range)) {
        (Ok(v), Ok(r)) => r.test(&v),
        _ => false,
    }
}

/// One comparator set's versions: an interval, and the `major.minor.patch` whose prereleases
/// it allows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub versions: IntervalSet<Version>,
    pub prerelease_of: BTreeSet<(u64, u64, u64)>,
}

/// The versions a range allows, as pieces any of which may hold them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Set {
    pub pieces: Vec<Piece>,
}

impl Piece {
    fn contains(&self, v: &Version) -> bool {
        self.versions.contains(v) && (v.pre.is_empty() || self.prerelease_of.contains(&v.tuple()))
    }

    /// Whether some allowed version is in it: a release, or a prerelease of an allowed tuple.
    fn is_empty(&self) -> bool {
        let has_release = self.versions.parts().iter().any(|p| {
            let start = match &p.lo {
                Bound::Unbounded => Some(Version::release((0, 0, 0))),
                Bound::Included(v) => Some(Version::release(v.tuple())),
                Bound::Excluded(v) if v.pre.is_empty() => v
                    .patch
                    .checked_add(1)
                    .map(|patch| Version::release((v.major, v.minor, patch))),
                Bound::Excluded(v) => Some(Version::release(v.tuple())),
            };
            start.is_some_and(|s| p.contains(&s))
        });
        if has_release {
            return false;
        }
        !self.prerelease_of.iter().any(|t| {
            let pres = IntervalSet::range(
                Bound::Included(Version::lowest_pre(*t)),
                Bound::Excluded(Version::release(*t)),
            );
            !self.versions.intersect(&pres).is_empty()
        })
    }
}

impl Set {
    pub fn contains(&self, v: &Version) -> bool {
        self.pieces.iter().any(|p| p.contains(v))
    }

    pub fn union(&self, other: &Self) -> Self {
        Self {
            pieces: self.pieces.iter().chain(&other.pieces).cloned().collect(),
        }
    }

    pub fn intersect(&self, other: &Self) -> Self {
        let mut pieces = Vec::new();
        for a in &self.pieces {
            for b in &other.pieces {
                let p = Piece {
                    versions: a.versions.intersect(&b.versions),
                    prerelease_of: a
                        .prerelease_of
                        .intersection(&b.prerelease_of)
                        .copied()
                        .collect(),
                };
                if !p.is_empty() {
                    pieces.push(p);
                }
            }
        }
        Self { pieces }
    }

    /// Whether no version is allowed.
    pub fn is_empty(&self) -> bool {
        self.pieces.iter().all(Piece::is_empty)
    }
}

/// Whether some version satisfies both ranges.
pub fn intersects(a: &Range, b: &Range) -> bool {
    !a.to_set().intersect(&b.to_set()).is_empty()
}
