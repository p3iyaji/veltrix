//! Image builds through the runtime's CLI (Engine Spec §10.2 "Builds", SR-05; spike S1; E08-05).
//!
//! `bollard` can't give both build secrets and build logs (S1), so builds run the runtime's
//! own CLI. The engine builds the argv itself from a validated [`Request`]:
//!
//! - **Tool** ([`Tool::find`]): `docker buildx build --load --progress=rawjson` where `buildx`
//!   answers; otherwise `docker build` with `DOCKER_BUILDKIT=1 --progress=plain` (Colima and
//!   older installs; owner decision 2026-12-02); `podman --remote build` on Podman.
//! - **Secrets:** `--secret id=<name>,env=VELTRIX_BUILD_SECRET_<n>`, the value set **only in
//!   that child's environment**: never in argv, never on disk, never in the engine's
//!   environment. Each value is registered for masking ([`Output::protect`]) before the child
//!   starts.
//! - **Rotation:** `--build-arg VELTRIX_SECRET_VERSIONS=<name:version,…>` is always passed, so a
//!   Dockerfile that declares the ARG before its secret mounts rebuilds when a secret rotates.
//!   [`secret_versions_arg`] tells whether a Dockerfile does; deciding `no_cache` for one that
//!   doesn't is the runner's (E18; owner decision 2026-12-02).
//! - **Output:** rawjson progress becomes log lines (each step's name, its output, `CACHED`,
//!   errors) and step counts; plain output is passed through. All of it goes through the job's
//!   masking. **Result:** the image ID from `--iidfile`.
//! - **Never** `--allow` (no BuildKit entitlements), no host paths but the context, which must
//!   be inside `<data>/worktrees`, and a Dockerfile inside the context (SR-05).
//! - A cancel of the job's token kills the CLI, which ends the build.

use std::path::{Component, Path, PathBuf};
use std::process::Stdio;

use secrecy::{ExposeSecret, SecretString};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};

use super::check::{CliKind, find_cli};
use super::container::Labels;
use crate::cancel::{CancelToken, Cancelled};
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::uuid_v7;
use crate::joblogs::Stream;
use crate::jobs::JobContext;

/// The build argument that carries secret versions.
pub const SECRET_VERSIONS_ARG: &str = "VELTRIX_SECRET_VERSIONS";
/// Prefix of the child-only variables holding secret values.
const SECRET_ENV: &str = "VELTRIX_BUILD_SECRET_";

/// Which CLI builds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tool {
    /// `docker buildx build --load`.
    Buildx(PathBuf),
    /// `docker build` with `DOCKER_BUILDKIT=1`.
    DockerBuild(PathBuf),
    /// `podman --remote build`.
    Podman(PathBuf),
}

impl Tool {
    /// The build CLI for a runtime of `product` at `endpoint`: `None` if its CLI isn't
    /// installed.
    pub async fn find(product: &str, endpoint: &str) -> Option<Self> {
        let kind = CliKind::for_product(product);
        let cli = find_cli(kind)?;
        Some(match kind {
            CliKind::Podman => Self::Podman(cli),
            CliKind::Docker => {
                let mut probe = command(&Self::Buildx(cli.clone()), endpoint);
                probe
                    .args(["buildx", "version"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                let ok = tokio::time::timeout(std::time::Duration::from_secs(30), probe.status())
                    .await
                    .is_ok_and(|s| s.is_ok_and(|s| s.success()));
                if ok {
                    Self::Buildx(cli)
                } else {
                    Self::DockerBuild(cli)
                }
            }
        })
    }

    fn path(&self) -> &Path {
        match self {
            Self::Buildx(p) | Self::DockerBuild(p) | Self::Podman(p) => p,
        }
    }
}

/// A secret mounted into the build.
#[derive(Debug)]
pub struct BuildSecret {
    /// The mount id (`RUN --mount=type=secret,id=<name>`).
    pub name: String,
    /// Its version, for [`SECRET_VERSIONS_ARG`]; never the value.
    pub version: String,
    pub value: SecretString,
}

/// One build.
#[derive(Debug)]
pub struct Request<'a> {
    /// The run's worktree (or a folder in it).
    pub context: &'a Path,
    /// The Dockerfile, relative to the context; `Dockerfile` when `None`.
    pub dockerfile: Option<&'a str>,
    /// `linux/amd64` or `linux/arm64`.
    pub platform: &'a str,
    /// A tag for the result (`veltrix.local/…`), if any.
    pub tag: Option<&'a str>,
    pub secrets: &'a [BuildSecret],
    /// Build every step again (the runner's call after a secret rotation).
    pub no_cache: bool,
    pub labels: &'a Labels,
}

/// Where build output goes: the job's log and progress, masked.
pub trait Output: Send + Sync {
    fn line(&self, stream: Stream, line: &str);
    /// `done` of `total` build steps finished.
    fn steps(&self, _done: usize, _total: usize) {}
    /// Registers a secret for masking before it's released; whether it will be masked.
    fn protect(&self, name: &str, value: &SecretString) -> bool;
}

impl Output for JobContext {
    fn line(&self, stream: Stream, line: &str) {
        self.log(stream, Some("build"), line);
    }
    fn steps(&self, done: usize, total: usize) {
        let percent = (done * 100).checked_div(total).unwrap_or(0);
        self.progress(json!({ "step": "build", "percent": percent }));
    }
    fn protect(&self, name: &str, value: &SecretString) -> bool {
        JobContext::protect(self, name, value)
    }
}

/// The built image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Built {
    /// `sha256:…`, from `--iidfile`.
    pub image_id: String,
}

