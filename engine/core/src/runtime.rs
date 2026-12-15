//! Container runtime detection and selection (Engine Spec §10.2, decisions E7, E8; E08-01).
//!
//! The engine talks to a Docker-compatible API (`bollard`) on a **local** endpoint: a Unix
//! socket or a Windows named pipe. Candidates, in order (§10.2):
//!
//! 1. `DOCKER_HOST`, if set;
//! 2. the active Docker CLI context (`DOCKER_CONTEXT`, else `currentContext` in
//!    `$DOCKER_CONFIG/config.json`, default `~/.docker`), unless it is `default`;
//! 3. known sockets: Docker Desktop, OrbStack, Colima, Rancher Desktop, Podman machine (asked of
//!    `podman machine inspect`), `/var/run/docker.sock`; on Linux, rootless Docker and Podman
//!    sockets too;
//! 4. on Windows, the `docker_engine` pipe, then Podman's.
//!
//! The first that answers `/_ping` and `/version` is used, unless the user chose one with
//! `runtime.select` (stored in `settings`, key [`SETTING_KEY`]). A chosen endpoint is used
//! alone: if it doesn't answer, the engine says so rather than quietly using another.
//!
//! **Local only** (owner decision 2026-12-02): `tcp://` and other remote endpoints are listed
//! as unsupported, including a `DOCKER_HOST=tcp://…`. An unencrypted daemon port gives anyone
//! who reaches it root on the host; remote and TLS daemons may come in R2.
//!
//! Detection runs in the background at start-up. Its result is the `runtime` field of
//! `engine.status` and a `runtime` event on the `engine` topic. Neither includes a path;
//! `runtime.detect` lists the candidates with their endpoints for the Settings screen.

pub mod build;
pub mod cache;
pub mod check;
pub mod container;
pub mod derived;
pub mod dns;
pub mod guide;
pub mod image;
pub mod profile;
pub mod services;
pub mod smoke;
pub mod sweep;
pub mod workspace;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::Duration;

use bollard::{ClientVersion, Docker};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::db::{Database, DbError};
use crate::idempotency::now_millis;
use crate::instance::rfc3339_utc_millis;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::hex;

/// The global setting that holds the user's choice (a `unix://` or `npipe://` URL).
pub const SETTING_KEY: &str = "runtime.endpoint";
/// How long one candidate may take to answer `/_ping` and `/version`.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(3);
/// bollard's per-request limit on the client the engine keeps. Every request goes through it,
/// including a log stream that follows a container for a whole job, so it must outlast the
/// longest job (a pipeline run: 4 h, §6.3). Operations apply their own shorter limits; a
/// probe-length limit here made container work time out on a busy runner (CI, E06-05).
pub const CLIENT_TIMEOUT: Duration = Duration::from_secs(6 * 60 * 60);
/// How long `podman machine inspect` may take.
const PODMAN_TIMEOUT: Duration = Duration::from_secs(5);

/// A local endpoint the engine can talk to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endpoint {
    /// A Unix socket, by absolute path.
    Unix(PathBuf),
    /// A Windows named pipe, by name (`docker_engine` for `\\.\pipe\docker_engine`).
    Pipe(String),
}

impl Endpoint {
    /// Parses `unix:///path` or `npipe:////./pipe/<name>` (also `npipe://./pipe/<name>`).
    /// Anything else is unsupported, with the reason.
    pub fn parse(url: &str) -> Result<Self, String> {
        if let Some(path) = url.strip_prefix("unix://") {
            // `/…` on any system (Windows' own idea of absolute differs), or the host's form.
            return if path.starts_with('/') || Path::new(path).is_absolute() {
                Ok(Self::Unix(PathBuf::from(path)))
            } else {
                Err("a unix:// endpoint needs an absolute socket path".into())
            };
        }
        if let Some(rest) = url.strip_prefix("npipe://") {
            let rest = rest.replace('\\', "/");
            let name = rest
                .strip_prefix("//./pipe/")
                .or_else(|| rest.strip_prefix("./pipe/"))
                .filter(|n| !n.is_empty() && !n.contains('/'));
            return match name {
                Some(n) => Ok(Self::Pipe(n.to_owned())),
                None => {
                    Err("an npipe:// endpoint names a local pipe: npipe:////./pipe/<name>".into())
                }
            };
        }
        let scheme = url.split("://").next().unwrap_or_default();
        Err(match scheme {
            "tcp" | "http" | "https" => "network endpoints aren't supported: an unencrypted \
                 daemon port gives anyone who can reach it control of the computer; use the \
                 runtime's local socket"
                .into(),
            "ssh" => "remote runtimes over SSH aren't supported yet".into(),
            _ => "use a unix:// socket or an npipe:// pipe".into(),
        })
    }

