//! The files a confirmed discovery result proposes (Discovery Spec §14; FR-25; E17-03, owner
//! decisions 2026-12-12): assembled from the saved answers, previewed as diffs, and written into
//! the project folder when the user confirms.
//!
//! - **Configuration:** `.veltrix/project.json` always. `.veltrix/dependencies.json` and
//!   `.veltrix/pipeline.json` need the catalogue (versions, images): without one installed they
//!   wait (owner decision). Environment files wait for the first server (owner decision).
//!   Everything goes through the configuration writer: schema-checked, canonical text.
//! - **Generated files:** the Dockerfile and `.dockerignore` from the Laravel or Node.js template
//!   (E15-04, E16-05) when `build.dockerfile` is `generated` and the app isn't static; they need
//!   the catalogue's pinned images, and are recorded in `.veltrix/templates.lock`. A Dockerfile
//!   that isn't VELTRIX's, or a generated file edited by hand (its hash differs from the lock),
//!   is never overwritten. An existing `.dockerignore` gets the required exclusions it lacks
//!   (E14-09).
//! - **Code changes:** discovery's proposals (trusted proxies, Next.js standalone), each written
//!   only if the file still has the hash it was proposed against, and unless the user unticks it
//!   (owner decision: on by default).
//! - **Writing** never follows a symbolic link and never leaves the project folder: each file is
//!   written to a temporary file next to it and renamed into place.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::config::versions::{Registry, Upgrade, WriteError};
use crate::discovery::proxies::{sha256, unified_diff};
use crate::selection::{self, Subject};
use crate::templates::laravel::{self as laravel_t, PackageManager};
use crate::templates::node as node_t;
use crate::templates::pipeline as pipeline_t;
use crate::templates::{Generated, Image};

/// The installed catalogue's parts generation reads.
#[derive(Debug)]
pub struct Catalogue {
    pub version: String,
    /// `images.json`.
    pub images: Value,
    /// Runtimes and services by ID (`php`, `node`, `mysql`, …).
    pub subjects: BTreeMap<String, Subject>,
}

impl Catalogue {
    /// The bundle in `dir`, as discovery's job reads it.
    pub fn load(dir: &Path, version: &str) -> Option<Catalogue> {
        let read = |p: PathBuf| {
            std::fs::read(p)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        };
        let images = read(dir.join("images.json"))?;
        let mut subjects = BTreeMap::new();
        for (folder, ids) in [
            ("runtimes", &["php", "node"][..]),
            (
                "services",
                &["mysql", "mariadb", "postgresql", "redis", "sqlite"][..],
            ),
        ] {
            for id in ids {
                if let Some(s) = read(dir.join(folder).join(format!("{id}.json")))
                    .as_ref()
                    .and_then(Subject::from_catalogue)
                {
                    subjects.insert((*id).to_owned(), s);
                }
            }
        }
        Some(Catalogue {
            version: version.to_owned(),
            images,
            subjects,
        })
    }

    /// The recommended line of `id` (`8.4`, `17`).
    fn line(&self, id: &str) -> Option<String> {
        let s = self.subjects.get(id)?;
        selection::select(
            s,
            &selection::Request {
                constraints: Vec::new(),
                pins: Vec::new(),
                hint: None,
            },
        )
        .ok()
        .map(|s| s.line)
    }

    fn image(&self, id: &str) -> Option<Image> {
        Image::from_catalogue(&self.images, id)
    }
}

/// What will happen to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    New,
    Changed,
    Unchanged,
    /// It needs something not there yet (the catalogue).
    Waiting,
    /// A generated file edited by hand: left alone.
    Edited,
    /// The user's own file, not VELTRIX's: left alone.
    Theirs,
    /// A code change whose file changed since discovery proposed it: left alone.
    Stale,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::New => "new",
            Status::Changed => "changed",
            Status::Unchanged => "unchanged",
            Status::Waiting => "waiting",
            Status::Edited => "edited",
            Status::Theirs => "theirs",
            Status::Stale => "stale",
        }
    }

    /// Whether confirming writes it.
    pub fn writes(self) -> bool {
        matches!(self, Status::New | Status::Changed)
    }
}

