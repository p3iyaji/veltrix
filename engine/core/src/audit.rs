//! The hash-chained audit log (Engine Spec §14, decision E17; backlog E05-08).
//!
//! Each record's `hash` is `SHA-256(prev_hash ‖ canonical_json(record))`, where the record is
//! the JSON object below, canonicalised with RFC 8785 ([`crate::canonical`]). `prev_hash` is the
//! previous record's hash; the first record's is 32 zero bytes, or, after retention pruned the
//! oldest records, the `last_hash` of the newest `audit_checkpoints` row.
//!
//! ```json
//! {"action":"audit.export","actor":"local-user","correlation_id":null,
//!  "data":{"records":12},"id":"019376a3-…","prev_hash":"<64 hex>","project_id":null,
//!  "seq":13,"subject_id":null,"subject_type":null,"ts":"2026-11-30T09:12:03.104Z"}
//! ```
//!
//! IDs are lowercase hyphenated UUIDs, hashes lowercase hex, absent values `null`. An export
//! (JSON Lines, one such object per line plus its `"hash"`) can be checked by any tool that
//! implements RFC 8785 and SHA-256.
//!
//! Records are written in the caller's write transaction, so an audited change and its audit
//! record commit together or not at all. Verification detects edited records and records
//! deleted from the middle; it can't detect the newest records being cut off (§14, "Honest
//! limit").

use std::io::{self, BufRead, Write};

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::canonical::canonical_json;
use crate::instance::now_utc_millis;
use crate::ipc::secret::{hex, uuid_string, uuid_v7_bytes};

/// The MVP actor (§14); a user ID in R2.
pub const LOCAL_USER: &str = "local-user";

/// The chain's starting `prev_hash`.
pub const GENESIS: [u8; 32] = [0; 32];

/// What to record. Never put secret values in `data` (§14): names, IDs and purposes only.
#[derive(Debug, Clone, PartialEq)]
pub struct AuditEvent {
    /// Dotted action name, such as `secret.write` (§14 lists the MVP events).
    pub action: String,
    /// Kind of thing acted on, such as `server`.
    pub subject_type: Option<String>,
    /// Its ID.
    pub subject_id: Option<[u8; 16]>,
    /// The project, where there is one.
    pub project_id: Option<[u8; 16]>,
    /// The operation's correlation ID.
    pub correlation_id: Option<[u8; 16]>,
    /// Details: a JSON object without secret values.
    pub data: Map<String, Value>,
}

impl AuditEvent {
    /// An event with only an action and details.
    pub fn new(action: impl Into<String>, data: Value) -> Self {
        Self {
            action: action.into(),
            subject_type: None,
            subject_id: None,
            project_id: None,
            correlation_id: None,
            data: match data {
                Value::Object(m) => m,
                _ => Map::new(),
            },
        }
    }
}

/// A stored record, as listed and exported.
#[derive(Debug, Clone, PartialEq)]
pub struct AuditRecord {
    /// Position in the chain.
    pub seq: i64,
    /// UUIDv7.
    pub id: [u8; 16],
    /// When, `YYYY-MM-DDTHH:MM:SS.sssZ`.
    pub ts: String,
    /// Who.
    pub actor: String,
    /// What.
    pub action: String,
    /// Kind of subject.
    pub subject_type: Option<String>,
    /// Subject ID.
    pub subject_id: Option<[u8; 16]>,
    /// Project.
    pub project_id: Option<[u8; 16]>,
    /// Correlation ID.
    pub correlation_id: Option<[u8; 16]>,
    /// Details.
    pub data: Value,
    /// The previous record's hash.
    pub prev_hash: [u8; 32],
    /// This record's hash.
    pub hash: [u8; 32],
}

