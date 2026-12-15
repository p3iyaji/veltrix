//! Hardened job containers (Engine Spec §11.1, §11.2, §8.4; ADR-009; E08-03).
//!
//! Every job container is created from a [`Spec`] that [`validate`] has accepted, with the
//! baseline profile of §11.1 applied by [`host_config`]:
//!
//! - never privileged; `CapDrop: ALL`, `CapAdd` only from [`EXTRA_CAPS`] (dependency installs as
//!   root, §11.2); `no-new-privileges`; seccomp and AppArmor left at the runtime's defaults;
//! - PID limit 2,048; memory 4 GiB by default, at most 75 % of the runtime's memory; CPU half
//!   the runtime's CPUs by default; `/tmp` a 1 GiB `tmpfs`;
//! - mounts only from the run's worktree (bind, under `<data>/worktrees`) and engine volumes
//!   (`veltrix-…`). A runtime socket or pipe is **refused** wherever it appears
//!   (`RUNTIME_PROFILE_REFUSED`), and so is any other host path;
//! - networks: none, the run's internal network, or the run's egress network. Egress
//!   containers map `host.docker.internal` and `gateway.docker.internal` to `127.0.0.1`, so
//!   those names don't reach the desktop's own services (S9; the numeric gateway is AR-09);
//! - labels `dev.veltrix.job`, `dev.veltrix.run`, `dev.veltrix.project` (§8.4);
//! - on **native Linux** (Docker Engine, rootful Podman) the container runs as the host user's
//!   UID:GID with `HOME=/tmp`, whatever user the image names, so files it writes into the
//!   worktree stay the user's (S6). Rootless Podman and VM-based runtimes keep the image's user.
//!
//! [`run`] starts a container, streams its output, and registers it as a stop target for the
//! job's cancel token (E06-03): `stop` with a 10 s grace, then `kill`. [`RuntimeLeftovers`] is
//! the restart-recovery hook (E06-04): resources labelled with an interrupted job are stopped
//! and removed, once a runtime is known.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bollard::Docker;
use bollard::models::{
    ContainerCreateBody, HostConfig, Mount as DockerMount, MountType, NetworkCreateRequest,
};
use bollard::query_parameters::{
    CreateContainerOptions, KillContainerOptions, ListContainersOptions, ListNetworksOptions,
    ListVolumesOptions, LogsOptions, RemoveContainerOptions, StopContainerOptions,
    WaitContainerOptions,
};
use futures_util::StreamExt;
use serde_json::json;

use super::RuntimeState;
use crate::cancel::{CancelToken, Cancelled, Stop, StopFuture};
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::uuid_string;
use crate::jobs::Leftovers;

/// The job a resource belongs to.
pub const LABEL_JOB: &str = "dev.veltrix.job";
/// The pipeline run.
pub const LABEL_RUN: &str = "dev.veltrix.run";
/// The project.
pub const LABEL_PROJECT: &str = "dev.veltrix.project";
/// The VELTRIX install that made it (hashed `install_id`, E06-05): on a shared runtime, an
/// engine only ever cleans up its own resources.
pub const LABEL_INSTALL: &str = "dev.veltrix.install";
/// Capabilities a job type may add back (§11.2: dependency installs in root images).
pub const EXTRA_CAPS: &[&str] = &["CHOWN", "DAC_OVERRIDE", "FOWNER", "SETUID", "SETGID"];
pub const PIDS_LIMIT: i64 = 2048;
pub const DEFAULT_MEMORY: i64 = 4 * 1024 * 1024 * 1024;
/// `/tmp` in every container.
pub const TMP_OPTIONS: &str = "rw,nosuid,nodev,size=1g";
/// Grace between `stop` and `kill`.
pub const STOP_GRACE: Duration = Duration::from_secs(10);
/// Names egress containers must not use to reach the desktop (§11.2).
pub const HOST_ALIASES: &[&str] = &[
    "host.docker.internal:127.0.0.1",
    "gateway.docker.internal:127.0.0.1",
];

