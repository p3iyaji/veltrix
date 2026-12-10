//! Environment variables (Discovery Spec §12; E15-03, owner decision 2026-12-10).
//!
//! - **Names** come from the env example files (`.env.example`, `.env.sample`, `.env.dist`;
//!   their example values are looked at only to spot credentials in a URL, never kept), from
//!   `.env` and other local env files (names only: values are skipped while reading), and from
//!   source code: `env('NAME')` in PHP, `process.env.NAME` and `import.meta.env.NAME` in JS/TS
//!   (at most [`MAX_SOURCE_FILES`] indexed source files, each within the index's limits;
//!   framework configuration such as Laravel's `config/*.php` isn't source).
//! - **Secret or variable** ([`is_secret`]): a secret when the name contains `SECRET`,
//!   `PASSWORD`, `TOKEN`, `CREDENTIALS`, `PRIVATE` or `DSN`, has a `KEY` or `PASS` part, is
//!   `APP_KEY`, or is a `…_URL` whose example value carries `user:password@`.
//! - **Production values** are never copied from example files: variables get the known safe
//!   defaults (Laravel `APP_ENV=production`, `APP_DEBUG=false`, `LOG_CHANNEL=stderr`; Node.js
//!   `NODE_ENV=production`) or an empty value to fill in.
//! - **Framework-managed** names (`DB_HOST`, `DB_PORT`, `REDIS_HOST`, `REDIS_PORT`,
//!   `DATABASE_URL`, `REDIS_URL`) are left to the deployment templates when the service is
//!   managed, and listed apart; so are `PORT`, `HOST` and `HOSTNAME` for a Node.js server or SSR
//!   app, whose image sets them (E16-07).
//! - **Names only in code** are listed for review (`env.from_source`), never added on their own.

use std::collections::{BTreeMap, BTreeSet};

use regex::Regex;
use serde_json::{Value, json};

use super::detectors::Confidence;
use super::env;
use super::index::{Category, Index};
use super::resolve::{Field, Profile, Provenance, Source};

/// Most source files scanned for names.
pub const MAX_SOURCE_FILES: usize = 2000;

/// Words that make a name a secret wherever they appear in it.
const SECRET_WORDS: &[&str] = &[
    "SECRET",
    "PASSWORD",
    "TOKEN",
    "CREDENTIALS",
    "PRIVATE",
    "DSN",
];
/// Name parts that make a name a secret (`APP_KEY`, `DB_PASS`), as whole parts only.
const SECRET_PARTS: &[&str] = &["KEY", "PASS"];

/// Whether `name` holds a secret (§12), given its example value if there is one.
pub fn is_secret(name: &str, example: Option<&str>) -> bool {
    let upper = name.to_ascii_uppercase();
    if upper == "APP_KEY"
        || SECRET_WORDS.iter().any(|w| upper.contains(w))
        || upper.split('_').any(|p| SECRET_PARTS.contains(&p))
    {
        return true;
    }
    // A URL with credentials in it.
    upper.ends_with("_URL")
        && example.is_some_and(|v| {
            v.split_once("://")
                .and_then(|(_, rest)| rest.split_once('@'))
                .is_some_and(|(auth, _)| auth.contains(':') && !auth.contains('/'))
        })
}

fn valid_name(n: &str) -> bool {
    let mut c = n.chars();
    c.next().is_some_and(|f| f.is_ascii_uppercase() || f == '_')
        && c.all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_')
        && n.len() <= 128
}

/// Names the deployment templates fill in for managed services.
fn managed_names(p: &Profile) -> BTreeSet<&'static str> {
    let mut out = BTreeSet::new();
    let services = p
        .fields
        .get("services")
        .and_then(|f| f.value.as_ref())
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for s in services.iter().filter(|s| s["managed"] == true) {
        match s["engine"].as_str() {
            Some("mysql" | "mariadb" | "postgresql") => {
                out.extend(["DB_HOST", "DB_PORT", "DATABASE_URL"]);
            }
            Some("redis") => {
                out.extend(["REDIS_HOST", "REDIS_PORT", "REDIS_URL"]);
            }
            _ => {}
        }
    }
    // A Node.js server's image sets PORT (and Next.js and Nuxt their host) itself (E16-05): an
    // empty value in the env file would override it.
    let node = p.fields.get("app.language").and_then(|f| f.value.as_ref()) == Some(&json!("node"));
    let serves = p
        .fields
        .get("app.type")
        .and_then(|f| f.value.as_ref())
        .and_then(Value::as_str)
        .is_some_and(|t| t == "server" || t == "ssr");
    if node && serves {
        out.extend(["PORT", "HOST", "HOSTNAME"]);
    }
    out
}

