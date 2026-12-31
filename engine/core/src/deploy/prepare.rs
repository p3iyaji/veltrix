//! Preparing a server for a Compose deployment: steps S4 to S7 (Deployment Spec §12.2; backlog
//! E29-03 part 2, owner decisions 2026-12-30). None of them touches the version that's running.
//!
//! - **`server.check` (S4).** Makes the deployment's files in memory first ([`files`]), so a
//!   missing secret or a setting that can't be used stops it before anything is sent. Then the
//!   server: Docker and Compose answer, the edge proxy runs, there's disk space, this release
//!   isn't already running there, and no managed service would change version (that needs a
//!   backup first, E32-01).
//! - **`transfer.image` (S5).** [`crate::transfer`], skipped when the server has the image. Undo
//!   removes the tag, only when this deployment sent the image.
//! - **`config.write` (S6).** `releases/<rid>/`, `env/<rid>.env`, `secrets/<rid>/` and the
//!   staged site file. The folder carries the deployment's ID, so undo removes only what this
//!   deployment made: a release kept from an earlier deployment stays. It also undoes a write
//!   that stopped half-way.
//! - **`services.ensure` (S7).** The network and volumes, the services project's files, its
//!   images and containers, then waits until every service is healthy. Containers are recreated
//!   only when `services/compose.yaml` differs from the one last applied (`services/applied`
//!   holds its SHA-256). Nothing is undone: services and their data are never rolled back, and
//!   no step ever removes a volume.
//!
//! Secret values never reach the step records: those hold paths and counts, and what the server
//! prints is masked.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

use super::files::{self, Plan, RemoteFile, Rendered};
use super::session::Session;
use super::{Action, Deployment, Step, StepCtx, internal};
use crate::cancel::Cancelled;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::{hex, uuid_string};
use crate::joblogs::Stream;
use crate::masking::SecretSet;

/// Where the edge proxy's site files are.
const SITES: &str = "/srv/veltrix/_edge/sites";
/// The SHA-256 of the services file last applied, relative to the app root.
const APPLIED: &str = "services/applied";
/// The least free space on the app folder's disk, and on Docker's when service images may have
/// to be downloaded. The release's image has its own check (§7.1).
const MIN_APP_FREE: u64 = 256 << 20;
const MIN_DOCKER_FREE: u64 = 2 << 30;
/// How long managed services get to become healthy, and how often they're looked at. A new
/// MySQL sets up its data folder first, which takes a minute or two on a small server.
const HEALTH_WAIT: Duration = Duration::from_secs(5 * 60);
const HEALTH_LOOK: Duration = Duration::from_secs(2);

/// The deployment's files, with their secret values.
struct Prepared {
    plan: Plan,
    files: Rendered,
}

/// What the steps of one deployment share.
#[derive(Default)]
struct Shared {
    session: Option<Session>,
    prepared: Option<Arc<Prepared>>,
    /// The image's ID on the server, once sent.
    image: Option<String>,
    /// Whether this deployment sent the image.
    sent: bool,
}

type State = Arc<Mutex<Shared>>;

fn not_ready(problems: &[String]) -> RpcError {
    RpcError::veltrix(
        "DEPLOY_SERVER_NOT_READY",
        format!(
            "the server isn't ready for this deployment: {}",
            problems.join("; ")
        ),
        json!({ "problems": problems }),
    )
}

fn param(pairs: &[(&str, &str)]) -> Map<String, Value> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), json!(v)))
        .collect()
}

fn sha(contents: &str) -> String {
    hex(&Sha256::digest(contents.as_bytes()))
}

/// The release's Compose project.
pub fn release_project(d: &Deployment) -> String {
    let short = d.rid.rsplit('-').next().unwrap_or(&d.rid);
    format!("{}-{}-{short}", d.slug, d.environment)
}

/// The managed services' Compose project.
fn services_project(d: &Deployment) -> String {
    format!("{}-{}-svc", d.slug, d.environment)
}

/// The staged site file (S12 renames it over the live one).
fn staged_site(site: &RemoteFile) -> String {
    format!("/srv/veltrix/{}.next", site.path)
}

