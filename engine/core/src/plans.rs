//! Change plans (Deployment Spec §5; Engine Spec §7.5; FR-19; E26-02, owner decisions
//! 2026-12-23).
//!
//! - **Templates** are Rust code in the engine, like remote actions ([`TEMPLATES`]): from the
//!   server's latest inspection they produce steps, each a `change` remote action with its
//!   parameters, whether it's privileged, its risk, the read action that verifies it, and its
//!   reverse. Packs add templates in their stories (E26-03); this story ships `veltrix-root`.
//! - **Creating** a plan stores it (`change_plans`, `change_plan_steps`, both immutable) with
//!   `commands_preview`, the exact argv each step runs (rendered by the same code that runs it,
//!   FR-19 rule 2), its `plan_hash`, and the inspection hash it's based on; then asks for an
//!   approval (subject `change_plan`, bound to the plan hash, the inspection hash and the
//!   server) that expires after 24 hours. `draft → proposed`.
//! - **Approving** is high-risk: the core's native dialog shows the purpose and every command,
//!   privileged steps apart (FR-19 rule 5). An approved plan doesn't expire (§7.4).
//! - **Applying** is a `changeplan.apply` job: the server is inspected again first; a changed
//!   inspection hash invalidates the plan and its approval. Then the approval is used once and
//!   each step runs: verify (skip if already satisfied), run, verify again. Every step's outcome
//!   is recorded (`change_plan_step_runs`). The first failure stops the plan (`failed`); nothing
//!   is undone automatically (owner decision), and applying a new plan later skips what's done.
//! - **sudo passwords** for privileged steps come from the page (AR-10) and are kept in memory,
//!   for that one job only ([`Passwords`]); never in the job's stored input.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use secrecy::SecretString;
use serde_json::{Map, Value, json};

use crate::approvals;
use crate::audit::{self, AuditEvent};
use crate::db::Database;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::uuid_string;
use crate::joblogs::Stream;
use crate::jobs::{JobContext, JobFuture, JobRunner, Resource, Submission};
use crate::state::{Entity, StateMachines};

pub const APPLY_KIND: &str = "changeplan.apply";
/// How long a proposed plan waits for approval.
pub const PROPOSED_FOR: Duration = Duration::from_secs(24 * 60 * 60);
/// The folders plans may change.
pub const ROOTS: &[&str] = &["/srv/veltrix"];

fn db_error(e: crate::db::DbError) -> RpcError {
    RpcError::veltrix(e.code(), e.to_string(), json!({}))
}

fn internal(e: impl std::fmt::Display) -> RpcError {
    RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({}))
}

/// One step a template produces.
#[derive(Debug, Clone, PartialEq)]
pub struct StepSpec {
    pub key: &'static str,
    pub description: String,
    pub action: &'static str,
    pub params: Map<String, Value>,
    pub privileged: bool,
    pub risk: &'static str,
    /// The read action (and parameters) that says whether the step is satisfied.
    pub verify: Option<(&'static str, Map<String, Value>)>,
    pub reverse: Option<&'static str>,
}

/// Builds a template's steps from inspection facts and template params.
pub type StepsFn = fn(&Value, &Map<String, Value>) -> Result<Vec<StepSpec>, RpcError>;

/// A plan template.
#[derive(Debug, Clone, Copy)]
pub struct Template {
    pub name: &'static str,
    pub version: &'static str,
    pub purpose: &'static str,
    /// The steps for a server with these inspection `facts` and template `params`.
    pub steps: StepsFn,
    /// Needs the server's deploy key: creating the plan makes one if there's none, and gives
    /// the template `user` (the deploy user) and `key` (its public key) as params.
    pub deploy_key: bool,
    /// A catalogue image the plan uses (`images.json` key): creating the plan gives the
    /// template `image`, that image pinned by its index digest from the installed catalogue.
    pub image: Option<&'static str>,
}

/// Not a remote action: log in as the deploy user with its key and run `true`, over its own
/// connection, so a bootstrap proves the deploy user works (E26-03).
pub const PROVE_DEPLOY_LOGIN: &str = "ssh.prove_deploy_login";

fn path(p: &str) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("path".into(), json!(p));
    m
}

fn veltrix_root(_: &Value, _: &Map<String, Value>) -> Result<Vec<StepSpec>, RpcError> {
    let mut params = path("/srv/veltrix");
    params.insert("mode".into(), json!("755"));
    Ok(vec![StepSpec {
        key: "srv.root",
        description: "Create /srv/veltrix, where VELTRIX keeps apps and their files".into(),
        action: "fs.mkdir",
        params,
        privileged: true,
        risk: "low",
        verify: Some(("fs.exists", path("/srv/veltrix"))),
        reverse: None,
    }])
}

fn text<'a>(params: &'a Map<String, Value>, k: &str) -> Result<&'a str, RpcError> {
    params.get(k).and_then(Value::as_str).ok_or_else(|| {
        RpcError::veltrix(
            "CHANGE_PLAN_PARAM_INVALID",
            format!("{k} is missing"),
            json!({ "param": k }),
        )
    })
}

/// `bootstrap` (Deployment Spec §3.2, §5.2; E26-03, owner decisions 2026-12-27): the deploy
/// user, its key, /srv/veltrix owned by it (0750, §3.3) and, on a Docker host, the `docker`
/// group (disclosed: root-equivalent, DP11); then a login as that user proves it works.
fn bootstrap(facts: &Value, params: &Map<String, Value>) -> Result<Vec<StepSpec>, RpcError> {
    let user = text(params, "user")?.to_owned();
    let key = text(params, "key")?.to_owned();
    let p = |pairs: &[(&str, &str)]| -> Map<String, Value> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), json!(v)))
            .collect()
    };
    let mut steps = vec![
        StepSpec {
            key: "user.create",
            description: format!("Create the deploy user {user}, who runs deployments"),
            action: "user.create",
            params: p(&[("user", &user)]),
            privileged: true,
            risk: "medium",
            verify: Some(("user.exists", p(&[("user", &user)]))),
            reverse: None,
        },
        StepSpec {
            key: "user.key",
            description: format!(
                "Let VELTRIX log in as {user} with the server's deploy key (kept only in VELTRIX's vault)"
            ),
            action: "user.authorize_key",
            params: p(&[("user", &user), ("key", &key)]),
            privileged: true,
            risk: "medium",
            verify: Some(("user.has_key", p(&[("user", &user), ("key", &key)]))),
            reverse: None,
        },
        StepSpec {
            key: "srv.owned",
            description: format!(
                "Give {user} /srv/veltrix, where apps and their files live (mode 750)"
            ),
            action: "fs.own_dir",
            params: p(&[("path", "/srv/veltrix"), ("user", &user), ("mode", "750")]),
            privileged: true,
            risk: "low",
            verify: Some((
                "fs.owned",
                p(&[("path", "/srv/veltrix"), ("user", &user), ("mode", "750")]),
            )),
            reverse: None,
        },
    ];
    if facts["docker"]["installed"] == true {
        steps.push(StepSpec {
            key: "user.docker",
            description: format!(
                "Add {user} to the docker group so it can run the app's containers. This makes {user} effectively root on this server: the docker group can control the whole machine (rootless Docker comes later)"
            ),
            action: "user.add_group",
            params: p(&[("user", &user), ("group", "docker")]),
            privileged: true,
            risk: "high",
            verify: Some(("user.in_group", p(&[("user", &user), ("group", "docker")]))),
            reverse: None,
        });
    }
    steps.push(StepSpec {
        key: "user.login",
        description: format!("Log in as {user} with the deploy key, to prove it works"),
        action: PROVE_DEPLOY_LOGIN,
        params: p(&[("user", &user)]),
        privileged: false,
        risk: "low",
        verify: None,
        reverse: None,
    });
    Ok(steps)
}

