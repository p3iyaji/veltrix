//! JSON and TOML for discovery's matchers, with the parser limits of Discovery Spec §4
//! (depth 64), and the line a value starts on (E14-02).

use serde_json::Value;

/// Deepest nesting a matcher reads.
pub const MAX_DEPTH: usize = 64;

/// The nesting depth of a value (a scalar is 0).
pub fn depth(v: &Value) -> usize {
    match v {
        Value::Array(a) => 1 + a.iter().map(depth).max().unwrap_or(0),
        Value::Object(o) => 1 + o.values().map(depth).max().unwrap_or(0),
        _ => 0,
    }
}

/// Parses JSON (serde_json stops at 128 levels on its own; this then holds it to 64).
pub fn json(bytes: &[u8]) -> Result<Value, String> {
    let v: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if depth(&v) > MAX_DEPTH {
        return Err(format!("nested deeper than {MAX_DEPTH}"));
    }
    Ok(v)
}

/// The deepest `[`/`{` nesting of TOML text, outside strings and comments: checked before the
/// parser runs, so a hostile file can't nest it deep.
fn toml_nesting(text: &str) -> usize {
    let b = text.as_bytes();
    let (mut i, mut d, mut max) = (0, 0usize, 0usize);
    while i < b.len() {
        match b[i] {
            b'#' => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            q @ (b'"' | b'\'') => {
                let triple = b.get(i + 1) == Some(&q) && b.get(i + 2) == Some(&q);
                i += if triple { 3 } else { 1 };
                while i < b.len() {
                    if q == b'"' && b[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if b[i] == q
                        && (!triple || (b.get(i + 1) == Some(&q) && b.get(i + 2) == Some(&q)))
                    {
                        i += if triple { 2 } else { 0 };
                        break;
                    }
                    if !triple && b[i] == b'\n' {
                        break;
                    }
                    i += 1;
                }
            }
            b'[' | b'{' => {
                d += 1;
                max = max.max(d);
            }
            b']' | b'}' => d = d.saturating_sub(1),
            _ => {}
        }
        i += 1;
    }
    max
}

/// Parses TOML into JSON (dates and times become strings).
pub fn toml(text: &str) -> Result<Value, String> {
    if toml_nesting(text) > MAX_DEPTH {
        return Err(format!("nested deeper than {MAX_DEPTH}"));
    }
    let table: toml::Table = text
        .parse()
        .map_err(|e: toml::de::Error| e.message().to_owned())?;
    fn convert(v: toml::Value) -> Value {
        match v {
            toml::Value::String(s) => Value::String(s),
            toml::Value::Integer(i) => Value::Number(i.into()),
            toml::Value::Float(f) => {
                serde_json::Number::from_f64(f).map_or(Value::String(f.to_string()), Value::Number)
            }
            toml::Value::Boolean(b) => Value::Bool(b),
            toml::Value::Datetime(d) => Value::String(d.to_string()),
            toml::Value::Array(a) => Value::Array(a.into_iter().map(convert).collect()),
            toml::Value::Table(t) => {
                Value::Object(t.into_iter().map(|(k, v)| (k, convert(v))).collect())
            }
        }
    }
    Ok(Value::Object(
        table.into_iter().map(|(k, v)| (k, convert(v))).collect(),
    ))
}

/// The line (1-based) where the value at `pointer` starts in JSON `text`, found by scanning
/// the text once (nothing else gives JSON positions).
pub fn json_line(text: &[u8], pointer: &str) -> Option<usize> {
    enum Frame {
        Obj { ptr: String, key: Option<String> },
        Arr { ptr: String, next: usize },
    }
    let mut stack: Vec<Frame> = Vec::new();
    let mut line = 1;
    let mut i = 0;
    // The pointer of a value starting now.
    let here = |stack: &mut Vec<Frame>| -> String {
        match stack.last_mut() {
            None => String::new(),
            Some(Frame::Obj { ptr, key }) => {
                format!(
                    "{ptr}/{}",
                    key.take()
                        .unwrap_or_default()
                        .replace('~', "~0")
                        .replace('/', "~1")
                )
            }
            Some(Frame::Arr { ptr, next }) => {
                *next += 1;
                format!("{ptr}/{}", *next - 1)
            }
        }
    };
    while i < text.len() {
        let c = text[i];
        match c {
            b'\n' => line += 1,
            b'"' => {
                let start = i + 1;
                i += 1;
                while i < text.len() && text[i] != b'"' {
                    if text[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                let s = std::str::from_utf8(text.get(start..i)?).ok()?;
                // A key if an object is waiting for one.
                if let Some(Frame::Obj { key: k @ None, .. }) = stack.last_mut() {
                    *k = Some(serde_json::from_str::<String>(&format!("\"{s}\"")).ok()?);
                } else if here(&mut stack) == pointer {
                    return Some(line);
                }
            }
            b'{' | b'[' => {
                let ptr = here(&mut stack);
                if ptr == pointer {
                    return Some(line);
                }
                stack.push(if c == b'{' {
                    Frame::Obj { ptr, key: None }
                } else {
                    Frame::Arr { ptr, next: 0 }
                });
            }
            b'}' | b']' => {
                stack.pop();
            }
            b'-' | b'0'..=b'9' | b't' | b'f' | b'n' => {
                if here(&mut stack) == pointer {
                    return Some(line);
                }
                while i + 1 < text.len()
                    && !matches!(
                        text[i + 1],
                        b',' | b'}' | b']' | b' ' | b'\n' | b'\r' | b'\t'
                    )
                {
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests;
