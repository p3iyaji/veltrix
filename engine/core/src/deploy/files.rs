//! The files a Compose deployment puts on its server (Deployment Spec §3.3, §12.1, §19.1, §20;
//! backlog E29-03 part 1 and E29-09, owner decisions 2026-12-30).
//!
//! - **Where the settings come from.** The process model and services are the ones the release
//!   was built with: the configuration snapshot of its `config_hash`, so they always match the
//!   image. Service images come from the catalogue version the release was built with, so a
//!   catalogue update never restarts a database as a side effect of a deployment. The
//!   environment file is the one the deployment was started (and approved) with.
//! - **[`plan`]** needs no secret: it makes the Compose files, the Caddy site file and
//!   `release.json`, names the networks and volumes, and lists the secrets to release.
//!   [`Plan::fingerprint`] identifies what would be deployed (secrets by name and version), for
//!   the approval.
//! - **[`Plan::render`]** adds the values: `env/<rid>.env`, `env/services.env` and the file
//!   secrets. It happens in memory; nothing is written on this computer.
//!
//! What the app's env file holds: the environment's variables, then its secrets. Left out are
//! the ones the app has no use for: a managed database's root password, the certificate
//! account's e-mail and off-site backup credentials. `DB_CONNECTION` is added for Laravel when
//! the environment doesn't set it, because Laravel would otherwise use an SQLite file inside
//! the container, lost with the next release.
//!
//! What `env/services.env` holds: the credentials each managed database creates on its first
//! start, from `DB_DATABASE`, `DB_USERNAME`, `DB_PASSWORD` and `DB_ROOT_PASSWORD`, or from a
//! `DATABASE_URL` naming the service. Without a root password MySQL and MariaDB make a random
//! one.

use std::collections::{BTreeMap, BTreeSet};

use secrecy::{ExposeSecret, SecretString};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use super::{Deployment, db_error, envfile, internal};
use crate::config::rules::{DEPENDENCIES, PROJECT};
use crate::db::Database;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::uuid_string;
use crate::secrets::{Declared, Released, Scope};
use crate::templates::caddy::{self, Domain, SiteInputs};
use crate::templates::compose::{
    self, AppService, Health, ReleaseInputs, Scheduler, SchedulerMode, Service, ServicesInputs,
    Worker,
};
use crate::templates::{Error as TemplateError, Generated, Image};

/// Files without secrets.
pub const MODE: u32 = 0o640;
/// Env files (§20).
pub const ENV_MODE: u32 = 0o600;
/// File secrets (§20; owner decision 2026-12-30). The app runs in its container as another user
/// (10001 or 1000) and has to read them, so what keeps others on the server out is the folder:
/// `secrets/` and `secrets/<rid>/` must be [`PRIVATE_DIR_MODE`].
pub const SECRET_MODE: u32 = 0o444;
/// The `env/` and `secrets/` folders: only the deploy user gets in.
pub const PRIVATE_DIR_MODE: u32 = 0o700;

fn invalid(what: &str, message: String) -> RpcError {
    RpcError::veltrix("DEPLOY_FILES_INVALID", message, json!({ "setting": what }))
}

fn template(e: TemplateError) -> RpcError {
    match e {
        TemplateError::Input { input, reason } => {
            invalid(input, format!("{input} can't be used: it must be {reason}"))
        }
        TemplateError::Template(m) => internal(m),
    }
}

/// What a deployment's files are made from.
#[derive(Debug, Clone)]
pub struct Settings {
    /// `project.json`, as the release was built with.
    pub project: Value,
    /// `dependencies.json`, as the release was built with.
    pub dependencies: Value,
    /// The environment file.
    pub environment: Value,
    /// The images of the release's catalogue version (`images.json`).
    pub images: Value,
    /// The release's record (`releases::one`).
    pub release: Value,
}