/// Docker 24 or newer with the Compose plugin, from inspection facts.
fn docker_ready(facts: &Value) -> bool {
    facts["docker"]["installed"] == true
        && facts["docker"]["compose"].is_string()
        && facts["docker"]["version"]
            .as_str()
            .and_then(|v| v.split('.').next()?.parse::<u32>().ok())
            .is_some_and(|m| m >= 24)
}

/// `docker-host` (Deployment Spec §5.2; E26-03, owner decisions 2026-12-28): Docker from
/// Docker's own repository, with its signing key built into VELTRIX (never downloaded), then
/// the service enabled and a run of the pinned busybox image. The repository and install
/// steps are left out when Docker 24 or newer with Compose is already there. The deploy user,
/// once bootstrap has made it, joins the docker group (disclosed: root-equivalent, DP11).
fn docker_host(facts: &Value, params: &Map<String, Value>) -> Result<Vec<StepSpec>, RpcError> {
    let user = text(params, "deploy_user")?.to_owned();
    let os = facts["system"]["os_id"].as_str().unwrap_or("");
    let apt = match os {
        "ubuntu" | "debian" => true,
        "almalinux" | "rocky" | "rhel" => false,
        _ => {
            return Err(RpcError::veltrix(
                "CHANGE_PLAN_NOT_APPLICABLE",
                format!(
                    "the Docker host plan installs Docker on Ubuntu, Debian or AlmaLinux, and this server runs {}",
                    if os.is_empty() {
                        "an unknown system"
                    } else {
                        os
                    }
                ),
                json!({ "template": "docker-host", "os_id": os }),
            ));
        }
    };
    let none = Map::new;
    let ready = docker_ready(facts);
    let mut steps = Vec::new();
    if !ready {
        let (repo, verify, install, how) = if apt {
            (
                "docker.repo_apt",
                "docker.repo_apt_present",
                "docker.install_apt",
                "apt",
            )
        } else {
            (
                "docker.repo_dnf",
                "docker.repo_dnf_present",
                "docker.install_dnf",
                "dnf",
            )
        };
        steps.push(StepSpec {
            key: "docker.repo",
            description: format!(
                "Add Docker's {how} repository, signed with Docker's key as built into VELTRIX"
            ),
            action: repo,
            params: none(),
            privileged: true,
            risk: "medium",
            verify: Some((verify, none())),
            reverse: None,
        });
        steps.push(StepSpec {
            key: "docker.install",
            description: "Install Docker Engine, its CLI, containerd, Buildx and the Compose plugin from that repository".into(),
            action: install,
            params: none(),
            privileged: true,
            risk: "medium",
            verify: Some(("docker.installed", none())),
            reverse: None,
        });
    }
    steps.push(StepSpec {
        key: "docker.enable",
        description: "Start Docker, and start it again whenever the server boots".into(),
        action: "docker.enable",
        params: none(),
        privileged: true,
        risk: "low",
        verify: Some(("docker.active", none())),
        reverse: None,
    });
    steps.push(StepSpec {
        key: "docker.smoke",
        description: "Run a tiny test container (busybox, pinned by digest) to prove Docker works"
            .into(),
        action: "docker.smoke",
        params: none(),
        privileged: true,
        risk: "low",
        verify: None,
        reverse: None,
    });
    if facts["users"]["veltrix_user"] == true {
        let p = |pairs: &[(&str, &str)]| -> Map<String, Value> {
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), json!(v)))
                .collect()
        };
        steps.push(StepSpec {
            key: "user.docker",
            description: format!(
                "Add {user} to the docker group so it can run the app's containers. This makes {user} effectively root on this server: the docker group can control the whole machine (rootless Docker comes later)"
            ),
            action: "user.add_group",
            params: p(&[("user", &user), ("group", "docker")]),
            privileged: true,
            risk: "high",
            verify: Some(("user.in_group", p(&[("user", &user), ("group", "docker")]))),
            reverse: None,
        });
    }
    Ok(steps)
}

fn not_applicable(template: &str, why: String) -> RpcError {
    RpcError::veltrix(
        "CHANGE_PLAN_NOT_APPLICABLE",
        why,
        json!({ "template": template }),
    )
}

