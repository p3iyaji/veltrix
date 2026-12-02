//! DNS containment on leaking runtimes (Engine Spec §11.2, SR-15; spike S9; E08-09).
//!
//! Some runtimes forward DNS lookups from `--internal` networks to the outside (Podman 4.9.3
//! does; Docker Engine 28 and Docker Desktop 4.93 don't), so code in a test step could send
//! data out in queries. The capability check finds this (`dns_isolation` failed) and then
//! tries the fallback right away (`dns_containment`, owner decision 2026-12-02): a **CoreDNS
//! container that refuses every query** on a fresh internal network, with the probe pointed
//! at it. Both are cached per runtime and version.
//!
//! For a run on such a runtime, [`contain`] starts one refusing resolver per internal run
//! network, and its job containers get `--dns <its address>`. If the check found the
//! fallback doesn't work (or couldn't try it), [`contain`] refuses with `RUNTIME_DNS_LEAK`:
//! test steps never run with a known leak.
//!
//! The resolver: `coredns/coredns` 1.15.0 pinned by digest (owner decision 2026-12-02;
//! verified with E08-04), its Corefile copied into the created container (no host mount),
//! every capability dropped but `NET_BIND_SERVICE` (its binary has that file capability and
//! won't start without it), `no-new-privileges`, its own non-root user, small memory and PID
//! limits, and only the run's internal network.

use std::collections::HashMap;

use bollard::Docker;
use bollard::models::{ContainerCreateBody, HostConfig};
use bollard::query_parameters::{
    CreateContainerOptions, InspectContainerOptions, LogsOptions, RemoveContainerOptions,
    UploadToContainerOptions,
};
use futures_util::StreamExt;
use serde_json::{Value, json};

use super::image::Pinned;
use crate::ipc::jsonrpc::RpcError;

/// CoreDNS 1.15.0 by its multi-platform index digest.
pub const COREDNS_IMAGE: &str = "docker.io/coredns/coredns@sha256:0a9d8c8ddf34347eb59aad9a8784f0710de88d6d112726d11d271f9bc6daca26";
/// Its manifest for each platform VELTRIX supports.
pub const COREDNS_PLATFORMS: [(&str, &str); 2] = [
    (
        "linux/amd64",
        "sha256:3429e3bbffb1e839470c4a3541d4d78aca84a1394c75a539d0200c58c63196ac",
    ),
    (
        "linux/arm64",
        "sha256:3fcf76a17b938c794a5fa6f2677b51bb194294370c5191164ea67645c4796f72",
    ),
];
/// Refuses every query (S9).
pub const COREFILE: &str =
    ".:53 {\n    errors\n    template ANY ANY {\n        rcode REFUSED\n    }\n}\n";
const MEMORY: i64 = 64 * 1024 * 1024;
const PIDS: i64 = 64;
/// Longest wait for the resolver to listen.
const READY_WITHIN: std::time::Duration = std::time::Duration::from_secs(15);

/// [`COREDNS_IMAGE`] as a pinned image.
pub fn coredns_image() -> Pinned {
    let (repo, index) = COREDNS_IMAGE.split_once('@').unwrap_or((COREDNS_IMAGE, ""));
    Pinned {
        repo: repo.to_owned(),
        index_digest: index.to_owned(),
        platforms: COREDNS_PLATFORMS
            .iter()
            .map(|(p, d)| ((*p).to_owned(), (*d).to_owned()))
            .collect(),
    }
}

/// A running refusing resolver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolver {
    pub container: String,
    /// Its address on the network: what containers get as `--dns`.
    pub ip: String,
}

fn corefile_tar() -> std::io::Result<Vec<u8>> {
    let mut tar = tar::Builder::new(Vec::new());
    let mut h = tar::Header::new_gnu();
    h.set_size(COREFILE.len() as u64);
    h.set_mode(0o444);
    h.set_cksum();
    tar.append_data(&mut h, "Corefile", COREFILE.as_bytes())?;
    tar.into_inner()
}

