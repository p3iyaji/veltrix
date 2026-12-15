//! Sandbox profiles per job type (Engine Spec §11.2, decision E16; E18-01, owner decisions
//! 2026-12-14).
//!
//! A [`Profile`] says, for one job container, which network it joins, whether the workspace is
//! read-only, and which of [`EXTRA_CAPS`] it gets back. [`Profile::spec`] turns it into a
//! [`Spec`] for [`super::container::run`], which still applies the §11.1 baseline and refuses
//! anything outside it.
//!
//! | Job | Network | Workspace | Extra capabilities |
//! |---|---|---|---|
//! | dependency install | egress | read-write | the five, if the image runs as root |
//! | static analysis | none | read-only | none |
//! | test, custom, static build | internal | read-write | none |
//! | vulnerability audit | egress | read-only | none |
//! | service container | internal | none | the five, if the image runs as root |
//! | migration test (the built image) | internal | none | none |
//!
//! - `custom` and `static_build` are profiled like tests (owner decision).
//! - A stage's `network` may narrow or widen its default (owner decision). A widening is kept
//!   in [`Profile::widened`], so the job log and readiness can say so.
//! - "Runs as root" comes from the image's configured user (empty, `root`, `0`, or `0:…`). On
//!   native Linux job containers run as the host user, so installs get no capabilities there.
//!   Service containers keep the image's own user everywhere (E18-05: they mount nothing of the
//!   user's, and database images switch to their own user), so they get them on native Linux
//!   too.
//! - Compatibility Level 2 runs an install job, then a test job, with those profiles.
//! - Image builds go through BuildKit, not a job container, so they have no profile here.

use bollard::Docker;

use super::container::{EXTRA_CAPS, Host, Labels, Mount, Network, RunNetworks, Source, Spec};
use crate::ipc::jsonrpc::RpcError;

/// The kinds of job container (§11.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JobType {
    DependencyInstall,
    StaticAnalysis,
    Test,
    VulnerabilityAudit,
    Custom,
    StaticBuild,
    Service,
    MigrationTest,
}

/// A network kind, before the run's network names are known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NetworkKind {
    None,
    Internal,
    Egress,
}

impl NetworkKind {
    /// The pipeline's `network` value.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "none" => Some(Self::None),
            "internal" => Some(Self::Internal),
            "egress" => Some(Self::Egress),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Internal => "internal",
            Self::Egress => "egress",
        }
    }
}

/// How a job sees the run's workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Workspace {
    ReadWrite,
    ReadOnly,
    /// Not mounted at all (service containers, the built image).
    Absent,
}

impl JobType {
    /// The job type of a pipeline stage that runs commands in a container. `None` for stages
    /// that don't (`image_build`, `deployment`, `manual_approval`), and for
    /// `compatibility_check`, which runs an install job and then a test job.
    pub fn of_stage(stage_type: &str) -> Option<Self> {
        match stage_type {
            "dependency_install" => Some(Self::DependencyInstall),
            "static_analysis" => Some(Self::StaticAnalysis),
            "test" => Some(Self::Test),
            "vulnerability_audit" => Some(Self::VulnerabilityAudit),
            "custom" => Some(Self::Custom),
            "static_build" => Some(Self::StaticBuild),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::DependencyInstall => "dependency_install",
            Self::StaticAnalysis => "static_analysis",
            Self::Test => "test",
            Self::VulnerabilityAudit => "vulnerability_audit",
            Self::Custom => "custom",
            Self::StaticBuild => "static_build",
            Self::Service => "service",
            Self::MigrationTest => "migration_test",
        }
    }

    /// The §11.2 network.
    pub fn default_network(self) -> NetworkKind {
        match self {
            Self::DependencyInstall | Self::VulnerabilityAudit => NetworkKind::Egress,
            Self::StaticAnalysis => NetworkKind::None,
            Self::Test | Self::Custom | Self::StaticBuild | Self::Service | Self::MigrationTest => {
                NetworkKind::Internal
            }
        }
    }

    pub fn workspace(self) -> Workspace {
        match self {
            Self::DependencyInstall | Self::Test | Self::Custom | Self::StaticBuild => {
                Workspace::ReadWrite
            }
            Self::StaticAnalysis | Self::VulnerabilityAudit => Workspace::ReadOnly,
            Self::Service | Self::MigrationTest => Workspace::Absent,
        }
    }

    /// Whether the job may get [`EXTRA_CAPS`] back when its image runs as root: installs
    /// write files as other users, and service images drop to their own user at start.
    fn root_caps(self) -> bool {
        matches!(self, Self::DependencyInstall | Self::Service)
    }

    /// Whether a stage of this type may set `network` (service containers and the migration
    /// test aren't stages).
    fn is_stage(self) -> bool {
        !matches!(self, Self::Service | Self::MigrationTest)
    }
}

