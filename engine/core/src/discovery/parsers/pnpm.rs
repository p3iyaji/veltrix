//! `pnpm-lock.yaml` v6 to v9 (Discovery Spec §6.2 `pnpm_lock`; E14-03).
//!
//! Read from the YAML event stream keeping only the root project's dependency sections:
//! `importers["."]` (workspaces, and every v9 file) or the top-level `dependencies`,
//! `devDependencies` and `optionalDependencies` (a v6–v8 single project). The large
//! `packages` and `snapshots` sections are read and dropped.

use serde_json::Value;

use super::{Lock, Resolved, plain_version};
use crate::discovery::yaml;

const SECTIONS: [&str; 3] = ["dependencies", "devDependencies", "optionalDependencies"];

fn kept(p: &str) -> bool {
    p == "/lockfileVersion"
        || p.starts_with("/importers/./")
        || SECTIONS.iter().any(|s| p.starts_with(&format!("/{s}/")))
}

/// Parses `pnpm-lock.yaml`.
pub fn parse(lock: &[u8]) -> Result<Lock, String> {
    let text = std::str::from_utf8(lock).map_err(|e| e.to_string())?;
    let doc = yaml::parse_kept(text, &kept)?;
    let version = match &doc.value["lockfileVersion"] {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return Err("it has no lockfileVersion".into()),
    };
    let major: u32 = version
        .split('.')
        .next()
        .and_then(|m| m.parse().ok())
        .unwrap_or(0);
    if !(6..=9).contains(&major) {
        return Err(format!(
            "lockfile version {version} isn't supported (6 to 9 are)"
        ));
    }
    let (root, base) = match doc.value.pointer("/importers/.") {
        Some(r) => (r, "/importers/.".to_owned()),
        None => (&doc.value, String::new()),
    };
    let mut out = Lock::default();
    for section in SECTIONS {
        let Some(deps) = root[section].as_object() else {
            continue;
        };
        for (name, entry) in deps {
            // v6+: `name: { specifier, version }`; older: `name: version`.
            let (raw, at) = match entry {
                Value::Object(o) => (o.get("version"), "/version"),
                v => (Some(v), ""),
            };
            let Some(raw) = raw.and_then(|v| match v {
                Value::String(s) => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            }) else {
                continue;
            };
            // Linked workspace packages and local paths aren't versions.
            if raw.starts_with("link:") || raw.starts_with("file:") || raw.starts_with("workspace:")
            {
                continue;
            }
            // Peer suffixes: `12.3.0(react@19.0.0)`.
            let version = plain_version(raw.split('(').next().unwrap_or(&raw));
            let token = name.replace('~', "~0").replace('/', "~1");
            let pointer = format!("{base}/{section}/{token}{at}");
            out.direct.entry(name.clone()).or_insert(Resolved {
                version,
                line: doc.lines.get(&pointer).copied(),
                pointer: None,
            });
        }
    }
    Ok(out)
}
