//! A JSON Schema (draft 2020-12) validator for the keywords VELTRIX's IPC schemas use (Engine
//! Spec §4.4; backlog E04-05; owner decision 2026-11-30: no validator crate).
//!
//! Supported: `type`, `enum`, `const`, `properties`, `required`, `additionalProperties`,
//! `items`, `minItems`, `maxItems`, `minimum`, `maximum`, `minLength`, `maxLength`, `anyOf`,
//! and `$ref` to `#` or
//! `#/$defs/<name>`. Annotations (`description`, `default`, `title`) are ignored. Any other
//! keyword is reported as a schema error rather than silently ignored; the schema generator
//! (`packages/ipc-types/scripts/generate.mjs`) refuses such keywords in the first place.
//!
//! For the catalogue bundle's schemas (E12-02; owner decision 2026-12-09: extend this validator
//! rather than add a crate) it also supports `pattern` (the `regex` crate's syntax, which covers
//! the catalogue's patterns; unanchored, as JSON Schema says), `format` (asserted for `date` and
//! `date-time`, an annotation otherwise), `uniqueItems`, `minProperties`, `maxProperties`,
//! `propertyNames`, `allOf`, `oneOf`, `not`, `if` / `then` / `else`, and `$ref` to another
//! schema document by name (`common.schema.json#/$defs/<name>`, see [`validate_in`]).
//!
//! For the `.veltrix/` schemas (E13-02; owner decision 2026-12-09) it also supports
//! `unevaluatedProperties` (each check returns the properties it evaluated: `properties`,
//! `additionalProperties`, `allOf`, the matching `anyOf` / `oneOf` branches, `if` / `then` /
//! `else` and `$ref`), and `exclusiveMinimum` / `exclusiveMaximum`. Each violation names its
//! keyword, and an unknown field lists the names allowed there.
//!
//! Tested against the official JSON-Schema-Test-Suite for these keywords
//! (`tests/json_schema_suite.rs`).

use std::sync::OnceLock;

use serde_json::{Map, Value};

/// One reason a value doesn't match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// JSON Pointer to the offending value (`""` for the root).
    pub path: String,
    /// What's wrong, in one sentence.
    pub message: String,
    /// The keyword that failed (`additionalProperties`, `pattern`…).
    pub keyword: String,
    /// For an unknown field: the field names the schema allows there, to suggest one.
    pub allowed: Vec<String>,
}

/// Property names a schema evaluated at one instance location (for `unevaluatedProperties`).
type Evaluated = std::collections::BTreeSet<String>;

const ANNOTATIONS: &[&str] = &[
    "description",
    "default",
    "title",
    "$schema",
    "$id",
    "$comment",
];
const MAX_DEPTH: usize = 64;

/// The IPC bundle's definitions, embedded at build time.
const BUNDLE: &str = include_str!("../../../packages/ipc-types/bundle.json");

/// The parsed IPC bundle.
pub fn ipc_bundle() -> &'static Value {
    static PARSED: OnceLock<Value> = OnceLock::new();
    PARSED.get_or_init(|| serde_json::from_str(BUNDLE).unwrap_or(Value::Null))
}

/// Validates `value` against the bundle definition `name` (such as `AuditListInput`).
pub fn validate_ipc(name: &str, value: &Value) -> Vec<Violation> {
    let schema = Value::Object(Map::from_iter([(
        "$ref".to_owned(),
        Value::String(format!("#/$defs/{name}")),
    )]));
    validate(ipc_bundle(), &schema, value)
}

/// Validates `value` against `schema`, resolving `$ref`s within `root`.
pub fn validate(root: &Value, schema: &Value, value: &Value) -> Vec<Violation> {
    run(&Ctx { root, docs: &[] }, schema, value)
}

