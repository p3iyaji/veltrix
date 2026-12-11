//! Existing Docker and deployment files as hints (Discovery Spec §11; E14-09, owner decisions
//! 2026-12-10). Nothing is built or run: the files are read as text or YAML.
//!
//! - **Dockerfile** (`Dockerfile`, `Dockerfile.*`, `*.dockerfile`): `build.dockerfile` proposes
//!   `generated` (VELTRIX's template, the guided default) with the user's file as a candidate,
//!   and asks. The reasons say what to know about it: an `EXPOSE` without the proposed port, no
//!   `USER` in the stage that runs (root), base images not pinned by digest.
//! - **`.dockerignore`:** `build.dockerignore` records it and the required exclusions it lacks
//!   (`.env*`, `.git`, keys); E17-03 merges them in when it previews the generated files.
//! - **Compose files:** `hints.services` lists the database and Redis images and versions
//!   (`mysql:8.4` → MySQL 8.4), medium. With no `services` proposed by a pack, they become the
//!   proposal (asked).
//! - **CI files:** `hints.ci` lists each file's commands (GitHub Actions and CircleCI `run`,
//!   GitLab and Bitbucket `script`; others by name only), at most [`MAX_COMMANDS`] each, shown as
//!   hints for the pipeline.
//! - **Deploy scripts:** `hints.deployment` names the existing deployment's files. A `Procfile`'s
//!   `worker:` lines become `processes.workers` when no pack proposed any (medium, asked).

use regex::Regex;
use serde_json::{Value, json};

use super::detectors::Confidence;
use super::index::{Category, Index};
use super::parsers::{compose, dockerfile};
use super::resolve::{Field, Profile, Provenance, Source};
use super::yaml;

/// Commands kept from each CI file.
pub const MAX_COMMANDS: usize = 20;

const DETECTOR: &str = "hints";

fn source(file: &str, line: Option<usize>) -> Source {
    Source {
        file: Some(file.to_owned()),
        pointer: None,
        line,
        detector: DETECTOR.into(),
    }
}

fn field(value: Value, confidence: Confidence, sources: Vec<Source>) -> Field {
    Field {
        value: Some(value),
        provenance: Provenance::Inferred,
        confidence,
        sources,
        candidates: Vec::new(),
        requires_confirmation: false,
        reasons: Vec::new(),
    }
}

fn file_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase()
}

fn read(index: &Index, path: &str) -> Option<String> {
    String::from_utf8(index.read(path)?).ok()
}

/// The user's Dockerfile: the top folder's `Dockerfile` first.
fn dockerfile_path(index: &Index) -> Option<String> {
    let docker: Vec<&str> = index
        .entries
        .iter()
        .filter(|e| e.category == Category::Docker)
        .map(|e| e.path.as_str())
        .filter(|p| {
            let n = file_name(p);
            n == "dockerfile" || n.starts_with("dockerfile.") || n.ends_with(".dockerfile")
        })
        .collect();
    docker
        .iter()
        .find(|p| **p == "Dockerfile")
        .or_else(|| docker.first())
        .map(|p| (*p).to_owned())
}

/// What to know about a Dockerfile, for the proposed `port`.
fn dockerfile_reasons(text: &str, port: Option<u64>) -> Vec<String> {
    let stages = dockerfile::parse(text.as_bytes());
    let mut reasons = Vec::new();
    let Some(last) = stages.last() else {
        return vec!["it has no FROM, so it can't be built".into()];
    };
    if let Some(port) = port {
        let exposed: Vec<&str> = last
            .expose
            .iter()
            .map(|(p, _)| p.split('/').next().unwrap_or(p))
            .collect();
        if !exposed.is_empty() && !exposed.contains(&port.to_string().as_str()) {
            reasons.push(format!(
                "it exposes {}, but the app is proposed on {port}",
                exposed.join(", ")
            ));
        }
    }
    // The stage that runs: its USER, if any.
    let from = Regex::new(r"(?im)^\s*FROM\s").ok();
    let start = from
        .as_ref()
        .and_then(|r| r.find_iter(text).last())
        .map_or(0, |m| m.start());
    let user = Regex::new(r"(?im)^\s*USER\s+(\S+)").ok().and_then(|r| {
        r.captures_iter(&text[start..])
            .last()
            .map(|c| c[1].to_owned())
    });
    if user
        .as_deref()
        .is_none_or(|u| u == "root" || u == "0" || u.starts_with("0:") || u.starts_with("root:"))
    {
        reasons.push("it runs as root".into());
    }
    let names: Vec<&str> = stages.iter().filter_map(|s| s.name.as_deref()).collect();
    let unpinned: Vec<&str> = stages
        .iter()
        .map(|s| s.image.as_str())
        .filter(|i| !i.contains("@sha256:") && !names.contains(i) && *i != "scratch")
        .collect();
    if !unpinned.is_empty() {
        reasons.push(format!(
            "its base images aren't pinned by digest: {}",
            unpinned.join(", ")
        ));
    }
    reasons
}