    /// The canonical URL.
    pub fn url(&self) -> String {
        match self {
            Self::Unix(p) => format!("unix://{}", p.display()),
            Self::Pipe(n) => format!("npipe:////./pipe/{n}"),
        }
    }
}

/// A place a runtime might be, as found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// As configured or known (shown to the user).
    pub url: String,
    /// Where it came from: `DOCKER_HOST`, `context:<name>`, a product name, or `selected`.
    pub source: String,
}

impl Candidate {
    fn new(url: impl Into<String>, source: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            source: source.into(),
        }
    }

    fn unix(path: PathBuf, source: &str) -> Self {
        Self::new(Endpoint::Unix(path).url(), source)
    }
}

/// Environment lookup, replaceable in tests.
pub type EnvLookup = Box<dyn Fn(&str) -> Option<OsString> + Send + Sync>;

/// Where to look. Tests replace the parts that touch the machine.
pub struct Search {
    pub env: EnvLookup,
    /// `std::env::consts::OS`.
    pub os: &'static str,
    /// Podman machine sockets (macOS): `None` asks `podman machine inspect`.
    pub podman_sockets: Option<Vec<PathBuf>>,
}

impl std::fmt::Debug for Search {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Search")
            .field("os", &self.os)
            .finish_non_exhaustive()
    }
}

impl Search {
    /// The real machine.
    pub fn system() -> Self {
        Self {
            env: Box::new(|k| std::env::var_os(k)),
            os: std::env::consts::OS,
            podman_sockets: None,
        }
    }

    fn var(&self, name: &str) -> Option<String> {
        (self.env)(name)
            .map(|v| v.to_string_lossy().into_owned())
            .filter(|v| !v.is_empty())
    }

    /// A variable holding an absolute path by the rules of the OS searched, not the one
    /// running (so tests can describe any machine).
    fn abs_var(&self, name: &str) -> Option<String> {
        self.var(name).filter(|v| {
            if self.os == "windows" {
                Path::new(v).is_absolute()
            } else {
                v.starts_with('/') || Path::new(v).is_absolute()
            }
        })
    }

    fn home(&self) -> Option<String> {
        if self.os == "windows" {
            self.abs_var("USERPROFILE")
        } else {
            self.abs_var("HOME")
        }
    }

    /// The Docker CLI's configuration folder.
    fn docker_config(&self) -> Option<PathBuf> {
        self.abs_var("DOCKER_CONFIG")
            .map(PathBuf::from)
            .or_else(|| self.home().map(|h| PathBuf::from(h).join(".docker")))
    }

    /// The active Docker CLI context's endpoint, unless it is `default`.
    fn context(&self) -> Option<Candidate> {
        let dir = self.docker_config()?;
        let name = self.var("DOCKER_CONTEXT").or_else(|| {
            let config = std::fs::read(dir.join("config.json")).ok()?;
            let v: Value = serde_json::from_slice(&config).ok()?;
            v.get("currentContext")?.as_str().map(str::to_owned)
        })?;
        if name.is_empty() || name == "default" {
            return None;
        }
        // The Docker CLI stores a context under the SHA-256 of its name.
        let meta = dir
            .join("contexts")
            .join("meta")
            .join(hex(&Sha256::digest(name.as_bytes())))
            .join("meta.json");
        let v: Value = serde_json::from_slice(&std::fs::read(meta).ok()?).ok()?;
        let host = v.pointer("/Endpoints/docker/Host")?.as_str()?;
        Some(Candidate::new(host, format!("context:{name}")))
    }