/// `edge-proxy` (Deployment Spec §3.4, §5.2; E26-03, owner decisions 2026-12-28): the shared
/// Caddy container, from the catalogue's image pinned by digest, which the server pulls. It
/// runs as UID 65532 with the deploy user's group and only `NET_BIND_SERVICE`; its admin API
/// stays inside the container. An active firewall gets 80/tcp, 443/tcp and 443/udp opened;
/// a disabled one is left alone, and nothing else (SSH included) is touched.
fn edge_proxy(facts: &Value, params: &Map<String, Value>) -> Result<Vec<StepSpec>, RpcError> {
    let user = text(params, "deploy_user")?.to_owned();
    let image = text(params, "image")?.to_owned();
    if !docker_ready(facts) {
        return Err(not_applicable(
            "edge-proxy",
            "the edge proxy runs on Docker: apply the Docker host plan first".into(),
        ));
    }
    if facts["users"]["veltrix_user"] != true {
        return Err(not_applicable(
            "edge-proxy",
            format!(
                "the edge proxy's files belong to the deploy user {user}: apply the bootstrap plan first"
            ),
        ));
    }
    let edge = facts["docker"]["edge_network"] == true;
    for port in ["80", "443"] {
        let p = &facts["ports"][port];
        if p["in_use"] != true {
            continue;
        }
        match p["process"].as_str() {
            Some("docker-proxy") if edge => {}
            Some(holder) => {
                return Err(not_applicable(
                    "edge-proxy",
                    format!(
                        "port {port} is used by {holder}; free it first (a takeover plan comes later)"
                    ),
                ));
            }
            None => {
                return Err(not_applicable(
                    "edge-proxy",
                    format!("port {port} is in use, and what holds it couldn't be read"),
                ));
            }
        }
    }
    let p = |pairs: &[(&str, &str)]| -> Map<String, Value> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), json!(v)))
            .collect()
    };
    let none = Map::new;
    let mut steps = Vec::new();
    for (key, dir, what) in [
        ("edge.dir", "/srv/veltrix/_edge", "the edge proxy's folder"),
        (
            "edge.sites",
            "/srv/veltrix/_edge/sites",
            "the folder for each environment's site file",
        ),
        (
            "edge.checks",
            "/srv/veltrix/_edge/checks",
            "the folder for one-time domain check tokens",
        ),
    ] {
        steps.push(StepSpec {
            key,
            description: format!("Create {dir}, {what}, owned by {user} (mode 750)"),
            action: "fs.own_dir",
            params: p(&[("path", dir), ("user", &user), ("mode", "750")]),
            privileged: true,
            risk: "low",
            verify: Some((
                "fs.owned",
                p(&[("path", dir), ("user", &user), ("mode", "750")]),
            )),
            reverse: None,
        });
    }
    steps.push(StepSpec {
        key: "edge.network",
        description: "Create the Docker network veltrix-edge, which each app's web container joins"
            .into(),
        action: "edge.network",
        params: none(),
        privileged: true,
        risk: "low",
        verify: Some(("edge.network_exists", none())),
        reverse: None,
    });
    steps.push(StepSpec {
        key: "edge.caddyfile",
        description: "Write the edge proxy's Caddyfile: a health check on port 80, and one site file per environment".into(),
        action: "edge.write_caddyfile",
        params: p(&[("user", &user)]),
        privileged: true,
        risk: "low",
        verify: Some(("edge.caddyfile_present", none())),
        reverse: None,
    });
    steps.push(StepSpec {
        key: "edge.compose",
        description: format!(
            "Write the edge proxy's compose file: Caddy {image}, not root, with only the right to use ports below 1024"
        ),
        action: "edge.write_compose",
        params: p(&[("user", &user), ("image", &image)]),
        privileged: true,
        risk: "low",
        verify: Some(("edge.compose_present", p(&[("user", &user), ("image", &image)]))),
        reverse: None,
    });
    steps.push(StepSpec {
        key: "edge.volumes",
        description: "Create the volumes for certificates and Caddy's settings, owned by Caddy's user".into(),
        action: "edge.volumes",
        params: p(&[("image", &image)]),
        privileged: true,
        risk: "low",
        verify: Some(("edge.volumes_ready", none())),
        reverse: None,
    });
    steps.push(StepSpec {
        key: "edge.up",
        description: "Start the edge proxy on ports 80 and 443 (Docker pulls the image by its digest)".into(),
        action: "edge.up",
        params: none(),
        privileged: true,
        risk: "medium",
        verify: Some(("edge.running", p(&[("image", &image)]))),
        reverse: None,
    });
    steps.push(StepSpec {
        key: "edge.check",
        description: "Check the edge proxy answers on port 80".into(),
        action: "edge.check",
        params: none(),
        privileged: true,
        risk: "low",
        verify: None,
        reverse: None,
    });
    let open = "Open ports 80 and 443 (TCP) and 443 (UDP, HTTP/3) in the firewall; SSH and the other rules stay as they are";
    if facts["firewall"]["ufw"] == "active" {
        steps.push(StepSpec {
            key: "firewall.web",
            description: format!("{open} (ufw)"),
            action: "firewall.open_web_ufw",
            params: none(),
            privileged: true,
            risk: "medium",
            verify: Some(("firewall.web_open_ufw", none())),
            reverse: None,
        });
    }
    if facts["firewall"]["firewalld"] == "running" {
        steps.push(StepSpec {
            key: "firewall.web",
            description: format!("{open} (firewalld)"),
            action: "firewall.open_web_firewalld",
            params: none(),
            privileged: true,
            risk: "medium",
            verify: Some(("firewall.web_open_firewalld", none())),
            reverse: None,
        });
    }
    Ok(steps)
}

/// The core plans, in the order a new server needs them (E26-06).
pub const CORE: &[&str] = &["bootstrap", "docker-host", "edge-proxy"];

/// Whether what core template `name` sets up is already on the server.
fn done(name: &str, facts: &Value) -> bool {
    match name {
        "bootstrap" => facts["users"]["veltrix_user"] == true,
        "docker-host" => docker_ready(facts),
        "edge-proxy" => {
            facts["docker"]["edge_network"] == true
                && ["80", "443"].iter().all(|p| {
                    facts["ports"][*p]["in_use"] == true
                        && facts["ports"][*p]["process"] == "docker-proxy"
                })
        }
        _ => false,
    }
}

/// `changeplan.templates {server_id}` (E26-06, owner decisions 2026-12-29): the core plans
/// judged from the latest inspection, and the first one not done yet (`next`).
pub async fn templates(db: &Database, server: [u8; 16]) -> Result<Value, RpcError> {
    let srv = crate::hostkeys::server(db, server).await?;
    let report = crate::inspect::latest(db, server).await?;
    let facts = report["report"]["facts"].clone();
    let inspected = report["report"].is_object();
    // Stand-ins for what creating a plan fills in, so the template can say whether it applies.
    let mut params = Map::new();
    params.insert("deploy_user".into(), json!(srv.deploy_user));
    params.insert("user".into(), json!(srv.deploy_user));
    params.insert("key".into(), json!("ssh-ed25519 AAAA"));
    params.insert(
        "image".into(),
        json!(format!("docker.io/library/caddy@sha256:{}", "0".repeat(64))),
    );
    let mut next = None;
    let mut out = Vec::new();
    for t in CORE.iter().filter_map(|n| template(n)) {
        let name = &t.name;
        let (applicable, reason) = if !inspected {
            (
                false,
                Some("Inspect the server first: a plan is based on what's on it.".to_owned()),
            )
        } else {
            match (t.steps)(&facts, &params) {
                Ok(_) => (true, None),
                Err(e) => (false, Some(e.message)),
            }
        };
        let done = inspected && done(name, &facts);
        if inspected && !done && next.is_none() {
            next = Some(*name);
        }
        out.push(json!({
            "name": t.name, "version": t.version, "purpose": t.purpose,
            "applicable": applicable, "reason": reason, "done": done,
        }));
    }
    Ok(json!({ "inspected": inspected, "next": next, "templates": out }))
}

