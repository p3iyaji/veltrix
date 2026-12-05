//! Runtime capability check, `runtime.check` (Engine Spec §10.2, §11.2; E08-02).
//!
//! A job that tries what VELTRIX needs from the container runtime and reports each item as
//! `passed`, `failed`, `not_run` or `info`, with guidance for the UI:
//!
//! | Capability | How | Required |
//! |---|---|---|
//! | `api_version` | `/version` ≥ 1.41 | yes |
//! | `architecture` | `/info` | informational |
//! | `image_pull` | pull the probe image by digest, platform digest verified (E08-04) | yes |
//! | `networks_internal` | create and remove a network with `Internal: true` | yes |
//! | `volumes` | create and remove a named volume | yes |
//! | `resource_limits` | run a container with `Memory` and `NanoCpus` | yes |
//! | `bind_mount` | a container reads a file under `<data>/worktrees` | yes |
//! | `dns_isolation` | `nslookup example.com` on a fresh internal network: any answer leaks | for test steps |
//! | `dns_containment` | when it leaks: the same lookup through a refusing CoreDNS (E08-09) | for test steps |
//! | `save_load` | export the probe image and load it back | yes |
//! | `build` | build a 1-line Dockerfile with the runtime's CLI | yes |
//! | `buildkit` | `docker buildx version`, or `podman build --help` lists `--secret` | no |
//! | `cross_platform` | build for the other architecture (amd64 ⇄ arm64) | when a target differs |
//!
//! **Probe image** (owner decision 2026-12-02): `busybox` 1.37.0 pinned by its index digest,
//! until the catalogue (E12/E13) supplies images. If it can't be pulled, the checks that need
//! it are `not_run`, never `passed`.
//!
//! **Cache** (owner decision 2026-12-02): the report is stored in the global setting
//! [`CACHE_KEY`], per runtime identity (product, version, API version), for the last
//! [`CACHE_ENTRIES`] identities. At start-up the engine runs the check when the runtime in use
//! has no cached report, so the DNS self-test runs again whenever the runtime or its version
//! changes. `runtime.check` runs it on demand.
//!
//! Everything the check creates carries the label `dev.veltrix.probe` and is removed.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use bollard::Docker;
use bollard::models::{ContainerCreateBody, HostConfig, NetworkCreateRequest, VolumeCreateRequest};
use bollard::query_parameters::{
    CreateContainerOptions, ImportImageOptions, LogsOptions, RemoveContainerOptions,
    RemoveImageOptions, WaitContainerOptions,
};
use futures_util::StreamExt;
use serde_json::{Map, Value, json};

use super::{Info, RuntimeState};
use crate::cancel::{CancelToken, Cancelled};
use crate::db::{Database, DbError};
use crate::idempotency::now_millis;
use crate::instance::rfc3339_utc_millis;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::uuid_v7;
use crate::joblogs::Stream;
use crate::jobs::{JobContext, JobFuture, JobRunner, Resource, Submission};

/// The probe image: `busybox:1.37.0` by its multi-architecture index digest.
pub const PROBE_IMAGE: &str = "docker.io/library/busybox@sha256:a7dbc319b1438115a207e11930dc4bb3e643dcb3ec0bdd694bb36cd8fad289ec";
/// The probe image's manifest for each platform in that index.
pub const PROBE_PLATFORMS: [(&str, &str); 2] = [
    (
        "linux/amd64",
        "sha256:66a6306db78bf2dbf3487f293aa8d6990d8e506fdffab9cc43fe422becf886e4",
    ),
    (
        "linux/arm64",
        "sha256:d82c2ab94640ded77cf76514ce6a84870761105058a4a9e51b05a8a79be97a6c",
    ),
];

/// [`PROBE_IMAGE`] as a pinned image.
pub fn probe_image() -> super::image::Pinned {
    let (repo, index) = PROBE_IMAGE.split_once('@').unwrap_or((PROBE_IMAGE, ""));
    super::image::Pinned {
        repo: repo.to_owned(),
        index_digest: index.to_owned(),
        platforms: PROBE_PLATFORMS
            .iter()
            .map(|(p, d)| ((*p).to_owned(), (*d).to_owned()))
            .collect(),
    }
}

/// In a debug build, `VELTRIX_TEST_NO_RUNTIME_CHECK=1` stops the automatic check at start-up,
/// so integration tests' engines don't pull images and run containers in the background.
/// Release builds ignore it.
pub const TEST_NO_AUTO_CHECK_ENV: &str = "VELTRIX_TEST_NO_RUNTIME_CHECK";