/// Validates `value` against the schema document `schema`, resolving `$ref`s within it and,
/// for `name#…` references, in the named documents of `docs` (such as
/// `("common.schema.json", …)`).
pub fn validate_in(docs: &[(&str, &Value)], schema: &Value, value: &Value) -> Vec<Violation> {
    run(&Ctx { root: schema, docs }, schema, value)
}

/// Validates `value` against `schema`, a part of the document `root` (such as one of its
/// `$defs`): `$ref`s resolve within `root` and, by name, in `docs`.
pub fn validate_at(
    docs: &[(&str, &Value)],
    root: &Value,
    schema: &Value,
    value: &Value,
) -> Vec<Violation> {
    run(&Ctx { root, docs }, schema, value)
}

fn run(ctx: &Ctx<'_>, schema: &Value, value: &Value) -> Vec<Violation> {
    let mut out = Vec::new();
    check(ctx, schema, value, "", 0, &mut out);
    out
}

/// Where `$ref`s resolve: the current document, and other documents by name.
struct Ctx<'a> {
    root: &'a Value,
    docs: &'a [(&'a str, &'a Value)],
}

fn add(out: &mut Vec<Violation>, path: &str, message: String) {
    out.push(Violation {
        path: path.to_owned(),
        message,
        keyword: String::new(),
        allowed: Vec::new(),
    });
}

fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) if is_integer(n) => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn is_integer(n: &serde_json::Number) -> bool {
    n.is_i64()
        || n.is_u64()
        || n.as_f64()
            .is_some_and(|f| f.is_finite() && f.fract() == 0.0)
}

fn has_type(v: &Value, t: &str) -> bool {
    match t {
        "number" => v.is_number(),
        "integer" => matches!(v, Value::Number(n) if is_integer(n)),
        other => type_name(v) == other,
    }
}

/// JSON Schema equality: numbers compare by value (1 == 1.0), objects ignore key order.
fn json_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => match (x.as_i64(), y.as_i64()) {
            (Some(i), Some(j)) => i == j,
            _ => match (x.as_u64(), y.as_u64()) {
                (Some(i), Some(j)) => i == j,
                _ => x.as_f64() == y.as_f64(),
            },
        },
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| json_eq(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k).is_some_and(|w| json_eq(v, w)))
        }
        _ => a == b,
    }
}

/// `n` compared with `bound`: below (-1), equal (0) or above (1), exactly for integers.
fn compare(n: &serde_json::Number, bound: &serde_json::Number) -> Option<i8> {
    let ord = if let (Some(a), Some(b)) = (n.as_i64(), bound.as_i64()) {
        a.cmp(&b)
    } else if let (Some(a), Some(b)) = (n.as_u64(), bound.as_u64()) {
        a.cmp(&b)
    } else {
        n.as_f64()?.partial_cmp(&bound.as_f64()?)?
    };
    Some(ord as i8)
}

fn pointer(path: &str, key: &str) -> String {
    format!("{path}/{}", key.replace('~', "~0").replace('/', "~1"))
}

/// The schema `reference` names, and the document it's in: `#` or `#/$defs/<name>` in the
/// current document, or the same after another document's name (`common.schema.json#/…`).
fn resolve<'a>(ctx: &Ctx<'a>, reference: &str) -> Option<(&'a Value, &'a Value)> {
    let (doc, fragment) = reference.split_once('#')?;
    let root = if doc.is_empty() {
        ctx.root
    } else {
        ctx.docs.iter().find(|(name, _)| *name == doc)?.1
    };
    if fragment.is_empty() {
        return Some((root, root));
    }
    // A URI fragment holding a JSON Pointer: percent-decode, then undo ~1 and ~0.
    let name = percent_decode(fragment.strip_prefix("/$defs/")?)?;
    let name = name.replace("~1", "/").replace("~0", "~");
    Some((root.get("$defs")?.get(&name)?, root))
}