/// An image's engine and version: `postgres:16-alpine` → (`postgresql`, `16`).
fn engine_of(image: &str) -> Option<(&'static str, Option<String>)> {
    let image = image.split('@').next().unwrap_or(image);
    let (name, tag) = match image.rsplit_once(':') {
        Some((n, t)) if !t.contains('/') => (n, Some(t)),
        _ => (image, None),
    };
    let base = name.rsplit('/').next().unwrap_or(name);
    let engine = match base {
        "mysql" => "mysql",
        "mariadb" => "mariadb",
        "postgres" | "postgis" => "postgresql",
        "redis" | "valkey" => "redis",
        _ => return None,
    };
    let version = tag.and_then(|t| {
        let v: String = t
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        (!v.is_empty()).then_some(v.trim_end_matches('.').to_owned())
    });
    Some((engine, version))
}

/// Each CI file's commands.
fn ci_commands(path: &str, text: &str) -> Vec<String> {
    let name = file_name(path);
    let Ok(doc) = yaml::parse(text).map(|p| p.value) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    let mut push = |v: &Value| match v {
        Value::String(s) => out.extend(
            s.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_owned),
        ),
        Value::Array(a) => out.extend(a.iter().filter_map(Value::as_str).map(str::to_owned)),
        _ => {}
    };
    let objects = |v: &Value| -> Vec<Value> {
        v.as_object()
            .map(|o| o.values().cloned().collect())
            .unwrap_or_default()
    };
    if path.contains(".github/workflows/") {
        for job in objects(&doc["jobs"]) {
            for step in job["steps"].as_array().into_iter().flatten() {
                push(&step["run"]);
            }
        }
    } else if path.ends_with(".circleci/config.yml") {
        for job in objects(&doc["jobs"]) {
            for step in job["steps"].as_array().into_iter().flatten() {
                push(&step["run"]);
                push(&step["run"]["command"]);
            }
        }
    } else if name == ".gitlab-ci.yml" {
        for job in objects(&doc) {
            push(&job["script"]);
        }
    } else if name == "bitbucket-pipelines.yml" {
        for step in doc["pipelines"]["default"].as_array().into_iter().flatten() {
            push(&step["step"]["script"]);
        }
    }
    out.truncate(MAX_COMMANDS);
    out
}

/// A `Procfile` command as argv: split on spaces, or through `sh -c` when it uses the shell.
fn argv(cmd: &str) -> Value {
    if cmd.contains(['$', '&', '|', ';', '>', '<', '"', '\'', '`', '(', '*']) {
        json!(["sh", "-c", cmd])
    } else {
        json!(cmd.split_whitespace().collect::<Vec<_>>())
    }
}

