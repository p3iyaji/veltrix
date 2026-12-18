//! Per-project package caches (Engine Spec §11.4; E18-03, owner decisions 2026-12-14).
//!
//! - One named volume per project and package manager: `veltrix-cache-<project>-composer`,
//!   `-npm`, `-pnpm`, `-yarn`. Never shared between projects.
//! - [`mounts`] gives each a mount under `/veltrix-cache/<manager>` and the environment that
//!   points the tool at it. The job's profile (E18-01) makes them read-write for installs and
//!   read-only otherwise.
//! - [`ensure`] creates missing volumes, labelled with the install, the project and the
//!   manager, but never with a job or run, so the orphan sweep leaves them alone. On native
//!   Linux, where jobs run as the user, a new volume is handed to the user's UID:GID by a
//!   one-off helper: busybox as root with only `CHOWN`, no network, only that volume mounted.
//! - [`clear`] (*Clear caches*) removes the project's cache volumes and every derived job
//!   image (E18-02; they're shared, and rebuilt when next needed). If a container is using one
//!   of the volumes, nothing is removed (`CACHE_IN_USE`).
//! - The pipeline's per-stage `cache:` directories are the executor's (E20).

use std::collections::HashMap;

use bollard::Docker;
use bollard::models::{
    ContainerCreateBody, HostConfig, Mount as DockerMount, MountType, VolumeCreateRequest,
};
use bollard::query_parameters::{
    CreateContainerOptions, ListContainersOptions, ListVolumesOptions, RemoveContainerOptions,
    RemoveImageOptions, WaitContainerOptions,
};
use futures_util::StreamExt;
use serde_json::json;

use super::container::{Host, LABEL_INSTALL, LABEL_PROJECT, Mount, Source, runtime_error};
use crate::cancel::CancelToken;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::uuid_string;

/// The label naming a cache volume's package manager.
pub const LABEL_CACHE: &str = "dev.veltrix.cache";
/// Where caches are mounted in job containers.
pub const ROOT: &str = "/veltrix-cache";

/// A package manager with a cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Manager {
    Composer,
    Npm,
    Pnpm,
    Yarn,
}

impl Manager {
    pub const ALL: [Manager; 4] = [Self::Composer, Self::Npm, Self::Pnpm, Self::Yarn];

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.as_str() == s)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Composer => "composer",
            Self::Npm => "npm",
            Self::Pnpm => "pnpm",
            Self::Yarn => "yarn",
        }
    }

    /// Where the cache is in the container.
    pub fn target(self) -> String {
        format!("{ROOT}/{}", self.as_str())
    }

    /// The variables that point the tool at [`Manager::target`]. pnpm reads `npm_config_*`;
    /// Yarn 1 reads `YARN_CACHE_FOLDER`, Yarn 2+ also keeps its global cache in
    /// `YARN_GLOBAL_FOLDER`.
    pub fn env(self) -> Vec<String> {
        let t = self.target();
        match self {
            Self::Composer => vec![format!("COMPOSER_CACHE_DIR={t}")],
            Self::Npm => vec![format!("npm_config_cache={t}")],
            Self::Pnpm => vec![format!("npm_config_store_dir={t}/store")],
            Self::Yarn => vec![
                format!("YARN_CACHE_FOLDER={t}/cache"),
                format!("YARN_GLOBAL_FOLDER={t}"),
            ],
        }
    }
}

/// `veltrix-cache-<project>-<manager>`.
pub fn volume(project: &[u8; 16], manager: Manager) -> String {
    format!(
        "veltrix-cache-{}-{}",
        uuid_string(project),
        manager.as_str()
    )
}

/// The cache mounts and environment for a job of `project` that uses `managers`.
pub fn mounts(project: &[u8; 16], managers: &[Manager]) -> (Vec<Mount>, Vec<String>) {
    let mut list: Vec<Manager> = managers.to_vec();
    list.sort();
    list.dedup();
    let mounts = list
        .iter()
        .map(|m| Mount {
            source: Source::Volume(volume(project, *m)),
            target: m.target(),
            read_only: false,
        })
        .collect();
    let env = list.iter().flat_map(|m| m.env()).collect();
    (mounts, env)
}

fn labels(install: &str, project: &[u8; 16], manager: Manager) -> HashMap<String, String> {
    HashMap::from([
        (LABEL_INSTALL.to_owned(), install.to_owned()),
        (LABEL_PROJECT.to_owned(), uuid_string(project)),
        (LABEL_CACHE.to_owned(), manager.as_str().to_owned()),
    ])
}

/// Creates the project's missing cache volumes for `managers`; on native Linux, hands each new
/// one to the user. `platform` picks the helper image. Returns the volumes created.
pub async fn ensure(
    docker: &Docker,
    host: &Host,
    install: &str,
    project: &[u8; 16],
    managers: &[Manager],
    platform: &str,
    token: &CancelToken,
) -> Result<Vec<String>, RpcError> {
    let mut created = Vec::new();
    for m in managers {
        let name = volume(project, *m);
        if docker.inspect_volume(&name).await.is_ok() {
            continue;
        }
        docker
            .create_volume(VolumeCreateRequest {
                name: Some(name.clone()),
                labels: Some(labels(install, project, *m)),
                ..Default::default()
            })
            .await
            .map_err(runtime_error)?;
        if let (true, Some(owner)) = (host.native_linux, host.uid_gid)
            && let Err(e) = chown(docker, install, &name, owner, platform, token).await
        {
            // A volume the user can't write is worse than none: take it away again.
            let _ = docker
                .remove_volume(
                    &name,
                    None::<bollard::query_parameters::RemoveVolumeOptions>,
                )
                .await;
            return Err(e);
        }
        created.push(name);
    }
    Ok(created)
}