/// Where a job container's network goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Network {
    /// No network at all (lint, static analysis).
    None,
    /// The run's internal network: its services, no internet (tests).
    Internal(String),
    /// The run's egress network (installs, audits).
    Egress(String),
}

/// What a mount comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A folder of the run's worktree, bind-mounted.
    Worktree(PathBuf),
    /// An engine volume (`veltrix-…`): the run's dependency volume or a cache.
    Volume(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mount {
    pub source: Source,
    /// Absolute path in the container.
    pub target: String,
    pub read_only: bool,
}

/// The §8.4 labels, plus this install's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Labels {
    /// [`install_label`].
    pub install: String,
    pub job: [u8; 16],
    pub run: Option<[u8; 16]>,
    pub project: Option<[u8; 16]>,
}

impl Labels {
    pub fn map(&self) -> HashMap<String, String> {
        let mut m = HashMap::from([
            (LABEL_INSTALL.to_owned(), self.install.clone()),
            (LABEL_JOB.to_owned(), uuid_string(&self.job)),
        ]);
        if let Some(r) = self.run {
            m.insert(LABEL_RUN.to_owned(), uuid_string(&r));
        }
        if let Some(p) = self.project {
            m.insert(LABEL_PROJECT.to_owned(), uuid_string(&p));
        }
        m
    }
}

/// One job container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    /// By digest (§11.3).
    pub image: String,
    pub cmd: Vec<String>,
    /// `NAME=value`.
    pub env: Vec<String>,
    pub workdir: Option<String>,
    pub mounts: Vec<Mount>,
    pub network: Network,
    /// From [`EXTRA_CAPS`] only.
    pub extra_caps: Vec<String>,
    /// Bytes; default [`DEFAULT_MEMORY`].
    pub memory: Option<i64>,
    /// Billionths of a CPU; default half the runtime's CPUs.
    pub nano_cpus: Option<i64>,
    pub labels: Labels,
    /// The run network's refusing resolver (E08-09), on runtimes whose internal networks
    /// leak DNS.
    pub dns: Option<String>,
}

/// What the runtime offers, for limits and the user rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    /// Bytes of memory the runtime (or its VM) has.
    pub memory_total: i64,
    pub ncpu: i64,
    /// Docker Engine or rootful Podman on this Linux machine: containers run as the user.
    pub native_linux: bool,
    /// The engine's UID and GID (Unix).
    pub uid_gid: Option<(u32, u32)>,
    /// Podman machine (Podman in a VM on macOS or Windows): run workspaces default to the copy
    /// into a volume (E08-10; owner decision 2026-12-03).
    pub podman_machine: bool,
}

impl Host {
    /// Asks the runtime (`/info`).
    pub async fn of(docker: &Docker, product: &str) -> Result<Self, RpcError> {
        let info = docker.info().await.map_err(runtime_error)?;
        let rootless = info
            .security_options
            .unwrap_or_default()
            .iter()
            .any(|o| o.contains("name=rootless"));
        let native_linux = cfg!(target_os = "linux")
            && info.os_type.as_deref() == Some("linux")
            && !product.to_ascii_lowercase().contains("desktop")
            && !rootless;
        Ok(Self {
            memory_total: info.mem_total.unwrap_or(0),
            ncpu: info.ncpu.unwrap_or(1).max(1),
            native_linux,
            uid_gid: user_ids(),
            podman_machine: is_podman_machine(product),
        })
    }

    /// 75 % of the runtime's memory.
    pub fn memory_cap(&self) -> i64 {
        self.memory_total / 4 * 3
    }
}

/// Podman off Linux always runs in a VM (Podman machine). Rootless Podman on Linux has no VM.
fn is_podman_machine(product: &str) -> bool {
    !cfg!(target_os = "linux") && product.to_ascii_lowercase().contains("podman")
}

#[cfg(unix)]
#[allow(unsafe_code)]
fn user_ids() -> Option<(u32, u32)> {
    // SAFETY: getuid and getgid can't fail and touch no memory.
    Some(unsafe { (libc::getuid(), libc::getgid()) })
}

#[cfg(not(unix))]
fn user_ids() -> Option<(u32, u32)> {
    None
}

