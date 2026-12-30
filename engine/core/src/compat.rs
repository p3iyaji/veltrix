//! Compatibility Level 1: constraint checks (Catalogue Spec §12; E19-01, owner decisions
//! 2026-12-17).
//!
//! [`level1`] is a pure function of the project's files, `dependencies.json`, the catalogue
//! bundle, the target architectures, the services' earlier versions and whether production is
//! being judged. No containers, no network; it reads a handful of files and finishes well within
//! the 2-second budget. The result is the §15 report: each check's status (passed, failed,
//! warning, not run, unknown), message, evidence, explanation ID and fix. Storing reports and
//! the `compat.*` operations come with E19-04. Known-issue rules (L1-1xx) run last ([`rules`]).
//!
//! Checks that don't apply are left out (no PHP: no PHP checks). As built:
//! - **L1-001** the selected runtime's latest patch satisfies the root constraint
//!   (`composer.json` `require.php`, `package.json` `engines.node`); a selected line the
//!   catalogue lacks fails here.
//! - **L1-002** the lock-derived constraints: every locked Composer package's `require.php`
//!   (`packages-dev` too, marked, since test images install them) and every `engines.node`
//!   npm and pnpm record. Yarn records none: passed with that note.
//! - **L1-003** a lock file next to each manifest (warning).
//! - **L1-004** the lock is in sync: Composer's `content-hash` ([`hash`]) and each
//!   `composer.json` requirement satisfied by its locked version; npm and pnpm locks record the
//!   same range as `package.json` with a version in it; Yarn has an entry for each range.
//! - **L1-005** every PHP extension needed (Composer requirements, `dependencies.json`) is built
//!   into PHP, bundled with the selected line, or installable for it.
//! - **L1-006** extensions the services (or locked packages) imply are installed (warning, with
//!   an *Add extension* fix).
//! - **L1-007** an end-of-life runtime: failed when judging production, a warning otherwise.
//! - **L1-008** a `security` or `maintenance_lts` runtime ending within 6 months (warning).
//! - **L1-009** each service version is in the catalogue and not end of life; `innovation`
//!   versions warn when judging production.
//! - **L1-010** `packageManager`'s version is in the catalogue (npm comes with Node.js).
//! - **L1-011** every image the build, jobs and services use has the target platforms; with no
//!   server known the target is `linux/amd64`, said to be assumed.
//! - **L1-012** `config.platform.php` names another line than the selected PHP (warning).
//! - **L1-013** a service whose version changed since `previous` (the deployed release's, or the
//!   last commit's): a supported in-place upgrade warns, anything else fails; not run without an
//!   earlier version.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;
use serde_json::{Value, json};

use crate::versions::{composer, npm};

pub mod deps;
pub mod hash;
pub mod level2;
pub mod node;
pub mod rules;
pub mod service;
pub mod store;

use node::{GROUPS, Kind, NodeLock};

/// A check's result (§15; the same statuses as readiness).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Passed,
    Warning,
    Failed,
    NotRun,
    Unknown,
}

/// One check.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Check {
    pub id: String,
    pub status: Status,
    pub message: String,
    #[serde(skip_serializing_if = "Value::is_null")]
    pub evidence: Value,
    pub explanation_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Summary {
    pub passed: u32,
    pub failed: u32,
    pub warning: u32,
    pub not_run: u32,
    pub unknown: u32,
}

/// A Level 1 report (§15, without the ID and commit E19-04 adds when storing it).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub level: u8,
    pub catalogue_version: String,
    /// The versions judged: `php`, `node` and each service's name.
    pub targets: BTreeMap<String, String>,
    pub summary: Summary,
    pub checks: Vec<Check>,
}

impl Report {
    pub fn json(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }

    /// The checks with `id`.
    pub fn checks(&self, id: &str) -> impl Iterator<Item = &Check> {
        self.checks.iter().filter(move |c| c.id == id)
    }
}

/// The catalogue bundle, as Level 1 reads it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Catalogue {
    pub version: String,
    /// `runtimes/<id>.json` by ID.
    pub runtimes: BTreeMap<String, Value>,
    /// `services/<id>.json` by ID.
    pub services: BTreeMap<String, Value>,
    pub php_extensions: Vec<Value>,
    pub package_managers: Vec<Value>,
    /// `images.json`.
    pub images: Value,
    /// `known-issues.json` (§14; E19-02).
    pub known_issues: Vec<Value>,
}

impl Catalogue {
    /// The bundle unpacked in `dir` (already verified, E12-02).
    pub fn from_dir(dir: &Path) -> Option<Self> {
        let read = |name: &str| -> Option<Value> {
            serde_json::from_slice(&std::fs::read(dir.join(name)).ok()?).ok()
        };
        let manifest = read("manifest.json")?;
        let list = |name: &str| {
            read(name)
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default()
        };
        let mut runtimes = BTreeMap::new();
        for id in ["php", "node"] {
            if let Some(v) = read(&format!("runtimes/{id}.json")) {
                runtimes.insert(id.to_owned(), v);
            }
        }
        let mut services = BTreeMap::new();
        for id in ["mysql", "mariadb", "postgresql", "redis", "sqlite"] {
            if let Some(v) = read(&format!("services/{id}.json")) {
                services.insert(id.to_owned(), v);
            }
        }
        Some(Self {
            version: manifest["version"].as_str()?.to_owned(),
            runtimes,
            services,
            php_extensions: list("php-extensions.json"),
            package_managers: list("package-managers.json"),
            images: read("images.json").unwrap_or(Value::Null),
            known_issues: list("known-issues.json"),
        })
    }

    /// `selected` (`8.4`, `8.4.15`, `v22`) reduced to a line of `file` (`8.4`, `22`).
    fn line_of(file: &Value, selected: &str) -> String {
        let keep = if file["granularity"] == "major" { 1 } else { 2 };
        let plain = selected.trim_start_matches(['v', 'V']);
        let parts: Vec<&str> = plain
            .split(['-', '+'])
            .next()
            .unwrap_or("")
            .split('.')
            .collect();
        parts[..keep.min(parts.len())].join(".")
    }