/// Reads the settings for `d`, with the environment file's content `env_file`.
pub async fn settings(
    db: &Database,
    d: &Deployment,
    env_file: &[u8],
) -> Result<Settings, RpcError> {
    let environment: Value = serde_json::from_slice(env_file).map_err(|_| {
        invalid(
            "environment",
            format!("{}'s environment file isn't valid JSON", d.environment),
        )
    })?;
    let release = crate::releases::one(db, d.project, &d.rid)
        .await
        .map_err(db_error)?
        .ok_or_else(|| internal(format!("release {} has no record", d.rid)))?;
    let hash = release["config_hash"].as_str().unwrap_or_default();
    let mut snapshot = crate::config::drift::snapshot(db, hash)
        .await
        .map_err(db_error)?
        .ok_or_else(|| {
            invalid(
                "release",
                format!(
                    "the settings release {} was built with are no longer stored: build it again",
                    d.rid
                ),
            )
        })?;
    let version = release["catalogue_version"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let v = version.clone();
    let dir: Option<String> = db
        .read(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row(
                "SELECT local_path FROM catalogue_versions WHERE version = ?1",
                [v],
                |r| r.get(0),
            )
            .optional()
        })
        .await
        .map_err(db_error)?;
    let images = match dir {
        Some(dir) => tokio::fs::read(std::path::Path::new(&dir).join("images.json"))
            .await
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok()),
        None => None,
    }
    .ok_or_else(|| {
        invalid(
            "release",
            format!("catalogue {version}, which release {} was built with, isn't installed: build it again", d.rid),
        )
    })?;
    Ok(Settings {
        project: snapshot.remove(PROJECT).unwrap_or(Value::Null),
        dependencies: snapshot.remove(DEPENDENCIES).unwrap_or(Value::Null),
        environment,
        images,
        release,
    })
}

/// A release task (S9, S16).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub name: String,
    pub command: Vec<String>,
    pub after_activate: bool,
    pub timeout: String,
    pub touches_database: bool,
}

/// A managed service that needs credentials.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Credentials {
    service: String,
    engine: String,
    /// (service variable, app variable).
    names: Vec<(String, String)>,
}

/// A managed service, as S7 runs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Managed {
    pub name: String,
    /// Its version line in `dependencies.json` (`8.4`, `17`).
    pub version: String,
    /// The catalogue image, pinned by digest.
    pub image: String,
    pub volume: String,
}

/// Everything about a deployment's files but the secret values.
#[derive(Debug, Clone)]
pub struct Plan {
    /// `services/compose.yaml`, when there are managed services.
    pub services: Option<Generated>,
    pub managed: Vec<Managed>,
    /// `releases/<rid>/compose.yaml`.
    pub release: Generated,
    /// What the site file is made from; `None` without domains.
    pub site: Option<SiteInputs>,
    /// `releases/<rid>/release.json`.
    pub metadata: String,
    /// The app network (S7).
    pub network: String,
    /// The volumes (S7).
    pub volumes: Vec<String>,
    pub tasks: Vec<Task>,
    /// The effective health check (S11, S13).
    pub health: Value,
    pub port: u16,
    /// The Compose services in the `workers` profile (S14).
    pub background: Vec<String>,
    /// `false`: the old version stops before the new one starts.
    pub zero_downtime: bool,
    /// The secrets that must have a value.
    pub required: Vec<Declared>,
    /// Used when they have one.
    pub optional: Vec<Declared>,
    rid: String,
    /// The non-secret variables, `DB_CONNECTION` included.
    variables: BTreeMap<String, String>,
    /// Secrets kept out of the app's env file.
    withheld: BTreeSet<String>,
    acme_email_secret: Option<String>,
    credentials: Vec<Credentials>,
}

/// One file for the server.
pub struct RemoteFile {
    /// Relative to the app root; the site file's is relative to `/srv/veltrix`.
    pub path: String,
    pub mode: u32,
    pub contents: Zeroizing<String>,
    /// Holds secret values.
    pub secret: bool,
}

impl std::fmt::Debug for RemoteFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteFile")
            .field("path", &self.path)
            .field("mode", &format_args!("{:o}", self.mode))
            .field("bytes", &self.contents.len())
            .finish_non_exhaustive()
    }
}

/// The files, ready to send.
#[derive(Debug)]
pub struct Rendered {
    /// Under the app root.
    pub files: Vec<RemoteFile>,
    /// The Caddy site file, under `/srv/veltrix`.
    pub site: Option<RemoteFile>,
}

fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v[key].as_array().map_or(&[], Vec::as_slice)
}

fn argv(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().map(str::to_owned))
        .collect()
}

fn text(v: &Value, default: &str) -> String {
    v.as_str().unwrap_or(default).to_owned()
}

