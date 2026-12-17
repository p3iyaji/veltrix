//! Known-issue rules, L1-1xx (Catalogue Spec §14; E19-02, owner decisions 2026-12-17).
//!
//! Each rule in the catalogue's `known-issues.json` is a condition over facts about the app:
//! `all`, `any` and `not` of `runtime`, `service`, `package`, `php_extension`, `framework`,
//! `env_example`, `upgrade_from` and `app_type`. A rule that holds becomes a check with the
//! rule's ID, message and explanation ID: `error` is failed, `warning` a warning and `info`
//! passed, with the severity in its evidence. Rules that don't hold are left out, like other
//! checks that don't apply, and so are retired rules.
//!
//! Facts can be unknown: a framework version with no lock to read it from, a package with no
//! lock, an app type not yet known, a constraint the engine can't parse. Conditions are
//! three-valued (true, false, unknown, as Kleene logic), and a rule fires only when its
//! condition is true, so a missing fact never raises an issue.
//!
//! `upgrade_from` is about "the service in the enclosing condition". The rule is evaluated once
//! for each selected service in turn as that service: a `service` condition for its engine
//! matches only it, and `upgrade_from` holds when its earlier version (`Previous`) is on the
//! given line. With no services the rule is evaluated once, with `upgrade_from` false.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::{Check, Inputs, Previous, Status};
use crate::versions::{composer, npm};

/// A condition's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Truth {
    Yes,
    No,
    Unknown,
}

use Truth::{No, Unknown, Yes};

impl Truth {
    fn from(b: bool) -> Self {
        if b { Yes } else { No }
    }
}

/// Packages of one ecosystem: `None` when the app doesn't use it, `Some(None)` when it does but
/// there's no lock to read, otherwise every locked package (lowercased for Composer) with its
/// versions.
pub type Packages = Option<Option<BTreeMap<String, BTreeSet<String>>>>;

/// One selected service.
#[derive(Debug)]
struct Service {
    name: String,
    engine: String,
    version: String,
}

/// What rules are evaluated against.
#[derive(Debug)]
pub struct Facts<'a> {
    /// Selected runtimes: the patch the catalogue stands for, or `None` if the selected version
    /// isn't in the catalogue.
    runtimes: BTreeMap<String, Option<String>>,
    services: Vec<Service>,
    previous: &'a [Previous],
    composer: Packages,
    npm: Packages,
    /// PHP extensions the app needs; `complete` is false when a Composer lock is missing.
    extensions: BTreeSet<String>,
    extensions_complete: bool,
    framework: Option<&'a str>,
    app_type: Option<&'a str>,
    /// `.env.example`'s names and values: `None` when it can't be read.
    env: Option<BTreeMap<String, String>>,
}

/// The package that carries each framework's version.
const FRAMEWORK_PACKAGES: &[(&str, &str, &str)] = &[
    ("laravel", "composer", "laravel/framework"),
    ("nextjs", "npm", "next"),
    ("nuxt", "npm", "nuxt"),
    ("express", "npm", "express"),
    ("fastify", "npm", "fastify"),
    ("nestjs", "npm", "@nestjs/core"),
    ("koa", "npm", "koa"),
    ("vite-static", "npm", "vite"),
    ("astro-static", "npm", "astro"),
];

/// Largest `.env.example` read.
const MAX_ENV: u64 = 1024 * 1024;

impl<'a> Facts<'a> {
    /// The facts for `i`. `runtimes` are the selected runtimes the catalogue has, with their
    /// patches.
    pub fn gather(
        i: &Inputs<'a>,
        runtimes: &[(&str, String)],
        composer: Packages,
        npm: Packages,
        extensions: BTreeSet<String>,
        extensions_complete: bool,
    ) -> Self {
        let mut selected = BTreeMap::new();
        for id in ["php", "node"] {
            if i.dependencies["runtimes"][id]["selected"].is_string() {
                let patch = runtimes
                    .iter()
                    .find(|(r, _)| *r == id)
                    .map(|(_, p)| p.clone());
                selected.insert(id.to_owned(), patch);
            }
        }
        let services = i.dependencies["services"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| {
                Some(Service {
                    name: s["name"].as_str()?.to_owned(),
                    engine: s["engine"].as_str()?.to_owned(),
                    version: s["version"].as_str().unwrap_or("").to_owned(),
                })
            })
            .collect();
        Self {
            runtimes: selected,
            services,
            previous: i.previous,
            composer,
            npm,
            extensions,
            extensions_complete,
            framework: i.framework,
            app_type: i.app_type,
            env: env_example(&i.root.join(".env.example")),
        }
    }
}

