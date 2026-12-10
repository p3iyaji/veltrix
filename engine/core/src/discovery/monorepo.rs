//! Monorepos (Discovery Spec §8.4; E14-06, owner decisions 2026-12-10).
//!
//! - **Detected through** `package.json` `workspaces`, `pnpm-workspace.yaml`, `lerna.json`,
//!   `turbo.json` or `nx.json` (these two use the package manager's workspaces), or, with none
//!   of them, manifests in two or more sub-folders.
//! - **App candidates** are the workspace packages that can run on their own: a `package.json`
//!   with a `start`, `build` or `dev` script, or a Composer project with `artisan` or
//!   `public/index.php`. Shared libraries aren't candidates; they're counted. Each candidate
//!   carries the framework the detectors found in it, so the packs (E15/E16) refine the list
//!   without changes here.
//! - Choosing one makes it the project's root (`project.root.set`); other apps are added as
//!   projects of their own.

use std::collections::{BTreeMap, BTreeSet};

use globset::{GlobBuilder, GlobSetBuilder};
use serde_json::{Value, json};

use super::index::{Category, Index};
use super::yaml;

/// A workspace package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// Its folder, from the repository's top folder.
    pub path: String,
    /// `package.json`'s or `composer.json`'s `name`.
    pub name: Option<String>,
    /// `node` or `php`.
    pub kind: &'static str,
    /// The scripts that make it runnable (`start`, `build`, `dev`), or what makes a PHP app one.
    pub runs: Vec<String>,
}

impl Package {
    pub fn runnable(&self) -> bool {
        !self.runs.is_empty()
    }
}

/// A detected monorepo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    /// What declares it: `npm` (package.json workspaces), `pnpm`, `lerna`, `turbo`, `nx`, or
    /// `folders` (manifests in sub-folders).
    pub tools: Vec<&'static str>,
    /// The workspace patterns (`apps/*`, `packages/*`).
    pub patterns: Vec<String>,
    pub packages: Vec<Package>,
}

impl Workspace {
    /// The runnable packages: the app candidates.
    pub fn candidates(&self) -> impl Iterator<Item = &Package> {
        self.packages.iter().filter(|p| p.runnable())
    }

    /// As the discovery result gives it; `frameworks` maps a candidate's path to the framework
    /// the detectors found there.
    pub fn json(&self, frameworks: &BTreeMap<String, Value>) -> Value {
        json!({
            "tools": self.tools,
            "patterns": self.patterns,
            "candidates": self.candidates().map(|p| json!({
                "path": p.path,
                "name": p.name,
                "kind": p.kind,
                "runs": p.runs,
                "framework": frameworks.get(&p.path).cloned().unwrap_or(Value::Null),
            })).collect::<Vec<_>>(),
            "other_packages": self.packages.iter().filter(|p| !p.runnable()).count(),
        })
    }
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// The folder of a path (`apps/web/package.json` → `apps/web`), `""` at the top.
fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

/// The monorepo `index` (of the repository's top folder) describes, if it is one.
pub fn detect(index: &Index) -> Option<Workspace> {
    let read_json = |p: &str| -> Option<Value> { serde_json::from_slice(&index.read(p)?).ok() };
    let mut tools = Vec::new();
    let mut patterns: Vec<String> = Vec::new();
    if let Some(pkg) = read_json("package.json") {
        let ws = match &pkg["workspaces"] {
            Value::Array(_) => strings(&pkg["workspaces"]),
            Value::Object(o) => o.get("packages").map(strings).unwrap_or_default(),
            _ => Vec::new(),
        };
        if !ws.is_empty() {
            tools.push("npm");
            patterns.extend(ws);
        }
    }
    if let Some(text) = index.read("pnpm-workspace.yaml")
        && let Ok(s) = std::str::from_utf8(&text)
        && let Ok(doc) = yaml::parse(s)
    {
        tools.push("pnpm");
        patterns.extend(strings(&doc.value["packages"]));
    }
    if let Some(lerna) = read_json("lerna.json") {
        tools.push("lerna");
        patterns.extend(strings(&lerna["packages"]));
    }
    for (file, tool) in [("turbo.json", "turbo"), ("nx.json", "nx")] {
        if index.get(file).is_some() {
            tools.push(tool);
        }
    }

    // Manifests below the top folder.
    let manifests: BTreeSet<&str> = index
        .entries
        .iter()
        .filter(|e| e.category == Category::Manifest)
        .filter(|e| {
            matches!(
                e.path.rsplit('/').next(),
                Some("package.json" | "composer.json")
            )
        })
        .map(|e| folder(&e.path))
        .filter(|d| !d.is_empty())
        .collect();
    if tools.is_empty() {
        if manifests.len() < 2 {
            return None;
        }
        tools.push("folders");
    }

    // Which folders are packages: those the patterns match (all of them without patterns).
    let mut include = GlobSetBuilder::new();
    let mut exclude = GlobSetBuilder::new();
    let mut any_include = false;
    for p in &patterns {
        let (set, pat) = match p.strip_prefix('!') {
            Some(neg) => (&mut exclude, neg),
            None => {
                any_include = true;
                (&mut include, p.as_str())
            }
        };
        let pat = pat.trim_start_matches("./").trim_end_matches('/');
        if let Ok(g) = GlobBuilder::new(pat).literal_separator(true).build() {
            set.add(g);
        }
    }
    let (include, exclude) = (include.build().ok()?, exclude.build().ok()?);
    let mut packages = Vec::new();
    for dir in manifests {
        if any_include && !include.is_match(dir) || exclude.is_match(dir) {
            continue;
        }
        let pkg = read_json(&format!("{dir}/package.json"));
        let (kind, name, runs) = match pkg {
            Some(p) => {
                let runs = ["start", "build", "dev"]
                    .iter()
                    .filter(|s| p["scripts"][**s].is_string())
                    .map(|s| (*s).to_owned())
                    .collect();
                ("node", p["name"].as_str().map(str::to_owned), runs)
            }
            None => {
                let c = read_json(&format!("{dir}/composer.json")).unwrap_or(Value::Null);
                let runs = ["artisan", "public/index.php"]
                    .iter()
                    .filter(|f| index.get(&format!("{dir}/{f}")).is_some())
                    .map(|f| (*f).to_owned())
                    .collect();
                ("php", c["name"].as_str().map(str::to_owned), runs)
            }
        };
        packages.push(Package {
            path: dir.to_owned(),
            name,
            kind,
            runs,
        });
    }
    Some(Workspace {
        tools,
        patterns,
        packages,
    })
}

#[cfg(test)]
mod tests;
