//! The engine's JSON Schema validator against the official JSON-Schema-Test-Suite (draft
//! 2020-12) for the keywords it supports (backlog E04-05; the catalogue's keywords from E12-02, the .veltrix schemas' from E13-02). Cases whose schema uses a keyword
//! the validator doesn't support are skipped and counted; the IPC schemas can't use those
//! keywords (the generator refuses them).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::Value;
use veltrix_core::validate::validate;

const FILES: &[(&str, &str)] = &[
    (
        "type",
        include_str!("fixtures/json-schema-test-suite/type.json"),
    ),
    (
        "enum",
        include_str!("fixtures/json-schema-test-suite/enum.json"),
    ),
    (
        "const",
        include_str!("fixtures/json-schema-test-suite/const.json"),
    ),
    (
        "properties",
        include_str!("fixtures/json-schema-test-suite/properties.json"),
    ),
    (
        "required",
        include_str!("fixtures/json-schema-test-suite/required.json"),
    ),
    (
        "additionalProperties",
        include_str!("fixtures/json-schema-test-suite/additionalProperties.json"),
    ),
    (
        "items",
        include_str!("fixtures/json-schema-test-suite/items.json"),
    ),
    (
        "minimum",
        include_str!("fixtures/json-schema-test-suite/minimum.json"),
    ),
    (
        "maximum",
        include_str!("fixtures/json-schema-test-suite/maximum.json"),
    ),
    (
        "minLength",
        include_str!("fixtures/json-schema-test-suite/minLength.json"),
    ),
    (
        "maxLength",
        include_str!("fixtures/json-schema-test-suite/maxLength.json"),
    ),
    (
        "minItems",
        include_str!("fixtures/json-schema-test-suite/minItems.json"),
    ),
    (
        "maxItems",
        include_str!("fixtures/json-schema-test-suite/maxItems.json"),
    ),
    (
        "anyOf",
        include_str!("fixtures/json-schema-test-suite/anyOf.json"),
    ),
    (
        "ref",
        include_str!("fixtures/json-schema-test-suite/ref.json"),
    ),
    (
        "pattern",
        include_str!("fixtures/json-schema-test-suite/pattern.json"),
    ),
    (
        "uniqueItems",
        include_str!("fixtures/json-schema-test-suite/uniqueItems.json"),
    ),
    (
        "minProperties",
        include_str!("fixtures/json-schema-test-suite/minProperties.json"),
    ),
    (
        "propertyNames",
        include_str!("fixtures/json-schema-test-suite/propertyNames.json"),
    ),
    (
        "oneOf",
        include_str!("fixtures/json-schema-test-suite/oneOf.json"),
    ),
    (
        "allOf",
        include_str!("fixtures/json-schema-test-suite/allOf.json"),
    ),
    (
        "if-then-else",
        include_str!("fixtures/json-schema-test-suite/if-then-else.json"),
    ),
    (
        "unevaluatedProperties",
        include_str!("fixtures/json-schema-test-suite/unevaluatedProperties.json"),
    ),
    (
        "not",
        include_str!("fixtures/json-schema-test-suite/not.json"),
    ),
];

const SUPPORTED: &[&str] = &[
    "type",
    "enum",
    "const",
    "properties",
    "required",
    "additionalProperties",
    "items",
    "minItems",
    "maxItems",
    "minimum",
    "maximum",
    "minLength",
    "maxLength",
    "anyOf",
    "pattern",
    "uniqueItems",
    "minProperties",
    "maxProperties",
    "propertyNames",
    "allOf",
    "oneOf",
    "not",
    "if",
    "then",
    "else",
    "unevaluatedProperties",
    "exclusiveMinimum",
    "exclusiveMaximum",
    "$ref",
    "$defs",
    "description",
    "default",
    "title",
    "$comment",
];

/// Whether a test case's `compatibility` includes draft 2020-12.
fn for_2020(compat: Option<&str>) -> bool {
    let Some(c) = compat else { return true };
    let parts: Vec<&str> = c.split(',').map(str::trim).collect();
    let ranges: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|p| !p.starts_with('='))
        .collect();
    let exact = parts.contains(&"=2020");
    let in_range = !ranges.is_empty()
        && ranges.iter().all(|p| match p.strip_prefix("<=") {
            Some(max) => 2020 <= max.parse::<u32>().unwrap_or(0),
            None => 2020 >= p.parse::<u32>().unwrap_or(u32::MAX),
        });
    exact || in_range
}

/// Whether every keyword in `schema` (recursively) is one the validator supports, and every
/// `$ref` is local (`#` or `#/$defs/<name>`).
fn supported(schema: &Value) -> bool {
    match schema {
        Value::Bool(_) => true,
        Value::Object(map) => map.iter().all(|(k, v)| {
            if !SUPPORTED.contains(&k.as_str()) {
                return false;
            }
            match k.as_str() {
                "$ref" => v.as_str().is_some_and(|r| {
                    r == "#" || (r.starts_with("#/$defs/") && !r[8..].contains('/'))
                }),
                "properties" | "$defs" => v.as_object().is_some_and(|m| m.values().all(supported)),
                "items"
                | "additionalProperties"
                | "propertyNames"
                | "not"
                | "if"
                | "then"
                | "else"
                | "unevaluatedProperties" => supported(v),
                "anyOf" | "allOf" | "oneOf" => {
                    v.as_array().is_some_and(|a| a.iter().all(supported))
                }
                _ => true,
            }
        }),
        _ => false,
    }
}

#[test]
fn official_test_suite_for_the_supported_keywords() {
    let (mut run, mut skipped, mut failures) = (0, 0, Vec::new());
    for (file, text) in FILES {
        let doc: Value = serde_json::from_str(text).unwrap();
        for group in doc["tests"].as_array().unwrap() {
            if !for_2020(group["compatibility"].as_str()) {
                continue;
            }
            let schema = &group["schema"];
            if !supported(schema) {
                skipped += group["tests"].as_array().unwrap().len();
                continue;
            }
            for case in group["tests"].as_array().unwrap() {
                if !for_2020(case["compatibility"].as_str()) {
                    continue;
                }
                run += 1;
                let valid = validate(schema, schema, &case["data"]).is_empty();
                if valid != case["valid"].as_bool().unwrap() {
                    failures.push(format!(
                        "{file}: {} / {}",
                        group["description"], case["description"]
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} failure(s):\n{}",
        failures.len(),
        failures.join("\n")
    );
    // Most of the suite for these keywords must actually run.
    assert!(run >= 530, "only {run} cases ran ({skipped} skipped)");
    eprintln!(
        "JSON-Schema-Test-Suite: {run} cases passed, {skipped} skipped (unsupported keywords)"
    );
}
