//! Guided runtime setup, `runtime.guide` (UX S-01, flow F-1; Engine Spec §10.2; E08-07).
//!
//! Structured guidance built from detection and the cached capability report, for the
//! onboarding screen (E09-05) and `doctor` to render (owner decision 2026-12-02):
//!
//! - **state:** `missing` (nothing answers), `too_old` (API older than 1.41), `unchecked` (no
//!   capability report yet), `unusable` (a required capability failed) or `ready`;
//! - **options:** runtimes to install for this OS, **free and open-source first** (owner
//!   decision 2026-12-02), each with a licence note, link and install hint. The Docker Desktop
//!   and OrbStack notes describe paid terms for commercial use and ask the user to check the
//!   vendor's current terms;
//! - **fixes:** for each failed capability with guidance, the steps **for the product in use**,
//!   with the folder to share where it matters. VELTRIX explains; the user applies them (owner
//!   decision 2026-12-02).

use serde_json::{Value, json};

use super::Info;

/// A runtime found by detection: where it was found (`Colima`, `context:<name>`, …) and what
/// it reported.
#[derive(Debug, Clone, Copy)]
pub struct Found<'a> {
    pub source: &'a str,
    pub info: &'a Info,
}

/// What the guide is built from.
#[derive(Debug, Clone, Copy)]
pub struct Facts<'a> {
    /// `macos`, `windows` or `linux`.
    pub os: &'a str,
    /// The runtime in use.
    pub selected: Option<Found<'a>>,
    /// The first runtime that answered but is too old, when none is in use.
    pub too_old: Option<Found<'a>>,
    /// Some runtime was found but isn't answering (installed, not started).
    pub installed_not_running: bool,
    /// The cached capability report of the runtime in use (`runtime.check`).
    pub report: Option<&'a Value>,
    /// The folder job containers mount: `<data>/worktrees`.
    pub folder: &'a str,
}

/// The products the guide knows how to talk about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Product {
    DockerDesktop,
    OrbStack,
    Colima,
    RancherDesktop,
    /// A Podman machine (macOS, Windows) or Podman on Linux.
    Podman,
    /// Docker Engine on Linux (rootful or rootless).
    DockerEngine,
    Other,
}

impl Product {
    /// From the detection source first (the socket says which product made it), then the
    /// product the runtime reports.
    pub fn of(found: Found<'_>) -> Self {
        let s = found.source.to_ascii_lowercase();
        let p = found.info.product.to_ascii_lowercase();
        let has = |w: &str| s.contains(w) || p.contains(w);
        if has("docker desktop") {
            Self::DockerDesktop
        } else if has("orbstack") {
            Self::OrbStack
        } else if has("colima") {
            Self::Colima
        } else if has("rancher") {
            Self::RancherDesktop
        } else if has("podman") {
            Self::Podman
        } else if p.contains("docker engine") || s == "docker" || s.starts_with("docker (") {
            Self::DockerEngine
        } else {
            Self::Other
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::DockerDesktop => "Docker Desktop",
            Self::OrbStack => "OrbStack",
            Self::Colima => "Colima",
            Self::RancherDesktop => "Rancher Desktop",
            Self::Podman => "Podman",
            Self::DockerEngine => "Docker Engine",
            Self::Other => "your container runtime",
        }
    }
}

const DOCKER_DESKTOP_LICENCE: &str = "Free for personal use, education, non-commercial open-source projects and small businesses (fewer than 250 employees and less than US$10 million in annual revenue). Larger organisations need a paid Docker subscription. Check Docker's current terms.";
const ORBSTACK_LICENCE: &str = "Free for personal, non-commercial use. Commercial use needs a paid licence. Check OrbStack's current terms.";

fn option(
    id: &str,
    name: &str,
    licence: &str,
    licence_note: &str,
    url: &str,
    install: &str,
) -> Value {
    json!({
        "id": id,
        "name": name,
        "licence": licence,
        "licence_note": licence_note,
        "url": url,
        "install": install,
    })
}