/// A container of a Compose project (`docker.project_containers`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Container {
    pub service: String,
    /// `running`, `restarting`, `exited`…
    pub state: String,
    /// `healthy`, `starting`, `unhealthy`, or `none` without a health check.
    pub health: String,
    pub restarts: u64,
    pub image: String,
}

fn containers(out: &str) -> Result<Vec<Container>, RpcError> {
    out.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let p: Vec<&str> = l.split_whitespace().collect();
            let [service, state, health, restarts, image] = p[..] else {
                return Err(internal(format!("unexpected container line: {l:?}")));
            };
            Ok(Container {
                service: service.into(),
                state: state.into(),
                health: health.into(),
                restarts: restarts.parse().unwrap_or(0),
                image: image.into(),
            })
        })
        .collect()
}

/// Whether `running` is a build of the same version line as `wanted` (`8.4`, `17`): the same
/// image name, and a tag that is the line or starts with it.
fn same_line(running: &str, wanted: &str, line: &str) -> bool {
    let split = |r: &str| {
        let r = r.split('@').next().unwrap_or(r).to_owned();
        let slash = r.rfind('/').unwrap_or(0);
        match r[slash..].find(':') {
            Some(i) => (r[..slash + i].to_owned(), r[slash + i + 1..].to_owned()),
            None => (r, String::new()),
        }
    };
    let ((name, tag), (wanted, _)) = (split(running), split(wanted));
    name == wanted
        && tag
            .strip_prefix(line)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '-']))
}

/// The managed services that aren't healthy: `Err` when one won't become so.
fn waiting_for<'a>(
    services: &[&'a str],
    now: &[Container],
    first: &BTreeMap<String, u64>,
) -> Result<Vec<&'a str>, &'a str> {
    let mut waiting = Vec::new();
    for s in services {
        match now.iter().find(|c| c.service == *s) {
            Some(c) if c.state == "running" && matches!(c.health.as_str(), "healthy" | "none") => {}
            Some(c) if c.health == "unhealthy" => return Err(s),
            // It keeps crashing: three more restarts since this deployment first looked.
            Some(c) if c.restarts >= first.get(*s).copied().unwrap_or(0) + 3 => return Err(s),
            _ => waiting.push(*s),
        }
    }
    Ok(waiting)
}

impl Shared {
    async fn session(&mut self, c: &StepCtx) -> Result<&mut Session, RpcError> {
        if self.session.is_none() {
            let mut s = Session::open(
                &c.database,
                c.vault.as_deref(),
                &c.deployment,
                vec![c.deployment.app_root.clone(), SITES.into()],
                "deploy to the server",
            )
            .await?;
            let log = Arc::clone(&c.log);
            s.log_to(Box::new(move |text: &str| {
                for line in text.lines().filter(|l| !l.trim().is_empty()) {
                    log(line);
                }
            }));
            self.session = Some(s);
        }
        self.session
            .as_mut()
            .ok_or_else(|| internal("no connection to the server"))
    }

    /// The deployment's files, made once; every secret is masked before it's used.
    async fn prepared(&mut self, c: &StepCtx) -> Result<Arc<Prepared>, RpcError> {
        if let Some(p) = &self.prepared {
            return Ok(Arc::clone(p));
        }
        let d = &c.deployment;
        let settings = files::settings(&c.database, d, &c.env_file).await?;
        let plan = files::plan(d, &settings)?;
        let Some(crate::vault::VaultState::Ready(vault)) = c.vault.as_deref() else {
            return Err(RpcError::veltrix(
                "VAULT_NOT_OPENED",
                "the vault isn't available, and the environment's secrets live there",
                json!({}),
            ));
        };
        let released =
            files::release_secrets(&c.database, vault, d, &plan, c.protect.as_ref()).await?;
        let set = SecretSet::new(
            released
                .iter()
                .map(|r| (r.name.clone(), r.value.clone()))
                .collect(),
        );
        self.session(c).await?.mask(Arc::new(set));
        let files = plan.render(&released)?;
        let p = Arc::new(Prepared { plan, files });
        self.prepared = Some(Arc::clone(&p));
        Ok(p)
    }

