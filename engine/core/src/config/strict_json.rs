//! Strict JSON for `.veltrix/` files (Config Spec §3.1, rules G003 and G004; E13-01).
//!
//! RFC 8259 JSON in UTF-8, refused when:
//! - the file is larger than 1 MiB (G004), checked before anything is parsed;
//! - it starts with a byte-order mark, or isn't valid UTF-8 (G003);
//! - an object has the same key twice, compared after unescaping, so `"a"` and `"\u0061"`
//!   clash (G003). Many parsers keep the last value silently; a hidden second key in a
//!   reviewed diff is a security problem;
//! - it isn't JSON at all: comments, trailing commas, lone surrogates, more than 128 levels of
//!   nesting (`S:json`).
//!
//! Only the first problem is reported: a file that can't be read has no structure to check.

use std::fmt;

use serde::de::{DeserializeSeed, Deserializer, Error as _, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

use super::{Finding, pointer_token};

/// Largest `.veltrix/` file (G004).
pub const MAX_SIZE: usize = 1 << 20;

/// Parses `bytes`, the contents of `file` (such as `.veltrix/project.json`), strictly.
pub fn parse(file: &str, bytes: &[u8]) -> Result<Value, Box<Finding>> {
    read(file, bytes).map_err(Box::new)
}

#[allow(clippy::result_large_err)] // boxed once, by `parse`
fn read(file: &str, bytes: &[u8]) -> Result<Value, Finding> {
    if bytes.len() > MAX_SIZE {
        return Err(Finding::error(
            file,
            "",
            "G004",
            "config.too_large",
            format!(
                "The file is {} bytes; configuration files can be at most 1 MiB ({MAX_SIZE} bytes).",
                bytes.len()
            ),
        ));
    }
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Err(Finding::error(
            file,
            "",
            "G003",
            "config.bom",
            "The file starts with a byte-order mark. Save it as UTF-8 without one.",
        ));
    }
    let text = std::str::from_utf8(bytes).map_err(|e| {
        let (line, column) = line_column(bytes, e.valid_up_to());
        Finding::error(
            file,
            "",
            "G003",
            "config.invalid_utf8",
            format!("The file isn't valid UTF-8 (line {line}, column {column})."),
        )
    })?;
    let mut de = serde_json::Deserializer::from_str(text);
    let value = Node {
        pointer: String::new(),
    }
    .deserialize(&mut de)
    .and_then(|v| de.end().map(|()| v))
    .map_err(|e| from_serde(file, &e))?;
    Ok(value)
}

/// Line and column (1-based, in characters) of byte offset `at`.
fn line_column(bytes: &[u8], at: usize) -> (usize, usize) {
    let before = &bytes[..at.min(bytes.len())];
    let line = before.iter().filter(|b| **b == b'\n').count() + 1;
    let start = before
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |i| i + 1);
    let column = String::from_utf8_lossy(&before[start..]).chars().count() + 1;
    (line, column)
}

/// The marker this parser puts before a duplicate-key error's pointer.
const DUPLICATE: &str = "\u{0}duplicate\u{0}";

fn from_serde(file: &str, e: &serde_json::Error) -> Finding {
    let text = e.to_string();
    if let Some(rest) = text.strip_prefix(DUPLICATE)
        && let Some((pointer, key)) = rest.split_once(DUPLICATE)
    {
        let key = key.split(" at line ").next().unwrap_or(key);
        return Finding::error(
            file,
            pointer,
            "G003",
            "config.duplicate_key",
            format!("The key \"{key}\" appears twice in the same object. Keep one."),
        );
    }
    Finding::error(
        file,
        "",
        "S:json",
        "config.invalid_json",
        format!(
            "The file isn't valid JSON: {} (line {}, column {}).",
            describe(e),
            e.line(),
            e.column()
        ),
    )
}

/// serde_json's message without its position, which the finding gives separately.
fn describe(e: &serde_json::Error) -> String {
    let text = e.to_string();
    text.split(" at line ").next().unwrap_or(&text).to_owned()
}

/// A JSON value at `pointer`, read with duplicate keys refused.
struct Node {
    pointer: String,
}