    /// Every candidate, in order, without duplicates.
    pub async fn candidates(&self) -> Vec<Candidate> {
        let mut list = Vec::new();
        if let Some(h) = self.var("DOCKER_HOST") {
            list.push(Candidate::new(h, "DOCKER_HOST"));
        }
        list.extend(self.context());
        let home = self.home();
        // Unix socket paths are `/`-joined: the searched OS's form.
        let in_home = |rel: &str| {
            home.as_ref()
                .map(|h| PathBuf::from(format!("{}/{rel}", h.trim_end_matches('/'))))
        };
        match self.os {
            "macos" => {
                for (rel, product) in [
                    (".docker/run/docker.sock", "Docker Desktop"),
                    (".orbstack/run/docker.sock", "OrbStack"),
                    (".colima/default/docker.sock", "Colima"),
                    (".rd/docker.sock", "Rancher Desktop"),
                ] {
                    list.extend(in_home(rel).map(|p| Candidate::unix(p, product)));
                }
                let podman = match &self.podman_sockets {
                    Some(s) => s.clone(),
                    None => podman_machine_sockets(self).await,
                };
                list.extend(podman.into_iter().map(|p| Candidate::unix(p, "Podman")));
                list.push(Candidate::unix("/var/run/docker.sock".into(), "Docker"));
            }
            "windows" => {
                list.push(Candidate::new(
                    Endpoint::Pipe("docker_engine".into()).url(),
                    "Docker",
                ));
                list.push(Candidate::new(
                    Endpoint::Pipe("podman-machine-default".into()).url(),
                    "Podman",
                ));
            }
            _ => {
                list.extend(
                    in_home(".docker/desktop/docker.sock")
                        .map(|p| Candidate::unix(p, "Docker Desktop")),
                );
                if let Some(run) = self.abs_var("XDG_RUNTIME_DIR") {
                    let run = run.trim_end_matches('/');
                    list.push(Candidate::unix(
                        format!("{run}/docker.sock").into(),
                        "Docker (rootless)",
                    ));
                    list.push(Candidate::unix(
                        format!("{run}/podman/podman.sock").into(),
                        "Podman",
                    ));
                }
                list.push(Candidate::unix("/var/run/docker.sock".into(), "Docker"));
                list.push(Candidate::unix("/run/podman/podman.sock".into(), "Podman"));
            }
        }
        dedupe(list)
    }
}

/// Removes later candidates that reach the same place: the same URL, or a socket that is a
/// symlink to an earlier one (Docker Desktop links `/var/run/docker.sock` to its own).
fn dedupe(list: Vec<Candidate>) -> Vec<Candidate> {
    let key = |c: &Candidate| match Endpoint::parse(&c.url) {
        Ok(Endpoint::Unix(p)) => std::fs::canonicalize(&p)
            .map(|p| Endpoint::Unix(p).url())
            .unwrap_or_else(|_| c.url.clone()),
        Ok(e) => e.url().to_ascii_lowercase(),
        Err(_) => c.url.clone(),
    };
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for c in list {
        let k = key(&c);
        if !seen.contains(&k) {
            seen.push(k);
            out.push(c);
        }
    }
    out
}

/// Podman machine sockets on macOS, from `podman machine inspect` (empty if Podman isn't
/// installed, or doesn't answer within [`PODMAN_TIMEOUT`]).
async fn podman_machine_sockets(search: &Search) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = search
        .var("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/opt/podman/bin"].map(PathBuf::from));
    let Some(podman) = dirs
        .into_iter()
        .filter(|d| d.is_absolute())
        .map(|d| d.join("podman"))
        .find(|p| p.is_file())
    else {
        return Vec::new();
    };
    let mut cmd = tokio::process::Command::new(podman);
    cmd.args([
        "machine",
        "inspect",
        "--format",
        "{{.ConnectionInfo.PodmanSocket.Path}}",
    ])
    .stdin(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .kill_on_drop(true);
    match tokio::time::timeout(PODMAN_TIMEOUT, cmd.output()).await {
        Ok(Ok(out)) if out.status.success() => String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::trim)
            .filter(|l| l.starts_with('/'))
            .map(PathBuf::from)
            .collect(),
        _ => Vec::new(),
    }
}

/// A runtime detection found: where (`Colima`, `DOCKER_HOST`, …) and what it reported.
pub type FoundRuntime = (String, Info);

/// What a runtime says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    /// `Docker Desktop 4.x (…)`, `Podman Engine`, … (`/version` platform or first component).
    pub product: String,
    pub version: String,
    pub api_version: String,
    pub os: String,
    pub arch: String,
}

impl Info {
    fn json(&self) -> Value {
        json!({
            "product": self.product,
            "version": self.version,
            "api_version": self.api_version,
            "os": self.os,
            "arch": self.arch,
        })
    }
}

/// What probing one candidate found.
#[derive(Debug, Clone)]
pub struct Report {
    pub candidate: Candidate,
    /// `available`, `too_old` (API older than 1.41), `unreachable` (nothing answered),
    /// `missing` (no socket file) or `unsupported` (not a local endpoint).
    pub status: &'static str,
    pub info: Option<Info>,
    pub message: Option<String>,
}