pub(crate) fn runtime_error(e: bollard::errors::Error) -> RpcError {
    RpcError::veltrix(
        "RUNTIME_CAPABILITY_MISSING",
        format!("the container runtime refused: {e}"),
        json!({}),
    )
}

/// `RUNTIME_PROFILE_REFUSED`.
fn refused(why: String) -> RpcError {
    RpcError::veltrix("RUNTIME_PROFILE_REFUSED", why, json!({}))
}

/// Whether `path` names a container runtime's socket or pipe: refused in every mount.
pub fn is_runtime_socket(path: &str) -> bool {
    let p = path.replace('\\', "/").to_ascii_lowercase();
    let p = p.trim_end_matches('/');
    let name = p.rsplit('/').next().unwrap_or_default();
    // A socket file, the Windows pipe namespace, or a folder that holds runtime sockets.
    name.ends_with(".sock")
        || p.starts_with("//./pipe")
        || p.starts_with("npipe:")
        || ["docker_engine", "podman-machine-default"].contains(&name)
        || ["/var/run", "/run"].contains(&p)
        || [
            "/var/run/docker",
            "/run/docker",
            "/run/podman",
            "/var/run/podman",
            "/run/containerd",
        ]
        .iter()
        .any(|d| p == *d || p.starts_with(&format!("{d}/")))
}

fn valid_target(t: &str) -> bool {
    t.starts_with('/') && t != "/" && !t.split('/').any(|c| c == ".." || c == ".")
}

/// Checks `spec` against the baseline profile. `worktrees` is `<data>/worktrees`.
pub fn validate(spec: &Spec, worktrees: &Path, host: &Host) -> Result<(), RpcError> {
    if spec.image.is_empty() {
        return Err(refused("a job container needs an image".into()));
    }
    let root = std::fs::canonicalize(worktrees).unwrap_or_else(|_| worktrees.to_path_buf());
    for m in &spec.mounts {
        if !valid_target(&m.target) {
            return Err(refused(format!(
                "{:?} isn't an absolute path in the container",
                m.target
            )));
        }
        if is_runtime_socket(&m.target) {
            return Err(refused(format!(
                "mounting a container runtime's socket ({}) is never allowed: it would give \
                 the job control of the runtime",
                m.target
            )));
        }
        match &m.source {
            Source::Worktree(p) => {
                let shown = p.display().to_string();
                if is_runtime_socket(&shown) {
                    return Err(refused(format!(
                        "mounting a container runtime's socket ({shown}) is never allowed: it \
                         would give the job control of the runtime"
                    )));
                }
                let real = std::fs::canonicalize(p)
                    .map_err(|_| refused(format!("{shown} doesn't exist")))?;
                if !real.starts_with(&root) || real == root {
                    return Err(refused(format!(
                        "{shown} isn't inside a run's worktree; jobs can only mount their own \
                         worktree"
                    )));
                }
            }
            Source::Volume(v) => {
                if is_runtime_socket(v) || !v.starts_with("veltrix-") {
                    return Err(refused(format!(
                        "volume {v:?} isn't one the engine made for this run"
                    )));
                }
            }
        }
    }
    for c in &spec.extra_caps {
        if !EXTRA_CAPS.contains(&c.as_str()) {
            return Err(refused(format!(
                "capability {c} isn't allowed for job containers"
            )));
        }
    }
    if let Some(m) = spec.memory
        && (m <= 0 || (host.memory_total > 0 && m > host.memory_cap()))
    {
        return Err(refused(format!(
            "a memory limit of {} MiB is more than 75 % of the runtime's memory",
            m / (1024 * 1024)
        )));
    }
    if let Some(n) = spec.nano_cpus
        && (n <= 0 || n > host.ncpu * 1_000_000_000)
    {
        return Err(refused("the CPU limit is more than the runtime has".into()));
    }
    for e in &spec.env {
        if !e.contains('=') || e.starts_with('=') {
            return Err(refused(format!("{e:?} isn't NAME=value")));
        }
    }
    Ok(())
}

