use super::*;
use crate::ipc::secret::uuid_string;
use crate::runtime::{Search, detect};
use crate::test_support::TempDir;

fn labels(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn owners_come_from_labels() {
    let id = [0x31; 16];
    let job = uuid_string(&id);
    assert_eq!(owner(&labels(&[(LABEL_JOB, &job)])), Owner::Job(id));
    assert_eq!(owner(&labels(&[(LABEL_RUN, &job)])), Owner::Job(id));
    assert_eq!(owner(&labels(&[(LABEL_PROBE, "1")])), Owner::Probe);
    assert_eq!(owner(&labels(&[(LABEL_JOB, "not-a-uuid")])), Owner::Unknown);
    assert_eq!(owner(&labels(&[])), Owner::Unknown);
}

#[test]
fn rfc3339_times_parse_with_their_zone() {
    assert_eq!(epoch_secs("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(epoch_secs("2000-03-01T00:00:00Z"), Some(951_868_800));
    assert_eq!(
        epoch_secs("2026-12-02T10:00:00.123456789Z"),
        epoch_secs("2026-12-02T10:00:00Z")
    );
    assert_eq!(
        epoch_secs("2026-12-02T11:00:00+01:00"),
        epoch_secs("2026-12-02T10:00:00Z")
    );
    assert_eq!(
        epoch_secs("2026-12-02T05:00:00-05:00"),
        epoch_secs("2026-12-02T10:00:00Z")
    );
    for bad in [
        "",
        "2026-12-02",
        "2026-13-02T10:00:00Z",
        "2026-12-02T10:00:00",
        "2026-12-02T10:00:00+0100",
        "x026-12-02T10:00:00Z",
    ] {
        assert_eq!(epoch_secs(bad), None, "{bad}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_install_label_is_stable_and_private_to_the_install() {
    let (a, b) = (TempDir::new("sweep-a"), TempDir::new("sweep-b"));
    let (da, db) = (
        Database::open(a.path()).unwrap(),
        Database::open(b.path()).unwrap(),
    );
    let la = install_label(&da).await.unwrap();
    assert_eq!(la.len(), 32);
    assert!(la.bytes().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(install_label(&da).await.unwrap(), la, "created once");
    assert_ne!(
        install_label(&db).await.unwrap(),
        la,
        "each install has its own"
    );
    // The label isn't the stored ID itself.
    let id: String = da
        .read(|c| {
            c.query_row(
                "SELECT value FROM engine_meta WHERE key = 'install_id'",
                [],
                |r| r.get(0),
            )
        })
        .await
        .unwrap();
    assert!(!la.contains(&id[..8]));
}

#[tokio::test(flavor = "multi_thread")]
async fn removal_follows_the_job_and_probe_age() {
    let dir = TempDir::new("sweep-rules");
    let db = Database::open(dir.path()).unwrap();
    let (running, finished, unknown) = ([0x41; 16], [0x42; 16], [0x43; 16]);
    insert_job(&db, running, false).await;
    insert_job(&db, finished, true).await;
    let cutoff = "2026-12-02T10:00:00.000Z";
    let for_job = |id: [u8; 16]| labels(&[(LABEL_JOB, &uuid_string(&id))]);
    assert!(
        !should_remove(&db, &for_job(running), None, cutoff)
            .await
            .unwrap()
    );
    assert!(
        should_remove(&db, &for_job(finished), None, cutoff)
            .await
            .unwrap()
    );
    assert!(
        should_remove(&db, &for_job(unknown), None, cutoff)
            .await
            .unwrap()
    );
    let probe = labels(&[(LABEL_PROBE, "1")]);
    for (created, gone) in [
        (Some("2026-12-02T09:59:59.999Z"), true),
        (Some("2026-12-02T09:00:00+00:00"), true),
        (Some("2026-12-02T10:00:01Z"), false),
        // Local time with an offset: 05:30-05:00 is 10:30Z, after the cutoff.
        (Some("2026-12-02T05:30:00-05:00"), false),
        (Some("2026-12-02T10:30:00+01:00"), true),
        (Some("yesterday"), false),
        (None, false),
    ] {
        assert_eq!(
            should_remove(&db, &probe, created, cutoff).await.unwrap(),
            gone,
            "{created:?}"
        );
    }
    assert!(
        !should_remove(&db, &labels(&[]), None, cutoff)
            .await
            .unwrap()
    );
}

async fn insert_job(db: &Database, id: [u8; 16], finished: bool) {
    db.write(move |tx| {
        tx.execute(
            "INSERT INTO jobs (id, kind, state, input_hash, input, correlation_id, created_at,
               finished_at)
             VALUES (?1, 't', ?2, 'h', '{}', ?1, 't', ?3)",
            rusqlite::params![
                id.as_slice(),
                if finished { "succeeded" } else { "running" },
                finished.then_some("2026-12-02T09:00:00.000Z")
            ],
        )
        .map(drop)
    })
    .await
    .unwrap();
}

/// Against a real runtime: only this install's resources of finished or unknown jobs go.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_sweep_removes_only_this_installs_orphans() {
    let d = detect(&Search::system(), None).await;
    let Some((i, docker)) = d.selected.clone() else {
        eprintln!("no container runtime: skipped");
        return;
    };
    if d.reports[i].info.as_ref().is_none_or(|x| x.os != "linux") {
        eprintln!("not a Linux-container runtime: skipped");
        return;
    }
    let dir = TempDir::new("sweep-real");
    let db = Database::open(dir.path()).unwrap();
    let ours = install_label(&db).await.unwrap();
    let theirs = "someone-else-0000";
    let running = crate::ipc::secret::uuid_v7_bytes().unwrap();
    let finished = crate::ipc::secret::uuid_v7_bytes().unwrap();
    let unknown = crate::ipc::secret::uuid_v7_bytes().unwrap();
    insert_job(&db, running, false).await;
    insert_job(&db, finished, true).await;

    let net = |name: String, l: HashMap<String, String>| {
        let docker = docker.clone();
        async move {
            docker
                .create_network(bollard::models::NetworkCreateRequest {
                    name: name.clone(),
                    labels: Some(l),
                    ..Default::default()
                })
                .await
                .unwrap();
            name
        }
    };
    let tag = uuid_string(&running)[..8].to_owned();
    let job_labels = |install: &str, id: [u8; 16]| {
        labels(&[(LABEL_INSTALL, install), (LABEL_JOB, &uuid_string(&id))])
    };
    let keep_running = net(format!("vx-sw-{tag}-run"), job_labels(&ours, running)).await;
    let gone_finished = net(format!("vx-sw-{tag}-fin"), job_labels(&ours, finished)).await;
    let gone_unknown = net(format!("vx-sw-{tag}-unk"), job_labels(&ours, unknown)).await;
    let keep_theirs = net(format!("vx-sw-{tag}-oth"), job_labels(theirs, finished)).await;
    let keep_unlabelled = net(format!("vx-sw-{tag}-none"), HashMap::new()).await;
    let probe_new = net(
        format!("vx-sw-{tag}-probe"),
        labels(&[(LABEL_INSTALL, &ours), (LABEL_PROBE, "1")]),
    )
    .await;

    let swept = sweep(&docker, &db, &ours).await.unwrap();
    assert!(swept.removed >= 2, "{swept:?}");
    let exists = |name: String| {
        let docker = docker.clone();
        async move {
            docker
                .inspect_network(
                    &name,
                    None::<bollard::query_parameters::InspectNetworkOptions>,
                )
                .await
                .is_ok()
        }
    };
    assert!(
        exists(keep_running.clone()).await,
        "running job's network kept"
    );
    assert!(
        !exists(gone_finished).await,
        "finished job's network removed"
    );
    assert!(!exists(gone_unknown).await, "unknown job's network removed");
    assert!(
        exists(keep_theirs.clone()).await,
        "another install's never touched"
    );
    assert!(
        exists(keep_unlabelled.clone()).await,
        "unlabelled never touched"
    );
    assert!(
        exists(probe_new.clone()).await,
        "a recent probe network stays"
    );
    for n in [keep_running, keep_theirs, keep_unlabelled, probe_new] {
        let _ = docker.remove_network(&n).await;
    }
}
