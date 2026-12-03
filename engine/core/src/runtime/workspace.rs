//! The run workspace in job containers (Engine Spec §11.1, §11.4; spike S6; E08-08).
//!
//! [`prepare`] decides how a run's worktree reaches its containers, at `/workspace`:
//!
//! - **Native Linux** (Docker Engine, rootful Podman): a plain bind mount.
//! - **VM runtimes** (Docker Desktop, OrbStack, Colima, Rancher Desktop, Podman machine): the
//!   worktree is bind-mounted, and each of the pack's dependency directories (`vendor/`,
//!   `node_modules/`, `.next/cache`, …) is mounted from its own per-run volume,
//!   `veltrix-run-<run>-deps-<n>`, which makes installs 1.6–3× faster than writing through file
//!   sharing (S6). A dependency directory that already has files in the worktree (committed)
//!   stays on the bind mount, because an empty volume would hide them; a log line says so
//!   (owner decision 2026-12-02).
//! - **Podman machine** (Podman in a VM on macOS or Windows): always the copy to a volume
//!   below. On Podman machine a volume mounted inside the bind-mounted worktree was dropped on
//!   its first write when its folder had been deleted on the host, and installs then failed or
//!   wrote through to the host (E08-10, macOS; owner decision 2026-12-03). The copy was also the
//!   fastest layout there.
//! - **Copy to a volume** (a per-project option, VM runtimes): the worktree is copied into
//!   `veltrix-run-<run>-workspace` as the engine's **own tar** (the `tar` crate without its
//!   `xattr` feature: no AppleDouble `._*` files, no extended attributes; owner decision
//!   2026-12-02), with `.git` left out, through a container that is created and never started.
//!   Dependency directories are then inside that volume already.
//!
//! Every volume carries the run's labels, so the orphan sweep (E06-05) removes what a crash
//! leaves. [`release`] removes them when the run ends.

use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use bollard::Docker;
use bollard::models::VolumeCreateRequest;
use bollard::models::{ContainerCreateBody, HostConfig, Mount as DockerMount, MountType};
use bollard::query_parameters::{
    CreateContainerOptions, RemoveContainerOptions, UploadToContainerOptions,
};
use bytes::Bytes;
use serde_json::json;

use super::container::{Host, Labels, Mount, Source};
use crate::cancel::{CancelToken, Cancelled};
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::uuid_string;

/// Where the workspace is in job containers.
pub const WORKSPACE: &str = "/workspace";
/// Tar data queued for the upload before the writer waits.
const QUEUE: usize = 32;

/// How the worktree reaches the containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Bind mount, with dependency volumes on VM runtimes.
    Bind,
    /// Copied into a volume (VM runtimes; the project's "isolate worktree in a volume").
    CopyToVolume,
}

/// A run's workspace request.
#[derive(Debug, Clone)]
pub struct Request<'a> {
    pub run: [u8; 16],
    pub worktree: &'a Path,
    /// The pack's dependency directories, relative to the worktree (`vendor`, `node_modules`).
    pub dependency_dirs: &'a [&'a str],
    pub layout: Layout,
    /// For a copy: an image the runtime has (the job's), for the container that receives it.
    pub image: &'a str,
    /// For a copy: who owns the copied files (the job's user); root when `None`.
    pub owner: Option<(u64, u64)>,
    pub labels: &'a Labels,
}

/// The mounts for every job container of the run, and the volumes to remove at its end.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Prepared {
    pub mounts: Vec<Mount>,
    pub volumes: Vec<String>,
}

fn refused(why: String) -> RpcError {
    RpcError::veltrix(
        "RUNTIME_PROFILE_REFUSED",
        format!("VELTRIX won't set up this workspace: {why}"),
        json!({}),
    )
}

fn failed(why: String) -> RpcError {
    RpcError::veltrix(
        "RUNTIME_CAPABILITY_MISSING",
        format!("The run's workspace couldn't be set up: {why}"),
        json!({ "capability": "volumes" }),
    )
}