/// The baseline profile for `spec` on `host`.
pub fn host_config(spec: &Spec, host: &Host) -> HostConfig {
    let mounts = spec
        .mounts
        .iter()
        .map(|m| {
            let (typ, source) = match &m.source {
                Source::Worktree(p) => (MountType::BIND, p.display().to_string()),
                Source::Volume(v) => (MountType::VOLUME, v.clone()),
            };
            DockerMount {
                target: Some(m.target.clone()),
                source: Some(source),
                typ: Some(typ),
                read_only: Some(m.read_only),
                ..Default::default()
            }
        })
        .collect();
    let memory = spec
        .memory
        .unwrap_or(DEFAULT_MEMORY)
        .min(if host.memory_total > 0 {
            host.memory_cap()
        } else {
            i64::MAX
        });
    let (network_mode, extra_hosts) = match &spec.network {
        Network::None => ("none".to_owned(), None),
        Network::Internal(n) => (n.clone(), None),
        Network::Egress(n) => (
            n.clone(),
            Some(HOST_ALIASES.iter().map(|s| (*s).to_owned()).collect()),
        ),
    };
    HostConfig {
        privileged: Some(false),
        cap_drop: Some(vec!["ALL".into()]),
        cap_add: (!spec.extra_caps.is_empty()).then(|| spec.extra_caps.clone()),
        security_opt: Some(vec!["no-new-privileges:true".into()]),
        pids_limit: Some(PIDS_LIMIT),
        memory: Some(memory),
        nano_cpus: Some(
            spec.nano_cpus
                .unwrap_or(host.ncpu * 1_000_000_000 / 2)
                .max(1),
        ),
        tmpfs: Some(HashMap::from([("/tmp".to_owned(), TMP_OPTIONS.to_owned())])),
        mounts: Some(mounts),
        network_mode: Some(network_mode),
        extra_hosts,
        dns: spec.dns.clone().map(|d| vec![d]),
        init: Some(true),
        ..Default::default()
    }
}

/// The create request: image, command, labels, and the user rule.
pub fn create_body(spec: &Spec, host: &Host) -> ContainerCreateBody {
    let mut env = spec.env.clone();
    let user = match (host.native_linux, host.uid_gid) {
        (true, Some((uid, gid))) => {
            env.retain(|e| !e.starts_with("HOME="));
            env.push("HOME=/tmp".into());
            Some(format!("{uid}:{gid}"))
        }
        _ => None,
    };
    ContainerCreateBody {
        image: Some(spec.image.clone()),
        cmd: Some(spec.cmd.clone()),
        env: Some(env),
        working_dir: spec.workdir.clone(),
        user,
        labels: Some(spec.labels.map()),
        network_disabled: Some(spec.network == Network::None),
        host_config: Some(host_config(spec, host)),
        ..Default::default()
    }
}

/// A running job container, as a cancel's stop target.
#[derive(Debug, Clone)]
pub struct JobContainer {
    docker: Docker,
    pub name: String,
}

impl Stop for JobContainer {
    fn stop(&self) -> StopFuture<'_> {
        Box::pin(async move {
            let _ = self
                .docker
                .stop_container(
                    &self.name,
                    Some(StopContainerOptions {
                        t: Some(STOP_GRACE.as_secs() as i32),
                        ..Default::default()
                    }),
                )
                .await;
        })
    }

    fn kill(&self) -> StopFuture<'_> {
        Box::pin(async move {
            let _ = self
                .docker
                .kill_container(&self.name, None::<KillContainerOptions>)
                .await;
        })
    }
}

/// How a container run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exit {
    Code(i64),
    Cancelled(Cancelled),
}

/// Validates, creates and runs `spec` as `name`, passing each output line to `output`
/// (`true` for standard error), and removes the container. A cancel of `token` stops it
/// (§4.8): `stop`, then `kill` after [`STOP_GRACE`].
pub async fn run(
    docker: &Docker,
    spec: &Spec,
    host: &Host,
    worktrees: &Path,
    name: &str,
    token: &CancelToken,
    output: &(dyn Fn(bool, &str) + Send + Sync),
) -> Result<Exit, RpcError> {
    run_with_secrets(docker, spec, host, worktrees, name, &[], token, output).await
}

