//! The file index (Discovery Spec §4, §5; E14-01).
//!
//! A bounded walk of the project folder that classifies every file, so detectors know what is
//! there without walking again:
//!
//! - **Skipped directories** (§5.1): `.git`, `node_modules`, `vendor` and the rest of the list,
//!   at any depth.
//! - **Ignore rules** (owner decisions 2026-12-09): the repository's own `.gitignore` files,
//!   from the repository's top folder down, and `.git/info/exclude`, matched with the `ignore`
//!   crate's Git-compatible matcher. Not the user's global excludes: the same files must give the
//!   same index on every computer (§3). Git itself is never run.
//! - **Allow-list** (§5.2): `.env` (names only, later), `.env.example`, `.env.sample`,
//!   `.env.dist`, `.nvmrc`, `.node-version`, `.tool-versions` and `.php-version` are indexed even
//!   when ignored.
//! - **Symbolic links** (§4): a link leading outside the repository isn't followed; one inside
//!   is followed once, and a directory already walked isn't walked again, so links can't loop.
//! - **Limits** (§4): files over 5 MiB (lock files: 50 MiB) are indexed but marked too large to
//!   read; at most 200,000 files are indexed; past a deadline the walk stops. Either way the
//!   index says it is partial.
//! - **Reading** ([`Index::read`]) only reads indexed files, within their limit, through the
//!   resolved path, so a detector can't be pointed outside the project.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use serde_json::{Value, json};

/// Directories never walked (§5.1); a name, or a path ending (`storage/framework`).
pub const SKIPPED_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "vendor",
    ".pnpm-store",
    ".yarn/cache",
    "dist",
    "build",
    ".next",
    ".nuxt",
    ".output",
    "coverage",
    "storage/framework",
    "bootstrap/cache",
    ".idea",
    ".vscode",
    "tmp",
    ".cache",
];

/// Files indexed even when the ignore rules exclude them (§5.2).
pub const ALLOW_LISTED: &[&str] = &[
    ".env",
    ".env.example",
    ".env.sample",
    ".env.dist",
    ".nvmrc",
    ".node-version",
    ".tool-versions",
    ".php-version",
];

/// The walk's limits (§4).
#[derive(Debug, Clone)]
pub struct Limits {
    pub max_files: usize,
    /// Largest file that may be read.
    pub max_file: u64,
    /// Largest lock file that may be read (parsed streaming).
    pub max_lock: u64,
    /// When to stop walking.
    pub deadline: Option<Instant>,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_files: 200_000,
            max_file: 5 << 20,
            max_lock: 50 << 20,
            deadline: None,
        }
    }
}

/// What kind of file (§5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    Manifest,
    Lock,
    FrameworkConfig,
    EnvExample,
    EnvLocal,
    Docker,
    Ci,
    DeployScript,
    Source,
    Other,
}

impl Category {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Manifest => "manifest",
            Self::Lock => "lock",
            Self::FrameworkConfig => "framework_config",
            Self::EnvExample => "env_example",
            Self::EnvLocal => "env_local",
            Self::Docker => "docker",
            Self::Ci => "ci",
            Self::DeployScript => "deploy_script",
            Self::Source => "source",
            Self::Other => "other",
        }
    }
}

