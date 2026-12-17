//! The image smoke test (Deployment Spec §6.3 step 4; E18-06, owner decisions 2026-12-15).
//!
//! After `image_build`, the built image is started next to throw-away copies of the app's
//! managed services, as close to production as a desktop allows:
//!
//! 1. **Services:** every managed service in `dependencies.json` (the database, Redis, …) from
//!    its catalogue image, on a network of the smoke test's own, with a password generated for
//!    the run (E18-05). SQLite gets a fresh volume at the image's SQLite folder.
//! 2. **Configuration:** the target environment's non-secret `variables`, then what the
//!    framework needs to reach those services (the packs' `laravel_env` / `node_env`, a
//!    `DATABASE_URL` for Node.js), a generated `APP_KEY` and production settings for Laravel,
//!    `PORT` and `HOST` for Node.js. No secret of the user's is released (owner decision): an
//!    app that can't start without one fails, and the report says that's the likely cause.
//! 3. **Migrate:** the release task `migrations.release_task` names, from the built image,
//!    against the empty database; skipped when there's none.
//! 4. **Web:** the web process (its `command`, or the image's), then its health check (path,
//!    expected status, start period, retries, interval) from a probe on the same network.
//!
//! The result is `passed` when every step that applies passed, `failed` otherwise, and
//! `not_run` when the image can't be smoke-tested here (a static site, a platform the runtime
//! can't run). [`Report::json`] has each step with its log lines; it maps onto
//! `releases.smoke_test` and readiness's *Image smoke test* (E20 records it).
//!
//! The app's containers keep the image's own user on every runtime, as services do: they mount
//! nothing of the user's, and the image's writable folders belong to its user.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::Duration;

use bollard::Docker;
use bollard::models::{EndpointSettings, NetworkingConfig, VolumeCreateRequest};
use bollard::query_parameters::{
    CreateContainerOptions, LogsOptions, RemoveContainerOptions, WaitContainerOptions,
};
use futures_util::StreamExt;
use secrecy::ExposeSecret;
use serde_json::{Value, json};

use super::container::{
    Host, Labels, Mount, RunNetworks, Source, create_body, create_run_networks, remove_labelled,
    runtime_error, validate,
};
use super::profile::{Job, JobType, profile};
use super::services::{self, Requested};
use crate::cancel::CancelToken;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::uuid_string;
use crate::templates::compose::{AppValue, service_def};

/// The longest a migration may take.
pub const MIGRATE_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Log lines kept per step.
const LOG_TAIL: &str = "40";
/// The database the services create.
const DATABASE: &str = "smoke";

/// How a smoke test ended (`releases.smoke_test`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    Failed,
    NotRun,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::NotRun => "not_run",
        }
    }
}

/// One step's result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// `services`, `migrate`, `web` or `health`.
    pub name: &'static str,
    /// `passed`, `failed` or `skipped` (`warning` for `rollback`).
    pub status: &'static str,
    pub detail: String,
    pub log: Vec<String>,
}

/// The whole smoke test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub outcome: Outcome,
    pub steps: Vec<Step>,
    /// Why it wasn't run, or the likely cause of a failure.
    pub cause: Option<String>,
}

impl Report {
    fn not_run(cause: &str) -> Report {
        Report {
            outcome: Outcome::NotRun,
            steps: Vec::new(),
            cause: Some(cause.to_owned()),
        }
    }

    pub fn json(&self) -> Value {
        json!({
            "outcome": self.outcome.as_str(),
            "cause": self.cause,
            "steps": self.steps.iter().map(|s| json!({
                "name": s.name,
                "status": s.status,
                "detail": s.detail,
                "log": s.log,
            })).collect::<Vec<_>>(),
        })
    }
}

/// The web health check (`common.schema.json#/$defs/healthCheck`, with its defaults).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Health {
    pub path: String,
    pub expected: Vec<u16>,
    pub timeout: Duration,
    pub interval: Duration,
    pub retries: u32,
    pub start_period: Duration,
}

