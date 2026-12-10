//! Compose files for Docker hosts (Deployment Spec §3.3, §12.1, §20, §22; E15-05, owner
//! decisions 2026-12-10).
//!
//! - **The services project** ([`services`]): `<slug>-<env>-svc`, at
//!   `services/compose.yaml`. One container per managed service, described by its pack's
//!   `service.json` ([`ServiceDef`]), with its data on the named volume
//!   `<slug>-<env>-<service>-data`. Credentials come from `env/services.env` ([`credentials`]
//!   says which app variable fills each service variable); the Compose file holds only its path.
//! - **The release project** ([`laravel_release`]): `<slug>-<env>-<rshort>`, at
//!   `releases/<rid>/compose.yaml`. `web`, one `worker-<name>` per worker and the `scheduler`,
//!   all from the release's image with `env/<rid>.env`. Workers and the scheduler are in the
//!   `workers` profile, without the image's web health check. Managed services' host and port
//!   (`DB_HOST`, `REDIS_PORT`, …) are set here, overriding the env file. Laravel's `storage/`
//!   is the volume `<slug>-<env>-storage`; SQLite's directory the volume `<slug>-<env>-sqlite`.
//! - **Hardening:** every container gets `no-new-privileges` and `cap_drop: [ALL]`; services add
//!   back only what their entrypoints need to set up their data directories.
//! - **Networks and volumes** are external: step S7 creates them.
//! - **Local environments** (§22) publish `web` on `127.0.0.1:<port>` and skip the edge network.
//! - The YAML is written by [`super::yaml`], so values can't change the files' structure.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::laravel::SQLITE_DIR;
use super::yaml::{Map, Yaml, document, strs};
use super::{Error, File, Generated, Image};

pub const SERVICES_TEMPLATE: &str = "docker/services";
pub const RELEASE_TEMPLATE: &str = "laravel/compose";
pub const VERSION: &str = "1.0.0";

/// The packs' service descriptions, by engine.
const SERVICE_PACKS: &[&str] = &[
    include_str!("../../../../packs/mysql/service.json"),
    include_str!("../../../../packs/mariadb/service.json"),
    include_str!("../../../../packs/postgresql/service.json"),
    include_str!("../../../../packs/redis/service.json"),
];

/// Where an app variable for a managed service gets its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppValue {
    /// The service's name, its host name on the app network.
    Host,
    Port,
}

/// A pack's `service.json`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceDef {
    pub engine: String,
    pub port: u16,
    pub data_path: String,
    #[serde(default)]
    pub command: Option<Vec<String>>,
    pub healthcheck: Vec<String>,
    pub start_period: String,
    pub cap_add: Vec<String>,
    /// Service variable → the app variable or secret that holds its value (§20).
    pub credentials: BTreeMap<String, String>,
    /// Laravel variable → what it's set to.
    pub laravel_env: BTreeMap<String, AppValue>,
}

/// The description of `engine`, if a pack has one (SQLite has none: it isn't a container).
pub fn service_def(engine: &str) -> Option<ServiceDef> {
    SERVICE_PACKS
        .iter()
        .filter_map(|s| serde_json::from_str::<ServiceDef>(s).ok())
        .find(|d| d.engine == engine)
}

/// For `env/services.env`: (service variable, app variable or secret) for `engine`.
pub fn credentials(engine: &str) -> Vec<(String, String)> {
    service_def(engine)
        .map(|d| d.credentials.into_iter().collect())
        .unwrap_or_default()
}

fn identifier(s: &str) -> bool {
    s.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && s.len() <= 63
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn check(ok: bool, input: &'static str, reason: &'static str) -> Result<(), Error> {
    if ok {
        Ok(())
    } else {
        Err(Error::Input { input, reason })
    }
}

fn duration(s: &str) -> bool {
    // 30s, 5m, 1h, 1h30m, 1m30s (Config Spec `duration`).
    let mut rest = s;
    let mut units = Vec::new();
    while !rest.is_empty() {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let Some(unit) = rest[digits..].chars().next() else {
            return false;
        };
        if digits == 0 || !"hms".contains(unit) || units.contains(&unit) {
            return false;
        }
        units.push(unit);
        rest = &rest[digits + 1..];
    }
    !units.is_empty()
        && units
            .windows(2)
            .all(|w| "hms".find(w[0]) < "hms".find(w[1]))
}

fn hardening(map: &mut Map) {
    map.push("restart", "unless-stopped");
    map.push("security_opt", strs(&["no-new-privileges:true"]));
    map.push("cap_drop", strs(&["ALL"]));
}

fn labels(project: &str, environment: &str, more: &[(&str, &str)]) -> Yaml {
    let mut m = Map::new()
        .with("dev.veltrix.project", project)
        .with("dev.veltrix.environment", environment);
    for (k, v) in more {
        m.push(k, *v);
    }
    m.into()
}

/// A managed service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Service {
    /// Its name in `dependencies.json`: also its host name.
    pub name: String,
    pub engine: String,
    /// The catalogue image for its version.
    pub image: Image,
}