fn percent_decode(s: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(s.len());
    let mut it = s.bytes();
    while let Some(b) = it.next() {
        if b == b'%' {
            let hi = (it.next()? as char).to_digit(16)?;
            let lo = (it.next()? as char).to_digit(16)?;
            bytes.push((hi * 16 + lo) as u8);
        } else {
            bytes.push(b);
        }
    }
    String::from_utf8(bytes).ok()
}

/// A non-negative whole number, written as an integer or as a decimal like 2.0.
fn whole(kw: &Value) -> Option<u64> {
    kw.as_u64().or_else(|| {
        kw.as_f64()
            .filter(|f| *f >= 0.0 && f.fract() == 0.0)
            .map(|f| f as u64)
    })
}

/// Checks `v` against `schema`, adding violations to `out`; returns the property names of `v`
/// the schema evaluated (JSON Schema's annotations, which `unevaluatedProperties` reads).
fn check(
    ctx: &Ctx<'_>,
    schema: &Value,
    v: &Value,
    path: &str,
    depth: usize,
    out: &mut Vec<Violation>,
) -> Evaluated {
    let mut evaluated = Evaluated::new();
    if depth > MAX_DEPTH {
        add(out, path, "the schema nests too deeply".into());
        return evaluated;
    }
    let schema = match schema {
        Value::Bool(true) => return evaluated,
        Value::Bool(false) => {
            add(out, path, "no value is allowed here".into());
            return evaluated;
        }
        Value::Object(s) => s,
        _ => {
            add(out, path, "invalid schema".into());
            return evaluated;
        }
    };
    for (key, kw) in schema {
        let start = out.len();
        match key.as_str() {
            "$ref" => match kw.as_str().and_then(|r| resolve(ctx, r)) {
                Some((target, doc)) => {
                    let inner = Ctx {
                        root: doc,
                        docs: ctx.docs,
                    };
                    evaluated.extend(check(&inner, target, v, path, depth + 1, out));
                }
                None => add(out, path, format!("schema error: unresolvable $ref {kw}")),
            },
            "type" => {
                let ok = match kw {
                    Value::String(t) => has_type(v, t),
                    Value::Array(ts) => ts.iter().filter_map(Value::as_str).any(|t| has_type(v, t)),
                    _ => false,
                };
                if !ok {
                    add(
                        out,
                        path,
                        format!("must be {}, not {}", type_text(kw), type_name(v)),
                    );
                }
            }
            "enum" => {
                let allowed = kw.as_array().map(Vec::as_slice).unwrap_or_default();
                if !allowed.iter().any(|a| json_eq(a, v)) {
                    let list: Vec<String> = allowed.iter().map(Value::to_string).collect();
                    add(out, path, format!("must be one of {}", list.join(", ")));
                }
            }
            "const" => {
                if !json_eq(kw, v) {
                    add(out, path, format!("must be {kw}"));
                }
            }
            "properties" => {
                if let (Some(props), Value::Object(obj)) = (kw.as_object(), v) {
                    for (name, sub) in props {
                        if let Some(item) = obj.get(name) {
                            check(ctx, sub, item, &pointer(path, name), depth + 1, out);
                            evaluated.insert(name.clone());
                        }
                    }
                }
            }
            "required" => {
                if let Value::Object(obj) = v {
                    for name in kw
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                    {
                        if !obj.contains_key(name) {
                            add(out, &pointer(path, name), "is required".into());
                        }
                    }
                }
            }
            "additionalProperties" => {
                if let Value::Object(obj) = v {
                    let known = schema.get("properties").and_then(Value::as_object);
                    for (name, item) in obj {
                        if known.is_some_and(|k| k.contains_key(name)) {
                            continue;
                        }
                        evaluated.insert(name.clone());
                        match kw {
                            Value::Bool(false) => {
                                add(out, &pointer(path, name), "isn't an allowed field".into());
                                if let Some(last) = out.last_mut() {
                                    last.allowed = known
                                        .map(|k| k.keys().cloned().collect())
                                        .unwrap_or_default();
                                }
                            }
                            other => {
                                check(ctx, other, item, &pointer(path, name), depth + 1, out);
                            }
                        }
                    }
                }
            }
            "items" => {
                if let Value::Array(items) = v {
                    for (i, item) in items.iter().enumerate() {
                        check(ctx, kw, item, &format!("{path}/{i}"), depth + 1, out);
                    }
                }
            }
            "minimum" | "maximum" => {
                if let (Value::Number(n), Some(bound)) = (v, kw.as_number()) {
                    let ord = compare(n, bound);
                    let bad = match key.as_str() {
                        "minimum" => ord == Some(-1),
                        _ => ord == Some(1),
                    };
                    if bad {
                        let word = if key == "minimum" {
                            "at least"
                        } else {
                            "at most"
                        };
                        add(out, path, format!("must be {word} {bound}"));
                    }
                }
            }
            "exclusiveMinimum" | "exclusiveMaximum" => {
                if let (Value::Number(n), Some(bound)) = (v, kw.as_number()) {
                    let ord = compare(n, bound);
                    let (bad, word) = if key == "exclusiveMinimum" {
                        (ord != Some(1), "more than")
                    } else {
                        (ord != Some(-1), "less than")
                    };
                    if bad {
                        add(out, path, format!("must be {word} {bound}"));
                    }
                }
            }
            "minLength" | "maxLength" => {
                if let (Value::String(s), Some(limit)) = (v, whole(kw)) {
                    // Length in Unicode code points, as JSON Schema defines it.
                    let len = s.chars().count() as u64;
                    if key == "minLength" && len < limit {
                        add(out, path, format!("must be at least {limit} characters"));
                    } else if key == "maxLength" && len > limit {
                        add(out, path, format!("must be at most {limit} characters"));
                    }
                }
            }
            "minItems" | "maxItems" => {
                if let (Value::Array(items), Some(limit)) = (v, whole(kw)) {
                    let len = items.len() as u64;
                    if key == "minItems" && len < limit {
                        add(out, path, format!("must have at least {limit} items"));
                    } else if key == "maxItems" && len > limit {
                        add(out, path, format!("must have at most {limit} items"));
                    }
                }
            }
            "anyOf" => {
                let options = kw.as_array().map(Vec::as_slice).unwrap_or_default();
                // Every branch is tried: each one that matches contributes its annotations.
                let mut any = false;
                for sub in options {
                    let (ok, ev) = attempt(ctx, sub, v, path, depth);
                    if ok {
                        any = true;
                        evaluated.extend(ev);
                    }
                }
                if !any {
                    no_form_matched(ctx, options, v, path, depth, out);
                }
            }
            "pattern" => {
                if let Value::String(text) = v {
                    match kw.as_str().map(regex::Regex::new) {
                        Some(Ok(re)) => {
                            if !re.is_match(text) {
                                add(out, path, format!("must match {kw}"));
                            }
                        }
                        _ => add(out, path, format!("schema error: invalid pattern {kw}")),
                    }
                }
            }
            "format" => {
                if let (Value::String(text), Some(f)) = (v, kw.as_str()) {
                    let ok = match f {
                        "date" => is_date(text),
                        "date-time" => is_date_time(text),
                        // Other formats are annotations only.
                        _ => true,
                    };
                    if !ok {
                        add(out, path, format!("must be a valid {f}"));
                    }
                }
            }
            "uniqueItems" => {
                if let (Value::Array(items), Some(true)) = (v, kw.as_bool()) {
                    let dup = items
                        .iter()
                        .enumerate()
                        .any(|(i, a)| items[i + 1..].iter().any(|b| json_eq(a, b)));
                    if dup {
                        add(out, path, "must not repeat items".into());
                    }
                }
            }
            "minProperties" | "maxProperties" => {
                if let (Value::Object(obj), Some(limit)) = (v, whole(kw)) {
                    let len = obj.len() as u64;
                    if key == "minProperties" && len < limit {
                        add(out, path, format!("must have at least {limit} fields"));
                    } else if key == "maxProperties" && len > limit {
                        add(out, path, format!("must have at most {limit} fields"));
                    }
                }
            }
            "propertyNames" => {
                if let Value::Object(obj) = v {
                    for name in obj.keys() {
                        let mut tmp = Vec::new();
                        check(
                            ctx,
                            kw,
                            &Value::String(name.clone()),
                            path,
                            depth + 1,
                            &mut tmp,
                        );
                        if !tmp.is_empty() {
                            add(out, &pointer(path, name), "isn't an allowed name".into());
                        }
                    }
                }
            }
            "allOf" => {
                for sub in kw.as_array().map(Vec::as_slice).unwrap_or_default() {
                    evaluated.extend(check(ctx, sub, v, path, depth + 1, out));
                }
            }
            "oneOf" => {
                let options = kw.as_array().map(Vec::as_slice).unwrap_or_default();
                let matching: Vec<Evaluated> = options
                    .iter()
                    .map(|sub| attempt(ctx, sub, v, path, depth))
                    .filter(|(ok, _)| *ok)
                    .map(|(_, ev)| ev)
                    .collect();
                match matching.len() {
                    1 => evaluated.extend(matching.into_iter().flatten()),
                    0 => no_form_matched(ctx, options, v, path, depth, out),
                    _ => add(
                        out,
                        path,
                        "matches more than one of the allowed forms".into(),
                    ),
                }
            }
            "not" => {
                if passes(ctx, kw, v, path, depth) {
                    add(out, path, "matches a form that isn't allowed".into());
                }
            }
            "if" => {
                let (ok, ev) = attempt(ctx, kw, v, path, depth);
                let branch = if ok {
                    evaluated.extend(ev);
                    schema.get("then")
                } else {
                    schema.get("else")
                };
                if let Some(b) = branch {
                    evaluated.extend(check(ctx, b, v, path, depth + 1, out));
                }
            }
            // After every other keyword of this schema (below).
            "unevaluatedProperties" => {}
            // Applied through `if`; on their own they do nothing.
            "then" | "else" => {}
            "$defs" => {}
            k if ANNOTATIONS.contains(&k) => {}
            other => add(
                out,
                path,
                format!("schema error: unsupported keyword {other}"),
            ),
        }
        for violation in &mut out[start..] {
            if violation.keyword.is_empty() {
                violation.keyword.clone_from(key);
            }
        }
    }
    if let (Some(kw), Value::Object(obj)) = (schema.get("unevaluatedProperties"), v) {
        let start = out.len();
        for (name, item) in obj {
            if evaluated.contains(name) {
                continue;
            }
            match kw {
                Value::Bool(false) => {
                    add(out, &pointer(path, name), "isn't an allowed field".into());
                    if let Some(last) = out.last_mut() {
                        let mut names = Evaluated::new();
                        declared(ctx, &Value::Object(schema.clone()), depth, &mut names);
                        last.allowed = names.into_iter().collect();
                    }
                }
                other => {
                    check(ctx, other, item, &pointer(path, name), depth + 1, out);
                }
            }
        }
        for violation in &mut out[start..] {
            if violation.keyword.is_empty() {
                violation.keyword = "unevaluatedProperties".into();
            }
        }
        evaluated.extend(obj.keys().cloned());
    }
    evaluated
}