/// A secret name or version: what fits in `--secret id=…` and the versions list.
fn is_token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

/// `name:version,…` in the order given.
pub fn secret_versions(secrets: &[BuildSecret]) -> String {
    secrets
        .iter()
        .map(|s| format!("{}:{}", s.name, s.version))
        .collect::<Vec<_>>()
        .join(",")
}

fn refused(why: String) -> RpcError {
    RpcError::veltrix(
        "RUNTIME_PROFILE_REFUSED",
        format!("VELTRIX won't run this build: {why}"),
        json!({}),
    )
}

/// Checks `request` (SR-05): the context inside `worktrees`, the Dockerfile inside the
/// context, well-formed secret names and versions, no duplicates, a known platform.
pub fn validate(request: &Request<'_>, worktrees: &Path) -> Result<(), RpcError> {
    let inside = |p: &Path, root: &Path| match (p.canonicalize(), root.canonicalize()) {
        (Ok(p), Ok(r)) => p.starts_with(r),
        _ => false,
    };
    if !request.context.is_dir() || !inside(request.context, worktrees) {
        return Err(refused(format!(
            "the build context {} isn't a run worktree",
            request.context.display()
        )));
    }
    if let Some(f) = request.dockerfile {
        let relative = Path::new(f);
        let plain = relative
            .components()
            .all(|c| matches!(c, Component::Normal(_)));
        if !plain || !inside(&request.context.join(relative), request.context) {
            return Err(refused(format!(
                "the Dockerfile {f} is outside the build context"
            )));
        }
    }
    if !matches!(request.platform, "linux/amd64" | "linux/arm64") {
        return Err(refused(format!("unknown platform {}", request.platform)));
    }
    for (i, s) in request.secrets.iter().enumerate() {
        if !is_token(&s.name) || !is_token(&s.version) {
            return Err(refused(format!(
                "the build secret name or version {:?}:{:?} has characters other than letters, digits, '_', '-' and '.'",
                s.name, s.version
            )));
        }
        if request.secrets[..i].iter().any(|o| o.name == s.name) {
            return Err(refused(format!(
                "the build secret {} is given twice",
                s.name
            )));
        }
    }
    if let Some(t) = request.tag
        && (t.is_empty() || t.starts_with('-') || t.chars().any(char::is_whitespace))
    {
        return Err(refused(format!("the tag {t:?} isn't an image name")));
    }
    Ok(())
}