impl AuditRecord {
    /// The object the hash covers (everything except `hash`).
    pub fn hashed_object(&self) -> Value {
        let id = |b: &Option<[u8; 16]>| b.as_ref().map(uuid_string);
        json!({
            "seq": self.seq,
            "id": uuid_string(&self.id),
            "ts": self.ts,
            "actor": self.actor,
            "action": self.action,
            "subject_type": self.subject_type,
            "subject_id": id(&self.subject_id),
            "project_id": id(&self.project_id),
            "correlation_id": id(&self.correlation_id),
            "data": self.data,
            "prev_hash": hex(&self.prev_hash),
        })
    }

    /// The hash this record should have.
    pub fn compute_hash(&self) -> [u8; 32] {
        chain_hash(&self.prev_hash, &self.hashed_object())
    }

    /// One export line: the hashed object plus `hash`.
    pub fn export_object(&self) -> Value {
        let mut v = self.hashed_object();
        v["hash"] = Value::String(hex(&self.hash));
        v
    }
}

/// `SHA-256(prev ‖ canonical_json(object))`.
pub fn chain_hash(prev: &[u8; 32], object: &Value) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(prev);
    h.update(canonical_json(object).as_bytes());
    h.finalize().into()
}

fn blob16(v: Option<Vec<u8>>) -> Option<[u8; 16]> {
    v.and_then(|b| b.try_into().ok())
}

fn blob32(v: Vec<u8>) -> [u8; 32] {
    v.try_into().unwrap_or([0xff; 32])
}

fn user_error(e: impl std::error::Error + Send + Sync + 'static) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(e))
}

/// Where the chain continues from: the last record, else the newest checkpoint, else genesis.
fn chain_head(conn: &Connection) -> rusqlite::Result<(i64, [u8; 32])> {
    if let Some((seq, hash)) = conn
        .query_row(
            "SELECT seq, hash FROM audit_logs ORDER BY seq DESC LIMIT 1",
            [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?)),
        )
        .optional()?
    {
        return Ok((seq, blob32(hash)));
    }
    Ok(checkpoint(conn)?.unwrap_or((0, GENESIS)))
}

/// The newest checkpoint: the last pruned `seq` and its hash.
fn checkpoint(conn: &Connection) -> rusqlite::Result<Option<(i64, [u8; 32])>> {
    conn.query_row(
        "SELECT pruned_through_seq, last_hash FROM audit_checkpoints
         ORDER BY pruned_through_seq DESC LIMIT 1",
        [],
        |r| Ok((r.get::<_, i64>(0)?, blob32(r.get::<_, Vec<u8>>(1)?))),
    )
    .optional()
}

/// Appends `event` to the chain inside `tx`, the transaction of the change it describes.
pub fn record(tx: &Transaction<'_>, event: &AuditEvent) -> rusqlite::Result<AuditRecord> {
    let (last_seq, prev_hash) = chain_head(tx)?;
    let mut rec = AuditRecord {
        seq: last_seq + 1,
        id: uuid_v7_bytes().map_err(user_error)?,
        ts: now_utc_millis(),
        actor: LOCAL_USER.into(),
        action: event.action.clone(),
        subject_type: event.subject_type.clone(),
        subject_id: event.subject_id,
        project_id: event.project_id,
        correlation_id: event.correlation_id,
        data: Value::Object(event.data.clone()),
        prev_hash,
        hash: [0; 32],
    };
    rec.hash = rec.compute_hash();
    tx.execute(
        "INSERT INTO audit_logs (seq, id, ts, actor, action, subject_type, subject_id,
           project_id, correlation_id, data, prev_hash, hash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            rec.seq,
            rec.id.as_slice(),
            rec.ts,
            rec.actor,
            rec.action,
            rec.subject_type,
            rec.subject_id.as_ref().map(|b| b.as_slice()),
            rec.project_id.as_ref().map(|b| b.as_slice()),
            rec.correlation_id.as_ref().map(|b| b.as_slice()),
            canonical_json(&rec.data),
            rec.prev_hash.as_slice(),
            rec.hash.as_slice(),
        ],
    )?;
    Ok(rec)
}