/// Adds the §11 hints.
pub fn propose(index: &Index, p: &mut Profile) {
    // The Dockerfile.
    if let Some(path) = dockerfile_path(index)
        && let Some(text) = read(index, &path)
        && !p.fields.contains_key("build.dockerfile")
    {
        let port = p
            .fields
            .get("processes.web")
            .and_then(|f| f.value.as_ref())
            .and_then(|v| v["port"].as_u64());
        let mut f = field(json!("generated"), Confidence::Medium, Vec::new());
        f.provenance = Provenance::Default;
        f.candidates.push(super::resolve::Candidate {
            value: json!(path),
            provenance: Provenance::Manifest,
            confidence: Confidence::High,
            sources: vec![source(&path, None)],
        });
        f.confirm(format!(
            "{path} exists: use it, or VELTRIX's generated Dockerfile (the default)"
        ));
        for r in dockerfile_reasons(&text, port) {
            f.confirm(format!("{path}: {r}"));
        }
        p.fields.insert("build.dockerfile".into(), f);
    }

    // .dockerignore.
    if let Some(text) = read(index, ".dockerignore") {
        let lines: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.starts_with('#'))
            .collect();
        let has = |any: &[&str]| any.iter().any(|a| lines.contains(a));
        let mut missing = Vec::new();
        if !has(&[".env", ".env*", ".env.*", "**/.env", "**/.env*"]) {
            missing.push(".env*");
        }
        if !has(&[".git", ".git/", "**/.git"]) {
            missing.push(".git");
        }
        if !has(&["*.pem", "**/*.pem"]) {
            missing.push("*.pem");
        }
        if !has(&["*.key", "**/*.key"]) {
            missing.push("*.key");
        }
        p.fields.insert(
            "build.dockerignore".into(),
            field(
                json!({ "existing": true, "missing": missing }),
                Confidence::High,
                vec![source(".dockerignore", None)],
            ),
        );
    }

    // Compose files.
    let mut services = Vec::new();
    let mut sources = Vec::new();
    for e in index.entries.iter().filter(|e| {
        e.category == Category::Docker && {
            let n = file_name(&e.path);
            n.ends_with(".yml") || n.ends_with(".yaml")
        }
    }) {
        let Some(bytes) = index.read(&e.path) else {
            continue;
        };
        let mut found = compose::parse(&bytes).unwrap_or_default();
        // In the order the file lists them.
        found.sort_by_key(|s| s.line);
        for s in found {
            let Some((engine, version)) = s.image.as_deref().and_then(engine_of) else {
                continue;
            };
            if services.iter().any(|v: &Value| v["engine"] == engine) {
                continue;
            }
            sources.push(source(&e.path, s.line));
            services.push(json!({
                "name": s.name, "engine": engine, "version": version, "file": e.path,
            }));
        }
    }
    if !services.is_empty() {
        if !p.fields.contains_key("services") {
            let proposed: Vec<Value> = services
                .iter()
                .map(|s| {
                    let engine = s["engine"].as_str().unwrap_or_default();
                    let (name, role) = match engine {
                        "postgresql" => ("postgres", "primary_database"),
                        "redis" => ("redis", "cache"),
                        other => (other, "primary_database"),
                    };
                    json!({ "name": name, "engine": engine, "role": role, "managed": true })
                })
                .collect();
            let mut f = field(json!(proposed), Confidence::Medium, sources.clone());
            f.confirm("services are taken from the Compose file: confirm them");
            p.fields.insert("services".into(), f);
        }
        p.fields.insert(
            "hints.services".into(),
            field(json!(services), Confidence::Medium, sources),
        );
    }

    // CI files.
    let ci: Vec<Value> = index
        .entries
        .iter()
        .filter(|e| e.category == Category::Ci)
        .map(|e| {
            let commands = read(index, &e.path)
                .map(|t| ci_commands(&e.path, &t))
                .unwrap_or_default();
            json!({ "file": e.path, "commands": commands })
        })
        .collect();
    if !ci.is_empty() {
        let s = ci
            .iter()
            .filter_map(|c| c["file"].as_str())
            .map(|f| source(f, None))
            .collect();
        p.fields
            .insert("hints.ci".into(), field(json!(ci), Confidence::High, s));
    }

    // Deploy scripts, and the Procfile's workers.
    let mut deployment: Vec<String> = index
        .entries
        .iter()
        .filter(|e| e.category == Category::DeployScript)
        .map(|e| e.path.clone())
        .collect();
    for extra in ["ecosystem.config.js", "ecosystem.config.cjs"] {
        if index.get(extra).is_some() {
            deployment.push(extra.into());
        }
    }
    if !deployment.is_empty() {
        let s = deployment.iter().map(|f| source(f, None)).collect();
        p.fields.insert(
            "hints.deployment".into(),
            field(json!(deployment), Confidence::High, s),
        );
    }
    if let Some(text) = read(index, "Procfile")
        && !p.fields.contains_key("processes.workers")
    {
        let line = Regex::new(r"(?m)^([A-Za-z0-9_-]+):\s*(\S.*)$").ok();
        let workers: Vec<(String, String, usize)> = line
            .iter()
            .flat_map(|r| r.captures_iter(&text))
            .filter(|c| c[1].contains("worker"))
            .map(|c| {
                let at = c.get(0).map_or(0, |m| m.start());
                (
                    c[1].to_ascii_lowercase().replace('_', "-"),
                    c[2].trim().to_owned(),
                    text[..at].matches('\n').count() + 1,
                )
            })
            .collect();
        if !workers.is_empty() {
            let value: Vec<Value> = workers
                .iter()
                .map(|(name, cmd, _)| json!({ "name": name, "command": argv(cmd), "count": 1 }))
                .collect();
            let sources = workers
                .iter()
                .map(|(_, _, l)| source("Procfile", Some(*l)))
                .collect();
            let mut f = field(json!(value), Confidence::Medium, sources);
            f.confirm("workers are taken from the Procfile: confirm them");
            p.fields.insert("processes.workers".into(), f);
        }
    }
}

#[cfg(test)]
mod tests;
