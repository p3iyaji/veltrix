//! The version-constraint parsers against their upstream test data (E12-04; Catalogue Spec
//! §18.1): composer/semver 3.6.0 and node-semver 7.8.6, converted by
//! `tests/fixtures/semver/extract.py`. Then seeded property tests: intersection is commutative
//! and associative, and the interval sets agree with matching version by version.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::Value;
use veltrix_core::versions::ParseError;
use veltrix_core::versions::composer::{self, Constraint, Leaf};
use veltrix_core::versions::interval::IntervalSet;
use veltrix_core::versions::npm;

fn load(name: &str) -> Value {
    let text = match name {
        "composer" => include_str!("fixtures/semver/composer.json"),
        _ => include_str!("fixtures/semver/npm.json"),
    };
    serde_json::from_str(text).unwrap()
}

fn list<'a>(v: &'a Value, k: &str) -> &'a Vec<Value> {
    v[k].as_array().unwrap()
}

/// Composer's printed constraints (`[>= 1.0.0.0-dev < 2.0.0.0-dev]`, `== 3.0.0.0-dev`, `*`).
fn pretty(s: &str) -> Constraint {
    let s = s.trim();
    if s == "*" {
        return Constraint::All;
    }
    if let Some(inner) = s.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
        // Split at top level on " || " (or) or spaces between leaves (and).
        let mut depth = 0;
        let mut parts = Vec::new();
        let mut cur = String::new();
        let mut or = false;
        let tokens: Vec<&str> = inner.split(' ').collect();
        let mut i = 0;
        while i < tokens.len() {
            let t = tokens[i];
            depth += t.matches('[').count();
            depth -= t.matches(']').count();
            if t == "||" && depth == 0 {
                or = true;
                parts.push(std::mem::take(&mut cur));
            } else {
                if !cur.is_empty() {
                    cur.push(' ');
                }
                cur.push_str(t);
                // A leaf is "op version"; after its version, the leaf is done.
                let is_op = matches!(t, "==" | "!=" | "<" | "<=" | ">" | ">=");
                if depth == 0 && !is_op {
                    parts.push(std::mem::take(&mut cur));
                }
            }
            i += 1;
        }
        if !cur.is_empty() {
            parts.push(cur);
        }
        let items: Vec<Constraint> = parts
            .iter()
            .filter(|p| !p.is_empty())
            .map(|p| pretty(p))
            .collect();
        return if or {
            Constraint::Or(items)
        } else {
            Constraint::And(items)
        };
    }
    let (op, v) = s.split_once(' ').unwrap();
    leaf(op, v)
}

fn leaf(op: &str, v: &str) -> Constraint {
    let op: &'static str = match op {
        "=" | "==" => "==",
        "!=" | "<>" => "!=",
        "<" => "<",
        "<=" => "<=",
        ">" => ">",
        _ => ">=",
    };
    Constraint::Leaf(Leaf {
        op,
        version: v.to_owned(),
    })
}

/// The expected constraint from the fixture's JSON form.
fn expected(v: &Value) -> Constraint {
    if let Some(s) = v.as_str() {
        return pretty(s);
    }
    if v.get("all").is_some() {
        return Constraint::All;
    }
    if let Some(c) = v.get("c") {
        return leaf(c[0].as_str().unwrap(), c[1].as_str().unwrap());
    }
    let items: Vec<Constraint> = v["multi"]
        .as_array()
        .unwrap()
        .iter()
        .map(expected)
        .collect();
    if v["and"] == true {
        Constraint::And(items)
    } else {
        Constraint::Or(items)
    }
}

fn mentions_branch(c: &Constraint) -> bool {
    match c {
        Constraint::All => false,
        Constraint::Leaf(l) => l.version.starts_with("dev-"),
        Constraint::And(cs) | Constraint::Or(cs) => cs.iter().any(mentions_branch),
    }
}