    fn version<'a>(file: &'a Value, line: &str) -> Option<&'a Value> {
        file["versions"]
            .as_array()?
            .iter()
            .find(|v| v["version"] == line)
    }

    /// The patch a line stands for: `latest_patch`, or the line itself as `x.y.0`.
    fn patch(entry: &Value) -> String {
        match entry["latest_patch"].as_str() {
            Some(p) => p.to_owned(),
            None => {
                let line = entry["version"].as_str().unwrap_or("0");
                match line.matches('.').count() {
                    0 => format!("{line}.0.0"),
                    1 => format!("{line}.0"),
                    _ => line.to_owned(),
                }
            }
        }
    }

    fn image_platforms(&self, id: &str) -> Option<BTreeSet<String>> {
        self.images
            .get(id)?
            .get("platforms")?
            .as_object()
            .map(|p| p.keys().cloned().collect())
    }
}

/// The architectures images must have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Targets {
    /// `linux/amd64`, `linux/arm64`.
    pub platforms: Vec<String>,
    /// No server's architecture is known: `linux/amd64` is assumed.
    pub assumed: bool,
}

impl Targets {
    /// From the architectures recorded for the project's servers (`x86_64`, `arm64`); none
    /// known means `linux/amd64`, assumed.
    pub fn from_server_arches(arches: &[&str]) -> Self {
        let platforms: BTreeSet<String> = arches
            .iter()
            .filter_map(|a| match *a {
                "x86_64" | "amd64" => Some("linux/amd64".to_owned()),
                "arm64" | "aarch64" => Some("linux/arm64".to_owned()),
                _ => None,
            })
            .collect();
        if platforms.is_empty() {
            Self {
                platforms: vec!["linux/amd64".to_owned()],
                assumed: true,
            }
        } else {
            Self {
                platforms: platforms.into_iter().collect(),
                assumed: false,
            }
        }
    }
}

/// A service's earlier version (L1-013).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Previous {
    pub name: String,
    pub engine: String,
    pub version: String,
    /// Where it comes from, for people: `production's active release`, `the last commit`.
    pub from: String,
}

/// What Level 1 judges.
#[derive(Debug, Clone, Copy)]
pub struct Inputs<'a> {
    /// The repository's top folder at the commit.
    pub top: &'a Path,
    /// The app's root (the top, or a workspace member inside it).
    pub root: &'a Path,
    /// `.veltrix/dependencies.json`.
    pub dependencies: &'a Value,
    pub catalogue: &'a Catalogue,
    pub targets: &'a Targets,
    /// The services' earlier versions; empty when there are none.
    pub previous: &'a [Previous],
    /// Judging production readiness (L1-007, L1-009).
    pub production: bool,
    /// Today, `YYYY-MM-DD` (L1-008).
    pub today: &'a str,
    /// The app's framework and type (`project.json` `app.framework`, `app.type`), for
    /// known-issue rules; `None` when not known.
    pub framework: Option<&'a str>,
    pub app_type: Option<&'a str>,
}

/// Largest manifest or lock file read.
const MAX_FILE: u64 = 64 * 1024 * 1024;

/// PHP extensions compiled into every official PHP image (and FrankenPHP's, built on them),
/// whatever the catalogue lists as bundled. Not `mbstring`: PHP 8.6's image leaves it out, so
/// it counts only where the catalogue lists it as bundled, else as installable.
const BUILT_IN: &[&str] = &[
    "core",
    "ctype",
    "curl",
    "date",
    "dom",
    "fileinfo",
    "filter",
    "hash",
    "iconv",
    "json",
    "libxml",
    "mysqlnd",
    "openssl",
    "pcre",
    "pdo",
    "pdo_sqlite",
    "phar",
    "posix",
    "random",
    "readline",
    "reflection",
    "session",
    "simplexml",
    "sodium",
    "spl",
    "sqlite3",
    "standard",
    "tokenizer",
    "xml",
    "xmlreader",
    "xmlwriter",
    "zlib",
];

/// Days before end of life that L1-008 warns (6 months).
const EOL_WARNING_DAYS: i64 = 183;

/// How many names a message lists before "and N more".
const NAMED: usize = 3;

struct Out {
    checks: Vec<Check>,
}

impl Out {
    fn push(
        &mut self,
        id: &str,
        status: Status,
        message: impl Into<String>,
        evidence: Value,
        explanation: &str,
        fix: Option<Value>,
    ) {
        self.checks.push(Check {
            id: id.to_owned(),
            status,
            message: message.into(),
            evidence,
            explanation_id: format!("compat.{explanation}"),
            fix,
        });
    }
}

fn read_json(path: &Path) -> Option<Result<Value, String>> {
    let bytes = read_bytes(path)?;
    Some(serde_json::from_slice(&bytes).map_err(|e| e.to_string()))
}

fn read_bytes(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    std::fs::read(path).ok()
}

/// `a, b and c` / `a, b, c and 2 more`.
fn names(items: &[String]) -> String {
    let shown: Vec<&str> = items.iter().take(NAMED).map(String::as_str).collect();
    let rest = items.len().saturating_sub(NAMED);
    match (shown.len(), rest) {
        (0, _) => String::new(),
        (1, 0) => shown[0].to_owned(),
        (n, 0) => format!("{} and {}", shown[..n - 1].join(", "), shown[n - 1]),
        (_, r) => format!("{} and {r} more", shown.join(", ")),
    }
}