/// Whether start-up may run the check by itself.
pub fn auto_check_enabled() -> bool {
    !(cfg!(debug_assertions) && std::env::var(TEST_NO_AUTO_CHECK_ENV).as_deref() == Ok("1"))
}

/// The job kind.
pub const KIND: &str = "runtime.check";
/// The global setting holding cached reports.
pub const CACHE_KEY: &str = "runtime.capabilities";
/// Runtime identities kept in the cache.
pub const CACHE_ENTRIES: usize = 5;
/// The label on everything the check creates.
pub const LABEL: &str = "dev.veltrix.probe";
/// Longest one step may take (a pull or a build on a slow connection).
const STEP_TIMEOUT: Duration = Duration::from_secs(180);
/// Largest probe-image export kept in memory for the round trip.
const EXPORT_LIMIT: usize = 64 * 1024 * 1024;

/// One capability's result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capability {
    pub id: &'static str,
    /// `yes`, `no`, `tests` (test steps need it), `cross_target` (needed when a target
    /// server's architecture differs) or `info`.
    pub required: &'static str,
    /// `passed`, `failed`, `not_run` or `info`.
    pub status: &'static str,
    pub detail: String,
    /// What the UI suggests when it isn't `passed`.
    pub guidance: Option<&'static str>,
}

impl Capability {
    fn json(&self) -> Value {
        let mut v = json!({
            "id": self.id,
            "required": self.required,
            "status": self.status,
            "detail": self.detail,
        });
        if let Some(g) = self.guidance {
            v["guidance"] = json!(g);
        }
        v
    }
}

/// The identity a report is cached under.
pub fn identity(info: &Info) -> String {
    format!("{}|{}|{}", info.product, info.version, info.api_version)
}

/// The other architecture, for the cross-platform build.
/// The probe image for one platform, by that platform's manifest digest. The cross-platform
/// build starts from it, not from the index: Podman points a name at the platform it last
/// pulled, so building another platform from [`PROBE_IMAGE`] left the index reference on a
/// foreign-architecture image, and the next container run from it failed (`Exec format
/// error`; Podman 4.9, Ubuntu CI).
fn probe_for(platform: &str) -> String {
    let repo = PROBE_IMAGE.split_once('@').map_or(PROBE_IMAGE, |(r, _)| r);
    match PROBE_PLATFORMS.iter().find(|(p, _)| *p == platform) {
        Some((_, digest)) => format!("{repo}@{digest}"),
        None => PROBE_IMAGE.to_owned(),
    }
}

fn other_arch(arch: &str) -> &'static str {
    match arch {
        "aarch64" | "arm64" => "amd64",
        _ => "arm64",
    }
}

/// The CLI the runtime's builds use (§10.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliKind {
    Docker,
    Podman,
}

impl CliKind {
    pub fn for_product(product: &str) -> Self {
        if product.to_ascii_lowercase().contains("podman") {
            Self::Podman
        } else {
            Self::Docker
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Docker => "docker",
            Self::Podman => "podman",
        }
    }
}

/// Finds the CLI: `PATH`, then where installers put it (Finder-launched apps lack them).
pub fn find_cli(kind: CliKind) -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        format!("{}.exe", kind.name())
    } else {
        kind.name().to_owned()
    };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if cfg!(target_os = "macos") {
        dirs.extend(
            [
                "/usr/local/bin",
                "/opt/homebrew/bin",
                "/Applications/Docker.app/Contents/Resources/bin",
                "/opt/podman/bin",
            ]
            .map(PathBuf::from),
        );
    }
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramW6432"] {
            if let Some(p) = std::env::var_os(var) {
                let p = PathBuf::from(p);
                dirs.push(p.join(r"Docker\Docker\resources\bin"));
                dirs.push(p.join(r"RedHat\Podman"));
            }
        }
    }
    dirs.into_iter()
        .filter(|d| d.is_absolute())
        .map(|d| d.join(&exe))
        .find(|p| p.is_file())
}

/// What a check run needs.
pub struct Probe<'a> {
    pub docker: &'a Docker,
    pub info: &'a Info,
    /// The endpoint, for the CLI.
    pub endpoint: &'a str,
    /// `<data>`: the bind-mount check uses `<data>/worktrees`.
    pub data: &'a Path,
    pub token: &'a CancelToken,
    pub log: &'a (dyn Fn(&str, &str) + Send + Sync),
    /// This install's label (E06-05), so the orphan sweep can clear what a crash left.
    pub install: &'a str,
}

