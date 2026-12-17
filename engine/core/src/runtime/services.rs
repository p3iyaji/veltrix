//! Test service containers (Engine Spec §11.2; E18-05, owner decisions 2026-12-15).
//!
//! A container stage's `services` (`{name, image, env}`) run next to it on the run's internal
//! network, reachable by their `name`, and are thrown away with the run.
//!
//! - **Images:** `catalogue:<id>`, pulled by digest from the head catalogue (E08-04), or any
//!   reference pinned by `@sha256:` (advanced mode, §11.3). Anything else is refused before a
//!   container starts (`RUNTIME_PROFILE_REFUSED`).
//! - **Throw-away credentials:** for the catalogue's MySQL, MariaDB and PostgreSQL, the engine
//!   generates a password per service per run and sets it on the service (the root or
//!   `postgres` password). The stage gets it as `DB_PASSWORD`, and inside a `DATABASE_URL` that
//!   names the service without a password, both as secrets (E18-04: through the `tmpfs`, and
//!   masked). A service whose `env` already sets the engine's password, or allows an empty
//!   one, keeps the pipeline's own credentials.
//! - **Readiness:** a catalogue service runs its pack's health check (`packs/<engine>/
//!   service.json`), and the stage starts once every service is healthy. A service that exits
//!   or isn't healthy within its start period plus [`HEALTH_GRACE`] fails the stage
//!   (`RUNTIME_SERVICE_UNHEALTHY`) with its last log lines. Other images count as ready once
//!   running.
//! - **Sandbox:** the service profile (E18-01): internal network, no workspace, the five
//!   capabilities when the image runs as root (on native Linux too), `no-new-privileges`. Services
//!   keep the image's own user, also on native Linux: they mount nothing of the user's, and
//!   database images need their own user for their data folders.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::{Duration, Instant};

use bollard::Docker;
use bollard::models::{EndpointSettings, HealthConfig, NetworkingConfig};
use bollard::query_parameters::{CreateContainerOptions, LogsOptions, RemoveContainerOptions};
use futures_util::StreamExt;
use secrecy::{ExposeSecret, SecretString};
use serde_json::{Value, json};

use super::container::{Host, Labels, RunNetworks, create_body, runtime_error, validate};
use super::profile::{Job, JobType, image_user, profile};
use crate::cancel::{CancelToken, Cancelled};
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::uuid_string;
use crate::secrets::Released;
use crate::templates::compose::{ServiceDef, service_def};

/// Waited for after a service's start period before it counts as unhealthy.
pub const HEALTH_GRACE: Duration = Duration::from_secs(60);
/// The health check's rhythm.
const INTERVAL: Duration = Duration::from_secs(2);
const CHECK_TIMEOUT: Duration = Duration::from_secs(5);
/// Last log lines shown when a service fails.
const LOG_TAIL: &str = "20";

/// One service a stage asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requested {
    pub name: String,
    pub image: String,
    pub env: BTreeMap<String, String>,
}