/// Runtimes to install on `os`, free and open-source first.
pub fn options(os: &str) -> Vec<Value> {
    let colima = option(
        "colima",
        "Colima",
        "open_source",
        "Free and open source (MIT).",
        "https://github.com/abiosoft/colima",
        "With Homebrew: brew install colima docker docker-buildx, link the buildx plugin into ~/.docker/cli-plugins as Homebrew explains, then run colima start.",
    );
    let rancher = option(
        "rancher_desktop",
        "Rancher Desktop",
        "open_source",
        "Free and open source (Apache 2.0).",
        "https://rancherdesktop.io",
        "Install it, then choose the dockerd (moby) container engine in its Preferences.",
    );
    let podman_desktop = option(
        "podman_desktop",
        "Podman Desktop",
        "open_source",
        "Free and open source (Apache 2.0).",
        "https://podman-desktop.io",
        "Install it and create a Podman machine. VELTRIX finds the machine's socket.",
    );
    let orbstack = option(
        "orbstack",
        "OrbStack",
        "free_personal",
        ORBSTACK_LICENCE,
        "https://orbstack.dev",
        "Install it and open it once.",
    );
    let docker_desktop = option(
        "docker_desktop",
        "Docker Desktop",
        "paid_for_larger_organisations",
        DOCKER_DESKTOP_LICENCE,
        "https://www.docker.com/products/docker-desktop/",
        "Install it and open it once.",
    );
    match os {
        "macos" => vec![colima, rancher, podman_desktop, orbstack, docker_desktop],
        "windows" => vec![rancher, podman_desktop, docker_desktop],
        _ => vec![
            option(
                "docker_engine",
                "Docker Engine",
                "open_source",
                "Free and open source (Apache 2.0).",
                "https://docs.docker.com/engine/install/",
                "Install it from Docker's repository for your distribution; rootless mode works too.",
            ),
            option(
                "podman",
                "Podman",
                "open_source",
                "Free and open source (Apache 2.0).",
                "https://podman.io/docs/installation",
                "Install podman, then start its API socket: systemctl --user enable --now podman.socket",
            ),
            docker_desktop,
        ],
    }
}

/// The steps for `guidance` on `product`.
pub fn steps(guidance: &str, product: Product, os: &str, folder: &str) -> Vec<String> {
    let again = "Then run the runtime check again.".to_owned();
    let name = product.name();
    let mut s: Vec<String> = match guidance {
        "share_data_folder" => match product {
            Product::DockerDesktop => vec![
                "Open Docker Desktop's Settings, then Resources, then File sharing.".into(),
                format!("Add {folder} (or a folder above it), then select Apply & restart."),
            ],
            Product::Colima => vec![
                "Stop Colima: colima stop".into(),
                format!(
                    "Start it with the folder shared: colima start --mount {folder}:w (or add the folder under mounts in ~/.colima/default/colima.yaml)."
                ),
            ],
            Product::RancherDesktop => vec![format!(
                "Add {folder} under Preferences, then Virtual Machine, then Volumes, and restart Rancher Desktop."
            )],
            Product::Podman if os != "linux" => vec![
                "A Podman machine's shared folders are fixed when the machine is created.".into(),
                format!(
                    "Recreate it with the folder: podman machine rm, then podman machine init -v {folder}:{folder}, then podman machine start."
                ),
            ],
            Product::OrbStack => vec![
                "OrbStack shares your Mac's folders automatically. Restart OrbStack.".into(),
                format!("If it still fails, check that you can read and write {folder}."),
            ],
            Product::DockerEngine | Product::Podman => vec![
                format!("Check that the container runtime's user can read and write {folder}."),
                "With SELinux enforcing, look for denials with: ausearch -m avc -ts recent"
                    .into(),
            ],
            Product::Other => vec![format!(
                "Add {folder} to the folders {name} shares with its virtual machine."
            )],
        },
        "update_runtime" => vec![format!(
            "Update {name} to a current version: VELTRIX needs Docker API 1.41 or later."
        )],
        "check_network" => vec![
            "VELTRIX couldn't download its small test image from Docker Hub.".into(),
            format!(
                "Check your internet connection, proxy and any registry mirror set in {name}."
            ),
        ],
        "enable_cgroups" => match (product, os) {
            (Product::DockerEngine | Product::Podman, "linux") => vec![
                "The runtime can't limit a container's memory or CPU.".into(),
                "For rootless Docker or Podman, delegate the cpu, memory and pids cgroup controllers to your user (systemd: Delegate=cpu memory pids), then restart the runtime.".into(),
            ],
            _ => vec![
                "The runtime can't limit a container's memory or CPU.".into(),
                format!("Update {name} and restart it."),
            ],
        },
        "install_cli" => match product {
            Product::Podman => vec!["Builds use the podman command, which wasn't found. Install Podman's command-line tool.".into()],
            Product::Colima => vec!["Builds use the docker command, which wasn't found. Install it: brew install docker docker-buildx".into()],
            _ => vec![format!(
                "Builds use the docker command, which wasn't found. It comes with {name}; check it is on your PATH."
            )],
        },
        "install_buildx" => vec![
            "Builds need Docker's buildx plugin; without it, build secrets are disabled.".into(),
            match product {
                Product::Colima => "Install it: brew install docker-buildx, then link it into ~/.docker/cli-plugins as Homebrew explains.".into(),
                _ => "Install the docker-buildx plugin for your system, or update the docker command-line tool.".into(),
            },
        ],
        "dns_fallback" => vec![
            "Containers on this runtime's internal networks can look up outside names, which could leak data from tests.".into(),
            "VELTRIX blocks those lookups for test steps with its own DNS server. If that doesn't work on this runtime, test steps are blocked with an explanation.".into(),
        ],
        "enable_emulation" => match product {
            Product::DockerDesktop => vec!["Turn on Rosetta or QEMU emulation for the other architecture in Docker Desktop's Settings, then General.".into()],
            Product::Colima => vec!["Restart Colima with emulation: colima stop, then colima start --vm-type vz --vz-rosetta".into()],
            Product::OrbStack => vec!["OrbStack emulates the other architecture by default; update and restart OrbStack.".into()],
            _ if os == "linux" => vec!["Install QEMU's user-mode emulators for your distribution (for example the qemu-user-static and binfmt-support packages).".into()],
            _ => vec![format!("Turn on emulation for the other architecture in {name}.")],
        },
        _ => vec![format!("See {name}'s documentation.")],
    };
    if guidance != "dns_fallback" {
        s.push(again);
    }
    s
}