/// One file the plan touches, or would.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// From the project folder, `/` between names.
    pub path: String,
    /// `config`, `generated` or `code`.
    pub kind: &'static str,
    pub status: Status,
    pub content: Option<Vec<u8>>,
    /// A unified diff against the file as it is, when there's a change to show.
    pub diff: Option<String>,
    /// Why it waits or is left alone.
    pub reason: Option<String>,
    /// For a code change: its ID.
    pub change: Option<String>,
}

impl Item {
    pub fn json(&self) -> Value {
        json!({
            "path": self.path,
            "kind": self.kind,
            "status": self.status.as_str(),
            "diff": self.diff,
            "reason": self.reason,
            "change": self.change,
        })
    }
}

/// What confirming would write, and what stops it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Plan {
    pub items: Vec<Item>,
    /// Problems that stop confirming (an invalid file, a missing answer).
    pub findings: Vec<String>,
}

/// The header every generated file starts with.
const GENERATED: &str = "# generated by VELTRIX";

/// A file in `dir` (`rel` from it), unless a link is on the way.
fn read(dir: &Path, rel: &str) -> Result<Option<Vec<u8>>, String> {
    let mut p = dir.to_path_buf();
    for part in rel.split('/') {
        p.push(part);
        if let Ok(m) = p.symlink_metadata()
            && m.file_type().is_symlink()
        {
            return Err(format!("{rel} is behind a symbolic link"));
        }
    }
    match std::fs::read(&p) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{rel} can't be read: {e}")),
    }
}

/// An item for `content` at `path`, compared with what's there.
fn item(dir: &Path, path: &str, kind: &'static str, content: Vec<u8>) -> Item {
    let (status, diff, reason) = match read(dir, path) {
        Err(e) => (Status::Theirs, None, Some(e)),
        Ok(None) => (
            Status::New,
            unified_diff(path, "", &String::from_utf8_lossy(&content)),
            None,
        ),
        Ok(Some(old)) if old == content => (Status::Unchanged, None, None),
        Ok(Some(old)) => (
            Status::Changed,
            unified_diff(
                path,
                &String::from_utf8_lossy(&old),
                &String::from_utf8_lossy(&content),
            ),
            None,
        ),
    };
    Item {
        path: path.to_owned(),
        kind,
        status,
        content: Some(content),
        diff,
        reason,
        change: None,
    }
}

fn waiting(path: &str, kind: &'static str, why: &str) -> Item {
    Item {
        path: path.to_owned(),
        kind,
        status: Status::Waiting,
        content: None,
        diff: None,
        reason: Some(why.to_owned()),
        change: None,
    }
}

/// A configuration file through the writer: schema-checked, canonical.
fn config(dir: &Path, path: &str, value: &Value, plan: &mut Plan) -> Option<Item> {
    let previous = read(dir, path).ok().flatten();
    match Registry::production().write(path, previous.as_deref(), value, Upgrade::Keep) {
        Ok(w) => Some(item(dir, path, "config", w.bytes)),
        Err(WriteError::Invalid(findings)) => {
            plan.findings.extend(
                findings
                    .iter()
                    .map(|f| format!("{path}{}: {}", f.pointer, f.message)),
            );
            None
        }
        Err(e) => {
            plan.findings.push(format!("{path}: {e:?}"));
            None
        }
    }
}

/// A field's value in the result.
fn v<'a>(result: &'a Value, key: &str) -> &'a Value {
    &result["fields"][key]["value"]
}

fn text(result: &Value, key: &str) -> Option<String> {
    v(result, key).as_str().map(str::to_owned)
}

/// `8.4.15` → `8.4`; `24.11.1` → `24` when `major`.
fn line_of(version: &str, major: bool) -> String {
    let parts: Vec<&str> = version.split('.').collect();
    if major {
        parts[0].to_owned()
    } else {
        parts.iter().take(2).copied().collect::<Vec<_>>().join(".")
    }
}

fn manager(result: &Value) -> PackageManager {
    match (
        text(result, "package_managers.node").as_deref(),
        text(result, "package_managers.node.yarn").as_deref(),
    ) {
        (Some("pnpm"), _) => PackageManager::Pnpm,
        (Some("yarn"), Some("berry")) => PackageManager::YarnBerry,
        (Some("yarn"), _) => PackageManager::Yarn,
        _ => PackageManager::Npm,
    }
}