impl Report {
    fn json(&self) -> Value {
        let mut v = json!({
            "endpoint": self.candidate.url,
            "source": self.candidate.source,
            "status": self.status,
        });
        if let Some(i) = &self.info {
            v["info"] = i.json();
        }
        if let Some(m) = &self.message {
            v["message"] = json!(m);
        }
        v
    }
}

/// The API version every supported runtime speaks (§10.2: older ones are refused in E08-02).
pub const BASE_API: ClientVersion = ClientVersion {
    major_version: 1,
    minor_version: 41,
};

/// Connects to `endpoint` at API `version`, with bollard's per-request limit `timeout`
/// (nothing is sent yet).
fn connect(
    endpoint: &Endpoint,
    version: &ClientVersion,
    timeout: Duration,
) -> Result<Docker, String> {
    let secs = timeout.as_secs().max(1);
    let r = match endpoint {
        #[cfg(unix)]
        Endpoint::Unix(_) => Docker::connect_with_unix(&endpoint.url(), secs, version),
        #[cfg(windows)]
        Endpoint::Pipe(_) => Docker::connect_with_named_pipe(&endpoint.url(), secs, version),
        _ => return Err("this endpoint type isn't available on this system".into()),
    };
    r.map_err(|e| e.to_string())
}

/// Whether a runtime's API version is at least [`BASE_API`] (§10.2: older ones are refused).
pub fn api_supported(api: &str) -> bool {
    let mut parts = api.trim().splitn(2, '.').map(|p| p.parse::<usize>().ok());
    match (parts.next().flatten(), parts.next().flatten()) {
        (Some(major), Some(minor)) => {
            (major, minor) >= (BASE_API.major_version, BASE_API.minor_version)
        }
        _ => false,
    }
}

/// The API version to talk at: the runtime's, capped at the newest bollard knows. Runtimes
/// refuse requests at versions newer than theirs (Docker Desktop with API 1.56 refused 1.57).
fn agreed(server: &str) -> ClientVersion {
    let newest = bollard::API_DEFAULT_VERSION;
    let mut parts = server
        .trim()
        .splitn(2, '.')
        .map(|p| p.parse::<usize>().ok());
    match (parts.next().flatten(), parts.next().flatten()) {
        (Some(major), Some(minor))
            if (major, minor) < (newest.major_version, newest.minor_version) =>
        {
            ClientVersion {
                major_version: major,
                minor_version: minor,
            }
        }
        (Some(_), Some(_)) => ClientVersion {
            major_version: newest.major_version,
            minor_version: newest.minor_version,
        },
        _ => BASE_API,
    }
}

/// Asks the runtime at `endpoint` who it is.
pub async fn probe(endpoint: &Endpoint) -> Result<(Docker, Info), (&'static str, String)> {
    if let Endpoint::Unix(p) = endpoint
        && std::fs::symlink_metadata(p).is_err()
    {
        return Err(("missing", "no socket at this path".into()));
    }
    // Ask at the base version every runtime accepts, then talk at the agreed one.
    let base = connect(endpoint, &BASE_API, PROBE_TIMEOUT).map_err(|m| ("unreachable", m))?;
    let asked = tokio::time::timeout(PROBE_TIMEOUT, async {
        base.ping().await?;
        base.version().await
    })
    .await;
    let v = match asked {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => return Err(("unreachable", e.to_string())),
        Err(_) => return Err(("unreachable", "it didn't answer in time".into())),
    };
    // The client the engine keeps: requests may take as long as the work they do.
    let docker = connect(
        endpoint,
        &agreed(v.api_version.as_deref().unwrap_or_default()),
        CLIENT_TIMEOUT,
    )
    .map_err(|m| ("unreachable", m))?;
    let components: Vec<&str> = v
        .components
        .iter()
        .flatten()
        .map(|c| c.name.as_str())
        .collect();
    let product = product_name(v.platform.as_ref().map(|p| p.name.as_str()), &components);
    let info = Info {
        product,
        version: v.version.unwrap_or_default(),
        api_version: v.api_version.unwrap_or_default(),
        os: v.os.unwrap_or_default(),
        arch: v.arch.unwrap_or_default(),
    };
    Ok((docker, info))
}

/// The product a runtime's `/version` names: a Podman component when there is one (Podman 6
/// puts `<os>/<arch>/<distro>` in the platform name, e.g. `linux/arm64/fedora-45`), else the
/// platform name, else the first component.
fn product_name(platform: Option<&str>, components: &[&str]) -> String {
    let podman = components
        .iter()
        .find(|c| c.to_ascii_lowercase().contains("podman"));
    podman
        .copied()
        .or(platform.filter(|n| !n.is_empty()))
        .or(components.first().copied())
        .unwrap_or("Docker-compatible runtime")
        .to_owned()
}