/// The templates (Deployment Spec §5.2).
pub const TEMPLATES: &[Template] = &[
    Template {
        name: "veltrix-root",
        version: "1.0.0",
        purpose: "Create the folder VELTRIX keeps apps in (/srv/veltrix)",
        steps: veltrix_root,
        deploy_key: false,
        image: None,
    },
    Template {
        name: "bootstrap",
        version: "1.0.0",
        purpose: "Set up the deploy user VELTRIX deploys as, with its own key",
        steps: bootstrap,
        deploy_key: true,
        image: None,
    },
    Template {
        name: "docker-host",
        version: "1.0.0",
        purpose: "Install Docker from Docker's own repository and check it runs containers",
        steps: docker_host,
        deploy_key: false,
        image: None,
    },
    Template {
        name: "edge-proxy",
        version: "1.0.0",
        purpose: "Run VELTRIX's edge proxy (Caddy) on ports 80 and 443",
        steps: edge_proxy,
        deploy_key: false,
        image: Some("catalogue:caddy-2"),
    },
];

pub fn template(name: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|t| t.name == name)
}

/// The exact command a step runs, as the approval shows it (FR-19 rule 2).
pub fn preview(step: &StepSpec) -> Result<String, RpcError> {
    if step.action == PROVE_DEPLOY_LOGIN {
        let user = step
            .params
            .get("user")
            .and_then(Value::as_str)
            .unwrap_or("");
        return Ok(format!("ssh {user}@<server> true   # with the deploy key"));
    }
    let mut ctx = crate::remote::Context::new(ROOTS.iter().map(|r| (*r).to_owned()).collect());
    ctx.authority = Some(crate::remote::Authority::ChangePlan([0; 16]));
    let (action, argv, sudo) =
        crate::remote::prepare(&ctx, step.action, &step.params, step.privileged, false)?;
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    let mut line = crate::ssh::command_line(&refs);
    if let Some(input) = action.input {
        line = format!("{line}   < {}", input.label);
    }
    Ok(if sudo { format!("sudo {line}") } else { line })
}

/// Passwords for privileged steps, in memory only, by job (see the module docs).
#[derive(Default)]
pub struct Passwords(Mutex<HashMap<[u8; 16], SecretString>>);

impl std::fmt::Debug for Passwords {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Passwords")
    }
}

impl Passwords {
    pub fn put(&self, job: [u8; 16], pw: SecretString) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(job, pw);
    }
    pub fn take(&self, job: &[u8; 16]) -> Option<SecretString> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(job)
    }
}

/// Catalogue image `key` as `<ref>@<index digest>`, from the installed catalogue.
async fn catalogue_image(db: &Database, template: &str, key: &str) -> Result<String, RpcError> {
    let head = crate::catalogue::head(db).await.map_err(db_error)?;
    let catalogue = head.and_then(|h| crate::generate::Catalogue::load(&h.path, &h.version));
    let entry = catalogue.as_ref().map(|c| &c.images[key]);
    let image = entry.and_then(|e| {
        let r = e["ref"].as_str()?;
        let d = e["index_digest"].as_str()?;
        Some(format!("{r}@{d}"))
    });
    image
        .filter(|i| crate::remote::image_ref_ok(i))
        .ok_or_else(|| {
            not_applicable(
                template,
                format!("the installed catalogue has no pinned image {key}"),
            )
        })
}

fn not_found() -> RpcError {
    RpcError::veltrix(
        "CHANGE_PLAN_NOT_FOUND",
        "that change plan doesn't exist",
        json!({}),
    )
}