const SELECT: &str = "SELECT seq, id, ts, actor, action, subject_type, subject_id, project_id,
    correlation_id, data, prev_hash, hash FROM audit_logs";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<AuditRecord> {
    let data: String = r.get(9)?;
    Ok(AuditRecord {
        seq: r.get(0)?,
        id: blob16(Some(r.get(1)?)).unwrap_or([0; 16]),
        ts: r.get(2)?,
        actor: r.get(3)?,
        action: r.get(4)?,
        subject_type: r.get(5)?,
        subject_id: blob16(r.get(6)?),
        project_id: blob16(r.get(7)?),
        correlation_id: blob16(r.get(8)?),
        // An unparseable `data` can't hash correctly, so verification reports the record.
        data: serde_json::from_str(&data).unwrap_or(Value::String(data)),
        prev_hash: blob32(r.get(10)?),
        hash: blob32(r.get(11)?),
    })
}

/// Records after `after_seq`, oldest first, at most `limit`.
pub fn list(conn: &Connection, after_seq: i64, limit: u32) -> rusqlite::Result<Vec<AuditRecord>> {
    query(
        conn,
        &Query {
            after_seq: Some(after_seq),
            limit,
            ..Query::default()
        },
    )
}

/// What `audit.list` asks for (E09-11): a page in either order, optionally filtered.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    /// Newest first (paged with `before_seq`) instead of oldest first (paged with `after_seq`).
    pub newest_first: bool,
    pub after_seq: Option<i64>,
    pub before_seq: Option<i64>,
    /// Records whose action starts with this (`settings.` or `deploy.start`).
    pub action_prefix: Option<String>,
    pub project_id: Option<[u8; 16]>,
    pub correlation_id: Option<[u8; 16]>,
    /// At or after, and before, these times: `YYYY-MM-DDTHH:MM:SS.sssZ`, as stored.
    pub from: Option<String>,
    pub to: Option<String>,
    pub limit: u32,
}

/// One page of records for `q`. The action filter compares a prefix exactly (no `LIKE`, whose
/// `_` would match any character in names such as `settings.security_changed`).
pub fn query(conn: &Connection, q: &Query) -> rusqlite::Result<Vec<AuditRecord>> {
    let mut clauses: Vec<&str> = Vec::new();
    let mut args: Vec<rusqlite::types::Value> = Vec::new();
    use rusqlite::types::Value as V;
    if let Some(after) = q.after_seq {
        clauses.push("seq > ?");
        args.push(V::Integer(after));
    }
    if let Some(before) = q.before_seq {
        clauses.push("seq < ?");
        args.push(V::Integer(before));
    }
    if let Some(prefix) = &q.action_prefix {
        clauses.push("substr(action, 1, length(?)) = ?");
        args.push(V::Text(prefix.clone()));
        args.push(V::Text(prefix.clone()));
    }
    if let Some(p) = q.project_id {
        clauses.push("project_id = ?");
        args.push(V::Blob(p.to_vec()));
    }
    if let Some(c) = q.correlation_id {
        clauses.push("correlation_id = ?");
        args.push(V::Blob(c.to_vec()));
    }
    if let Some(from) = &q.from {
        clauses.push("ts >= ?");
        args.push(V::Text(from.clone()));
    }
    if let Some(to) = &q.to {
        clauses.push("ts < ?");
        args.push(V::Text(to.clone()));
    }
    let filter = if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", clauses.join(" AND "))
    };
    let order = if q.newest_first { "DESC" } else { "ASC" };
    args.push(V::Integer(i64::from(q.limit)));
    let mut stmt = conn.prepare(&format!("{SELECT} {filter} ORDER BY seq {order} LIMIT ?"))?;
    stmt.query_map(rusqlite::params_from_iter(args), row)?
        .collect()
}

