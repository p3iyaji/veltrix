//! Spike S1: BuildKit builds through bollard (throwaway code).
//!
//! Two routes exist in bollard 0.21:
//! - `classic`: the daemon's `/build` endpoint with `version=2` (BuildKit) and a session.
//!   Streams progress, but bollard's session only offers registry auth, not secrets.
//! - `grpc`: bollard's `Moby` driver talks to the daemon's BuildKit control API (`/grpc` +
//!   `/session`) and serves a secrets provider. Secrets come from a file or an env var.
//!
//! Usage:
//!   spike-s1-buildkit classic <tag> <dockerfile> <platform|native>
//!   spike-s1-buildkit grpc    <tag> <dockerfile> <platform|native> <file:PATH|env:VAR|none>
//! Prints `RESULT <route> <tag> <OK|ERR> <detail>`.

use std::io::Write;
use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use bollard::Docker;
use bollard::grpc::build::{ImageBuildFrontendOptions, ImageBuildLoadInput, ImageBuildPlatform, SecretSource};
use bollard::grpc::driver::Build;
use bollard::grpc::driver::moby::Moby;
use bollard::models::{BuildInfo, BuildInfoAux};
use bollard::query_parameters::{BuildImageOptionsBuilder, BuilderVersion};
use futures_util::StreamExt;
use http_body_util::{Either, Full};

/// Build context: a gzipped tar with the given file as `Dockerfile`.
fn context(dockerfile: &str) -> Result<Vec<u8>> {
    let content = std::fs::read(dockerfile).with_context(|| dockerfile.to_string())?;
    let mut h = tar::Header::new_gnu();
    h.set_path("Dockerfile")?;
    h.set_size(content.len() as u64);
    h.set_mode(0o644);
    h.set_cksum();
    let mut t = tar::Builder::new(Vec::new());
    t.append(&h, content.as_slice())?;
    let raw = t.into_inner()?;
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&raw)?;
    Ok(gz.finish()?)
}

async fn image_id(docker: &Docker, tag: &str) -> String {
    match docker.inspect_image(tag).await {
        Ok(i) => i.id.unwrap_or_default(),
        Err(e) => format!("<inspect failed: {e}>"),
    }
}

async fn classic(docker: &Docker, tag: &str, dockerfile: &str, platform: &str) -> Result<String> {
    let mut opts = BuildImageOptionsBuilder::default()
        .t(tag)
        .dockerfile("Dockerfile")
        .version(BuilderVersion::BuilderBuildKit)
        .session(&format!("spike-s1-{tag}").replace([':', '/'], "-"))
        .pull("true");
    if platform != "native" {
        opts = opts.platform(platform);
    }
    let body = Either::Left(Full::new(bytes::Bytes::from(context(dockerfile)?)));
    let mut stream = docker.build_image(opts.build(), None, Some(body));
    let (mut events, mut logs, mut last_err) = (0usize, 0usize, None);
    while let Some(item) = stream.next().await {
        match item {
            Ok(BuildInfo { aux: Some(BuildInfoAux::BuildKit(status)), .. }) => {
                events += 1;
                logs += status.logs.len();
            }
            Ok(BuildInfo { error_detail: Some(e), .. }) => last_err = e.message,
            Ok(_) => events += 1,
            Err(e) => last_err = Some(e.to_string()),
        }
    }
    if let Some(e) = last_err {
        return Err(anyhow!("{e} (progress events={events}, log chunks={logs})"));
    }
    Ok(format!("id={} progress_events={events} log_chunks={logs}", image_id(docker, tag).await))
}

async fn grpc(docker: &Docker, tag: &str, dockerfile: &str, platform: &str, secret: &str) -> Result<String> {
    let mut fe = ImageBuildFrontendOptions::builder().pull(true).nocache(std::env::var_os("NOCACHE").is_some());
    for kv in std::env::var("BUILD_ARGS").unwrap_or_default().split_whitespace() {
        if let Some((k, v)) = kv.split_once('=') {
            fe = fe.buildarg(k, v);
        }
    }
    if platform != "native" {
        let (os, arch) = platform.split_once('/').ok_or_else(|| anyhow!("platform os/arch"))?;
        fe = fe.platforms(&ImageBuildPlatform { os: os.into(), architecture: arch.into(), variant: None });
    }
    if let Some(path) = secret.strip_prefix("file:") {
        fe = fe.set_secret("token", &SecretSource::File(path.into()));
    } else if let Some(var) = secret.strip_prefix("env:") {
        fe = fe.set_secret("token", &SecretSource::Env(var.into()));
    }
    let load = ImageBuildLoadInput::Upload(bytes::Bytes::from(context(dockerfile)?));
    // Image name must be fully qualified for the moby exporter.
    let name = format!("docker.io/library/{tag}");
    Moby::new(docker).docker_build(&name, fe.build(), load, None, None).await.map_err(|e| anyhow!("{e}"))?;
    Ok(format!("id={} (no progress stream on this route)", image_id(docker, tag).await))
}

#[tokio::main]
async fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let docker = Docker::connect_with_local_defaults()?;
    let t = Instant::now();
    let (route, tag) = (a.get(1).cloned().unwrap_or_default(), a.get(2).cloned().unwrap_or_default());
    let r = match route.as_str() {
        "classic" if a.len() == 5 => classic(&docker, &a[2], &a[3], &a[4]).await,
        "grpc" if a.len() == 6 => grpc(&docker, &a[2], &a[3], &a[4], &a[5]).await,
        _ => Err(anyhow!("usage: see top of main.rs")),
    };
    let secs = t.elapsed().as_secs_f64();
    match r {
        Ok(d) => println!("RESULT {route} {tag} OK {d} time={secs:.1}s"),
        Err(e) => println!("RESULT {route} {tag} ERR {} time={secs:.1}s", format!("{e:#}").replace('\n', " | ")),
    }
    Ok(())
}