/// Names used in source code (`env('X')`, `process.env.X`, `import.meta.env.X`).
fn from_source(index: &Index) -> BTreeMap<String, Source> {
    let patterns = [
        r#"\benv\(\s*['"]([A-Z_][A-Z0-9_]*)['"]"#,
        r"\bprocess\.env\.([A-Z_][A-Z0-9_]*)",
        r#"\bprocess\.env\[\s*['"]([A-Z_][A-Z0-9_]*)['"]\s*\]"#,
        r"\bimport\.meta\.env\.([A-Z_][A-Z0-9_]*)",
    ];
    let res: Vec<Regex> = patterns.iter().filter_map(|p| Regex::new(p).ok()).collect();
    // Vite's own values aren't app variables.
    let builtin = ["MODE", "DEV", "PROD", "SSR", "BASE_URL"];
    let mut out = BTreeMap::new();
    let sources = index
        .entries
        .iter()
        .filter(|e| e.category == Category::Source && !e.too_large)
        .take(MAX_SOURCE_FILES);
    for e in sources {
        let Some(bytes) = index.read(&e.path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        for re in &res {
            for c in re.captures_iter(&text) {
                let Some(m) = c.get(1) else { continue };
                let name = m.as_str();
                if builtin.contains(&name) || !valid_name(name) {
                    continue;
                }
                out.entry(name.to_owned()).or_insert_with(|| Source {
                    file: Some(e.path.clone()),
                    pointer: None,
                    line: Some(text[..m.start()].matches('\n').count() + 1),
                    detector: "envvars".into(),
                });
            }
        }
    }
    out
}

fn field(
    value: Value,
    sources: Vec<Source>,
    confidence: Confidence,
    reason: Option<&str>,
) -> Field {
    Field {
        value: Some(value),
        provenance: Provenance::Inferred,
        confidence,
        sources,
        candidates: Vec::new(),
        requires_confirmation: reason.is_some(),
        reasons: reason.map(|r| vec![r.to_owned()]).unwrap_or_default(),
    }
}

/// Adds the environment-variable proposals to `p`: `env.variables`, `env.secrets`,
/// `env.managed` and `env.from_source`.
pub fn propose(index: &Index, p: &mut Profile) {
    // Every name in an env file, with where it was first seen.
    let mut names: BTreeMap<String, (Source, Option<String>)> = BTreeMap::new();
    for e in &index.entries {
        let example = match e.category {
            Category::EnvExample => true,
            Category::EnvLocal => false,
            _ => continue,
        };
        let Some(bytes) = index.read(&e.path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        // Real env files: names only, their values never read.
        for v in env::parse(&text, !example) {
            if !valid_name(&v.name) {
                continue;
            }
            let src = Source {
                file: Some(e.path.clone()),
                pointer: None,
                line: Some(v.line),
                detector: "envvars".into(),
            };
            // Example files come first: their values tell credential URLs apart.
            let slot = names.entry(v.name.clone()).or_insert((src, None));
            if example && slot.1.is_none() {
                slot.1 = v.value;
            }
        }
    }
    let framework = p
        .fields
        .get("framework")
        .and_then(|f| f.value.as_ref())
        .and_then(Value::as_str)
        .map(str::to_owned);
    let node = p.fields.get("app.language").and_then(|f| f.value.as_ref()) == Some(&json!("node"));
    let mut defaults: BTreeMap<&str, &str> = BTreeMap::new();
    if framework.as_deref() == Some("laravel") {
        defaults.extend([
            ("APP_ENV", "production"),
            ("APP_DEBUG", "false"),
            ("LOG_CHANNEL", "stderr"),
        ]);
    }
    if node {
        defaults.insert("NODE_ENV", "production");
    }
    let managed = managed_names(p);

    let mut variables = serde_json::Map::new();
    let mut secrets = BTreeSet::new();
    let mut managed_found = BTreeSet::new();
    let mut sources = Vec::new();
    for (name, (src, example)) in &names {
        sources.push(src.clone());
        if managed.contains(name.as_str()) {
            managed_found.insert(name.clone());
        } else if is_secret(name, example.as_deref()) {
            secrets.insert(name.clone());
        } else {
            // Never the example value: a safe default, or empty to fill in.
            variables.insert(
                name.clone(),
                json!(defaults.get(name.as_str()).copied().unwrap_or("")),
            );
        }
    }
    for (name, value) in &defaults {
        variables
            .entry((*name).to_owned())
            .or_insert_with(|| json!(value));
    }
    let used: BTreeMap<String, Source> = from_source(index)
        .into_iter()
        .filter(|(n, _)| {
            !names.contains_key(n)
                && !defaults.contains_key(n.as_str())
                && !managed.contains(n.as_str())
        })
        .collect();

    if !variables.is_empty() {
        p.fields.insert(
            "env.variables".into(),
            field(
                Value::Object(variables),
                sources.clone(),
                Confidence::Medium,
                Some("these become production settings: fill in or remove the empty ones"),
            ),
        );
    }
    if !secrets.is_empty() {
        p.fields.insert(
            "env.secrets".into(),
            field(
                json!(secrets),
                sources.clone(),
                Confidence::Medium,
                Some("these become production secrets, set in the vault: confirm the list"),
            ),
        );
    }
    if !managed_found.is_empty() {
        p.fields.insert(
            "env.managed".into(),
            field(json!(managed_found), sources, Confidence::High, None),
        );
    }
    if !used.is_empty() {
        p.fields.insert(
            "env.from_source".into(),
            field(
                json!(used.keys().collect::<Vec<_>>()),
                used.into_values().collect(),
                Confidence::Low,
                Some("the code uses these, but no env file names them: review"),
            ),
        );
    }
}

#[cfg(test)]
mod tests;