/// Classifies `path` (from the project folder, `/` between names) by name and place.
pub fn classify(path: &str) -> Category {
    let name = path.rsplit('/').next().unwrap_or(path);
    let lower = name.to_ascii_lowercase();
    let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
    let ext = lower.rsplit_once('.').map_or("", |(_, e)| e);
    let stem_is = |stems: &[&str]| {
        stems.iter().any(|s| {
            lower
                .strip_prefix(s)
                .and_then(|rest| rest.strip_prefix('.'))
                .is_some_and(|e| matches!(e, "js" | "mjs" | "cjs" | "ts" | "mts" | "cts"))
        })
    };
    match lower.as_str() {
        "composer.json"
        | "package.json"
        | "pnpm-workspace.yaml"
        | ".nvmrc"
        | ".node-version"
        | ".tool-versions"
        | ".php-version" => return Category::Manifest,
        "composer.lock"
        | "package-lock.json"
        | "npm-shrinkwrap.json"
        | "pnpm-lock.yaml"
        | "yarn.lock"
        | "bun.lock"
        | "bun.lockb" => return Category::Lock,
        ".env.example" | ".env.sample" | ".env.dist" => return Category::EnvExample,
        "dockerfile"
        | ".dockerignore"
        | "compose.yaml"
        | "compose.yml"
        | "docker-compose.yaml"
        | "docker-compose.yml" => return Category::Docker,
        ".gitlab-ci.yml"
        | "bitbucket-pipelines.yml"
        | "jenkinsfile"
        | "azure-pipelines.yml"
        | ".travis.yml" => return Category::Ci,
        "deploy.php" | "envoy.blade.php" | "procfile" | "fly.toml" | "render.yaml"
        | "vercel.json" | "netlify.toml" | "deploy.sh" | ".platform.app.yaml" => {
            return Category::DeployScript;
        }
        "artisan" | "nest-cli.json" | "phpunit.xml" | "phpunit.xml.dist" | "pest.php"
        | "phpstan.neon" | "phpstan.neon.dist" | "tsconfig.json" => {
            return Category::FrameworkConfig;
        }
        _ => {}
    }
    if lower.starts_with(".env.") && (lower.ends_with(".example") || lower.ends_with(".sample")) {
        return Category::EnvExample;
    }
    if lower == ".env" || lower.starts_with(".env.") {
        return Category::EnvLocal;
    }
    if lower.starts_with("dockerfile.")
        || ext == "dockerfile"
        || ((lower.starts_with("docker-compose.") || lower.starts_with("compose."))
            && matches!(ext, "yml" | "yaml"))
    {
        return Category::Docker;
    }
    if (dir == ".github/workflows" || dir.ends_with("/.github/workflows"))
        && matches!(ext, "yml" | "yaml")
        || dir.ends_with(".circleci") && lower == "config.yml"
    {
        return Category::Ci;
    }
    if stem_is(&[
        "next.config",
        "nuxt.config",
        "vite.config",
        "astro.config",
        "svelte.config",
        "remix.config",
        "jest.config",
        "vitest.config",
        "playwright.config",
        "tailwind.config",
        "webpack.config",
    ]) || (dir == "config" && ext == "php")
        || path == "bootstrap/app.php"
    {
        return Category::FrameworkConfig;
    }
    if language(&lower).is_some() {
        return Category::Source;
    }
    Category::Other
}

/// The language of a source file, by extension.
pub fn language(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    let ext = lower.rsplit_once('.')?.1;
    Some(match ext {
        "php" => "php",
        "js" | "mjs" | "cjs" | "jsx" => "javascript",
        "ts" | "mts" | "cts" | "tsx" => "typescript",
        "vue" => "vue",
        "svelte" => "svelte",
        "astro" => "astro",
        "css" | "scss" | "sass" | "less" => "css",
        "html" | "htm" => "html",
        _ => return None,
    })
}

/// One indexed file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// From the project folder, `/` between names.
    pub path: String,
    pub category: Category,
    pub size: u64,
    /// Over the size limit: indexed, but [`Index::read`] refuses it.
    pub too_large: bool,
    /// Included only through the allow-list (§5.2): the ignore rules exclude it.
    pub allow_listed: bool,
    /// Where it is on disk, with links resolved.
    real: PathBuf,
}

/// Why the index is partial.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Partial {
    TooManyFiles,
    TimedOut,
}

/// The project's files.
#[derive(Debug, Clone)]
pub struct Index {
    pub entries: Vec<Entry>,
    pub partial: Option<Partial>,
    /// Symbolic links not followed because they lead outside the repository (or nowhere).
    pub links_outside: Vec<String>,
    /// Entries left out because their names aren't valid Unicode.
    pub unreadable_names: usize,
    limits: Limits,
}