    async fn containers(&mut self, c: &StepCtx, project: &str) -> Result<Vec<Container>, RpcError> {
        let out = self
            .session(c)
            .await?
            .run(
                "docker.project_containers",
                &param(&[("project", project)]),
                None,
            )
            .await?;
        containers(&out)
    }

    async fn free(&mut self, c: &StepCtx, path: &str) -> Result<Option<u64>, RpcError> {
        let out = self
            .session(c)
            .await?
            .run("fs.free_space", &param(&[("path", path)]), None)
            .await?;
        Ok(crate::transfer::df_available(&out))
    }

    async fn mkdir(&mut self, c: &StepCtx, path: &str, mode: u32) -> Result<(), RpcError> {
        let p = param(&[("path", path), ("mode", &format!("{mode:o}"))]);
        self.session(c).await?.run("fs.mkdir", &p, None).await?;
        Ok(())
    }

    async fn write(
        &mut self,
        c: &StepCtx,
        path: &str,
        mode: u32,
        contents: &str,
    ) -> Result<(), RpcError> {
        let p = param(&[("path", path), ("mode", &format!("{mode:o}"))]);
        self.session(c)
            .await?
            .run("fs.write_file", &p, Some(contents.as_bytes()))
            .await?;
        Ok(())
    }

    /// `(mode, SHA-256)` of a file; `None` when there's none.
    async fn stat(
        &mut self,
        c: &StepCtx,
        path: &str,
    ) -> Result<Option<(String, String)>, RpcError> {
        let out = self
            .session(c)
            .await?
            .run("fs.check_file", &param(&[("path", path)]), None)
            .await?;
        Ok(out
            .split_once(' ')
            .map(|(m, h)| (m.to_owned(), h.to_owned())))
    }

    /// Proves `path` holds exactly `f`.
    async fn verify_file(
        &mut self,
        c: &StepCtx,
        path: &str,
        f: &RemoteFile,
    ) -> Result<(), RpcError> {
        let want = (format!("{:o}", f.mode), sha(&f.contents));
        if self.stat(c, path).await?.as_ref() == Some(&want) {
            return Ok(());
        }
        Err(RpcError::veltrix(
            "REMOTE_ACTION_FAILED",
            format!("{path} on the server isn't the file VELTRIX wrote"),
            json!({ "action": "fs.write_file", "path": path }),
        ))
    }
}

/// What `deploy.check` printed that stops a deployment.
fn problems(facts: &str) -> Vec<String> {
    let f: BTreeMap<&str, &str> = facts.lines().filter_map(|l| l.split_once('=')).collect();
    let has = |k: &str| f.get(k).is_some_and(|v| !v.is_empty());
    let mut out = Vec::new();
    if !has("docker") {
        out.push("Docker doesn't answer the deploy user".to_owned());
        return out;
    }
    if !has("compose") {
        out.push("Docker Compose isn't installed".into());
    }
    if f.get("edge") != Some(&"true") || !has("edge_network") {
        out.push("the edge proxy isn't running (apply the edge proxy plan)".into());
    }
    if !has("sites") {
        out.push(format!("the deploy user can't write to {SITES}"));
    }
    out
}

// ---------------------------------------------------------------- S4

