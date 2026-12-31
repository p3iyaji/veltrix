use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use super::*;
use crate::lifecycle::Lifecycle;
use crate::test_support::TempDir;

/// What test steps did, per deployment.
static DID: LazyLock<Mutex<HashMap<[u8; 16], Vec<String>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn did(id: [u8; 16], what: String) {
    DID.lock().unwrap().entry(id).or_default().push(what);
}

fn done(id: [u8; 16]) -> Vec<String> {
    DID.lock().unwrap().get(&id).cloned().unwrap_or_default()
}

fn step(key: &'static str, phase: &'static str, fails: bool) -> Step {
    let act = move |what: &'static str, fail: bool| -> Action {
        Arc::new(move |c: StepCtx| {
            Box::pin(async move {
                did(c.deployment.id, format!("{what} {key}"));
                if fail {
                    Err(RpcError::veltrix(
                        "REMOTE_ACTION_FAILED",
                        format!("{key} failed"),
                        json!({}),
                    ))
                } else {
                    Ok(json!({ "checked": key }))
                }
            })
        })
    };
    Step {
        key,
        phase,
        run: act("do", fails),
        verify: act("verify", false),
        undo: Some(act("undo", false)),
        undo_partial: false,
        idempotent: true,
        safe_point: true,
    }
}

/// The server container of the lock test, for `slow` steps to look at the lock.
static CONTAINER: Mutex<Option<String>> = Mutex::new(None);

/// A step that takes 1.1 s and notes whether the server lock is this deployment's and has
/// been refreshed since it was taken.
fn slow_step(key: &'static str, phase: &'static str) -> Step {
    let act: Action = Arc::new(move |c: StepCtx| {
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(1100)).await;
            let container = CONTAINER.lock().unwrap().clone();
            if let Some(container) = container {
                let path = format!("{}/.veltrix/deploy.lock", c.deployment.app_root);
                let raw = crate::ssh::testing::docker(&["exec", &container, "cat", &path], None);
                let l = raw.and_then(|r| serde_json::from_str::<serverlock::LockFile>(&r).ok());
                let ours = l
                    .as_ref()
                    .is_some_and(|l| l.deployment_id == uuid_string(&c.deployment.id));
                did(c.deployment.id, format!("{key} locked {ours}"));
                if l.is_some_and(|l| l.refreshed_at > l.acquired_at) {
                    did(c.deployment.id, "refreshed".into());
                }
            }
            Ok(json!({ "checked": key }))
        })
    });
    let undo: Action = Arc::new(move |c: StepCtx| {
        Box::pin(async move {
            did(c.deployment.id, format!("undo {key}"));
            Ok(json!({}))
        })
    });
    Step {
        key,
        phase,
        run: act,
        verify: Arc::new(|_| Box::pin(async { Ok(json!({})) })),
        undo: Some(undo),
        undo_partial: false,
        idempotent: true,
        safe_point: true,
    }
}

/// A step during which another deployment takes the server lock, and which then fails for a
/// reason of its own.
fn stolen_step(key: &'static str, phase: &'static str) -> Step {
    let mut s = step(key, phase, true);
    s.run = Arc::new(move |c: StepCtx| {
        Box::pin(async move {
            let container = CONTAINER.lock().unwrap().clone().unwrap();
            let dir = format!("{}/.veltrix", c.deployment.app_root);
            crate::ssh::testing::docker(
                &[
                    "exec",
                    "-u",
                    "veltrix",
                    &container,
                    "sh",
                    "-c",
                    "cd \"$1\" && exec 9>deploy.lock.guard && flock 9 && printf stolen > new && mv -f new deploy.lock",
                    "sh",
                    &dir,
                ],
                None,
            )
            .expect("the lock is replaced");
            Err(RpcError::veltrix(
                "REMOTE_ACTION_FAILED",
                format!("{key} failed"),
                json!({}),
            ))
        })
    });
    s
}