/// The property names `schema` declares for an object, through `$ref`, `allOf`, `anyOf`,
/// `oneOf` and `if` / `then` / `else` (for suggesting a field name).
fn declared(ctx: &Ctx<'_>, schema: &Value, depth: usize, names: &mut Evaluated) {
    if depth > MAX_DEPTH {
        return;
    }
    let Some(s) = schema.as_object() else {
        return;
    };
    if let Some(props) = s.get("properties").and_then(Value::as_object) {
        names.extend(props.keys().cloned());
    }
    if let Some((target, doc)) = s
        .get("$ref")
        .and_then(Value::as_str)
        .and_then(|r| resolve(ctx, r))
    {
        let inner = Ctx {
            root: doc,
            docs: ctx.docs,
        };
        declared(&inner, target, depth + 1, names);
    }
    for k in ["allOf", "anyOf", "oneOf"] {
        for sub in s.get(k).and_then(Value::as_array).into_iter().flatten() {
            declared(ctx, sub, depth + 1, names);
        }
    }
    for k in ["if", "then", "else"] {
        if let Some(sub) = s.get(k) {
            declared(ctx, sub, depth + 1, names);
        }
    }
}

/// Reports a value that matches none of `options`: the problems of the one option it came
/// closest to (fewest problems), which says what to fix; or, when several are equally close,
/// that it matches none of them.
fn no_form_matched(
    ctx: &Ctx<'_>,
    options: &[Value],
    v: &Value,
    path: &str,
    depth: usize,
    out: &mut Vec<Violation>,
) {
    let tries: Vec<Vec<Violation>> = options
        .iter()
        .map(|sub| {
            let mut tmp = Vec::new();
            check(ctx, sub, v, path, depth + 1, &mut tmp);
            tmp
        })
        .collect();
    let best = tries.iter().map(Vec::len).min().unwrap_or(0);
    let closest: Vec<&Vec<Violation>> = tries.iter().filter(|t| t.len() == best).collect();
    match closest.as_slice() {
        [only] if best > 0 => out.extend(only.iter().cloned()),
        _ => add(out, path, "doesn't match any of the allowed forms".into()),
    }
}