/// A dependency directory: relative, plain components only.
fn is_relative_dir(d: &str) -> bool {
    let p = Path::new(d);
    !d.is_empty()
        && p.components().all(|c| matches!(c, Component::Normal(_)))
        && !p.components().any(|c| c.as_os_str() == ".git")
}

/// Whether `dir` exists with something in it.
fn has_files(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|mut d| d.next().is_some())
}

fn volume_name(run: &[u8; 16], what: &str) -> String {
    format!("veltrix-run-{}-{what}", uuid_string(run))
}

async fn create_volume(docker: &Docker, name: &str, labels: &Labels) -> Result<(), RpcError> {
    docker
        .create_volume(VolumeCreateRequest {
            name: Some(name.to_owned()),
            labels: Some(labels.map()),
            ..Default::default()
        })
        .await
        .map(|_| ())
        .map_err(|e| failed(format!("volume {name}: {e}")))
}

/// Sets up the run's workspace on a runtime described by `host`. `log` gets a line per
/// decision.
pub async fn prepare(
    docker: &Docker,
    host: &Host,
    request: &Request<'_>,
    token: &CancelToken,
    log: &(dyn Fn(&str) + Send + Sync),
) -> Result<Prepared, RpcError> {
    if let Some(bad) = request.dependency_dirs.iter().find(|d| !is_relative_dir(d)) {
        return Err(refused(format!(
            "the dependency directory {bad:?} isn't a folder inside the worktree"
        )));
    }
    if !request.worktree.is_dir() {
        return Err(refused(format!(
            "the worktree {} doesn't exist",
            request.worktree.display()
        )));
    }
    token.checkpoint()?;
    let mut prepared = Prepared::default();
    let bind = |p: &Path, target: String| Mount {
        source: Source::Worktree(p.to_path_buf()),
        target,
        read_only: false,
    };
    if host.native_linux {
        log("native Linux: the worktree is bind-mounted");
        prepared
            .mounts
            .push(bind(request.worktree, WORKSPACE.to_owned()));
        return Ok(prepared);
    }
    if request.layout == Layout::Bind && host.podman_machine {
        log(
            "Podman machine: the worktree is copied into a volume (it can drop a dependency volume mounted inside the bind-mounted worktree)",
        );
    }
    if request.layout == Layout::CopyToVolume || host.podman_machine {
        let name = volume_name(&request.run, "workspace");
        create_volume(docker, &name, request.labels).await?;
        prepared.volumes.push(name.clone());
        if let Err(e) = copy_into(docker, request, &name, token).await {
            release(docker, &prepared).await;
            return Err(e);
        }
        log(&format!("the worktree was copied into the volume {name}"));
        prepared.mounts.push(Mount {
            source: Source::Volume(name),
            target: WORKSPACE.to_owned(),
            read_only: false,
        });
        return Ok(prepared);
    }
    prepared
        .mounts
        .push(bind(request.worktree, WORKSPACE.to_owned()));
    for (n, dir) in request.dependency_dirs.iter().enumerate() {
        if has_files(&request.worktree.join(dir)) {
            log(&format!(
                "{dir} has committed files, so it stays on the bind mount (installs into it run at file-sharing speed)"
            ));
            continue;
        }
        let name = volume_name(&request.run, &format!("deps-{n}"));
        if let Err(e) = create_volume(docker, &name, request.labels).await {
            release(docker, &prepared).await;
            return Err(e);
        }
        prepared.volumes.push(name.clone());
        log(&format!("{dir} is on the run's volume {name}"));
        prepared.mounts.push(Mount {
            source: Source::Volume(name),
            target: format!("{WORKSPACE}/{}", dir.trim_end_matches('/')),
            read_only: false,
        });
    }
    Ok(prepared)
}

/// Removes the run's volumes (failures are left to the orphan sweep).
pub async fn release(docker: &Docker, prepared: &Prepared) {
    for v in &prepared.volumes {
        let _ = docker
            .remove_volume(v, None::<bollard::query_parameters::RemoveVolumeOptions>)
            .await;
    }
}