async fn check(state: State, c: StepCtx) -> Result<Value, RpcError> {
    let mut s = state.lock().await;
    let d = Arc::clone(&c.deployment);
    let p = s.prepared(&c).await?;
    if !p.plan.zero_downtime {
        return Err(RpcError::veltrix(
            "DEPLOY_FILES_INVALID",
            "deploying with zero_downtime off isn't available yet: it stops the old version before the new one starts, and VELTRIX can't restart it after a failure yet",
            json!({ "setting": "processes.web.zero_downtime" }),
        ));
    }
    let facts = s
        .session(&c)
        .await?
        .run("deploy.check", &Map::new(), None)
        .await?;
    let mut found = problems(&facts);
    if !found.is_empty() {
        return Err(not_ready(&found));
    }
    let running = s.containers(&c, &release_project(&d)).await?;
    if running
        .iter()
        .any(|x| matches!(x.state.as_str(), "running" | "restarting" | "paused"))
    {
        return Err(release_running(&d));
    }
    let now = s.containers(&c, &services_project(&d)).await?;
    for m in &p.plan.managed {
        if let Some(x) = now.iter().find(|x| x.service == m.name)
            && !same_line(&x.image, &m.image, &m.version)
        {
            found.push(format!(
                "{} would change from {} to version {}, which needs a verified backup first, and VELTRIX can't make one yet",
                m.name,
                x.image.split('@').next().unwrap_or(&x.image),
                m.version
            ));
        }
    }
    let mb = |b: u64| b >> 20;
    // The server lock made the app folder.
    let app = s.free(&c, &d.app_root).await?;
    if let Some(free) = app.filter(|f| *f < MIN_APP_FREE) {
        found.push(format!(
            "{} has {} MB free and needs {} MB",
            d.app_root,
            mb(free),
            mb(MIN_APP_FREE)
        ));
    }
    let root = s
        .session(&c)
        .await?
        .run("docker.root_dir", &Map::new(), None)
        .await?;
    let docker = s.docker_free(&c, &root).await?;
    if let Some(free) = docker.filter(|f| *f < MIN_DOCKER_FREE && !p.plan.managed.is_empty()) {
        found.push(format!(
            "Docker's folder has {} MB free and the services need {} MB",
            mb(free),
            mb(MIN_DOCKER_FREE)
        ));
    }
    if !found.is_empty() {
        return Err(not_ready(&found));
    }
    Ok(json!({}))
}

fn release_running(d: &Deployment) -> RpcError {
    RpcError::veltrix(
        "DEPLOY_RELEASE_RUNNING",
        format!(
            "release {} is already running in {}, and deploying it again would replace it in place, with downtime",
            d.rid, d.environment
        ),
        json!({ "rid": d.rid, "environment": d.environment }),
    )
}

impl Shared {
    /// Docker's folder is outside the deployment's folders, so it's read with its own roots.
    async fn docker_free(&mut self, c: &StepCtx, root: &str) -> Result<Option<u64>, RpcError> {
        let s = self.session(c).await?;
        let kept = s.roots(vec![root.to_owned()]);
        let out = s
            .run("fs.free_space", &param(&[("path", root)]), None)
            .await;
        s.roots(kept);
        Ok(crate::transfer::df_available(&out?))
    }
}

async fn verify_check(state: State, c: StepCtx) -> Result<Value, RpcError> {
    let mut s = state.lock().await;
    let facts = s
        .session(&c)
        .await?
        .run("deploy.check", &Map::new(), None)
        .await?;
    let found = problems(&facts);
    if !found.is_empty() {
        return Err(not_ready(&found));
    }
    let facts: Map<String, Value> = facts
        .lines()
        .filter_map(|l| l.split_once('='))
        .filter(|(k, _)| matches!(*k, "docker" | "compose"))
        .map(|(k, v)| (k.to_owned(), json!(v)))
        .collect();
    Ok(Value::Object(facts))
}

// ---------------------------------------------------------------- S5

fn target(d: &Deployment) -> Result<crate::transfer::Target, RpcError> {
    Ok(crate::transfer::Target {
        release: d.release,
        server: d
            .server
            .ok_or_else(|| internal("this deployment has no server"))?,
        environment: d.environment.clone(),
        app_root: d.app_root.clone(),
    })
}

async fn transfer(state: State, c: StepCtx) -> Result<Value, RpcError> {
    let mut s = state.lock().await;
    let d = &c.deployment;
    let target = target(d)?;
    crate::transfer::check(&c.database, &target).await?;
    let vault = c
        .vault
        .as_deref()
        .ok_or_else(|| internal("the vault isn't available"))?;
    let log = Arc::clone(&c.log);
    let progress = Arc::clone(&c.progress);
    let r = crate::transfer::send(
        &c.database,
        vault,
        &c.runtime,
        &c.data,
        &target,
        d.id,
        &crate::transfer::Options::default(),
        &move |_: Stream, line: &str| log(line),
        &move |v: Value| progress(v),
        &c.token,
    )
    .await?;
    s.sent = r["skipped"] == false;
    s.image = r["server_image_id"].as_str().map(str::to_owned);
    Ok(r)
}