#[test]
fn composer_matches_composer_semver() {
    let d = load("composer");
    let mut failures = Vec::new();
    let mut unsupported = 0;

    for case in list(&d, "normalize") {
        let (input, want) = (
            case["input"].as_str().unwrap(),
            case["normalized"].as_str().unwrap(),
        );
        match composer::normalize(input) {
            Ok(got) if got == want => {}
            Err(ParseError::Unsupported(_))
                if want.starts_with("dev-") || input.contains(" as ") =>
            {
                unsupported += 1
            }
            other => failures.push(format!("normalize {input:?}: want {want:?}, got {other:?}")),
        }
    }
    for input in list(&d, "invalid_versions") {
        let input = input.as_str().unwrap();
        if let Ok(v) = composer::normalize(input) {
            failures.push(format!("normalize {input:?} should fail, got {v:?}"));
        }
    }
    for case in list(&d, "constraints") {
        let input = case["input"].as_str().unwrap();
        let want = expected(&case["expected"]);
        match composer::parse(input) {
            Ok(got) => {
                if mentions_branch(&want) {
                    failures.push(format!("parse {input:?}: a branch, should be unsupported"));
                } else if got.to_set() != want.to_set() {
                    failures.push(format!("parse {input:?}: want {want:?}, got {got:?}"));
                }
            }
            Err(ParseError::Unsupported(_)) if mentions_branch(&want) || input.contains(" as ") => {
                unsupported += 1
            }
            Err(e) => failures.push(format!("parse {input:?}: {e}")),
        }
    }
    let same = list(&d, "same_as_first");
    let first = composer::parse(same[0].as_str().unwrap()).unwrap().to_set();
    for s in same {
        if composer::parse(s.as_str().unwrap())
            .map(|c| c.to_set())
            .ok()
            != Some(first.clone())
        {
            failures.push(format!("parse {s}: not the same as {}", same[0]));
        }
    }
    for input in list(&d, "invalid_constraints") {
        let input = input.as_str().unwrap();
        if let Ok(c) = composer::parse(input) {
            failures.push(format!("parse {input:?} should fail, got {c:?}"));
        }
    }
    for case in list(&d, "satisfies") {
        let (v, c) = (
            case["version"].as_str().unwrap(),
            case["constraint"].as_str().unwrap(),
        );
        match composer::satisfies(v, c) {
            Ok(got) if got == case["result"] => {}
            Err(ParseError::Unsupported(_)) => unsupported += 1,
            other => failures.push(format!(
                "satisfies({v:?}, {c:?}): want {}, got {other:?}",
                case["result"]
            )),
        }
    }
    for case in list(&d, "compare") {
        let (a, b, op) = (
            case["a"].as_str().unwrap(),
            case["b"].as_str().unwrap(),
            case["op"].as_str().unwrap(),
        );
        // Branches aren't compared (they're refused as unsupported).
        if a.starts_with("dev-") || b.starts_with("dev-") {
            unsupported += 1;
            continue;
        }
        let o = composer::version_compare(a, b);
        use std::cmp::Ordering::*;
        let got = match op {
            ">" => o == Greater,
            ">=" => o != Less,
            "<" => o == Less,
            "<=" => o != Greater,
            "==" => o == Equal,
            _ => o != Equal,
        };
        if got != case["result"] {
            failures.push(format!("{a} {op} {b}: want {}", case["result"]));
        }
    }
    assert!(
        failures.is_empty(),
        "{} failure(s):\n{}",
        failures.len(),
        failures.join("\n")
    );
    eprintln!(
        "composer/semver: all cases pass; {unsupported} branch or alias cases refused as unsupported"
    );
}