fn duration(s: Option<&str>, default: u64) -> Duration {
    // Config Spec durations: 30s, 5m, 1h, 1m30s.
    let Some(s) = s else {
        return Duration::from_secs(default);
    };
    let mut total = 0u64;
    let mut n = 0u64;
    for c in s.chars() {
        match c {
            '0'..='9' => n = n * 10 + u64::from(c as u8 - b'0'),
            'h' => (total, n) = (total + n * 3600, 0),
            'm' => (total, n) = (total + n * 60, 0),
            's' => (total, n) = (total + n, 0),
            _ => return Duration::from_secs(default),
        }
    }
    Duration::from_secs(total)
}

impl Health {
    pub fn from_project(check: &Value) -> Health {
        Health {
            path: check["path"].as_str().unwrap_or("/").to_owned(),
            expected: check["expected_status"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_u64().and_then(|n| u16::try_from(n).ok()))
                        .collect()
                })
                .filter(|v: &Vec<u16>| !v.is_empty())
                .unwrap_or_else(|| vec![200]),
            timeout: duration(check["timeout"].as_str(), 5),
            interval: duration(check["interval"].as_str(), 5),
            retries: check["retries"].as_u64().map_or(12, |r| r.min(30) as u32),
            start_period: duration(check["start_period"].as_str(), 10),
        }
    }

    /// How long the probe may take in all.
    pub fn budget(&self) -> Duration {
        self.start_period
            + (self.interval + self.timeout) * (self.retries + 1)
            + Duration::from_secs(30)
    }
}

/// What the smoke test will do, worked out from the configuration files.
#[derive(Debug, Clone)]
pub struct Plan {
    pub services: services::Plan,
    /// The app's environment (`NAME=value`); it holds throw-away values only.
    pub env: BTreeMap<String, String>,
    /// The migrations release task's command, if any.
    pub migrate: Option<Vec<String>>,
    /// The web process's command; `None` keeps the image's.
    pub web_command: Option<Vec<String>>,
    pub port: u16,
    pub health: Health,
    /// SQLite: the folder a fresh volume is mounted at.
    pub sqlite_dir: Option<&'static str>,
    /// After migrating: roll the last batch back with this command and migrate again, to
    /// catch a broken `down()` (Compatibility Level 2, Laravel; Catalogue Spec §13.2 step 5).
    /// A failure is the step `rollback` with status `warning`; the smoke test goes on.
    pub rollback: Option<Vec<String>>,
}

fn argv(v: &Value) -> Option<Vec<String>> {
    let a: Vec<String> = v
        .as_array()?
        .iter()
        .filter_map(|s| s.as_str().map(str::to_owned))
        .collect();
    (!a.is_empty()).then_some(a)
}