/// A UTC RFC 3339 time (`…Z`, with or without milliseconds) as stored, `…:SS.sssZ`, so times
/// compare as text. Anything else (another offset, a malformed time) is `None`.
pub fn stored_time(t: &str) -> Option<String> {
    let b = t.as_bytes();
    let digits =
        |r: std::ops::Range<usize>| b.get(r).is_some_and(|s| s.iter().all(u8::is_ascii_digit));
    let shape = b.len() >= 20
        && digits(0..4)
        && b[4] == b'-'
        && digits(5..7)
        && b[7] == b'-'
        && digits(8..10)
        && b[10] == b'T'
        && digits(11..13)
        && b[13] == b':'
        && digits(14..16)
        && b[16] == b':'
        && digits(17..19)
        && b.last() == Some(&b'Z');
    if !shape {
        return None;
    }
    let rest = &t[19..t.len() - 1];
    let millis = match rest {
        "" => "000".to_owned(),
        r if r.starts_with('.') && r.len() > 1 && r[1..].bytes().all(|c| c.is_ascii_digit()) => {
            format!("{:0<3}", &r[1..r.len().min(4)])
        }
        _ => return None,
    };
    Some(format!("{}.{millis}Z", &t[..19]))
}

/// The result of walking the chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verification {
    /// Records checked.
    pub checked: u64,
    /// The last good record's `seq` (0 if none).
    pub last_good_seq: i64,
    /// Where the chain starts: after this checkpointed `seq`, if retention pruned older records.
    pub from_checkpoint: Option<i64>,
    /// The first problem, if any.
    pub first_broken: Option<Broken>,
}

/// A broken link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broken {
    /// The record where the chain breaks.
    pub seq: i64,
    /// What's wrong.
    pub reason: BrokenReason,
}

/// What's wrong at a broken link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrokenReason {
    /// Records before this one are missing (deleted from the middle).
    Missing,
    /// `prev_hash` doesn't match the previous record's hash.
    PrevHashMismatch,
    /// The record's content doesn't match its hash (edited).
    Altered,
}

impl BrokenReason {
    /// Stable name for the IPC result.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "records_missing",
            Self::PrevHashMismatch => "prev_hash_mismatch",
            Self::Altered => "record_altered",
        }
    }
}

/// Walks the chain from the newest checkpoint (or the start) and reports the first broken
/// link. Run it inside one read transaction for a consistent snapshot.
pub fn verify(conn: &Connection) -> rusqlite::Result<Verification> {
    let cp = checkpoint(conn)?;
    let (mut expected_seq, mut prev) = match cp {
        Some((seq, hash)) => (seq + 1, hash),
        None => (1, GENESIS),
    };
    let mut report = Verification {
        checked: 0,
        last_good_seq: expected_seq - 1,
        from_checkpoint: cp.map(|(s, _)| s),
        first_broken: None,
    };
    let mut stmt = conn.prepare(&format!("{SELECT} ORDER BY seq"))?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let rec = row(r)?;
        report.checked += 1;
        let reason = if rec.seq != expected_seq {
            Some(BrokenReason::Missing)
        } else if rec.prev_hash != prev {
            Some(BrokenReason::PrevHashMismatch)
        } else if rec.compute_hash() != rec.hash {
            Some(BrokenReason::Altered)
        } else {
            None
        };
        if let Some(reason) = reason {
            report.first_broken = Some(Broken {
                seq: rec.seq,
                reason,
            });
            return Ok(report);
        }
        report.last_good_seq = rec.seq;
        prev = rec.hash;
        expected_seq += 1;
    }
    Ok(report)
}

