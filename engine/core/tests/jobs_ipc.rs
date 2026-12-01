//! `job.get`, `job.list`, `job.cancel`, `job.resume` and `logs.read` against the real engine (Engine Spec
//! §6.1, §4.8, §8.3; backlog E06-01, E06-04). The scheduler itself is tested in-process with test job kinds: no real job
//! kind is registered yet.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{Home, call, call_raw, connect, hello, start_engine, token_of};
use serde_json::json;

const UNKNOWN: &str = "0193a4b2-0000-7000-8000-00000000abcd";

#[tokio::test(flavor = "multi_thread")]
async fn job_operations_answer_through_the_registry() {
    let home = Home::new("jobs");
    let (_engine, endpoint) = start_engine(&home);
    let mut c = connect(&endpoint).await;
    hello(&mut c, &token_of(&home), "desktop").await;

    let r = call(&mut c, 1, "job.list", json!({})).await;
    assert_eq!(
        r["result"],
        json!({ "jobs": [], "next_before_job_id": null }),
        "{r}"
    );

    let r = call(&mut c, 2, "job.get", json!({ "job_id": UNKNOWN })).await;
    assert_eq!(r["error"]["data"]["code"], "JOB_NOT_FOUND", "{r}");

    let r = call(&mut c, 3, "job.cancel", json!({ "job_id": UNKNOWN })).await;
    assert_eq!(r["error"]["data"]["code"], "JOB_NOT_FOUND", "{r}");

    // job.resume is idempotent: it needs an idempotency key.
    let r = call(&mut c, 6, "job.resume", json!({ "job_id": UNKNOWN })).await;
    assert!(r["error"].is_object(), "{r}");
    let meta = json!({
        "operation_id": veltrix_core::ipc::secret::uuid_v7().unwrap(),
        "idempotency_key": veltrix_core::ipc::secret::uuid_v7().unwrap(),
    });
    let params = json!({ "meta": meta, "input": { "job_id": UNKNOWN } });
    let r = call_raw(&mut c, 7, "job.resume", params).await;
    assert_eq!(r["error"]["data"]["code"], "JOB_NOT_FOUND", "{r}");

    let r = call(
        &mut c,
        8,
        "logs.read",
        json!({ "job_id": UNKNOWN, "from_seq": 1 }),
    )
    .await;
    assert_eq!(r["error"]["data"]["code"], "JOB_NOT_FOUND", "{r}");
    let r = call(
        &mut c,
        9,
        "logs.read",
        json!({ "job_id": UNKNOWN, "limit": 0 }),
    )
    .await;
    assert_eq!(r["error"]["data"]["code"], "PROTOCOL_INVALID_PARAMS", "{r}");

    // Validated by the schema before the handler sees it.
    let r = call(&mut c, 4, "job.list", json!({ "states": ["sleeping"] })).await;
    assert_eq!(r["error"]["data"]["code"], "PROTOCOL_INVALID_PARAMS", "{r}");
    let r = call(&mut c, 5, "job.get", json!({ "job_id": "not-a-uuid" })).await;
    assert_eq!(r["error"]["data"]["code"], "PROTOCOL_INVALID_PARAMS", "{r}");
}