/// A random `APP_KEY` for Laravel: 32 characters, which Laravel uses as the AES-256 key as is.
fn app_key() -> Result<String, RpcError> {
    let mut b = [0u8; 16];
    crate::ipc::secret::os_random(&mut b).map_err(|e| {
        RpcError::veltrix(
            "ENGINE_INTERNAL",
            format!("no OS randomness: {}", e.kind()),
            json!({}),
        )
    })?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// Works out the smoke test for an app described by `project` (`project.json`) and
/// `dependencies` (`dependencies.json`), with the target environment's non-secret
/// `variables`. `Err` holds why it can't be smoke-tested (`not_run`).
pub fn plan(
    project: &Value,
    dependencies: &Value,
    variables: &BTreeMap<String, String>,
    catalogue: Option<&Value>,
) -> Result<Result<Plan, String>, RpcError> {
    let framework = project["app"]["framework"].as_str().unwrap_or_default();
    let language = project["app"]["language"].as_str().unwrap_or_default();
    let laravel = framework == "laravel";
    let node = language == "javascript" || language == "typescript" || language == "node";
    let web = &project["processes"]["web"];
    if project["app"]["type"] == "static" || web.is_null() {
        return Ok(Err(
            "the app has no web process to start (a static site)".into()
        ));
    }
    if !laravel && !node {
        return Ok(Err(format!(
            "smoke tests don't know how to configure a {language} app yet"
        )));
    }
    let port = web["port"]
        .as_u64()
        .and_then(|p| u16::try_from(p).ok())
        .unwrap_or(8080);

    let mut env: BTreeMap<String, String> = variables.clone();
    let mut requested = Vec::new();
    let mut sqlite_dir = None;
    for s in dependencies["services"].as_array().into_iter().flatten() {
        let name = s["name"].as_str().unwrap_or_default();
        let engine = s["engine"].as_str().unwrap_or_default();
        let version = s["version"].as_str().unwrap_or_default();
        if engine == "sqlite" {
            let dir = if laravel {
                crate::templates::laravel::SQLITE_DIR
            } else {
                crate::templates::node::SQLITE_DIR
            };
            sqlite_dir = Some(dir);
            if laravel {
                env.insert("DB_CONNECTION".into(), "sqlite".into());
                env.insert("DB_DATABASE".into(), format!("{dir}/database.sqlite"));
            } else {
                env.insert("DATABASE_URL".into(), format!("file:{dir}/smoke.db"));
            }
            continue;
        }
        if s["managed"] == false || name.is_empty() {
            // An existing service: stand in for it with a throw-away one of the same engine.
        }
        let Some(def) = service_def(engine) else {
            continue;
        };
        let mut service_env = BTreeMap::new();
        match engine {
            "mysql" => {
                service_env.insert("MYSQL_DATABASE".to_owned(), DATABASE.to_owned());
            }
            "mariadb" => {
                service_env.insert("MARIADB_DATABASE".to_owned(), DATABASE.to_owned());
            }
            "postgresql" => {
                service_env.insert("POSTGRES_DB".to_owned(), DATABASE.to_owned());
            }
            _ => {}
        }
        requested.push(Requested {
            name: name.to_owned(),
            image: format!("catalogue:{engine}-{version}"),
            env: service_env,
        });
        let map = if laravel {
            &def.laravel_env
        } else {
            &def.node_env
        };
        for (var, value) in map {
            let v = match value {
                AppValue::Host => name.to_owned(),
                AppValue::Port => def.port.to_string(),
                AppValue::Url => format!(
                    "{}://{name}:{}",
                    def.scheme.as_deref().unwrap_or(engine),
                    def.port
                ),
            };
            env.insert(var.clone(), v);
        }
        let user = match engine {
            "mysql" | "mariadb" => Some(("root", "mysql")),
            "postgresql" => Some(("postgres", if laravel { "pgsql" } else { "postgresql" })),
            _ => None,
        };
        if let Some((user, scheme)) = user {
            if laravel {
                env.insert(
                    "DB_CONNECTION".into(),
                    if engine == "postgresql" {
                        "pgsql"
                    } else {
                        "mysql"
                    }
                    .into(),
                );
                env.insert("DB_DATABASE".into(), DATABASE.into());
                env.insert("DB_USERNAME".into(), user.into());
            } else if !env.contains_key("DATABASE_URL") || s["role"] == "primary_database" {
                env.insert(
                    "DATABASE_URL".into(),
                    format!("{scheme}://{user}@{name}:{}/{DATABASE}", def.port),
                );
            }
        }
    }
    let services = services::plan(&requested, catalogue, &env, &|_, _| true)?;
    // The generated password, where the app reads it.
    for r in &services.stage {
        env.insert(r.name.clone(), r.value.expose_secret().to_owned());
    }
    if laravel {
        env.insert("APP_KEY".into(), app_key()?);
        env.insert("APP_ENV".into(), "production".into());
        env.insert("APP_DEBUG".into(), "false".into());
        env.insert("LOG_CHANNEL".into(), "stderr".into());
    } else {
        env.insert("NODE_ENV".into(), "production".into());
        env.insert("PORT".into(), port.to_string());
        env.insert("HOST".into(), "0.0.0.0".into());
        env.insert("HOSTNAME".into(), "0.0.0.0".into());
    }
    let migrate = project["migrations"]["release_task"]
        .as_str()
        .and_then(|task| {
            project["processes"]["release_tasks"]
                .as_array()?
                .iter()
                .find(|t| t["name"] == task)
                .and_then(|t| argv(&t["command"]))
        });
    Ok(Ok(Plan {
        services,
        env,
        migrate: if project["migrations"]["tool"] == "none" {
            None
        } else {
            migrate
        },
        web_command: argv(&web["command"]),
        port,
        health: Health::from_project(&web["health_check"]),
        sqlite_dir,
        rollback: None,
    }))
}

/// The probe's shell loop: waits out the start period, then tries the health URL up to
/// `retries + 1` times, printing `status=<code>` for each, and exits 0 on an expected status.
pub fn probe_script(h: &Health, port: u16) -> String {
    let expected: Vec<String> = h.expected.iter().map(u16::to_string).collect();
    format!(
        "sleep {start}; i=0; while [ $i -le {retries} ]; do \
           code=$(wget -S -q -O /dev/null -T {timeout} 'http://web:{port}{path}' 2>&1 | awk '/^  HTTP\\//{{c=$2}} END{{print c}}'); \
           echo \"status=${{code:-none}}\"; \
           case \" {expected} \" in *\" $code \"*) exit 0;; esac; \
           i=$((i+1)); sleep {interval}; \
         done; exit 1",
        start = h.start_period.as_secs(),
        retries = h.retries,
        timeout = h.timeout.as_secs().max(1),
        path = h.path,
        expected = expected.join(" "),
        interval = h.interval.as_secs(),
    )
}

/// A health path safe to put in the probe's script (the schema allows any non-space).
fn safe_path(p: &str) -> bool {
    p.starts_with('/')
        && p.len() <= 200
        && p.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_.~-?=&%".contains(&b))
}

/// Runs the smoke test of `image` (an image ID or tag already on the runtime) planned by
/// `plan`. Everything it creates carries `labels` and is removed at the end.
#[allow(clippy::too_many_arguments)]
pub async fn run(
    docker: &Docker,
    host: &Host,
    worktrees: &Path,
    image: &str,
    plan: &Plan,
    labels: &Labels,
    platform: &str,
    dns: Option<&str>,
    token: &CancelToken,
    log: &(dyn Fn(&str) + Send + Sync),
) -> Result<Report, RpcError> {
    if !safe_path(&plan.health.path) {
        return Ok(Report::not_run(
            "the health check's path has characters the probe can't send",
        ));
    }
    let networks = create_run_networks(docker, labels).await?;
    let result = steps(
        docker, host, worktrees, image, plan, labels, platform, &networks, dns, token, log,
    )
    .await;
    // Everything labelled with the smoke test's job goes: services, app, probe, networks,
    // the SQLite volume.
    let id = labels.run.unwrap_or(labels.job);
    remove_labelled(docker, &labels.install, id).await;
    result
}

#[allow(clippy::too_many_arguments)]
async fn steps(
    docker: &Docker,
    host: &Host,
    worktrees: &Path,
    image: &str,
    plan: &Plan,
    labels: &Labels,
    platform: &str,
    networks: &RunNetworks,
    dns: Option<&str>,
    token: &CancelToken,
    log: &(dyn Fn(&str) + Send + Sync),
) -> Result<Report, RpcError> {
    let mut report = Report {
        outcome: Outcome::Passed,
        steps: Vec::new(),
        cause: None,
    };
    let fail = |mut report: Report, step: Step, cause: &str| {
        report.outcome = Outcome::Failed;
        report.steps.push(step);
        report.cause = Some(cause.to_owned());
        report
    };

    // 1. Services.
    let started = if plan.services.services.is_empty() {
        None
    } else {
        match services::start(
            docker,
            host,
            worktrees,
            &plan.services,
            networks,
            dns,
            labels,
            platform,
            token,
            log,
        )
        .await
        {
            Ok(s) => Some(s),
            Err(e) if e.data["code"] == "RUNTIME_SERVICE_UNHEALTHY" => {
                let tail = e.data["details"]["log"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|l| l.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                return Ok(fail(
                    report,
                    Step {
                        name: "services",
                        status: "failed",
                        detail: e.message,
                        log: tail,
                    },
                    "a service the app needs didn't start; this isn't the image's fault",
                ));
            }
            Err(e) => return Err(e),
        }
    };
    if let Some(s) = &started {
        report.steps.push(Step {
            name: "services",
            status: "passed",
            detail: format!("{} service(s) healthy", s.containers.len()),
            log: Vec::new(),
        });
    }

    // The SQLite volume, seeded from the image's folder (and its owner) when first mounted.
    let mut mounts = Vec::new();
    if let Some(dir) = plan.sqlite_dir {
        let name = format!(
            "veltrix-smoke-{}-sqlite",
            uuid_string(&labels.run.unwrap_or(labels.job))
        );
        docker
            .create_volume(VolumeCreateRequest {
                name: Some(name.clone()),
                labels: Some(labels.map()),
                ..Default::default()
            })
            .await
            .map_err(runtime_error)?;
        mounts.push(Mount {
            source: Source::Volume(name),
            target: dir.to_owned(),
            read_only: false,
        });
    }

    let app = |cmd: Option<Vec<String>>, alias: Option<&str>| {
        let p = profile(JobType::MigrationTest, None, Some("app"), host);
        let mut spec = p.spec(
            Job {
                image: image.to_owned(),
                cmd: cmd.clone().unwrap_or_default(),
                env: plan.env.iter().map(|(k, v)| format!("{k}={v}")).collect(),
                workdir: None,
                workspace: Vec::new(),
                caches: Vec::new(),
                memory: None,
                nano_cpus: None,
                labels: labels.clone(),
            },
            networks,
            dns,
        );
        spec.mounts = mounts.clone();
        let mut body = create_body(&spec, host);
        body.user = None;
        if cmd.is_none() {
            body.cmd = None;
        }
        body.healthcheck = Some(bollard::models::HealthConfig {
            test: Some(vec!["NONE".into()]),
            ..Default::default()
        });
        if let Some(a) = alias {
            body.networking_config = Some(NetworkingConfig {
                endpoints_config: Some(HashMap::from([(
                    networks.internal.clone(),
                    EndpointSettings {
                        aliases: Some(vec![a.to_owned()]),
                        ..Default::default()
                    },
                )])),
            });
        }
        (spec, body)
    };
    let tag = uuid_string(&labels.run.unwrap_or(labels.job));

    // 2. Migrate.
    match &plan.migrate {
        None => report.steps.push(Step {
            name: "migrate",
            status: "skipped",
            detail: "no migrations release task".into(),
            log: Vec::new(),
        }),
        Some(cmd) => {
            log(&format!("migrating the empty database: {}", cmd.join(" ")));
            let (spec, body) = app(Some(cmd.clone()), None);
            validate(&spec, worktrees, host)?;
            let name = format!("veltrix-{tag}-smoke-migrate");
            create_start(docker, &name, body).await?;
            let code = wait_exit(docker, &name, MIGRATE_TIMEOUT, token).await?;
            let tail = logs(docker, &name).await;
            remove(docker, &name).await;
            if code != Some(0) {
                return Ok(fail(
                    report,
                    Step {
                        name: "migrate",
                        status: "failed",
                        detail: match code {
                            Some(c) => format!("the migrations exited with {c}"),
                            None => format!(
                                "the migrations took longer than {} min",
                                MIGRATE_TIMEOUT.as_secs() / 60
                            ),
                        },
                        log: tail,
                    },
                    "the migrations don't run against an empty database, or need a setting or secret the smoke test doesn't have",
                ));
            }
            report.steps.push(Step {
                name: "migrate",
                status: "passed",
                detail: "migrated an empty database".into(),
                log: tail,
            });

            // 2a. Roll the last batch back and migrate again (warning only).
            if let Some(rollback) = &plan.rollback {
                let mut log_lines = Vec::new();
                let mut problem = None;
                for (n, (what, cmd)) in [("rollback", rollback), ("migrate again", cmd)]
                    .into_iter()
                    .enumerate()
                {
                    log(&format!("{what}: {}", cmd.join(" ")));
                    let (spec, body) = app(Some(cmd.clone()), None);
                    validate(&spec, worktrees, host)?;
                    let name = format!("veltrix-{tag}-smoke-rollback-{n}");
                    create_start(docker, &name, body).await?;
                    let code = wait_exit(docker, &name, MIGRATE_TIMEOUT, token).await?;
                    log_lines.extend(logs(docker, &name).await);
                    remove(docker, &name).await;
                    if code != Some(0) {
                        problem = Some(match code {
                            Some(c) => format!("{what} exited with {c}"),
                            None => format!(
                                "{what} took longer than {} min",
                                MIGRATE_TIMEOUT.as_secs() / 60
                            ),
                        });
                        break;
                    }
                }
                report.steps.push(Step {
                    name: "rollback",
                    status: if problem.is_some() {
                        "warning"
                    } else {
                        "passed"
                    },
                    detail: problem
                        .unwrap_or_else(|| "rolled the last batch back and migrated again".into()),
                    log: log_lines,
                });
            }
        }
    }

    // 3. Web.
    let (spec, body) = app(plan.web_command.clone(), Some("web"));
    validate(&spec, worktrees, host)?;
    let web = format!("veltrix-{tag}-smoke-web");
    create_start(docker, &web, body).await?;
    report.steps.push(Step {
        name: "web",
        status: "passed",
        detail: "started".into(),
        log: Vec::new(),
    });

    // 4. Health, from a probe on the same network.
    log(&format!(
        "checking http://web:{}{}",
        plan.port, plan.health.path
    ));
    super::image::ensure(
        docker,
        &super::check::probe_image(),
        platform,
        token,
        &|_| {},
    )
    .await?;
    let probe_spec = profile(JobType::Test, None, None, host).spec(
        Job {
            image: super::check::PROBE_IMAGE.to_owned(),
            cmd: vec![
                "sh".into(),
                "-c".into(),
                probe_script(&plan.health, plan.port),
            ],
            env: Vec::new(),
            workdir: None,
            workspace: Vec::new(),
            caches: Vec::new(),
            memory: None,
            nano_cpus: None,
            labels: labels.clone(),
        },
        networks,
        dns,
    );
    let probe = format!("veltrix-{tag}-smoke-probe");
    let lines = std::sync::Mutex::new(Vec::<String>::new());
    let exit = super::container::run(
        docker,
        &probe_spec,
        host,
        worktrees,
        &probe,
        token,
        &|_, l| {
            lines
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(l.to_owned())
        },
    )
    .await?;
    let probed = lines.into_inner().unwrap_or_else(|e| e.into_inner());
    let web_log = logs(docker, &web).await;
    let still_running = docker
        .inspect_container(
            &web,
            None::<bollard::query_parameters::InspectContainerOptions>,
        )
        .await
        .ok()
        .and_then(|c| c.state)
        .and_then(|s| s.running)
        == Some(true);
    remove(docker, &web).await;
    let last = probed
        .iter()
        .rev()
        .find_map(|l| l.strip_prefix("status="))
        .unwrap_or("none")
        .to_owned();
    if exit != super::container::Exit::Code(0) {
        let cause = if !still_running {
            "the web process stopped; its log lines say why (often a missing setting or secret)"
        } else if last == "none" {
            "nothing answered on the web port; check the port and the start command"
        } else {
            "the health check answered with an unexpected status"
        };
        report.steps.retain(|s| s.name != "web");
        report.steps.push(Step {
            name: "web",
            status: if still_running { "passed" } else { "failed" },
            detail: if still_running {
                "running".into()
            } else {
                "stopped".into()
            },
            log: web_log,
        });
        return Ok(fail(
            report,
            Step {
                name: "health",
                status: "failed",
                detail: format!(
                    "{} answered {last}, expected {:?}",
                    plan.health.path, plan.health.expected
                ),
                log: probed,
            },
            cause,
        ));
    }
    report.steps.push(Step {
        name: "health",
        status: "passed",
        detail: format!("{} answered {last}", plan.health.path),
        log: Vec::new(),
    });
    Ok(report)
}

/// Runs the smoke test end to end from the configuration: `not_run` when [`plan`] says it
/// can't apply.
#[allow(clippy::too_many_arguments)]
pub async fn smoke_test(
    docker: &Docker,
    host: &Host,
    worktrees: &Path,
    image: &str,
    project: &Value,
    dependencies: &Value,
    variables: &BTreeMap<String, String>,
    catalogue: Option<&Value>,
    labels: &Labels,
    platform: &str,
    dns: Option<&str>,
    token: &CancelToken,
    log: &(dyn Fn(&str) + Send + Sync),
) -> Result<Report, RpcError> {
    match plan(project, dependencies, variables, catalogue)? {
        Err(why) => Ok(Report::not_run(&why)),
        Ok(p) => {
            run(
                docker, host, worktrees, image, &p, labels, platform, dns, token, log,
            )
            .await
        }
    }
}

async fn create_start(
    docker: &Docker,
    name: &str,
    body: bollard::models::ContainerCreateBody,
) -> Result<(), RpcError> {
    remove(docker, name).await;
    docker
        .create_container(
            Some(CreateContainerOptions {
                name: Some(name.to_owned()),
                ..Default::default()
            }),
            body,
        )
        .await
        .map_err(runtime_error)?;
    docker
        .start_container(name, None)
        .await
        .map(|_| ())
        .map_err(runtime_error)
}

/// The exit code, or `None` after `timeout` (the container is then stopped).
async fn wait_exit(
    docker: &Docker,
    name: &str,
    timeout: Duration,
    token: &CancelToken,
) -> Result<Option<i64>, RpcError> {
    let wait = async {
        match docker
            .wait_container(name, None::<WaitContainerOptions>)
            .next()
            .await
        {
            Some(Ok(w)) => Ok(w.status_code),
            Some(Err(bollard::errors::Error::DockerContainerWaitError { code, .. })) => Ok(code),
            Some(Err(e)) => Err(runtime_error(e)),
            None => Ok(-1),
        }
    };
    tokio::select! {
        r = wait => r.map(Some),
        () = tokio::time::sleep(timeout) => Ok(None),
        reason = token.cancelled() => {
            remove(docker, name).await;
            Err(crate::cancel::Cancelled { reason }.into())
        }
    }
}

async fn logs(docker: &Docker, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut s = docker.logs(
        name,
        Some(LogsOptions {
            stdout: true,
            stderr: true,
            tail: LOG_TAIL.to_owned(),
            ..Default::default()
        }),
    );
    while let Some(Ok(chunk)) = s.next().await {
        out.extend(
            String::from_utf8_lossy(&chunk.into_bytes())
                .lines()
                .map(str::to_owned),
        );
    }
    out
}

async fn remove(docker: &Docker, name: &str) {
    let _ = docker
        .remove_container(
            name,
            Some(RemoveContainerOptions {
                force: true,
                v: true,
                ..Default::default()
            }),
        )
        .await;
}

#[cfg(test)]
mod tests;