/// Writes the chain as JSON Lines (one [`AuditRecord::export_object`] per line), oldest first.
/// Returns the number of records and the last hash.
pub fn export(conn: &Connection, out: &mut impl Write) -> io::Result<(u64, Option<[u8; 32]>)> {
    let io_err = |e: rusqlite::Error| io::Error::other(e.to_string());
    let mut stmt = conn
        .prepare(&format!("{SELECT} ORDER BY seq"))
        .map_err(io_err)?;
    let mut rows = stmt.query([]).map_err(io_err)?;
    let (mut n, mut last) = (0u64, None);
    while let Some(r) = rows.next().map_err(io_err)? {
        let rec = row(r).map_err(io_err)?;
        writeln!(out, "{}", rec.export_object())?;
        n += 1;
        last = Some(rec.hash);
    }
    out.flush()?;
    Ok((n, last))
}

/// Checks an export on its own, the way an outside tool would: each line's hash, and each
/// line's `prev_hash` against the line before. Returns the number of lines, or the 1-based
/// line number of the first problem.
pub fn verify_export(input: impl BufRead) -> Result<u64, u64> {
    let mut prev: Option<String> = None;
    let mut n = 0u64;
    for line in input.lines() {
        n += 1;
        let Ok(line) = line else { return Err(n) };
        let Ok(Value::Object(mut obj)) = serde_json::from_str::<Value>(&line) else {
            return Err(n);
        };
        let Some(Value::String(hash)) = obj.remove("hash") else {
            return Err(n);
        };
        let Some(prev_hex) = obj
            .get("prev_hash")
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            return Err(n);
        };
        if prev.as_ref().is_some_and(|p| *p != prev_hex) {
            return Err(n);
        }
        let Some(prev_bytes) = unhex32(&prev_hex) else {
            return Err(n);
        };
        if hex(&chain_hash(&prev_bytes, &Value::Object(obj))) != hash {
            return Err(n);
        }
        prev = Some(hash);
    }
    Ok(n)
}

