//! `job.get`, `job.list` and `job.cancel` against the real engine (Engine Spec §6.1, §4.8;
//! backlog E06-01). The scheduler itself is tested in-process with test job kinds: no real job
//! kind is registered yet.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{Home, call, connect, hello, start_engine, token_of};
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

    // Validated by the schema before the handler sees it.
    let r = call(&mut c, 4, "job.list", json!({ "states": ["sleeping"] })).await;
    assert_eq!(r["error"]["data"]["code"], "PROTOCOL_INVALID_PARAMS", "{r}");
    let r = call(&mut c, 5, "job.get", json!({ "job_id": "not-a-uuid" })).await;
    assert_eq!(r["error"]["data"]["code"], "PROTOCOL_INVALID_PARAMS", "{r}");
}