fn image_params(d: &Deployment) -> Map<String, Value> {
    param(&[("slug", &d.slug), ("rid", &d.rid)])
}

async fn verify_transfer(state: State, c: StepCtx) -> Result<Value, RpcError> {
    let mut s = state.lock().await;
    let d = &c.deployment;
    let id = s
        .session(&c)
        .await?
        .run("docker.release_image", &image_params(d), None)
        .await?;
    // A resumed deployment works the accepted IDs out again.
    let expected = match &s.image {
        Some(i) => vec![i.clone()],
        None => crate::transfer::image_ids(&c.database, &c.data, d.release, &d.digest).await?,
    };
    if !expected.contains(&id) {
        return Err(RpcError::veltrix(
            "TRANSFER_IMAGE_MISMATCH",
            format!(
                "veltrix.local/{}:{} on the server isn't the image that was tested",
                d.slug, d.rid
            ),
            json!({ "expected": expected, "found": id }),
        ));
    }
    Ok(json!({ "image_id": id, "sent": s.sent }))
}

async fn undo_transfer(state: State, c: StepCtx) -> Result<Value, RpcError> {
    let mut s = state.lock().await;
    if !s.sent {
        // It was there before, or it isn't known: retention removes it later (§21.3).
        (c.log)("The image was already on the server: left there");
        return Ok(json!({ "removed": false }));
    }
    s.session(&c)
        .await?
        .run("docker.untag_release", &image_params(&c.deployment), None)
        .await?;
    Ok(json!({ "removed": true }))
}

// ---------------------------------------------------------------- S6

/// The files that belong to the release; the services project's are S7's.
fn is_services(f: &RemoteFile) -> bool {
    f.path.starts_with("services/") || f.path == "env/services.env"
}

fn release_params(d: &Deployment) -> Map<String, Value> {
    param(&[
        ("root", &d.app_root),
        ("rid", &d.rid),
        ("id", &uuid_string(&d.id)),
    ])
}

async fn write_config(state: State, c: StepCtx) -> Result<Value, RpcError> {
    let mut s = state.lock().await;
    let d = Arc::clone(&c.deployment);
    let p = s.prepared(&c).await?;
    let begun = s
        .session(&c)
        .await?
        .run("release.begin", &release_params(&d), None)
        .await?;
    match begun.as_str() {
        "new" | "ours" => {}
        "existing" => (c.log)("This release was on the server before: its settings are updated"),
        "active" => return Err(release_running(&d)),
        other => return Err(internal(format!("release.begin printed {other:?}"))),
    }
    let root = &d.app_root;
    // Private before anything is in them.
    s.mkdir(&c, &format!("{root}/env"), files::PRIVATE_DIR_MODE)
        .await?;
    s.mkdir(&c, &format!("{root}/secrets"), files::PRIVATE_DIR_MODE)
        .await?;
    if p.files.files.iter().any(|f| f.path.starts_with("secrets/")) {
        s.mkdir(
            &c,
            &format!("{root}/secrets/{}", d.rid),
            files::PRIVATE_DIR_MODE,
        )
        .await?;
    }
    for f in p.files.files.iter().filter(|f| !is_services(f)) {
        c.token.checkpoint()?;
        s.write(&c, &format!("{root}/{}", f.path), f.mode, &f.contents)
            .await?;
    }
    if let Some(site) = &p.files.site {
        s.write(&c, &staged_site(site), site.mode, &site.contents)
            .await?;
    }
    Ok(json!({}))
}

async fn verify_config(state: State, c: StepCtx) -> Result<Value, RpcError> {
    let mut s = state.lock().await;
    let root = c.deployment.app_root.clone();
    let p = s.prepared(&c).await?;
    let mut paths = Vec::new();
    for f in p.files.files.iter().filter(|f| !is_services(f)) {
        s.verify_file(&c, &format!("{root}/{}", f.path), f).await?;
        paths.push(f.path.clone());
    }
    if let Some(site) = &p.files.site {
        s.verify_file(&c, &staged_site(site), site).await?;
        paths.push(format!("{}.next", site.path));
    }
    Ok(json!({ "files": paths }))
}