impl std::fmt::Debug for Probe<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Probe")
            .field("endpoint", &self.endpoint)
            .finish_non_exhaustive()
    }
}

/// A container's exit code and combined output.
struct Ran {
    code: i64,
    output: String,
}

impl Probe<'_> {
    /// The labels of everything the check creates.
    fn labels(&self) -> std::collections::HashMap<String, String> {
        [
            (LABEL.to_owned(), "1".to_owned()),
            (
                super::container::LABEL_INSTALL.to_owned(),
                self.install.to_owned(),
            ),
        ]
        .into()
    }

    fn step(&self, id: &str, line: &str) {
        (self.log)(id, line);
    }

    fn cancelled(&self) -> Result<(), Cancelled> {
        self.token.checkpoint()
    }

    /// Runs `cmd` in the probe image and removes the container.
    async fn run(&self, name: &str, cmd: &[&str], host: HostConfig) -> Result<Ran, String> {
        let body = ContainerCreateBody {
            image: Some(PROBE_IMAGE.into()),
            cmd: Some(cmd.iter().map(|c| (*c).to_owned()).collect()),
            labels: Some(self.labels()),
            network_disabled: Some(host.network_mode.is_none()),
            host_config: Some(host),
            ..Default::default()
        };
        let options = CreateContainerOptions {
            name: Some(name.to_owned()),
            ..Default::default()
        };
        self.docker
            .create_container(Some(options), body)
            .await
            .map_err(|e| e.to_string())?;
        let ran = async {
            self.docker
                .start_container(name, None)
                .await
                .map_err(|e| e.to_string())?;
            let code = match self
                .docker
                .wait_container(name, None::<WaitContainerOptions>)
                .next()
                .await
            {
                Some(Ok(w)) => w.status_code,
                // bollard reports a non-zero exit as an error carrying the code.
                Some(Err(bollard::errors::Error::DockerContainerWaitError { code, .. })) => code,
                Some(Err(e)) => return Err(e.to_string()),
                None => return Err("the container's exit wasn't reported".into()),
            };
            let mut logs = self.docker.logs(
                name,
                Some(LogsOptions {
                    stdout: true,
                    stderr: true,
                    ..Default::default()
                }),
            );
            let mut output = String::new();
            while let Some(Ok(chunk)) = logs.next().await {
                output.push_str(&chunk.to_string());
                if output.len() > 64 * 1024 {
                    break;
                }
            }
            Ok(Ran { code, output })
        };
        let result = tokio::time::timeout(STEP_TIMEOUT, ran)
            .await
            .unwrap_or_else(|_| Err("the container didn't finish in time".into()));
        let _ = self
            .docker
            .remove_container(
                name,
                Some(RemoveContainerOptions {
                    force: true,
                    v: true,
                    ..Default::default()
                }),
            )
            .await;
        result
    }

    /// `nslookup example.com` in a container with `host`'s network settings, again (after a
    /// pause) while no DNS server replies, up to [`DNS_ATTEMPTS`] times.
    async fn lookup(&self, name: &str, host: &HostConfig) -> Result<Ran, String> {
        let mut attempt = 1;
        loop {
            let ran = self
                .run(
                    &format!("{name}-{attempt}"),
                    &["nslookup", "example.com"],
                    host.clone(),
                )
                .await?;
            if nslookup_replied(ran.code, &ran.output) || attempt >= DNS_ATTEMPTS {
                return Ok(ran);
            }
            self.step(
                "dns_isolation",
                &format!(
                    "no DNS server replied yet ({}); trying again",
                    last_line(&ran.output)
                ),
            );
            tokio::time::sleep(Duration::from_secs(2)).await;
            attempt += 1;
        }
    }

    /// Starts a refusing resolver on a fresh internal network and repeats the lookup through
    /// it (E08-09): `passed` when it stops the leak.
    async fn dns_containment(&self, short: &str) -> Capability {
        let fail = |status: &'static str, detail: String, guidance: &'static str| {
            cap("dns_containment", "tests", status, detail, Some(guidance))
        };
        let platform = super::image::platform(&self.info.os, &self.info.arch);
        let log = |line: &str| self.step("dns_containment", line);
        let pulled = tokio::time::timeout(
            STEP_TIMEOUT,
            super::image::ensure(
                self.docker,
                &super::dns::coredns_image(),
                &platform,
                self.token,
                &log,
            ),
        )
        .await;
        match pulled {
            Ok(Ok(_)) => {}
            Ok(Err(e)) => return fail("not_run", e.message, "check_network"),
            Err(_) => {
                return fail(
                    "not_run",
                    "the pull didn't finish in time".into(),
                    "check_network",
                );
            }
        }
        let net = format!("veltrix-probe-dnsfb-{short}");
        if let Err(e) = self.internal_network(&net).await {
            return fail("not_run", e, "update_runtime");
        }
        let resolver = super::dns::start_resolver(
            self.docker,
            &net,
            &format!("veltrix-probe-dnsfb-{short}-dns"),
            self.labels(),
        )
        .await;
        let result = match &resolver {
            Err(e) => fail("failed", e.clone(), "dns_fallback"),
            Ok(r) => {
                let host = HostConfig {
                    network_mode: Some(net.clone()),
                    dns: Some(vec![r.ip.clone()]),
                    ..Default::default()
                };
                match self
                    .lookup(&format!("veltrix-probe-dnsfb-{short}-probe"), &host)
                    .await
                {
                    Ok(ran) if nslookup_answered(ran.code, &ran.output) => fail(
                        "failed",
                        "external names still resolve through VELTRIX's DNS server".into(),
                        "dns_fallback",
                    ),
                    Ok(ran) if nslookup_replied(ran.code, &ran.output) => cap(
                        "dns_containment",
                        "tests",
                        "passed",
                        format!(
                            "VELTRIX's refusing DNS server stops the leak ({})",
                            last_line(&ran.output)
                        ),
                        None,
                    ),
                    Ok(ran) => fail(
                        "not_run",
                        format!("no DNS server replied ({})", last_line(&ran.output)),
                        "update_runtime",
                    ),
                    Err(e) => fail("not_run", e, "update_runtime"),
                }
            }
        };
        if let Ok(r) = &resolver {
            super::dns::stop_resolver(self.docker, r).await;
        }
        let _ = self.docker.remove_network(&net).await;
        result
    }

    /// Pulls the probe image by digest and verifies the platform digest (E08-04).
    async fn pull(&self) -> Result<(), String> {
        let platform = super::image::platform(&self.info.os, &self.info.arch);
        let log = |line: &str| self.step("image_pull", line);
        let image = probe_image();
        let ensured = super::image::ensure(self.docker, &image, &platform, self.token, &log);
        match tokio::time::timeout(STEP_TIMEOUT, ensured).await {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(e)) => Err(e.message),
            Err(_) => Err("the pull didn't finish in time".into()),
        }
    }

    async fn internal_network(&self, name: &str) -> Result<(), String> {
        self.docker
            .create_network(NetworkCreateRequest {
                name: name.to_owned(),
                internal: Some(true),
                labels: Some(self.labels()),
                ..Default::default()
            })
            .await
            .map(drop)
            .map_err(|e| e.to_string())
    }

    async fn save_load(&self) -> Result<usize, String> {
        let mut export = self.docker.export_image(
            PROBE_IMAGE,
            None::<bollard::query_parameters::ExportImageOptions>,
        );
        let mut tar: Vec<u8> = Vec::new();
        while let Some(chunk) = export.next().await {
            tar.extend_from_slice(&chunk.map_err(|e| e.to_string())?);
            if tar.len() > EXPORT_LIMIT {
                return Err("the probe image export was unexpectedly large".into());
            }
        }
        let size = tar.len();
        let mut load = self.docker.import_image(
            ImportImageOptions {
                quiet: true,
                ..Default::default()
            },
            bollard::body_full(tar.into()),
            None,
        );
        while let Some(r) = load.next().await {
            r.map_err(|e| e.to_string())?;
        }
        Ok(size)
    }

    /// Runs the runtime's CLI against this endpoint; returns its exit status and output.
    async fn cli(
        &self,
        cli: &Path,
        kind: CliKind,
        args: &[&str],
    ) -> Result<(bool, String), String> {
        let mut cmd = tokio::process::Command::new(cli);
        if kind == CliKind::Podman {
            cmd.arg("--remote").env("CONTAINER_HOST", self.endpoint);
        } else {
            cmd.env("DOCKER_HOST", self.endpoint)
                .env_remove("DOCKER_CONTEXT")
                .env_remove("DOCKER_TLS_VERIFY")
                .env_remove("DOCKER_CERT_PATH");
        }
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let out = tokio::time::timeout(STEP_TIMEOUT, cmd.output())
            .await
            .map_err(|_| "it didn't finish in time".to_owned())?
            .map_err(|e| format!("it couldn't start: {}", e.kind()))?;
        let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&out.stderr));
        Ok((out.status.success(), text))
    }

    /// Builds `FROM <probe>\nRUN true` (optionally for `platform`) and removes the image.
    async fn build(
        &self,
        cli: &Path,
        kind: CliKind,
        dir: &Path,
        tag: &str,
        platform: Option<&str>,
    ) -> Result<(), String> {
        let dir_s = dir.to_string_lossy().into_owned();
        let mut args = vec!["build", "--tag", tag];
        if let Some(p) = platform {
            args.extend(["--platform", p]);
        }
        args.push(&dir_s);
        let (ok, out) = self.cli(cli, kind, &args).await?;
        let _ = self
            .docker
            .remove_image(
                tag,
                Some(RemoveImageOptions {
                    force: true,
                    ..Default::default()
                }),
                None,
            )
            .await;
        if ok { Ok(()) } else { Err(last_line(&out)) }
    }
}