/// The ignore rules in force for one directory: its own `.gitignore` and its parents'.
#[derive(Clone)]
struct Rules {
    /// Deepest first.
    stack: Vec<Gitignore>,
}

impl Rules {
    /// Whether `path` (absolute) is ignored: the deepest file that has an opinion decides,
    /// as in Git.
    fn ignored(&self, path: &Path, is_dir: bool) -> bool {
        for g in &self.stack {
            match g.matched(path, is_dir) {
                Match::Ignore(_) => return true,
                Match::Whitelist(_) => return false,
                Match::None => {}
            }
        }
        false
    }

    /// These rules plus the `.gitignore` of a directory: its rules are about paths under
    /// `seen` (where the walk sees it); the file is read from `real` (where it is on disk).
    fn with_dir(&self, seen: &Path, real: &Path) -> Self {
        let file = real.join(".gitignore");
        if !file.is_file() {
            return self.clone();
        }
        let mut b = GitignoreBuilder::new(seen);
        let _ = b.add(&file);
        let mut stack = Vec::with_capacity(self.stack.len() + 1);
        if let Ok(g) = b.build() {
            stack.push(g);
        }
        stack.extend(self.stack.iter().cloned());
        Self { stack }
    }
}

/// Whether the directory at `rel` (from the project folder) is always skipped.
fn skipped_dir(rel: &str) -> bool {
    SKIPPED_DIRS.iter().any(|s| {
        rel == *s
            || rel.ends_with(&format!("/{s}"))
            || (!s.contains('/') && rel.rsplit('/').next() == Some(*s))
    })
}

/// Indexes the project folder `root` (a path inside the repository whose top folder is `top`).
pub fn index(top: &Path, root: &Path, limits: &Limits) -> std::io::Result<Index> {
    let top_real = top.canonicalize()?;
    let root_real = root.canonicalize()?;
    // The repository's own rules: .git/info/exclude, then each .gitignore from the top down.
    let mut rules = Rules { stack: Vec::new() };
    let exclude = top_real.join(".git").join("info").join("exclude");
    if exclude.is_file() {
        let mut b = GitignoreBuilder::new(&top_real);
        let _ = b.add(&exclude);
        if let Ok(g) = b.build() {
            rules.stack.push(g);
        }
    }
    if let Ok(rel) = root_real.strip_prefix(&top_real) {
        let mut dir = top_real.clone();
        rules = rules.with_dir(&dir, &dir);
        for part in rel.components() {
            dir.push(part);
            rules = rules.with_dir(&dir, &dir);
        }
    } else {
        rules = rules.with_dir(&root_real, &root_real);
    }

    let mut out = Index {
        entries: Vec::new(),
        partial: None,
        links_outside: Vec::new(),
        unreadable_names: 0,
        limits: limits.clone(),
    };
    let mut walked: BTreeSet<PathBuf> = BTreeSet::from([root_real.clone()]);
    // (directory on disk, where the walk sees it, its path from the project folder, the rules
    // in force there). The two paths differ below a followed link.
    let mut todo: Vec<(PathBuf, PathBuf, String, Rules)> =
        vec![(root_real.clone(), root_real.clone(), String::new(), rules)];
    while let Some((dir, seen, rel, rules)) = todo.pop() {
        let mut names: Vec<_> = match std::fs::read_dir(&dir) {
            Ok(r) => r.filter_map(Result::ok).collect(),
            Err(_) => continue,
        };
        names.sort_by_key(std::fs::DirEntry::file_name);
        let mut subdirs = Vec::new();
        for e in names {
            if out.partial.is_some() {
                break;
            }
            if limits.deadline.is_some_and(|d| Instant::now() >= d) {
                out.partial = Some(Partial::TimedOut);
                break;
            }
            let Some(name) = e.file_name().to_str().map(str::to_owned) else {
                out.unreadable_names += 1;
                continue;
            };
            let path = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            let Ok(kind) = e.file_type() else { continue };
            let here = seen.join(&name);
            let on_disk = dir.join(&name);
            // Resolve links: outside (or nowhere) isn't followed.
            let (real, is_dir) = if kind.is_symlink() {
                match on_disk.canonicalize() {
                    Ok(t) if t.starts_with(&top_real) => {
                        let d = t.is_dir();
                        (t, d)
                    }
                    _ => {
                        out.links_outside.push(path);
                        continue;
                    }
                }
            } else {
                (on_disk, kind.is_dir())
            };
            if is_dir {
                if skipped_dir(&path) || rules.ignored(&here, true) {
                    continue;
                }
                // Each directory is walked once, however many links lead to it.
                if walked.insert(real.clone()) {
                    subdirs.push((real, here, path));
                }
                continue;
            }
            let ignored = rules.ignored(&here, false);
            let allow_listed = ALLOW_LISTED.contains(&name.as_str());
            if ignored && !allow_listed {
                continue;
            }
            if out.entries.len() >= limits.max_files {
                out.partial = Some(Partial::TooManyFiles);
                break;
            }
            let size = std::fs::metadata(&real).map(|m| m.len()).unwrap_or(0);
            let category = classify(&path);
            let max = if category == Category::Lock {
                limits.max_lock
            } else {
                limits.max_file
            };
            out.entries.push(Entry {
                path,
                category,
                size,
                too_large: size > max,
                allow_listed: ignored,
                real,
            });
        }
        // Deterministic order: subdirectories are walked in name order.
        for (real, seen, path) in subdirs.into_iter().rev() {
            let r = rules.with_dir(&seen, &real);
            todo.push((real, seen, path, r));
        }
    }
    out.entries.sort_by(|a, b| a.path.cmp(&b.path));
    out.links_outside.sort();
    Ok(out)
}