/// `NAME=value` lines (with `export`, quotes and ` #` comments); an absent file has no names.
fn env_example(path: &std::path::Path) -> Option<BTreeMap<String, String>> {
    let mut names = BTreeMap::new();
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(names),
        Err(_) => return None,
    };
    if !meta.is_file() || meta.len() > MAX_ENV {
        return None;
    }
    let text = String::from_utf8(std::fs::read(path).ok()?).ok()?;
    for line in text.lines() {
        let line = line.trim();
        let line = line.strip_prefix("export ").unwrap_or(line);
        if line.starts_with('#') {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        let value = if let Some(q) = value.chars().next().filter(|c| *c == '"' || *c == '\'') {
            value[1..].split(q).next().unwrap_or("")
        } else {
            value.split(" #").next().unwrap_or("").trim_end()
        };
        names.insert(name.trim().to_owned(), value.to_owned());
    }
    Some(names)
}

/// Whether `version` satisfies `constraint` in `ecosystem`'s syntax (CC7).
fn satisfies(ecosystem: &str, version: &str, constraint: &str) -> Truth {
    if ecosystem == "npm" {
        if npm::parse(constraint).is_err() || npm::Version::parse(version).is_err() {
            return Unknown;
        }
        Truth::from(npm::satisfies(version, constraint))
    } else {
        match composer::satisfies(version, constraint) {
            Ok(b) => Truth::from(b),
            Err(_) => Unknown,
        }
    }
}

/// A line (`8.0`, `24`) and a version on it (`8.0`, `8.0.36`).
fn on_line(version: &str, line: &str) -> bool {
    version == line
        || version
            .strip_prefix(line)
            .is_some_and(|rest| rest.starts_with('.'))
}

impl Facts<'_> {
    fn eval(&self, c: &Value, focus: Option<&Service>) -> Truth {
        let Some((key, v)) = c
            .as_object()
            .filter(|o| o.len() == 1)
            .and_then(|o| o.iter().next())
        else {
            return Unknown;
        };
        match key.as_str() {
            "all" => {
                let Some(items) = v.as_array().filter(|a| !a.is_empty()) else {
                    return Unknown;
                };
                let mut t = Yes;
                for item in items {
                    match self.eval(item, focus) {
                        No => return No,
                        Unknown => t = Unknown,
                        Yes => {}
                    }
                }
                t
            }
            "any" => {
                let Some(items) = v.as_array().filter(|a| !a.is_empty()) else {
                    return Unknown;
                };
                let mut t = No;
                for item in items {
                    match self.eval(item, focus) {
                        Yes => return Yes,
                        Unknown => t = Unknown,
                        No => {}
                    }
                }
                t
            }
            "not" => match self.eval(v, focus) {
                Yes => No,
                No => Yes,
                Unknown => Unknown,
            },
            "runtime" => {
                let Some(id) = v["id"].as_str() else {
                    return Unknown;
                };
                match self.runtimes.get(id) {
                    None => No,
                    Some(patch) => match v["version"].as_str() {
                        None => Yes,
                        Some(c) => match patch {
                            Some(p) => {
                                satisfies(if id == "node" { "npm" } else { "composer" }, p, c)
                            }
                            None => Unknown,
                        },
                    },
                }
            }
            "service" => {
                let Some(engine) = v["engine"].as_str() else {
                    return Unknown;
                };
                let test = |s: &Service| match v["version"].as_str() {
                    None => Yes,
                    Some(c) => satisfies("composer", &s.version, c),
                };
                if let Some(f) = focus.filter(|f| f.engine == engine) {
                    return test(f);
                }
                let mut t = No;
                for s in self.services.iter().filter(|s| s.engine == engine) {
                    match test(s) {
                        Yes => return Yes,
                        Unknown => t = Unknown,
                        No => {}
                    }
                }
                t
            }
            "upgrade_from" => {
                let (Some(line), Some(f)) = (v.as_str(), focus) else {
                    return No;
                };
                Truth::from(
                    self.previous.iter().any(|p| {
                        p.name == f.name && p.engine == f.engine && on_line(&p.version, line)
                    }),
                )
            }
            "package" => {
                let (Some(eco), Some(name)) = (v["ecosystem"].as_str(), v["name"].as_str()) else {
                    return Unknown;
                };
                self.package(eco, name, v["version"].as_str())
            }
            "php_extension" => {
                let Some(name) = v["name"].as_str() else {
                    return Unknown;
                };
                if !self.runtimes.contains_key("php") {
                    No
                } else if self.extensions.contains(&name.to_ascii_lowercase()) {
                    Yes
                } else if self.extensions_complete {
                    No
                } else {
                    Unknown
                }
            }
            "framework" => {
                let (Some(name), Some(framework)) = (v["name"].as_str(), self.framework) else {
                    return Unknown;
                };
                if name != framework {
                    return No;
                }
                let Some(c) = v["version"].as_str() else {
                    return Yes;
                };
                match FRAMEWORK_PACKAGES.iter().find(|(f, _, _)| *f == framework) {
                    // A known framework whose version lives in a locked package.
                    Some((_, eco, package)) => match self.package(eco, package, Some(c)) {
                        No if !self.locked(eco, package) => Unknown,
                        t => t,
                    },
                    None => Unknown,
                }
            }
            "env_example" => {
                let Some(name) = v["name"].as_str() else {
                    return Unknown;
                };
                let Some(env) = &self.env else {
                    return Unknown;
                };
                match (env.get(name), v["equals"].as_str()) {
                    (None, _) => No,
                    (Some(_), None) => Yes,
                    (Some(value), Some(want)) => Truth::from(value == want),
                }
            }
            "app_type" => match (v.as_str(), self.app_type) {
                (Some(want), Some(t)) => Truth::from(want == t),
                _ => Unknown,
            },
            _ => Unknown,
        }
    }

    fn packages(&self, eco: &str) -> Option<&Packages> {
        match eco {
            "composer" => Some(&self.composer),
            "npm" => Some(&self.npm),
            _ => None,
        }
    }

    fn locked(&self, eco: &str, name: &str) -> bool {
        let name = if eco == "composer" {
            name.to_ascii_lowercase()
        } else {
            name.to_owned()
        };
        matches!(self.packages(eco), Some(Some(Some(p))) if p.contains_key(&name))
    }

    fn package(&self, eco: &str, name: &str, constraint: Option<&str>) -> Truth {
        let Some(packages) = self.packages(eco) else {
            return Unknown;
        };
        let locked = match packages {
            None => return No,
            Some(None) => return Unknown,
            Some(Some(p)) => p,
        };
        let key = if eco == "composer" {
            name.to_ascii_lowercase()
        } else {
            name.to_owned()
        };
        let Some(versions) = locked.get(&key) else {
            return No;
        };
        let Some(c) = constraint else {
            return Yes;
        };
        let mut t = No;
        for version in versions {
            match satisfies(eco, version, c) {
                Yes => return Yes,
                Unknown => t = Unknown,
                No => {}
            }
        }
        t
    }
}