/// What the services project needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServicesInputs {
    pub project: String,
    pub environment: String,
    pub services: Vec<Service>,
}

/// `services/compose.yaml`.
pub fn services(i: &ServicesInputs) -> Result<Generated, Error> {
    check(identifier(&i.project), "project", "a lower-case identifier")?;
    check(
        identifier(&i.environment),
        "environment",
        "a lower-case identifier",
    )?;
    let network = format!("{}-{}", i.project, i.environment);
    let mut services = Map::new();
    let mut volumes = Map::new();
    for s in &i.services {
        check(
            identifier(&s.name),
            "services.name",
            "a lower-case identifier",
        )?;
        check(
            s.image.valid(),
            "services.image",
            "an image pinned by digest",
        )?;
        let def = service_def(&s.engine).ok_or(Error::Input {
            input: "services.engine",
            reason: "an engine VELTRIX runs as a container",
        })?;
        let volume = format!("{network}-{}-data", s.name);
        let mut m = Map::new().with("image", s.image.reference.as_str());
        if let Some(c) = &def.command {
            m.push("command", strs(c));
        }
        if !def.credentials.is_empty() {
            m.push("env_file", strs(&["../env/services.env"]));
        }
        m.push("volumes", strs(&[format!("{volume}:{}", def.data_path)]));
        m.push("networks", Map::new().with("app", Map::new()));
        m.push(
            "healthcheck",
            Map::new()
                .with("test", strs(&def.healthcheck))
                .with("interval", "5s")
                .with("timeout", "5s")
                .with("retries", Yaml::Int(30))
                .with("start_period", def.start_period.as_str()),
        );
        hardening(&mut m);
        m.push("cap_add", strs(&def.cap_add));
        m.push(
            "labels",
            labels(
                &i.project,
                &i.environment,
                &[("dev.veltrix.service", &s.name)],
            ),
        );
        services.push(&s.name, m);
        volumes.push(&volume, Map::new().with("external", Yaml::Bool(true)));
    }
    let mut doc = Map::new()
        .with("name", format!("{network}-svc"))
        .with("services", services)
        .with(
            "networks",
            Map::new().with(
                "app",
                Map::new()
                    .with("name", network.as_str())
                    .with("external", Yaml::Bool(true)),
            ),
        );
    if !i.services.is_empty() {
        doc.push("volumes", volumes);
    }
    let contents = document(
        &[&format!(
            "generated by VELTRIX: {SERVICES_TEMPLATE} {VERSION}: do not edit"
        )],
        &doc.into(),
    );
    Generated::new(
        SERVICES_TEMPLATE,
        VERSION,
        i,
        vec![File {
            path: "services/compose.yaml".into(),
            contents,
        }],
    )
}

/// The web process's container health check (`processes.web.health_check`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Health {
    pub path: String,
    pub interval: String,
    pub timeout: String,
    pub retries: u32,
    pub start_period: String,
}