/// The list is chosen by the app folder's last part: `ok`, `fail`, `partial`, `slow` or
/// `stolen`.
fn test_steps(d: &Deployment) -> Option<Vec<Step>> {
    match d.app_root.rsplit('/').next().unwrap_or_default() {
        "slow" => Some(vec![
            slow_step("prepare.dirs", "preparing"),
            slow_step("transfer.image", "transferring"),
            slow_step("migrate.run", "migrating"),
            step("health.check", "health_checking", false),
        ]),
        "stolen" => Some(vec![
            step("prepare.dirs", "preparing", false),
            stolen_step("transfer.image", "transferring"),
        ]),
        "ok" => Some(vec![
            step("prepare.dirs", "preparing", false),
            step("transfer.image", "transferring", false),
            step("activate.switch", "activating", false),
            step("health.check", "health_checking", false),
        ]),
        "fail" => Some(vec![
            step("prepare.dirs", "preparing", false),
            step("transfer.image", "transferring", false),
            step("migrate.run", "migrating", true),
        ]),
        "partial" => {
            let mut half = step("config.write", "transferring", true);
            half.undo_partial = true;
            Some(vec![step("prepare.dirs", "preparing", false), half])
        }
        _ => None,
    }
}

pub(super) struct Setup {
    pub t: TempDir,
    pub db: Arc<Database>,
    machines: StateMachines,
    pub scheduler: Arc<Scheduler>,
    pub runtime: Arc<crate::runtime::RuntimeState>,
    _lifecycle: Arc<Lifecycle>,
}

pub(super) const PROJECT: [u8; 16] = [9; 16];
const RELEASE: [u8; 16] = [30; 16];
const UNSMOKED: [u8; 16] = [31; 16];

fn env_file(kind: &str, extra: &str) -> String {
    format!(
        r#"{{"schema_version":1,"name":"{kind}","kind":"{kind}","target":"local","deploy":{{"method":"compose"}}{extra}}}"#
    )
}

async fn setup(name: &str) -> Setup {
    setup_with(name, None, serverlock::Timing::default()).await
}

async fn setup_with(
    name: &str,
    vault: Option<Arc<crate::vault::VaultState>>,
    lock_timing: serverlock::Timing,
) -> Setup {
    setup_steps(name, vault, lock_timing, test_steps).await
}

/// A project with two releases, and the job runner with `steps`.
pub(super) async fn setup_steps(
    name: &str,
    vault: Option<Arc<crate::vault::VaultState>>,
    lock_timing: serverlock::Timing,
    steps: fn(&Deployment) -> Option<Vec<Step>>,
) -> Setup {
    let t = TempDir::new(name);
    let db = Arc::new(Database::open(t.path()).unwrap());
    let repo = t.path().join("repo");
    std::fs::create_dir_all(repo.join(".veltrix/environments")).unwrap();
    for kind in ["staging", "production"] {
        std::fs::write(
            repo.join(format!(".veltrix/environments/{kind}.json")),
            env_file(kind, ""),
        )
        .unwrap();
    }
    let path = repo.to_string_lossy().into_owned();
    db.write(move |tx| {
        tx.execute("INSERT INTO workspaces (id, name, created_at) VALUES (?1, 'w', 't')", [[7u8; 16].as_slice()])?;
        tx.execute("INSERT INTO repositories (id, path, created_at) VALUES (?1, ?2, 't')", rusqlite::params![[8u8; 16].as_slice(), path])?;
        tx.execute(
            "INSERT INTO projects (id, workspace_id, repository_id, name, slug, created_at) VALUES (?1, ?2, ?3, 'Shop', 'shop', 't')",
            rusqlite::params![PROJECT.as_slice(), [7u8; 16].as_slice(), [8u8; 16].as_slice()],
        )?;
        tx.execute(
            "INSERT INTO jobs (id, kind, state, input_hash, input, correlation_id, created_at) VALUES (?1, 'pipeline.run', 'succeeded', 'h', '{}', ?1, 't')",
            [[20u8; 16].as_slice()],
        )?;
        tx.execute(
            "INSERT INTO pipeline_runs (id, project_id, number, trigger_type, ref_name, commit_sha, config_hash, pipeline_name, state, created_at)
             VALUES (?1, ?2, 1, 'manual', 'main', ?3, 'cfg1', 'CI', 'succeeded', 't')",
            rusqlite::params![[20u8; 16].as_slice(), PROJECT.as_slice(), "a".repeat(40)],
        )?;
        for (id, rid, smoke) in [(RELEASE, "20261230-101500-aaaaaaaa", "passed"), (UNSMOKED, "20261230-111500-bbbbbbbb", "failed")] {
            tx.execute(
                "INSERT INTO releases (id, project_id, rid, run_id, commit_sha, config_hash, dependencies_hash, catalogue_version,
                   digest, digest_kind, platform, resolved_images, smoke_test, author, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'cfg1', 'dep1', '2026.12.1', ?6, 'image_id', 'linux/amd64', '[]', ?7, 'Ada', 't')",
                rusqlite::params![id.as_slice(), PROJECT.as_slice(), rid, [20u8; 16].as_slice(), "a".repeat(40), format!("sha256:{}", "d".repeat(64)), smoke],
            )?;
        }
        Ok(())
    })
    .await
    .unwrap();
    let lifecycle = Lifecycle::new();
    lifecycle.mark_ready();
    let machines = StateMachines::new(Arc::clone(&db), None);
    let runtime = Arc::new(crate::runtime::RuntimeState::new());
    let runner = Arc::new(DeployRunner {
        database: Arc::clone(&db),
        machines: machines.clone(),
        scheduler: OnceLock::new(),
        steps,
        vault,
        runtime: Arc::clone(&runtime),
        data: t.path().to_path_buf(),
        lock_timing,
        health_wait: prepare::health_wait(),
    });
    let scheduler = Scheduler::new(
        Arc::clone(&db),
        Arc::clone(&lifecycle),
        None,
        vec![Arc::clone(&runner) as Arc<dyn JobRunner>],
        crate::jobs::Limits::default(),
    );
    runner.attach(&scheduler);
    Setup {
        t,
        db,
        machines,
        scheduler,
        runtime,
        _lifecycle: lifecycle,
    }
}