/// The checks for the rules that hold, in the order of `known-issues.json`.
pub fn evaluate(rules: &[Value], facts: &Facts<'_>) -> Vec<Check> {
    let mut checks = Vec::new();
    for rule in rules {
        if rule["retired"] == true {
            continue;
        }
        let (Some(id), Some(message), Some(explanation)) = (
            rule["id"].as_str(),
            rule["message"].as_str(),
            rule["explanation_id"].as_str(),
        ) else {
            continue;
        };
        let status = match rule["severity"].as_str() {
            Some("error") => Status::Failed,
            Some("warning") => Status::Warning,
            Some("info") => Status::Passed,
            _ => continue,
        };
        // The services a rule is about: those of the engines it names, else all of them.
        let mut engines = BTreeSet::new();
        service_engines(&rule["when"], &mut engines);
        let named: Vec<&Service> = facts
            .services
            .iter()
            .filter(|s| engines.contains(s.engine.as_str()))
            .collect();
        let foci: Vec<Option<&Service>> = if !named.is_empty() {
            named.into_iter().map(Some).collect()
        } else if engines.is_empty() && !facts.services.is_empty() {
            facts.services.iter().map(Some).collect()
        } else {
            vec![None]
        };
        // One check per rule: the first service it holds for is named.
        let Some(focus) = foci
            .into_iter()
            .find(|f| facts.eval(&rule["when"], *f) == Yes)
        else {
            continue;
        };
        let mut evidence = json!({
            "rule": id,
            "title": rule["title"],
            "severity": rule["severity"],
        });
        if let Some(links) = rule.get("links") {
            evidence["links"] = links.clone();
        }
        if let Some(s) = focus.filter(|_| mentions_service(&rule["when"])) {
            evidence["service"] =
                json!({ "name": s.name, "engine": s.engine, "version": s.version });
            if let Some(p) = facts.previous.iter().find(|p| p.name == s.name) {
                evidence["service"]["from"] = json!({ "version": p.version, "source": p.from });
            }
        }
        checks.push(Check {
            id: id.to_owned(),
            status,
            message: message.to_owned(),
            evidence,
            explanation_id: explanation.to_owned(),
            fix: None,
        });
    }
    checks
}

/// Whether a condition names a service or an upgrade.
fn mentions_service(c: &Value) -> bool {
    match c {
        Value::Object(o) => {
            o.contains_key("service")
                || o.contains_key("upgrade_from")
                || o.values().any(mentions_service)
        }
        Value::Array(a) => a.iter().any(mentions_service),
        _ => false,
    }
}

/// The engines a condition's `service` facts name.
fn service_engines<'v>(c: &'v Value, out: &mut BTreeSet<&'v str>) {
    match c {
        Value::Object(o) => {
            if let Some(e) = o.get("service").and_then(|s| s["engine"].as_str()) {
                out.insert(e);
            }
            o.values().for_each(|v| service_engines(v, out));
        }
        Value::Array(a) => a.iter().for_each(|v| service_engines(v, out)),
        _ => {}
    }
}
