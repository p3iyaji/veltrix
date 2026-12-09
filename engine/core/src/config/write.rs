//! Canonical text for `.veltrix/` files (Config Spec §3.9; E13-04).
//!
//! When the engine writes a file it produces:
//! - 2-space indentation, LF line endings and a final newline;
//! - keys in **schema property order**, the order of `properties` in the schema files (through
//!   `$ref`, `allOf` and the `oneOf`/`anyOf` option the value matches; `if`/`then`/`else`
//!   refinements come last);
//! - keys the user names (variables, `env`, worker overrides, service settings) **in the order
//!   the file already had**, new ones after them (owner decision 2026-12-09);
//! - arrays in the order given.
//!
//! Defaults are never added: the writer writes exactly the value it is given.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::Value;

use super::pointer_token;
use crate::validate;

/// The keys of every object in a JSON text, in their written order, by JSON Pointer.
pub type Orders = BTreeMap<String, Vec<String>>;

/// The key order of every object in `text`, or `None` if it isn't JSON.
pub fn key_orders(text: &[u8]) -> Option<Orders> {
    let mut out = Orders::new();
    let mut de = serde_json::Deserializer::from_slice(text);
    Seed {
        path: String::new(),
        out: &mut out,
    }
    .deserialize(&mut de)
    .ok()?;
    de.end().ok()?;
    Some(out)
}

struct Seed<'a> {
    path: String,
    out: &'a mut Orders,
}

impl<'de> DeserializeSeed<'de> for Seed<'_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Seed<'_> {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON")
    }
    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }
    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }
    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }
    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }
    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        Ok(())
    }
    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        let mut i = 0;
        while seq
            .next_element_seed(Seed {
                path: format!("{}/{i}", self.path),
                out: self.out,
            })?
            .is_some()
        {
            i += 1;
        }
        Ok(())
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let mut keys = Vec::new();
        while let Some(key) = map.next_key::<String>()? {
            map.next_value_seed(Seed {
                path: format!("{}/{}", self.path, pointer_token(&key)),
                out: self.out,
            })?;
            keys.push(key);
        }
        self.out.insert(self.path, keys);
        Ok(())
    }
}

/// A set of schema documents, with their key orders, for writing.
#[derive(Debug, Clone)]
pub struct Schemas {
    /// (name, document, its key orders).
    docs: Vec<(String, Value, Orders)>,
}

/// A place in a schema document.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Node {
    doc: usize,
    ptr: String,
}

/// How deep `$ref`s and combinators are followed.
const MAX_DEPTH: usize = 32;

impl Schemas {
    /// From schema texts by name (`pipeline.schema.json`, `common.schema.json`). A text that
    /// isn't JSON is left out.
    pub fn new(texts: &[(&str, &str)]) -> Self {
        Self {
            docs: texts
                .iter()
                .filter_map(|(name, text)| {
                    Some((
                        (*name).to_owned(),
                        serde_json::from_str(text).ok()?,
                        key_orders(text.as_bytes())?,
                    ))
                })
                .collect(),
        }
    }

    /// The document named `name`.
    pub fn doc(&self, name: &str) -> Option<&Value> {
        self.docs.iter().find(|d| d.0 == name).map(|d| &d.1)
    }

    /// The documents, for the validator.
    pub fn for_validator(&self) -> Vec<(&str, &Value)> {
        self.docs.iter().map(|(n, v, _)| (n.as_str(), v)).collect()
    }

    fn get(&self, n: &Node) -> Option<&Value> {
        self.docs.get(n.doc)?.1.pointer(&n.ptr)
    }

    fn at(&self, n: &Node, rest: &str) -> Node {
        Node {
            doc: n.doc,
            ptr: format!("{}/{rest}", n.ptr),
        }
    }

    /// Where `reference` (`#/$defs/x`, `common.schema.json#/$defs/y`) leads from document `from`.
    fn resolve(&self, from: usize, reference: &str) -> Option<Node> {
        let (doc, fragment) = reference.split_once('#')?;
        let doc = if doc.is_empty() {
            from
        } else {
            self.docs.iter().position(|d| d.0 == doc)?
        };
        Some(Node {
            doc,
            ptr: fragment.to_owned(),
        })
    }

    /// Whether `value` matches the schema at `n`.
    fn matches(&self, n: &Node, value: &Value) -> bool {
        let (Some(schema), Some(root)) = (self.get(n), self.docs.get(n.doc)) else {
            return false;
        };
        validate::validate_at(&self.for_validator(), &root.1, schema, value).is_empty()
    }

