//! Idempotent retries (Engine Spec §4.9; backlog E04-07).
//!
//! An operation marked `idempotent` in its schema requires `meta.idempotency_key` (checked by
//! [`crate::registry::prepare`]). The engine keeps `(method, key) → (input hash, outcome)` in
//! `idempotency_keys` for [`TTL`] (24 hours):
//!
//! - The same key with the same input (canonical JSON, SHA-256) gets the stored outcome; the
//!   operation doesn't run again.
//! - The same key with different input is refused: `VALIDATION_SCHEMA` with
//!   `details.reason = "idempotency_key_reused"`.
//! - Stored outcomes are results and errors that aren't `retryable` (owner decision,
//!   2026-11-30). After a retryable error (busy, timed out…) nothing is stored, so a retry with
//!   the same key runs again.
//! - Requests with the same key at the same time run one after the other, so the second sees
//!   the first's outcome instead of running twice.
//!
//! Expired keys are deleted by [`prune`], hourly (SQLite spec §6 retention).

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::canonical::canonical_json;
use crate::db::{Database, DbError};
use crate::instance::rfc3339_utc_millis;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::hex;

/// How long a key and its outcome are kept.
pub const TTL: Duration = Duration::from_secs(24 * 3600);

/// How often expired keys are deleted.
pub const PRUNE_INTERVAL: Duration = Duration::from_secs(3600);

/// The hash of an operation's input: SHA-256 of its canonical JSON (RFC 8785), in hex.
pub fn input_hash(input: &Map<String, Value>) -> String {
    let canonical = canonical_json(&Value::Object(input.clone()));
    hex(&Sha256::digest(canonical.as_bytes()))
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The error for a key reused with different input.
pub fn key_reused(method: &str) -> RpcError {
    RpcError::veltrix(
        "VALIDATION_SCHEMA",
        format!("this idempotency_key was already used for {method} with different input"),
        json!({ "reason": "idempotency_key_reused" }),
    )
}

/// Whether `outcome` is kept for replay: results, and errors that aren't retryable.
fn worth_storing(outcome: &Result<Value, RpcError>) -> bool {
    match outcome {
        Ok(_) => true,
        Err(e) => e.data.get("retryable").and_then(Value::as_bool) == Some(false),
    }
}

fn encode(outcome: &Result<Value, RpcError>) -> String {
    match outcome {
        Ok(result) => json!({ "result": result }),
        Err(e) => json!({ "error": { "code": e.code, "message": e.message, "data": e.data } }),
    }
    .to_string()
}

fn decode(stored: &str) -> Option<Result<Value, RpcError>> {
    let v: Value = serde_json::from_str(stored).ok()?;
    if let Some(result) = v.get("result") {
        return Some(Ok(result.clone()));
    }
    let e = v.get("error")?;
    Some(Err(RpcError {
        code: e.get("code")?.as_i64()?,
        message: e.get("message")?.as_str()?.to_owned(),
        data: e.get("data")?.clone(),
    }))
}

type Key = (String, String);

/// The idempotency store.
#[derive(Debug)]
pub struct Idempotency {
    database: Arc<Database>,
    /// One lock per key in use, so requests with the same key run in turn.
    in_flight: Mutex<HashMap<Key, Arc<tokio::sync::Mutex<()>>>>,
}

/// Holds a key's lock; forgets the key when the last holder is done (even if the request is
/// abandoned half-way).
struct Turn<'a> {
    store: &'a Idempotency,
    key: Key,
    lock: Arc<tokio::sync::Mutex<()>>,
    guard: Option<tokio::sync::OwnedMutexGuard<()>>,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        drop(self.guard.take());
        let mut map = self.store.map();
        // The map's reference and ours: nobody else is waiting.
        if Arc::strong_count(&self.lock) == 2 {
            map.remove(&self.key);
        }
    }
}

impl Idempotency {
    /// A store in `database`.
    pub fn new(database: Arc<Database>) -> Self {
        Self {
            database,
            in_flight: Mutex::new(HashMap::new()),
        }
    }

    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<Key, Arc<tokio::sync::Mutex<()>>>> {
        self.in_flight
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    async fn turn(&self, method: &str, key: &str) -> Turn<'_> {
        let key = (method.to_owned(), key.to_owned());
        let lock = Arc::clone(self.map().entry(key.clone()).or_default());
        let guard = Arc::clone(&lock).lock_owned().await;
        Turn {
            store: self,
            key,
            lock,
            guard: Some(guard),
        }
    }