/// One job container's sandbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub job: JobType,
    pub network: NetworkKind,
    pub workspace: Workspace,
    pub extra_caps: Vec<String>,
    /// The default network, when the stage widened it (`none` → `internal` → `egress`).
    pub widened: Option<NetworkKind>,
}

/// Whether an image's configured user is root.
pub fn runs_as_root(user: Option<&str>) -> bool {
    let user = user.unwrap_or("").trim();
    let name = user.split(':').next().unwrap_or("");
    name.is_empty() || name == "root" || name == "0"
}

/// The image's configured user (`Config.User`), from the runtime.
pub async fn image_user(docker: &Docker, image: &str) -> Result<Option<String>, RpcError> {
    let inspect = docker
        .inspect_image(
            image,
            None::<bollard::query_parameters::InspectImageOptions>,
        )
        .await
        .map_err(|e| {
            RpcError::veltrix(
                "RUNTIME_IMAGE_PULL_FAILED",
                format!("image {image} couldn't be inspected: {e}"),
                serde_json::json!({}),
            )
        })?;
    Ok(inspect
        .config
        .and_then(|c| c.user)
        .filter(|u| !u.is_empty()))
}

/// The profile of a `job` whose stage asked for `requested` (or nothing), with an image whose
/// configured user is `image_user`, on `host`.
pub fn profile(
    job: JobType,
    requested: Option<NetworkKind>,
    image_user: Option<&str>,
    host: &Host,
) -> Profile {
    let default = job.default_network();
    let network = match requested {
        Some(n) if job.is_stage() => n,
        _ => default,
    };
    let as_root = match job {
        // Services keep the image's user, whatever the runtime.
        JobType::Service => true,
        _ => !host.native_linux,
    };
    let extra_caps = if job.root_caps() && as_root && runs_as_root(image_user) {
        EXTRA_CAPS.iter().map(|c| (*c).to_owned()).collect()
    } else {
        Vec::new()
    };
    Profile {
        job,
        network,
        workspace: job.workspace(),
        extra_caps,
        widened: (network > default).then_some(default),
    }
}

/// What a job container runs, apart from its sandbox.
#[derive(Debug, Clone)]
pub struct Job {
    pub image: String,
    pub cmd: Vec<String>,
    pub env: Vec<String>,
    pub workdir: Option<String>,
    /// The workspace's mounts (`workspace::prepare`): the worktree or its volume, and the
    /// dependency volumes.
    pub workspace: Vec<Mount>,
    /// Per-project cache volumes (§11.4).
    pub caches: Vec<Mount>,
    pub memory: Option<i64>,
    pub nano_cpus: Option<i64>,
    pub labels: Labels,
}

impl Profile {
    /// The line the job log gets when the stage widened its network.
    pub fn notice(&self) -> Option<String> {
        self.widened.map(|default| {
            format!(
                "this {} stage uses the {} network instead of its default, {}",
                self.job.as_str(),
                self.network.as_str(),
                default.as_str()
            )
        })
    }

    /// The container [`Spec`] for `job` on the run's `networks`. `dns` is the run's refusing
    /// resolver (E08-09), used on the internal network only. Workspace mounts are read-only
    /// when the profile says so and left out when it has none; caches are read-write for
    /// installs only (§11.4).
    pub fn spec(&self, job: Job, networks: &RunNetworks, dns: Option<&str>) -> Spec {
        let mut mounts = Vec::new();
        match self.workspace {
            Workspace::Absent => {}
            Workspace::ReadWrite | Workspace::ReadOnly => {
                let ro = self.workspace == Workspace::ReadOnly;
                mounts.extend(job.workspace.into_iter().map(|m| Mount {
                    read_only: ro || m.read_only,
                    ..m
                }));
                let install = self.job == JobType::DependencyInstall;
                mounts.extend(
                    job.caches
                        .into_iter()
                        .filter(|m| matches!(m.source, Source::Volume(_)))
                        .map(|m| Mount {
                            read_only: !install,
                            ..m
                        }),
                );
            }
        }
        let network = match self.network {
            NetworkKind::None => Network::None,
            NetworkKind::Internal => Network::Internal(networks.internal.clone()),
            NetworkKind::Egress => Network::Egress(networks.egress.clone()),
        };
        Spec {
            image: job.image,
            cmd: job.cmd,
            env: job.env,
            workdir: job.workdir,
            mounts,
            network,
            extra_caps: self.extra_caps.clone(),
            memory: job.memory,
            nano_cpus: job.nano_cpus,
            labels: job.labels,
            dns: (self.network == NetworkKind::Internal)
                .then(|| dns.map(str::to_owned))
                .flatten(),
        }
    }
}

#[cfg(test)]
mod tests;