/// The `project.json` the result describes.
pub fn project_json(name: &str, slug: &str, result: &Value) -> Value {
    let mut app = Map::new();
    for (k, f) in [
        ("language", "app.language"),
        ("framework", "framework"),
        ("type", "app.type"),
    ] {
        if !v(result, f).is_null() {
            app.insert(k.into(), v(result, f).clone());
        }
    }
    let mut out = json!({ "schema_version": 1, "name": name, "slug": slug, "app": app });
    let mut pms = Map::new();
    for (k, f) in [
        ("php", "package_managers.php"),
        ("node", "package_managers.node"),
    ] {
        if let Some(s) = text(result, f) {
            pms.insert(k.into(), json!(s));
        }
    }
    if !pms.is_empty() {
        out["package_managers"] = Value::Object(pms);
    }
    let mut build = Map::new();
    build.insert(
        "dockerfile".into(),
        json!(text(result, "build.dockerfile").unwrap_or_else(|| "generated".into())),
    );
    if let Some(s) = text(result, "build.frontend.script") {
        build.insert("frontend".into(), json!({ "script": s }));
    }
    if let Some(s) = text(result, "build.script") {
        build.insert("script".into(), json!(s));
    }
    if let Some(s) = text(result, "build.static_output") {
        build.insert("static_output".into(), json!(s));
    }
    out["build"] = Value::Object(build);
    let mut processes = Map::new();
    for (k, f) in [
        ("web", "processes.web"),
        ("workers", "processes.workers"),
        ("scheduler", "processes.scheduler"),
        ("release_tasks", "processes.release_tasks"),
    ] {
        if !v(result, f).is_null() {
            processes.insert(k.into(), v(result, f).clone());
        }
    }
    out["processes"] = Value::Object(processes);
    if !v(result, "migrations").is_null() {
        out["migrations"] = v(result, "migrations").clone();
    }
    out
}

/// The services list for `dependencies.json`: each with the catalogue's recommended version.
fn services(result: &Value, cat: &Catalogue, plan: &mut Plan) -> Vec<Value> {
    let mut out = Vec::new();
    for s in v(result, "services").as_array().into_iter().flatten() {
        let engine = s["engine"].as_str().unwrap_or_default();
        let Some(version) = cat.line(engine) else {
            plan.findings
                .push(format!("the catalogue has no version of {engine}"));
            continue;
        };
        let mut e = json!({
            "name": s["name"], "engine": engine, "version": version, "role": s["role"],
        });
        if s["managed"] == false {
            e["managed"] = json!(false);
        }
        out.push(e);
    }
    out
}