fn unhex32(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(s.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        crate::db::migrate(&mut conn).unwrap();
        conn
    }

    fn add(conn: &mut Connection, action: &str, data: Value) -> AuditRecord {
        let tx = conn.transaction().unwrap();
        let r = record(&tx, &AuditEvent::new(action, data)).unwrap();
        tx.commit().unwrap();
        r
    }

    /// Simulates someone editing the file directly: the append-only triggers are removed.
    fn tamper(conn: &Connection, sql: &str) {
        conn.execute_batch(&format!(
            "DROP TRIGGER audit_logs_no_update; DROP TRIGGER audit_logs_no_delete; {sql}"
        ))
        .unwrap();
    }

    #[test]
    fn query_pages_both_ways_and_filters() {
        let mut conn = db();
        let mut with = |action: &str, project: Option<[u8; 16]>, corr: Option<[u8; 16]>| {
            let tx = conn.transaction().unwrap();
            let mut e = AuditEvent::new(action, json!({}));
            e.project_id = project;
            e.correlation_id = corr;
            let r = record(&tx, &e).unwrap();
            tx.commit().unwrap();
            r
        };
        let a = with("settings.security_changed", None, Some([7; 16]));
        let _b = with("settingsXsecurity", None, None);
        let c = with("deploy.start", Some([3; 16]), Some([7; 16]));
        let d = with("deploy.finish", Some([3; 16]), None);
        let seqs =
            |q: Query| -> Vec<i64> { query(&conn, &q).unwrap().iter().map(|r| r.seq).collect() };
        let all = |q: Query| Query { limit: 100, ..q };

        // Newest first, paged with before_seq.
        assert_eq!(
            seqs(Query {
                newest_first: true,
                limit: 2,
                ..Query::default()
            }),
            [4, 3]
        );
        assert_eq!(
            seqs(Query {
                newest_first: true,
                before_seq: Some(3),
                limit: 2,
                ..Query::default()
            }),
            [2, 1]
        );
        // Oldest first, paged with after_seq.
        assert_eq!(
            seqs(all(Query {
                after_seq: Some(2),
                ..Query::default()
            })),
            [3, 4]
        );

        // The action prefix is exact: `_` and `.` aren't wildcards.
        assert_eq!(
            seqs(all(Query {
                action_prefix: Some("settings.".into()),
                ..Query::default()
            })),
            [a.seq]
        );
        assert_eq!(
            seqs(all(Query {
                action_prefix: Some("deploy.".into()),
                ..Query::default()
            })),
            [c.seq, d.seq]
        );
        assert_eq!(
            seqs(all(Query {
                action_prefix: Some("deploy.start".into()),
                ..Query::default()
            })),
            [c.seq]
        );
        assert_eq!(
            seqs(all(Query {
                action_prefix: Some("settings.security%".into()),
                ..Query::default()
            })),
            Vec::<i64>::new()
        );

        // Project and correlation, together with the action.
        assert_eq!(
            seqs(all(Query {
                project_id: Some([3; 16]),
                ..Query::default()
            })),
            [c.seq, d.seq]
        );
        assert_eq!(
            seqs(all(Query {
                correlation_id: Some([7; 16]),
                action_prefix: Some("deploy".into()),
                ..Query::default()
            })),
            [c.seq]
        );

        // Times: from is inclusive, to exclusive.
        assert_eq!(
            seqs(all(Query {
                from: Some(c.ts.clone()),
                project_id: Some([3; 16]),
                ..Query::default()
            }))[0],
            c.seq
        );
        assert!(
            !seqs(all(Query {
                to: Some(a.ts.clone()),
                ..Query::default()
            }))
            .contains(&a.seq)
        );
    }

    #[test]
    fn times_are_compared_as_stored() {
        assert_eq!(
            stored_time("2026-12-04T09:00:00Z").as_deref(),
            Some("2026-12-04T09:00:00.000Z")
        );
        assert_eq!(
            stored_time("2026-12-04T09:00:00.5Z").as_deref(),
            Some("2026-12-04T09:00:00.500Z")
        );
        assert_eq!(
            stored_time("2026-12-04T09:00:00.123456Z").as_deref(),
            Some("2026-12-04T09:00:00.123Z")
        );
        for bad in [
            "2026-12-04T09:00:00+01:00",
            "2026-12-04 09:00:00Z",
            "yesterday",
            "2026-12-04T09:00:00.Z",
            "",
        ] {
            assert_eq!(stored_time(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_hash_is_reproducible_by_hand() {
        let mut conn = db();
        let r = add(
            &mut conn,
            "server.add",
            json!({"label": "prod-vps", "port": 22}),
        );
        let canonical = canonical_json(&r.hashed_object());
        assert!(canonical.starts_with(r#"{"action":"server.add","actor":"local-user","#));
        assert!(canonical.contains(r#""data":{"label":"prod-vps","port":22}"#));
        assert!(canonical.contains(&format!(r#""prev_hash":"{}""#, "0".repeat(64))));
        let mut h = Sha256::new();
        h.update(GENESIS);
        h.update(canonical.as_bytes());
        let expected: [u8; 32] = h.finalize().into();
        assert_eq!(r.hash, expected);
        assert_eq!(r.seq, 1);
    }

    #[test]
    fn records_chain_and_verify() {
        let mut conn = db();
        let a = add(&mut conn, "server.add", json!({}));
        let b = add(&mut conn, "hostkey.trust", json!({"fp": "SHA256:x"}));
        assert_eq!(b.prev_hash, a.hash);
        assert_eq!(b.seq, 2);
        let v = verify(&conn).unwrap();
        assert_eq!(v.checked, 2);
        assert_eq!(v.last_good_seq, 2);
        assert_eq!(v.first_broken, None);
        assert_eq!(list(&conn, 1, 10).unwrap(), vec![b]);
    }

    #[test]
    fn an_edit_is_found() {
        let mut conn = db();
        for i in 0..5 {
            add(&mut conn, "deploy.start", json!({ "n": i }));
        }
        tamper(
            &conn,
            "UPDATE audit_logs SET data = '{\"n\":99}' WHERE seq = 3;",
        );
        let v = verify(&conn).unwrap();
        assert_eq!(
            v.first_broken,
            Some(Broken {
                seq: 3,
                reason: BrokenReason::Altered
            })
        );
        assert_eq!(v.last_good_seq, 2);
    }

    #[test]
    fn an_edit_with_a_recomputed_hash_breaks_the_next_link() {
        let mut conn = db();
        for i in 0..4 {
            add(&mut conn, "deploy.start", json!({ "n": i }));
        }
        // A careful forger recomputes record 2's hash, but record 3 still points at the old one.
        let mut r2 = list(&conn, 1, 1).unwrap().remove(0);
        r2.data = json!({"n": 42});
        let forged = r2.compute_hash();
        tamper(
            &conn,
            &format!(
                "UPDATE audit_logs SET data = '{{\"n\":42}}', hash = X'{}' WHERE seq = 2;",
                hex(&forged)
            ),
        );
        let v = verify(&conn).unwrap();
        assert_eq!(
            v.first_broken,
            Some(Broken {
                seq: 3,
                reason: BrokenReason::PrevHashMismatch
            })
        );
    }

    #[test]
    fn a_deletion_in_the_middle_is_found() {
        let mut conn = db();
        for i in 0..4 {
            add(&mut conn, "deploy.start", json!({ "n": i }));
        }
        tamper(&conn, "DELETE FROM audit_logs WHERE seq = 2;");
        let v = verify(&conn).unwrap();
        assert_eq!(
            v.first_broken,
            Some(Broken {
                seq: 3,
                reason: BrokenReason::Missing
            })
        );
    }

    #[test]
    fn the_chain_continues_and_verifies_from_a_retention_checkpoint() {
        let mut conn = db();
        for i in 0..4 {
            add(&mut conn, "deploy.start", json!({ "n": i }));
        }
        // Retention (E05-03): checkpoint the last pruned record, then delete through it.
        let r2 = list(&conn, 1, 1).unwrap().remove(0);
        conn.execute_batch(&format!(
            "UPDATE engine_flags SET active = 1 WHERE name = 'retention';
             INSERT INTO audit_checkpoints VALUES (X'{}', 2, X'{}', 't');
             DELETE FROM audit_logs WHERE seq <= 2;
             UPDATE engine_flags SET active = 0 WHERE name = 'retention';",
            "aa".repeat(16),
            hex(&r2.hash)
        ))
        .unwrap();
        let v = verify(&conn).unwrap();
        assert_eq!(
            (v.checked, v.from_checkpoint, v.first_broken),
            (2, Some(2), None)
        );
        // Even with every record pruned, new records continue from the checkpoint.
        conn.execute_batch(
            "UPDATE engine_flags SET active = 1 WHERE name = 'retention';
             DELETE FROM audit_logs;
             UPDATE engine_flags SET active = 0 WHERE name = 'retention';",
        )
        .unwrap();
        let mut conn = conn;
        let next = add(&mut conn, "audit.export", json!({}));
        assert_eq!(next.seq, 3);
        assert_eq!(next.prev_hash, r2.hash);
        assert_eq!(verify(&conn).unwrap().first_broken, None);
    }

    #[test]
    fn an_export_verifies_independently_and_detects_edits() {
        let mut conn = db();
        for i in 0..3 {
            add(
                &mut conn,
                "secret.write",
                json!({ "name": format!("KEY_{i}"), "ratio": 0.1 }),
            );
        }
        let mut out = Vec::new();
        let (n, last) = export(&conn, &mut out).unwrap();
        assert_eq!(n, 3);
        assert_eq!(Some(list(&conn, 2, 1).unwrap()[0].hash), last);
        assert_eq!(verify_export(out.as_slice()), Ok(3));
        let edited = String::from_utf8(out).unwrap().replace("KEY_1", "KEY_X");
        assert_eq!(verify_export(edited.as_bytes()), Err(2));
    }
}