impl Setup {
    pub fn file(&self, kind: &str) -> std::path::PathBuf {
        self.t
            .path()
            .join(format!("repo/.veltrix/environments/{kind}.json"))
    }

    async fn start(&self, kind: &str, method: &str, release: [u8; 16]) -> [u8; 16] {
        self.start_on(kind, method, release, None).await
    }

    async fn start_on(
        &self,
        kind: &str,
        method: &str,
        release: [u8; 16],
        server: Option<[u8; 16]>,
    ) -> [u8; 16] {
        let env_id = environment_row(&self.db, PROJECT, kind, kind)
            .await
            .unwrap();
        let id = crate::ipc::secret::uuid_v7_bytes().unwrap();
        let d = Deployment {
            id,
            project: PROJECT,
            slug: "shop".into(),
            environment: kind.into(),
            environment_id: env_id,
            env_kind: kind.into(),
            server,
            release,
            rid: "20261230-101500-aaaaaaaa".into(),
            digest: format!("sha256:{}", "d".repeat(64)),
            platform: "linux/amd64".into(),
            method: "compose".into(),
            app_root: format!("/srv/veltrix/shop/{kind}/{method}"),
        };
        let file = std::fs::read_to_string(self.file(kind)).unwrap();
        self.scheduler.submit(submission(&d, &file)).await.unwrap();
        id
    }

    async fn deployment(&self, id: [u8; 16]) -> Value {
        get(&self.db, PROJECT, id).await.unwrap()["deployment"].clone()
    }

    /// The deployment, or `null` before its row exists.
    async fn peek(&self, id: [u8; 16]) -> Value {
        get(&self.db, PROJECT, id)
            .await
            .map(|v| v["deployment"].clone())
            .unwrap_or(Value::Null)
    }

