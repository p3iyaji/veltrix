//! A small YAML writer for generated Compose files (E15-05, owner decision 2026-12-10).
//!
//! Block style, keys in the order they were added, and **every string quoted** (as a JSON
//! string, which is also a YAML double-quoted scalar), so no value can change the file's
//! structure. Compose interpolates `$` in values, so the writer doubles each `$`: values are
//! always literal.

/// A YAML value.
#[derive(Debug, Clone, PartialEq)]
pub enum Yaml {
    Str(String),
    Int(i64),
    Bool(bool),
    List(Vec<Yaml>),
    Map(Vec<(String, Yaml)>),
}

impl From<&str> for Yaml {
    fn from(s: &str) -> Yaml {
        Yaml::Str(s.to_owned())
    }
}

impl From<String> for Yaml {
    fn from(s: String) -> Yaml {
        Yaml::Str(s)
    }
}

/// A list of strings.
pub fn strs<S: AsRef<str>>(items: &[S]) -> Yaml {
    Yaml::List(items.iter().map(|s| Yaml::from(s.as_ref())).collect())
}

/// A map, built in order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Map(Vec<(String, Yaml)>);

impl Map {
    pub fn new() -> Map {
        Map::default()
    }

    pub fn with(mut self, key: &str, value: impl Into<Yaml>) -> Map {
        self.0.push((key.to_owned(), value.into()));
        self
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn push(&mut self, key: &str, value: impl Into<Yaml>) {
        self.0.push((key.to_owned(), value.into()));
    }
}

impl From<Map> for Yaml {
    fn from(m: Map) -> Yaml {
        Yaml::Map(m.0)
    }
}

fn quote(s: &str) -> String {
    serde_json::Value::String(s.replace('$', "$$")).to_string()
}

fn key(k: &str) -> String {
    let plain = !k.is_empty()
        && k.as_bytes()[0].is_ascii_alphanumeric()
        && k.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        && ![
            "true", "false", "null", "yes", "no", "on", "off", "y", "n", "~",
        ]
        .contains(&k.to_ascii_lowercase().as_str());
    if plain { k.to_owned() } else { quote(k) }
}

fn scalar(v: &Yaml) -> Option<String> {
    match v {
        Yaml::Str(s) => Some(quote(s)),
        Yaml::Int(i) => Some(i.to_string()),
        Yaml::Bool(b) => Some(b.to_string()),
        Yaml::List(l) if l.is_empty() => Some("[]".into()),
        Yaml::Map(m) if m.is_empty() => Some("{}".into()),
        _ => None,
    }
}

fn write(v: &Yaml, indent: usize, out: &mut String) {
    let pad = " ".repeat(indent);
    match v {
        Yaml::Map(m) => {
            for (k, v) in m {
                match scalar(v) {
                    Some(s) => out.push_str(&format!("{pad}{}: {s}\n", key(k))),
                    None => {
                        out.push_str(&format!("{pad}{}:\n", key(k)));
                        write(v, indent + 2, out);
                    }
                }
            }
        }
        Yaml::List(l) => {
            for item in l {
                match scalar(item) {
                    Some(s) => out.push_str(&format!("{pad}- {s}\n")),
                    None => {
                        // The item's first line goes after the dash.
                        let mut inner = String::new();
                        write(item, indent + 2, &mut inner);
                        out.push_str(&format!("{pad}- {}", &inner[indent + 2..]));
                    }
                }
            }
        }
        other => {
            if let Some(s) = scalar(other) {
                out.push_str(&format!("{pad}{s}\n"));
            }
        }
    }
}

/// `value` as a YAML document, after `header` (comment lines without the `# `).
pub fn document(header: &[&str], value: &Yaml) -> String {
    let mut out = String::new();
    for h in header {
        out.push_str(&format!("# {h}\n"));
    }
    write(value, 0, &mut out);
    out
}
