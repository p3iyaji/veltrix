//! Safe YAML for discovery (Discovery Spec §4; E14-02, owner decision 2026-12-10).
//!
//! Only saphyr-parser's event stream is used; this module builds the value itself, so the
//! limits hold as it goes rather than after the fact:
//! - **Aliases** are expanded, but at most [`MAX_ALIAS_NODES`] nodes in all ("billion laughs"
//!   can't grow past the cap).
//! - **Depth** is at most [`MAX_DEPTH`].
//! - **Tags:** only the core schema's (`!!str`, `!!int`, …); anything else is refused, so no
//!   custom type is ever constructed.
//! - **Scalars** follow the YAML 1.2 core schema: `null`/`~`/empty, `true`/`false`, integers,
//!   floats; anything else, and anything quoted, is a string.
//! - **Merge keys** (`<<: *defaults`, common in Compose files) are applied: keys the mapping sets
//!   itself win.
//! - Only the first document is read.
//!
//! The result is JSON, so the `yaml` matcher uses the same JSON Pointers as `json`, with the
//! line each value starts on.

use std::collections::{BTreeMap, HashMap};

use saphyr_parser::{Event, Parser, ScalarStyle, Tag};
use serde_json::{Map, Number, Value};

/// Deepest nesting.
pub const MAX_DEPTH: usize = 64;
/// Most nodes created by expanding aliases.
pub const MAX_ALIAS_NODES: usize = 1000;

/// A parsed document and the line (1-based) where each value starts, by JSON Pointer.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub value: Value,
    pub lines: BTreeMap<String, usize>,
}

enum Frame {
    Seq {
        items: Vec<Value>,
        ptr: String,
        anchor: usize,
        /// The index of the next item (items left out still count).
        next: usize,
        /// Whether anything in it is kept.
        kept: bool,
    },
    Map {
        map: Map<String, Value>,
        /// The key read, waiting for its value.
        key: Option<String>,
        ptr: String,
        anchor: usize,
        /// Values of `<<` merge keys, applied at the end.
        merges: Vec<Value>,
        kept: bool,
        /// The line of the key read: a value's line, so a nested mapping or sequence is
        /// placed where its name is.
        key_line: usize,
    },
}

fn count(v: &Value) -> usize {
    match v {
        Value::Array(a) => 1 + a.iter().map(count).sum::<usize>(),
        Value::Object(o) => 1 + o.values().map(count).sum::<usize>(),
        _ => 1,
    }
}

fn token(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

/// The core-schema tag suffix, if `tag` is one; an error for any other tag.
fn core_tag(tag: Option<&Tag>) -> Result<Option<&str>, String> {
    let Some(t) = tag else { return Ok(None) };
    let core = t.handle == "tag:yaml.org,2002:" || t.handle == "!!";
    match (core, t.suffix.as_str()) {
        (true, s @ ("str" | "int" | "float" | "bool" | "null" | "seq" | "map")) => Ok(Some(s)),
        // The non-specific tag `!` only marks a scalar as a string.
        _ if format!("{}{}", t.handle, t.suffix) == "!" => Ok(Some("str")),
        _ => Err(format!("the tag {}{} isn't allowed", t.handle, t.suffix)),
    }
}

/// A plain scalar under the YAML 1.2 core schema.
fn resolve(text: &str) -> Value {
    match text {
        "" | "~" | "null" | "Null" | "NULL" => return Value::Null,
        "true" | "True" | "TRUE" => return Value::Bool(true),
        "false" | "False" | "FALSE" => return Value::Bool(false),
        _ => {}
    }
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    if !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && let Ok(n) = text.parse::<i64>()
    {
        return Value::Number(n.into());
    }
    if let Some(h) = text.strip_prefix("0x")
        && let Ok(n) = i64::from_str_radix(h, 16)
    {
        return Value::Number(n.into());
    }
    if let Some(o) = text.strip_prefix("0o")
        && let Ok(n) = i64::from_str_radix(o, 8)
    {
        return Value::Number(n.into());
    }
    let float_like = digits.bytes().any(|b| b.is_ascii_digit())
        && digits
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'-' | b'+'));
    if float_like
        && let Ok(f) = text.parse::<f64>()
        && let Some(n) = Number::from_f64(f)
    {
        return Value::Number(n);
    }
    Value::String(text.to_owned())
}