/// Whether `v` matches `schema`, and the properties it evaluated if so.
fn attempt(
    ctx: &Ctx<'_>,
    schema: &Value,
    v: &Value,
    path: &str,
    depth: usize,
) -> (bool, Evaluated) {
    let mut tmp = Vec::new();
    let ev = check(ctx, schema, v, path, depth + 1, &mut tmp);
    (tmp.is_empty(), ev)
}

/// Whether `v` matches `schema` (no violations).
fn passes(ctx: &Ctx<'_>, schema: &Value, v: &Value, path: &str, depth: usize) -> bool {
    let mut tmp = Vec::new();
    check(ctx, schema, v, path, depth + 1, &mut tmp);
    tmp.is_empty()
}

/// A full date, `YYYY-MM-DD` (RFC 3339 `full-date`), that exists in the calendar.
fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| -> Option<u32> {
        let part = s.get(r)?;
        part.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    let (Some(y), Some(m), Some(d)) = (num(0..4), num(5..7), num(8..10)) else {
        return false;
    };
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&d)
}

/// An RFC 3339 `date-time`: a date, `T`, a time with optional fractional seconds, and `Z` or
/// an offset. Leap seconds are accepted as `:60`.
fn is_date_time(s: &str) -> bool {
    let Some((date, time)) = s.split_once(['T', 't']) else {
        return false;
    };
    if !is_date(date) {
        return false;
    }
    let (clock, offset) = if let Some(c) = time.strip_suffix(['Z', 'z']) {
        (c, None)
    } else {
        match time.rfind(['+', '-']) {
            Some(i) => (&time[..i], Some(&time[i + 1..])),
            None => return false,
        }
    };
    let two = |p: &str, max: u32| {
        p.len() == 2
            && p.bytes().all(|c| c.is_ascii_digit())
            && p.parse::<u32>().is_ok_and(|n| n <= max)
    };
    let (hms, frac) = match clock.split_once('.') {
        Some((h, f)) => (h, Some(f)),
        None => (clock, None),
    };
    if frac.is_some_and(|f| f.is_empty() || !f.bytes().all(|c| c.is_ascii_digit())) {
        return false;
    }
    let parts: Vec<&str> = hms.split(':').collect();
    if parts.len() != 3 || !two(parts[0], 23) || !two(parts[1], 59) || !two(parts[2], 60) {
        return false;
    }
    match offset {
        None => true,
        Some(o) => match o.split_once(':') {
            Some((h, m)) => two(h, 23) && two(m, 59),
            None => false,
        },
    }
}