    /// Runs `operation` once per `(method, key)` and input (see the module docs).
    pub async fn run<F, Fut>(
        &self,
        method: &str,
        key: &str,
        input: &Map<String, Value>,
        operation: F,
    ) -> Result<Value, RpcError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<Value, RpcError>>,
    {
        let hash = input_hash(input);
        let _turn = self.turn(method, key).await;

        let (m, k) = (method.to_owned(), key.to_owned());
        let now = rfc3339_utc_millis(now_millis());
        let stored = self
            .database
            .read(move |c| {
                use rusqlite::OptionalExtension;
                c.query_row(
                    "SELECT input_hash, response FROM idempotency_keys
                     WHERE method = ?1 AND key = ?2 AND expires_at > ?3",
                    rusqlite::params![m, k, now],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
                )
                .optional()
            })
            .await
            .map_err(db_error)?;
        if let Some((stored_hash, response)) = stored {
            if stored_hash != hash {
                return Err(key_reused(method));
            }
            if let Some(outcome) = decode(&response) {
                tracing::debug!(method, "idempotent retry answered from the stored outcome");
                return outcome;
            }
            // Unreadable (it can't be, the engine wrote it): run again and replace it.
            tracing::warn!(
                method,
                "stored idempotent outcome is unreadable; running again"
            );
        }

        let outcome = operation().await;
        if worth_storing(&outcome) {
            let (m, k, response) = (method.to_owned(), key.to_owned(), encode(&outcome));
            let created = now_millis();
            let saved = self
                .database
                .write(move |tx| {
                    tx.execute(
                        "INSERT OR REPLACE INTO idempotency_keys
                           (method, key, input_hash, response, created_at, expires_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        rusqlite::params![
                            m,
                            k,
                            hash,
                            response,
                            rfc3339_utc_millis(created),
                            rfc3339_utc_millis(created + TTL.as_millis() as u64),
                        ],
                    )
                    .map(drop)
                })
                .await;
            // The operation has run; its outcome goes back either way. A retry may then run it
            // again, which the log records.
            if let Err(e) = saved {
                tracing::error!(method, "can't store the idempotent outcome: {e}");
            }
        }
        outcome
    }
}

fn db_error(e: DbError) -> RpcError {
    RpcError::veltrix(e.code(), e.to_string(), json!({}))
}

/// Deletes expired keys; returns how many.
pub async fn prune(database: &Database) -> Result<usize, DbError> {
    let now = rfc3339_utc_millis(now_millis());
    database
        .write(move |tx| tx.execute("DELETE FROM idempotency_keys WHERE expires_at <= ?1", [now]))
        .await
}

/// Prunes expired keys every [`PRUNE_INTERVAL`] while the engine runs.
pub async fn prune_hourly(database: Arc<Database>) {
    loop {
        tokio::time::sleep(PRUNE_INTERVAL).await;
        match prune(&database).await {
            Ok(0) => {}
            Ok(n) => tracing::debug!(deleted = n, "expired idempotency keys deleted"),
            Err(e) => tracing::error!("can't delete expired idempotency keys: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn input(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    const KEY: &str = "0193a4b2-0000-7000-8000-0000000000aa";

    fn store(t: &TempDir) -> (Idempotency, Arc<Database>) {
        let db = Arc::new(Database::open(t.path()).unwrap());
        (Idempotency::new(Arc::clone(&db)), db)
    }

    #[test]
    fn the_input_hash_ignores_key_order_and_spacing() {
        let a: Value = serde_json::from_str(r#"{"b": [1, 2.0], "a": "x"}"#).unwrap();
        let b: Value = serde_json::from_str(r#"{"a":"x","b":[1,2]}"#).unwrap();
        assert_eq!(
            input_hash(a.as_object().unwrap()),
            input_hash(b.as_object().unwrap())
        );
        assert_ne!(
            input_hash(&input(json!({"a": "x"}))),
            input_hash(&input(json!({"a": "y"})))
        );
        assert_eq!(input_hash(&Map::new()).len(), 64);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_retry_gets_the_stored_result_without_running_again() {
        let t = TempDir::new("idem-replay");
        let (s, _) = store(&t);
        let runs = AtomicUsize::new(0);
        let op = || async {
            let n = runs.fetch_add(1, Ordering::SeqCst) + 1;
            Ok(json!({ "run": n }))
        };
        let i = input(json!({"name": "web"}));
        assert_eq!(s.run("deploy.start", KEY, &i, op).await.unwrap()["run"], 1);
        assert_eq!(s.run("deploy.start", KEY, &i, op).await.unwrap()["run"], 1);
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        // The key belongs to its method: another method with the same key runs.
        assert_eq!(
            s.run("deploy.rollback", KEY, &i, op).await.unwrap()["run"],
            2
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_key_reused_with_different_input_is_refused() {
        let t = TempDir::new("idem-reuse");
        let (s, _) = store(&t);
        let ok = || async { Ok(json!({})) };
        s.run("deploy.start", KEY, &input(json!({"n": 1})), ok)
            .await
            .unwrap();
        let e = s
            .run("deploy.start", KEY, &input(json!({"n": 2})), || async {
                panic!("must not run")
            })
            .await
            .unwrap_err();
        assert_eq!(e.data["code"], "VALIDATION_SCHEMA");
        assert_eq!(e.data["details"]["reason"], "idempotency_key_reused");
        assert_eq!(e.data["retryable"], false);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn final_errors_are_replayed_and_retryable_ones_run_again() {
        let t = TempDir::new("idem-errors");
        let (s, _) = store(&t);
        let runs = AtomicUsize::new(0);
        let i = input(json!({}));
        let busy = || async {
            runs.fetch_add(1, Ordering::SeqCst);
            // ENGINE_STARTING is retryable in the catalogue.
            Err(RpcError::veltrix("ENGINE_STARTING", "busy", json!({})))
        };
        s.run("a.retryable", KEY, &i, busy).await.unwrap_err();
        s.run("a.retryable", KEY, &i, busy).await.unwrap_err();
        assert_eq!(
            runs.load(Ordering::SeqCst),
            2,
            "retryable errors aren't stored"
        );

        let fail = || async {
            runs.fetch_add(1, Ordering::SeqCst);
            Err(RpcError::veltrix(
                "JOB_CANCELLED",
                "cancelled",
                json!({"x": 1}),
            ))
        };
        let first = s.run("a.final", KEY, &i, fail).await.unwrap_err();
        let again = s.run("a.final", KEY, &i, fail).await.unwrap_err();
        assert_eq!(runs.load(Ordering::SeqCst), 3, "final errors are replayed");
        assert_eq!((again.code, again.message), (first.code, first.message));
        assert_eq!(again.data, first.data);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn simultaneous_requests_with_one_key_run_once() {
        let t = TempDir::new("idem-race");
        let (s, _) = store(&t);
        let s = Arc::new(s);
        let runs = Arc::new(AtomicUsize::new(0));
        let mut tasks = Vec::new();
        for _ in 0..8 {
            let (s, runs) = (Arc::clone(&s), Arc::clone(&runs));
            tasks.push(tokio::spawn(async move {
                s.run("deploy.start", KEY, &input(json!({})), || async {
                    runs.fetch_add(1, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    Ok(json!({"done": true}))
                })
                .await
            }));
        }
        for t in tasks {
            assert_eq!(t.await.unwrap().unwrap(), json!({"done": true}));
        }
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        assert!(s.map().is_empty(), "finished keys are forgotten");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn expired_keys_are_ignored_and_pruned() {
        let t = TempDir::new("idem-expiry");
        let (s, db) = store(&t);
        let i = input(json!({"n": 1}));
        s.run("deploy.start", KEY, &i, || async { Ok(json!(1)) })
            .await
            .unwrap();
        // Age the key past its 24 hours.
        db.write(|tx| {
            tx.execute(
                "UPDATE idempotency_keys SET expires_at = '2000-01-01T00:00:00.000Z'",
                [],
            )
        })
        .await
        .unwrap();
        // Expired: the key is free again, even with different input.
        let r = s
            .run("deploy.start", KEY, &input(json!({"n": 2})), || async {
                Ok(json!(2))
            })
            .await
            .unwrap();
        assert_eq!(r, json!(2));
        db.write(|tx| {
            tx.execute(
                "UPDATE idempotency_keys SET expires_at = '2000-01-01T00:00:00.000Z'",
                [],
            )
        })
        .await
        .unwrap();
        assert_eq!(prune(&db).await.unwrap(), 1);
        assert_eq!(prune(&db).await.unwrap(), 0);
    }

    #[test]
    fn stored_outcomes_round_trip() {
        let ok: Result<Value, RpcError> = Ok(json!({"a": [1, "x"]}));
        assert_eq!(
            decode(&encode(&ok)).unwrap().unwrap(),
            json!({"a": [1, "x"]})
        );
        assert!(decode("{}").is_none());
        assert!(decode("not json").is_none());
    }
}