/// The environment's health check over the project's, field by field.
fn health(project: &Value, environment: &Value) -> Value {
    let mut h = project["processes"]["web"]["health_check"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    if let Some(o) = environment["processes"]["health_check"].as_object() {
        h.extend(o.clone());
    }
    Value::Object(h)
}

/// Works out the files of deployment `d` from `s`.
pub fn plan(d: &Deployment, s: &Settings) -> Result<Plan, RpcError> {
    let (project, env) = (&s.project, &s.environment);
    if d.server.is_none() || env["kind"] == "local" {
        return Err(invalid(
            "target",
            "deploying to this computer isn't available yet".into(),
        ));
    }
    if env["proxy"]["engine"] == "nginx" {
        return Err(invalid(
            "proxy.engine",
            "deploying behind an existing nginx isn't available yet: use caddy".into(),
        ));
    }
    let laravel = match (
        project["app"]["language"].as_str(),
        project["app"]["framework"].as_str(),
        project["app"]["type"].as_str(),
    ) {
        (_, Some("laravel"), _) => true,
        (Some("node"), _, Some("server" | "ssr")) => false,
        (_, framework, _) => {
            return Err(invalid(
                "app",
                format!(
                    "VELTRIX can't deploy a {} app with Compose",
                    framework.unwrap_or("unknown")
                ),
            ));
        }
    };
    let network = format!("{}-{}", d.slug, d.environment);
    let web = &project["processes"]["web"];
    let port = if laravel {
        8080
    } else {
        web["port"]
            .as_u64()
            .and_then(|p| u16::try_from(p).ok())
            .ok_or_else(|| invalid("processes.web.port", "web has no port".into()))?
    };
    let health = health(project, env);
    let overrides = &env["processes"];

    // Services.
    let mut managed = Vec::new();
    let mut run = Vec::new();
    let mut app_services = Vec::new();
    let mut credentials = Vec::new();
    let mut sqlite = false;
    let mut connection: Option<(bool, &str)> = None;
    for service in list(&s.dependencies, "services") {
        let name = text(&service["name"], "");
        let engine = text(&service["engine"], "");
        let primary = service["role"] == "primary_database";
        let driver = match engine.as_str() {
            // Laravel 10 has no `mariadb` connection; `mysql` works for both.
            "mysql" | "mariadb" => Some("mysql"),
            "postgresql" => Some("pgsql"),
            "sqlite" => Some("sqlite"),
            _ => None,
        };
        if let Some(driver) = driver
            && connection.is_none_or(|(p, _)| primary && !p)
        {
            connection = Some((primary, driver));
        }
        if engine == "sqlite" {
            sqlite = true;
            continue;
        }
        let is_managed = service["managed"] != false;
        if is_managed {
            let id = format!("catalogue:{engine}-{}", text(&service["version"], ""));
            let image = Image::from_catalogue(&s.images, &id).ok_or_else(|| {
                invalid(
                    "services",
                    format!("the catalogue this release was built with has no image {id}"),
                )
            })?;
            let names = compose::credentials(&engine);
            if !names.is_empty() {
                credentials.push(Credentials {
                    service: name.clone(),
                    engine: engine.clone(),
                    names,
                });
            }
            run.push(Managed {
                name: name.clone(),
                version: text(&service["version"], ""),
                image: image.reference.clone(),
                volume: format!("{network}-{name}-data"),
            });
            managed.push(Service {
                name: name.clone(),
                engine: engine.clone(),
                image,
            });
        }
        app_services.push(AppService {
            name,
            engine,
            managed: is_managed,
        });
    }

    // Variables and secrets.
    let mut variables: BTreeMap<String, String> = env["variables"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| {
            let v = match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            (k.clone(), v)
        })
        .collect();
    let declared = crate::secrets::declared(&env["secrets"]);
    if let Some(twice) = declared.iter().find(|s| variables.contains_key(&s.name)) {
        return Err(invalid(
            "variables",
            format!("{} is both a variable and a secret", twice.name),
        ));
    }
    let has = |n: &str| variables.contains_key(n) || declared.iter().any(|s| s.name == n);
    if laravel
        && let Some((_, driver)) = connection
        && !has("DB_CONNECTION")
        && !has("DB_URL")
        && !has("DATABASE_URL")
    {
        variables.insert("DB_CONNECTION".into(), driver.into());
    }
    let acme_email_secret = env["proxy"]["acme_email_secret"]
        .as_str()
        .map(str::to_owned);
    let mut withheld: BTreeSet<String> = acme_email_secret.iter().cloned().collect();
    for settings in env["services"]
        .as_object()
        .into_iter()
        .flat_map(|o| o.values())
    {
        let offsite = &settings["backup"]["offsite"];
        for field in ["credentials_secret", "endpoint_secret"] {
            withheld.extend(offsite[field].as_str().map(str::to_owned));
        }
    }
    for c in &credentials {
        withheld.extend(
            c.names
                .iter()
                .filter(|(var, _)| var.ends_with("_ROOT_PASSWORD"))
                .map(|(_, app)| app.clone()),
        );
    }
    let blocks = super::policies(env, &d.env_kind)["missing_secrets"]
        .as_str()
        .unwrap_or("block")
        == "block";
    let is_required = |name: &str| {
        blocks
            && list(env, "secrets")
                .iter()
                .any(|s| s["name"] == name && s["required"].as_bool().unwrap_or(true))
    };
    let (required, optional): (Vec<Declared>, Vec<Declared>) =
        declared.into_iter().partition(|s| is_required(&s.name));
    let file_secrets: Vec<String> = required
        .iter()
        .chain(&optional)
        .filter(|s| s.as_file && !withheld.contains(&s.name))
        .map(|s| s.name.clone())
        .collect();

    // Processes.
    let workers: Vec<Worker> = list(&project["processes"], "workers")
        .iter()
        .filter_map(|w| {
            let name = text(&w["name"], "");
            let count = overrides["workers"][&name]["count"]
                .as_u64()
                .or_else(|| w["count"].as_u64())
                .unwrap_or(1)
                .min(64) as u32;
            (count > 0).then(|| Worker {
                command: argv(&w["command"]),
                count,
                stop_grace: text(&w["stop_grace"], "30s"),
                name,
            })
        })
        .collect();
    let scheduler = Some(&project["processes"]["scheduler"])
        .filter(|s| s.is_object() && overrides["scheduler"]["enabled"] != false)
        .map(|s| Scheduler {
            mode: if s["mode"] == "cron" {
                SchedulerMode::Cron
            } else {
                SchedulerMode::Process
            },
            command: argv(&s["command"]),
        });
    let background = workers
        .iter()
        .map(|w| format!("worker-{}", w.name))
        .chain(scheduler.iter().map(|_| "scheduler".to_owned()))
        .collect();
    let tasks = list(&project["processes"], "release_tasks")
        .iter()
        .map(|t| Task {
            name: text(&t["name"], ""),
            command: argv(&t["command"]),
            after_activate: t["phase"] == "after_activate",
            timeout: text(&t["timeout"], "10m"),
            touches_database: t["touches_database"] == true,
        })
        .collect();

    let inputs = ReleaseInputs {
        web_command: Some(argv(&web["command"])).filter(|c| !c.is_empty()),
        health: Health {
            path: text(&health["path"], "/"),
            interval: text(&health["interval"], "5s"),
            timeout: text(&health["timeout"], "5s"),
            retries: health["retries"].as_u64().unwrap_or(12).min(30) as u32,
            start_period: text(&health["start_period"], "10s"),
        },
        workers,
        scheduler,
        services: app_services,
        file_secrets,
        sqlite,
        memory_mb: overrides["resources"]["memory_mb"]
            .as_u64()
            .and_then(|m| u32::try_from(m).ok()),
        cpus: overrides["resources"]["cpus"].as_f64(),
        port,
        ..ReleaseInputs::new(&d.slug, &d.environment, &d.rid)
    };
    let release = if laravel {
        compose::laravel_release(&inputs)
    } else {
        compose::node_release(&inputs)
    }
    .map_err(template)?;

    let mut volumes: Vec<String> = run.iter().map(|m| m.volume.clone()).collect();
    if laravel {
        volumes.push(format!("{network}-storage"));
    }
    if sqlite {
        volumes.push(format!("{network}-sqlite"));
    }
    let services = if managed.is_empty() {
        None
    } else {
        Some(
            compose::services(&ServicesInputs {
                project: d.slug.clone(),
                environment: d.environment.clone(),
                services: managed,
            })
            .map_err(template)?,
        )
    };

    let domains = list(env, "domains");
    let site = if domains.is_empty() {
        None
    } else {
        let site = SiteInputs {
            project: d.slug.clone(),
            environment: d.environment.clone(),
            rid: d.rid.clone(),
            port,
            domains: domains
                .iter()
                .map(|x| Domain {
                    host: text(&x["host"], ""),
                    primary: x["primary"] == true,
                    redirect_to_primary: x["redirect_to_primary"] != false,
                })
                .collect(),
            tls: env["proxy"]["tls"] != "none",
        };
        // Checked now, so a mistake shows before anything is sent.
        caddy::site(&site, None).map_err(template)?;
        Some(site)
    };

    let metadata = serde_json::to_string_pretty(&json!({
        "version": 1,
        "rid": d.rid,
        "digest": d.digest,
        "commit": s.release["commit_sha"],
        "platform": d.platform,
        "project": d.slug,
        "environment": d.environment,
        "config_hash": s.release["config_hash"],
        "catalogue_version": s.release["catalogue_version"],
        "built_at": s.release["created_at"],
        "deployment_id": uuid_string(&d.id),
    }))
    .map_err(internal)?
        + "\n";

    Ok(Plan {
        services,
        managed: run,
        release,
        site,
        metadata,
        network,
        volumes,
        tasks,
        health,
        port,
        background,
        zero_downtime: web["zero_downtime"] != false,
        required,
        optional,
        rid: d.rid.clone(),
        variables,
        withheld,
        acme_email_secret,
        credentials,
    })
}

/// `scheme://user:password@host:port/database`, percent-decoded, for the service `host`.
fn from_url(url: &str, host: &str) -> Option<[Zeroizing<String>; 3]> {
    fn decode(s: &str) -> Option<Zeroizing<String>> {
        let b = s.as_bytes();
        let mut out = Zeroizing::new(Vec::with_capacity(b.len()));
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'%' {
                let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
                if !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
                    return None;
                }
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            } else {
                out.push(b[i]);
                i += 1;
            }
        }
        std::str::from_utf8(&out)
            .ok()
            .map(|s| Zeroizing::new(s.to_owned()))
    }
    let (_, rest) = url.split_once("://")?;
    let rest = rest.split(['?', '#']).next()?;
    let (authority, database) = rest.split_once('/')?;
    let (user, server) = authority.rsplit_once('@')?;
    let (user, password) = user.split_once(':')?;
    if server.split(':').next()? != host || user.is_empty() || database.is_empty() {
        return None;
    }
    Some([decode(database)?, decode(user)?, decode(password)?])
}

