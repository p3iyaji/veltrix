use super::*;
use crate::test_support::TempDir;

async fn setup(name: &str) -> (TempDir, Arc<Database>, StateMachines) {
    let t = TempDir::new(name);
    let db = Arc::new(Database::open(t.path()).unwrap());
    let m = StateMachines::new(Arc::clone(&db), None);
    (t, db, m)
}

fn new(subject: u8, expires_at: Option<&str>) -> NewApproval {
    NewApproval {
        subject_type: "deployment",
        subject_id: [subject; 16],
        bindings: json!({ "digest": "sha256:aaa", "diff_hash": "d1", "environment": "production" }),
        expires_at: expires_at.map(str::to_owned),
        project: None,
        action: "deploy.approval.request",
        data: json!({}),
        correlation_id: [subject; 16],
    }
}

fn decision(approve: bool) -> Decision {
    Decision {
        approve,
        native_dialog: approve,
        device_auth: None,
        action: if approve {
            "deploy.approve"
        } else {
            "deploy.reject"
        },
        data: json!({}),
        project: None,
        correlation_id: [9; 16],
    }
}

async fn history(db: &Database, id: [u8; 16]) -> Vec<String> {
    db.read(move |c| {
        let mut st = c.prepare(
            "SELECT to_state FROM state_transitions WHERE entity_type = 'approval' AND entity_id = ?1 ORDER BY rowid",
        )?;
        let rows = st
            .query_map([id.as_slice()], |r| r.get(0))?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
    })
    .await
    .unwrap()
}