/// The CLI arguments (secrets by name only; their values go in the environment).
pub fn args(tool: &Tool, request: &Request<'_>, iidfile: &Path) -> Vec<String> {
    let mut a: Vec<String> = match tool {
        Tool::Buildx(_) => ["buildx", "build", "--load", "--progress=rawjson"]
            .map(String::from)
            .into(),
        Tool::DockerBuild(_) => ["build", "--progress=plain"].map(String::from).into(),
        Tool::Podman(_) => ["--remote", "build"].map(String::from).into(),
    };
    a.extend([
        "--iidfile".into(),
        iidfile.to_string_lossy().into_owned(),
        "--platform".into(),
        request.platform.to_owned(),
        "--build-arg".into(),
        format!("{SECRET_VERSIONS_ARG}={}", secret_versions(request.secrets)),
    ]);
    for (i, s) in request.secrets.iter().enumerate() {
        a.push("--secret".into());
        a.push(format!("id={},env={SECRET_ENV}{i}", s.name));
    }
    if request.no_cache {
        a.push("--no-cache".into());
    }
    if let Some(f) = request.dockerfile {
        a.push("--file".into());
        a.push(request.context.join(f).to_string_lossy().into_owned());
    }
    if let Some(t) = request.tag {
        a.push("--tag".into());
        a.push(t.to_owned());
    }
    let mut labels: Vec<_> = request.labels.map().into_iter().collect();
    labels.sort();
    for (k, v) in labels {
        a.push("--label".into());
        a.push(format!("{k}={v}"));
    }
    a.push(request.context.to_string_lossy().into_owned());
    a
}

/// The CLI pointed at `endpoint`, with the user's own context, builder and TLS settings
/// removed.
fn command(tool: &Tool, endpoint: &str) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new(tool.path());
    match tool {
        Tool::Podman(_) => {
            cmd.env("CONTAINER_HOST", endpoint)
                .env_remove("CONTAINER_CONNECTION");
        }
        Tool::Buildx(_) | Tool::DockerBuild(_) => {
            cmd.env("DOCKER_HOST", endpoint)
                .env_remove("DOCKER_CONTEXT")
                .env_remove("DOCKER_TLS_VERIFY")
                .env_remove("DOCKER_CERT_PATH")
                .env_remove("BUILDX_BUILDER");
        }
    }
    if matches!(tool, Tool::DockerBuild(_)) {
        cmd.env("DOCKER_BUILDKIT", "1");
    }
    cmd.stdin(Stdio::null()).kill_on_drop(true);
    cmd
}

/// Builds `request` with `tool` against `endpoint`. Output goes to `out`; a cancel of `token`
/// kills the build.
pub async fn build(
    tool: &Tool,
    endpoint: &str,
    worktrees: &Path,
    request: &Request<'_>,
    token: &CancelToken,
    out: &dyn Output,
) -> Result<Built, RpcError> {
    validate(request, worktrees)?;
    token.checkpoint()?;
    for s in request.secrets {
        if !out.protect(&s.name, &s.value) {
            out.line(
                Stream::System,
                &format!(
                    "warning: the build secret {} is too short to be masked in logs",
                    s.name
                ),
            );
        }
    }
    let iidfile = std::env::temp_dir().join(format!(
        "veltrix-iid-{}",
        uuid_v7().map_err(|e| failed(&format!("no ID for the image file: {}", e.kind())))?
    ));
    let mut cmd = command(tool, endpoint);
    cmd.args(args(tool, request, &iidfile))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (i, s) in request.secrets.iter().enumerate() {
        cmd.env(format!("{SECRET_ENV}{i}"), s.value.expose_secret());
    }
    out.line(
        Stream::System,
        &format!(
            "building {} for {}",
            request.context.display(),
            request.platform
        ),
    );
    let mut child = cmd
        .spawn()
        .map_err(|e| failed(&format!("the build CLI couldn't start: {}", e.kind())))?;
    drop(cmd);
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let rawjson = matches!(tool, Tool::Buildx(_));
    let run = async {
        let mut progress = Progress::default();
        let mut unused = Progress::default();
        let (a, b) = tokio::join!(
            pump(stdout, Stream::Stdout, false, out, &mut unused),
            pump(stderr, Stream::Stderr, rawjson, out, &mut progress),
        );
        let status = child.wait().await;
        (status, (b, a), progress.error)
    };
    let (status, (stderr, stdout), error) = tokio::select! {
        r = run => r,
        reason = token.cancelled() => {
            let _ = std::fs::remove_file(&iidfile);
            return Err(Cancelled { reason }.into());
        }
    };
    let id = std::fs::read_to_string(&iidfile).unwrap_or_default();
    let _ = std::fs::remove_file(&iidfile);
    match status {
        Ok(s) if s.success() && id.trim().starts_with("sha256:") => Ok(Built {
            image_id: id.trim().to_owned(),
        }),
        Ok(s) if s.success() => Err(failed("the build finished without reporting an image ID")),
        Ok(_) => {
            let why = error
                .or(stderr.error)
                .or(stdout.error)
                .or(stderr.last)
                .or(stdout.last)
                .unwrap_or_else(|| "the build failed without output".into());
            // Docker CLI 23 and later refuse BuildKit builds without the buildx plugin.
            if matches!(tool, Tool::DockerBuild(_)) && why.contains("buildx") {
                return Err(RpcError::veltrix(
                    "RUNTIME_CAPABILITY_MISSING",
                    format!("Builds need Docker's buildx plugin: {why}"),
                    json!({ "capability": "buildkit", "guidance": "install_buildx" }),
                ));
            }
            Err(failed(&why))
        }
        Err(e) => Err(failed(&format!("the build CLI failed: {}", e.kind()))),
    }
}