async fn undo_config(state: State, c: StepCtx) -> Result<Value, RpcError> {
    let mut s = state.lock().await;
    let d = Arc::clone(&c.deployment);
    let site = s
        .prepared
        .as_ref()
        .and_then(|p| p.files.site.as_ref().map(staged_site));
    let session = s.session(&c).await?;
    if let Some(path) = site {
        session
            .run("fs.remove", &param(&[("path", &path)]), None)
            .await?;
    }
    let r = session
        .run("release.remove", &release_params(&d), None)
        .await?;
    if r == "kept" {
        (c.log)("This release's folder is from an earlier deployment: left there");
    }
    Ok(json!({ "release": r }))
}

// ---------------------------------------------------------------- S7

async fn ensure_services(state: State, c: StepCtx) -> Result<Value, RpcError> {
    let mut s = state.lock().await;
    let d = Arc::clone(&c.deployment);
    let p = s.prepared(&c).await?;
    let root = &d.app_root;
    let named = |name: &str| {
        param(&[
            ("name", name),
            ("slug", &d.slug),
            ("environment", &d.environment),
        ])
    };
    s.session(&c)
        .await?
        .run("docker.network_ensure", &named(&p.plan.network), None)
        .await?;
    let mut fresh = Vec::new();
    for v in &p.plan.volumes {
        let made = s
            .session(&c)
            .await?
            .run("docker.volume_ensure", &named(v), None)
            .await?;
        if made == "created" {
            fresh.push(v.as_str());
        }
    }
    let project = services_project(&d);
    let now = s.containers(&c, &project).await?;
    for x in &now {
        if !p.plan.managed.iter().any(|m| m.name == x.service) {
            (c.log)(&format!(
                "{} isn't in this release's services any more: left running, with its data",
                x.service
            ));
        }
    }
    if p.plan.managed.is_empty() {
        return Ok(json!({}));
    }
    // Every image first, so a slow or failing download changes nothing.
    for m in &p.plan.managed {
        c.token.checkpoint()?;
        (c.log)(&format!("{}: {}", m.name, m.image));
        let session = s.session(&c).await?;
        let image = param(&[("image", &m.image)]);
        tokio::select! {
            r = session.run("docker.pull_missing", &image, None) => { r?; }
            reason = c.token.cancelled() => return Err(Cancelled { reason }.into()),
        }
    }
    s.mkdir(&c, &format!("{root}/services"), 0o750).await?;
    s.mkdir(&c, &format!("{root}/env"), files::PRIVATE_DIR_MODE)
        .await?;
    let compose = p
        .files
        .files
        .iter()
        .find(|f| f.path == "services/compose.yaml")
        .ok_or_else(|| internal("the services have no Compose file"))?;
    let applied = s.stat(&c, &format!("{root}/{APPLIED}")).await?;
    let wanted = sha(&compose.contents);
    let changed = applied.map(|(_, h)| h) != Some(sha(&wanted));
    for f in p.files.files.iter().filter(|f| is_services(f)) {
        let path = format!("{root}/{}", f.path);
        if f.path == "env/services.env"
            && let Some((_, was)) = s.stat(&c, &path).await?
            && was != sha(&f.contents)
            && p.plan
                .managed
                .iter()
                .any(|m| !fresh.contains(&m.volume.as_str()))
        {
            (c.log)(
                "The database login settings changed. A database keeps the login it was created with: change it in the database too, or the app can't connect",
            );
        }
        s.write(&c, &path, f.mode, &f.contents).await?;
    }
    c.token.checkpoint()?;
    let path = format!("{root}/{}", compose.path);
    let up = param(&[
        ("path", &path),
        ("definition", if changed { "changed" } else { "unchanged" }),
    ]);
    s.session(&c).await?.run("services.up", &up, None).await?;

    let names: Vec<&str> = p.plan.managed.iter().map(|m| m.name.as_str()).collect();
    let start = Instant::now();
    let mut first: Option<BTreeMap<String, u64>> = None;
    let mut said = false;
    loop {
        let now = s.containers(&c, &project).await?;
        let first = first.get_or_insert_with(|| {
            now.iter()
                .map(|x| (x.service.clone(), x.restarts))
                .collect()
        });
        let stuck = match waiting_for(&names, &now, first) {
            Ok(w) if w.is_empty() => break,
            Ok(w) if start.elapsed() < c.health_wait => {
                if !said {
                    (c.log)(&format!("Waiting until healthy: {}", w.join(", ")));
                    said = true;
                }
                None
            }
            Ok(w) => w.first().copied(),
            Err(s) => Some(s),
        };
        if let Some(service) = stuck {
            return Err(unhealthy(&mut s, &c, &project, service).await);
        }
        tokio::select! {
            () = tokio::time::sleep(HEALTH_LOOK) => {}
            reason = c.token.cancelled() => return Err(Cancelled { reason }.into()),
        }
    }
    s.write(&c, &format!("{root}/{APPLIED}"), files::MODE, &wanted)
        .await?;
    Ok(json!({}))
}