/// Builds the plan for the project in `dir` from a result with every question answered.
pub fn plan(
    dir: &Path,
    name: &str,
    slug: &str,
    result: &Value,
    catalogue: Option<&Catalogue>,
    templates_lock: Option<&Value>,
) -> Plan {
    let mut plan = Plan::default();
    if let Some(i) = config(
        dir,
        ".veltrix/project.json",
        &project_json(name, slug, result),
        &mut plan,
    ) {
        plan.items.push(i);
    }
    let language = text(result, "app.language").unwrap_or_default();
    let app_type = text(result, "app.type").unwrap_or_default();
    let generated = text(result, "build.dockerfile").is_none_or(|d| d == "generated");
    let image = app_type != "static";
    const NEEDS: &str = "needs the catalogue, which isn't installed yet";

    // .dockerignore: an existing one gets the required exclusions it lacks.
    // The user's own .dockerignore (VELTRIX's carries the generated header).
    let ignore_existing = read(dir, ".dockerignore")
        .ok()
        .flatten()
        .filter(|b| !b.starts_with(GENERATED.as_bytes()));
    if image && let Some(old) = &ignore_existing {
        let text = String::from_utf8_lossy(old).into_owned();
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        let missing: Vec<&str> = [".env*", ".git", "*.pem", "*.key"]
            .into_iter()
            .filter(|r| {
                !lines.contains(r)
                    && !(*r == ".env*" && (lines.contains(&".env") && lines.contains(&".env.*")))
                    && !(*r == ".git" && lines.contains(&".git/"))
            })
            .collect();
        let mut new = text.clone();
        if !missing.is_empty() {
            if !new.ends_with('\n') && !new.is_empty() {
                new.push('\n');
            }
            new.push_str(
                "\n# Added by VELTRIX: secrets and local settings never enter the image.\n",
            );
            for m in &missing {
                new.push_str(m);
                new.push('\n');
            }
        }
        plan.items
            .push(item(dir, ".dockerignore", "generated", new.into_bytes()));
    }

    let Some(cat) = catalogue else {
        plan.items
            .push(waiting(".veltrix/dependencies.json", "config", NEEDS));
        plan.items
            .push(waiting(".veltrix/pipeline.json", "config", NEEDS));
        if image && generated {
            plan.items.push(waiting("Dockerfile", "generated", NEEDS));
            if ignore_existing.is_none() {
                plan.items
                    .push(waiting(".dockerignore", "generated", NEEDS));
            }
        }
        code_changes(dir, result, &mut plan);
        return plan;
    };

    // Runtimes: the selected versions (discovery's, or the user's).
    let php = text(result, "runtime.php.selected");
    let node = text(result, "runtime.node.selected").or_else(|| cat.line("node"));
    let mut runtimes = Map::new();
    for (lang, sel) in [("php", &php), ("node", &node)] {
        let used =
            lang == language || (lang == "node" && v(result, "build.frontend_tooling") == "node");
        if !used {
            continue;
        }
        let Some(selected) = sel else {
            plan.findings.push(format!(
                "choose the {lang} version (runtime.{lang}.selected)"
            ));
            continue;
        };
        let mut r = json!({ "selected": selected });
        if let Some(c) = text(result, &format!("runtime.{lang}.constraint")) {
            r["constraint"] = json!(c);
            if let Some(f) = result["fields"][format!("runtime.{lang}.constraint")]["because"][0]["source"]["file"].as_str() {
                r["constraint_source"] = json!(f);
            }
        }
        runtimes.insert(lang.into(), r);
    }
    let mut deps = json!({
        "schema_version": 1,
        "catalogue_version": cat.version,
        "runtimes": runtimes,
    });
    if language == "php"
        && let Some(e) = v(result, "php_extensions").as_array()
    {
        deps["php_extensions"] = json!(e);
    }
    let svc = services(result, cat, &mut plan);
    if !svc.is_empty() {
        deps["services"] = json!(svc);
    }
    if let Some(i) = config(dir, ".veltrix/dependencies.json", &deps, &mut plan) {
        plan.items.push(i);
    }

    // The pipeline.
    let database = svc
        .iter()
        .find(|s| s["role"] == "primary_database")
        .map(|s| {
            if s["engine"] == "sqlite" {
                pipeline_t::TestDatabase::Sqlite
            } else {
                pipeline_t::TestDatabase::Service {
                    engine: s["engine"].as_str().unwrap_or_default().into(),
                    version: s["version"].as_str().unwrap_or_default().into(),
                }
            }
        });
    let pipeline = if language == "php" {
        php.as_deref().map(|p| {
            pipeline_t::laravel_pipeline(&pipeline_t::PipelineInputs {
                php: line_of(p, false),
                frontend: text(result, "build.frontend.script").map(|script| {
                    pipeline_t::Frontend {
                        manager: manager(result),
                        node_major: node
                            .as_deref()
                            .map_or(24, |n| line_of(n, true).parse().unwrap_or(24)),
                        script,
                    }
                }),
                tools: pipeline_t::Tools {
                    phpstan: v(result, "tools.phpstan") == true
                        || v(result, "tools.larastan") == true,
                    psalm: v(result, "tools.psalm") == true,
                    pint: v(result, "tools.pint") == true,
                },
                database: database.clone(),
                main_branch: None,
            })
        })
    } else {
        node.as_deref().map(|n| {
            pipeline_t::node_pipeline(&pipeline_t::NodePipelineInputs {
                node_major: line_of(n, true).parse().unwrap_or(24),
                manager: manager(result),
                app_type: app_type.clone(),
                build_script: text(result, "build.script"),
                static_output: text(result, "build.static_output"),
                test: text(result, "tests.script")
                    .map(pipeline_t::NodeTest::Script)
                    .or_else(|| text(result, "tests.framework").map(pipeline_t::NodeTest::Runner)),
                lint_script: text(result, "quality.lint"),
                typecheck: text(result, "quality.typecheck").map(|t| {
                    if t == "tsc" {
                        pipeline_t::Typecheck::Tsc
                    } else {
                        pipeline_t::Typecheck::Script(t)
                    }
                }),
                database: database.clone(),
                main_branch: None,
            })
        })
    };
    match pipeline {
        Some(Ok(p)) => {
            if let Some(i) = config(dir, ".veltrix/pipeline.json", &p, &mut plan) {
                plan.items.push(i);
            }
        }
        Some(Err(e)) => plan.findings.push(format!(".veltrix/pipeline.json: {e:?}")),
        None => {}
    }

    // The Dockerfile and its .dockerignore.
    if image && generated {
        match dockerfile(
            result,
            cat,
            slug,
            &language,
            &app_type,
            php.as_deref(),
            node.as_deref(),
        ) {
            Ok(g) => generated_files(
                dir,
                &g,
                ignore_existing.is_some(),
                templates_lock,
                &mut plan,
            ),
            Err(e) => plan.findings.push(format!("Dockerfile: {e}")),
        }
    }
    code_changes(dir, result, &mut plan);
    plan
}