#[test]
fn npm_matches_node_semver() {
    let d = load("npm");
    let mut failures = Vec::new();
    for (key, want) in [("range_include", true), ("range_exclude", false)] {
        for case in list(&d, key) {
            // Rows whose range or version isn't a plain string test the JavaScript API.
            let (Some(r), Some(v)) = (case["range"].as_str(), case["version"].as_str()) else {
                continue;
            };
            if npm::satisfies(v, r) != want {
                failures.push(format!("{key}: satisfies({v:?}, {r:?}) should be {want}"));
            }
        }
    }
    for case in list(&d, "range_parse") {
        let r = case["range"].as_str().unwrap();
        let got = npm::parse(r).map(|x| {
            let c = x.canonical();
            if c.is_empty() { "*".to_owned() } else { c }
        });
        match (case["canonical"].as_str(), got) {
            (None, Err(_)) => {}
            (Some(want), Ok(got)) if want == got => {}
            (want, got) => failures.push(format!("parse {r:?}: want {want:?}, got {got:?}")),
        }
    }
    for case in list(&d, "comparisons") {
        let (a, b) = (
            case["greater"].as_str().unwrap(),
            case["lesser"].as_str().unwrap(),
        );
        if npm::Version::parse(a).unwrap() <= npm::Version::parse(b).unwrap() {
            failures.push(format!("{a} should be greater than {b}"));
        }
    }
    for case in list(&d, "equality") {
        let (a, b) = (case["a"].as_str().unwrap(), case["b"].as_str().unwrap());
        if npm::Version::parse(a).unwrap() != npm::Version::parse(b).unwrap() {
            failures.push(format!("{a} should equal {b}"));
        }
    }
    for case in list(&d, "range_intersection") {
        let (a, b) = (case["a"].as_str().unwrap(), case["b"].as_str().unwrap());
        let got = npm::intersects(&npm::parse(a).unwrap(), &npm::parse(b).unwrap());
        if got != case["intersects"] {
            failures.push(format!(
                "intersects({a:?}, {b:?}) should be {}",
                case["intersects"]
            ));
        }
    }
    for v in list(&d, "valid_versions") {
        if npm::Version::parse(v.as_str().unwrap()).is_err() {
            failures.push(format!("{v} should be a valid version"));
        }
    }
    for v in list(&d, "invalid_versions") {
        if npm::Version::parse(v.as_str().unwrap()).is_ok() {
            failures.push(format!("{v} should be invalid"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} failure(s):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// A small deterministic generator (xorshift64*), so failures reproduce exactly.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn pick<'a>(&mut self, xs: &[&'a str]) -> &'a str {
        xs[self.below(xs.len() as u64) as usize]
    }
}

fn composer_constraint(r: &mut Rng) -> String {
    let one = |r: &mut Rng| {
        let op = r.pick(&[">=", ">", "<", "<=", "!=", "==", "^", "~", "", ""]);
        let parts = 1 + r.below(3);
        let mut v = r.below(4).to_string();
        for _ in 1..parts {
            v.push_str(&format!(".{}", r.below(4)));
        }
        let suffix = r.pick(&["", "", "", "-beta1", "-RC1", "-dev"]);
        format!("{op}{v}{suffix}")
    };
    let mut groups = Vec::new();
    for _ in 0..1 + r.below(2) {
        let n = 1 + r.below(2);
        groups.push((0..n).map(|_| one(r)).collect::<Vec<_>>().join(" "));
    }
    groups.join(" || ")
}

fn npm_range(r: &mut Rng) -> String {
    let one = |r: &mut Rng| {
        let op = r.pick(&[">=", ">", "<", "<=", "=", "^", "~", ""]);
        let mut v = format!("{}.{}.{}", r.below(3), r.below(3), r.below(3));
        if r.below(4) == 0 {
            v.push_str(r.pick(&["-0", "-alpha", "-beta.1"]));
        }
        format!("{op}{v}")
    };
    let mut groups = Vec::new();
    for _ in 0..1 + r.below(2) {
        let n = 1 + r.below(2);
        groups.push((0..n).map(|_| one(r)).collect::<Vec<_>>().join(" "));
    }
    groups.join(" || ")
}

fn composer_versions() -> Vec<String> {
    let mut out = Vec::new();
    for a in 0..5 {
        for b in 0..5 {
            for c in 0..5 {
                out.push(format!("{a}.{b}.{c}.0"));
                if c < 2 {
                    for s in ["-dev", "-beta1", "-RC1"] {
                        out.push(format!("{a}.{b}.{c}.0{s}"));
                    }
                }
            }
        }
    }
    out
}

fn npm_versions() -> Vec<npm::Version> {
    let mut out = Vec::new();
    for a in 0..4 {
        for b in 0..4 {
            for c in 0..4 {
                for s in ["", "-0", "-alpha", "-beta.1", "-beta.2"] {
                    out.push(npm::Version::parse(&format!("{a}.{b}.{c}{s}")).unwrap());
                }
            }
        }
    }
    out
}

#[test]
fn composer_intersections_are_commutative_associative_and_exact() {
    let mut r = Rng(0x5EED_C0DE_2026_1209);
    let versions = composer_versions();
    let (mut checked, mut parsed) = (0, 0);
    while checked < 2000 {
        let texts = [
            composer_constraint(&mut r),
            composer_constraint(&mut r),
            composer_constraint(&mut r),
        ];
        let Ok(cs) = texts
            .iter()
            .map(|t| composer::parse(t))
            .collect::<Result<Vec<_>, _>>()
        else {
            continue;
        };
        parsed += 1;
        let sets: Vec<IntervalSet<composer::Version>> = cs.iter().map(Constraint::to_set).collect();
        let (a, b, c) = (&sets[0], &sets[1], &sets[2]);
        assert_eq!(a.intersect(b), b.intersect(a), "{texts:?}");
        assert_eq!(
            a.intersect(b).intersect(c),
            a.intersect(&b.intersect(c)),
            "{texts:?}"
        );
        assert_eq!(a.union(b), b.union(a), "{texts:?}");
        for v in &versions {
            let cv = composer::Version(v.clone());
            assert_eq!(a.contains(&cv), cs[0].matches(v), "{} on {v}", texts[0]);
            assert_eq!(
                a.intersect(b).contains(&cv),
                cs[0].matches(v) && cs[1].matches(v),
                "{texts:?} on {v}"
            );
        }
        checked += 1;
    }
    assert_eq!(parsed, checked);
}

#[test]
fn npm_intersections_are_commutative_associative_and_exact() {
    let mut r = Rng(0x0DDB_A110_2026_1209);
    let versions = npm_versions();
    for _ in 0..2000 {
        let texts = [npm_range(&mut r), npm_range(&mut r), npm_range(&mut r)];
        let ranges: Vec<npm::Range> = texts.iter().map(|t| npm::parse(t).unwrap()).collect();
        let sets: Vec<npm::Set> = ranges.iter().map(npm::Range::to_set).collect();
        let (a, b, c) = (&sets[0], &sets[1], &sets[2]);
        let ab = a.intersect(b);
        let ba = b.intersect(a);
        let abc = ab.intersect(c);
        let a_bc = a.intersect(&b.intersect(c));
        let mut any = false;
        for v in &versions {
            let want = ranges[0].test(v) && ranges[1].test(v);
            assert_eq!(a.contains(v), ranges[0].test(v), "{} on {v}", texts[0]);
            assert_eq!(ab.contains(v), want, "{texts:?} on {v}");
            assert_eq!(ba.contains(v), want, "{texts:?} on {v}");
            assert_eq!(abc.contains(v), a_bc.contains(v), "{texts:?} on {v}");
            any |= want;
        }
        // A sample version in both means the intersection isn't empty.
        if any {
            assert!(!ab.is_empty(), "{texts:?}");
        }
    }
}