async fn unhealthy(s: &mut Shared, c: &StepCtx, project: &str, service: &str) -> RpcError {
    let logs = match s.session(c).await {
        Ok(session) => session
            .run(
                "docker.service_logs",
                &param(&[("project", project), ("service", service)]),
                None,
            )
            .await
            .unwrap_or_default(),
        Err(_) => String::new(),
    };
    for line in logs.lines() {
        (c.log)(&format!("{service}: {line}"));
    }
    RpcError::veltrix(
        "DEPLOY_SERVICE_UNHEALTHY",
        format!("{service} didn't become healthy; its last lines are in the deployment's log"),
        json!({ "service": service }),
    )
}

async fn verify_services(state: State, c: StepCtx) -> Result<Value, RpcError> {
    let mut s = state.lock().await;
    let p = s.prepared(&c).await?;
    let project = services_project(&c.deployment);
    let now = s.containers(&c, &project).await?;
    let names: Vec<&str> = p.plan.managed.iter().map(|m| m.name.as_str()).collect();
    let first = now
        .iter()
        .map(|x| (x.service.clone(), x.restarts))
        .collect();
    match waiting_for(&names, &now, &first) {
        Ok(w) if w.is_empty() => Ok(json!({
            "network": p.plan.network, "volumes": p.plan.volumes, "healthy": names,
        })),
        Ok(w) => Err(unhealthy(&mut s, &c, &project, w[0]).await),
        Err(name) => Err(unhealthy(&mut s, &c, &project, name).await),
    }
}

// ---------------------------------------------------------------- the list

/// Steps S4 to S7 for one deployment.
pub fn steps() -> Vec<Step> {
    let state: State = Arc::default();
    fn action<F, Fut>(state: &State, f: F) -> Action
    where
        F: Fn(State, StepCtx) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Value, RpcError>> + Send + 'static,
    {
        let state = Arc::clone(state);
        Arc::new(move |c| Box::pin(f(Arc::clone(&state), c)))
    }
    let step = |key, phase, run, verify, undo| Step {
        key,
        phase,
        run,
        verify,
        undo,
        undo_partial: key == "config.write",
        idempotent: true,
        safe_point: true,
    };
    vec![
        step(
            "server.check",
            "preparing",
            action(&state, check),
            action(&state, verify_check),
            None,
        ),
        step(
            "transfer.image",
            "transferring",
            action(&state, transfer),
            action(&state, verify_transfer),
            Some(action(&state, undo_transfer)),
        ),
        step(
            "config.write",
            "transferring",
            action(&state, write_config),
            action(&state, verify_config),
            Some(action(&state, undo_config)),
        ),
        step(
            "services.ensure",
            "transferring",
            action(&state, ensure_services),
            action(&state, verify_services),
            None,
        ),
    ]
}

/// The default for [`StepCtx::health_wait`].
pub const fn health_wait() -> Duration {
    HEALTH_WAIT
}

#[cfg(test)]
mod tests;
