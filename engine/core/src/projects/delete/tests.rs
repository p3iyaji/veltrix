use super::*;
use crate::ipc::secret::uuid_string;
use crate::projects::{Change, NewProject, add, change};

const NOW: &str = "2026-12-26T10:00:00.000Z";

fn db() -> (crate::test_support::TempDir, Database) {
    let t = crate::test_support::TempDir::new("project-delete");
    let d = Database::open(t.path()).unwrap();
    (t, d)
}

async fn workspace(d: &Database) -> [u8; 16] {
    let w = crate::workspaces::create(d, "W".into())
        .await
        .unwrap()
        .unwrap();
    crate::ipc::secret::parse_uuid(w["workspace_id"].as_str().unwrap()).unwrap()
}

async fn project(d: &Database, w: [u8; 16], repo: &str, root: &str, name: &str) -> [u8; 16] {
    let p = add(
        d,
        NewProject {
            workspace: w,
            repository: repo.into(),
            root: root.into(),
            name: name.into(),
            undecided: false,
            initialised_git: false,
        },
        None,
    )
    .await
    .unwrap()
    .unwrap();
    crate::ipc::secret::parse_uuid(p["project_id"].as_str().unwrap()).unwrap()
}

/// History of every kind the deletion removes: a run with a stage, its job and a child job
/// with a log, a discovery job and result, a configuration approval, a pipeline gate's
/// approval, a trigger's state, a secret and a setting.
async fn history(d: &Database, p: [u8; 16], tag: u8) {
    d.write(move |tx| {
        let run = [tag; 16];
        let step = [tag.wrapping_add(1); 16];
        let disc = [tag.wrapping_add(2); 16];
        let job = |id: [u8; 16], kind: &str, parent: Option<[u8; 16]>| {
            tx.execute(
                "INSERT INTO jobs (id, kind, parent_id, project_id, state, input_hash, input,
                   correlation_id, created_at)
                 VALUES (?1, ?2, ?3, ?4, 'succeeded', 'sha256:00', '{}', ?1, ?5)",
                rusqlite::params![
                    id.as_slice(),
                    kind,
                    parent.map(|p| p.to_vec()),
                    p.as_slice(),
                    NOW
                ],
            )
        };
        job(run, "pipeline.run", None)?;
        job(step, "pipeline.step", Some(run))?;
        job(disc, "discovery.run", None)?;
        tx.execute(
            "INSERT INTO pipeline_runs (id, project_id, number, trigger_type, commit_sha,
               config_hash, pipeline_name, state, created_at)
             VALUES (?1, ?2, 1, 'manual', 'abc', 'sha256:00', 'CI', 'succeeded', ?3)",
            rusqlite::params![run.as_slice(), p.as_slice(), NOW],
        )?;
        tx.execute(
            "INSERT INTO pipeline_jobs (id, run_id, stage_id, stage_type, state)
             VALUES (?1, ?2, 'tests', 'tests', 'succeeded')",
            rusqlite::params![step.as_slice(), run.as_slice()],
        )?;
        tx.execute(
            "INSERT INTO log_index (job_id, path, created_at) VALUES (?1, ?2, ?3)",
            rusqlite::params![
                step.as_slice(),
                format!("{}/{}.jsonl.zst", uuid_string(&run), uuid_string(&step)),
                NOW
            ],
        )?;
        tx.execute(
            "INSERT INTO project_profile_versions (id, project_id, job_id, dirty, engine_version,
               pack_versions, catalogue_version, facts, proposal, requires_confirmation, created_at)
             VALUES (?1, ?2, ?1, 0, '1.0', '{}', '2026.12.1', '{}', '{}', '[]', ?3)",
            rusqlite::params![disc.as_slice(), p.as_slice(), NOW],
        )?;
        tx.execute(
            "INSERT INTO config_approvals (id, project_id, config_hash, sensitive_changes, approved_at)
             VALUES (?1, ?2, 'sha256:00', '[]', ?3)",
            rusqlite::params![[tag.wrapping_add(3); 16].as_slice(), p.as_slice(), NOW],
        )?;
        tx.execute(
            "INSERT INTO approvals (id, subject_type, subject_id, bindings, binding_hash, state,
               requested_at)
             VALUES (?1, 'pipeline_gate', ?2, '{}', 'sha256:00', 'rejected', ?3)",
            rusqlite::params![[tag.wrapping_add(4); 16].as_slice(), step.as_slice(), NOW],
        )?;
        tx.execute(
            "INSERT INTO trigger_state (project_id, trigger_key, updated_at) VALUES (?1, 'poll', ?2)",
            rusqlite::params![p.as_slice(), NOW],
        )?;
        tx.execute(
            "INSERT INTO secret_refs (id, project_id, scope_kind, name, current_version,
               created_at, updated_at)
             VALUES (?1, ?2, 'pipeline', 'API_TOKEN', 1, ?3, ?3)",
            rusqlite::params![[tag.wrapping_add(5); 16].as_slice(), p.as_slice(), NOW],
        )?;
        tx.execute(
            "INSERT INTO settings (scope, key, value, updated_at) VALUES (?1, 'mode', '\"guided\"', ?2)",
            rusqlite::params![format!("project:{}", crate::ipc::secret::hex(&p)), NOW],
        )?;
        Ok(())
    })
    .await
    .unwrap();
}

