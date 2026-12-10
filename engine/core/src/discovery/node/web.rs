//! Build, start, port and health for Node.js apps (Discovery Spec §10.4; E16-03, owner decision
//! 2026-12-10).
//!
//! - **`server`:** the `build` script when there is one; start from a plain `node <file>`
//!   `start` script (high), NestJS's `node dist/main.js`, else `[<pm>, "run", "start"]` (medium,
//!   asked); the port from a `listen(…)` default in the source (low), else 3000 (asked).
//! - **`ssr`:** Next.js starts its standalone server (`node server.js`); Nuxt its Nitro output
//!   (`node .output/server/index.mjs`); both on 3000. A Next.js app without
//!   `output: 'standalone'` gets the change proposed in `next.config` ([`super::super::proxies`]'s
//!   `code_changes`) and `DISCOVERY_NEXT_STANDALONE_MISSING` (owner decision).
//! - **`static`:** the `build` script and `build.static_output`: Vite and Astro `dist`, a Next
//!   export `out`, Nuxt `.output/public`; a custom `outDir` in the config is used and asked.
//! - **Health:** `/health`, `/healthz` or `/api/health` when the source names the route (or, for
//!   Next and Nuxt, a file route exists), else `/`; low confidence. The text search covers at
//!   most [`MAX_SOURCE_FILES`] source files under `src/`, `app/`, `pages/`, `server/`, `routes/`
//!   and the project's top folder.

use regex::Regex;
use serde_json::{Value, json};

use super::super::detectors::Confidence;
use super::super::envvars::MAX_SOURCE_FILES;
use super::super::index::{Category, Index};
use super::super::proxies::{CodeChange, sha256, unified_diff};
use super::super::resolve::{Field, Profile, Provenance, Source};

const DETECTOR: &str = "node.web";

fn source(file: &str, line: Option<usize>) -> Source {
    Source {
        file: Some(file.to_owned()),
        pointer: None,
        line,
        detector: DETECTOR.into(),
    }
}

fn field(
    value: Value,
    provenance: Provenance,
    confidence: Confidence,
    sources: Vec<Source>,
) -> Field {
    Field {
        value: Some(value),
        provenance,
        confidence,
        sources,
        candidates: Vec::new(),
        requires_confirmation: false,
        reasons: Vec::new(),
    }
}