/// A scalar as a value, after its tag and style.
fn scalar(text: &str, style: ScalarStyle, tag: Option<&str>) -> Result<Value, String> {
    Ok(match tag {
        Some("str") => Value::String(text.to_owned()),
        Some("null") => Value::Null,
        Some(t @ ("int" | "float" | "bool")) => {
            let v = resolve(text);
            let ok = match t {
                "int" => v.is_i64(),
                "float" => v.is_number(),
                _ => v.is_boolean(),
            };
            if !ok {
                return Err(format!("`{text}` isn't a valid !!{t}"));
            }
            v
        }
        Some(t) => return Err(format!("!!{t} can't tag a scalar")),
        None if style == ScalarStyle::Plain => resolve(text),
        None => Value::String(text.to_owned()),
    })
}

/// Parses the first document of `text`.
pub fn parse(text: &str) -> Result<Parsed, String> {
    parse_kept(text, &|_| true)
}

/// Parses the first document of `text`, keeping only the values whose JSON Pointer `keep`
/// accepts, and the mappings and sequences on the way to them. Everything else is read and
/// dropped as it goes, so a large file costs memory only for what is kept (Discovery Spec §4:
/// lock files are parsed streaming; E14-03). The limits apply to the whole document.
pub fn parse_kept(text: &str, keep: &dyn Fn(&str) -> bool) -> Result<Parsed, String> {
    let mut stack: Vec<Frame> = Vec::new();
    let mut anchors: HashMap<usize, Value> = HashMap::new();
    let mut alias_nodes = 0usize;
    let mut lines = BTreeMap::new();
    let mut done: Option<Value> = None;
    let mut started = false;

    // Where the next value goes, as a pointer.
    let next_ptr = |stack: &[Frame]| -> Result<String, String> {
        Ok(match stack.last() {
            None => String::new(),
            Some(Frame::Seq { ptr, next, .. }) => format!("{ptr}/{next}"),
            Some(Frame::Map {
                key: Some(k), ptr, ..
            }) => format!("{ptr}/{}", token(k)),
            Some(Frame::Map { key: None, .. }) => {
                return Err("mappings and sequences can't be keys".into());
            }
        })
    };

    for event in Parser::new_from_str(text) {
        let (event, span) = event.map_err(|e| e.to_string())?;
        // A value in a mapping is placed on its key's line.
        let line = match stack.last() {
            Some(Frame::Map {
                key: Some(_),
                key_line,
                ..
            }) if *key_line > 0 => *key_line,
            _ => span.start.line(),
        };
        // A finished value, to place into its parent: (value, anchor, pointer, has kept parts).
        let finished: Option<(Value, usize, String, bool)> = match event {
            Event::StreamStart | Event::Nothing => None,
            Event::StreamEnd => break,
            Event::DocumentStart(_) => {
                if started {
                    break;
                }
                started = true;
                None
            }
            Event::DocumentEnd => break,
            Event::Alias(id) => {
                let v = anchors
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| "an alias names an unknown anchor".to_owned())?;
                alias_nodes += count(&v);
                if alias_nodes > MAX_ALIAS_NODES {
                    return Err(format!(
                        "aliases expand to more than {MAX_ALIAS_NODES} nodes"
                    ));
                }
                // An alias as a mapping key: only of a scalar.
                if let Some(Frame::Map { key: k @ None, .. }) = stack.last_mut() {
                    *k = Some(match v {
                        Value::String(s) => s,
                        Value::Object(_) | Value::Array(_) => {
                            return Err("mappings and sequences can't be keys".into());
                        }
                        other => other.to_string(),
                    });
                    if let Some(Frame::Map { key_line, .. }) = stack.last_mut() {
                        *key_line = span.start.line();
                    }
                    continue;
                }
                let ptr = next_ptr(&stack)?;
                if keep(&ptr) {
                    lines.insert(ptr.clone(), line);
                }
                Some((v, 0, ptr, false))
            }
            Event::Scalar(text, style, anchor, tag) => {
                let t = core_tag(tag.as_deref())?;
                // A mapping key.
                if let Some(Frame::Map { key: k @ None, .. }) = stack.last_mut() {
                    if anchor != 0 {
                        anchors.insert(anchor, Value::String(text.to_string()));
                    }
                    *k = Some(text.into_owned());
                    if let Some(Frame::Map { key_line, .. }) = stack.last_mut() {
                        *key_line = span.start.line();
                    }
                    continue;
                }
                let ptr = next_ptr(&stack)?;
                if keep(&ptr) {
                    lines.insert(ptr.clone(), line);
                }
                Some((scalar(&text, style, t)?, anchor, ptr, false))
            }
            Event::SequenceStart(anchor, tag) => {
                if !matches!(core_tag(tag.as_deref())?, None | Some("seq")) {
                    return Err("a sequence has the wrong tag".into());
                }
                let ptr = next_ptr(&stack)?;
                if keep(&ptr) {
                    lines.insert(ptr.clone(), line);
                }
                stack.push(Frame::Seq {
                    items: Vec::new(),
                    ptr,
                    anchor,
                    next: 0,
                    kept: false,
                });
                if stack.len() > MAX_DEPTH {
                    return Err(format!("nested deeper than {MAX_DEPTH}"));
                }
                None
            }
            Event::MappingStart(anchor, tag) => {
                if !matches!(core_tag(tag.as_deref())?, None | Some("map")) {
                    return Err("a mapping has the wrong tag".into());
                }
                let ptr = next_ptr(&stack)?;
                if keep(&ptr) {
                    lines.insert(ptr.clone(), line);
                }
                stack.push(Frame::Map {
                    map: Map::new(),
                    key: None,
                    ptr,
                    anchor,
                    merges: Vec::new(),
                    kept: false,
                    key_line: 0,
                });
                if stack.len() > MAX_DEPTH {
                    return Err(format!("nested deeper than {MAX_DEPTH}"));
                }
                None
            }
            Event::SequenceEnd => match stack.pop() {
                Some(Frame::Seq {
                    items,
                    anchor,
                    ptr,
                    kept,
                    ..
                }) => Some((Value::Array(items), anchor, ptr, kept)),
                _ => return Err("unbalanced sequence".into()),
            },
            Event::MappingEnd => match stack.pop() {
                Some(Frame::Map {
                    mut map,
                    anchor,
                    merges,
                    ptr,
                    kept,
                    ..
                }) => {
                    for m in merges {
                        let sources = match m {
                            Value::Array(a) => a,
                            other => vec![other],
                        };
                        for s in sources {
                            let Value::Object(o) = s else {
                                return Err("`<<` must merge mappings".into());
                            };
                            for (k, v) in o {
                                map.entry(k).or_insert(v);
                            }
                        }
                    }
                    Some((Value::Object(map), anchor, ptr, kept))
                }
                _ => return Err("unbalanced mapping".into()),
            },
        };
        let Some((value, anchor, ptr, has_kept)) = finished else {
            continue;
        };
        if anchor != 0 {
            anchors.insert(anchor, value.clone());
        }
        // Kept if wanted itself, or on the way to something wanted.
        let take = has_kept || keep(&ptr);
        match stack.last_mut() {
            None => {
                done = Some(value);
            }
            Some(Frame::Seq {
                items, next, kept, ..
            }) => {
                *next += 1;
                if take {
                    items.push(value);
                    *kept = true;
                }
            }
            Some(Frame::Map {
                map,
                key,
                merges,
                kept,
                ..
            }) => {
                let k = key
                    .take()
                    .ok_or_else(|| "a mapping key is missing".to_owned())?;
                if take {
                    *kept = true;
                    if k == "<<" {
                        merges.push(value);
                    } else {
                        map.insert(k, value);
                    }
                }
            }
        }
    }
    Ok(Parsed {
        value: done.unwrap_or(Value::Null),
        lines,
    })
}

#[cfg(test)]
mod tests;
