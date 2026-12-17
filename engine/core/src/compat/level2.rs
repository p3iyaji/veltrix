//! Compatibility Level 2: test in target (Catalogue Spec §13; E19-03, owner decisions
//! 2026-12-17).
//!
//! [`run`] tests a commit's worktree against target versions (`{"php": "8.5"}`, a service's
//! name and version, or nothing: the versions selected now), in containers built for them:
//!
//! 1. **Prepare.** The targets replace the selections in `dependencies.json`; Level 1 runs
//!    against the result, and its checks open the report. When Level 1 has failures the
//!    Level 2 checks are *not run* ("Skipped because Level 1 failed"), unless the run is forced
//!    (§15).
//! 2. **Install, static checks, tests** come from the project's own `pipeline.json` (owner
//!    decision): its `dependency_install`, `static_analysis` and `test` stages, in file order,
//!    each with its catalogue images and service containers moved to the target versions
//!    (`catalogue:php-8.4-cli` → `catalogue:php-8.5-cli`, `catalogue:mysql-8.0` →
//!    `catalogue:mysql-8.4`). Without a pipeline, the Discovery §14.3 defaults: the frozen
//!    install for the package manager, and the test script. A compatibility stage's `commands`
//!    replace the test commands. PHP and Node.js stages run in the derived job images for the
//!    target (E18-02; Node.js's with Python, make and g++ for native modules). Sandbox profiles as §11.2: installs on the egress network, static analysis on
//!    none, tests on the internal network with their services (E18-01, E18-05). Installs never
//!    get platform-override flags: an install failure is exactly what Level 2 is for.
//!    - With no static-analysis stage: `php -l` over the app's PHP files (not `vendor`), or
//!      `tsc --noEmit` when the app has a `tsconfig.json` and TypeScript is installed.
//!    - A stage with `allow_failure` that fails is a warning.
//! 3. **Migrations and boot.** The production image is built from the committed Dockerfile,
//!    with the catalogue's pinned images for the current versions swapped for the target's, in
//!    the worktree only (owner decision). It then gets the smoke test (E18-06) with the target
//!    service versions: migrations against a fresh database, for Laravel also
//!    `migrate:rollback --step=1` and `migrate` again (a warning only), then the web process and
//!    its health check. No Dockerfile pin to swap: both are *not run*, with the reason.
//! 4. **Report** (§15): Level 1's checks, then `L2-install`, `L2-static`, `L2-tests`,
//!    `L2-migrate`, `L2-rollback` and `L2-boot`. A step after a failed install is not run.
//!
//! No secret of the user's is released: an app that needs one to install, test or boot fails,
//! and the evidence says that's a likely cause. [`LIMITS`] go with every report (§13.3).
//!
//! **Cache** ([`lookup`], [`store`]): a report is stored in `compatibility_reports` and
//! `compatibility_checks`, and a stored one for the same project, commit, targets (the
//! report's, canonical JSON) and catalogue version is reused rather than running again.
//! Reports whose Level 2 was skipped because Level 1 failed aren't stored: they cost nothing
//! to make again, and a forced run must not get them back.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;

use bollard::Docker;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{Catalogue, Check, Inputs, Previous, Report, Status, Targets, level1};
use crate::cancel::CancelToken;
use crate::db::{Database, DbError};
use crate::ipc::jsonrpc::RpcError;
use crate::joblogs::Stream;
use crate::runtime::build::{self, Output, Tool};
use crate::runtime::container::{self, Exit, Host, Labels, create_run_networks, remove_labelled};
use crate::runtime::profile::{self, Job, JobType, NetworkKind};
use crate::runtime::services::{self, ImageRef, Requested};
use crate::runtime::{cache, derived, smoke, workspace};
use crate::templates::Image;

/// What Level 2 doesn't prove, shown with every report (§13.3).
pub const LIMITS: &[&str] = &[
    "Passing tests prove only what the tests cover.",
    "Migrations ran against an empty database: data-dependent migrations may behave differently on production data.",
    "Performance isn't measured.",
];

/// Log lines kept as a step's evidence.
const TAIL: usize = 40;

/// The runtime side of a run.
pub struct Env<'a> {
    pub docker: &'a Docker,
    pub host: &'a Host,
    pub tool: &'a Tool,
    pub endpoint: &'a str,
    /// `<data>/worktrees`: every mount and build context is inside it.
    pub worktrees: &'a Path,
    /// Where derived images' build contexts go (E18-02).
    pub derived: &'a Path,
    /// The runtime's platform, `linux/arm64` or `linux/amd64`.
    pub platform: &'a str,
    /// The run network's refusing resolver (E08-09), if the runtime needs one.
    pub dns: Option<&'a str>,
    /// The job's (and run's) labels; everything created carries them and goes at the end.
    pub labels: &'a Labels,
    pub token: &'a CancelToken,
    /// The job's log, and masking.
    pub out: &'a dyn Output,
}

impl std::fmt::Debug for Env<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Env")
            .field("platform", &self.platform)
            .field("labels", &self.labels)
            .finish_non_exhaustive()
    }
}

/// What to test.
#[derive(Debug)]
pub struct Request<'a> {
    /// The worktree at the commit (the repository's top).
    pub worktree: &'a Path,
    pub commit: &'a str,
    /// `.veltrix/project.json`, `dependencies.json` and `pipeline.json` (if any) at the commit.
    pub project: &'a Value,
    pub dependencies: &'a Value,
    pub pipeline: Option<&'a Value>,
    pub catalogue: &'a Catalogue,
    /// Versions to test instead of the selections: `php`, `node`, or a service's name.
    pub targets: &'a BTreeMap<String, String>,
    /// A compatibility stage's `commands`: the test commands instead of the pipeline's.
    pub test_commands: Option<&'a [String]>,
    /// The target environment's non-secret variables, for the boot (as the smoke test).
    pub variables: &'a BTreeMap<String, String>,
    /// Run Level 2 even though Level 1 has failures.
    pub force: bool,
    /// For Level 1 (L1-013, L1-007, L1-008).
    pub previous: &'a [Previous],
    pub production: bool,
    pub today: &'a str,
    /// For the package caches (§11.4); none without a project.
    pub project_id: Option<[u8; 16]>,
}