fn failed(why: &str) -> RpcError {
    // The message is masked with the job's secrets when the job's error is stored (§12.2).
    RpcError::veltrix(
        "RUNTIME_BUILD_FAILED",
        format!("The image build failed: {why}"),
        json!({}),
    )
}

/// Reads `pipe` line by line into `out`; rawjson lines are decoded. Returns the lines an
/// error message can quote.
async fn pump(
    pipe: Option<impl AsyncRead + Unpin>,
    stream: Stream,
    rawjson: bool,
    out: &dyn Output,
    progress: &mut Progress,
) -> Tail {
    let mut tail = Tail::default();
    let Some(pipe) = pipe else {
        return tail;
    };
    let mut lines = BufReader::new(pipe).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let emitted = if rawjson {
            progress.decode(&line)
        } else if is_own_arg_warning(&line) {
            vec![]
        } else {
            vec![line]
        };
        for l in emitted {
            if !l.trim().is_empty() {
                out.line(stream, &l);
                tail.push(&l);
            }
        }
        if rawjson && progress.changed {
            progress.changed = false;
            out.steps(progress.done.len(), progress.seen.len());
        }
    }
    tail
}

/// The lines of a build's output that a failure message can quote. The last line alone can
/// be the CLI's warning summary (`1 warning found (use docker --debug to expand):`), which
/// says nothing about why the build failed.
#[derive(Debug, Default)]
pub struct Tail {
    /// The last error line: `ERROR: …` (Docker), `#5 ERROR: …` (a step), `Error: …` (Podman).
    pub error: Option<String>,
    /// The last line that isn't about warnings.
    pub last: Option<String>,
}

impl Tail {
    /// Notes one output line, without its colour codes.
    pub fn push(&mut self, line: &str) {
        let line = strip_ansi(line);
        let t = line.trim();
        if t.is_empty() {
            return;
        }
        let step = t.strip_prefix('#').map(|r| {
            r.trim_start_matches(|c: char| c.is_ascii_digit())
                .trim_start()
        });
        if t.starts_with("ERROR")
            || t.starts_with("Error:")
            || step.is_some_and(|r| r.starts_with("ERROR"))
        {
            self.error = Some(t.to_owned());
        } else if !is_warning(t) {
            self.last = Some(t.to_owned());
        }
    }
}

/// A warning, or the CLI's summary of them.
fn is_warning(t: &str) -> bool {
    let lower = t.to_ascii_lowercase();
    lower.starts_with("warning")
        || lower.starts_with("warn[")
        || lower.contains("warning found")
        || lower.contains("warnings found")
}

/// `s` without ANSI escape sequences (CSI `ESC [ … letter`, and lone `ESC x`).
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        if chars.next() == Some('[') {
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        }
    }
    out
}

/// What rawjson progress has shown so far.
#[derive(Debug, Default)]
pub struct Progress {
    seen: Vec<String>,
    started: Vec<String>,
    done: Vec<String>,
    /// Partial log output per vertex, until its newline.
    partial: Vec<(String, String)>,
    changed: bool,
    /// The first step error.
    pub error: Option<String>,
}

