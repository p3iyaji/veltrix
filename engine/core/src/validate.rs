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
}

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
    let mut out = Vec::new();
    check(root, schema, value, "", 0, &mut out);
    out
}

fn add(out: &mut Vec<Violation>, path: &str, message: String) {
    out.push(Violation {
        path: path.to_owned(),
        message,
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

fn resolve<'a>(root: &'a Value, reference: &str) -> Option<&'a Value> {
    if reference == "#" {
        return Some(root);
    }
    // A URI fragment holding a JSON Pointer: percent-decode, then undo ~1 and ~0.
    let name = percent_decode(reference.strip_prefix("#/$defs/")?)?;
    let name = name.replace("~1", "/").replace("~0", "~");
    root.get("$defs")?.get(&name)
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

fn check(
    root: &Value,
    schema: &Value,
    v: &Value,
    path: &str,
    depth: usize,
    out: &mut Vec<Violation>,
) {
    if depth > MAX_DEPTH {
        add(out, path, "the schema nests too deeply".into());
        return;
    }
    let schema = match schema {
        Value::Bool(true) => return,
        Value::Bool(false) => return add(out, path, "no value is allowed here".into()),
        Value::Object(s) => s,
        _ => return add(out, path, "invalid schema".into()),
    };
    for (key, kw) in schema {
        match key.as_str() {
            "$ref" => match kw.as_str().and_then(|r| resolve(root, r)) {
                Some(target) => check(root, target, v, path, depth + 1, out),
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
                            check(root, sub, item, &pointer(path, name), depth + 1, out);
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
                        match kw {
                            Value::Bool(false) => {
                                add(out, &pointer(path, name), "isn't an allowed field".into())
                            }
                            other => check(root, other, item, &pointer(path, name), depth + 1, out),
                        }
                    }
                }
            }
            "items" => {
                if let Value::Array(items) = v {
                    for (i, item) in items.iter().enumerate() {
                        check(root, kw, item, &format!("{path}/{i}"), depth + 1, out);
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
                let any = options.iter().any(|sub| {
                    let mut tmp = Vec::new();
                    check(root, sub, v, path, depth + 1, &mut tmp);
                    tmp.is_empty()
                });
                if !any {
                    add(out, path, "doesn't match any of the allowed forms".into());
                }
            }
            "$defs" => {}
            k if ANNOTATIONS.contains(&k) => {}
            other => add(
                out,
                path,
                format!("schema error: unsupported keyword {other}"),
            ),
        }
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