/// The outcome of a detection.
#[derive(Debug, Clone)]
pub struct Detected {
    /// Every candidate looked at, in order.
    pub reports: Vec<Report>,
    /// The runtime in use: its report index and client.
    pub selected: Option<(usize, Docker)>,
    /// The user's choice, if any.
    pub chosen: Option<String>,
}

impl Detected {
    fn selected_report(&self) -> Option<&Report> {
        self.selected.as_ref().map(|(i, _)| &self.reports[*i])
    }

    /// `common.json#/$defs/RuntimeStatus` (no paths).
    pub fn status_json(&self) -> Value {
        match self.selected_report() {
            Some(r) => {
                let mut v = r.info.as_ref().map(Info::json).unwrap_or_else(|| json!({}));
                v["state"] = json!("ready");
                v["source"] = json!(if self.chosen.is_some() {
                    "selected"
                } else {
                    "detected"
                });
                v
            }
            // A runtime that answers but is too old is the more useful thing to report: the
            // chosen one, or else the first found.
            None => match self.reports.iter().find(|r| {
                r.status == "too_old" && (self.chosen.is_none() || r.candidate.source == "selected")
            }) {
                Some(r) => json!({
                    "state": "unavailable",
                    "code": "RUNTIME_API_TOO_OLD",
                    "message": format!(
                        "{} {}: {}",
                        r.info.as_ref().map_or("", |i| i.product.as_str()),
                        r.info.as_ref().map_or("", |i| i.version.as_str()),
                        r.message.as_deref().unwrap_or_default()
                    ),
                }),
                None => json!({
                    "state": "unavailable",
                    "code": "RUNTIME_NOT_FOUND",
                    "message": match &self.chosen {
                        Some(_) => "the container runtime chosen in Settings isn't answering",
                        None => "no container runtime is running",
                    },
                }),
            },
        }
    }

    /// `runtime.detect`'s result.
    pub fn detect_json(&self) -> Value {
        json!({
            "runtime": self.status_json(),
            "endpoint": self.selected_report().map(|r| r.candidate.url.clone()),
            "selected_endpoint": self.chosen,
            "candidates": self.reports.iter().map(Report::json).collect::<Vec<_>>(),
        })
    }
}

/// Probes the candidates. With a `chosen` endpoint, only it can be selected (it is listed
/// first, the others after it, for the Settings screen).
pub async fn detect(search: &Search, chosen: Option<&str>) -> Detected {
    let mut candidates = search.candidates().await;
    if let Some(c) = chosen {
        candidates.insert(0, Candidate::new(c, "selected"));
        candidates = dedupe(candidates);
    }
    let mut reports = Vec::new();
    let mut selected = None;
    for (i, candidate) in candidates.into_iter().enumerate() {
        let may_select = selected.is_none() && (chosen.is_none() || i == 0);
        let report = match Endpoint::parse(&candidate.url) {
            Err(m) => Report {
                candidate,
                status: "unsupported",
                info: None,
                message: Some(m),
            },
            Ok(endpoint) => match probe(&endpoint).await {
                Ok((_, info)) if !api_supported(&info.api_version) => Report {
                    candidate,
                    status: "too_old",
                    message: Some(format!(
                        "its API version {} is older than {}.{}, the oldest VELTRIX supports",
                        info.api_version, BASE_API.major_version, BASE_API.minor_version
                    )),
                    info: Some(info),
                },
                Ok((docker, info)) => {
                    if may_select {
                        selected = Some((i, docker));
                    }
                    Report {
                        candidate,
                        status: "available",
                        info: Some(info),
                        message: None,
                    }
                }
                Err((status, m)) => Report {
                    candidate,
                    status,
                    info: None,
                    message: Some(m),
                },
            },
        };
        reports.push(report);
    }
    Detected {
        reports,
        selected,
        chosen: chosen.map(str::to_owned),
    }
}