fn dockerfile(
    result: &Value,
    cat: &Catalogue,
    slug: &str,
    language: &str,
    app_type: &str,
    php: Option<&str>,
    node: Option<&str>,
) -> Result<Generated, String> {
    let need = |id: String| {
        cat.image(&id)
            .ok_or(format!("the catalogue has no image {id}"))
    };
    let web = v(result, "processes.web");
    let health = web["health_check"]["path"]
        .as_str()
        .unwrap_or("/")
        .to_owned();
    let sqlite = v(result, "services")
        .as_array()
        .is_some_and(|a| a.iter().any(|s| s["engine"] == "sqlite"));
    let node_major = node.map_or_else(|| "24".to_owned(), |n| line_of(n, true));
    if language == "php" {
        let php = php.ok_or("choose the PHP version first")?;
        let frontend = match text(result, "build.frontend.script") {
            Some(script) => Some(laravel_t::Frontend {
                manager: manager(result),
                node: need(format!("catalogue:node-{node_major}"))?,
                script,
            }),
            None => None,
        };
        let inputs = laravel_t::Inputs {
            php_extensions: v(result, "php_extensions")
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| e.as_str().map(str::to_owned))
                .collect(),
            frontend,
            health_path: health,
            sqlite,
            storage_link: v(result, "build.storage_link") == true,
            ..laravel_t::Inputs::new(
                slug,
                need(format!("catalogue:frankenphp-1-php{}", line_of(php, false)))?,
                need("catalogue:composer-2".into())?,
                need("catalogue:php-extension-installer-2".into())?,
            )
        };
        return laravel_t::generate(&inputs).map_err(|e| format!("{e:?}"));
    }
    let kind = match (text(result, "framework").as_deref(), app_type) {
        (Some("nextjs"), _) => node_t::Kind::Nextjs,
        (Some("nuxt"), _) => node_t::Kind::Nuxt,
        _ => node_t::Kind::Server,
    };
    let inputs = node_t::Inputs {
        manager: manager(result),
        build_script: text(result, "build.script"),
        command: web["command"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c.as_str().map(str::to_owned))
            .collect(),
        health_path: health,
        prune: v(result, "processes.release_tasks").is_null(),
        sqlite,
        ..node_t::Inputs::new(
            slug,
            kind,
            need(format!("catalogue:node-{node_major}"))?,
            web["port"]
                .as_u64()
                .and_then(|p| u16::try_from(p).ok())
                .unwrap_or(3000),
        )
    };
    node_t::generate(&inputs).map_err(|e| format!("{e:?}"))
}