/// The last non-empty line of `text`, for a detail message.
fn last_line(text: &str) -> String {
    text.lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("no output")
        .chars()
        .take(300)
        .collect()
}

/// Whether busybox `nslookup` output shows an answer (the runtime forwards lookups).
pub fn nslookup_answered(code: i64, output: &str) -> bool {
    code == 0 && output.lines().any(|l| l.trim_start().starts_with("Name:"))
}

/// Whether a DNS server replied at all (an answer, or a refusal such as `SERVFAIL`), as
/// opposed to a timeout. A timeout proves nothing: the runtime's resolver may not have been
/// listening yet (Podman's aardvark-dns), so the lookup is tried again.
pub fn nslookup_replied(code: i64, output: &str) -> bool {
    nslookup_answered(code, output) || output.contains("server can't find")
}

/// Lookups the DNS self-tests try before giving up on a silent resolver.
pub(crate) const DNS_ATTEMPTS: u32 = 4;

fn cap(
    id: &'static str,
    required: &'static str,
    status: &'static str,
    detail: impl Into<String>,
    guidance: Option<&'static str>,
) -> Capability {
    Capability {
        id,
        required,
        status,
        detail: detail.into(),
        guidance,
    }
}

fn outcome(
    id: &'static str,
    required: &'static str,
    r: Result<String, String>,
    guidance: &'static str,
) -> Capability {
    match r {
        Ok(d) => cap(id, required, "passed", d, None),
        Err(e) => cap(id, required, "failed", e, Some(guidance)),
    }
}