/// A stage's `services` list. Entries the schema would refuse are left out.
pub fn requested(stage_services: &Value) -> Vec<Requested> {
    stage_services
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let name = s.get("name")?.as_str()?.to_owned();
            let image = s.get("image")?.as_str()?.to_owned();
            let env = s
                .get("env")
                .and_then(Value::as_object)
                .map(|o| {
                    o.iter()
                        .map(|(k, v)| {
                            let v = match v {
                                Value::String(s) => s.clone(),
                                other => other.to_string(),
                            };
                            (k.clone(), v)
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(Requested { name, image, env })
        })
        .collect()
}

/// Where a service's image comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageRef {
    /// A catalogue image, pinned with a digest per platform.
    Catalogue {
        id: String,
        pinned: super::image::Pinned,
    },
    /// `<name>@sha256:…`, outside the catalogue.
    Pinned(String),
}

fn refused(message: String) -> RpcError {
    RpcError::veltrix("RUNTIME_PROFILE_REFUSED", message, json!({}))
}

/// Resolves `image` against the catalogue's `images.json`.
pub fn resolve_image(image: &str, catalogue: Option<&Value>) -> Result<ImageRef, RpcError> {
    if let Some(id) = image.strip_prefix("catalogue:") {
        let entry = catalogue.and_then(|c| c.get(image)).ok_or_else(|| {
            refused(format!(
                "the service image {image} isn't in the catalogue{}",
                if catalogue.is_none() {
                    " (no catalogue is installed)"
                } else {
                    ""
                }
            ))
        })?;
        let pinned = super::image::Pinned::from_entry(entry)
            .ok_or_else(|| refused(format!("the catalogue's entry for {image} isn't pinned")))?;
        return Ok(ImageRef::Catalogue {
            id: id.to_owned(),
            pinned,
        });
    }
    match image.split_once('@') {
        Some((name, digest))
            if !name.is_empty()
                && !name.starts_with('-')
                && !name.chars().any(|c| c.is_whitespace() || c.is_control())
                && super::image::is_digest(digest) =>
        {
            Ok(ImageRef::Pinned(image.to_owned()))
        }
        _ => Err(refused(format!(
            "the service image {image} is neither a catalogue image nor pinned by digest"
        ))),
    }
}

/// The pack engine of a catalogue image ID (`mysql-8.4` → `mysql`).
pub fn engine_of(id: &str) -> Option<&'static str> {
    let (engine, _) = id.rsplit_once('-')?;
    ["mysql", "mariadb", "postgresql", "redis"]
        .into_iter()
        .find(|e| *e == engine)
}