/// Starts a refusing resolver named `name` on `network`, with `labels`. The image must be
/// present ([`super::image::ensure`]).
pub async fn start_resolver(
    docker: &Docker,
    network: &str,
    name: &str,
    labels: HashMap<String, String>,
) -> Result<Resolver, String> {
    let host = HostConfig {
        network_mode: Some(network.to_owned()),
        cap_drop: Some(vec!["ALL".into()]),
        security_opt: Some(vec!["no-new-privileges:true".into()]),
        // The image's binary carries the file capability `cap_net_bind_service` and runs as
        // 65532; with no capabilities at all the kernel refuses to exec it.
        cap_add: Some(vec!["NET_BIND_SERVICE".into()]),
        memory: Some(MEMORY),
        pids_limit: Some(PIDS),
        ..Default::default()
    };
    docker
        .create_container(
            Some(CreateContainerOptions {
                name: Some(name.to_owned()),
                ..Default::default()
            }),
            ContainerCreateBody {
                image: Some(COREDNS_IMAGE.to_owned()),
                cmd: Some(vec!["-conf".into(), "/Corefile".into()]),
                labels: Some(labels),
                host_config: Some(host),
                ..Default::default()
            },
        )
        .await
        .map_err(|e| format!("the resolver couldn't be created: {e}"))?;
    let started = async {
        let tar = corefile_tar().map_err(|e| e.to_string())?;
        docker
            .upload_to_container(
                name,
                Some(UploadToContainerOptions {
                    path: "/".into(),
                    ..Default::default()
                }),
                bollard::body_full(tar.into()),
            )
            .await
            .map_err(|e| format!("its configuration couldn't be copied: {e}"))?;
        docker
            .start_container(name, None)
            .await
            .map_err(|e| format!("it couldn't start: {e}"))?;
        ready(docker, name).await?;
        let info = docker
            .inspect_container(name, None::<InspectContainerOptions>)
            .await
            .map_err(|e| e.to_string())?;
        let ip = info
            .network_settings
            .and_then(|n| n.networks)
            .and_then(|mut n| n.remove(network))
            .and_then(|e| e.ip_address)
            .filter(|ip| !ip.is_empty())
            .ok_or_else(|| "it has no address on the network".to_owned())?;
        Ok::<_, String>(ip)
    }
    .await;
    match started {
        Ok(ip) => Ok(Resolver {
            container: name.to_owned(),
            ip,
        }),
        Err(e) => {
            remove(docker, name).await;
            Err(e)
        }
    }
}

/// Waits until CoreDNS has printed its start-up banner (`CoreDNS-1.15.0`), which it does once
/// it is listening: a lookup before then times out, which proves nothing.
async fn ready(docker: &Docker, name: &str) -> Result<(), String> {
    let deadline = tokio::time::Instant::now() + READY_WITHIN;
    loop {
        let mut logs = docker.logs(
            name,
            Some(LogsOptions {
                stdout: true,
                stderr: true,
                ..Default::default()
            }),
        );
        let mut text = String::new();
        while let Some(Ok(chunk)) = logs.next().await {
            text.push_str(&chunk.to_string());
        }
        if text.contains("CoreDNS-") {
            return Ok(());
        }
        if tokio::time::Instant::now() >= deadline {
            let last = text.lines().last().unwrap_or("no output").to_owned();
            return Err(format!("it didn't start listening ({last})"));
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

async fn remove(docker: &Docker, name: &str) {
    let _ = docker
        .remove_container(
            name,
            Some(RemoveContainerOptions {
                force: true,
                ..Default::default()
            }),
        )
        .await;
}

/// Stops and removes a resolver (a failure is left to the orphan sweep).
pub async fn stop_resolver(docker: &Docker, resolver: &Resolver) {
    remove(docker, &resolver.container).await;
}

/// What a cached capability report says about DNS on internal networks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// No leak: nothing to do.
    Isolated,
    /// It leaks, and a refusing resolver stops it.
    Containable,
    /// It leaks and the fallback failed, or the check couldn't tell: test steps are blocked.
    Blocked,
}

fn status<'a>(report: &'a Value, id: &str) -> &'a str {
    report["capabilities"]
        .as_array()
        .and_then(|c| c.iter().find(|c| c["id"] == id))
        .and_then(|c| c["status"].as_str())
        .unwrap_or("not_run")
}

/// The verdict from the runtime's cached report (`runtime.check`).
pub fn verdict(report: &Value) -> Verdict {
    match (
        status(report, "dns_isolation"),
        status(report, "dns_containment"),
    ) {
        ("passed", _) => Verdict::Isolated,
        ("failed", "passed") => Verdict::Containable,
        _ => Verdict::Blocked,
    }
}

/// `RUNTIME_DNS_LEAK`.
pub fn leak(why: &str) -> RpcError {
    RpcError::veltrix(
        "RUNTIME_DNS_LEAK",
        format!("Test steps can't run on this container runtime: {why}"),
        json!({}),
    )
}

/// Prepares DNS for the run's internal `network`, from the runtime's cached `report`: no
/// resolver when it doesn't leak, a refusing one when it leaks and the fallback works, and
/// `RUNTIME_DNS_LEAK` otherwise. The resolver carries `labels` (the orphan sweep removes it
/// after a crash); stop it with [`stop_resolver`] when the run ends.
pub async fn contain(
    docker: &Docker,
    report: Option<&Value>,
    network: &str,
    labels: HashMap<String, String>,
) -> Result<Option<Resolver>, RpcError> {
    let Some(report) = report else {
        return Err(leak(
            "its capability check hasn't run, so VELTRIX doesn't know whether its internal networks leak DNS",
        ));
    };
    match verdict(report) {
        Verdict::Isolated => Ok(None),
        Verdict::Blocked => Err(leak(
            "its internal networks let containers look up outside names, and VELTRIX's own DNS server couldn't stop it",
        )),
        Verdict::Containable => start_resolver(docker, network, &format!("{network}-dns"), labels)
            .await
            .map(Some)
            .map_err(|e| leak(&format!("the DNS server that stops lookups failed: {e}"))),
    }
}

#[cfg(test)]
mod tests;