fn invalid(message: String) -> RpcError {
    RpcError::veltrix("COMPAT_TARGET_UNKNOWN", message, json!({}))
}

/// A version change a target asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Change {
    /// `php`, `node`, or a service engine.
    what: String,
    from: String,
    to: String,
}

/// `dependencies` with `targets` applied, and the changes made.
fn retarget(
    dependencies: &Value,
    targets: &BTreeMap<String, String>,
    catalogue: &Catalogue,
) -> Result<(Value, Vec<Change>), RpcError> {
    let mut deps = dependencies.clone();
    let mut changes = Vec::new();
    for (key, version) in targets {
        let ok = !version.is_empty()
            && version.len() <= 32
            && version
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'));
        if !ok {
            return Err(invalid(format!("{version:?} isn't a version")));
        }
        if matches!(key.as_str(), "php" | "node") {
            let Some(selected) = deps["runtimes"][key]["selected"].as_str() else {
                return Err(invalid(format!("the app doesn't use {key}")));
            };
            let file = catalogue.runtimes.get(key.as_str());
            let line = |v: &str| file.map_or(v.to_owned(), |f| Catalogue::line_of(f, v));
            let (from, to) = (line(selected), line(version));
            if from != to {
                changes.push(Change {
                    what: key.clone(),
                    from,
                    to,
                });
            }
            deps["runtimes"][key]["selected"] = json!(version);
            continue;
        }
        let service = deps["services"]
            .as_array_mut()
            .and_then(|a| a.iter_mut().find(|s| s["name"] == key.as_str()));
        let Some(service) = service else {
            return Err(invalid(format!(
                "{key} is neither php, node nor one of the app's services"
            )));
        };
        let from = service["version"].as_str().unwrap_or("").to_owned();
        if from != *version {
            changes.push(Change {
                what: service["engine"].as_str().unwrap_or("").to_owned(),
                from,
                to: version.clone(),
            });
        }
        service["version"] = json!(version);
    }
    Ok((deps, changes))
}

/// A catalogue image ID moved to the target versions: `catalogue:php-8.4-cli`,
/// `catalogue:frankenphp-1-php8.4`, `catalogue:node-24`, `catalogue:mysql-8.0`. Other images
/// are kept.
fn retarget_id(id: &str, changes: &[Change]) -> String {
    let mut out = id.to_owned();
    for c in changes {
        let moved = match c.what.as_str() {
            "php" => {
                let prefix = format!("catalogue:php-{}-", c.from);
                let suffix = format!("-php{}", c.from);
                if let Some(rest) = out.strip_prefix(&prefix) {
                    Some(format!("catalogue:php-{}-{rest}", c.to))
                } else {
                    out.strip_suffix(&suffix)
                        .map(|head| format!("{head}-php{}", c.to))
                }
            }
            "node" => {
                let base = format!("catalogue:node-{}", c.from);
                match out.strip_prefix(&base) {
                    Some(rest) if rest.is_empty() || rest.starts_with('-') => {
                        Some(format!("catalogue:node-{}{rest}", c.to))
                    }
                    _ => None,
                }
            }
            engine => (out == format!("catalogue:{engine}-{}", c.from))
                .then(|| format!("catalogue:{engine}-{}", c.to)),
        };
        if let Some(m) = moved {
            out = m;
        }
    }
    out
}

/// The production Dockerfile with every catalogue image the changes move swapped for the
/// target's (pinned references, as the templates write them). `None` when it names none of
/// them.
fn swap_dockerfile(text: &str, images: &Value, changes: &[Change]) -> Option<String> {
    let mut out = text.to_owned();
    let mut swapped = false;
    for id in images.as_object().into_iter().flatten().map(|(k, _)| k) {
        let to = retarget_id(id, changes);
        if to == *id {
            continue;
        }
        let (Some(old), Some(new)) = (
            Image::from_catalogue(images, id),
            Image::from_catalogue(images, &to),
        ) else {
            continue;
        };
        if out.contains(&old.reference) {
            out = out.replace(&old.reference, &new.reference);
            swapped = true;
        }
    }
    swapped.then_some(out)
}

/// A command stage Level 2 runs.
#[derive(Debug, Clone)]
struct Stage {
    id: String,
    job: JobType,
    /// A catalogue ID or a pinned reference, already moved to the targets.
    image: String,
    commands: Vec<String>,
    env: BTreeMap<String, String>,
    services: Vec<Requested>,
    network: Option<NetworkKind>,
    allow_failure: bool,
    dependency_dirs: Vec<String>,
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().map(str::to_owned))
        .collect()
}

fn env_map(v: &Value) -> BTreeMap<String, String> {
    v.as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| {
            (
                k.clone(),
                v.as_str().map_or_else(|| v.to_string(), str::to_owned),
            )
        })
        .collect()
}

/// The Node.js package manager: `project.json`'s, else from the lock file.
fn node_manager(project: &Value, root: &Path) -> &'static str {
    match project["package_managers"]["node"].as_str() {
        Some("pnpm") => "pnpm",
        Some("yarn") => "yarn",
        Some("npm") => "npm",
        _ if root.join("pnpm-lock.yaml").exists() => "pnpm",
        _ if root.join("yarn.lock").exists() => "yarn",
        _ => "npm",
    }
}