fn text_field(p: &Profile, key: &str) -> Option<String> {
    p.fields
        .get(key)
        .and_then(|f| f.value.as_ref())
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// The first config file among `names` that's indexed, with its text.
fn config(index: &Index, names: &[&str]) -> Option<(String, String)> {
    names.iter().find_map(|n| {
        let text = String::from_utf8(index.read(n)?).ok()?;
        Some(((*n).to_owned(), text))
    })
}

const NEXT_CONFIGS: &[&str] = &[
    "next.config.js",
    "next.config.mjs",
    "next.config.ts",
    "next.config.cjs",
];

/// Source files the text searches read: under the usual folders or at the top.
fn sources(index: &Index) -> Vec<(String, String)> {
    const DIRS: &[&str] = &["src/", "app/", "pages/", "server/", "routes/"];
    index
        .entries
        .iter()
        .filter(|e| e.category == Category::Source && !e.too_large)
        .filter(|e| !e.path.contains('/') || DIRS.iter().any(|d| e.path.starts_with(d)))
        .take(MAX_SOURCE_FILES)
        .filter_map(|e| {
            let text = String::from_utf8(index.read(&e.path)?).ok()?;
            Some((e.path.clone(), text))
        })
        .collect()
}

fn line_of(text: &str, at: usize) -> usize {
    text[..at].matches('\n').count() + 1
}

/// A port given as `listen(…)`'s default.
fn port(files: &[(String, String)]) -> Option<(u16, Source)> {
    let re = Regex::new(
        r"listen\(\s*(?:process\.env\.PORT\s*(?:\|\||\?\?)\s*)?(\d{2,5})|process\.env\.PORT\s*(?:\|\||\?\?)\s*(\d{2,5})",
    )
    .ok()?;
    files.iter().find_map(|(path, text)| {
        let c = re.captures(text)?;
        let m = c.get(1).or_else(|| c.get(2))?;
        let port: u16 = m.as_str().parse().ok().filter(|p| *p >= 1)?;
        Some((port, source(path, Some(line_of(text, m.start())))))
    })
}

/// A health route the app defines, preferring `preferred` first.
fn health(
    index: &Index,
    files: &[(String, String)],
    preferred: &[&str],
) -> Option<(String, Source)> {
    // File routes: Next's app and pages routers, Nuxt's server routes.
    const FILE_ROUTES: &[&str] = &[
        "app/api/health/route.ts",
        "app/api/health/route.js",
        "src/app/api/health/route.ts",
        "src/app/api/health/route.js",
        "pages/api/health.ts",
        "pages/api/health.js",
        "src/pages/api/health.ts",
        "src/pages/api/health.js",
        "server/api/health.ts",
        "server/api/health.js",
        "server/api/health.get.ts",
    ];
    if let Some(p) = FILE_ROUTES.iter().find(|p| index.get(p).is_some()) {
        return Some(("/api/health".to_owned(), source(p, None)));
    }
    let re = Regex::new(r#"['"`](/health|/healthz|/api/health)['"`]"#).ok()?;
    let mut found: Vec<(String, Source)> = Vec::new();
    for (path, text) in files {
        for c in re.captures_iter(text) {
            let m = c.get(1)?;
            if !found.iter().any(|(r, _)| r == m.as_str()) {
                found.push((
                    m.as_str().to_owned(),
                    source(path, Some(line_of(text, m.start()))),
                ));
            }
        }
    }
    preferred
        .iter()
        .find_map(|p| found.iter().find(|(r, _)| r == p).cloned())
}

/// `next.config` with `output: 'standalone'` added, if its shape is one discovery knows.
fn add_standalone(text: &str) -> Option<String> {
    // `const nextConfig = {` (or with a type), `module.exports = {`, `export default {`.
    let open = Regex::new(
        r"(?m)^([ \t]*)(?:(?:const|let|var)\s+nextConfig(?:\s*:\s*[A-Za-z_.]+)?\s*=|module\.exports\s*=|export\s+default)\s*\{([ \t]*\}?)",
    )
    .ok()?;
    let c = open.captures(text)?;
    let whole = c.get(0)?;
    let indent = format!("{}  ", &c[1]);
    if c[2].trim() == "}" {
        // An empty object on one line: `= {}`.
        let brace = whole.end() - c[2].len();
        return Some(format!(
            "{}\n{indent}output: 'standalone',\n{}}}{}",
            &text[..brace],
            &c[1],
            &text[whole.end()..]
        ));
    }
    let rest = &text[whole.end()..];
    let eol = rest.find('\n')?;
    if !rest[..eol].trim().is_empty() {
        return None;
    }
    let at = whole.end() + eol + 1;
    Some(format!(
        "{}{indent}output: 'standalone',\n{}",
        &text[..at],
        &text[at..]
    ))
}

/// Adds `build.script`, `build.static_output` and `processes.web` for a Node.js app.
pub fn propose(index: &Index, p: &mut Profile) {
    if text_field(p, "app.language").as_deref() != Some("node") {
        return;
    }
    let (Some(framework), Some(app_type)) = (text_field(p, "framework"), text_field(p, "app.type"))
    else {
        return;
    };
    let pkg: Value = index
        .read("package.json")
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null);
    let script = |name: &str| pkg["scripts"][name].as_str().map(str::to_owned);
    let pm = text_field(p, "package_managers.node").unwrap_or_else(|| "npm".into());
    let pkg_source = |pointer: &str| Source {
        file: Some("package.json".into()),
        pointer: Some(pointer.into()),
        line: None,
        detector: DETECTOR.into(),
    };

    // Build: the `build` script (a server's TypeScript, an SSR or static build).
    if !p.fields.contains_key("build.script") {
        if script("build").is_some() {
            p.fields.insert(
                "build.script".into(),
                field(
                    json!("build"),
                    Provenance::Manifest,
                    Confidence::High,
                    vec![pkg_source("/scripts/build")],
                ),
            );
        } else if app_type != "server" {
            let mut f = field(
                json!("build"),
                Provenance::Default,
                Confidence::Low,
                Vec::new(),
            );
            f.confirm("package.json has no build script");
            p.fields.insert("build.script".into(), f);
        }
    }

    if app_type == "static" {
        let custom = |names: &[&str]| -> Option<(String, Source)> {
            let (file, text) = config(index, names)?;
            let re = Regex::new(r#"outDir:\s*['"]([^'"]+)['"]"#).ok()?;
            let c = re.captures(&text)?;
            let m = c.get(1)?;
            Some((
                m.as_str()
                    .trim_start_matches("./")
                    .trim_end_matches('/')
                    .to_owned(),
                source(&file, Some(line_of(&text, m.start()))),
            ))
        };
        let (default, configs): (&str, &[&str]) = match framework.as_str() {
            "vite-static" => (
                "dist",
                &[
                    "vite.config.ts",
                    "vite.config.js",
                    "vite.config.mjs",
                    "vite.config.mts",
                ],
            ),
            "astro-static" => (
                "dist",
                &["astro.config.mjs", "astro.config.ts", "astro.config.js"],
            ),
            "nextjs" => ("out", &[]),
            "nuxt" => (".output/public", &[]),
            _ => ("dist", &[]),
        };
        let out = match custom(configs) {
            Some((dir, src)) => {
                let mut f = field(
                    json!(dir),
                    Provenance::Inferred,
                    Confidence::Medium,
                    vec![src],
                );
                f.confirm("the output folder was read from the build config as text");
                f
            }
            None if framework == "static-generic" => {
                let mut f = field(
                    json!(default),
                    Provenance::Default,
                    Confidence::Low,
                    Vec::new(),
                );
                f.confirm("the build's output folder couldn't be told from the project");
                f
            }
            None => field(
                json!(default),
                Provenance::Inferred,
                Confidence::High,
                Vec::new(),
            ),
        };
        p.fields.insert("build.static_output".into(), out);
        return;
    }

    // Start, port and health for a web process.
    let files = sources(index);
    let mut reasons = Vec::new();
    let mut confidence = Confidence::High;
    let mut srcs = Vec::new();
    let (command, port_value, preferred): (Option<Value>, u16, &[&str]) = match framework.as_str() {
        "nextjs" => {
            srcs.push(pkg_source("/dependencies/next"));
            standalone(index, p);
            (
                Some(json!(["node", "server.js"])),
                3000,
                &["/api/health", "/health", "/healthz"],
            )
        }
        "nuxt" => (
            Some(json!(["node", ".output/server/index.mjs"])),
            3000,
            &["/api/health", "/health", "/healthz"],
        ),
        _ => {
            let start = script("start");
            let simple = Regex::new(r"^\s*node\s+([A-Za-z0-9_./-]+\.[cm]?js)\s*$").ok();
            let command = match (&start, framework.as_str()) {
                (Some(s), _) if simple.as_ref().and_then(|r| r.captures(s)).is_some() => {
                    let file = simple
                        .as_ref()
                        .and_then(|r| r.captures(s))
                        .map(|c| c[1].to_owned());
                    srcs.push(pkg_source("/scripts/start"));
                    file.map(|f| json!(["node", f]))
                }
                (_, "nestjs") => {
                    srcs.push(pkg_source("/dependencies/@nestjs~1core"));
                    Some(json!(["node", "dist/main.js"]))
                }
                (Some(_), _) => {
                    srcs.push(pkg_source("/scripts/start"));
                    confidence = Confidence::Medium;
                    reasons.push(format!(
                        "the start script isn't a plain `node <file>`, so it runs through {pm}"
                    ));
                    Some(json!([pm, "run", "start"]))
                }
                (None, _) => {
                    confidence = Confidence::Low;
                    reasons.push("package.json has no start script".to_owned());
                    None
                }
            };
            let port = match port(&files) {
                Some((n, s)) => {
                    srcs.push(s);
                    if confidence == Confidence::High {
                        confidence = Confidence::Low;
                    }
                    n
                }
                None => {
                    reasons.push("no port was found in the code, so 3000 is assumed".to_owned());
                    3000
                }
            };
            (command, port, &["/health", "/healthz", "/api/health"])
        }
    };
    let path = match health(index, &files, preferred) {
        Some((path, s)) => {
            srcs.push(s);
            path
        }
        None => "/".to_owned(),
    };
    let mut web = json!({ "port": port_value, "health_check": { "path": path } });
    if let Some(c) = command {
        web["command"] = c;
    }
    let mut f = field(web, Provenance::Inferred, confidence, srcs);
    for r in reasons {
        f.confirm(r);
    }
    p.fields.insert("processes.web".into(), f);
}

/// Next.js's standalone output: proposed in `next.config` when it isn't set.
fn standalone(index: &Index, p: &mut Profile) {
    let found = config(index, NEXT_CONFIGS);
    if let Some((_, text)) = &found
        && Regex::new(r#"output:\s*['"]standalone['"]"#).is_ok_and(|r| r.is_match(text))
    {
        return;
    }
    let why = "Next.js builds its small production server only with output: 'standalone' in next.config, which isn't set.";
    let change = found.as_ref().and_then(|(file, text)| {
        let new = add_standalone(text)?;
        let diff = unified_diff(file, text, &new)?;
        Some(CodeChange {
            id: "nextjs.standalone".into(),
            file: file.clone(),
            base_sha256: sha256(text.as_bytes()),
            description:
                "Build Next.js's standalone server, which the image runs with node server.js."
                    .into(),
            diff,
            content: new,
        })
    });
    match change {
        Some(c) => {
            p.warnings.push((
                "DISCOVERY_NEXT_STANDALONE_MISSING".into(),
                format!("{why} A change to {} is proposed.", c.file),
            ));
            p.code_changes.push(c);
        }
        None => p.warnings.push((
            "DISCOVERY_NEXT_STANDALONE_MISSING".into(),
            format!("{why} Add output: 'standalone' to the object next.config exports."),
        )),
    }
}

#[cfg(test)]
mod tests;