fn type_text(kw: &Value) -> String {
    match kw {
        Value::Array(ts) => ts
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" or "),
        other => other.as_str().unwrap_or("?").to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ipc_inputs_are_checked_including_limits() {
        assert!(validate_ipc("AuditListInput", &json!({"limit": 500})).is_empty());
        let v = validate_ipc("AuditListInput", &json!({"limit": 501, "extra": true}));
        let paths: Vec<&str> = v.iter().map(|x| x.path.as_str()).collect();
        assert_eq!(paths, ["/extra", "/limit"], "{v:?}");
        assert_eq!(v[1].message, "must be at most 500");
        let v = validate_ipc("EngineShutdownInput", &json!({}));
        assert_eq!(v[0].path, "/mode");
        assert_eq!(v[0].message, "is required");
    }

    #[test]
    fn dates_and_times_are_checked_when_asserted() {
        for ok in ["2026-12-09", "2024-02-29", "2000-02-29"] {
            assert!(is_date(ok), "{ok}");
        }
        for bad in [
            "2026-13-01",
            "2023-02-29",
            "1900-02-29",
            "2026-1-01",
            "2026-12-32",
            "26-12-09",
            "2026-12-0a",
        ] {
            assert!(!is_date(bad), "{bad}");
        }
        for ok in [
            "2026-12-09T10:00:00Z",
            "2026-12-09T10:00:00.123Z",
            "2026-12-09t10:00:00+01:00",
            "2016-12-31T23:59:60Z",
        ] {
            assert!(is_date_time(ok), "{ok}");
        }
        for bad in [
            "2026-12-09",
            "2026-12-09T24:00:00Z",
            "2026-12-09T10:00Z",
            "2026-12-09T10:00:00",
            "2026-12-09T10:00:00.Z",
            "2026-12-09T10:00:00+0100",
        ] {
            assert!(!is_date_time(bad), "{bad}");
        }
        let schema = json!({ "format": "date" });
        assert!(validate(&schema, &schema, &json!("2026-02-30")).len() == 1);
        // Other formats are annotations.
        let schema = json!({ "format": "uri" });
        assert!(validate(&schema, &schema, &json!("not a uri")).is_empty());
    }

    #[test]
    fn references_reach_other_documents_by_name() {
        let common = json!({ "$defs": { "id": { "type": "string", "pattern": "^[a-z]+$" } } });
        let schema = json!({ "type": "object", "properties": { "id": { "$ref": "common.schema.json#/$defs/id" } } });
        let docs = [("common.schema.json", &common)];
        assert!(validate_in(&docs, &schema, &json!({ "id": "php" })).is_empty());
        let v = validate_in(&docs, &schema, &json!({ "id": "PHP" }));
        assert_eq!(v[0].path, "/id");
        let v = validate_in(&[], &schema, &json!({ "id": "php" }));
        assert!(v[0].message.starts_with("schema error"), "{v:?}");
    }

    #[test]
    fn every_bundle_definition_uses_only_supported_keywords() {
        let defs = ipc_bundle()["$defs"].as_object().unwrap();
        assert!(defs.len() > 20);
        for (name, schema) in defs {
            // Validating anything surfaces "unsupported keyword" errors from any branch the
            // value reaches; walking with null reaches the top level of every definition.
            let errs = validate(ipc_bundle(), schema, &Value::Null);
            assert!(
                errs.iter().all(|e| !e.message.starts_with("schema error")),
                "{name}: {errs:?}"
            );
        }
    }
}