/// The user's stored choice.
pub async fn chosen(database: &Database) -> Result<Option<String>, DbError> {
    database
        .read(|c| {
            use rusqlite::OptionalExtension;
            let v: Option<String> = c
                .query_row(
                    "SELECT value FROM settings WHERE scope = 'global' AND key = ?1",
                    [SETTING_KEY],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(v.and_then(|v| serde_json::from_str::<Value>(&v).ok())
                .and_then(|v| v.as_str().map(str::to_owned)))
        })
        .await
}

/// Stores the user's choice (`None`: back to automatic detection).
pub async fn set_chosen(database: &Database, url: Option<String>) -> Result<(), DbError> {
    database
        .write(move |tx| {
            match url {
                Some(u) => tx.execute(
                    "INSERT INTO settings (scope, key, value, updated_at)
                     VALUES ('global', ?1, ?2, ?3)
                     ON CONFLICT (scope, key) DO UPDATE SET
                       value = excluded.value, updated_at = excluded.updated_at",
                    rusqlite::params![
                        SETTING_KEY,
                        json!(u).to_string(),
                        rfc3339_utc_millis(now_millis())
                    ],
                )?,
                None => tx.execute(
                    "DELETE FROM settings WHERE scope = 'global' AND key = ?1",
                    [SETTING_KEY],
                )?,
            };
            Ok(())
        })
        .await
}

/// The latest detection, shared with `engine.status` and the runtime adapter.
pub struct RuntimeState {
    detected: RwLock<Option<Detected>>,
    search: Box<dyn Fn() -> Search + Send + Sync>,
}

impl Default for RuntimeState {
    fn default() -> Self {
        Self::with_search(Search::system)
    }
}

impl std::fmt::Debug for RuntimeState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuntimeState").finish_non_exhaustive()
    }
}

impl RuntimeState {
    /// Detection on the real machine.
    pub fn new() -> Self {
        Self::default()
    }

    /// Detection through `search` (tests).
    pub fn with_search(search: impl Fn() -> Search + Send + Sync + 'static) -> Self {
        Self {
            detected: RwLock::new(None),
            search: Box::new(search),
        }
    }

    /// Detects again, with the stored choice, and records the result.
    pub async fn refresh(&self, database: Option<&Database>) -> Detected {
        let chosen = match database {
            Some(db) => chosen(db).await.unwrap_or_else(|e| {
                tracing::warn!(error = %e, "can't read the chosen container runtime");
                None
            }),
            None => None,
        };
        let detected = detect(&(self.search)(), chosen.as_deref()).await;
        self.set(detected.clone());
        detected
    }

    pub fn set(&self, detected: Detected) {
        *self.detected.write().unwrap_or_else(|e| e.into_inner()) = Some(detected);
    }

    /// The runtime in use: its client, what it reported, and its endpoint.
    pub fn selected(&self) -> Option<(Docker, Info, String)> {
        let guard = self.detected.read().unwrap_or_else(|e| e.into_inner());
        let d = guard.as_ref()?;
        let (i, docker) = d.selected.as_ref()?;
        let r = &d.reports[*i];
        Some((docker.clone(), r.info.clone()?, r.candidate.url.clone()))
    }

    /// For the setup guide (E08-07): the runtime in use and where it was found; the first one
    /// that answered but is too old; whether any was found but isn't answering.
    pub fn found(&self) -> (Option<FoundRuntime>, Option<FoundRuntime>, bool) {
        let guard = self.detected.read().unwrap_or_else(|e| e.into_inner());
        let Some(d) = guard.as_ref() else {
            return (None, None, false);
        };
        let pick = |r: &Report| Some((r.candidate.source.clone(), r.info.clone()?));
        let selected = d.selected.as_ref().and_then(|(i, _)| pick(&d.reports[*i]));
        let too_old = d
            .reports
            .iter()
            .find(|r| r.status == "too_old")
            .and_then(pick);
        let not_running = d.reports.iter().any(|r| r.status == "unreachable");
        (selected, too_old, not_running)
    }

    /// The client for the runtime in use.
    pub fn docker(&self) -> Option<Docker> {
        self.detected
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .and_then(|d| d.selected.as_ref().map(|(_, c)| c.clone()))
    }

    /// The `runtime` field of `engine.status` and data of the `runtime` event.
    pub fn json(&self) -> Value {
        match &*self.detected.read().unwrap_or_else(|e| e.into_inner()) {
            None => json!({ "state": "checking" }),
            Some(d) => d.status_json(),
        }
    }
}

/// `RUNTIME_ENDPOINT_UNSUPPORTED`.
pub fn unsupported(url: &str, why: &str) -> RpcError {
    RpcError::veltrix(
        "RUNTIME_ENDPOINT_UNSUPPORTED",
        format!("{url}: {why}"),
        json!({ "endpoint": url }),
    )
}

#[cfg(test)]
mod tests;