impl Plan {
    /// Identifies what would be deployed: every generated file but `release.json`, the
    /// variables, and the secrets by name and `version`. No secret value goes in, not even
    /// hashed.
    pub fn fingerprint(&self, version: &dyn Fn(&str) -> Option<i64>) -> String {
        let files = |g: &Generated| g.lock_entry();
        let secrets: BTreeMap<&str, Value> = self
            .required
            .iter()
            .chain(&self.optional)
            .map(|s| {
                (
                    s.name.as_str(),
                    json!({ "version": version(&s.name), "file": s.as_file }),
                )
            })
            .collect();
        crate::approvals::binding_hash(&json!({
            "services": self.services.as_ref().map(files),
            "release": files(&self.release),
            "site": self.site,
            "variables": self.variables,
            "secrets": secrets,
            "tasks": self.tasks.iter().map(|t| json!({
                "name": t.name, "command": t.command, "after_activate": t.after_activate,
                "touches_database": t.touches_database,
            })).collect::<Vec<_>>(),
        }))
    }

    /// `env/services.env`, `None` when no managed service takes credentials.
    fn services_env(
        &self,
        secret: &BTreeMap<&str, &SecretString>,
    ) -> Result<Option<Zeroizing<String>>, RpcError> {
        if self.credentials.is_empty() {
            return Ok(None);
        }
        let look = |name: &str| -> Option<Zeroizing<String>> {
            self.variables
                .get(name)
                .cloned()
                .or_else(|| secret.get(name).map(|s| s.expose_secret().to_owned()))
                .filter(|v| !v.is_empty())
                .map(Zeroizing::new)
        };
        let url = look("DATABASE_URL").or_else(|| look("DB_URL"));
        let mut out: BTreeMap<String, SecretString> = BTreeMap::new();
        for c in &self.credentials {
            let parts = url.as_ref().and_then(|u| from_url(u, &c.service));
            for (var, app) in &c.names {
                let derived = parts.as_ref().and_then(|[db, user, password]| {
                    match app.as_str() {
                        "DB_DATABASE" => Some(db),
                        "DB_USERNAME" => Some(user),
                        "DB_PASSWORD" => Some(password),
                        _ => None,
                    }
                    .cloned()
                });
                // The app connects with the URL when there is one, so it wins.
                match derived.or_else(|| look(app)) {
                    Some(v) => {
                        if app == "DB_USERNAME" && *v == "root" && c.engine != "postgresql" {
                            return Err(invalid(
                                "DB_USERNAME",
                                format!(
                                    "{} can't create the app's user as root: choose another DB_USERNAME",
                                    c.service
                                ),
                            ));
                        }
                        out.insert(var.clone(), SecretString::from(v.as_str().to_owned()));
                    }
                    None if var.ends_with("_ROOT_PASSWORD") => {
                        out.insert(
                            var.replace("_ROOT_PASSWORD", "_RANDOM_ROOT_PASSWORD"),
                            SecretString::from("yes".to_owned()),
                        );
                    }
                    None => {
                        return Err(invalid(
                            app,
                            format!(
                                "{} needs {app} to create the database: add it to the environment, or a DATABASE_URL for {}",
                                c.service, c.service
                            ),
                        ));
                    }
                }
            }
        }
        envfile::render(&out)
            .map(Some)
            .map_err(|e| invalid("services", e.to_string()))
    }