/// [`run`], releasing `secrets` to the container (Engine Spec §12.1; E18-04): a `tmpfs` at
/// `/run/secrets`, the command behind [`crate::secrets::WRAPPER`], and, once the container
/// runs, each value written in through `exec` and its standard input, as the container's
/// user. Values never appear in the container's configuration, its command or on disk. The
/// caller has registered them for masking already ([`crate::secrets::release`]).
#[allow(clippy::too_many_arguments)]
pub async fn run_with_secrets(
    docker: &Docker,
    spec: &Spec,
    host: &Host,
    worktrees: &Path,
    name: &str,
    secrets: &[crate::secrets::Released],
    token: &CancelToken,
    output: &(dyn Fn(bool, &str) + Send + Sync),
) -> Result<Exit, RpcError> {
    validate(spec, worktrees, host)?;
    for s in secrets {
        if !crate::secrets::valid_name(&s.name) {
            return Err(refused(format!("{:?} isn't a secret name", s.name)));
        }
    }
    if let Some(reason) = token.reason() {
        return Ok(Exit::Cancelled(Cancelled { reason }));
    }
    let mut body = create_body(spec, host);
    if !secrets.is_empty() {
        let mut cmd = vec![
            "sh".to_owned(),
            "-c".to_owned(),
            crate::secrets::WRAPPER.to_owned(),
            "veltrix-secrets".to_owned(),
        ];
        cmd.extend(spec.cmd.iter().cloned());
        body.cmd = Some(cmd);
        if let Some(hc) = body.host_config.as_mut() {
            hc.tmpfs.get_or_insert_with(HashMap::new).insert(
                crate::secrets::MOUNT.to_owned(),
                crate::secrets::TMPFS_OPTIONS.to_owned(),
            );
        }
    }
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
    let target = Arc::new(JobContainer {
        docker: docker.clone(),
        name: name.to_owned(),
    });
    let guard = token.stop_on_cancel(target, STOP_GRACE);
    let result = async {
        docker
            .start_container(name, None)
            .await
            .map_err(runtime_error)?;
        deliver(docker, name, secrets).await?;
        let mut logs = docker.logs(
            name,
            Some(LogsOptions {
                follow: true,
                stdout: true,
                stderr: true,
                ..Default::default()
            }),
        );
        let mut pending = [String::new(), String::new()];
        while let Some(Ok(chunk)) = logs.next().await {
            let (err, bytes) = match chunk {
                bollard::container::LogOutput::StdErr { message } => (true, message),
                bollard::container::LogOutput::StdOut { message }
                | bollard::container::LogOutput::Console { message } => (false, message),
                bollard::container::LogOutput::StdIn { .. } => continue,
            };
            let buf = &mut pending[usize::from(err)];
            buf.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(i) = buf.find('\n') {
                let line: String = buf.drain(..=i).collect();
                output(err, line.trim_end_matches(['\n', '\r']));
            }
        }
        for (i, rest) in pending.iter().enumerate() {
            if !rest.is_empty() {
                output(i == 1, rest);
            }
        }
        match docker
            .wait_container(name, None::<WaitContainerOptions>)
            .next()
            .await
        {
            Some(Ok(w)) => Ok(w.status_code),
            Some(Err(bollard::errors::Error::DockerContainerWaitError { code, .. })) => Ok(code),
            Some(Err(e)) => Err(runtime_error(e)),
            None => Err(runtime_error(bollard::errors::Error::DockerStreamError {
                error: "the container's exit wasn't reported".into(),
            })),
        }
    }
    .await;
    drop(guard);
    let _ = docker
        .remove_container(
            name,
            Some(RemoveContainerOptions {
                force: true,
                // The image's anonymous volumes (a `VOLUME` in its Dockerfile) go with it;
                // named volumes (caches, the run's dependency volumes) never do.
                v: true,
                ..Default::default()
            }),
        )
        .await;
    if let Some(reason) = token.reason() {
        return Ok(Exit::Cancelled(Cancelled { reason }));
    }
    result.map(Exit::Code)
}