/// Writes `worktree` as a tar to `out`: regular files, directories and symlinks, `.git` and
/// other kinds of file left out, every entry owned by `owner` with its mode and time kept.
/// Paths are relative (`src/app.php`); long ones get GNU long-name records.
pub fn write_tar(worktree: &Path, owner: (u64, u64), out: impl Write) -> io::Result<u64> {
    let mut tar = tar::Builder::new(out);
    tar.follow_symlinks(false);
    let mut count = 0u64;
    let mut stack: Vec<PathBuf> = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let mut entries: Vec<_> =
            std::fs::read_dir(worktree.join(&rel))?.collect::<Result<_, _>>()?;
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name();
            if name == ".git" {
                continue;
            }
            let path = rel.join(&name);
            let meta = std::fs::symlink_metadata(entry.path())?;
            let kind = meta.file_type();
            let mut header = tar::Header::new_gnu();
            header.set_metadata_in_mode(&meta, tar::HeaderMode::Complete);
            header.set_uid(owner.0);
            header.set_gid(owner.1);
            let _ = header.set_username("");
            let _ = header.set_groupname("");
            if kind.is_dir() {
                header.set_size(0);
                tar.append_data(&mut header, &path, io::empty())?;
                stack.push(path);
            } else if kind.is_symlink() {
                let target = std::fs::read_link(entry.path())?;
                header.set_size(0);
                tar.append_link(&mut header, &path, &target)?;
            } else if kind.is_file() {
                let file = std::fs::File::open(entry.path())?;
                tar.append_data(&mut header, &path, file)?;
            } else {
                continue;
            }
            count += 1;
        }
    }
    tar.into_inner()?.flush()?;
    Ok(count)
}

/// Bytes written to `tx` in chunks.
struct Channel(tokio::sync::mpsc::Sender<Bytes>);

impl Write for Channel {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0
            .blocking_send(Bytes::copy_from_slice(buf))
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "the upload stopped"))?;
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Copies the worktree into `volume` through a container that is created, never started,
/// and removed.
async fn copy_into(
    docker: &Docker,
    request: &Request<'_>,
    volume: &str,
    token: &CancelToken,
) -> Result<(), RpcError> {
    let name = format!("{volume}-copy");
    let mut labels = request.labels.map();
    labels.insert("dev.veltrix.purpose".into(), "workspace-copy".into());
    docker
        .create_container(
            Some(CreateContainerOptions {
                name: Some(name.clone()),
                ..Default::default()
            }),
            ContainerCreateBody {
                image: Some(request.image.to_owned()),
                labels: Some(labels),
                network_disabled: Some(true),
                host_config: Some(HostConfig {
                    mounts: Some(vec![DockerMount {
                        target: Some(WORKSPACE.into()),
                        source: Some(volume.into()),
                        typ: Some(MountType::VOLUME),
                        ..Default::default()
                    }]),
                    network_mode: Some("none".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .await
        .map_err(|e| failed(format!("the copy container: {e}")))?;
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Bytes>(QUEUE);
    let worktree = request.worktree.to_path_buf();
    let owner = request.owner.unwrap_or((0, 0));
    let writer = tokio::task::spawn_blocking(move || {
        write_tar(
            &worktree,
            owner,
            io::BufWriter::with_capacity(256 * 1024, Channel(tx)),
        )
    });
    let body = futures_util::stream::poll_fn(move |cx| rx.poll_recv(cx));
    let upload = docker.upload_to_container(
        &name,
        Some(UploadToContainerOptions {
            path: WORKSPACE.into(),
            no_overwrite_dir_non_dir: Some("true".into()),
            ..Default::default()
        }),
        bollard::body_stream(body),
    );
    let uploaded = tokio::select! {
        r = upload => r.map_err(|e| failed(format!("copying the worktree: {e}"))),
        reason = token.cancelled() => Err(Cancelled { reason }.into()),
    };
    let written = writer.await;
    let _ = docker
        .remove_container(
            &name,
            Some(RemoveContainerOptions {
                force: true,
                ..Default::default()
            }),
        )
        .await;
    uploaded?;
    match written {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(e)) => Err(failed(format!("reading the worktree: {e}"))),
        Err(e) => Err(failed(e.to_string())),
    }
}

#[cfg(test)]
mod tests;