    /// The files, with the values of `released` (the plan's secrets).
    pub fn render(&self, released: &[Released]) -> Result<Rendered, RpcError> {
        let secret: BTreeMap<&str, &SecretString> = released
            .iter()
            .map(|r| (r.name.as_str(), &r.value))
            .collect();
        let plain = |f: &crate::templates::File| RemoteFile {
            path: f.path.clone(),
            mode: MODE,
            contents: Zeroizing::new(f.contents.clone()),
            secret: false,
        };
        let mut files: Vec<RemoteFile> = self
            .services
            .iter()
            .chain([&self.release])
            .flat_map(|g| g.files.iter().map(plain))
            .collect();
        files.push(RemoteFile {
            path: format!("releases/{}/release.json", self.rid),
            mode: MODE,
            contents: Zeroizing::new(self.metadata.clone()),
            secret: false,
        });
        if let Some(contents) = self.services_env(&secret)? {
            files.push(RemoteFile {
                path: "env/services.env".into(),
                mode: ENV_MODE,
                contents,
                secret: true,
            });
        }
        let mut app: BTreeMap<String, SecretString> = self
            .variables
            .iter()
            .map(|(k, v)| (k.clone(), SecretString::from(v.clone())))
            .collect();
        for r in released {
            if self.withheld.contains(&r.name) {
                continue;
            }
            if r.as_file {
                files.push(RemoteFile {
                    path: format!("secrets/{}/{}", self.rid, r.name),
                    mode: SECRET_MODE,
                    contents: Zeroizing::new(r.value.expose_secret().to_owned()),
                    secret: true,
                });
            } else {
                app.insert(r.name.clone(), r.value.clone());
            }
        }
        files.push(RemoteFile {
            path: format!("env/{}.env", self.rid),
            mode: ENV_MODE,
            contents: envfile::render(&app).map_err(|e| invalid("secrets", e.to_string()))?,
            secret: true,
        });
        let site = match &self.site {
            None => None,
            Some(i) => {
                let email = self
                    .acme_email_secret
                    .as_deref()
                    .and_then(|n| secret.get(n))
                    .map(|s| s.expose_secret());
                let g = caddy::site(i, email).map_err(template)?;
                g.files.first().map(plain)
            }
        };
        Ok(Rendered { files, site })
    }
}

/// Releases the plan's secrets from the vault, registering each for masking first. A required
/// one without a value fails with `VAULT_SECRET_MISSING`; an optional one is left out, and an
/// optional file secret without a value is refused, since Compose would mount a folder there.
pub async fn release_secrets(
    db: &Database,
    vault: &crate::vault::Vault,
    d: &Deployment,
    plan: &Plan,
    protect: &(dyn Fn(&str, &SecretString) -> bool + Send + Sync),
) -> Result<Vec<Released>, RpcError> {
    let scope = Scope::Environment(d.environment.clone());
    let stored: BTreeSet<String> = crate::secrets::list(db, d.project, &scope)
        .await
        .map_err(db_error)?
        .iter()
        .filter_map(|s| s["name"].as_str().map(str::to_owned))
        .collect();
    let mut wanted = plan.required.clone();
    for s in &plan.optional {
        if stored.contains(&s.name) || (s.as_file && !plan.withheld.contains(&s.name)) {
            wanted.push(s.clone());
        }
    }
    crate::secrets::release(db, vault, &d.project, &scope, &wanted, protect).await
}

#[cfg(test)]
mod tests;