/// The stages to run: the pipeline's, or the Discovery §14.3 defaults.
fn stages(r: &Request<'_>, root: &Path, deps: &Value, changes: &[Change]) -> Vec<Stage> {
    let php = deps["runtimes"]["php"]["selected"].as_str();
    let node = deps["runtimes"]["node"]["selected"].as_str();
    let node_major = |v: &str| {
        v.trim_start_matches('v')
            .split('.')
            .next()
            .unwrap_or("")
            .to_owned()
    };
    let mut out = Vec::new();
    if let Some(pipeline) = r.pipeline {
        let default_image = pipeline["defaults"]["image"].as_str();
        for s in pipeline["stages"].as_array().into_iter().flatten() {
            let Some(job) = s["type"].as_str().and_then(JobType::of_stage) else {
                continue;
            };
            if !matches!(
                job,
                JobType::DependencyInstall | JobType::StaticAnalysis | JobType::Test
            ) {
                continue;
            }
            let Some(image) = s["image"].as_str().or(default_image) else {
                continue;
            };
            let mut commands = strings(&s["commands"]);
            if job == JobType::Test
                && let Some(t) = r.test_commands
            {
                commands = t.to_vec();
            }
            let mut services = services::requested(&s["services"]);
            for svc in &mut services {
                svc.image = retarget_id(&svc.image, changes);
            }
            out.push(Stage {
                id: s["id"].as_str().unwrap_or("stage").to_owned(),
                job,
                image: retarget_id(image, changes),
                commands,
                env: env_map(&s["env"]),
                services,
                network: s["network"].as_str().and_then(NetworkKind::parse),
                allow_failure: s["allow_failure"] == true,
                dependency_dirs: strings(&s["cache"]),
            });
        }
        return out;
    }
    // Discovery §14.3, without a pipeline.
    if let Some(php) = php {
        let line = r
            .catalogue
            .runtimes
            .get("php")
            .map_or(php.to_owned(), |f| Catalogue::line_of(f, php));
        let image = format!("catalogue:php-{line}-cli");
        out.push(Stage {
            id: "install".into(),
            job: JobType::DependencyInstall,
            image: image.clone(),
            commands: vec!["composer install --no-interaction --prefer-dist --no-progress".into()],
            env: BTreeMap::new(),
            services: Vec::new(),
            network: None,
            allow_failure: false,
            dependency_dirs: vec!["vendor".into()],
        });
        if r.project["app"]["framework"] == "laravel" || r.test_commands.is_some() {
            out.push(Stage {
                id: "tests".into(),
                job: JobType::Test,
                image,
                commands: r.test_commands.map_or_else(
                    || vec!["APP_KEY=\"base64:$(head -c 32 /dev/urandom | base64)\" php artisan test".into()],
                    <[String]>::to_vec,
                ),
                env: BTreeMap::from([("DB_CONNECTION".into(), "sqlite".into()), ("DB_DATABASE".into(), ":memory:".into())]),
                services: Vec::new(),
                network: None,
                allow_failure: false,
                dependency_dirs: vec!["vendor".into()],
            });
        }
    }
    if let Some(node) = node
        && root.join("package.json").exists()
    {
        let image = format!("catalogue:node-{}", node_major(node));
        let pm = node_manager(r.project, root);
        let install = match pm {
            "pnpm" => "corepack pnpm install --frozen-lockfile",
            "yarn" if root.join(".yarnrc.yml").exists() => "corepack yarn install --immutable",
            "yarn" => "corepack yarn install --frozen-lockfile",
            _ => "npm ci",
        };
        out.push(Stage {
            id: "install-node".into(),
            job: JobType::DependencyInstall,
            image: image.clone(),
            commands: vec![install.into()],
            env: BTreeMap::new(),
            services: Vec::new(),
            network: None,
            allow_failure: false,
            dependency_dirs: vec!["node_modules".into()],
        });
        let has_test = std::fs::read(root.join("package.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .is_some_and(|p| p["scripts"]["test"].is_string());
        if php.is_none() && (has_test || r.test_commands.is_some()) {
            let run = if pm == "npm" {
                "npm".to_owned()
            } else {
                format!("corepack {pm}")
            };
            out.push(Stage {
                id: "tests".into(),
                job: JobType::Test,
                image,
                commands: r
                    .test_commands
                    .map_or_else(|| vec![format!("{run} test")], <[String]>::to_vec),
                env: BTreeMap::new(),
                services: Vec::new(),
                network: None,
                allow_failure: false,
                dependency_dirs: vec!["node_modules".into()],
            });
        }
    }
    out
}

/// `php -l` over the app's PHP files, printing only the files with errors.
const PHP_LINT: &str = "find . \\( -path ./vendor -o -path ./node_modules -o -path ./storage -o -path ./bootstrap/cache -o -name .git \\) -prune -o -type f -name '*.php' -print | { rc=0; while IFS= read -r f; do out=$(php -l \"$f\" 2>&1) || { echo \"$out\"; rc=1; }; done; exit $rc; }";

/// The exit code of the `tsc` check when TypeScript isn't installed.
const TSC_MISSING: i64 = 3;

/// With no static-analysis stage: `php -l` in the PHP install's image, else `tsc --noEmit` in
/// the Node.js install's image when the app has a `tsconfig.json`.
fn fallback_static(installs: &[&Stage], root: &Path) -> Option<(Stage, &'static str)> {
    let like = |s: &Stage, id: &str| Stage {
        id: id.to_owned(),
        job: JobType::StaticAnalysis,
        allow_failure: false,
        services: Vec::new(),
        ..s.clone()
    };
    if let Some(s) = installs
        .iter()
        .find(|s| s.image.starts_with("catalogue:php-"))
    {
        return Some((like(s, "php-lint"), PHP_LINT));
    }
    installs
        .iter()
        .find(|s| s.image.starts_with("catalogue:node-"))
        .filter(|_| root.join("tsconfig.json").exists())
        .map(|s| (like(s, "tsc"), TSC))
}

/// `tsc --noEmit`, exiting [`TSC_MISSING`] when TypeScript isn't installed.
const TSC: &str = "test -x node_modules/.bin/tsc || { echo 'TypeScript is not installed'; exit 3; }\nnode_modules/.bin/tsc --noEmit";

/// Package managers a stage's commands use, for the caches.
fn managers(commands: &[String]) -> Vec<cache::Manager> {
    let text = commands.join("\n");
    cache::Manager::ALL
        .into_iter()
        .filter(|m| text.contains(m.as_str()))
        .collect()
}

/// A step's outcome.
struct Ran {
    /// The exit code, or `None` when it couldn't start (the reason in `tail`).
    code: Option<i64>,
    tail: Vec<String>,
}

/// A bounded tail of output lines, shared with the output callback.
struct Lines(Mutex<Vec<String>>);

impl Lines {
    fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }
    fn push(&self, line: &str) {
        if let Ok(mut v) = self.0.lock() {
            v.push(line.to_owned());
            if v.len() > TAIL {
                v.remove(0);
            }
        }
    }
    fn take(&self) -> Vec<String> {
        self.0
            .lock()
            .map(|mut v| std::mem::take(&mut *v))
            .unwrap_or_default()
    }
}

/// The image a stage runs in: the derived job image for the catalogue's PHP CLI images, else
/// the catalogue image (pulled and verified) or a pinned reference.
async fn stage_image(
    env: &Env<'_>,
    r: &Request<'_>,
    deps: &Value,
    image: &str,
) -> Result<String, RpcError> {
    let images = &r.catalogue.images;
    if let Some(rest) = image.strip_prefix("catalogue:php-")
        && let Some(version) = rest.strip_suffix("-cli")
    {
        let need = |id: &str| {
            Image::from_catalogue(images, id)
                .ok_or_else(|| invalid(format!("the catalogue has no {id}")))
        };
        let recipe = derived::PhpRecipe {
            php_version: version.to_owned(),
            base: need(image)?,
            installer: need("catalogue:php-extension-installer-2")?,
            composer: need("catalogue:composer-2")?,
            extensions: strings(&deps["php_extensions"]),
        };
        let ensured = derived::ensure(
            env.docker,
            env.tool,
            env.endpoint,
            env.derived,
            &recipe,
            env.platform,
            env.labels,
            env.token,
            env.out,
        )
        .await?;
        return Ok(ensured.tag);
    }
    // Node.js stages: the derived image with the native-module toolchain.
    if let Some(major) = image.strip_prefix("catalogue:node-")
        && !major.is_empty()
        && major.bytes().all(|b| b.is_ascii_digit())
    {
        let base = Image::from_catalogue(images, image)
            .ok_or_else(|| invalid(format!("the catalogue has no {image}")))?;
        let recipe = derived::NodeRecipe {
            node_version: major.to_owned(),
            base,
        };
        let ensured = derived::ensure(
            env.docker,
            env.tool,
            env.endpoint,
            env.derived,
            &recipe,
            env.platform,
            env.labels,
            env.token,
            env.out,
        )
        .await?;
        return Ok(ensured.tag);
    }
    let log = |l: &str| env.out.line(Stream::System, l);
    match services::resolve_image(image, Some(images))? {
        ImageRef::Catalogue { pinned, .. } => {
            Ok(
                crate::runtime::image::ensure(env.docker, &pinned, env.platform, env.token, &log)
                    .await?
                    .image_id,
            )
        }
        ImageRef::Pinned(reference) => {
            services::pull_pinned(env.docker, &reference, env.platform, env.token, &log).await?;
            Ok(reference)
        }
    }
}

/// Runs one stage's commands in its container, with its services.
#[allow(clippy::too_many_arguments)]
async fn run_stage(
    env: &Env<'_>,
    r: &Request<'_>,
    deps: &Value,
    stage: &Stage,
    commands: &[String],
    job: JobType,
    workdir: &str,
    prepared: &workspace::Prepared,
    networks: &container::RunNetworks,
) -> Result<Ran, RpcError> {
    let lines = Lines::new();
    env.out.line(
        Stream::System,
        &format!("{}: {} in {}", stage.id, job.as_str(), stage.image),
    );
    let image = match stage_image(env, r, deps, &stage.image).await {
        Ok(i) => i,
        Err(e)
            if e.data["code"] == "RUNTIME_PROFILE_REFUSED"
                || e.data["code"] == "COMPAT_TARGET_UNKNOWN" =>
        {
            return Ok(Ran {
                code: None,
                tail: vec![e.message],
            });
        }
        Err(e) => return Err(e),
    };
    let user = profile::image_user(env.docker, &image).await?;
    let p = profile::profile(job, stage.network, user.as_deref(), env.host);
    if let Some(n) = p.notice() {
        env.out.line(Stream::System, &n);
    }
    let mut vars: Vec<String> = stage.env.iter().map(|(k, v)| format!("{k}={v}")).collect();
    let mut caches = Vec::new();
    if let Some(project) = r.project_id {
        let m = managers(commands);
        if !m.is_empty() {
            cache::ensure(
                env.docker,
                env.host,
                &env.labels.install,
                &project,
                &m,
                env.platform,
                env.token,
            )
            .await?;
            let (mounts, cache_env) = cache::mounts(&project, &m);
            caches = mounts;
            vars.extend(cache_env);
        }
    }
    let spec = p.spec(
        Job {
            image,
            cmd: vec![
                "sh".into(),
                "-c".into(),
                format!("set -e\n{}", commands.join("\n")),
            ],
            env: vars,
            workdir: Some(workdir.to_owned()),
            workspace: prepared.mounts.clone(),
            caches,
            memory: None,
            nano_cpus: None,
            labels: env.labels.clone(),
        },
        networks,
        env.dns,
    );

    // The stage's services, at the target versions, with throw-away credentials.
    let plan = services::plan(
        &stage.services,
        Some(&r.catalogue.images),
        &stage.env,
        &|name, value| env.out.protect(name, value),
    )?;
    let log = |l: &str| env.out.line(Stream::System, l);
    let started = if plan.services.is_empty() {
        None
    } else {
        match services::start(
            env.docker,
            env.host,
            env.worktrees,
            &plan,
            networks,
            env.dns,
            env.labels,
            env.platform,
            env.token,
            &log,
        )
        .await
        {
            Ok(s) => Some(s),
            Err(e) if e.data["code"] == "RUNTIME_SERVICE_UNHEALTHY" => {
                return Ok(Ran {
                    code: None,
                    tail: vec![e.message],
                });
            }
            Err(e) => return Err(e),
        }
    };
    let name = format!(
        "veltrix-{}-l2-{}",
        crate::ipc::secret::uuid_string(&env.labels.run.unwrap_or(env.labels.job)),
        stage.id
    );
    let result = container::run_with_secrets(
        env.docker,
        &spec,
        env.host,
        env.worktrees,
        &name,
        &plan.stage,
        env.token,
        &|err, line| {
            lines.push(line);
            env.out
                .line(if err { Stream::Stderr } else { Stream::Stdout }, line);
        },
    )
    .await;
    if let Some(s) = &started {
        services::stop(env.docker, s).await;
    }
    match result? {
        Exit::Code(c) => Ok(Ran {
            code: Some(c),
            tail: lines.take(),
        }),
        Exit::Cancelled(c) => Err(RpcError::veltrix(
            "JOB_CANCELLED",
            format!("Level 2 was cancelled ({:?})", c.reason),
            json!({}),
        )),
    }
}

fn check(id: &str, status: Status, message: String, evidence: Value, explanation: &str) -> Check {
    Check {
        id: id.to_owned(),
        status,
        message,
        evidence,
        explanation_id: format!("compat.{explanation}"),
        fix: None,
    }
}

const STEPS: &[(&str, &str)] = &[
    ("L2-install", "l2_install"),
    ("L2-static", "l2_static"),
    ("L2-tests", "l2_tests"),
    ("L2-migrate", "l2_migrate"),
    ("L2-rollback", "l2_rollback"),
    ("L2-boot", "l2_boot"),
];

fn not_run(id: &str, why: &str) -> Check {
    let explanation = STEPS
        .iter()
        .find(|(s, _)| *s == id)
        .map_or("l2", |(_, e)| e);
    check(id, Status::NotRun, why.to_owned(), Value::Null, explanation)
}

/// Runs Level 2 (see the module documentation). Containers, networks and volumes it creates
/// carry `env.labels` and are removed before it returns.
pub async fn run(env: &Env<'_>, r: &Request<'_>) -> Result<Report, RpcError> {
    let root_rel = r.project["root"]
        .as_str()
        .unwrap_or(".")
        .trim_start_matches("./");
    let root_rel = if root_rel == "." {
        ""
    } else {
        root_rel.trim_end_matches('/')
    };
    let root = if root_rel.is_empty() {
        r.worktree.to_path_buf()
    } else {
        r.worktree.join(root_rel)
    };
    let (deps, changes) = retarget(r.dependencies, r.targets, r.catalogue)?;

    // 1. Level 1 at the targets.
    // L1-011 is about the platform Level 2 runs on.
    let arch: Vec<&str> = env.platform.split('/').nth(1).into_iter().collect();
    let targets = Targets::from_server_arches(&arch);
    let mut report = level1(&Inputs {
        top: r.worktree,
        root: &root,
        dependencies: &deps,
        catalogue: r.catalogue,
        targets: &targets,
        previous: r.previous,
        production: r.production,
        today: r.today,
        framework: r.project["app"]["framework"].as_str(),
        app_type: r.project["app"]["type"].as_str(),
    });
    report.level = 2;
    if report.summary.failed > 0 && !r.force {
        for (id, _) in STEPS {
            report
                .checks
                .push(not_run(id, "Skipped because Level 1 failed"));
        }
        report.summary = super::summarise(&report.checks);
        return Ok(report);
    }

    let result = steps(env, r, &root, root_rel, &deps, &changes, &mut report).await;
    // Whatever happened, nothing of the run stays.
    remove_labelled(
        env.docker,
        &env.labels.install,
        env.labels.run.unwrap_or(env.labels.job),
    )
    .await;
    result?;
    report.summary = super::summarise(&report.checks);
    Ok(report)
}

#[allow(clippy::too_many_lines)]
async fn steps(
    env: &Env<'_>,
    r: &Request<'_>,
    root: &Path,
    root_rel: &str,
    deps: &Value,
    changes: &[Change],
    report: &mut Report,
) -> Result<(), RpcError> {
    let workdir = if root_rel.is_empty() {
        workspace::WORKSPACE.to_owned()
    } else {
        format!("{}/{root_rel}", workspace::WORKSPACE)
    };
    let stages = stages(r, root, deps, changes);
    let installs: Vec<&Stage> = stages
        .iter()
        .filter(|s| s.job == JobType::DependencyInstall)
        .collect();
    let statics: Vec<&Stage> = stages
        .iter()
        .filter(|s| s.job == JobType::StaticAnalysis)
        .collect();
    let tests: Vec<&Stage> = stages.iter().filter(|s| s.job == JobType::Test).collect();

    // 2. Install, static checks and tests.
    let dirs: BTreeSet<String> = stages
        .iter()
        .flat_map(|s| s.dependency_dirs.iter().cloned())
        .map(|d| {
            if root_rel.is_empty() {
                d
            } else {
                format!("{root_rel}/{d}")
            }
        })
        .collect();
    let dir_refs: Vec<&str> = dirs.iter().map(String::as_str).collect();
    let networks = create_run_networks(env.docker, env.labels).await?;
    let log = |l: &str| env.out.line(Stream::System, l);
    let prepared = workspace::prepare(
        env.docker,
        env.host,
        &workspace::Request {
            run: env.labels.run.unwrap_or(env.labels.job),
            worktree: r.worktree,
            dependency_dirs: &dir_refs,
            layout: workspace::Layout::Bind,
            image: "",
            owner: None,
            labels: env.labels,
        },
        env.token,
        &log,
    )
    .await?;

    let evidence = |s: &Stage, commands: &[String], ran: &Ran| {
        json!({
            "stage": s.id,
            "image": s.image,
            "commands": commands,
            "exit_code": ran.code,
            "log": ran.tail,
        })
    };
    let mut installed = true;
    if installs.is_empty() {
        report.checks.push(not_run(
            "L2-install",
            "The pipeline has no dependency install stage.",
        ));
    } else {
        let mut failed = None;
        let mut ev = Vec::new();
        for s in &installs {
            let ran = run_stage(
                env,
                r,
                deps,
                s,
                &s.commands,
                s.job,
                &workdir,
                &prepared,
                &networks,
            )
            .await?;
            ev.push(evidence(s, &s.commands, &ran));
            if ran.code != Some(0) {
                failed = Some(s.id.clone());
                break;
            }
        }
        match failed {
            None => report.checks.push(check(
                "L2-install",
                Status::Passed,
                format!(
                    "The dependencies installed from the lock files at the target versions ({}).",
                    names(&installs)
                ),
                json!({ "stages": ev }),
                "l2_install",
            )),
            Some(id) => {
                installed = false;
                report.checks.push(check(
                    "L2-install",
                    Status::Failed,
                    format!("The {id} stage's install failed at the target versions. If it needs a secret (a private registry's token), Level 2 doesn't release it."),
                    json!({ "stages": ev }),
                    "l2_install",
                ));
            }
        }
    }

    if !installed {
        for id in [
            "L2-static",
            "L2-tests",
            "L2-migrate",
            "L2-rollback",
            "L2-boot",
        ] {
            report
                .checks
                .push(not_run(id, "Skipped because the install failed"));
        }
        workspace::release(env.docker, &prepared).await;
        return Ok(());
    }

    // Static checks: the pipeline's, else php -l or tsc.
    let fallback = if statics.is_empty() {
        fallback_static(&installs, root)
    } else {
        None
    };
    let static_stages: Vec<(&Stage, Vec<String>)> = match &fallback {
        Some((s, c)) => vec![(s, vec![(*c).to_owned()])],
        None => statics.iter().map(|s| (*s, s.commands.clone())).collect(),
    };
    if static_stages.is_empty() {
        report.checks.push(not_run(
            "L2-static",
            "There's no static analysis stage, PHP or TypeScript to check.",
        ));
    } else {
        let mut ev = Vec::new();
        let mut worst = Status::Passed;
        let mut failed_ids = Vec::new();
        let mut tsc_missing = false;
        for (s, commands) in &static_stages {
            let ran = run_stage(
                env,
                r,
                deps,
                s,
                commands,
                JobType::StaticAnalysis,
                &workdir,
                &prepared,
                &networks,
            )
            .await?;
            ev.push(evidence(s, commands, &ran));
            if s.id == "tsc" && ran.code == Some(TSC_MISSING) {
                tsc_missing = true;
                continue;
            }
            if ran.code != Some(0) {
                failed_ids.push(s.id.clone());
                let st = if s.allow_failure {
                    Status::Warning
                } else {
                    Status::Failed
                };
                worst = worst.max(st);
            }
        }
        if tsc_missing {
            report.checks.push(Check {
                evidence: json!({ "stages": ev }),
                ..not_run(
                    "L2-static",
                    "The app has a tsconfig.json, but TypeScript isn't installed.",
                )
            });
        } else {
            let message = if failed_ids.is_empty() {
                "The static checks passed at the target versions.".to_owned()
            } else {
                format!(
                    "Static checks failed at the target versions: {}.",
                    failed_ids.join(", ")
                )
            };
            report.checks.push(check(
                "L2-static",
                worst,
                message,
                json!({ "stages": ev }),
                "l2_static",
            ));
        }
    }

    // Tests, with services at the target versions.
    if tests.is_empty() {
        report.checks.push(not_run(
            "L2-tests",
            "The project has no test stage or test script.",
        ));
    } else {
        let mut ev = Vec::new();
        let mut worst = Status::Passed;
        let mut failed_ids = Vec::new();
        for s in &tests {
            let ran = run_stage(
                env,
                r,
                deps,
                s,
                &s.commands,
                s.job,
                &workdir,
                &prepared,
                &networks,
            )
            .await?;
            ev.push(evidence(s, &s.commands, &ran));
            if ran.code != Some(0) {
                failed_ids.push(s.id.clone());
                worst = worst.max(if s.allow_failure {
                    Status::Warning
                } else {
                    Status::Failed
                });
            }
        }
        let message = if failed_ids.is_empty() {
            format!(
                "The tests passed at the target versions ({}).",
                names(&tests)
            )
        } else {
            format!(
                "Tests failed at the target versions: {}.",
                failed_ids.join(", ")
            )
        };
        report.checks.push(check(
            "L2-tests",
            worst,
            message,
            json!({ "stages": ev }),
            "l2_tests",
        ));
    }

    // The stages' resources go before the boot, which makes its own.
    workspace::release(env.docker, &prepared).await;
    remove_labelled(
        env.docker,
        &env.labels.install,
        env.labels.run.unwrap_or(env.labels.job),
    )
    .await;

    // 3. Migrations and boot, in the production image built for the targets.
    boot(env, r, root, deps, changes, report).await
}

fn names(stages: &[&Stage]) -> String {
    stages
        .iter()
        .map(|s| s.id.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

async fn boot(
    env: &Env<'_>,
    r: &Request<'_>,
    root: &Path,
    deps: &Value,
    changes: &[Change],
    report: &mut Report,
) -> Result<(), RpcError> {
    let skip = |report: &mut Report, why: &str| {
        for id in ["L2-migrate", "L2-rollback", "L2-boot"] {
            report.checks.push(not_run(id, why));
        }
    };
    if r.project["app"]["type"] == "static" {
        skip(report, "A static site has no app process to boot.");
        return Ok(());
    }
    let dockerfile = match r.project["build"]["dockerfile"].as_str() {
        None | Some("generated") => "Dockerfile".to_owned(),
        Some(p) => p.to_owned(),
    };
    let path = root.join(&dockerfile);
    let Ok(text) = std::fs::read_to_string(&path) else {
        skip(
            report,
            &format!("There's no {dockerfile} to build the production image from."),
        );
        return Ok(());
    };
    let runtime_changes: Vec<Change> = changes
        .iter()
        .filter(|c| matches!(c.what.as_str(), "php" | "node"))
        .cloned()
        .collect();
    if !runtime_changes.is_empty() {
        match swap_dockerfile(&text, &r.catalogue.images, &runtime_changes) {
            Some(swapped) => {
                std::fs::write(&path, swapped).map_err(|e| {
                    RpcError::veltrix(
                        "RUNTIME_BUILD_FAILED",
                        format!("the Dockerfile couldn't be written: {}", e.kind()),
                        json!({}),
                    )
                })?;
                env.out.line(
                    Stream::System,
                    &format!("{dockerfile}: the catalogue images moved to the target versions"),
                );
            }
            None => {
                skip(
                    report,
                    &format!(
                        "{dockerfile} names none of the catalogue's images for the current versions, so it can't be built for the targets."
                    ),
                );
                return Ok(());
            }
        }
    }

    let built = build::build(
        env.tool,
        env.endpoint,
        env.worktrees,
        &build::Request {
            context: root,
            dockerfile: Some(&dockerfile),
            platform: env.platform,
            tag: None,
            secrets: &[],
            no_cache: false,
            labels: env.labels,
        },
        env.token,
        env.out,
    )
    .await;
    let image = match built {
        Ok(b) => b.image_id,
        Err(e) if e.data["code"] == "RUNTIME_BUILD_FAILED" => {
            report.checks.push(not_run(
                "L2-migrate",
                "Skipped because the production image didn't build",
            ));
            report.checks.push(not_run(
                "L2-rollback",
                "Skipped because the production image didn't build",
            ));
            report.checks.push(check(
                "L2-boot",
                Status::Failed,
                "The production image didn't build at the target versions. If the build needs a secret, Level 2 doesn't release it.".into(),
                json!({ "error": e.message }),
                "l2_boot",
            ));
            return Ok(());
        }
        Err(e) => return Err(e),
    };

    let laravel = r.project["app"]["framework"] == "laravel";
    let plan = smoke::plan(r.project, deps, r.variables, Some(&r.catalogue.images))?;
    let result = match plan {
        Err(why) => {
            skip(report, &why);
            Ok(())
        }
        Ok(mut plan) => {
            if laravel && plan.migrate.is_some() {
                plan.rollback = Some(
                    ["php", "artisan", "migrate:rollback", "--step=1", "--force"]
                        .map(str::to_owned)
                        .to_vec(),
                );
            }
            let log = |l: &str| env.out.line(Stream::System, l);
            let smoke = smoke::run(
                env.docker,
                env.host,
                env.worktrees,
                &image,
                &plan,
                env.labels,
                env.platform,
                env.dns,
                env.token,
                &log,
            )
            .await;
            smoke.map(|s| smoke_checks(&s, report))
        }
    };
    let _ = env
        .docker
        .remove_image(
            &image,
            None::<bollard::query_parameters::RemoveImageOptions>,
            None,
        )
        .await;
    result
}

/// The smoke test's steps as `L2-migrate`, `L2-rollback` and `L2-boot`.
fn smoke_checks(s: &smoke::Report, report: &mut Report) {
    let step = |name: &str| s.steps.iter().find(|st| st.name == name);
    let ev = |st: &smoke::Step| json!({ "step": st.name, "detail": st.detail, "log": st.log });
    if s.outcome == smoke::Outcome::NotRun {
        let why = s.cause.clone().unwrap_or_default();
        for id in ["L2-migrate", "L2-rollback", "L2-boot"] {
            report.checks.push(not_run(id, &why));
        }
        return;
    }
    match step("migrate") {
        Some(st) if st.status == "passed" => report.checks.push(check(
            "L2-migrate",
            Status::Passed,
            "Every migration ran against a fresh database at the target versions.".into(),
            ev(st),
            "l2_migrate",
        )),
        Some(st) if st.status == "failed" => report.checks.push(check(
            "L2-migrate",
            Status::Failed,
            format!(
                "The migrations failed at the target versions: {}.",
                st.detail
            ),
            ev(st),
            "l2_migrate",
        )),
        Some(st) => report
            .checks
            .push(not_run("L2-migrate", &format!("Not run: {}.", st.detail))),
        None => report.checks.push(not_run(
            "L2-migrate",
            "Skipped because the services didn't start",
        )),
    }
    match step("rollback") {
        Some(st) if st.status == "passed" => report.checks.push(check(
            "L2-rollback",
            Status::Passed,
            "The last batch of migrations rolled back and ran again.".into(),
            ev(st),
            "l2_rollback",
        )),
        Some(st) => report.checks.push(check(
            "L2-rollback",
            Status::Warning,
            format!("Rolling the last batch back and migrating again failed: {}. A down() method may be broken.", st.detail),
            ev(st),
            "l2_rollback",
        )),
        None => report.checks.push(not_run(
            "L2-rollback",
            "Only Laravel apps with migrations get the rollback check",
        )),
    }
    let boot_ev = json!({
        "outcome": s.outcome.as_str(),
        "cause": s.cause,
        "steps": s.steps.iter().filter(|st| st.name != "migrate" && st.name != "rollback").map(ev).collect::<Vec<_>>(),
    });
    let migrate_failed = step("migrate").is_some_and(|st| st.status == "failed");
    if s.outcome == smoke::Outcome::Passed {
        report.checks.push(check(
            "L2-boot",
            Status::Passed,
            "The production image built for the targets started and passed its health check."
                .into(),
            boot_ev,
            "l2_boot",
        ));
    } else if migrate_failed {
        report
            .checks
            .push(not_run("L2-boot", "Skipped because the migrations failed"));
    } else {
        report.checks.push(check(
            "L2-boot",
            Status::Failed,
            format!(
                "The production image built for the targets didn't boot: {}.",
                s.cause.clone().unwrap_or_else(|| "see the steps".into())
            ),
            boot_ev,
            "l2_boot",
        ));
    }
}

// ---- The cache ----

/// What a stored report is reused for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub project_id: [u8; 16],
    pub commit: String,
    pub catalogue_version: String,
    /// The report's targets, canonical JSON.
    pub targets: String,
}

impl Key {
    pub fn new(project_id: [u8; 16], commit: &str, report: &Report) -> Self {
        Self {
            project_id,
            commit: commit.to_owned(),
            catalogue_version: report.catalogue_version.clone(),
            targets: crate::canonical::canonical_json(&json!(report.targets)),
        }
    }
}

/// SHA-256 (hex) over the configuration a report was made from.
pub fn config_hash(project: &Value, dependencies: &Value, pipeline: Option<&Value>) -> String {
    let all = json!({ "project": project, "dependencies": dependencies, "pipeline": pipeline });
    let d = Sha256::digest(crate::canonical::canonical_json(&all).as_bytes());
    d.iter().map(|b| format!("{b:02x}")).collect()
}

fn parse_status(s: &str) -> Status {
    match s {
        "passed" => Status::Passed,
        "failed" => Status::Failed,
        "warning" => Status::Warning,
        "not_run" => Status::NotRun,
        _ => Status::Unknown,
    }
}

/// The newest stored Level 2 report for `key`, if any.
pub async fn lookup(db: &Database, key: &Key) -> Result<Option<Report>, DbError> {
    let key = key.clone();
    db.read(move |conn| {
        let row: Option<(Vec<u8>, String)> = conn
            .query_row(
                "SELECT id, targets FROM compatibility_reports
                 WHERE project_id = ?1 AND level = 2 AND commit_sha = ?2
                   AND catalogue_version = ?3 AND targets = ?4
                 ORDER BY created_at DESC, id DESC LIMIT 1",
                params![
                    key.project_id.as_slice(),
                    key.commit,
                    key.catalogue_version,
                    key.targets
                ],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((id, targets)) = row else {
            return Ok(None);
        };
        let mut stmt = conn.prepare(
            "SELECT check_id, status, message, evidence, explanation_id, fix
             FROM compatibility_checks WHERE report_id = ?1 ORDER BY rowid",
        )?;
        let checks = stmt
            .query_map(params![id], |r| {
                let json_of =
                    |s: Option<String>| s.and_then(|s| serde_json::from_str::<Value>(&s).ok());
                Ok(Check {
                    id: r.get(0)?,
                    status: parse_status(&r.get::<_, String>(1)?),
                    message: r.get(2)?,
                    evidence: json_of(r.get(3)?).unwrap_or(Value::Null),
                    explanation_id: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                    fix: json_of(r.get(5)?),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let targets: BTreeMap<String, String> = serde_json::from_str(&targets).unwrap_or_default();
        Ok(Some(Report {
            level: 2,
            catalogue_version: key.catalogue_version.clone(),
            targets,
            summary: super::summarise(&checks),
            checks,
        }))
    })
    .await
}

/// Stores `report` (append-only) for `key`; returns its ID.
pub async fn store(
    db: &Database,
    key: &Key,
    config_hash: &str,
    job_id: Option<[u8; 16]>,
    report: &Report,
    now: String,
) -> Result<[u8; 16], DbError> {
    let id = crate::ipc::secret::uuid_v7_bytes().map_err(DbError::Io)?;
    let mut ids = Vec::new();
    for _ in &report.checks {
        ids.push(crate::ipc::secret::uuid_v7_bytes().map_err(DbError::Io)?);
    }
    let key = key.clone();
    let hash = config_hash.to_owned();
    let report = report.clone();
    db.write(move |tx| {
        let s = report.summary;
        tx.execute(
            "INSERT INTO compatibility_reports (id, project_id, job_id, level, commit_sha, config_hash,
               catalogue_version, targets, passed, failed, warning, not_run, unknown, created_at)
             VALUES (?1, ?2, ?3, 2, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                id.as_slice(),
                key.project_id.as_slice(),
                job_id.as_ref().map(|j| j.as_slice()),
                key.commit,
                hash,
                key.catalogue_version,
                key.targets,
                s.passed,
                s.failed,
                s.warning,
                s.not_run,
                s.unknown,
                now
            ],
        )?;
        for (c, cid) in report.checks.iter().zip(&ids) {
            let status = serde_json::to_value(c.status)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_else(|| "unknown".into());
            tx.execute(
                "INSERT INTO compatibility_checks (id, report_id, check_id, status, message, evidence, explanation_id, fix)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    cid.as_slice(),
                    id.as_slice(),
                    c.id,
                    status,
                    c.message,
                    (!c.evidence.is_null()).then(|| c.evidence.to_string()),
                    c.explanation_id,
                    c.fix.as_ref().map(Value::to_string)
                ],
            )?;
        }
        Ok(())
    })
    .await?;
    Ok(id)
}

/// Whether Level 2 actually ran (not skipped because Level 1 failed): only then is a report
/// worth storing.
pub fn ran(report: &Report) -> bool {
    report
        .checks("L2-install")
        .any(|c| c.message != "Skipped because Level 1 failed")
}

/// [`run`] through the cache: a stored report for the same key comes back as is (`true`);
/// otherwise Level 2 runs and, when it got past Level 1, is stored.
pub async fn run_cached(
    db: &Database,
    project_id: [u8; 16],
    job_id: Option<[u8; 16]>,
    env: &Env<'_>,
    r: &Request<'_>,
    now: impl Fn() -> String,
) -> Result<(Report, bool), RpcError> {
    let db_err = |e: DbError| {
        RpcError::veltrix(
            "ENGINE_INTERNAL",
            format!("the compatibility cache failed: {e}"),
            json!({}),
        )
    };
    // The key needs the report's targets: Level 1 at the targets works them out quickly.
    let (deps, _) = retarget(r.dependencies, r.targets, r.catalogue)?;
    let probe = level1(&Inputs {
        top: r.worktree,
        root: r.worktree,
        dependencies: &deps,
        catalogue: r.catalogue,
        targets: &Targets::from_server_arches(&[]),
        previous: r.previous,
        production: r.production,
        today: r.today,
        framework: None,
        app_type: None,
    });
    let key = Key::new(project_id, r.commit, &probe);
    if let Some(cached) = lookup(db, &key).await.map_err(db_err)? {
        env.out.line(
            Stream::System,
            "using the stored Level 2 report for this commit, these targets and this catalogue",
        );
        return Ok((cached, true));
    }
    let report = run(env, r).await?;
    if ran(&report) {
        store(
            db,
            &key,
            &config_hash(r.project, r.dependencies, r.pipeline),
            job_id,
            &report,
            now(),
        )
        .await
        .map_err(db_err)?;
    }
    Ok((report, false))
}

#[cfg(test)]
mod tests;