    /// The schema places that describe `value` at `n`, in the order their properties come:
    /// `$ref` targets and `allOf` members, then the `oneOf`/`anyOf` options `value` matches, then
    /// `n` itself; `then`/`else` refinements go to `later`.
    fn expand(
        &self,
        n: &Node,
        value: &Value,
        depth: usize,
        first: &mut Vec<Node>,
        later: &mut Vec<Node>,
    ) {
        if depth > MAX_DEPTH || first.contains(n) || later.contains(n) {
            return;
        }
        let Some(s) = self.get(n).and_then(Value::as_object) else {
            return;
        };
        if let Some(target) = s
            .get("$ref")
            .and_then(Value::as_str)
            .and_then(|r| self.resolve(n.doc, r))
        {
            self.expand(&target, value, depth + 1, first, later);
        }
        for (i, _) in s
            .get("allOf")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
        {
            self.expand(
                &self.at(n, &format!("allOf/{i}")),
                value,
                depth + 1,
                first,
                later,
            );
        }
        for k in ["oneOf", "anyOf"] {
            let options: Vec<Node> = (0..s.get(k).and_then(Value::as_array).map_or(0, Vec::len))
                .map(|i| self.at(n, &format!("{k}/{i}")))
                .collect();
            let matched: Vec<&Node> = options.iter().filter(|o| self.matches(o, value)).collect();
            // Content that matches none (it is validated before writing) still gets an order.
            let use_all = matched.is_empty();
            for o in &options {
                if use_all || matched.contains(&o) {
                    self.expand(o, value, depth + 1, first, later);
                }
            }
        }
        first.push(n.clone());
        if s.contains_key("if") {
            let branch = if self.matches(&self.at(n, "if"), value) {
                "then"
            } else {
                "else"
            };
            if s.contains_key(branch) {
                let mut more = Vec::new();
                let mut more_later = Vec::new();
                self.expand(
                    &self.at(n, branch),
                    value,
                    depth + 1,
                    &mut more,
                    &mut more_later,
                );
                later.extend(more);
                later.extend(more_later);
            }
        }
    }

    /// The canonical text of `value`, a whole file described by the document `schema`;
    /// `previous` is the key order of the file as it was, for keys the user names.
    pub fn text(&self, schema: &str, value: &Value, previous: &Orders) -> Option<String> {
        let doc = self.docs.iter().position(|d| d.0 == schema)?;
        let mut out = String::new();
        self.write(
            &[Node {
                doc,
                ptr: String::new(),
            }],
            value,
            "",
            previous,
            0,
            &mut out,
        );
        out.push('\n');
        Some(out)
    }

    fn write(
        &self,
        nodes: &[Node],
        value: &Value,
        at: &str,
        previous: &Orders,
        indent: usize,
        out: &mut String,
    ) {
        let mut first = Vec::new();
        let mut later = Vec::new();
        if matches!(value, Value::Object(_) | Value::Array(_)) {
            for n in nodes {
                self.expand(n, value, 0, &mut first, &mut later);
            }
        }
        first.extend(later);
        let places = first;
        let pad = "  ".repeat(indent + 1);
        match value {
            Value::Object(map) if !map.is_empty() => {
                let mut keys: Vec<String> = Vec::with_capacity(map.len());
                let mut seen = BTreeSet::new();
                let schema_order = places.iter().filter_map(|p| {
                    self.docs
                        .get(p.doc)
                        .and_then(|d| d.2.get(&format!("{}/properties", p.ptr)))
                });
                let candidates = schema_order
                    .flatten()
                    .chain(previous.get(at).into_iter().flatten())
                    .chain(map.keys());
                for k in candidates {
                    if map.contains_key(k) && seen.insert(k.clone()) {
                        keys.push(k.clone());
                    }
                }
                out.push_str("{\n");
                for (i, k) in keys.iter().enumerate() {
                    let token = pointer_token(k);
                    let children: Vec<Node> = places
                        .iter()
                        .filter_map(|p| {
                            let s = self.get(p)?;
                            if s.get("properties")
                                .and_then(|ps| ps.get(k.as_str()))
                                .is_some()
                            {
                                Some(self.at(p, &format!("properties/{token}")))
                            } else if s.get("additionalProperties").is_some_and(Value::is_object) {
                                Some(self.at(p, "additionalProperties"))
                            } else {
                                None
                            }
                        })
                        .collect();
                    out.push_str(&pad);
                    out.push_str(&scalar(&Value::String(k.clone())));
                    out.push_str(": ");
                    self.write(
                        &children,
                        &map[k.as_str()],
                        &format!("{at}/{token}"),
                        previous,
                        indent + 1,
                        out,
                    );
                    out.push_str(if i + 1 < keys.len() { ",\n" } else { "\n" });
                }
                out.push_str(&"  ".repeat(indent));
                out.push('}');
            }
            Value::Array(list) if !list.is_empty() => {
                let children: Vec<Node> = places
                    .iter()
                    .filter(|p| {
                        self.get(p)
                            .is_some_and(|s| s.get("items").is_some_and(Value::is_object))
                    })
                    .map(|p| self.at(p, "items"))
                    .collect();
                out.push_str("[\n");
                for (i, item) in list.iter().enumerate() {
                    out.push_str(&pad);
                    self.write(
                        &children,
                        item,
                        &format!("{at}/{i}"),
                        previous,
                        indent + 1,
                        out,
                    );
                    out.push_str(if i + 1 < list.len() { ",\n" } else { "\n" });
                }
                out.push_str(&"  ".repeat(indent));
                out.push(']');
            }
            other => out.push_str(&scalar(other)),
        }
    }
}

/// A scalar, an empty object or an empty array, as JSON.
fn scalar(v: &Value) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "null".to_owned())
}

#[cfg(test)]
mod tests;