/// The template's files, unless they're the user's or edited by hand, and the lock entry.
fn generated_files(
    dir: &Path,
    g: &Generated,
    keep_ignore: bool,
    lock: Option<&Value>,
    plan: &mut Plan,
) {
    let recorded = |path: &str| -> Option<String> {
        lock?["templates"]
            .as_array()?
            .iter()
            .flat_map(|t| t["files"].as_array().into_iter().flatten())
            .find(|f| f["path"] == path)?["sha256"]
            .as_str()
            .map(str::to_owned)
    };
    for f in &g.files {
        if f.path == ".dockerignore" && keep_ignore {
            continue;
        }
        let existing = read(dir, &f.path);
        let mut it = item(dir, &f.path, "generated", f.contents.clone().into_bytes());
        if let Ok(Some(old)) = existing {
            let ours = old.starts_with(GENERATED.as_bytes());
            if !ours {
                it.status = Status::Theirs;
                it.diff = None;
                it.reason = Some(format!(
                    "{} is your own file: VELTRIX doesn't replace it. Rename or remove it to use the generated one, or choose it as the Dockerfile.",
                    f.path
                ));
            } else if recorded(&f.path).is_some_and(|h| h != sha256(&old)) {
                it.status = Status::Edited;
                it.diff = None;
                it.reason = Some(format!(
                    "{} was edited by hand since VELTRIX wrote it, so it's left as it is.",
                    f.path
                ));
            }
        }
        plan.items.push(it);
    }
    // templates.lock, with this template's entry replaced.
    let mut templates: Vec<Value> = lock
        .and_then(|l| l["templates"].as_array())
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|t| t["id"] != g.template)
        .collect();
    let mut entry = g.lock_entry();
    if keep_ignore && let Some(files) = entry["files"].as_array_mut() {
        files.retain(|f| f["path"] != ".dockerignore");
    }
    templates.push(entry);
    let value = json!({ "schema_version": 1, "templates": templates });
    if let Some(i) = config(dir, ".veltrix/templates.lock", &value, plan) {
        plan.items.push(i);
    }
}

/// Discovery's proposed changes to the app's own files.
fn code_changes(dir: &Path, result: &Value, plan: &mut Plan) {
    for c in result["code_changes"].as_array().into_iter().flatten() {
        let (Some(id), Some(path), Some(base), Some(content)) = (
            c["id"].as_str(),
            c["file"].as_str(),
            c["base_sha256"].as_str(),
            c["content"].as_str(),
        ) else {
            continue;
        };
        let now = read(dir, path).ok().flatten();
        let fresh = now.as_ref().is_some_and(|b| sha256(b) == base);
        plan.items.push(Item {
            path: path.to_owned(),
            kind: "code",
            status: if fresh {
                Status::Changed
            } else {
                Status::Stale
            },
            content: Some(content.as_bytes().to_vec()),
            diff: if fresh {
                c["diff"].as_str().map(str::to_owned)
            } else {
                None
            },
            reason: (!fresh).then(|| {
                format!("{path} changed since discovery proposed this: analyse again to update it.")
            }),
            change: Some(id.to_owned()),
        });
    }
}

/// Writes `rel` in `dir`: never through a link, never outside, via a temporary file renamed
/// into place.
pub fn write_in(dir: &Path, rel: &str, bytes: &[u8]) -> std::io::Result<()> {
    let bad = || {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("refusing to write {rel}"),
        )
    };
    let path = Path::new(rel);
    if rel.is_empty()
        || path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(bad());
    }
    let mut p = dir.to_path_buf();
    let parts: Vec<&str> = rel.split('/').collect();
    for (i, part) in parts.iter().enumerate() {
        p.push(part);
        match p.symlink_metadata() {
            Ok(m) if m.file_type().is_symlink() => return Err(bad()),
            Ok(m) if i + 1 < parts.len() && !m.is_dir() => return Err(bad()),
            Err(_) if i + 1 < parts.len() => std::fs::create_dir(&p)?,
            _ => {}
        }
    }
    let tmp = p.with_extension(format!("veltrix-tmp-{}", std::process::id()));
    {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, &p).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// What [`apply`] did: the paths written, and those left alone with why.
pub type Applied = (Vec<String>, Vec<(String, String)>);

/// Writes the plan's files, except the code changes in `skip`. Returns what was written and
/// what wasn't (with why).
pub fn apply(dir: &Path, plan: &Plan, skip: &[String]) -> std::io::Result<Applied> {
    let mut written = Vec::new();
    let mut skipped = Vec::new();
    for i in &plan.items {
        if i.change.as_ref().is_some_and(|c| skip.contains(c)) {
            skipped.push((i.path.clone(), "not chosen".to_owned()));
            continue;
        }
        match (i.status.writes(), &i.content) {
            (true, Some(bytes)) => {
                write_in(dir, &i.path, bytes)?;
                written.push(i.path.clone());
            }
            _ if i.status != Status::Unchanged => skipped.push((
                i.path.clone(),
                i.reason
                    .clone()
                    .unwrap_or_else(|| i.status.as_str().to_owned()),
            )),
            _ => {}
        }
    }
    Ok((written, skipped))
}

#[cfg(test)]
mod tests;