impl<'de> DeserializeSeed<'de> for Node {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Value, D::Error> {
        d.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Node {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_bool<E>(self, v: bool) -> Result<Value, E> {
        Ok(Value::Bool(v))
    }

    fn visit_i64<E>(self, v: i64) -> Result<Value, E> {
        Ok(Value::from(v))
    }

    fn visit_u64<E>(self, v: u64) -> Result<Value, E> {
        Ok(Value::from(v))
    }

    fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Value, E> {
        serde_json::Number::from_f64(v)
            .map(Value::Number)
            .ok_or_else(|| E::custom("a number that isn't finite"))
    }

    fn visit_str<E>(self, v: &str) -> Result<Value, E> {
        Ok(Value::String(v.to_owned()))
    }

    fn visit_string<E>(self, v: String) -> Result<Value, E> {
        Ok(Value::String(v))
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut out = Vec::new();
        while let Some(v) = seq.next_element_seed(Node {
            pointer: format!("{}/{}", self.pointer, out.len()),
        })? {
            out.push(v);
        }
        Ok(Value::Array(out))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut out = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            let pointer = format!("{}/{}", self.pointer, pointer_token(&key));
            if out.contains_key(&key) {
                return Err(A::Error::custom(format!(
                    "{DUPLICATE}{pointer}{DUPLICATE}{key}"
                )));
            }
            let value = map.next_value_seed(Node {
                pointer: pointer.clone(),
            })?;
            out.insert(key, value);
        }
        Ok(Value::Object(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FILE: &str = ".veltrix/project.json";

    fn rule(bytes: &[u8]) -> (String, String) {
        let f = parse(FILE, bytes).unwrap_err();
        (f.rule, f.pointer)
    }

    #[test]
    fn plain_json_is_read() {
        let v = parse(
            FILE,
            br#"{ "a": [1, 2.5, "x", null, true, {"b": {}}], "n": -3 }"#,
        )
        .unwrap();
        assert_eq!(
            v,
            json!({ "a": [1, 2.5, "x", null, true, {"b": {}}], "n": -3 })
        );
        assert_eq!(parse(FILE, b"[]").unwrap(), json!([]));
        // Escaped keys are unescaped.
        assert_eq!(
            parse(FILE, br#"{"\u00e9t\u00e9": 1}"#).unwrap(),
            json!({ "été": 1 })
        );
    }

    #[test]
    fn duplicate_keys_are_refused_with_their_pointer() {
        assert_eq!(rule(br#"{"a": 1, "a": 2}"#), ("G003".into(), "/a".into()));
        assert_eq!(
            rule(br#"{"stages": [{"id": "x"}, {"id": "y", "id": "z"}]}"#),
            ("G003".into(), "/stages/1/id".into())
        );
        // Compared after unescaping.
        assert_eq!(
            rule(br#"{"a": 1, "\u0061": 2}"#),
            ("G003".into(), "/a".into())
        );
        // Pointer tokens are escaped.
        assert_eq!(
            rule(br#"{"x": {"a/b~c": 1, "a/b~c": 2}}"#),
            ("G003".into(), "/x/a~1b~0c".into())
        );
        let f = parse(FILE, br#"{"timeout": "5m", "timeout": "1h"}"#).unwrap_err();
        assert_eq!(f.explanation_id, "config.duplicate_key");
        assert_eq!(
            f.message,
            "The key \"timeout\" appears twice in the same object. Keep one."
        );
        // The same key in different objects is fine.
        assert!(parse(FILE, br#"{"a": {"k": 1}, "b": {"k": 2}}"#).is_ok());
    }

    #[test]
    fn a_bom_and_invalid_utf8_are_refused() {
        assert_eq!(rule(b"\xEF\xBB\xBF{}"), ("G003".into(), String::new()));
        let f = parse(FILE, b"{\n  \"a\": \"\xC3\x28\"\n}").unwrap_err();
        assert_eq!(
            (f.rule.as_str(), f.explanation_id.as_str()),
            ("G003", "config.invalid_utf8")
        );
        assert!(f.message.contains("line 2, column 9"), "{}", f.message);
        // Outside strings too.
        assert_eq!(rule(b"{\xFF}").0, "G003");
    }

    #[test]
    fn files_over_one_mebibyte_are_refused_before_parsing() {
        let mut ok = b"\"".to_vec();
        ok.resize(MAX_SIZE - 1, b'a');
        ok.push(b'"');
        assert_eq!(ok.len(), MAX_SIZE);
        assert!(parse(FILE, &ok).is_ok());
        let mut big = ok.clone();
        big.insert(1, b'a');
        let f = parse(FILE, &big).unwrap_err();
        assert_eq!(
            (f.rule.as_str(), f.explanation_id.as_str()),
            ("G004", "config.too_large")
        );
        // Checked first: even a huge non-JSON file is G004.
        assert_eq!(rule(&vec![0xFF; MAX_SIZE + 1]).0, "G004");
    }

    #[test]
    fn anything_that_isnt_json_is_refused() {
        for bad in [
            &b"{\"a\": 1,}"[..],
            b"// comment\n{}",
            b"{'a': 1}",
            b"{\"a\": 1} {}",
            b"",
            b"{\"a\": \"\\ud800\"}",
            b"{\"a\": NaN}",
            b"[1, 2",
        ] {
            let f = parse(FILE, bad).unwrap_err();
            assert_eq!(f.rule, "S:json", "{}", String::from_utf8_lossy(bad));
            assert_eq!(f.explanation_id, "config.invalid_json");
        }
        let f = parse(FILE, b"{\n  \"a\": 1,\n}").unwrap_err();
        assert!(f.message.contains("(line 3, column 1)"), "{}", f.message);
        // Deep nesting is refused, not a stack overflow.
        let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
        assert_eq!(rule(deep.as_bytes()).0, "S:json");
    }

    #[test]
    fn the_example_configurations_are_read() {
        let base = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../schemas/veltrix/v1/examples"
        );
        let mut seen = 0;
        let mut stack = vec![std::path::PathBuf::from(base)];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    let bytes = std::fs::read(&path).unwrap();
                    let strict = parse(FILE, &bytes).unwrap();
                    let lax: Value = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(strict, lax, "{}", path.display());
                    seen += 1;
                }
            }
        }
        assert!(seen >= 10, "{seen}");
    }

    #[test]
    fn findings_have_the_specs_shape() {
        let f = parse(".veltrix/pipeline.json", br#"{"a": 1, "a": 2}"#).unwrap_err();
        assert_eq!(
            f.json(),
            json!({
                "file": ".veltrix/pipeline.json",
                "pointer": "/a",
                "rule": "G003",
                "severity": "error",
                "message": "The key \"a\" appears twice in the same object. Keep one.",
                "explanation_id": "config.duplicate_key",
            })
        );
    }
}