/// Runs every check. Only a cancel stops it early.
pub async fn run(p: &Probe<'_>) -> Result<Vec<Capability>, Cancelled> {
    let mut caps = Vec::new();
    let suffix = uuid_v7().unwrap_or_else(|_| format!("{}", now_millis()));
    let suffix = suffix.replace('-', "");
    let short = &suffix[suffix.len().saturating_sub(12)..];

    // API version.
    let api_ok = super::api_supported(&p.info.api_version);
    caps.push(cap(
        "api_version",
        "yes",
        if api_ok { "passed" } else { "failed" },
        format!("API {}", p.info.api_version),
        (!api_ok).then_some("update_runtime"),
    ));

    // Architecture.
    let arch = match p.docker.info().await {
        Ok(i) => i.architecture.unwrap_or_default(),
        Err(_) => String::new(),
    };
    caps.push(cap(
        "architecture",
        "info",
        "info",
        if arch.is_empty() {
            p.info.arch.clone()
        } else {
            arch.clone()
        },
        None,
    ));
    p.cancelled()?;

    // Probe image.
    p.step("image_pull", &format!("pulling {PROBE_IMAGE}"));
    let pulled = p.pull().await;
    let have_image = pulled.is_ok();
    caps.push(outcome(
        "image_pull",
        "yes",
        pulled.map(|()| "probe image pulled, index and platform digests verified".to_owned()),
        "check_network",
    ));
    p.cancelled()?;

    // Internal networks.
    let net = format!("veltrix-probe-{short}");
    p.step("networks_internal", "creating an internal network");
    let r = match p.internal_network(&net).await {
        Ok(()) => p
            .docker
            .remove_network(&net)
            .await
            .map(|()| "created and removed".to_owned())
            .map_err(|e| e.to_string()),
        Err(e) => Err(e),
    };
    caps.push(outcome("networks_internal", "yes", r, "update_runtime"));

    // Volumes.
    let vol = format!("veltrix-probe-{short}");
    p.step("volumes", "creating a named volume");
    let r = match p
        .docker
        .create_volume(VolumeCreateRequest {
            name: Some(vol.clone()),
            labels: Some(p.labels()),
            ..Default::default()
        })
        .await
    {
        Ok(_) => p
            .docker
            .remove_volume(&vol, None::<bollard::query_parameters::RemoveVolumeOptions>)
            .await
            .map(|()| "created and removed".to_owned())
            .map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    caps.push(outcome("volumes", "yes", r, "update_runtime"));
    p.cancelled()?;

    let no_image = |id: &'static str, required: &'static str| {
        cap(
            id,
            required,
            "not_run",
            "the probe image couldn't be pulled",
            Some("check_network"),
        )
    };

    // Resource limits.
    if have_image {
        p.step(
            "resource_limits",
            "running a container with memory and CPU limits",
        );
        let host = HostConfig {
            memory: Some(64 * 1024 * 1024),
            nano_cpus: Some(500_000_000),
            ..Default::default()
        };
        let r = match p
            .run(&format!("veltrix-probe-limits-{short}"), &["true"], host)
            .await
        {
            Ok(r) if r.code == 0 => Ok("64 MiB, 0.5 CPU".to_owned()),
            Ok(r) => Err(format!("exit {}: {}", r.code, last_line(&r.output))),
            Err(e) => Err(e),
        };
        caps.push(outcome("resource_limits", "yes", r, "enable_cgroups"));
    } else {
        caps.push(no_image("resource_limits", "yes"));
    }
    p.cancelled()?;

    // Bind mount of <data>/worktrees.
    if have_image {
        p.step(
            "bind_mount",
            "reading a file under the worktrees folder from a container",
        );
        let dir = p.data.join("worktrees").join(format!(".probe-{short}"));
        let r = bind_mount(p, &dir, short).await;
        let _ = std::fs::remove_dir_all(&dir);
        caps.push(outcome("bind_mount", "yes", r, "share_data_folder"));
    } else {
        caps.push(no_image("bind_mount", "yes"));
    }
    p.cancelled()?;

    // DNS isolation (S9).
    if have_image {
        p.step(
            "dns_isolation",
            "looking up example.com on a fresh internal network",
        );
        let net = format!("veltrix-probe-dns-{short}");
        let r = match p.internal_network(&net).await {
            Err(e) => cap(
                "dns_isolation",
                "tests",
                "not_run",
                e,
                Some("update_runtime"),
            ),
            Ok(()) => {
                let host = HostConfig {
                    network_mode: Some(net.clone()),
                    ..Default::default()
                };
                let ran = p.lookup(&format!("veltrix-probe-dns-{short}"), &host).await;
                let _ = p.docker.remove_network(&net).await;
                match ran {
                    Ok(r) if nslookup_answered(r.code, &r.output) => cap(
                        "dns_isolation",
                        "tests",
                        "failed",
                        format!(
                            "an internal network resolved an external name ({})",
                            last_line(&r.output)
                        ),
                        Some("dns_fallback"),
                    ),
                    Ok(r) if nslookup_replied(r.code, &r.output) => cap(
                        "dns_isolation",
                        "tests",
                        "passed",
                        format!(
                            "external names don't resolve on internal networks ({})",
                            last_line(&r.output)
                        ),
                        None,
                    ),
                    Ok(r) => cap(
                        "dns_isolation",
                        "tests",
                        "not_run",
                        format!(
                            "no DNS server replied on the internal network ({})",
                            last_line(&r.output)
                        ),
                        Some("update_runtime"),
                    ),
                    Err(e) => cap(
                        "dns_isolation",
                        "tests",
                        "not_run",
                        e,
                        Some("update_runtime"),
                    ),
                }
            }
        };
        let leaks = r.status == "failed";
        let tried = r.status != "not_run";
        caps.push(r);
        p.cancelled()?;
        // The fallback, right away when it leaks (E08-09).
        caps.push(if leaks {
            p.step(
                "dns_containment",
                "trying VELTRIX's refusing DNS server on a fresh internal network",
            );
            p.dns_containment(short).await
        } else if tried {
            cap(
                "dns_containment",
                "tests",
                "info",
                "not needed: internal networks don't leak",
                None,
            )
        } else {
            cap(
                "dns_containment",
                "tests",
                "not_run",
                "the DNS isolation check didn't run",
                Some("update_runtime"),
            )
        });
    } else {
        caps.push(no_image("dns_isolation", "tests"));
        caps.push(no_image("dns_containment", "tests"));
    }
    p.cancelled()?;

    // save / load.
    if have_image {
        p.step("save_load", "exporting the probe image and loading it back");
        let r = p
            .save_load()
            .await
            .map(|n| format!("{} KiB round trip", n / 1024));
        caps.push(outcome("save_load", "yes", r, "update_runtime"));
    } else {
        caps.push(no_image("save_load", "yes"));
    }
    p.cancelled()?;

    // Builds, through the runtime's CLI.
    let kind = CliKind::for_product(&p.info.product);
    let cli = find_cli(kind);
    let buildkit = match &cli {
        None => cap(
            "buildkit",
            "no",
            "not_run",
            format!("the {} command wasn't found", kind.name()),
            Some("install_cli"),
        ),
        Some(c) => {
            let r = match kind {
                CliKind::Docker => p.cli(c, kind, &["buildx", "version"]).await,
                CliKind::Podman => p.cli(c, kind, &["build", "--help"]).await,
            };
            let ok = match (&r, kind) {
                (Ok((ok, _)), CliKind::Docker) => *ok,
                (Ok((ok, out)), CliKind::Podman) => *ok && out.contains("--secret"),
                _ => false,
            };
            if ok {
                cap("buildkit", "no", "passed", "build secrets available", None)
            } else {
                cap(
                    "buildkit",
                    "no",
                    "failed",
                    "without BuildKit, build secrets are disabled",
                    Some("install_buildx"),
                )
            }
        }
    };
    let (build, cross) = match (&cli, have_image) {
        (None, _) => (
            cap(
                "build",
                "yes",
                "not_run",
                format!("the {} command wasn't found", kind.name()),
                Some("install_cli"),
            ),
            cap(
                "cross_platform",
                "cross_target",
                "not_run",
                format!("the {} command wasn't found", kind.name()),
                Some("install_cli"),
            ),
        ),
        (Some(_), false) => (
            no_image("build", "yes"),
            no_image("cross_platform", "cross_target"),
        ),
        (Some(c), true) => {
            let dir = p.data.join(format!("probe-build-{short}"));
            let made = std::fs::create_dir_all(&dir).and_then(|()| {
                std::fs::write(
                    dir.join("Dockerfile"),
                    format!("FROM {PROBE_IMAGE}\nRUN true\n"),
                )
            });
            let out = match made {
                Err(e) => {
                    let m = format!("can't write the test build: {}", e.kind());
                    (
                        cap("build", "yes", "not_run", &m, None),
                        cap("cross_platform", "cross_target", "not_run", m, None),
                    )
                }
                Ok(()) => {
                    p.step("build", "building a 1-line Dockerfile");
                    let tag = format!("veltrix-probe:{short}");
                    let b = p.build(c, kind, &dir, &tag, None).await;
                    p.cancelled()?;
                    let other = other_arch(if arch.is_empty() { &p.info.arch } else { &arch });
                    let platform = format!("linux/{other}");
                    p.step("cross_platform", &format!("building for {platform}"));
                    let x = match std::fs::write(
                        dir.join("Dockerfile"),
                        format!("FROM {}\nRUN true\n", probe_for(&platform)),
                    ) {
                        Err(e) => Err(format!("can't write the test build: {}", e.kind())),
                        Ok(()) => {
                            p.build(
                                c,
                                kind,
                                &dir,
                                &format!("veltrix-probe:{short}-x"),
                                Some(&platform),
                            )
                            .await
                        }
                    };
                    (
                        outcome(
                            "build",
                            "yes",
                            b.map(|()| "built".to_owned()),
                            "update_runtime",
                        ),
                        outcome(
                            "cross_platform",
                            "cross_target",
                            x.map(|()| format!("built for {platform}")),
                            "enable_emulation",
                        ),
                    )
                }
            };
            let _ = std::fs::remove_dir_all(&dir);
            out
        }
    };
    caps.extend([build, buildkit, cross]);
    Ok(caps)
}

async fn bind_mount(p: &Probe<'_>, dir: &Path, token: &str) -> Result<String, String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("can't write the probe file: {}", e.kind()))?;
    std::fs::write(dir.join("probe.txt"), token)
        .map_err(|e| format!("can't write the probe file: {}", e.kind()))?;
    let host = HostConfig {
        binds: Some(vec![format!("{}:/probe:ro", dir.display())]),
        ..Default::default()
    };
    match p
        .run(
            &format!("veltrix-probe-bind-{token}"),
            &["cat", "/probe/probe.txt"],
            host,
        )
        .await
    {
        Ok(r) if r.code == 0 && r.output.contains(token) => {
            Ok("the worktrees folder is visible to containers".into())
        }
        Ok(r) => Err(format!(
            "a container couldn't read the worktrees folder: {}",
            last_line(&r.output)
        )),
        Err(e) => Err(e),
    }
}

/// Whether every required capability passed (test steps also need `dns_isolation`).
pub fn usable(caps: &[Capability]) -> bool {
    caps.iter()
        .filter(|c| c.required == "yes")
        .all(|c| c.status == "passed")
}

/// The report: what ran against which runtime, and when.
pub fn report(info: &Info, caps: &[Capability]) -> Value {
    json!({
        "runtime": {
            "product": info.product,
            "version": info.version,
            "api_version": info.api_version,
        },
        "checked_at": rfc3339_utc_millis(now_millis()),
        "usable": usable(caps),
        "capabilities": caps.iter().map(Capability::json).collect::<Vec<_>>(),
    })
}

fn report_identity(r: &Value) -> String {
    let rt = &r["runtime"];
    format!(
        "{}|{}|{}",
        rt["product"].as_str().unwrap_or_default(),
        rt["version"].as_str().unwrap_or_default(),
        rt["api_version"].as_str().unwrap_or_default()
    )
}

/// The cached report for `identity`, if any.
pub async fn cached(database: &Database, identity: &str) -> Result<Option<Value>, DbError> {
    let id = identity.to_owned();
    Ok(load(database)
        .await?
        .into_iter()
        .find(|r| report_identity(r) == id))
}

async fn load(database: &Database) -> Result<Vec<Value>, DbError> {
    database
        .read(|c| {
            use rusqlite::OptionalExtension;
            let v: Option<String> = c
                .query_row(
                    "SELECT value FROM settings WHERE scope = 'global' AND key = ?1",
                    [CACHE_KEY],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(v.and_then(|v| serde_json::from_str::<Value>(&v).ok())
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default())
        })
        .await
}

/// Stores `report` first, replacing one for the same runtime, keeping [`CACHE_ENTRIES`].
pub async fn store(database: &Database, report: Value) -> Result<(), DbError> {
    let mut all = load(database).await?;
    let id = report_identity(&report);
    all.retain(|r| report_identity(r) != id);
    all.insert(0, report);
    all.truncate(CACHE_ENTRIES);
    let value = Value::Array(all).to_string();
    database
        .write(move |tx| {
            tx.execute(
                "INSERT INTO settings (scope, key, value, updated_at)
                 VALUES ('global', ?1, ?2, ?3)
                 ON CONFLICT (scope, key) DO UPDATE SET
                   value = excluded.value, updated_at = excluded.updated_at",
                rusqlite::params![CACHE_KEY, value, rfc3339_utc_millis(now_millis())],
            )
            .map(drop)
        })
        .await
}

/// Runs `runtime.check` jobs.
#[derive(Debug)]
pub struct CheckRunner {
    pub runtime: Arc<RuntimeState>,
    pub database: Arc<Database>,
    pub data: PathBuf,
    /// This install's label (E06-05).
    pub install: String,
}

impl JobRunner for CheckRunner {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn resources(&self, _job: &Submission) -> Vec<Resource> {
        vec![Resource::ContainerSteps]
    }

    fn timeout(&self) -> Duration {
        Duration::from_secs(15 * 60)
    }

    fn run(&self, ctx: JobContext) -> JobFuture {
        let (runtime, database, data, install) = (
            Arc::clone(&self.runtime),
            Arc::clone(&self.database),
            self.data.clone(),
            self.install.clone(),
        );
        Box::pin(async move {
            let Some((docker, info, endpoint)) = runtime.selected() else {
                return Err(RpcError::veltrix(
                    "RUNTIME_NOT_FOUND",
                    "no container runtime is in use",
                    json!({}),
                ));
            };
            let log_ctx = ctx.clone();
            let log = move |step: &str, line: &str| {
                log_ctx.log(Stream::System, Some(step), line);
            };
            let probe = Probe {
                docker: &docker,
                info: &info,
                endpoint: &endpoint,
                data: &data,
                token: &ctx.token,
                log: &log,
                install: &install,
            };
            let caps = run(&probe).await.map_err(RpcError::from)?;
            for c in &caps {
                ctx.log(
                    Stream::System,
                    Some(c.id),
                    &format!("{}: {} ({})", c.id, c.status, c.detail),
                );
            }
            let report = report(&info, &caps);
            if let Err(e) = store(&database, report.clone()).await {
                tracing::warn!(error = %e, "can't cache the runtime check");
            }
            Ok(report)
        })
    }
}

/// Submits a `runtime.check` job with a new ID.
pub fn submission() -> Result<Submission, RpcError> {
    let id = crate::ipc::secret::uuid_v7_bytes()
        .map_err(|e| RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({})))?;
    Ok(Submission::new(id, KIND, Map::new()))
}

#[cfg(test)]
mod tests;
