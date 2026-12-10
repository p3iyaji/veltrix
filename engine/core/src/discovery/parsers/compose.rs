//! Compose files (Discovery Spec §6.2 `compose_file`, §11; E14-03): each service's image, how it
//! is built, its ports and what it depends on, through the safe YAML reader (merge keys work,
//! as Compose files often use them).

use serde_json::Value;

use crate::discovery::yaml;

/// One service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    pub name: String,
    pub image: Option<String>,
    /// `build` as a context folder, and its Dockerfile if named.
    pub build_context: Option<String>,
    pub dockerfile: Option<String>,
    /// As written: `8080:80`, `127.0.0.1:5432:5432`, `3000`; the long form as
    /// `published:target`.
    pub ports: Vec<String>,
    pub depends_on: Vec<String>,
    /// The line the service starts on.
    pub line: Option<usize>,
}

fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Parses a Compose file's services, in file order of their names.
pub fn parse(bytes: &[u8]) -> Result<Vec<Service>, String> {
    let s = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    let doc = yaml::parse(s)?;
    let Some(services) = doc.value["services"].as_object() else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (name, svc) in services {
        let (build_context, dockerfile) = match &svc["build"] {
            Value::String(c) => (Some(c.clone()), None),
            Value::Object(b) => (
                b.get("context").and_then(text),
                b.get("dockerfile").and_then(text),
            ),
            _ => (None, None),
        };
        let ports = svc["ports"]
            .as_array()
            .map(|ps| {
                ps.iter()
                    .filter_map(|p| match p {
                        Value::Object(o) => {
                            let target = o.get("target").and_then(text)?;
                            Some(match o.get("published").and_then(text) {
                                Some(pub_) => format!("{pub_}:{target}"),
                                None => target,
                            })
                        }
                        other => text(other),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let depends_on = match &svc["depends_on"] {
            Value::Array(a) => a.iter().filter_map(text).collect(),
            Value::Object(o) => o.keys().cloned().collect(),
            _ => Vec::new(),
        };
        let token = name.replace('~', "~0").replace('/', "~1");
        out.push(Service {
            name: name.clone(),
            image: svc.get("image").and_then(text),
            build_context,
            dockerfile,
            ports,
            depends_on,
            line: doc.lines.get(&format!("/services/{token}")).copied(),
        });
    }
    Ok(out)
}