/// Writes each secret into the running container's `/run/secrets`, then the `ready` file the
/// wrapper waits for. Each value goes through an `exec`'s standard input (`umask 077`, then
/// mode 0400); the path is the only argument. A failed write stops the container's start.
async fn deliver(
    docker: &Docker,
    name: &str,
    secrets: &[crate::secrets::Released],
) -> Result<(), RpcError> {
    use secrecy::ExposeSecret;
    if secrets.is_empty() {
        return Ok(());
    }
    const WRITE: &str = "umask 077; mkdir -p \"${1%/*}\" && cat > \"$1\" && chmod 400 \"$1\"";
    for s in secrets {
        let path = if s.as_file {
            format!("{}/{}", crate::secrets::MOUNT, s.name)
        } else {
            format!("{}/env/{}", crate::secrets::STAGING, s.name)
        };
        exec(
            docker,
            name,
            &["sh", "-c", WRITE, "sh", &path],
            Some(s.value.expose_secret().as_bytes()),
        )
        .await
        .map_err(|why| failed_delivery(&s.name, &why))?;
    }
    let ready = format!("{}/ready", crate::secrets::STAGING);
    exec(
        docker,
        name,
        &[
            "sh",
            "-c",
            "umask 077; mkdir -p \"${1%/*}\" && : > \"$1\"",
            "sh",
            &ready,
        ],
        None,
    )
    .await
    .map_err(|why| failed_delivery("ready", &why))
}

fn failed_delivery(what: &str, why: &str) -> RpcError {
    RpcError::veltrix(
        "RUNTIME_CAPABILITY_MISSING",
        format!("the secret {what} couldn't be given to the job container: {why}"),
        json!({}),
    )
}