impl Progress {
    /// The log lines one rawjson line yields.
    pub fn decode(&mut self, line: &str) -> Vec<String> {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return vec![line.to_owned()];
        };
        let mut lines = Vec::new();
        for vx in v["vertexes"].as_array().into_iter().flatten() {
            let (Some(digest), Some(name)) = (vx["digest"].as_str(), vx["name"].as_str()) else {
                continue;
            };
            if !self.seen.iter().any(|d| d == digest) {
                self.seen.push(digest.to_owned());
                self.changed = true;
            }
            if vx["started"].is_string() && !self.started.iter().any(|d| d == digest) {
                self.started.push(digest.to_owned());
                lines.push(name.to_owned());
            }
            if let Some(e) = vx["error"].as_str() {
                lines.push(format!("ERROR {name}: {e}"));
                self.error.get_or_insert_with(|| format!("{name}: {e}"));
            }
            if vx["completed"].is_string() && !self.done.iter().any(|d| d == digest) {
                self.done.push(digest.to_owned());
                self.changed = true;
                if vx["cached"].as_bool() == Some(true) {
                    lines.push(format!("CACHED {name}"));
                }
            }
        }
        for log in v["logs"].as_array().into_iter().flatten() {
            let vertex = log["vertex"].as_str().unwrap_or_default();
            let Some(data) = log["data"].as_str().and_then(base64_decode) else {
                continue;
            };
            let text = String::from_utf8_lossy(&data);
            let i = match self.partial.iter().position(|(v, _)| v == vertex) {
                Some(i) => i,
                None => {
                    self.partial.push((vertex.to_owned(), String::new()));
                    self.partial.len() - 1
                }
            };
            let buf = &mut self.partial[i].1;
            buf.push_str(&text);
            while let Some(n) = buf.find('\n') {
                let l: String = buf.drain(..=n).collect();
                lines.push(l.trim_end_matches(['\n', '\r']).to_owned());
            }
        }
        for w in v["warnings"].as_array().into_iter().flatten() {
            if let Some(s) = w["short"].as_str().and_then(base64_decode) {
                let s = String::from_utf8_lossy(&s);
                if !is_own_arg_warning(&s) {
                    lines.push(format!("warning: {s}"));
                }
            }
        }
        lines
    }
}

/// BuildKit's `SecretsUsedInArgOrEnv` lint about our own [`SECRET_VERSIONS_ARG`], which holds
/// names and versions, never values: shown on every build, it would teach users to ignore the
/// lint. The same lint about any other ARG is kept.
fn is_own_arg_warning(w: &str) -> bool {
    w.contains("SecretsUsedInArgOrEnv")
        && w.matches("ARG \"").count() == 1
        && w.contains(&format!("ARG \"{SECRET_VERSIONS_ARG}\""))
}

/// Standard base64 with padding (BuildKit's log data); `None` if malformed.
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let value = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let bytes = s.trim_end_matches('=').as_bytes();
    if !s.len().is_multiple_of(4) || s.len() - bytes.len() > 2 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= value(c)? << (18 - 6 * i);
        }
        let take = chunk.len() - 1;
        if take == 0 {
            return None;
        }
        out.extend_from_slice(&n.to_be_bytes()[1..=take]);
    }
    Some(out)
}

/// Whether a Dockerfile's secret mounts are preceded, in their stage, by
/// `ARG VELTRIX_SECRET_VERSIONS` (readiness warns when they aren't; §10.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretArg {
    /// No secret mounts.
    NoSecrets,
    Declared,
    /// A stage mounts a secret before declaring the ARG: rotation won't rebuild it.
    Missing,
}

pub fn secret_versions_arg(dockerfile: &str) -> SecretArg {
    let mut any = false;
    let mut declared = false;
    // Join continuation lines, so `RUN --mount=… \` on several lines is one instruction.
    let mut instructions = Vec::new();
    let mut current = String::new();
    for raw in dockerfile.lines() {
        let l = raw.trim();
        if current.is_empty() && (l.starts_with('#') || l.is_empty()) {
            continue;
        }
        match l.strip_suffix('\\') {
            Some(head) => {
                current.push_str(head);
                current.push(' ');
            }
            None => {
                current.push_str(l);
                instructions.push(std::mem::take(&mut current));
            }
        }
    }
    if !current.is_empty() {
        instructions.push(current);
    }
    for ins in instructions {
        let mut words = ins.split_whitespace();
        let keyword = words.next().unwrap_or_default().to_ascii_uppercase();
        match keyword.as_str() {
            "FROM" => declared = false,
            "ARG" => {
                if words.any(|w| w.split('=').next() == Some(SECRET_VERSIONS_ARG)) {
                    declared = true;
                }
            }
            "RUN" if ins.contains("type=secret") => {
                any = true;
                if !declared {
                    return SecretArg::Missing;
                }
            }
            _ => {}
        }
    }
    if any {
        SecretArg::Declared
    } else {
        SecretArg::NoSecrets
    }
}

#[cfg(test)]
mod tests;