async fn rows(d: &Database, sql: &'static str, id: Vec<u8>) -> i64 {
    d.read(move |c| c.query_row(sql, [id], |r| r.get(0)))
        .await
        .unwrap()
}

#[tokio::test]
async fn an_archived_project_is_deleted_with_its_history_and_can_be_added_again() {
    let (_t, d) = db();
    let w = workspace(&d).await;
    let p = project(&d, w, "/work/repo", ".", "Cadence").await;
    history(&d, p, 0x10).await;
    // Another project's history is left alone.
    let other = project(&d, w, "/work/other", ".", "Other").await;
    history(&d, other, 0x40).await;

    // Not archived yet; then a wrong name.
    assert_eq!(
        delete(&d, p, "Cadence".into(), None).await.unwrap(),
        Err(Problem::NotArchived)
    );
    change(&d, p, Change::Archive, None).await.unwrap().unwrap();
    assert_eq!(
        delete(&d, p, "cadence".into(), None).await.unwrap(),
        Err(Problem::NameMismatch)
    );

    let gone = delete(&d, p, "Cadence".into(), None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(gone.project["name"], "Cadence");
    assert!(gone.repository_forgotten);
    assert_eq!(gone.secrets, vec![[0x15; 16]]);
    assert_eq!(
        gone.logs,
        vec![format!(
            "{}/{}.jsonl.zst",
            uuid_string(&[0x10; 16]),
            uuid_string(&[0x11; 16])
        )]
    );
    assert_eq!(
        gone.counts,
        json!({
            "stages": 1, "runs": 1, "approvals": 1, "logs": 1, "jobs": 3,
            "discovery_results": 1, "config_approvals": 1, "triggers": 1, "secrets": 1,
        })
    );

    let id = p.to_vec();
    for sql in [
        "SELECT count(*) FROM projects WHERE id = ?1",
        "SELECT count(*) FROM jobs WHERE project_id = ?1",
        "SELECT count(*) FROM pipeline_runs WHERE project_id = ?1",
        "SELECT count(*) FROM project_profile_versions WHERE project_id = ?1",
        "SELECT count(*) FROM config_approvals WHERE project_id = ?1",
        "SELECT count(*) FROM trigger_state WHERE project_id = ?1",
        "SELECT count(*) FROM secret_refs WHERE project_id = ?1",
    ] {
        assert_eq!(rows(&d, sql, id.clone()).await, 0, "{sql}");
    }
    let scope = format!("project:{}", crate::ipc::secret::hex(&p));
    let settings: i64 = d
        .read(move |c| {
            c.query_row(
                "SELECT count(*) FROM settings WHERE scope = ?1",
                [scope],
                |r| r.get(0),
            )
        })
        .await
        .unwrap();
    assert_eq!(settings, 0);
    assert_eq!(
        rows(
            &d,
            "SELECT count(*) FROM repositories WHERE path = '/work/repo' AND ?1 IS NOT NULL",
            id.clone()
        )
        .await,
        0
    );
    // The other project keeps everything.
    let o = other.to_vec();
    assert_eq!(
        rows(
            &d,
            "SELECT count(*) FROM jobs WHERE project_id = ?1",
            o.clone()
        )
        .await,
        3
    );
    assert_eq!(
        rows(
            &d,
            "SELECT count(*) FROM approvals WHERE subject_id = ?1",
            [0x41; 16].to_vec()
        )
        .await,
        1
    );
    // The guards are back on: history still can't be deleted.
    assert!(
        d.write(move |tx| tx.execute("DELETE FROM jobs WHERE project_id = ?1", [o.as_slice()]))
            .await
            .is_err()
    );
    // The audit log keeps the deletion.
    let action: String = d
        .read(move |c| {
            c.query_row(
                "SELECT action FROM audit_logs WHERE project_id = ?1 ORDER BY seq DESC LIMIT 1",
                [id.as_slice()],
                |r| r.get(0),
            )
        })
        .await
        .unwrap();
    assert_eq!(action, "project.delete");

    // The folder can be added again, as a new project.
    let again = project(&d, w, "/work/repo", ".", "Cadence").await;
    assert_ne!(again, p);
}

#[tokio::test]
async fn a_shared_repository_and_its_trust_stay() {
    let (_t, d) = db();
    let w = workspace(&d).await;
    let web = project(&d, w, "/work/mono", "apps/web", "Web").await;
    project(&d, w, "/work/mono", "apps/api", "API").await;
    change(&d, web, Change::Archive, None)
        .await
        .unwrap()
        .unwrap();
    let gone = delete(&d, web, "Web".into(), None).await.unwrap().unwrap();
    assert!(!gone.repository_forgotten);
    assert_eq!(
        rows(
            &d,
            "SELECT count(*) FROM repositories WHERE path = '/work/mono' AND ?1 IS NOT NULL",
            vec![]
        )
        .await,
        1
    );
}

#[tokio::test]
async fn busy_projects_and_history_that_must_stay_are_refused() {
    let (_t, d) = db();
    let w = workspace(&d).await;
    let p = project(&d, w, "/work/repo", ".", "App").await;
    history(&d, p, 0x10).await;
    change(&d, p, Change::Archive, None).await.unwrap().unwrap();

    // A queued job.
    d.write(move |tx| {
        tx.execute(
            "INSERT INTO jobs (id, kind, project_id, state, input_hash, input, correlation_id, created_at)
             VALUES (?1, 'discovery.run', ?2, 'queued', 'sha256:00', '{}', ?1, ?3)",
            rusqlite::params![[0x77u8; 16].as_slice(), p.as_slice(), NOW],
        )
    })
    .await
    .unwrap();
    assert_eq!(
        delete(&d, p, "App".into(), None).await.unwrap(),
        Err(Problem::Busy { jobs: 1 })
    );
    d.write(|tx| {
        tx.execute(
            "UPDATE jobs SET state = 'cancelled', finished_at = ?2 WHERE id = ?1",
            rusqlite::params![[0x77u8; 16].as_slice(), NOW],
        )
    })
    .await
    .unwrap();

    // A release.
    d.write(move |tx| {
        tx.execute(
            "INSERT INTO releases (id, project_id, rid, run_id, commit_sha, config_hash,
               dependencies_hash, catalogue_version, digest, digest_kind, platform,
               resolved_images, smoke_test, author, created_at)
             VALUES (?1, ?2, 'r1', ?3, 'abc', 'sha256:00', 'sha256:00', '2026.12.1',
               'sha256:00', 'image_id', 'linux/amd64', '{}', 'passed', 'a', ?4)",
            rusqlite::params![
                [0x78u8; 16].as_slice(),
                p.as_slice(),
                [0x10u8; 16].as_slice(),
                NOW
            ],
        )
    })
    .await
    .unwrap();
    assert_eq!(
        delete(&d, p, "App".into(), None).await.unwrap(),
        Err(Problem::HasHistory(vec!["releases"]))
    );
    // Nothing was removed.
    assert_eq!(
        rows(
            &d,
            "SELECT count(*) FROM jobs WHERE project_id = ?1",
            p.to_vec()
        )
        .await,
        4
    );
    assert_eq!(
        delete(&d, [9; 16], "App".into(), None).await.unwrap(),
        Err(Problem::NotFound)
    );
}