/// Brings a proposed plan whose approval ran out to `expired`.
async fn sync_expiry(
    machines: &StateMachines,
    db: &Database,
    plan: [u8; 16],
) -> Result<(), RpcError> {
    let row: Option<(String, Option<Vec<u8>>)> = db
        .read(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row(
                "SELECT state, approval_id FROM change_plans WHERE id = ?1",
                [plan.as_slice()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
        })
        .await
        .map_err(db_error)?;
    let Some((state, Some(approval))) = row else {
        return Ok(());
    };
    if state != "proposed" {
        return Ok(());
    }
    let approval: [u8; 16] = approval.try_into().unwrap_or([0; 16]);
    let a = approvals::get(db, approval).await.map_err(RpcError::from)?;
    let overdue = a.as_ref().is_some_and(|a| {
        a.state == "expired" || (a.state == "pending" && a.overdue(&approvals::now()))
    });
    if overdue {
        let _ = approvals::expire(machines, db, approval, plan).await;
        let _ = machines
            .transition(
                Entity::ChangePlan,
                plan,
                "expired",
                Some("not approved within 24 hours".into()),
                plan,
                |_| Ok(()),
            )
            .await;
    }
    Ok(())
}

/// `changeplan.create {server_id, template, params?}`: the plan from the server's latest
/// inspection, proposed and waiting for approval.
pub async fn create(
    machines: &StateMachines,
    db: &Database,
    vault: Option<&crate::vault::Vault>,
    server: [u8; 16],
    name: &str,
    params: &Map<String, Value>,
) -> Result<Value, RpcError> {
    let t = template(name).ok_or_else(|| {
        RpcError::veltrix(
            "CHANGE_PLAN_TEMPLATE_UNKNOWN",
            format!("there's no plan template {name:?}"),
            json!({ "template": name }),
        )
    })?;
    let srv = crate::hostkeys::server(db, server).await?;
    let report = crate::inspect::latest(db, server).await?;
    let report = report["report"].as_object().cloned().ok_or_else(|| {
        RpcError::veltrix(
            "SERVER_NOT_INSPECTED",
            format!(
                "inspect {} first: a plan is based on what's on the server",
                srv.label
            ),
            json!({}),
        )
    })?;
    let inspection_hash = report["inspection_hash"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let mut params = params.clone();
    if params.contains_key("deploy_user") {
        return Err(RpcError::veltrix(
            "CHANGE_PLAN_PARAM_INVALID",
            "the deploy user comes from the server, not from the request",
            json!({ "param": "deploy_user" }),
        ));
    }
    params.insert("deploy_user".into(), json!(srv.deploy_user));
    if let Some(key) = t.image {
        if params.contains_key("image") {
            return Err(RpcError::veltrix(
                "CHANGE_PLAN_PARAM_INVALID",
                "the image comes from the installed catalogue, not from the request",
                json!({ "param": "image" }),
            ));
        }
        params.insert("image".into(), json!(catalogue_image(db, name, key).await?));
    }
    if t.deploy_key {
        if params.contains_key("user") || params.contains_key("key") {
            return Err(RpcError::veltrix(
                "CHANGE_PLAN_PARAM_INVALID",
                "the deploy user and its key come from the server, not from the request",
                json!({}),
            ));
        }
        let vault = vault.ok_or_else(|| {
            RpcError::veltrix(
                "VAULT_NOT_OPENED",
                "the vault isn't available, and the deploy key lives there",
                json!({}),
            )
        })?;
        let stored = deploy_key(db, vault, &srv, server).await?;
        // Without the comment: the action takes `<type> <base64>`.
        let public: String = stored
            .public_key
            .split(' ')
            .take(2)
            .collect::<Vec<_>>()
            .join(" ");
        params.insert("user".into(), json!(srv.deploy_user));
        params.insert("key".into(), json!(public));
    }
    let steps = (t.steps)(&report["facts"], &params)?;
    let mut rows = Vec::new();
    for s in &steps {
        let preview = preview(s)?;
        rows.push(json!({
            "key": s.key, "description": s.description, "action": s.action,
            "params": { "params": s.params, "verify": s.verify.as_ref().map(|(a, p)| json!({ "action": a, "params": p })) },
            "commands_preview": [preview], "privileged": s.privileged, "risk": s.risk, "reverse": s.reverse,
        }));
    }
    let plan_hash = approvals::binding_hash(&json!({
        "server_id": uuid_string(&server), "template": t.name, "version": t.version,
        "inspection_hash": inspection_hash, "steps": rows,
    }));
    let id = crate::ipc::secret::uuid_v7_bytes().map_err(internal)?;
    let (tn, tv, purpose, ih, ph, rows2) = (
        t.name,
        t.version,
        t.purpose,
        inspection_hash.clone(),
        plan_hash.clone(),
        rows.clone(),
    );
    machines
        .create(Entity::ChangePlan, id, "draft", id, move |tx| {
            tx.execute(
                "INSERT INTO change_plans (id, server_id, template, template_version, purpose, based_on_inspection_hash, plan_hash, state, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'draft', ?8)",
                rusqlite::params![id.as_slice(), server.as_slice(), tn, tv, purpose, ih, ph, approvals::now()],
            )?;
            for (seq, r) in rows2.iter().enumerate() {
                let sid = crate::ipc::secret::uuid_v7_bytes().map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
                tx.execute(
                    "INSERT INTO change_plan_steps (id, plan_id, seq, key, description, action, params, commands_preview, privileged, risk, reverse_action)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    rusqlite::params![
                        sid.as_slice(), id.as_slice(), seq as i64, r["key"].as_str(), r["description"].as_str(), r["action"].as_str(),
                        r["params"].to_string(), r["commands_preview"].to_string(), r["privileged"].as_bool().unwrap_or(false),
                        r["risk"].as_str(), r["reverse"].as_str()
                    ],
                )?;
            }
            Ok(())
        })
        .await
        .map_err(RpcError::from)?;
    let expires = crate::instance::rfc3339_utc_millis(
        crate::idempotency::now_millis()
            .saturating_add(u64::try_from(PROPOSED_FOR.as_millis()).unwrap_or(0)),
    );
    let approval = approvals::request(
        machines,
        db,
        approvals::NewApproval {
            subject_type: "change_plan",
            subject_id: id,
            bindings: bindings(server, &plan_hash, &inspection_hash),
            expires_at: Some(expires),
            project: None,
            action: "changeplan.create",
            data: json!({ "server_id": uuid_string(&server), "template": t.name, "plan_hash": plan_hash, "steps": rows.len() }),
            correlation_id: id,
        },
    )
    .await
    .map_err(RpcError::from)?;
    machines
        .transition(Entity::ChangePlan, id, "proposed", None, id, move |tx| {
            tx.execute(
                "UPDATE change_plans SET approval_id = ?1 WHERE id = ?2",
                rusqlite::params![approval.as_slice(), id.as_slice()],
            )
            .map(drop)
        })
        .await
        .map_err(RpcError::from)?;
    get(machines, db, id).await
}

/// The server's deploy key, generated (Ed25519) and stored in the vault the first time.
async fn deploy_key(
    db: &Database,
    vault: &crate::vault::Vault,
    srv: &crate::hostkeys::Server,
    server: [u8; 16],
) -> Result<crate::serverkeys::Stored, RpcError> {
    use crate::serverkeys::{Role, current_for, generate, store_for};
    if let Some(k) = current_for(db, server, Role::Deploy).await? {
        return Ok(k);
    }
    let key = generate()?;
    let op = crate::ipc::secret::uuid_v7_bytes().map_err(internal)?;
    store_for(
        db,
        vault,
        srv,
        &key,
        "server.deploy_key.generate",
        false,
        op,
        Role::Deploy,
    )
    .await
}

fn bindings(server: [u8; 16], plan_hash: &str, inspection_hash: &str) -> Value {
    json!({ "server_id": uuid_string(&server), "plan_hash": plan_hash, "inspection_hash": inspection_hash })
}

/// A plan as stored: its row, steps and the outcome of each step's last run.
#[derive(Debug, Clone)]
pub struct Plan {
    pub id: [u8; 16],
    pub server: [u8; 16],
    pub template: String,
    pub purpose: String,
    pub inspection_hash: String,
    pub plan_hash: String,
    pub state: String,
    pub approval: Option<[u8; 16]>,
    pub steps: Vec<Value>,
}

async fn load(db: &Database, id: [u8; 16]) -> Result<Plan, RpcError> {
    let plan = db
        .read(move |c| {
            use rusqlite::OptionalExtension;
            let row = c
                .query_row(
                    "SELECT server_id, template, purpose, based_on_inspection_hash, plan_hash, state, approval_id, created_at FROM change_plans WHERE id = ?1",
                    [id.as_slice()],
                    |r| {
                        Ok((
                            r.get::<_, Vec<u8>>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?,
                            r.get::<_, String>(4)?, r.get::<_, String>(5)?, r.get::<_, Option<Vec<u8>>>(6)?,
                        ))
                    },
                )
                .optional()?;
            let Some(row) = row else { return Ok(None) };
            let mut st = c.prepare(
                "SELECT s.id, s.seq, s.key, s.description, s.action, s.params, s.commands_preview, s.privileged, s.risk, s.reverse_action,
                        (SELECT outcome FROM change_plan_step_runs WHERE step_id = s.id ORDER BY finished_at DESC, rowid DESC LIMIT 1),
                        (SELECT detail FROM change_plan_step_runs WHERE step_id = s.id ORDER BY finished_at DESC, rowid DESC LIMIT 1)
                   FROM change_plan_steps s WHERE s.plan_id = ?1 ORDER BY s.seq",
            )?;
            let steps = st
                .query_map([id.as_slice()], |r| {
                    let sid: Vec<u8> = r.get(0)?;
                    let params: String = r.get(5)?;
                    let preview: String = r.get(6)?;
                    let detail: Option<String> = r.get(11)?;
                    Ok(json!({
                        "step_id": uuid_string(&<[u8; 16]>::try_from(sid).unwrap_or([0; 16])),
                        "seq": r.get::<_, i64>(1)?, "key": r.get::<_, String>(2)?, "description": r.get::<_, String>(3)?,
                        "action": r.get::<_, String>(4)?, "params": serde_json::from_str::<Value>(&params).unwrap_or(Value::Null),
                        "commands_preview": serde_json::from_str::<Value>(&preview).unwrap_or(Value::Null),
                        "privileged": r.get::<_, bool>(7)?, "risk": r.get::<_, String>(8)?, "reverse": r.get::<_, Option<String>>(9)?,
                        "outcome": r.get::<_, Option<String>>(10)?,
                        "detail": detail.and_then(|d| serde_json::from_str::<Value>(&d).ok()),
                    }))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(Some((row, steps)))
        })
        .await
        .map_err(db_error)?;
    let ((server, template, purpose, ih, ph, state, approval), steps) =
        plan.ok_or_else(not_found)?;
    Ok(Plan {
        id,
        server: server.try_into().unwrap_or([0; 16]),
        template,
        purpose,
        inspection_hash: ih,
        plan_hash: ph,
        state,
        approval: approval.and_then(|a| a.try_into().ok()),
        steps,
    })
}

/// `changeplan.get {plan_id}`.
pub async fn get(machines: &StateMachines, db: &Database, id: [u8; 16]) -> Result<Value, RpcError> {
    sync_expiry(machines, db, id).await?;
    let p = load(db, id).await?;
    let approval = match p.approval {
        Some(a) => approvals::get(db, a).await.map_err(RpcError::from)?.map(|a| json!({ "approval_id": uuid_string(&a.id), "state": a.state, "expires_at": a.expires_at })),
        None => None,
    };
    Ok(json!({
        "plan_id": uuid_string(&p.id), "server_id": uuid_string(&p.server), "template": p.template, "purpose": p.purpose,
        "based_on_inspection_hash": p.inspection_hash, "plan_hash": p.plan_hash, "state": p.state, "approval": approval, "steps": p.steps,
    }))
}

/// `changeplan.list {server_id}`: the server's plans, newest first (summaries).
pub async fn list(
    machines: &StateMachines,
    db: &Database,
    server: [u8; 16],
) -> Result<Value, RpcError> {
    let ids: Vec<Vec<u8>> = db
        .read(move |c| {
            let mut st = c.prepare("SELECT id FROM change_plans WHERE server_id = ?1 ORDER BY created_at DESC, rowid DESC LIMIT 50")?;
            let rows = st.query_map([server.as_slice()], |r| r.get(0))?.filter_map(Result::ok).collect();
            Ok(rows)
        })
        .await
        .map_err(db_error)?;
    let mut out = Vec::new();
    for id in ids {
        let id: [u8; 16] = id.try_into().unwrap_or([0; 16]);
        out.push(get(machines, db, id).await?);
    }
    Ok(json!({ "plans": out }))
}

/// The native dialog's text for approving `plan` (FR-19 rules 2 and 5).
pub fn dialog(server_label: &str, plan: &Plan) -> String {
    let mut lines = vec![format!("Apply \"{}\" to {server_label}?", plan.purpose)];
    let proof = |s: &&Value| s["action"] == PROVE_DEPLOY_LOGIN;
    let cmds = |privileged: bool, want_proof: bool| -> Vec<String> {
        plan.steps
            .iter()
            .filter(|s| proof(s) == want_proof)
            .filter(|s| want_proof || s["privileged"].as_bool() == Some(privileged))
            .flat_map(|s| {
                let mut v = vec![format!("• {}", s["description"].as_str().unwrap_or(""))];
                v.extend(
                    s["commands_preview"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(|c| format!("    {c}")),
                );
                v
            })
            .collect()
    };
    let privileged = cmds(true, false);
    if !privileged.is_empty() {
        lines.push("With administrator rights (sudo):".into());
        lines.extend(privileged);
    }
    let plain = cmds(false, false);
    if !plain.is_empty() {
        lines.push("As the login user:".into());
        lines.extend(plain);
    }
    let proofs = cmds(false, true);
    if !proofs.is_empty() {
        lines.push("Then, as the deploy user:".into());
        lines.extend(proofs);
    }
    lines.push("Each step is checked first and skipped if already done. If one fails, the plan stops there; nothing is undone automatically.".into());
    lines.join("\n")
}

/// The requirement for `changeplan.approve`: the dialog, bound to the plan hash.
pub async fn approve_requirement(
    db: &Database,
    id: [u8; 16],
) -> Result<crate::confirm::Requirement, RpcError> {
    let p = load(db, id).await?;
    let server = crate::hostkeys::server(db, p.server).await?;
    Ok(crate::confirm::Requirement::new(dialog(&server.label, &p))
        .bind("plan_id", json!(uuid_string(&id)))
        .bind("plan_hash", json!(p.plan_hash)))
}

/// `changeplan.approve` / `changeplan.reject {plan_id}`.
pub async fn decide(
    machines: &StateMachines,
    db: &Database,
    id: [u8; 16],
    approve: bool,
    device_auth: Option<bool>,
) -> Result<Value, RpcError> {
    sync_expiry(machines, db, id).await?;
    let p = load(db, id).await?;
    if p.state != "proposed" {
        return Err(RpcError::veltrix(
            "CHANGE_PLAN_NOT_PROPOSED",
            format!("the plan is {}, so it can't be decided", p.state),
            json!({ "state": p.state }),
        ));
    }
    let approval = p
        .approval
        .ok_or_else(|| internal("a proposed plan without its approval"))?;
    approvals::decide(
        machines,
        db,
        approval,
        approvals::Decision {
            approve,
            native_dialog: approve,
            device_auth,
            action: if approve {
                "changeplan.approve"
            } else {
                "changeplan.reject"
            },
            data: json!({ "plan_id": uuid_string(&id), "plan_hash": p.plan_hash }),
            project: None,
            correlation_id: id,
        },
    )
    .await
    .map_err(RpcError::from)?;
    machines
        .transition(
            Entity::ChangePlan,
            id,
            if approve { "approved" } else { "rejected" },
            None,
            id,
            |_| Ok(()),
        )
        .await
        .map_err(RpcError::from)?;
    get(machines, db, id).await
}

/// A `changeplan.apply` job for `plan`.
pub fn submission(plan: [u8; 16], server: [u8; 16], id: [u8; 16]) -> Submission {
    let mut input = Map::new();
    input.insert("plan_id".into(), json!(uuid_string(&plan)));
    input.insert("server_id".into(), json!(uuid_string(&server)));
    Submission::new(id, APPLY_KIND, input)
}

/// Checks `plan` can be applied now (before a job is started for it).
pub async fn ready(
    machines: &StateMachines,
    db: &Database,
    id: [u8; 16],
) -> Result<Plan, RpcError> {
    sync_expiry(machines, db, id).await?;
    let p = load(db, id).await?;
    if p.state != "approved" {
        return Err(RpcError::veltrix(
            "CHANGE_PLAN_NOT_APPROVED",
            format!(
                "the plan is {}; only an approved plan can be applied",
                p.state
            ),
            json!({ "state": p.state }),
        ));
    }
    Ok(p)
}

async fn record(
    db: &Database,
    step: [u8; 16],
    job: [u8; 16],
    outcome: &str,
    detail: Value,
    started: String,
) -> Result<(), RpcError> {
    let id = crate::ipc::secret::uuid_v7_bytes().map_err(internal)?;
    let outcome = outcome.to_owned();
    db.write(move |tx| {
        tx.execute(
            "INSERT INTO change_plan_step_runs (id, step_id, job_id, outcome, detail, started_at, finished_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![id.as_slice(), step.as_slice(), job.as_slice(), outcome, detail.to_string(), started, approvals::now()],
        )
        .map(drop)
    })
    .await
    .map_err(db_error)
}

/// Whether a step's verify action says it's satisfied (its exit status 0). No verify: no.
async fn verified(
    conn: &crate::ssh::Connection,
    ctx: &mut crate::remote::Context,
    verify: Option<&Map<String, Value>>,
    privileged: bool,
) -> Result<bool, RpcError> {
    let Some(v) = verify else { return Ok(false) };
    let action = v.get("action").and_then(Value::as_str).unwrap_or("");
    let params = v
        .get("params")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    match crate::remote::run(conn, ctx, action, &params, privileged, None).await {
        Ok(_) => Ok(true),
        Err(e) if e.data["code"] == "REMOTE_ACTION_FAILED" => Ok(false),
        Err(e) => Err(e),
    }
}

/// Logs in as the deploy user with the deploy key (pinned host key) and runs `true`.
async fn prove_deploy_login(
    db: &Database,
    vault: &crate::vault::Vault,
    server: &crate::hostkeys::Server,
    id: [u8; 16],
) -> Result<(), RpcError> {
    let key = crate::serverkeys::load_for(
        db,
        vault,
        id,
        "prove the deploy user's login",
        crate::serverkeys::Role::Deploy,
    )
    .await?;
    let conn = crate::ssh::connect(
        &server.target(),
        &crate::hostkeys::pinned(db, id).await?,
        key,
    )
    .await?;
    let out = conn.exec(&["true"], None).await;
    conn.close().await;
    match out {
        Ok(o) if o.status == Some(0) => Ok(()),
        Ok(o) => Err(RpcError::veltrix(
            "REMOTE_ACTION_FAILED",
            format!(
                "logging in as {} worked, but `true` exited with {:?}",
                server.deploy_user, o.status
            ),
            json!({}),
        )),
        Err(e) => Err(e.into()),
    }
}

/// Applies approved plan `id` (the job's work; see the module docs).
#[allow(clippy::too_many_arguments)]
pub async fn apply(
    machines: &StateMachines,
    db: &Database,
    vault: &crate::vault::VaultState,
    id: [u8; 16],
    job: [u8; 16],
    sudo_password: Option<SecretString>,
    log: &(dyn Fn(Stream, &str) + Sync),
    token: &crate::cancel::CancelToken,
) -> Result<Value, RpcError> {
    let p = ready(machines, db, id).await?;
    let approval = p
        .approval
        .ok_or_else(|| internal("an approved plan without its approval"))?;
    // The server again: a changed inspection hash invalidates the plan (§7.5).
    log(
        Stream::System,
        "Inspecting the server again before changing it",
    );
    let report = crate::inspect::inspect(
        db,
        vault,
        p.server,
        Some(job),
        &|s, l| log(s, l),
        |_, _| {},
        token,
    )
    .await?;
    if report.hash != p.inspection_hash {
        let why = "the server changed since the plan was made (its inspection differs)";
        let _ = approvals::invalidate(machines, db, approval, why, id).await;
        machines
            .transition(
                Entity::ChangePlan,
                id,
                "invalidated",
                Some(why.into()),
                id,
                |_| Ok(()),
            )
            .await
            .map_err(RpcError::from)?;
        return Err(RpcError::veltrix(
            "CHANGE_PLAN_INVALIDATED",
            format!("{why}; make the plan again from the new inspection"),
            json!({ "was": p.inspection_hash, "now": report.hash }),
        ));
    }
    approvals::consume(
        machines,
        db,
        approval,
        &bindings(p.server, &p.plan_hash, &p.inspection_hash),
        id,
    )
    .await
    .map_err(RpcError::from)?;
    machines
        .transition(Entity::ChangePlan, id, "applying", None, id, |_| Ok(()))
        .await
        .map_err(RpcError::from)?;

    let v = match vault {
        crate::vault::VaultState::Ready(v) => v,
        crate::vault::VaultState::Unavailable(e) => {
            return Err(RpcError::veltrix(e.code(), e.to_string(), json!({})));
        }
    };
    let server = crate::hostkeys::server(db, p.server).await?;
    let target = server.login().ok_or_else(|| {
        RpcError::veltrix(
            "SERVER_NO_LOGIN_USER",
            "the server has no user to log in as",
            json!({}),
        )
    })?;
    let key = crate::serverkeys::load(db, v, p.server, "apply a change plan").await?;
    let finish = |state: &'static str, reason: Option<String>| async move {
        let at = approvals::now();
        machines
            .transition(Entity::ChangePlan, id, state, reason, id, move |tx| {
                tx.execute(
                    "UPDATE change_plans SET finished_at = ?1 WHERE id = ?2",
                    rusqlite::params![at, id.as_slice()],
                )
                .map(drop)
            })
            .await
            .map_err(RpcError::from)
    };
    let conn = match crate::ssh::connect(
        &target,
        &crate::hostkeys::pinned(db, p.server).await?,
        key,
    )
    .await
    {
        Ok(c) => c,
        Err(e) => {
            finish("failed", Some(e.to_string())).await?;
            return Err(e.into());
        }
    };
    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = Arc::clone(&lines);
    let mut ctx = crate::remote::Context::new(ROOTS.iter().map(|r| (*r).to_owned()).collect());
    ctx.authority = Some(crate::remote::Authority::ChangePlan(id));
    ctx.sudo_password = sudo_password;
    ctx.log = Some(Box::new(move |s: &str| {
        sink.lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(s.to_owned())
    }));
    let mut outcomes = Vec::new();
    let mut failed: Option<RpcError> = None;
    for step in &p.steps {
        if token.reason().is_some() {
            failed = Some(RpcError::veltrix(
                "JOB_CANCELLED",
                "the plan was cancelled",
                json!({}),
            ));
            break;
        }
        let step_id = step["step_id"]
            .as_str()
            .and_then(crate::ipc::secret::parse_uuid)
            .unwrap_or([0; 16]);
        let desc = step["description"].as_str().unwrap_or("").to_owned();
        let privileged = step["privileged"].as_bool().unwrap_or(false);
        let action = step["action"].as_str().unwrap_or("");
        let params = step["params"]["params"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        let verify = step["params"]["verify"].as_object().cloned();
        let started = approvals::now();
        let result: Result<&str, RpcError> = async {
            if action == PROVE_DEPLOY_LOGIN {
                prove_deploy_login(db, v, &server, p.server).await?;
                return Ok("succeeded");
            }
            if verified(&conn, &mut ctx, verify.as_ref(), privileged).await? {
                return Ok("already_satisfied");
            }
            crate::remote::run(&conn, &mut ctx, action, &params, privileged, None).await?;
            if verify.is_some() && !verified(&conn, &mut ctx, verify.as_ref(), privileged).await? {
                return Err(RpcError::veltrix(
                    "REMOTE_ACTION_FAILED",
                    "the step ran, but checking it afterwards still failed",
                    json!({}),
                ));
            }
            Ok("succeeded")
        }
        .await;
        match result {
            Ok(outcome) => {
                log(
                    Stream::System,
                    &format!(
                        "{desc}: {}",
                        if outcome == "succeeded" {
                            "done"
                        } else {
                            "already done"
                        }
                    ),
                );
                record(db, step_id, job, outcome, json!({}), started).await?;
                outcomes.push(json!({ "key": step["key"], "outcome": outcome }));
            }
            Err(e) => {
                log(Stream::System, &format!("{desc}: failed — {}", e.message));
                record(db, step_id, job, "failed", json!({ "code": e.data["code"], "message": e.message, "exit_status": e.data["details"]["exit_status"] }), started).await?;
                outcomes.push(json!({ "key": step["key"], "outcome": "failed" }));
                failed = Some(e);
                break;
            }
        }
    }
    conn.close().await;
    for line in lines.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
        log(Stream::Stderr, &line);
    }
    let state = if failed.is_some() {
        "failed"
    } else {
        "applied"
    };
    finish(state, failed.as_ref().map(|e| e.message.clone())).await?;
    let (sid, plan_hash, n) = (p.server, p.plan_hash.clone(), outcomes.len());
    let data =
        json!({ "plan_id": uuid_string(&id), "plan_hash": plan_hash, "state": state, "steps": n });
    db.write(move |tx| {
        let mut event = AuditEvent::new("changeplan.apply", data);
        event.subject_type = Some("server".into());
        event.subject_id = Some(sid);
        audit::record(tx, &event).map(drop)
    })
    .await
    .map_err(db_error)?;
    match failed {
        Some(e) => Err(e),
        None => Ok(json!({ "plan_id": uuid_string(&id), "state": state, "steps": outcomes })),
    }
}

/// Runs `changeplan.apply` jobs.
pub struct ApplyRunner {
    pub database: Arc<Database>,
    pub vault: Arc<crate::vault::VaultState>,
    pub machines: StateMachines,
    pub passwords: Arc<Passwords>,
}

impl std::fmt::Debug for ApplyRunner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ApplyRunner")
    }
}

fn uuid_in(input: &Map<String, Value>, k: &str) -> Option<[u8; 16]> {
    input
        .get(k)
        .and_then(Value::as_str)
        .and_then(crate::ipc::secret::parse_uuid)
}

impl JobRunner for ApplyRunner {
    fn kind(&self) -> &'static str {
        APPLY_KIND
    }
    fn resources(&self, job: &Submission) -> Vec<Resource> {
        uuid_in(&job.input, "server_id")
            .map(Resource::SshConnections)
            .into_iter()
            .collect()
    }
    fn timeout(&self) -> Duration {
        Duration::from_secs(60 * 60)
    }
    /// Steps change a server: never retried automatically (§6.3).
    fn retriable(&self, _: &Submission) -> bool {
        false
    }
    fn run(&self, ctx: JobContext) -> JobFuture {
        let (db, vault, machines, passwords) = (
            Arc::clone(&self.database),
            Arc::clone(&self.vault),
            self.machines.clone(),
            Arc::clone(&self.passwords),
        );
        Box::pin(async move {
            let plan = uuid_in(&ctx.input, "plan_id")
                .ok_or_else(|| internal("a plan job needs its plan"))?;
            let pw = passwords.take(&ctx.id);
            if let Some(p) = &pw {
                ctx.protect("sudo password", p);
            }
            let log = |s: Stream, l: &str| ctx.log(s, None, l);
            apply(&machines, &db, &vault, plan, ctx.id, pw, &log, &ctx.token).await
        })
    }
}

#[cfg(test)]
mod tests;