impl Index {
    /// When the indexed file at `path` last changed on disk.
    pub fn modified(&self, path: &str) -> Option<std::time::SystemTime> {
        std::fs::metadata(&self.get(path)?.real)
            .ok()?
            .modified()
            .ok()
    }

    /// The entry for `path`, if indexed.
    pub fn get(&self, path: &str) -> Option<&Entry> {
        self.entries
            .binary_search_by(|e| e.path.as_str().cmp(path))
            .ok()
            .map(|i| &self.entries[i])
    }

    /// The bytes of the indexed file at `path`, at most its limit. `None` if it isn't indexed,
    /// is too large, or can't be read.
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        let e = self.get(path)?;
        if e.too_large {
            return None;
        }
        let max = if e.category == Category::Lock {
            self.limits.max_lock
        } else {
            self.limits.max_file
        };
        let mut bytes = Vec::new();
        std::fs::File::open(&e.real)
            .ok()?
            .take(max + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        // Grown past the limit since it was indexed.
        (bytes.len() as u64 <= max).then_some(bytes)
    }

    /// The summary stored with a discovery run (§5.3): counts per category, total size,
    /// languages by extension, the manifests and lock files found, and whether it is partial.
    pub fn summary(&self) -> Value {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        let mut languages: BTreeMap<&str, usize> = BTreeMap::new();
        for e in &self.entries {
            *counts.entry(e.category.as_str()).or_default() += 1;
            if let Some(l) = language(&e.path) {
                *languages.entry(l).or_default() += 1;
            }
        }
        let paths = |c: Category| -> Vec<&str> {
            self.entries
                .iter()
                .filter(|e| e.category == c)
                .map(|e| e.path.as_str())
                .collect()
        };
        json!({
            "files": self.entries.len(),
            "total_size": self.entries.iter().map(|e| e.size).sum::<u64>(),
            "categories": counts,
            "languages": languages,
            "manifests": paths(Category::Manifest),
            "lock_files": paths(Category::Lock),
            "too_large": self.entries.iter().filter(|e| e.too_large).map(|e| e.path.as_str()).collect::<Vec<_>>(),
            "links_outside": self.links_outside,
            "partial": self.partial.map(|p| match p {
                Partial::TooManyFiles => "too_many_files",
                Partial::TimedOut => "timed_out",
            }),
        })
    }
}

#[cfg(test)]
mod tests;