/// Runs `cmd` in the container as its user, feeding `stdin` if given; Ok when it exits 0.
async fn exec(
    docker: &Docker,
    container: &str,
    cmd: &[&str],
    stdin: Option<&[u8]>,
) -> Result<(), String> {
    use bollard::exec::{CreateExecOptions, StartExecOptions, StartExecResults};
    use tokio::io::AsyncWriteExt;
    let created = docker
        .create_exec(
            container,
            CreateExecOptions {
                cmd: Some(cmd.iter().map(|c| (*c).to_owned()).collect()),
                attach_stdin: Some(stdin.is_some()),
                attach_stdout: Some(true),
                attach_stderr: Some(true),
                ..Default::default()
            },
        )
        .await
        .map_err(|e| e.to_string())?;
    match docker
        .start_exec(&created.id, Some(StartExecOptions::default()))
        .await
        .map_err(|e| e.to_string())?
    {
        StartExecResults::Attached {
            mut output,
            mut input,
        } => {
            if let Some(bytes) = stdin {
                input
                    .write_all(bytes)
                    .await
                    .map_err(|e| e.kind().to_string())?;
                input.shutdown().await.map_err(|e| e.kind().to_string())?;
            }
            drop(input);
            // Only the exit code matters; the output is drained and dropped (it never holds
            // the value: the value goes to a file).
            while output.next().await.is_some() {}
        }
        StartExecResults::Detached => {}
    }
    for _ in 0..100 {
        let inspect = docker
            .inspect_exec(&created.id)
            .await
            .map_err(|e| e.to_string())?;
        if inspect.running != Some(true) {
            return match inspect.exit_code {
                Some(0) => Ok(()),
                code => Err(format!("exit {}", code.unwrap_or(-1))),
            };
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err("it didn't finish".into())
}

/// A run's networks (§11.2): `internal` (no internet) and `egress`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunNetworks {
    pub internal: String,
    pub egress: String,
}

/// Creates the run's two networks, labelled with the run.
pub async fn create_run_networks(
    docker: &Docker,
    labels: &Labels,
) -> Result<RunNetworks, RpcError> {
    let run = uuid_string(&labels.run.unwrap_or(labels.job));
    let nets = RunNetworks {
        internal: format!("veltrix-{run}-internal"),
        egress: format!("veltrix-{run}-egress"),
    };
    for (name, internal) in [(&nets.internal, true), (&nets.egress, false)] {
        docker
            .create_network(NetworkCreateRequest {
                name: name.clone(),
                internal: Some(internal),
                labels: Some(labels.map()),
                ..Default::default()
            })
            .await
            .map_err(runtime_error)?;
    }
    Ok(nets)
}

/// Stops and removes every container, network and volume of this install labelled with `id`
/// as their job or run. Returns how many resources went. Other installs' and unlabelled
/// resources are never touched.
pub async fn remove_labelled(docker: &Docker, install: &str, id: [u8; 16]) -> usize {
    let id = uuid_string(&id);
    let mut removed = 0;
    for label in [LABEL_JOB, LABEL_RUN] {
        // Docker ANDs label filters.
        let filter = HashMap::from([(
            "label".to_owned(),
            vec![
                format!("{LABEL_INSTALL}={install}"),
                format!("{label}={id}"),
            ],
        )]);
        let containers = docker
            .list_containers(Some(ListContainersOptions {
                all: true,
                filters: Some(filter.clone()),
                ..Default::default()
            }))
            .await
            .unwrap_or_default();
        for c in containers {
            if let Some(cid) = c.id {
                let gone = docker
                    .remove_container(
                        &cid,
                        Some(RemoveContainerOptions {
                            force: true,
                            // With the image's anonymous volumes (a database's `VOLUME`);
                            // named volumes stay.
                            v: true,
                            ..Default::default()
                        }),
                    )
                    .await;
                removed += usize::from(gone.is_ok());
            }
        }
        let networks = docker
            .list_networks(Some(ListNetworksOptions {
                filters: Some(filter.clone()),
            }))
            .await
            .unwrap_or_default();
        for n in networks {
            if let Some(name) = n.name {
                removed += usize::from(docker.remove_network(&name).await.is_ok());
            }
        }
        let volumes = docker
            .list_volumes(Some(ListVolumesOptions {
                filters: Some(filter),
            }))
            .await
            .ok()
            .and_then(|v| v.volumes)
            .unwrap_or_default();
        for v in volumes {
            let gone = docker
                .remove_volume(
                    &v.name,
                    None::<bollard::query_parameters::RemoveVolumeOptions>,
                )
                .await;
            removed += usize::from(gone.is_ok());
        }
    }
    removed
}

/// The restart-recovery hook (E06-04): interrupted jobs' containers, networks and volumes are
/// removed. Recovery runs before the runtime is detected, so IDs wait in a queue until
/// [`RuntimeLeftovers::drain`] runs after detection.
#[derive(Debug)]
pub struct RuntimeLeftovers {
    runtime: Arc<RuntimeState>,
    install: String,
    pending: Mutex<Vec<[u8; 16]>>,
}

impl RuntimeLeftovers {
    pub fn new(runtime: Arc<RuntimeState>, install: String) -> Self {
        Self {
            runtime,
            install,
            pending: Mutex::new(Vec::new()),
        }
    }

    /// Clears what waited for a runtime. Returns how many resources went.
    pub async fn drain(&self) -> usize {
        let Some(docker) = self.runtime.docker() else {
            return 0;
        };
        let ids: Vec<[u8; 16]> =
            std::mem::take(&mut *self.pending.lock().unwrap_or_else(|e| e.into_inner()));
        let mut removed = 0;
        for id in ids {
            removed += remove_labelled(&docker, &self.install, id).await;
        }
        removed
    }

    /// Jobs still waiting.
    pub fn pending(&self) -> usize {
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
}

impl Leftovers for RuntimeLeftovers {
    fn clear(&self, id: [u8; 16]) -> StopFuture<'_> {
        Box::pin(async move {
            match self.runtime.docker() {
                Some(docker) => {
                    let n = remove_labelled(&docker, &self.install, id).await;
                    tracing::info!(job = %uuid_string(&id), removed = n, "leftovers removed");
                }
                None => self
                    .pending
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(id),
            }
        })
    }
}

#[cfg(test)]
mod tests;