impl Default for Health {
    /// The schema's defaults, with Laravel's `/up`.
    fn default() -> Health {
        Health {
            path: "/up".into(),
            interval: "5s".into(),
            timeout: "5s".into(),
            retries: 12,
            start_period: "10s".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Worker {
    pub name: String,
    pub command: Vec<String>,
    pub count: u32,
    pub stop_grace: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SchedulerMode {
    /// A long-running scheduler (`schedule:work`).
    Process,
    /// The command every minute.
    Cron,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Scheduler {
    pub mode: SchedulerMode,
    pub command: Vec<String>,
}

/// A service the app uses, as the release sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppService {
    pub name: String,
    pub engine: String,
    pub managed: bool,
}

/// What a Laravel release's Compose file needs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReleaseInputs {
    pub project: String,
    pub environment: String,
    /// `<yyyymmdd>-<hhmmss>-<short commit>` (§6).
    pub rid: String,
    /// `processes.web.command`; `None` keeps the image's.
    pub web_command: Option<Vec<String>>,
    pub health: Health,
    pub workers: Vec<Worker>,
    /// `None` when there's no scheduler or the environment turns it off.
    pub scheduler: Option<Scheduler>,
    pub services: Vec<AppService>,
    /// SQLite on the `<slug>-<env>-sqlite` volume.
    pub sqlite: bool,
    pub memory_mb: Option<u32>,
    pub cpus: Option<f64>,
    /// Local environments (§22): publish web on this loopback port; no edge network.
    pub local_port: Option<u16>,
}

impl ReleaseInputs {
    /// A release with only `web`, the default health check and no limits.
    pub fn new(project: &str, environment: &str, rid: &str) -> ReleaseInputs {
        ReleaseInputs {
            project: project.to_owned(),
            environment: environment.to_owned(),
            rid: rid.to_owned(),
            web_command: None,
            health: Health::default(),
            workers: Vec::new(),
            scheduler: None,
            services: Vec::new(),
            sqlite: false,
            memory_mb: None,
            cpus: None,
            local_port: None,
        }
    }
}

fn rid_ok(rid: &str) -> bool {
    let parts: Vec<&str> = rid.split('-').collect();
    parts.len() == 3
        && parts[0].len() == 8
        && parts[1].len() == 6
        && parts[..2]
            .iter()
            .all(|p| p.bytes().all(|b| b.is_ascii_digit()))
        && (7..=12).contains(&parts[2].len())
        && parts[2]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn validate(i: &ReleaseInputs) -> Result<(), Error> {
    check(identifier(&i.project), "project", "a lower-case identifier")?;
    check(
        identifier(&i.environment),
        "environment",
        "a lower-case identifier",
    )?;
    check(rid_ok(&i.rid), "rid", "<yyyymmdd>-<hhmmss>-<commit>")?;
    if let Some(c) = &i.web_command {
        check(!c.is_empty(), "web_command", "at least the program")?;
    }
    let h = &i.health;
    check(
        h.path.starts_with('/')
            && h.path.len() <= 200
            && h.path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/_.~-".contains(&b)),
        "health.path",
        "a path of letters, digits and '/_.~-'",
    )?;
    for d in [&h.interval, &h.timeout, &h.start_period] {
        check(duration(d), "health", "durations such as 5s or 1m30s")?;
    }
    for w in &i.workers {
        check(
            identifier(&w.name),
            "workers.name",
            "a lower-case identifier",
        )?;
        check(
            !w.command.is_empty(),
            "workers.command",
            "at least the program",
        )?;
        check(duration(&w.stop_grace), "workers.stop_grace", "a duration")?;
    }
    if let Some(s) = &i.scheduler {
        check(
            !s.command.is_empty(),
            "scheduler.command",
            "at least the program",
        )?;
    }
    for s in &i.services {
        check(
            identifier(&s.name),
            "services.name",
            "a lower-case identifier",
        )?;
    }
    if let Some(c) = i.cpus {
        check(c > 0.0 && c <= 128.0, "cpus", "between 0 and 128")?;
    }
    Ok(())
}

/// `releases/<rid>/compose.yaml` for a Laravel release.
pub fn laravel_release(i: &ReleaseInputs) -> Result<Generated, Error> {
    validate(i)?;
    let network = format!("{}-{}", i.project, i.environment);
    // The rid's last part, the short commit.
    let rshort = i.rid.rsplit('-').next().unwrap_or(&i.rid);
    let image = format!("veltrix.local/{}:{}", i.project, i.rid);
    let storage = format!("{network}-storage");
    let sqlite = format!("{network}-sqlite");

    // Managed services' host and port, then SQLite's file.
    let mut environment = Map::new();
    for s in i.services.iter().filter(|s| s.managed) {
        if let Some(def) = service_def(&s.engine) {
            for (var, value) in &def.laravel_env {
                let v = match value {
                    AppValue::Host => s.name.clone(),
                    AppValue::Port => def.port.to_string(),
                };
                environment.push(var, v);
            }
        }
    }
    if i.sqlite {
        environment.push("DB_DATABASE", format!("{SQLITE_DIR}/database.sqlite"));
    }
    let mut volumes = vec![format!("{storage}:/app/storage")];
    if i.sqlite {
        volumes.push(format!("{sqlite}:{SQLITE_DIR}"));
    }
    let limits = {
        let mut l = Map::new();
        if let Some(m) = i.memory_mb {
            l.push("memory", format!("{m}M"));
        }
        if let Some(c) = i.cpus {
            l.push("cpus", format!("{c}"));
        }
        l
    };

    let common = |process: &str, m: &mut Map, replicas: Option<u32>| {
        m.push("env_file", strs(&[format!("../../env/{}.env", i.rid)]));
        if !environment.is_empty() {
            m.push("environment", environment.clone());
        }
        m.push("volumes", strs(&volumes));
        hardening(m);
        let mut deploy = Map::new();
        if let Some(n) = replicas {
            deploy.push("replicas", Yaml::Int(n.into()));
        }
        if !limits.is_empty() {
            deploy.push("resources", Map::new().with("limits", limits.clone()));
        }
        if !deploy.is_empty() {
            m.push("deploy", deploy);
        }
        m.push(
            "labels",
            labels(
                &i.project,
                &i.environment,
                &[
                    ("dev.veltrix.release", &i.rid),
                    ("dev.veltrix.process", process),
                ],
            ),
        );
    };

    let mut services = Map::new();
    // web
    let mut web = Map::new().with("image", image.as_str());
    if let Some(c) = &i.web_command {
        web.push("command", strs(c));
    }
    let mut networks = Map::new().with("app", Map::new());
    if let Some(port) = i.local_port {
        web.push("ports", strs(&[format!("127.0.0.1:{port}:8080")]));
    } else {
        networks.push(
            "veltrix-edge",
            Map::new().with("aliases", strs(&[format!("{network}-{rshort}-web")])),
        );
    }
    web.push("networks", networks);
    let probe = format!(
        "exit(@file_get_contents('http://127.0.0.1:8080{}') === false ? 1 : 0);",
        i.health.path
    );
    web.push(
        "healthcheck",
        Map::new()
            .with("test", strs(&["CMD", "php", "-r", &probe]))
            .with("interval", i.health.interval.as_str())
            .with("timeout", i.health.timeout.as_str())
            .with("retries", Yaml::Int(i.health.retries.into()))
            .with("start_period", i.health.start_period.as_str()),
    );
    common("web", &mut web, None);
    services.push("web", web);

    let background = |process: &str, command: Vec<String>, grace: Option<&str>, count: u32| {
        let mut m = Map::new()
            .with("image", image.as_str())
            .with("command", strs(&command))
            .with("profiles", strs(&["workers"]))
            .with("networks", Map::new().with("app", Map::new()))
            .with("healthcheck", Map::new().with("disable", Yaml::Bool(true)));
        if let Some(g) = grace {
            m.push("stop_grace_period", g);
        }
        common(process, &mut m, (count != 1).then_some(count));
        m
    };
    for w in &i.workers {
        let name = format!("worker-{}", w.name);
        let m = background(&name, w.command.clone(), Some(&w.stop_grace), w.count);
        services.push(&name, m);
    }
    if let Some(s) = &i.scheduler {
        let command = match s.mode {
            SchedulerMode::Process => s.command.clone(),
            // Every minute, without waiting for a slow run to finish.
            SchedulerMode::Cron => [
                "sh",
                "-c",
                "while :; do \"$@\" & sleep 60; done",
                "scheduler",
            ]
            .iter()
            .map(|s| (*s).to_owned())
            .chain(s.command.iter().cloned())
            .collect(),
        };
        services.push("scheduler", background("scheduler", command, None, 1));
    }

    let mut nets = Map::new().with(
        "app",
        Map::new()
            .with("name", network.as_str())
            .with("external", Yaml::Bool(true)),
    );
    if i.local_port.is_none() {
        nets.push(
            "veltrix-edge",
            Map::new().with("external", Yaml::Bool(true)),
        );
    }
    let mut vols = Map::new().with(&storage, Map::new().with("external", Yaml::Bool(true)));
    if i.sqlite {
        vols.push(&sqlite, Map::new().with("external", Yaml::Bool(true)));
    }
    let doc = Map::new()
        .with("name", format!("{network}-{rshort}"))
        .with("services", services)
        .with("networks", nets)
        .with("volumes", vols);
    let contents = document(
        &[&format!(
            "generated by VELTRIX: {RELEASE_TEMPLATE} {VERSION}: do not edit"
        )],
        &doc.into(),
    );
    Generated::new(
        RELEASE_TEMPLATE,
        VERSION,
        i,
        vec![File {
            path: format!("releases/{}/compose.yaml", i.rid),
            contents,
        }],
    )
}

#[cfg(test)]
mod tests;