/// Days since 1970-01-01 of `YYYY-MM-DD`.
fn days(date: &str) -> Option<i64> {
    let mut it = date.get(..10)?.split('-');
    let (y, m, d): (i64, i64, i64) = (
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
    );
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Composer's platform names (not packages).
fn platform_name(name: &str) -> bool {
    name == "php"
        || name.starts_with("php-")
        || name.starts_with("ext-")
        || name.starts_with("lib-")
        || name.starts_with("composer-")
}

fn label(id: &str) -> &str {
    match id {
        "php" => "PHP",
        "node" => "Node.js",
        "mysql" => "MySQL",
        "mariadb" => "MariaDB",
        "postgresql" => "PostgreSQL",
        "redis" => "Redis",
        "sqlite" => "SQLite",
        other => other,
    }
}

/// A selected runtime: its catalogue file, line and entry.
struct Runtime<'a> {
    id: &'static str,
    line: String,
    entry: &'a Value,
    patch: String,
}

/// Runs the Level 1 checks.
pub fn level1(i: &Inputs<'_>) -> Report {
    let mut out = Out { checks: Vec::new() };
    let mut targets = BTreeMap::new();
    let deps = i.dependencies;
    let member = i
        .root
        .strip_prefix(i.top)
        .map(|p| {
            p.components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_default();

    let mut runtimes = Vec::new();
    for id in ["php", "node"] {
        let Some(selected) = deps["runtimes"][id]["selected"].as_str() else {
            continue;
        };
        let Some(file) = i.catalogue.runtimes.get(id) else {
            out.push(
                "L1-001",
                Status::Failed,
                format!("Catalogue {} has no {}.", i.catalogue.version, label(id)),
                json!({ "runtime": id }),
                "runtime_missing",
                None,
            );
            continue;
        };
        let line = Catalogue::line_of(file, selected);
        targets.insert(id.to_owned(), line.clone());
        match Catalogue::version(file, &line) {
            Some(entry) => runtimes.push(Runtime {
                id,
                patch: Catalogue::patch(entry),
                line,
                entry,
            }),
            None => out.push(
                "L1-001",
                Status::Failed,
                format!(
                    "{} {line} isn't in catalogue {}.",
                    label(id),
                    i.catalogue.version
                ),
                json!({ "runtime": id, "selected": selected }),
                "runtime_missing",
                Some(json!({ "kind": "suggest", "text": format!("Choose a {} version the catalogue has.", label(id)) })),
            ),
        }
    }

    let php = runtimes.iter().find(|r| r.id == "php");
    let node_rt = runtimes.iter().find(|r| r.id == "node");

    // PHP's files.
    let composer_json = read_bytes(&i.root.join("composer.json"));
    let manifest: Option<Value> = composer_json
        .as_ref()
        .and_then(|b| serde_json::from_slice(b).ok());
    let lock_bytes = read_bytes(&i.root.join("composer.lock"));
    let lock: Option<Value> = lock_bytes
        .as_ref()
        .and_then(|b| serde_json::from_slice(b).ok());

    if let Some(php) = php {
        php_checks(
            i,
            &mut out,
            php,
            composer_json.as_deref(),
            manifest.as_ref(),
            lock.as_ref(),
        );
    }

    // Node.js's files.
    let package = match read_json(&i.root.join("package.json")) {
        Some(Ok(v)) => Some(v),
        _ => None,
    };
    if let Some(package) = &package {
        node_checks(i, &mut out, node_rt, package, &member);
    }

    for rt in &runtimes {
        status_checks(i, &mut out, rt);
    }
    service_checks(i, &mut out, &mut targets);
    image_checks(i, &mut out, &runtimes);

    // L1-1xx: known-issue rules.
    let packages = lock.as_ref().map(locked_packages).unwrap_or_default();
    let composer_packages: rules::Packages = manifest.as_ref().map(|_| {
        lock.as_ref().map(|_| {
            let mut by_name: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            for p in &packages {
                by_name
                    .entry(p.name.to_ascii_lowercase())
                    .or_default()
                    .insert(p.version.to_owned());
            }
            by_name
        })
    });
    let extensions = needed_extensions(deps, manifest.as_ref(), &packages)
        .into_keys()
        .collect();
    let npm_packages: rules::Packages = package.as_ref().map(|_| {
        node_lock(i, &member)
            .filter(|(l, _)| l.unsupported.is_none())
            .map(|(l, _)| l.packages)
    });
    let facts = rules::Facts::gather(
        i,
        &runtimes
            .iter()
            .map(|r| (r.id, r.patch.clone()))
            .collect::<Vec<_>>(),
        composer_packages,
        npm_packages,
        extensions,
        manifest.is_none() || lock.is_some(),
    );
    out.checks
        .extend(rules::evaluate(&i.catalogue.known_issues, &facts));

    let summary = summarise(&out.checks);
    Report {
        level: 1,
        catalogue_version: i.catalogue.version.clone(),
        targets,
        summary,
        checks: out.checks,
    }
}

/// The count of each status.
pub(crate) fn summarise(checks: &[Check]) -> Summary {
    let mut summary = Summary::default();
    for c in checks {
        match c.status {
            Status::Passed => summary.passed += 1,
            Status::Failed => summary.failed += 1,
            Status::Warning => summary.warning += 1,
            Status::NotRun => summary.not_run += 1,
            Status::Unknown => summary.unknown += 1,
        }
    }
    summary
}

/// A Composer package from `composer.lock`.
struct LockedPackage<'a> {
    name: &'a str,
    version: &'a str,
    require: &'a Value,
    dev: bool,
}

fn locked_packages(lock: &Value) -> Vec<LockedPackage<'_>> {
    let mut all = Vec::new();
    for (key, dev) in [("packages", false), ("packages-dev", true)] {
        for p in lock[key].as_array().into_iter().flatten() {
            if let (Some(name), Some(version)) = (p["name"].as_str(), p["version"].as_str()) {
                all.push(LockedPackage {
                    name,
                    version,
                    require: &p["require"],
                    dev,
                });
            }
        }
    }
    all
}