/// Runs the one-off helper that makes `volume`'s top folder `owner`'s (native Linux, where
/// jobs run as the user and new volumes belong to root). Also for a run's artefacts volume
/// (E20-03).
pub(crate) async fn chown(
    docker: &Docker,
    install: &str,
    volume: &str,
    owner: (u32, u32),
    platform: &str,
    token: &CancelToken,
) -> Result<(), RpcError> {
    let image = super::image::ensure(
        docker,
        &super::check::probe_image(),
        platform,
        token,
        &|_| {},
    )
    .await?;
    let name = format!("{volume}-chown");
    let body = ContainerCreateBody {
        image: Some(image.image_id.clone()),
        cmd: Some(vec![
            "chown".into(),
            format!("{}:{}", owner.0, owner.1),
            "/cache".into(),
        ]),
        user: Some("0:0".into()),
        network_disabled: Some(true),
        labels: Some(HashMap::from([(
            LABEL_INSTALL.to_owned(),
            install.to_owned(),
        )])),
        host_config: Some(HostConfig {
            privileged: Some(false),
            cap_drop: Some(vec!["ALL".into()]),
            cap_add: Some(vec!["CHOWN".into()]),
            security_opt: Some(vec!["no-new-privileges:true".into()]),
            network_mode: Some("none".into()),
            pids_limit: Some(16),
            memory: Some(64 * 1024 * 1024),
            mounts: Some(vec![DockerMount {
                target: Some("/cache".into()),
                source: Some(volume.to_owned()),
                typ: Some(MountType::VOLUME),
                read_only: Some(false),
                ..Default::default()
            }]),
            ..Default::default()
        }),
        ..Default::default()
    };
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
    let result = async {
        docker
            .start_container(
                &name,
                None::<bollard::query_parameters::StartContainerOptions>,
            )
            .await
            .map_err(runtime_error)?;
        let mut wait = docker.wait_container(&name, None::<WaitContainerOptions>);
        let code = match wait.next().await {
            Some(Ok(r)) => r.status_code,
            // Bollard reports a non-zero exit as an error carrying the code.
            Some(Err(bollard::errors::Error::DockerContainerWaitError { code, .. })) => code,
            Some(Err(e)) => return Err(runtime_error(e)),
            None => -1,
        };
        if code != 0 {
            return Err(RpcError::veltrix(
                "RUNTIME_CAPABILITY_MISSING",
                format!("the cache volume {volume} couldn't be given to your user (exit {code})"),
                json!({}),
            ));
        }
        Ok(())
    }
    .await;
    let _ = docker
        .remove_container(
            &name,
            Some(RemoveContainerOptions {
                force: true,
                ..Default::default()
            }),
        )
        .await;
    result
}

/// What *Clear caches* removed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cleared {
    pub volumes: Vec<String>,
    pub images: Vec<String>,
}

/// The project's cache volumes on the runtime, this install's only.
pub async fn project_volumes(
    docker: &Docker,
    install: &str,
    project: &[u8; 16],
) -> Result<Vec<String>, RpcError> {
    let filters = HashMap::from([(
        "label".to_owned(),
        vec![
            format!("{LABEL_INSTALL}={install}"),
            format!("{LABEL_PROJECT}={}", uuid_string(project)),
            LABEL_CACHE.to_owned(),
        ],
    )]);
    let mut names: Vec<String> = docker
        .list_volumes(Some(ListVolumesOptions {
            filters: Some(filters),
        }))
        .await
        .map_err(runtime_error)?
        .volumes
        .unwrap_or_default()
        .into_iter()
        .map(|v| v.name)
        .collect();
    names.sort();
    Ok(names)
}

/// *Clear caches*: the project's cache volumes, then every derived job image. Refused with
/// `CACHE_IN_USE`, removing nothing, while any container uses one of the volumes.
pub async fn clear(
    docker: &Docker,
    install: &str,
    project: &[u8; 16],
) -> Result<Cleared, RpcError> {
    let volumes = project_volumes(docker, install, project).await?;
    for v in &volumes {
        let users = docker
            .list_containers(Some(ListContainersOptions {
                all: true,
                filters: Some(HashMap::from([("volume".to_owned(), vec![v.clone()])])),
                ..Default::default()
            }))
            .await
            .map_err(runtime_error)?;
        if !users.is_empty() {
            return Err(RpcError::veltrix(
                "CACHE_IN_USE",
                "a run of this project is using its caches",
                json!({ "volume": v }),
            ));
        }
    }
    let mut cleared = Cleared::default();
    for v in volumes {
        if docker
            .remove_volume(&v, None::<bollard::query_parameters::RemoveVolumeOptions>)
            .await
            .is_ok()
        {
            cleared.volumes.push(v);
        }
    }
    for tag in super::derived::list(docker).await? {
        // Not forced: an image a container still uses stays, and is cleared next time.
        if docker
            .remove_image(&tag, None::<RemoveImageOptions>, None)
            .await
            .is_ok()
        {
            cleared.images.push(tag);
        }
    }
    Ok(cleared)
}

#[cfg(test)]
mod tests;