    pub async fn wait(&self, id: [u8; 16], want: &[&str]) -> Value {
        for _ in 0..1000 {
            if let Ok(v) = get(&self.db, PROJECT, id).await {
                let d = v["deployment"].clone();
                if want.contains(&d["state"].as_str().unwrap_or_default()) {
                    return d;
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let job = self.scheduler.get(id).await.unwrap();
        panic!(
            "deployment {:?}; job {job:?}; not {want:?}",
            get(&self.db, PROJECT, id).await
        );
    }

    /// Waits for the deployment's job to reach `want`: it follows the deployment's own state a
    /// moment later.
    async fn wait_job(&self, id: [u8; 16], want: &str) {
        let mut state = Value::Null;
        for _ in 0..1000 {
            state = self.scheduler.get(id).await.unwrap().unwrap()["state"].clone();
            if state == want {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the job is {state}, not {want}");
    }

    async fn approval_state(&self, id: [u8; 16]) -> String {
        approvals::of_subject(&self.db, "deployment", id)
            .await
            .unwrap()
            .unwrap()
            .state
    }
}

pub(super) fn keys(d: &Value) -> Vec<String> {
    d["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            format!(
                "{} {}",
                s["key"].as_str().unwrap(),
                s["outcome"].as_str().unwrap()
            )
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_deployment_runs_its_checkpoints_in_order() {
    let s = setup("deploy-ok").await;
    let id = s.start("staging", "ok", RELEASE).await;
    let d = s.wait(id, &["succeeded", "failed"]).await;
    assert_eq!(d["state"], "succeeded", "{d}");
    assert_eq!(
        keys(&d),
        [
            "prepare.dirs succeeded",
            "transfer.image succeeded",
            "activate.switch succeeded",
            "health.check succeeded"
        ]
    );
    assert_eq!(
        d["steps"][0]["verify"],
        json!({ "checked": "prepare.dirs" })
    );
    // do, then verify, step by step.
    assert_eq!(
        done(id),
        [
            "do prepare.dirs",
            "verify prepare.dirs",
            "do transfer.image",
            "verify transfer.image",
            "do activate.switch",
            "verify activate.switch",
            "do health.check",
            "verify health.check"
        ]
    );
    // Readiness stored, nothing blocking for staging; the interim diff hash.
    assert_eq!(d["readiness"]["interim"], true);
    assert_eq!(d["readiness"]["blocking"], false);
    assert!(d["diff_hash"].as_str().unwrap().len() >= 64, "{d}");
    assert_eq!(d["approval"], Value::Null, "staging needs no approval");
    assert_eq!(d["environment"], "staging");
    // The phases it went through, the job's checkpoint, the lock released.
    let (states, checkpoint, locks): (Vec<String>, Option<String>, i64) = s
        .db
        .read(move |c| {
            let mut stmt = c.prepare(
                "SELECT to_state FROM state_transitions WHERE entity_type = 'deployment' AND entity_id = ?1 ORDER BY seq",
            )?;
            let states = stmt
                .query_map([id.as_slice()], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            let cp = c.query_row("SELECT checkpoint FROM jobs WHERE id = ?1", [id.as_slice()], |r| r.get(0))?;
            let locks = c.query_row("SELECT COUNT(*) FROM locks", [], |r| r.get(0))?;
            Ok((states, cp, locks))
        })
        .await
        .unwrap();
    assert_eq!(
        states,
        [
            "queued",
            "readiness",
            "locking",
            "verifying",
            "preparing",
            "transferring",
            "activating",
            "health_checking",
            "succeeded"
        ]
    );
    assert!(checkpoint.unwrap().contains("health.check"));
    assert_eq!(locks, 0);
    let list = list(&s.db, PROJECT, Some("staging".into())).await.unwrap();
    assert_eq!(list["deployments"].as_array().unwrap().len(), 1);
    assert!(list["deployments"][0].get("steps").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failure_before_activation_undoes_what_was_done() {
    let s = setup("deploy-fail").await;
    let id = s.start("staging", "fail", RELEASE).await;
    let d = s.wait(id, &["failed", "succeeded"]).await;
    assert_eq!(d["state"], "failed", "{d}");
    assert_eq!(d["failure_code"], "REMOTE_ACTION_FAILED");
    assert_eq!(
        keys(&d),
        [
            "prepare.dirs succeeded",
            "transfer.image succeeded",
            "migrate.run failed",
            "transfer.image undone",
            "prepare.dirs undone"
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_step_that_stopped_half_way_is_undone_when_it_can_be() {
    let s = setup("deploy-partial").await;
    let id = s.start("staging", "partial", RELEASE).await;
    let d = s.wait(id, &["failed", "succeeded"]).await;
    assert_eq!(
        keys(&d),
        [
            "prepare.dirs succeeded",
            "config.write failed",
            "config.write undone",
            "prepare.dirs undone"
        ],
        "{d}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn production_waits_for_approval_before_the_lock() {
    let s = setup("deploy-approve").await;
    let id = s.start("production", "ok", RELEASE).await;
    let d = s.wait(id, &["awaiting_approval", "failed"]).await;
    assert_eq!(d["state"], "awaiting_approval", "{d}");
    assert_eq!(d["approval"]["state"], "pending");
    s.wait_job(id, "waiting_approval").await;
    let locks: i64 =
        s.db.read(|c| c.query_row("SELECT COUNT(*) FROM locks", [], |r| r.get(0)))
            .await
            .unwrap();
    assert_eq!(locks, 0, "no lock while waiting");
    assert!(done(id).is_empty());
    // The dialog names what's deployed where.
    let req = approve_requirement(&s.db, PROJECT, id).await.unwrap();
    assert!(format!("{req:?}").contains("production"), "{req:?}");

    let r = decide(&s.machines, &s.db, PROJECT, id, true, None, None)
        .await
        .unwrap();
    assert_eq!(r["decision"], "approved");
    let d = s.wait(id, &["succeeded", "failed"]).await;
    assert_eq!(d["state"], "succeeded", "{d}");
    assert_eq!(s.approval_state(id).await, "consumed");
    assert_eq!(d["approval_id"], d["approval"]["approval_id"]);
    // Decided once.
    let e = decide(&s.machines, &s.db, PROJECT, id, true, None, None)
        .await
        .unwrap_err();
    assert_eq!(e.data["code"], "DEPLOY_NOT_AWAITING_APPROVAL");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rejection_or_a_cancel_ends_it_without_running_anything() {
    let s = setup("deploy-reject").await;
    let id = s.start("production", "ok", RELEASE).await;
    s.wait(id, &["awaiting_approval"]).await;
    decide(&s.machines, &s.db, PROJECT, id, false, None, None)
        .await
        .unwrap();
    let d = s.wait(id, &["cancelled", "failed"]).await;
    assert_eq!(d["state"], "cancelled", "{d}");
    assert_eq!(d["failure_code"], "DEPLOY_REJECTED");
    assert!(done(id).is_empty());

    let id = s.start("production", "ok", RELEASE).await;
    s.wait(id, &["awaiting_approval"]).await;
    s.scheduler.cancel(id, id).await.unwrap();
    let d = s.wait(id, &["cancelled", "failed"]).await;
    assert_eq!(d["state"], "cancelled", "{d}");
    assert_eq!(s.approval_state(id).await, "invalidated");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_diff_under_the_lock_sends_it_back_for_approval() {
    let s = setup("deploy-diff").await;
    let id = s.start("production", "ok", RELEASE).await;
    s.wait(id, &["awaiting_approval"]).await;
    let first = s.deployment(id).await["approval"]["approval_id"].clone();
    // Someone changes the environment while it waits.
    std::fs::write(
        s.file("production"),
        env_file("production", r#","variables":{"A":"1"}"#),
    )
    .unwrap();
    decide(&s.machines, &s.db, PROJECT, id, true, None, None)
        .await
        .unwrap();
    // Invalidated, and a new approval is asked for.
    let mut again = Value::Null;
    for _ in 0..500 {
        let d = s.deployment(id).await;
        if d["state"] == "awaiting_approval" && d["approval"]["approval_id"] != first {
            again = d;
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(again["approval"]["state"], "pending", "{again}");
    let a = approvals::get(&s.db, parse_uuid(first.as_str().unwrap()).unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(a.state, "invalidated");
    decide(&s.machines, &s.db, PROJECT, id, true, None, None)
        .await
        .unwrap();
    let d = s.wait(id, &["succeeded", "failed"]).await;
    assert_eq!(d["state"], "succeeded", "{d}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_blocking_readiness_check_stops_it() {
    let s = setup("deploy-blocked").await;
    // Production blocks a release whose smoke test failed.
    let id = s.start("production", "ok", UNSMOKED).await;
    let d = s.wait(id, &["failed", "awaiting_approval"]).await;
    assert_eq!(d["state"], "failed", "{d}");
    assert_eq!(d["failure_code"], "DEPLOY_POLICY_BLOCKED");
    let smoke = d["readiness"]["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "smoke_test")
        .unwrap()
        .clone();
    assert_eq!(smoke["result"], "failed");
    assert_eq!(smoke["blocks"], true);
    // Not run is never passed.
    let n = d["readiness"]["checks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["result"] == "not_run")
        .count();
    assert!(n >= 12, "{d}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lock_left_by_a_finished_deployment_is_taken_over() {
    let s = setup("deploy-lock").await;
    let env = environment_row(&s.db, PROJECT, "staging", "staging")
        .await
        .unwrap();
    s.db.write(move |tx| {
        tx.execute(
            "INSERT INTO jobs (id, kind, state, input_hash, input, correlation_id, created_at) VALUES (?1, 'deployment', 'failed', 'h', '{}', ?1, 't')",
            [[50u8; 16].as_slice()],
        )?;
        tx.execute(
            "INSERT INTO deployments (id, project_id, environment_id, release_id, kind, method, state, created_at)
             VALUES (?1, ?2, ?3, ?4, 'deploy', 'compose', 'failed', 't')",
            rusqlite::params![[50u8; 16].as_slice(), PROJECT.as_slice(), env.as_slice(), RELEASE.as_slice()],
        )?;
        tx.execute(
            "INSERT INTO locks (environment_id, deployment_id, acquired_at, server_lock) VALUES (?1, ?2, 't', 'unknown')",
            rusqlite::params![env.as_slice(), [50u8; 16].as_slice()],
        )
        .map(drop)
    })
    .await
    .unwrap();
    let id = s.start("staging", "ok", RELEASE).await;
    let d = s.wait(id, &["succeeded", "failed"]).await;
    assert_eq!(d["state"], "succeeded", "{d}");
}

#[tokio::test]
async fn environment_rows_are_made_once_and_marked_removed() {
    let s = setup("deploy-envrows").await;
    let a = environment_row(&s.db, PROJECT, "staging", "staging")
        .await
        .unwrap();
    let b = environment_row(&s.db, PROJECT, "staging", "testing")
        .await
        .unwrap();
    assert_eq!(a, b);
    environment_row(&s.db, PROJECT, "qa", "testing")
        .await
        .unwrap();
    mark_removed(&s.db, PROJECT, vec!["staging".into()])
        .await
        .unwrap();
    let rows: Vec<(String, String, bool)> =
        s.db.read(|c| {
            let mut stmt = c.prepare(
                "SELECT name, kind, removed_at IS NOT NULL FROM environments ORDER BY name",
            )?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect()
        })
        .await
        .unwrap();
    assert_eq!(
        rows,
        [
            ("qa".into(), "testing".into(), true),
            ("staging".into(), "testing".into(), false)
        ]
    );
    // Back again: no longer removed.
    environment_row(&s.db, PROJECT, "qa", "testing")
        .await
        .unwrap();
    let removed: bool =
        s.db.read(|c| {
            c.query_row(
                "SELECT removed_at IS NOT NULL FROM environments WHERE name = 'qa'",
                [],
                |r| r.get(0),
            )
        })
        .await
        .unwrap();
    assert!(!removed);
}

#[test]
fn the_interim_diff_hash_follows_the_release_file_and_server() {
    let d = Deployment {
        id: [1; 16],
        project: PROJECT,
        slug: "shop".into(),
        environment: "production".into(),
        environment_id: [2; 16],
        env_kind: "production".into(),
        server: Some([3; 16]),
        release: RELEASE,
        rid: "r".into(),
        digest: format!("sha256:{}", "d".repeat(64)),
        platform: "linux/amd64".into(),
        method: "compose".into(),
        app_root: "/srv".into(),
    };
    let (_, h) = interim_diff(&d, b"{}");
    assert_eq!(interim_diff(&d, b"{}").1, h);
    assert_ne!(interim_diff(&d, b"{ }").1, h);
    let other = Deployment {
        server: Some([4; 16]),
        ..d.clone()
    };
    assert_ne!(interim_diff(&other, b"{}").1, h);
    // Policies: the kind's defaults, then the file's.
    let p = policies(
        &json!({ "policies": { "require_approval": false } }),
        "production",
    );
    assert_eq!(p["require_approval"], false);
    assert_eq!(p["tests_not_run"], "block");
}

/// A deployment to a real OpenSSH server holds its server lock (§9) through its steps,
/// refreshed, and releases it at the end, also after a failure; waits for another's fresh lock
/// (`LOCK_HELD`); pauses on a stale one until `deployment.lock.takeover`, or ends with
/// `LOCK_STALE` when cancelled; and stops with `LOCK_LOST`, undoing nothing, when the lock is
/// taken from it.
#[tokio::test(flavor = "multi_thread")]
async fn deployments_hold_the_server_lock() {
    let Some(srv) = serverlock::tests::sshd("deploy").await else {
        return;
    };
    *CONTAINER.lock().unwrap() = Some(srv.container.clone());
    struct Forget;
    impl Drop for Forget {
        fn drop(&mut self) {
            *CONTAINER.lock().unwrap() = None;
        }
    }
    let _forget = Forget;
    let t = TempDir::new("deploy-lock-vault");
    let keys = crate::vault::FileKeyStore::new(t.path().join("test-vault.key"));
    let vault = Arc::new(crate::vault::VaultState::Ready(
        crate::vault::Vault::open(t.path(), &keys).unwrap(),
    ));
    let timing = serverlock::Timing {
        ttl: 600,
        refresh: Duration::from_millis(300),
        poll: Duration::from_millis(200),
        wait: Duration::from_millis(1500),
    };
    let s = setup_with("deploy-lock", Some(Arc::clone(&vault)), timing).await;
    // The server: prepared (by its inspection), with a deploy key and its host key pinned.
    let port = srv.port;
    let facts = json!({
        "users": { "veltrix_user": true },
        "docker": { "installed": true, "compose": "2.40.0", "version": "28.5.1", "edge_network": true },
        "ports": { "80": { "in_use": true, "process": "docker-proxy" }, "443": { "in_use": true, "process": "docker-proxy" } },
    })
    .to_string();
    s.db.write(move |tx| {
        tx.execute(
            "INSERT INTO servers (id, label, host, port, admin_user, arch, created_at) VALUES (?1, 'web-1', '127.0.0.1', ?2, 'veltrix', 'x86_64', 't')",
            rusqlite::params![[1u8; 16].as_slice(), port],
        )?;
        tx.execute(
            "INSERT INTO inspection_reports (id, server_id, scope, facts, inspection_hash, verdicts, created_at)
             VALUES (?1, ?2, 'full', ?3, 'h', '{}', 't')",
            rusqlite::params![[2u8; 16].as_slice(), [1u8; 16].as_slice(), facts],
        )
        .map(drop)
    })
    .await
    .unwrap();
    let crate::vault::VaultState::Ready(v) = vault.as_ref() else {
        unreachable!()
    };
    let server = crate::hostkeys::server(&s.db, [1; 16]).await.unwrap();
    crate::serverkeys::store_for(
        &s.db,
        v,
        &server,
        &srv.key,
        "server.deploy_key.generate",
        false,
        PROJECT,
        crate::serverkeys::Role::Deploy,
    )
    .await
    .unwrap();
    let probe = crate::ssh::probe("127.0.0.1", port).await.unwrap();
    crate::hostkeys::pin(
        &s.db,
        [1; 16],
        &probe,
        PROJECT,
        crate::hostkeys::How::Confirmed,
    )
    .await
    .unwrap();
    let lock_of = |method: &str| format!("/srv/veltrix/shop/staging/{method}/.veltrix/deploy.lock");
    let exists = |path: &str| srv.sh("test -f \"$1\"", path).is_some();
    let plant = |method: &str, content: &str| {
        let dir = format!("/srv/veltrix/shop/staging/{method}/.veltrix");
        srv.sh(
            &format!("mkdir -p '{dir}' && cd '{dir}' && exec 9>deploy.lock.guard && flock 9 && printf '%s' \"$1\" > new && mv -f new deploy.lock"),
            content,
        )
        .unwrap();
    };
    let now: i64 = srv.sh("date +%s", "").unwrap().parse().unwrap();
    let foreign = |id: &str, expires: i64| {
        format!(
            r#"{{"version":1,"deployment_id":"{id}","project":"shop","environment":"staging","holder":{{"machine_label":"other-mbp","machine_id":"sha256:9","os_user":"bo"}},"veltrix_version":"0.1.0","step":"transferring","acquired_at":10,"refreshed_at":20,"expires_at":{expires}}}"#
        )
    };

    // Held through its steps, refreshed, then released.
    let id = s.start_on("staging", "slow", RELEASE, Some([1; 16])).await;
    let d = s.wait(id, &["succeeded", "failed", "cancelled"]).await;
    assert_eq!(d["state"], "succeeded", "{d}");
    let seen = done(id);
    for key in ["prepare.dirs", "transfer.image", "migrate.run"] {
        assert!(seen.contains(&format!("{key} locked true")), "{seen:?}");
    }
    assert!(seen.contains(&"refreshed".to_owned()), "{seen:?}");
    assert!(!exists(&lock_of("slow")), "released");
    assert_eq!(d["lock"], Value::Null);

    // A failure releases it too.
    let id = s.start_on("staging", "fail", RELEASE, Some([1; 16])).await;
    let d = s.wait(id, &["succeeded", "failed", "cancelled"]).await;
    assert_eq!(d["state"], "failed", "{d}");
    assert!(!exists(&lock_of("fail")));

    // Another deployment's fresh lock: waited for, shown, then LOCK_HELD.
    let other = uuid_string(&[0xee; 16]);
    plant("ok", &foreign(&other, now + 3600));
    let id = s.start_on("staging", "ok", RELEASE, Some([1; 16])).await;
    let mut shown = Value::Null;
    for _ in 0..200 {
        let d = s.peek(id).await;
        if !d["lock"]["held_by"].is_null() {
            shown = d["lock"].clone();
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        shown["held_by"]["holder"]["machine_label"], "other-mbp",
        "{shown}"
    );
    assert_eq!(shown["server_lock"], "not_taken");
    let d = s.wait(id, &["succeeded", "failed", "cancelled"]).await;
    assert_eq!(d["state"], "failed", "{d}");
    assert_eq!(d["failure_code"], "LOCK_HELD");
    assert!(done(id).is_empty());
    assert!(
        srv.sh("cat \"$1\"", &lock_of("ok"))
            .unwrap()
            .contains(&other),
        "someone else's lock stays"
    );

    // A stale one: paused until taken over (native confirmation), then deployed.
    plant("ok", &foreign(&other, now - 5));
    let id = s.start_on("staging", "ok", RELEASE, Some([1; 16])).await;
    let mut asked = false;
    for _ in 0..300 {
        if s.peek(id).await["lock"]["takeover"] == "asked" {
            asked = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(asked, "{}", s.deployment(id).await);
    s.wait_job(id, "waiting_approval").await;
    let req = serverlock::takeover_requirement(&s.db, PROJECT, id)
        .await
        .unwrap();
    assert!(format!("{req:?}").contains("other-mbp"), "{req:?}");
    let r = serverlock::approve_takeover(&s.db, PROJECT, id, None)
        .await
        .unwrap();
    assert_eq!(r["holder"], other);
    let e = serverlock::approve_takeover(&s.db, PROJECT, id, None)
        .await
        .unwrap_err();
    assert_eq!(e.data["code"], "DEPLOY_NOT_AWAITING_TAKEOVER");
    let d = s.wait(id, &["succeeded", "failed", "cancelled"]).await;
    assert_eq!(d["state"], "succeeded", "{d}");
    assert_eq!(
        srv.sh(
            "ls /srv/veltrix/shop/staging/ok/.veltrix | grep -c '^deploy.lock.stale-'",
            ""
        )
        .as_deref(),
        Some("1")
    );
    assert!(!exists(&lock_of("ok")));
    let audited: i64 = s
        .db
        .read(|c| {
            c.query_row(
                "SELECT COUNT(*) FROM audit_logs WHERE action IN ('deployment.lock.takeover', 'deployment.lock.takeover_approved')",
                [],
                |r| r.get(0),
            )
        })
        .await
        .unwrap();
    assert_eq!(audited, 2);

    // Stale, then cancelled: LOCK_STALE, the stale lock left alone.
    plant("ok", &foreign(&other, now - 5));
    let id = s.start_on("staging", "ok", RELEASE, Some([1; 16])).await;
    for _ in 0..300 {
        if s.peek(id).await["lock"]["takeover"] == "asked" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    s.scheduler.cancel(id, id).await.unwrap();
    let d = s.wait(id, &["succeeded", "failed", "cancelled"]).await;
    assert_eq!(d["state"], "cancelled", "{d}");
    assert_eq!(d["failure_code"], "LOCK_STALE");
    assert!(
        srv.sh("cat \"$1\"", &lock_of("ok"))
            .unwrap()
            .contains(&other)
    );

    // Taken from it during a step: LOCK_LOST at the next step, nothing undone.
    let id = s.start_on("staging", "slow", RELEASE, Some([1; 16])).await;
    s.wait(id, &["transferring"]).await;
    plant("slow", &foreign(&other, now + 3600));
    let d = s.wait(id, &["succeeded", "failed", "cancelled"]).await;
    assert_eq!(d["state"], "failed", "{d}");
    assert_eq!(d["failure_code"], "LOCK_LOST");
    assert!(
        done(id).iter().all(|w| !w.starts_with("undo")),
        "{:?}",
        done(id)
    );
    assert!(
        srv.sh("cat \"$1\"", &lock_of("slow"))
            .unwrap()
            .contains(&other),
        "the new holder's lock is left alone"
    );

    // Taken from it during a step that then fails by itself: nothing is undone either.
    let id = s
        .start_on("staging", "stolen", RELEASE, Some([1; 16]))
        .await;
    let d = s.wait(id, &["succeeded", "failed", "cancelled"]).await;
    assert_eq!(d["state"], "failed", "{d}");
    assert_eq!(d["failure_code"], "REMOTE_ACTION_FAILED");
    assert!(
        done(id).iter().all(|w| !w.starts_with("undo")),
        "{:?}",
        done(id)
    );
    assert_eq!(
        srv.sh("cat \"$1\"", &lock_of("stolen")).as_deref(),
        Some("stolen")
    );
}