/// The PHP extensions the app needs, each with what needs it: `ext-*` requirements in
/// `composer.json` and locked packages, and `dependencies.json`'s `php_extensions`.
fn needed_extensions(
    deps: &Value,
    manifest: Option<&Value>,
    packages: &[LockedPackage<'_>],
) -> BTreeMap<String, Vec<String>> {
    let mut needed: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut need = |ext: &str, why: String| {
        needed
            .entry(ext.to_ascii_lowercase())
            .or_default()
            .push(why);
    };
    for key in ["require", "require-dev"] {
        for (name, _) in manifest
            .and_then(|m| m[key].as_object())
            .into_iter()
            .flatten()
        {
            if let Some(ext) = name.strip_prefix("ext-") {
                need(ext, "composer.json".into());
            }
        }
    }
    for p in packages {
        for (name, _) in p.require.as_object().into_iter().flatten() {
            if let Some(ext) = name.strip_prefix("ext-") {
                need(ext, p.name.to_owned());
            }
        }
    }
    for e in deps["php_extensions"].as_array().into_iter().flatten() {
        if let Some(e) = e.as_str() {
            need(e, "dependencies.json".into());
        }
    }
    needed
}

fn php_checks(
    i: &Inputs<'_>,
    out: &mut Out,
    php: &Runtime<'_>,
    composer_json: Option<&[u8]>,
    manifest: Option<&Value>,
    lock: Option<&Value>,
) {
    let patch = &php.patch;
    let line = &php.line;
    // L1-001: the root constraint.
    if let Some(root) = manifest.and_then(|m| m["require"]["php"].as_str()) {
        match composer::satisfies(patch, root) {
            Ok(true) => out.push(
                "L1-001",
                Status::Passed,
                format!("PHP {line} ({patch}) satisfies composer.json's `{root}`."),
                json!({ "file": "composer.json", "constraint": root }),
                "root_constraint",
                None,
            ),
            Ok(false) => out.push(
                "L1-001",
                Status::Failed,
                format!("PHP {line} ({patch}) doesn't satisfy composer.json's `{root}`."),
                json!({ "file": "composer.json", "constraint": root }),
                "root_constraint",
                Some(json!({ "kind": "suggest", "text": format!("Choose a PHP version that satisfies `{root}`, or change the constraint.") })),
            ),
            Err(e) => out.push(
                "L1-001",
                Status::Unknown,
                format!("composer.json's PHP constraint `{root}` can't be read: {e}."),
                json!({ "file": "composer.json", "constraint": root }),
                "root_constraint",
                None,
            ),
        }
    }

    if composer_json.is_some() && lock.is_none() {
        // L1-003.
        out.push(
            "L1-003",
            Status::Warning,
            "composer.json has no composer.lock next to it, so dependency versions aren't fixed.",
            json!({ "file": "composer.json" }),
            "lock_missing",
            Some(json!({ "kind": "suggest", "text": "Run `composer update` and commit composer.lock." })),
        );
    }

    let packages = lock.map(locked_packages).unwrap_or_default();

    if let Some(lock) = lock {
        // L1-002: every locked package's `require.php`.
        let mut limiting = Vec::new();
        let mut unreadable = Vec::new();
        for p in &packages {
            if let Some(c) = p.require["php"].as_str() {
                match composer::satisfies(patch, c) {
                    Ok(true) => {}
                    Ok(false) => limiting.push(p),
                    Err(_) => unreadable.push(p.name.to_owned()),
                }
            }
        }
        if limiting.is_empty() {
            out.push(
                "L1-002",
                if unreadable.is_empty() {
                    Status::Passed
                } else {
                    Status::Unknown
                },
                if unreadable.is_empty() {
                    format!("Every locked package allows PHP {line} ({patch}).")
                } else {
                    format!(
                        "The PHP constraints of {} can't be read.",
                        names(&unreadable)
                    )
                },
                json!({ "file": "composer.lock" }),
                "lock_constraint",
                None,
            );
        } else {
            let listed: Vec<String> = limiting
                .iter()
                .map(|p| {
                    format!(
                        "{} {} requires PHP {}{}",
                        p.name,
                        p.version,
                        p.require["php"].as_str().unwrap_or(""),
                        if p.dev { " (development)" } else { "" }
                    )
                })
                .collect();
            out.push(
                "L1-002",
                Status::Failed,
                format!("{}.", names(&listed)),
                json!({
                    "file": "composer.lock",
                    "packages": limiting.iter().map(|p| json!({
                        "package": p.name,
                        "version": p.version,
                        "constraint": p.require["php"],
                        "dev": p.dev,
                    })).collect::<Vec<_>>(),
                }),
                "lock_constraint",
                Some(json!({ "kind": "suggest", "text": format!("Update these packages to versions that support PHP {line}, or choose another PHP version.") })),
            );
        }

        // L1-004: in sync with composer.json.
        let mut problems = Vec::new();
        let recorded = lock["content-hash"].as_str();
        let computed = composer_json.and_then(hash::content_hash);
        if let (Some(recorded), Some(computed)) = (recorded, &computed)
            && recorded != computed
        {
            problems.push("its content-hash doesn't match composer.json".to_owned());
        }
        let by_name: BTreeMap<&str, &LockedPackage<'_>> =
            packages.iter().map(|p| (p.name, p)).collect();
        let mut missing = Vec::new();
        let mut outside = Vec::new();
        for key in ["require", "require-dev"] {
            for (name, c) in manifest
                .and_then(|m| m[key].as_object())
                .into_iter()
                .flatten()
            {
                if platform_name(name) {
                    continue;
                }
                let Some(c) = c.as_str() else { continue };
                match by_name.get(name.as_str()) {
                    None => missing.push(name.clone()),
                    Some(p) => {
                        let dev_version =
                            p.version.starts_with("dev-") || p.version.ends_with("-dev");
                        if !dev_version && matches!(composer::satisfies(p.version, c), Ok(false)) {
                            outside.push(format!("{name} {} (composer.json wants {c})", p.version));
                        }
                    }
                }
            }
        }
        if !missing.is_empty() {
            problems.push(format!("it doesn't lock {}", names(&missing)));
        }
        if !outside.is_empty() {
            problems.push(format!("it locks {}", names(&outside)));
        }
        if problems.is_empty() {
            out.push(
                "L1-004",
                Status::Passed,
                "composer.lock is in sync with composer.json.",
                json!({ "file": "composer.lock", "content_hash": recorded }),
                "lock_out_of_sync",
                None,
            );
        } else {
            out.push(
                "L1-004",
                Status::Failed,
                format!("composer.lock is out of date: {}.", problems.join("; ")),
                json!({
                    "file": "composer.lock",
                    "content_hash": { "recorded": recorded, "computed": computed },
                    "not_locked": missing,
                    "outside_constraint": outside,
                }),
                "lock_out_of_sync",
                Some(json!({ "kind": "suggest", "text": "Run `composer update --lock` (or `composer update` for the changed packages) and commit composer.lock." })),
            );
        }
    }

    // L1-005: extensions needed are available for the selected PHP.
    let needed = needed_extensions(i.dependencies, manifest, &packages);
    let bundled: BTreeSet<String> = php.entry["bundled_extensions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e.as_str().map(str::to_ascii_lowercase))
        .collect();
    let installable = |ext: &str| -> Option<bool> {
        let entry = i.catalogue.php_extensions.iter().find(|e| {
            e["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(ext))
        })?;
        Some(match entry["php"].as_str() {
            Some(c) => composer::satisfies(patch, c).unwrap_or(false),
            None => true,
        })
    };
    let available = |ext: &str| {
        BUILT_IN.contains(&ext) || bundled.contains(ext) || installable(ext) == Some(true)
    };
    let mut unavailable = Vec::new();
    for (ext, why) in &needed {
        if !available(ext) {
            let reason = match installable(ext) {
                Some(false) => format!("{ext} (not for PHP {line})"),
                _ => format!("{ext} (not in the catalogue)"),
            };
            unavailable.push((reason, ext.clone(), why.clone()));
        }
    }
    if !needed.is_empty() {
        if unavailable.is_empty() {
            out.push(
                "L1-005",
                Status::Passed,
                format!(
                    "Every PHP extension needed ({}) is available for PHP {line}.",
                    needed.keys().cloned().collect::<Vec<_>>().join(", ")
                ),
                json!({ "extensions": needed.keys().collect::<Vec<_>>() }),
                "extension_unavailable",
                None,
            );
        } else {
            let reasons: Vec<String> = unavailable.iter().map(|u| u.0.clone()).collect();
            out.push(
                "L1-005",
                Status::Failed,
                format!("These PHP extensions can't be installed: {}.", names(&reasons)),
                json!({ "extensions": unavailable.iter().map(|(_, e, why)| json!({ "extension": e, "required_by": why })).collect::<Vec<_>>() }),
                "extension_unavailable",
                Some(json!({ "kind": "suggest", "text": "Choose a PHP version these extensions support, or drop the packages that need them." })),
            );
        }
    }

    // L1-006: extensions implied by services and packages are installed.
    let installed: BTreeSet<String> = i.dependencies["php_extensions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e.as_str().map(str::to_ascii_lowercase))
        .chain(bundled.iter().cloned())
        .chain(BUILT_IN.iter().map(|e| (*e).to_owned()))
        .collect();
    let engines: BTreeSet<&str> = i.dependencies["services"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["engine"].as_str())
        .collect();
    let locked: BTreeSet<&str> = packages.iter().map(|p| p.name).collect();
    for ext in &i.catalogue.php_extensions {
        let Some(name) = ext["name"].as_str() else {
            continue;
        };
        let by: Vec<String> = ext["implied_by"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|b| {
                if let Some(s) = b["service"].as_str() {
                    engines
                        .contains(s)
                        .then(|| format!("the {} service", label(s)))
                } else if let Some(p) = b["package"].as_str() {
                    locked.contains(p).then(|| p.to_owned())
                } else {
                    None
                }
            })
            .collect();
        if by.is_empty() {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if installed.contains(&lower) {
            out.push(
                "L1-006",
                Status::Passed,
                format!("{name} is installed for {}.", names(&by)),
                json!({ "extension": name, "implied_by": by }),
                "extension_implied",
                None,
            );
        } else {
            out.push(
                "L1-006",
                Status::Warning,
                format!("{} usually needs the PHP extension {name}, which isn't installed.", names(&by)),
                json!({ "extension": name, "implied_by": by }),
                "extension_implied",
                Some(json!({ "kind": "add_extension", "extension": name, "text": format!("Add {name}") })),
            );
        }
    }

    // L1-012: `config.platform.php` names another line.
    if let Some(platform) = manifest.and_then(|m| m["config"]["platform"]["php"].as_str()) {
        let file = &i.catalogue.runtimes["php"];
        let pinned = Catalogue::line_of(file, platform);
        if pinned == *line {
            out.push(
                "L1-012",
                Status::Passed,
                format!("composer.json's config.platform.php ({platform}) matches PHP {line}."),
                json!({ "file": "composer.json", "platform": platform }),
                "platform_override",
                None,
            );
        } else {
            out.push(
                "L1-012",
                Status::Warning,
                format!("composer.json's config.platform.php ({platform}) makes Composer resolve packages for PHP {pinned}, but PHP {line} is selected."),
                json!({ "file": "composer.json", "platform": platform }),
                "platform_override",
                Some(json!({ "kind": "suggest", "text": format!("Set config.platform.php to a {line} version, or remove it.") })),
            );
        }
    }
}

/// The lock file beside `package.json`, or at the top for a workspace member.
fn node_lock(i: &Inputs<'_>, member: &str) -> Option<(NodeLock, String)> {
    for (dir, m) in [(i.root, ""), (i.top, member)] {
        for kind in [Kind::Npm, Kind::Pnpm, Kind::Yarn] {
            if let Some(bytes) = read_bytes(&dir.join(kind.file())) {
                let shown = if m.is_empty() || dir == i.root {
                    kind.file().to_owned()
                } else {
                    format!("{} (repository top)", kind.file())
                };
                return Some((
                    node::read(kind, &bytes, if dir == i.root { "" } else { m }).unwrap_or(
                        NodeLock {
                            kind,
                            unsupported: Some(format!("{} can't be read", kind.file())),
                            direct: BTreeMap::new(),
                            descriptors: BTreeMap::new(),
                            engines: Vec::new(),
                            packages: BTreeMap::new(),
                        },
                    ),
                    shown,
                ));
            }
        }
        if i.root == i.top {
            break;
        }
    }
    None
}

fn node_checks(
    i: &Inputs<'_>,
    out: &mut Out,
    node_rt: Option<&Runtime<'_>>,
    package: &Value,
    member: &str,
) {
    // L1-001.
    if let (Some(rt), Some(root)) = (node_rt, package["engines"]["node"].as_str()) {
        let (line, patch) = (&rt.line, &rt.patch);
        if npm::parse(root).is_err() {
            out.push(
                "L1-001",
                Status::Unknown,
                format!("package.json's engines.node `{root}` can't be read."),
                json!({ "file": "package.json", "constraint": root }),
                "root_constraint",
                None,
            );
        } else if npm::satisfies(patch, root) {
            out.push(
                "L1-001",
                Status::Passed,
                format!("Node.js {line} ({patch}) satisfies package.json's engines.node `{root}`."),
                json!({ "file": "package.json", "constraint": root }),
                "root_constraint",
                None,
            );
        } else {
            out.push(
                "L1-001",
                Status::Failed,
                format!("Node.js {line} ({patch}) doesn't satisfy package.json's engines.node `{root}`."),
                json!({ "file": "package.json", "constraint": root }),
                "root_constraint",
                Some(json!({ "kind": "suggest", "text": format!("Choose a Node.js version that satisfies `{root}`, or change engines.node.") })),
            );
        }
    }

    // L1-010: `packageManager`.
    if let Some(pm) = package["packageManager"].as_str() {
        package_manager_check(i, out, pm);
    }

    let has_deps = GROUPS
        .iter()
        .any(|g| package[*g].as_object().is_some_and(|o| !o.is_empty()));
    let Some((lock, file)) = node_lock(i, member) else {
        if has_deps {
            out.push(
                "L1-003",
                Status::Warning,
                "package.json has no lock file (package-lock.json, pnpm-lock.yaml or yarn.lock), so dependency versions aren't fixed.",
                json!({ "file": "package.json" }),
                "lock_missing",
                Some(json!({ "kind": "suggest", "text": "Install with your package manager and commit its lock file." })),
            );
        }
        return;
    };
    if let Some(why) = &lock.unsupported {
        out.push(
            "L1-004",
            Status::Unknown,
            format!("{file} can't be checked: {why}."),
            json!({ "file": file }),
            "lock_out_of_sync",
            None,
        );
        return;
    }

    // L1-002: `engines.node` of locked packages.
    if let Some(rt) = node_rt {
        let (line, patch) = (&rt.line, &rt.patch);
        if lock.kind == Kind::Yarn {
            out.push(
                "L1-002",
                Status::Passed,
                format!("yarn.lock doesn't record packages' engines, so only package.json's engines.node is checked for Node.js {line}."),
                json!({ "file": file }),
                "lock_constraint",
                None,
            );
        } else {
            let limiting: Vec<&(String, String, String)> = lock
                .engines
                .iter()
                .filter(|(_, _, range)| npm::parse(range).is_ok() && !npm::satisfies(patch, range))
                .collect();
            if limiting.is_empty() {
                out.push(
                    "L1-002",
                    Status::Passed,
                    format!("Every locked package's engines.node allows Node.js {line} ({patch})."),
                    json!({ "file": file }),
                    "lock_constraint",
                    None,
                );
            } else {
                let listed: Vec<String> = limiting
                    .iter()
                    .map(|(n, v, r)| format!("{n} {v} requires Node.js {r}"))
                    .collect();
                out.push(
                    "L1-002",
                    Status::Failed,
                    format!("{}.", names(&listed)),
                    json!({
                        "file": file,
                        "packages": limiting.iter().map(|(n, v, r)| json!({ "package": n, "version": v, "constraint": r })).collect::<Vec<_>>(),
                    }),
                    "lock_constraint",
                    Some(json!({ "kind": "suggest", "text": format!("Update these packages to versions that support Node.js {line}, or choose another Node.js version.") })),
                );
            }
        }
    }

    // L1-004: the lock matches package.json.
    let mut stale = Vec::new();
    for group in GROUPS {
        for (name, spec) in package[*group].as_object().into_iter().flatten() {
            let Some(spec) = spec.as_str() else { continue };
            let (recorded_spec, version) = match lock.kind {
                Kind::Yarn => match lock.yarn_entry(name, spec) {
                    Some(v) => (Some(spec.to_owned()), Some(v.clone())),
                    None => (None, None),
                },
                _ => match lock.direct.get(name) {
                    Some(l) => (l.spec.clone(), l.version.clone()),
                    None => (None, None),
                },
            };
            match (recorded_spec, version) {
                (None, _) => stale.push(format!("{name} isn't locked for {spec}")),
                (Some(r), _) if r != spec => {
                    stale.push(format!(
                        "{name} is locked for {r}, package.json wants {spec}"
                    ));
                }
                (Some(_), Some(v))
                    if npm::parse(spec).is_ok()
                        && npm::Version::parse(&v).is_ok()
                        && !npm::satisfies(&v, spec) =>
                {
                    stale.push(format!("{name} {v} is outside {spec}"));
                }
                _ => {}
            }
        }
    }
    if stale.is_empty() {
        out.push(
            "L1-004",
            Status::Passed,
            format!("{file} is in sync with package.json."),
            json!({ "file": file }),
            "lock_out_of_sync",
            None,
        );
    } else {
        out.push(
            "L1-004",
            Status::Failed,
            format!("{file} is out of date: {}.", names(&stale)),
            json!({ "file": file, "problems": stale }),
            "lock_out_of_sync",
            Some(json!({ "kind": "suggest", "text": "Run your package manager's install and commit the updated lock file." })),
        );
    }
}

fn package_manager_check(i: &Inputs<'_>, out: &mut Out, pm: &str) {
    let (name, rest) = pm.split_once('@').unwrap_or((pm, ""));
    let version = rest.split('+').next().unwrap_or("");
    let entry = i
        .catalogue
        .package_managers
        .iter()
        .find(|m| m["id"] == name);
    let evidence = json!({ "file": "package.json", "packageManager": pm });
    match entry {
        None => out.push(
            "L1-010",
            Status::Failed,
            format!(
                "package.json's packageManager names {name}, which catalogue {} doesn't have.",
                i.catalogue.version
            ),
            evidence,
            "package_manager",
            None,
        ),
        Some(m) if m["provision"] == "bundled_with_node" => out.push(
            "L1-010",
            Status::Passed,
            format!("{name} comes with Node.js."),
            evidence,
            "package_manager",
            None,
        ),
        Some(m) => {
            let known: Vec<&str> = m["versions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v["version"].as_str())
                .collect();
            if known.contains(&version) {
                out.push(
                    "L1-010",
                    Status::Passed,
                    format!("{name} {version} is in catalogue {}.", i.catalogue.version),
                    evidence,
                    "package_manager",
                    None,
                );
            } else {
                let recommended = m["versions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|v| v["recommended"] == true)
                    .and_then(|v| v["version"].as_str())
                    .or_else(|| known.last().copied());
                out.push(
                    "L1-010",
                    Status::Failed,
                    format!(
                        "{name} {version} isn't in catalogue {} (it has {}).",
                        i.catalogue.version,
                        if known.is_empty() { "none".to_owned() } else { known.join(", ") }
                    ),
                    evidence,
                    "package_manager",
                    recommended.map(|r| json!({ "kind": "suggest", "text": format!("Set packageManager to {name}@{r}.") })),
                );
            }
        }
    }
}

fn status_checks(i: &Inputs<'_>, out: &mut Out, rt: &Runtime<'_>) {
    let name = label(rt.id);
    let line = &rt.line;
    let status = rt.entry["status"].as_str().unwrap_or("");
    let eol = rt.entry["eol"].as_str();
    let evidence = json!({ "runtime": rt.id, "version": line, "status": status, "eol": eol });
    if status == "eol" {
        out.push(
            "L1-007",
            if i.production { Status::Failed } else { Status::Warning },
            format!("{name} {line} has reached end of life{} and gets no security fixes.", eol.map(|d| format!(" ({d})")).unwrap_or_default()),
            evidence,
            "runtime_eol",
            Some(json!({ "kind": "suggest", "text": format!("Upgrade to a supported {name} version.") })),
        );
        return;
    }
    out.push(
        "L1-007",
        Status::Passed,
        format!(
            "{name} {line} is supported{}.",
            eol.map(|d| format!(" until {d}")).unwrap_or_default()
        ),
        evidence.clone(),
        "runtime_eol",
        None,
    );
    if matches!(status, "security" | "maintenance_lts") {
        let left = eol.and_then(days).zip(days(i.today)).map(|(e, t)| e - t);
        match left {
            Some(d) if d <= EOL_WARNING_DAYS => out.push(
                "L1-008",
                Status::Warning,
                format!("{name} {line} gets security fixes only and reaches end of life on {} ({d} days).", eol.unwrap_or("")),
                evidence,
                "runtime_eol_soon",
                Some(json!({ "kind": "suggest", "text": format!("Plan the upgrade to a newer {name} version.") })),
            ),
            _ => out.push(
                "L1-008",
                Status::Passed,
                format!("{name} {line} gets security fixes only; end of life is more than 6 months away."),
                evidence,
                "runtime_eol_soon",
                None,
            ),
        }
    }
}

fn service_checks(i: &Inputs<'_>, out: &mut Out, targets: &mut BTreeMap<String, String>) {
    let services: Vec<&Value> = i.dependencies["services"]
        .as_array()
        .map(|a| a.iter().collect())
        .unwrap_or_default();
    for s in &services {
        let (Some(name), Some(engine)) = (s["name"].as_str(), s["engine"].as_str()) else {
            continue;
        };
        let version = s["version"].as_str().unwrap_or("");
        if !version.is_empty() {
            targets.insert(name.to_owned(), version.to_owned());
        }
        let evidence = json!({ "service": name, "engine": engine, "version": version });
        let entry = i
            .catalogue
            .services
            .get(engine)
            .and_then(|f| Catalogue::version(f, version));
        let Some(entry) = entry else {
            out.push(
                "L1-009",
                Status::Failed,
                format!("{} {version} (service {name}) isn't in catalogue {}.", label(engine), i.catalogue.version),
                evidence,
                "service_status",
                Some(json!({ "kind": "suggest", "text": format!("Choose a {} version the catalogue has.", label(engine)) })),
            );
            continue;
        };
        match entry["status"].as_str().unwrap_or("") {
            "eol" => out.push(
                "L1-009",
                Status::Failed,
                format!("{} {version} (service {name}) has reached end of life.", label(engine)),
                evidence,
                "service_status",
                Some(json!({ "kind": "suggest", "text": format!("Upgrade to a supported {} version.", label(engine)) })),
            ),
            "innovation" if i.production => out.push(
                "L1-009",
                Status::Warning,
                format!("{} {version} (service {name}) is an innovation release, supported only until the next one.", label(engine)),
                evidence,
                "service_status",
                Some(json!({ "kind": "suggest", "text": format!("Use a {} LTS version in production.", label(engine)) })),
            ),
            status => out.push(
                "L1-009",
                Status::Passed,
                format!("{} {version} (service {name}) is supported ({status}).", label(engine)),
                evidence,
                "service_status",
                None,
            ),
        }

        // L1-013: an upgrade in place.
        if let Some(p) = i.previous.iter().find(|p| p.name == name) {
            let evidence = json!({ "service": name, "from": { "engine": p.engine, "version": p.version, "source": p.from }, "to": { "engine": engine, "version": version } });
            if p.engine != engine {
                out.push(
                    "L1-013",
                    Status::Failed,
                    format!("Service {name} changes from {} to {} ({}): the data has to be exported and imported.", label(&p.engine), label(engine), p.from),
                    evidence,
                    "service_upgrade",
                    Some(json!({ "kind": "suggest", "text": "Export the data, then import it into the new service." })),
                );
            } else if p.version == version {
                out.push(
                    "L1-013",
                    Status::Passed,
                    format!("Service {name} stays on {} {version}.", label(engine)),
                    evidence,
                    "service_upgrade",
                    None,
                );
            } else {
                let supported = entry["upgrade_from"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|v| v == p.version.as_str());
                if supported {
                    out.push(
                        "L1-013",
                        Status::Warning,
                        format!("Service {name} goes from {} {} ({}) to {version}: a supported in-place upgrade. Back up first.", label(engine), p.version, p.from),
                        evidence,
                        "service_upgrade",
                        None,
                    );
                } else {
                    out.push(
                        "L1-013",
                        Status::Failed,
                        format!("Service {name} goes from {} {} ({}) to {version}, which can't upgrade that data in place: it needs an export and import.", label(engine), p.version, p.from),
                        evidence,
                        "service_upgrade",
                        Some(json!({ "kind": "suggest", "text": format!("Stay on {} {}, or migrate the data by export and import.", label(engine), p.version) })),
                    );
                }
            }
        }
    }
    if i.previous.is_empty() && !services.is_empty() {
        out.push(
            "L1-013",
            Status::NotRun,
            "There's no earlier service version to compare with (nothing deployed or committed yet).",
            Value::Null,
            "service_upgrade",
            None,
        );
    }
}

fn image_checks(i: &Inputs<'_>, out: &mut Out, runtimes: &[Runtime<'_>]) {
    // (purpose, image ID)
    let mut needed: Vec<(String, String)> = Vec::new();
    for rt in runtimes {
        let images = &rt.entry["images"];
        match rt.id {
            "php" => {
                for (variant, purpose) in [("cli", "PHP jobs"), ("frankenphp", "the PHP web image")]
                {
                    if let Some(id) = images[variant].as_str() {
                        needed.push((purpose.to_owned(), id.to_owned()));
                    }
                }
                if let Some(id) = i
                    .catalogue
                    .package_managers
                    .iter()
                    .find(|m| m["id"] == "composer")
                    .and_then(|m| m["image"].as_str())
                {
                    needed.push(("Composer".to_owned(), id.to_owned()));
                }
                needed.push((
                    "installing PHP extensions".to_owned(),
                    "catalogue:php-extension-installer-2".to_owned(),
                ));
            }
            _ => {
                if let Some(id) = images["runtime"].as_str() {
                    needed.push(("Node.js".to_owned(), id.to_owned()));
                }
            }
        }
    }
    for s in i.dependencies["services"].as_array().into_iter().flatten() {
        let (Some(name), Some(engine), Some(version)) = (
            s["name"].as_str(),
            s["engine"].as_str(),
            s["version"].as_str(),
        ) else {
            continue;
        };
        if let Some(id) = i
            .catalogue
            .services
            .get(engine)
            .and_then(|f| Catalogue::version(f, version))
            .and_then(|e| e["image"].as_str())
        {
            needed.push((format!("service {name}"), id.to_owned()));
        }
    }
    if needed.is_empty() {
        return;
    }
    let mut problems = Vec::new();
    for (purpose, id) in &needed {
        match i.catalogue.image_platforms(id) {
            None => problems.push(format!("{id} ({purpose}) isn't in the catalogue's images")),
            Some(have) => {
                let lacking: Vec<&str> = i
                    .targets
                    .platforms
                    .iter()
                    .filter(|p| !have.contains(*p))
                    .map(String::as_str)
                    .collect();
                if !lacking.is_empty() {
                    problems.push(format!("{id} ({purpose}) has no {}", lacking.join(" or ")));
                }
            }
        }
    }
    let assumed = if i.targets.assumed {
        " (assumed: no server's architecture is known yet)"
    } else {
        ""
    };
    let evidence = json!({
        "platforms": i.targets.platforms,
        "assumed": i.targets.assumed,
        "images": needed.iter().map(|(p, id)| json!({ "image": id, "purpose": p })).collect::<Vec<_>>(),
    });
    if problems.is_empty() {
        out.push(
            "L1-011",
            Status::Passed,
            format!(
                "Every image needed is available for {}{assumed}.",
                i.targets.platforms.join(" and ")
            ),
            evidence,
            "image_platforms",
            None,
        );
    } else {
        out.push(
            "L1-011",
            Status::Failed,
            format!("{}{assumed}.", names(&problems)),
            evidence,
            "image_platforms",
            Some(json!({ "kind": "suggest", "text": "Choose versions whose images exist for your servers' architecture, or use servers of a supported architecture." })),
        );
    }
}

#[cfg(test)]
mod tests;