async fn audited_actions(db: &Database) -> Vec<String> {
    db.read(|c| {
        let mut st = c.prepare("SELECT action FROM audit_logs ORDER BY seq")?;
        let rows = st
            .query_map([], |r| r.get(0))?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn requested_decided_once_and_used_once() {
    let (_t, db, m) = setup("approvals-lifecycle").await;
    let id = request(&m, &db, new(1, Some("2099-01-01T00:00:00.000Z")))
        .await
        .unwrap();
    // One approval per subject: asking again gives the same one.
    assert_eq!(request(&m, &db, new(1, None)).await.unwrap(), id);
    let a = get(&db, id).await.unwrap().unwrap();
    assert_eq!(a.state, "pending");
    assert_eq!(a.binding_hash, binding_hash(&new(1, None).bindings));
    assert_eq!(a.binding_hash.len(), 64);

    let a = decide(&m, &db, id, decision(true)).await.unwrap();
    assert_eq!(a.state, "approved");
    assert!(a.decided_at.is_some());
    // Decided once.
    assert!(matches!(
        decide(&m, &db, id, decision(false)).await,
        Err(ApprovalError::AlreadyDecided(s)) if s == "approved"
    ));

    // Used once, for the same bindings.
    consume(&m, &db, id, &new(1, None).bindings, [9; 16])
        .await
        .unwrap();
    assert!(matches!(
        consume(&m, &db, id, &new(1, None).bindings, [9; 16]).await,
        Err(ApprovalError::NotApproved(s)) if s == "consumed"
    ));
    assert_eq!(history(&db, id).await, ["pending", "approved", "consumed"]);
    assert_eq!(
        audited_actions(&db).await,
        [
            "deploy.approval.request",
            "deploy.approve",
            "approval.consume"
        ]
    );
    // The row can't be changed any more.
    let changed = db
        .write(move |tx| {
            tx.execute(
                "UPDATE approvals SET state = 'approved' WHERE id = ?1",
                [id.as_slice()],
            )
            .map(drop)
        })
        .await;
    assert!(changed.is_err());
}

#[tokio::test]
async fn a_changed_binding_invalidates_it() {
    let (_t, db, m) = setup("approvals-bindings").await;
    let id = request(&m, &db, new(2, None)).await.unwrap();
    decide(&m, &db, id, decision(true)).await.unwrap();
    let other = json!({ "digest": "sha256:bbb", "diff_hash": "d1", "environment": "production" });
    match consume(&m, &db, id, &other, [9; 16]).await {
        Err(ApprovalError::Invalidated(why)) => {
            assert_eq!(why, "changed since it was approved: digest")
        }
        other => panic!("{other:?}"),
    }
    let a = get(&db, id).await.unwrap().unwrap();
    assert_eq!(a.state, "invalidated");
    assert_eq!(
        a.invalidated_reason.as_deref(),
        Some("changed since it was approved: digest")
    );
    // Still invalid with the old bindings.
    assert!(matches!(
        consume(&m, &db, id, &new(2, None).bindings, [9; 16]).await,
        Err(ApprovalError::Invalidated(_))
    ));
    let e: RpcError = ApprovalError::Invalidated("x".into()).into();
    assert_eq!(e.data["code"], "APPROVAL_INVALIDATED");
    assert_eq!(
        changed(&json!({"a": 1, "b": 2}), &json!({"a": 1, "c": 3})),
        ["b", "c"]
    );
}

#[tokio::test]
async fn rejected_withdrawn_and_expired() {
    let (_t, db, m) = setup("approvals-ends").await;
    // Rejected: can't be used.
    let rejected = request(&m, &db, new(3, None)).await.unwrap();
    decide(&m, &db, rejected, decision(false)).await.unwrap();
    assert!(matches!(
        consume(&m, &db, rejected, &new(3, None).bindings, [9; 16]).await,
        Err(ApprovalError::NotApproved(s)) if s == "rejected"
    ));

    // Withdrawn before a decision (its run was cancelled).
    let withdrawn = request(&m, &db, new(4, None)).await.unwrap();
    assert!(
        invalidate(&m, &db, withdrawn, "the run was cancelled", [9; 16])
            .await
            .unwrap()
    );
    assert_eq!(history(&db, withdrawn).await, ["pending", "invalidated"]);
    // Nothing to withdraw once it ended.
    assert!(
        !invalidate(&m, &db, rejected, "again", [9; 16])
            .await
            .unwrap()
    );

    // Past its expiry: deciding expires it instead.
    let late = request(&m, &db, new(5, Some("2000-01-01T00:00:00.000Z")))
        .await
        .unwrap();
    assert!(matches!(
        decide(&m, &db, late, decision(true)).await,
        Err(ApprovalError::Expired)
    ));
    assert_eq!(get(&db, late).await.unwrap().unwrap().state, "expired");

    // The sweep: only pending approvals past their expiry.
    let due = request(&m, &db, new(6, Some("2026-12-23T10:00:00.000Z")))
        .await
        .unwrap();
    let later = request(&m, &db, new(7, Some("2026-12-23T12:00:00.000Z")))
        .await
        .unwrap();
    let never = request(&m, &db, new(8, None)).await.unwrap();
    assert_eq!(
        expire_overdue(&m, &db, "2026-12-23T11:00:00.000Z")
            .await
            .unwrap(),
        1
    );
    assert_eq!(get(&db, due).await.unwrap().unwrap().state, "expired");
    assert_eq!(get(&db, later).await.unwrap().unwrap().state, "pending");
    assert_eq!(get(&db, never).await.unwrap().unwrap().state, "pending");
    assert_eq!(
        expire_overdue(&m, &db, "2026-12-23T11:00:00.000Z")
            .await
            .unwrap(),
        0
    );
    // An approved approval doesn't expire (its bindings guard it).
    let approved = request(&m, &db, new(10, Some("2099-01-01T00:00:00.000Z")))
        .await
        .unwrap();
    decide(&m, &db, approved, decision(true)).await.unwrap();
    // Only `later` is pending with an expiry by then; `never` has none.
    assert_eq!(
        expire_overdue(&m, &db, "2100-01-01T00:00:00.000Z")
            .await
            .unwrap(),
        1
    );
    assert_eq!(get(&db, later).await.unwrap().unwrap().state, "expired");
    assert_eq!(get(&db, approved).await.unwrap().unwrap().state, "approved");
}

#[tokio::test]
async fn every_change_is_announced_on_the_engine_topic() {
    let t = TempDir::new("approvals-events");
    let db = Arc::new(Database::open(t.path()).unwrap());
    let bus = crate::events::EventBus::new("test-epoch".into());
    let m = StateMachines::new(Arc::clone(&db), Some(Arc::clone(&bus)));
    let mut events = bus.connect("queue");
    bus.subscribe("queue", &[("engine".to_owned(), None)])
        .unwrap();
    let id = request(&m, &db, new(11, None)).await.unwrap();
    decide(&m, &db, id, decision(true)).await.unwrap();
    consume(&m, &db, id, &new(11, None).bindings, [9; 16])
        .await
        .unwrap();
    let other = request(&m, &db, new(12, None)).await.unwrap();
    invalidate(&m, &db, other, "withdrawn", [9; 16])
        .await
        .unwrap();
    let mut seen = Vec::new();
    for _ in 0..5 {
        let e = tokio::time::timeout(Duration::from_secs(5), events.next())
            .await
            .unwrap();
        assert_eq!(e.kind, "approval");
        assert_eq!(e.data["subject_type"], "deployment");
        seen.push(e.data["state"].as_str().unwrap().to_owned());
    }
    assert_eq!(
        seen,
        ["pending", "approved", "consumed", "pending", "invalidated"]
    );
}
