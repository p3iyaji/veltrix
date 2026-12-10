//! `yarn.lock`, v1 and Berry (Discovery Spec §6.2 `yarn_lock`; E14-03).
//!
//! - **v1** is Yarn's own format, read line by line: an unindented header lists the
//!   descriptors (`"react@^18.2.0", react@^18.0.0:`), and an indented `version "18.3.1"` line
//!   follows.
//! - **Berry** (Yarn 2+, recognised by `__metadata`) is YAML, read keeping only each entry's
//!   `version`; descriptors carry a protocol (`react@npm:^18.2.0`).
//!
//! Direct dependencies are `package.json`'s `dependencies`, `devDependencies` and
//! `optionalDependencies`: an entry is theirs when one of its descriptors is `name@range`
//! (Berry: `name@npm:range`, or the range itself when it names a protocol).

use std::collections::BTreeMap;

use serde_json::Value;

use super::{Lock, Resolved, plain_version};
use crate::discovery::yaml;

/// `package.json`'s dependencies: name → range.
fn wanted(manifest: Option<&[u8]>) -> Result<BTreeMap<String, String>, String> {
    let Some(m) = manifest else {
        return Ok(BTreeMap::new());
    };
    let v: Value = serde_json::from_slice(m).map_err(|e| format!("package.json: {e}"))?;
    let mut out = BTreeMap::new();
    for section in ["dependencies", "devDependencies", "optionalDependencies"] {
        if let Some(o) = v[section].as_object() {
            for (k, r) in o {
                if let Some(r) = r.as_str() {
                    out.entry(k.clone()).or_insert_with(|| r.to_owned());
                }
            }
        }
    }
    Ok(out)
}

fn unquote(s: &str) -> &str {
    let s = s.trim();
    s.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(s)
}

/// Parses `yarn.lock`, with `package.json` to know the direct dependencies.
pub fn parse(lock: &[u8], manifest: Option<&[u8]>) -> Result<Lock, String> {
    let text = std::str::from_utf8(lock).map_err(|e| e.to_string())?;
    let want = wanted(manifest)?;
    // Descriptor → (version, line).
    let mut entries: Vec<(Vec<String>, String, usize)> = Vec::new();
    let berry = text.lines().any(|l| l.starts_with("__metadata:"));
    if berry {
        let doc = yaml::parse_kept(text, &|p| {
            p.matches('/').count() == 2 && p.ends_with("/version")
        })?;
        if let Some(o) = doc.value.as_object() {
            for (key, entry) in o {
                if key == "__metadata" {
                    continue;
                }
                let Some(v) = entry["version"]
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| entry["version"].as_number().map(|n| n.to_string()))
                else {
                    continue;
                };
                let token = key.replace('~', "~0").replace('/', "~1");
                let line = doc
                    .lines
                    .get(&format!("/{token}/version"))
                    .copied()
                    .unwrap_or(0);
                entries.push((
                    key.split(", ").map(|d| unquote(d).to_owned()).collect(),
                    v,
                    line,
                ));
            }
        }
    } else {
        let mut current: Option<Vec<String>> = None;
        for (i, line) in text.lines().enumerate() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            if !line.starts_with(' ') {
                current = line
                    .strip_suffix(':')
                    .map(|h| h.split(", ").map(|d| unquote(d).to_owned()).collect());
                continue;
            }
            // Only the entry's own `version`, two spaces in.
            if let (Some(ds), Some(rest)) = (&current, line.strip_prefix("  version "))
                && !rest.starts_with(' ')
            {
                entries.push((ds.clone(), unquote(rest).to_owned(), i + 1));
            }
        }
    }
    let mut out = Lock::default();
    for (name, range) in &want {
        let candidates = if range.contains(':') {
            vec![format!("{name}@{range}")]
        } else {
            vec![format!("{name}@{range}"), format!("{name}@npm:{range}")]
        };
        if let Some((_, v, line)) = entries
            .iter()
            .find(|(ds, _, _)| ds.iter().any(|d| candidates.contains(d)))
        {
            out.direct.insert(
                name.clone(),
                Resolved {
                    version: plain_version(v),
                    line: (*line > 0).then_some(*line),
                    pointer: None,
                },
            );
        }
    }
    Ok(out)
}