/// For the database engines: the variable that takes the password, and those that mean the
/// pipeline manages credentials itself.
fn password_vars(engine: &str) -> Option<(&'static str, &'static [&'static str])> {
    match engine {
        "mysql" => Some((
            "MYSQL_ROOT_PASSWORD",
            &[
                "MYSQL_ROOT_PASSWORD",
                "MYSQL_ROOT_PASSWORD_FILE",
                "MYSQL_ALLOW_EMPTY_PASSWORD",
                "MYSQL_RANDOM_ROOT_PASSWORD",
            ],
        )),
        "mariadb" => Some((
            "MARIADB_ROOT_PASSWORD",
            &[
                "MARIADB_ROOT_PASSWORD",
                "MARIADB_ROOT_PASSWORD_FILE",
                "MARIADB_ALLOW_EMPTY_ROOT_PASSWORD",
                "MARIADB_RANDOM_ROOT_PASSWORD",
                "MYSQL_ROOT_PASSWORD",
                "MYSQL_ALLOW_EMPTY_PASSWORD",
            ],
        )),
        "postgresql" => Some((
            "POSTGRES_PASSWORD",
            &[
                "POSTGRES_PASSWORD",
                "POSTGRES_PASSWORD_FILE",
                "POSTGRES_HOST_AUTH_METHOD",
            ],
        )),
        _ => None,
    }
}

/// A throw-away password: 32 lowercase hex digits (no URL or shell escaping needed).
pub fn password() -> Result<String, RpcError> {
    let mut b = [0u8; 16];
    crate::ipc::secret::os_random(&mut b).map_err(|e| {
        RpcError::veltrix(
            "ENGINE_INTERNAL",
            format!("no OS randomness for a service password: {}", e.kind()),
            json!({}),
        )
    })?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// `scheme://user@<service>:port/db` with `:password` after the user; `None` when the URL
/// isn't for `service` or already has a password.
pub fn url_with_password(url: &str, service: &str, password: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let (userinfo, after) = rest.split_once('@')?;
    if userinfo.is_empty() || userinfo.contains(':') || userinfo.contains('/') {
        return None;
    }
    let host = after.split(['/', ':', '?']).next().unwrap_or_default();
    (host == service).then(|| format!("{scheme}://{userinfo}:{password}@{after}"))
}

/// One service, ready to start.
#[derive(Debug, Clone)]
pub struct Planned {
    pub name: String,
    pub image: ImageRef,
    /// The pipeline's env, with a generated password where the engine sets one.
    pub env: BTreeMap<String, SecretString>,
    /// The pack's health check and start period, for catalogue services with a pack.
    pub health: Option<(Vec<String>, Duration)>,
}

/// What a stage's services need.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub services: Vec<Planned>,
    /// For the stage: `DB_PASSWORD`, and a `DATABASE_URL` with the password, as env secrets.
    pub stage: Vec<Released>,
}

fn duration(s: &str) -> Duration {
    // The packs write `10s`, `60s`, `2m`.
    let (n, unit) = s.split_at(s.len().saturating_sub(1));
    let n: u64 = n.parse().unwrap_or(30);
    match unit {
        "m" => Duration::from_secs(n * 60),
        "h" => Duration::from_secs(n * 3600),
        _ => Duration::from_secs(n),
    }
}

/// Plans `requested` for a stage whose own env is `stage_env`: resolves images, generates
/// throw-away passwords, and registers each with `protect` (masking) before returning it.
pub fn plan(
    requested: &[Requested],
    catalogue: Option<&Value>,
    stage_env: &BTreeMap<String, String>,
    protect: &(dyn Fn(&str, &SecretString) -> bool + Send + Sync),
) -> Result<Plan, RpcError> {
    let mut out = Plan::default();
    for r in requested {
        if out.services.iter().any(|s| s.name == r.name) {
            return Err(refused(format!("two services are named {}", r.name)));
        }
        let image = resolve_image(&r.image, catalogue)?;
        let def: Option<ServiceDef> = match &image {
            ImageRef::Catalogue { id, .. } => engine_of(id).and_then(service_def),
            ImageRef::Pinned(_) => None,
        };
        let mut env: BTreeMap<String, SecretString> = r
            .env
            .iter()
            .map(|(k, v)| (k.clone(), SecretString::from(v.clone())))
            .collect();
        if let Some(d) = &def
            && let Some((var, managed)) = password_vars(&d.engine)
            && !managed.iter().any(|m| r.env.contains_key(*m))
        {
            let p = SecretString::from(password()?);
            protect(
                &format!("{}_PASSWORD", r.name.to_ascii_uppercase().replace('-', "_")),
                &p,
            );
            env.insert(var.to_owned(), p.clone());
            if !out.stage.iter().any(|s| s.name == "DB_PASSWORD") {
                out.stage.push(Released {
                    name: "DB_PASSWORD".into(),
                    version: 1,
                    value: p.clone(),
                    as_file: false,
                });
            }
            if let Some(url) = stage_env.get("DATABASE_URL")
                && let Some(with) = url_with_password(url, &r.name, p.expose_secret())
                && !out.stage.iter().any(|s| s.name == "DATABASE_URL")
            {
                out.stage.push(Released {
                    name: "DATABASE_URL".into(),
                    version: 1,
                    value: SecretString::from(with),
                    as_file: false,
                });
            }
        }
        out.services.push(Planned {
            name: r.name.clone(),
            image,
            env,
            health: def.map(|d| (d.healthcheck, duration(&d.start_period))),
        });
    }
    Ok(out)
}

/// Services started for one stage, to [`stop`] afterwards.
#[derive(Debug, Clone, Default)]
pub struct Started {
    pub containers: Vec<String>,
}

/// The container name of service `name` in `labels`' run.
pub fn container_name(labels: &Labels, name: &str) -> String {
    let run = uuid_string(&labels.run.unwrap_or(labels.job));
    format!("veltrix-{run}-svc-{name}")
}

/// Pulls `reference` (`<name>@sha256:…`, outside the catalogue) for `platform` unless the
/// runtime has it.
pub async fn pull_pinned(
    docker: &Docker,
    reference: &str,
    platform: &str,
    token: &CancelToken,
    log: &(dyn Fn(&str) + Send + Sync),
) -> Result<(), RpcError> {
    if docker
        .inspect_image(
            reference,
            None::<bollard::query_parameters::InspectImageOptions>,
        )
        .await
        .is_err()
    {
        log(&format!("pulling {reference}"));
        let mut s = docker.create_image(
            Some(bollard::query_parameters::CreateImageOptions {
                from_image: Some(reference.to_owned()),
                platform: platform.to_owned(),
                ..Default::default()
            }),
            None,
            None,
        );
        while let Some(r) = s.next().await {
            token.checkpoint()?;
            r.map_err(|e| {
                RpcError::veltrix(
                    "RUNTIME_IMAGE_PULL_FAILED",
                    format!("{reference} couldn't be pulled: {e}"),
                    json!({}),
                )
            })?;
        }
    }
    Ok(())
}

/// Pulls (or finds) a service's image; the ID or reference to run.
async fn image_for(
    docker: &Docker,
    image: &ImageRef,
    platform: &str,
    token: &CancelToken,
    log: &(dyn Fn(&str) + Send + Sync),
) -> Result<String, RpcError> {
    match image {
        ImageRef::Catalogue { pinned, .. } => {
            Ok(super::image::ensure(docker, pinned, platform, token, log)
                .await?
                .image_id)
        }
        ImageRef::Pinned(reference) => {
            pull_pinned(docker, reference, platform, token, log).await?;
            Ok(reference.clone())
        }
    }
}

/// Starts `plan`'s services on the run's internal network (`networks`, with the run's
/// resolver `dns` if any), waits until each is healthy, and returns them. On any failure or a
/// cancel, the ones started are removed first.
#[allow(clippy::too_many_arguments)]
pub async fn start(
    docker: &Docker,
    host: &Host,
    worktrees: &Path,
    plan: &Plan,
    networks: &RunNetworks,
    dns: Option<&str>,
    labels: &Labels,
    platform: &str,
    token: &CancelToken,
    log: &(dyn Fn(&str) + Send + Sync),
) -> Result<Started, RpcError> {
    let mut started = Started::default();
    let result = start_all(
        docker,
        host,
        worktrees,
        plan,
        networks,
        dns,
        labels,
        platform,
        token,
        log,
        &mut started,
    )
    .await;
    if let Err(e) = result {
        stop(docker, &started).await;
        return Err(e);
    }
    Ok(started)
}

#[allow(clippy::too_many_arguments)]
async fn start_all(
    docker: &Docker,
    host: &Host,
    worktrees: &Path,
    plan: &Plan,
    networks: &RunNetworks,
    dns: Option<&str>,
    labels: &Labels,
    platform: &str,
    token: &CancelToken,
    log: &(dyn Fn(&str) + Send + Sync),
    started: &mut Started,
) -> Result<(), RpcError> {
    for s in &plan.services {
        token.checkpoint()?;
        let image = image_for(docker, &s.image, platform, token, log).await?;
        let user = image_user(docker, &image).await?;
        let profile = profile(JobType::Service, None, user.as_deref(), host);
        let spec = profile.spec(
            Job {
                image: image.clone(),
                cmd: Vec::new(),
                env: s
                    .env
                    .iter()
                    .map(|(k, v)| format!("{k}={}", v.expose_secret()))
                    .collect(),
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
        validate(&spec, worktrees, host)?;
        let mut body = create_body(&spec, host);
        // The image's own command and user (see the module docs).
        body.cmd = None;
        body.user = None;
        if let Some((test, start_period)) = &s.health {
            body.healthcheck = Some(HealthConfig {
                test: Some(test.clone()),
                interval: Some(INTERVAL.as_nanos() as i64),
                timeout: Some(CHECK_TIMEOUT.as_nanos() as i64),
                retries: Some(3),
                start_period: Some(start_period.as_nanos() as i64),
                start_interval: Some(Duration::from_secs(1).as_nanos() as i64),
            });
        }
        body.networking_config = Some(NetworkingConfig {
            endpoints_config: Some(HashMap::from([(
                networks.internal.clone(),
                EndpointSettings {
                    aliases: Some(vec![s.name.clone()]),
                    ..Default::default()
                },
            )])),
        });
        let name = container_name(labels, &s.name);
        let _ = docker
            .remove_container(
                &name,
                Some(RemoveContainerOptions {
                    force: true,
                    ..Default::default()
                }),
            )
            .await;
        docker
            .create_container(
                Some(CreateContainerOptions {
                    name: Some(name.clone()),
                    ..Default::default()
                }),
                body,
            )
            .await
            .map_err(runtime_error)?;
        started.containers.push(name.clone());
        docker
            .start_container(&name, None)
            .await
            .map_err(runtime_error)?;
        log(&format!(
            "started the service {} ({})",
            s.name,
            match &s.image {
                ImageRef::Catalogue { id, .. } => format!("catalogue:{id}"),
                ImageRef::Pinned(r) => r.clone(),
            }
        ));
    }
    for (s, name) in plan.services.iter().zip(&started.containers) {
        wait(docker, s, name, token).await?;
        log(&format!("the service {} is ready", s.name));
    }
    Ok(())
}

/// Waits for `name` to be healthy (or just running, without a health check).
async fn wait(
    docker: &Docker,
    service: &Planned,
    name: &str,
    token: &CancelToken,
) -> Result<(), RpcError> {
    let limit = service
        .health
        .as_ref()
        .map_or(Duration::from_secs(30), |(_, p)| *p)
        + HEALTH_GRACE;
    let deadline = Instant::now() + limit;
    loop {
        if let Some(reason) = token.reason() {
            return Err(RpcError::from(Cancelled { reason }));
        }
        let state = docker
            .inspect_container(
                name,
                None::<bollard::query_parameters::InspectContainerOptions>,
            )
            .await
            .map_err(runtime_error)?
            .state
            .unwrap_or_default();
        let running = state.running == Some(true);
        let health = state.health.and_then(|h| h.status).map(|s| s.to_string());
        match (running, service.health.is_some(), health.as_deref()) {
            (false, _, _) => {
                return Err(unhealthy(docker, service, name, "it stopped").await);
            }
            (true, false, _) | (true, true, Some("healthy")) => return Ok(()),
            (true, true, Some("unhealthy")) => {
                return Err(unhealthy(docker, service, name, "its health check failed").await);
            }
            _ => {}
        }
        if Instant::now() >= deadline {
            return Err(unhealthy(
                docker,
                service,
                name,
                &format!("it wasn't healthy after {} s", limit.as_secs()),
            )
            .await);
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

async fn unhealthy(docker: &Docker, service: &Planned, name: &str, why: &str) -> RpcError {
    let mut tail = Vec::new();
    let mut logs = docker.logs(
        name,
        Some(LogsOptions {
            stdout: true,
            stderr: true,
            tail: LOG_TAIL.to_owned(),
            ..Default::default()
        }),
    );
    while let Some(Ok(chunk)) = logs.next().await {
        tail.extend(
            String::from_utf8_lossy(&chunk.into_bytes())
                .lines()
                .map(str::to_owned),
        );
    }
    RpcError::veltrix(
        "RUNTIME_SERVICE_UNHEALTHY",
        format!("the service {} didn't start: {why}", service.name),
        json!({ "service": service.name, "log": tail }),
    )
}

/// Removes the services' containers.
pub async fn stop(docker: &Docker, started: &Started) {
    for name in &started.containers {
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
}

#[cfg(test)]
mod tests;