fn title(guidance: &str) -> &'static str {
    match guidance {
        "share_data_folder" => "Share VELTRIX's folder with the runtime",
        "update_runtime" => "Update the runtime",
        "check_network" => "Let the runtime download images",
        "enable_cgroups" => "Allow resource limits",
        "install_cli" => "Install the runtime's command-line tool",
        "install_buildx" => "Install Docker's buildx plugin",
        "dns_fallback" => "Outside lookups from internal networks",
        "enable_emulation" => "Build for the other architecture",
        _ => "Fix the runtime",
    }
}

/// `runtime.guide`'s result.
pub fn guide(f: &Facts<'_>) -> Value {
    let (state, found) = match (f.selected, f.too_old, f.report) {
        (Some(s), _, None) => ("unchecked", Some(s)),
        (Some(s), _, Some(r)) if r["usable"] == true => ("ready", Some(s)),
        (Some(s), _, Some(_)) => ("unusable", Some(s)),
        (None, Some(t), _) => ("too_old", Some(t)),
        (None, None, _) => ("missing", None),
    };
    let product = found.map_or(Product::Other, Product::of);
    let name = found.map_or(String::new(), |x| {
        if product == Product::Other {
            x.info.product.clone()
        } else {
            product.name().to_owned()
        }
    });
    let (heading, explanation) = match state {
        "missing" => (
            "No container runtime is running".to_owned(),
            format!(
                "VELTRIX builds and tests your projects in containers, so it needs a container runtime. {}",
                if f.installed_not_running {
                    "One seems to be installed: start it, then check again. Or install one of the options below."
                } else {
                    "Install one of the options below, start it, then check again."
                }
            ),
        ),
        "too_old" => (
            format!("{name} is too old"),
            format!(
                "VELTRIX needs Docker API 1.41 or later; {name} {} offers {}. Update it, or install one of the options below.",
                found.map_or("", |x| x.info.version.as_str()),
                found.map_or("", |x| x.info.api_version.as_str())
            ),
        ),
        "unchecked" => (
            format!("Checking what {name} can do"),
            "VELTRIX hasn't checked this runtime yet. Run the runtime check.".to_owned(),
        ),
        "unusable" => (
            format!("{name} can't run VELTRIX's jobs yet"),
            "Some required checks failed. The fixes below say what to change.".to_owned(),
        ),
        _ => (
            format!("{name} is ready"),
            "Every required check passed.".to_owned(),
        ),
    };
    let mut fixes: Vec<Value> = f
        .report
        .and_then(|r| r["capabilities"].as_array())
        .into_iter()
        .flatten()
        .filter(|c| c["status"] == "failed")
        .filter_map(|c| {
            let g = c["guidance"].as_str()?;
            Some(json!({
                "capability": c["id"],
                "required": c["required"],
                "guidance": g,
                "title": title(g),
                "detail": c["detail"],
                "steps": steps(g, product, f.os, f.folder),
            }))
        })
        .collect();
    if state == "too_old" {
        fixes.insert(
            0,
            json!({
                "capability": "api_version",
                "required": "yes",
                "guidance": "update_runtime",
                "title": title("update_runtime"),
                "detail": format!("API {}", found.map_or("", |x| x.info.api_version.as_str())),
                "steps": steps("update_runtime", product, f.os, f.folder),
            }),
        );
    }
    let mut out = json!({
        "state": state,
        "title": heading,
        "explanation": explanation,
        "runtime": found.map(|x| json!({
            "product": x.info.product,
            "version": x.info.version,
            "source": x.source,
        })),
        "options": options(f.os),
        "fixes": fixes,
    });
    if product == Product::DockerDesktop {
        out["licence_note"] = json!(DOCKER_DESKTOP_LICENCE);
    } else if product == Product::OrbStack {
        out["licence_note"] = json!(ORBSTACK_LICENCE);
    }
    out
}

#[cfg(test)]
mod tests;
