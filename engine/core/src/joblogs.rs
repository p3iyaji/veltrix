//! Job logs in files (Engine Spec §9.3, decision E15; backlog E06-06).
//!
//! - **Files:** each job writes `<data>/logs/<run-id>/<job-id>.jsonl.zst` (the run is the parent
//!   job, or the job itself). One JSON object per line, `{seq, ts, stream, step, line}`, where
//!   `seq` is the seq of the `log` event that carried the line on `job/<id>`: lines are written
//!   as the event bus publishes them ([`LogSink`]), so log events replay from the file with the
//!   seq clients already saw.
//! - **Frames:** lines are compressed in Zstandard frames of about [`FRAME_BYTES`] of JSON. Each
//!   data frame follows a skippable frame holding its first and last seq and its compressed
//!   length, so a range is found by hopping from header to header and only the frames needed
//!   are decompressed. Standard `zstd -d` ignores the skippable frames. A frame cut short by a
//!   crash is dropped when the file is next opened.
//! - **Index:** `log_index` holds the path, line count, file size, first and last timestamps and
//!   whether output was dropped; it is updated when a job (or attempt) ends.
//! - **Limits:** a line longer than [`MAX_LINE_BYTES`] is cut with a marker. After
//!   [`MAX_JOB_BYTES`] of output a job's further lines are dropped and one `log_truncated` event
//!   says so.
//! - **Masking:** every line passes through a [`Masker`] before anything else sees it, so
//!   secrets never reach the file or a client (§12.2; [`crate::masking`], E06-07).
//!
//! The bus calls [`LogSink::persist`] under its lock, so writing is synchronous and short: a
//! line is appended to an in-memory frame, and a full frame (about 64 KiB) is compressed and
//! appended to the file.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Map, Value, json};

use crate::db::{Database, DbError};
use crate::events::{Delivery, Event, LogSink, ReplaySource};
use crate::instance::now_utc_millis;
use crate::ipc::secret::{parse_uuid, uuid_string};

/// Longest line kept whole, in bytes (§9.3).
pub const MAX_LINE_BYTES: usize = 16 * 1024;
/// Output kept per job, in bytes of line text (§9.3).
pub const MAX_JOB_BYTES: u64 = 200 * 1024 * 1024;
/// Uncompressed JSON per frame before it is compressed and written.
pub const FRAME_BYTES: usize = 64 * 1024;
/// Appended to a line cut at [`MAX_LINE_BYTES`].
pub const TRUNCATION_MARKER: &str = " …[line truncated by VELTRIX]";
/// Zstandard level: the library default, fast enough to run under the bus lock.
const LEVEL: i32 = 3;
/// Skippable-frame magic for frame headers (zstd reserves 0x184D2A50–5F for these).
const HEADER_MAGIC: u32 = 0x184D_2A5A;
/// first_seq, last_seq, compressed length: three little-endian u64s.
const HEADER_LEN: u32 = 24;

/// Removes secrets from job output before it is stored or sent (§12.2). The engine's is
/// [`crate::masking::Masking`].
pub trait Masker: Send + Sync {
    /// `line` of job `job` with every known secret replaced.
    fn mask(&self, job: &[u8; 16], line: &str) -> String;
    /// `v` with job `job`'s secrets masked in every string (results, errors, events).
    fn mask_value(&self, _job: &[u8; 16], v: &Value) -> Value {
        v.clone()
    }
    /// Registers secret `name` for job `job` before it is released to it. Returns whether it
    /// will be masked (values under 6 characters aren't).
    fn protect(&self, _job: [u8; 16], _name: &str, _value: &secrecy::SecretString) -> bool {
        false
    }
    /// Drops job `job`'s secrets (an attempt ended).
    fn forget(&self, _job: &[u8; 16]) {}
}

/// Masks nothing (tests of other parts).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoMasking;

impl Masker for NoMasking {
    fn mask(&self, _job: &[u8; 16], line: &str) -> String {
        line.to_owned()
    }
}

/// Where a line came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    /// The process's standard output.
    Stdout,
    /// Its standard error.
    Stderr,
    /// VELTRIX itself (step started, retried, …).
    System,
}

impl Stream {
    /// The name in log records.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stdout => "stdout",
            Self::Stderr => "stderr",
            Self::System => "system",
        }
    }
}

/// What [`JobLogs::accept`] decided about a line.
#[derive(Debug, Clone, PartialEq)]
pub enum Accepted {
    /// Publish this line object (`{ts, stream, step, line}`).
    Line(Value),
    /// The job just reached [`MAX_JOB_BYTES`]: drop the line and report `log_truncated`.
    CapReached,
    /// Dropped: the job is over its cap.
    Dropped,
}

/// A page of [`JobLogs::read`].
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    /// Records `{seq, ts, stream, step, line}`, whole batches only.
    pub lines: Vec<Value>,
    /// The `from_seq` of the next page, if there is more.
    pub next_seq: Option<u64>,
    /// Whether output was dropped at the job's cap.
    pub truncated: bool,
}

#[derive(Default)]
struct Usage {
    bytes: u64,
    truncated: bool,
}

struct Writer {
    path: PathBuf,
    file: File,
    /// Lines not yet compressed.
    pending: Vec<u8>,
    pending_first: u64,
    pending_last: u64,
    lines: u64,
    first_ts: Option<String>,
    last_ts: Option<String>,
}

/// Job log files and their index (see the module docs).
pub struct JobLogs {
    dir: PathBuf,
    database: Arc<Database>,
    reader: Mutex<rusqlite::Connection>,
    masker: Arc<dyn Masker>,
    writers: Mutex<HashMap<[u8; 16], Writer>>,
    usage: Mutex<HashMap<[u8; 16], Usage>>,
    cap: u64,
}

impl std::fmt::Debug for JobLogs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JobLogs").field("dir", &self.dir).finish()
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The job ID of a `job/<id>` topic.
fn job_of(topic: &str) -> Option<[u8; 16]> {
    parse_uuid(topic.strip_prefix("job/")?)
}

/// `line` cut to at most [`MAX_LINE_BYTES`] (on a character boundary) plus the marker.
fn cap_line(line: String) -> String {
    if line.len() <= MAX_LINE_BYTES {
        return line;
    }
    let mut end = MAX_LINE_BYTES;
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{TRUNCATION_MARKER}", &line[..end])
}

impl JobLogs {
    /// Logs under `<data>/logs`, indexed in `database`; every line goes through `masker`.
    pub fn new(
        data: &Path,
        database: Arc<Database>,
        masker: Arc<dyn Masker>,
    ) -> Result<Arc<Self>, DbError> {
        Ok(Arc::new(Self {
            dir: data.join("logs"),
            reader: Mutex::new(database.open_reader()?),
            database,
            masker,
            writers: Mutex::new(HashMap::new()),
            usage: Mutex::new(HashMap::new()),
            cap: MAX_JOB_BYTES,
        }))
    }

    fn relative(job: &[u8; 16], run: &[u8; 16]) -> String {
        format!("{}/{}.jsonl.zst", uuid_string(run), uuid_string(job))
    }

    /// Opens job `job`'s file (in run `run`) for writing and records it in the index. A file
    /// left by an earlier attempt or engine run is continued, after dropping a frame a crash
    /// cut short.
    pub async fn begin(&self, job: [u8; 16], run: [u8; 16]) -> io::Result<()> {
        if lock(&self.writers).contains_key(&job) {
            return Ok(());
        }
        let relative = match self.indexed_path(&job) {
            Some(p) => p,
            None => Self::relative(&job, &run),
        };
        let path = self.dir.join(&relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Drop a frame a crash cut short. Truncating needs a writable handle: Windows refuses
        // it through an append-only one.
        {
            let mut check = OpenOptions::new()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(&path)?;
            let (good_end, _) = scan(&mut check)?;
            if good_end < check.metadata()?.len() {
                tracing::warn!(job = %uuid_string(&job), "dropping a log frame cut short");
                check.set_len(good_end)?;
                check.sync_data()?;
            }
        }
        let file = OpenOptions::new().append(true).open(&path)?;
        let now = now_utc_millis();
        let rel = relative.clone();
        self.database
            .write(move |c| {
                c.execute(
                    "INSERT INTO log_index (job_id, path, created_at) VALUES (?1, ?2, ?3)
                     ON CONFLICT (job_id) DO NOTHING",
                    rusqlite::params![job.as_slice(), rel, now],
                )
            })
            .await
            .map_err(io::Error::other)?;
        let (lines, first_ts, last_ts, truncated) = self.indexed_counts(&job);
        lock(&self.usage).entry(job).or_default().truncated |= truncated;
        lock(&self.writers).insert(
            job,
            Writer {
                path,
                file,
                pending: Vec::new(),
                pending_first: 0,
                pending_last: 0,
                lines,
                first_ts,
                last_ts,
            },
        );
        Ok(())
    }

    fn indexed_path(&self, job: &[u8; 16]) -> Option<String> {
        use rusqlite::OptionalExtension;
        lock(&self.reader)
            .query_row(
                "SELECT path FROM log_index WHERE job_id = ?1",
                [job.as_slice()],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    fn indexed_counts(&self, job: &[u8; 16]) -> (u64, Option<String>, Option<String>, bool) {
        lock(&self.reader)
            .query_row(
                "SELECT line_count, first_ts, last_ts, truncated FROM log_index
                 WHERE job_id = ?1",
                [job.as_slice()],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)? as u64,
                        r.get(1)?,
                        r.get(2)?,
                        r.get::<_, i64>(3)? == 1,
                    ))
                },
            )
            .unwrap_or((0, None, None, false))
    }

    /// The masker every line goes through.
    pub fn masker(&self) -> &Arc<dyn Masker> {
        &self.masker
    }

    /// Masks and limits one line of job `job` before it is published (§9.3, §12.2).
    pub fn accept(
        &self,
        job: &[u8; 16],
        stream: Stream,
        step: Option<&str>,
        line: &str,
    ) -> Accepted {
        let line = cap_line(self.masker.mask(job, line));
        let mut usage = lock(&self.usage);
        let u = usage.entry(*job).or_default();
        if u.truncated {
            return Accepted::Dropped;
        }
        u.bytes += line.len() as u64;
        if u.bytes > self.cap {
            u.truncated = true;
            return Accepted::CapReached;
        }
        Accepted::Line(json!({
            "ts": now_utc_millis(),
            "stream": stream.as_str(),
            "step": step,
            "line": line,
        }))
    }

    /// Writes the frame waiting in memory, then updates the index. Call when a job (or an
    /// attempt) ends, after its last state change has been published.
    pub async fn finish(&self, job: [u8; 16]) -> io::Result<()> {
        let Some(mut w) = lock(&self.writers).remove(&job) else {
            return Ok(());
        };
        write_frame(&mut w)?;
        w.file.sync_data()?;
        let size = w.file.metadata()?.len();
        let truncated = lock(&self.usage).get(&job).is_some_and(|u| u.truncated);
        let (lines, first, last) = (w.lines, w.first_ts.clone(), w.last_ts.clone());
        self.database
            .write(move |c| {
                c.execute(
                    "UPDATE log_index SET line_count = ?1, byte_size = ?2, first_ts = ?3,
                       last_ts = ?4, truncated = ?5 WHERE job_id = ?6",
                    rusqlite::params![
                        lines as i64,
                        size as i64,
                        first,
                        last,
                        i64::from(truncated),
                        job.as_slice()
                    ],
                )
            })
            .await
            .map_err(io::Error::other)?;
        Ok(())
    }

    /// Records of job `job` with seq ≥ `from_seq`: whole batches, up to `limit` lines (at least
    /// one batch).
    pub fn read(&self, job: &[u8; 16], from_seq: u64, limit: usize) -> io::Result<Page> {
        let truncated =
            lock(&self.usage).get(job).is_some_and(|u| u.truncated) || self.indexed_counts(job).3;
        let records = self.records(job, from_seq.saturating_sub(1), Some(limit))?;
        let mut lines = Vec::new();
        let mut next_seq = None;
        let mut last = None;
        for (seq, rec) in records {
            if last != Some(seq) && lines.len() >= limit.max(1) && last.is_some() {
                next_seq = Some(seq);
                break;
            }
            last = Some(seq);
            lines.push(rec);
        }
        Ok(Page {
            lines,
            next_seq,
            truncated,
        })
    }

    /// `(seq, record)` of job `job` after `after`, oldest first: from the file, then the frame
    /// still in memory. With `want`, stops after the batch that reaches `want + 1` records (one
    /// more batch, so the caller knows whether there is more).
    fn records(
        &self,
        job: &[u8; 16],
        after: u64,
        want: Option<usize>,
    ) -> io::Result<Vec<(u64, Value)>> {
        let (path, pending) = {
            let writers = lock(&self.writers);
            match writers.get(job) {
                Some(w) => (Some(w.path.clone()), w.pending.clone()),
                None => (self.indexed_path(job).map(|p| self.dir.join(p)), Vec::new()),
            }
        };
        let mut out: Vec<(u64, Value)> = Vec::new();
        let enough = |out: &Vec<(u64, Value)>| {
            want.is_some_and(|w| {
                out.len() > w && out.windows(2).last().is_some_and(|p| p[0].0 != p[1].0)
            })
        };
        let take = |bytes: &[u8], out: &mut Vec<(u64, Value)>| {
            for line in bytes.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
                let Ok(rec) = serde_json::from_slice::<Value>(line) else {
                    continue;
                };
                let seq = rec["seq"].as_u64().unwrap_or(0);
                if seq > after {
                    out.push((seq, rec));
                }
            }
        };
        if let Some(path) = path {
            match File::open(&path) {
                Ok(mut file) => {
                    let mut header = [0u8; 8];
                    loop {
                        if enough(&out) {
                            break;
                        }
                        let Some((_, last, len)) = read_header(&mut file, &mut header)? else {
                            break;
                        };
                        if last <= after {
                            file.seek(SeekFrom::Current(len as i64))?;
                            continue;
                        }
                        let mut compressed = vec![0u8; len as usize];
                        if file.read_exact(&mut compressed).is_err() {
                            break; // cut short: the writer drops it when it next opens
                        }
                        let json = zstd::bulk::decompress(&compressed, 64 * FRAME_BYTES)?;
                        take(&json, &mut out);
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        if !enough(&out) {
            take(&pending, &mut out);
        }
        Ok(out)
    }

    /// Writes job `job`'s waiting frame now (tests; the writer otherwise frames by size).
    #[cfg(test)]
    fn flush(&self, job: &[u8; 16]) {
        if let Some(w) = lock(&self.writers).get_mut(job) {
            write_frame(w).unwrap();
        }
    }
}

/// Reads one frame header; `None` at the end of the file or at anything unexpected.
fn read_header(file: &mut File, buf: &mut [u8; 8]) -> io::Result<Option<(u64, u64, u64)>> {
    match file.read_exact(buf) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let magic = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
    let size = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
    if magic != HEADER_MAGIC || size != HEADER_LEN {
        return Ok(None);
    }
    let mut h = [0u8; HEADER_LEN as usize];
    if file.read_exact(&mut h).is_err() {
        return Ok(None);
    }
    let u = |i: usize| u64::from_le_bytes(h[i..i + 8].try_into().unwrap_or_default());
    Ok(Some((u(0), u(8), u(16))))
}

/// The end of the last whole frame, and each whole frame's `(first, last)` seq.
fn scan(file: &mut File) -> io::Result<(u64, Vec<(u64, u64)>)> {
    let len = file.metadata()?.len();
    file.seek(SeekFrom::Start(0))?;
    let mut frames = Vec::new();
    let mut good = 0u64;
    let mut header = [0u8; 8];
    while let Some((first, last, size)) = read_header(file, &mut header)? {
        let end = good + 8 + u64::from(HEADER_LEN) + size;
        if end > len {
            break;
        }
        file.seek(SeekFrom::Start(end))?;
        frames.push((first, last));
        good = end;
    }
    Ok((good, frames))
}

/// Compresses and appends `w`'s waiting lines, if any.
fn write_frame(w: &mut Writer) -> io::Result<()> {
    if w.pending.is_empty() {
        return Ok(());
    }
    let compressed = zstd::bulk::compress(&w.pending, LEVEL)?;
    let mut out = Vec::with_capacity(8 + HEADER_LEN as usize + compressed.len());
    out.extend_from_slice(&HEADER_MAGIC.to_le_bytes());
    out.extend_from_slice(&HEADER_LEN.to_le_bytes());
    out.extend_from_slice(&w.pending_first.to_le_bytes());
    out.extend_from_slice(&w.pending_last.to_le_bytes());
    out.extend_from_slice(&(compressed.len() as u64).to_le_bytes());
    out.extend_from_slice(&compressed);
    w.file.write_all(&out)?;
    w.pending.clear();
    Ok(())
}

impl LogSink for JobLogs {
    fn persist(&self, topic: &str, seq: u64, lines: &[Value]) {
        let Some(job) = job_of(topic) else {
            return;
        };
        let mut writers = lock(&self.writers);
        let Some(w) = writers.get_mut(&job) else {
            tracing::warn!(topic, "log lines for a job without an open log; not stored");
            return;
        };
        for line in lines {
            let mut rec = Map::new();
            rec.insert("seq".into(), json!(seq));
            if let Value::Object(fields) = line {
                rec.extend(fields.clone());
            } else {
                rec.insert("line".into(), line.clone());
            }
            let ts = rec.get("ts").and_then(Value::as_str).map(str::to_owned);
            if w.pending.is_empty() {
                w.pending_first = seq;
            }
            w.pending_last = seq;
            if let Ok(bytes) = serde_json::to_vec(&Value::Object(rec)) {
                w.pending.extend_from_slice(&bytes);
                w.pending.push(b'\n');
            }
            w.lines += 1;
            if w.first_ts.is_none() {
                w.first_ts.clone_from(&ts);
            }
            if ts.is_some() {
                w.last_ts = ts;
            }
        }
        if w.pending.len() >= FRAME_BYTES
            && let Err(e) = write_frame(w)
        {
            tracing::error!(topic, "can't write the job log: {e}");
        }
    }
}

impl ReplaySource for JobLogs {
    fn owns(&self, topic: &str) -> bool {
        job_of(topic).is_some()
    }

    fn replay(&self, topic: &str, after_seq: u64, limit: usize) -> Vec<Event> {
        let Some(job) = job_of(topic) else {
            return Vec::new();
        };
        let records = match self.records(&job, after_seq, None) {
            Ok(r) => r,
            Err(e) => {
                tracing::error!(topic, "log replay failed: {e}");
                return Vec::new();
            }
        };
        let mut events: Vec<Event> = Vec::new();
        for (seq, mut rec) in records {
            if let Value::Object(m) = &mut rec {
                m.remove("seq");
            }
            match events.last_mut() {
                Some(e) if e.seq == seq => {
                    if let Some(lines) = e.data["lines"].as_array_mut() {
                        lines.push(rec);
                    }
                }
                _ => {
                    if events.len() == limit {
                        break;
                    }
                    events.push(Event {
                        topic: topic.to_owned(),
                        seq,
                        ts: rec["ts"].as_str().unwrap_or_default().to_owned(),
                        kind: "log".into(),
                        data: json!({ "lines": [rec] }),
                        delivery: Delivery::Log,
                    });
                }
            }
        }
        events
    }

    fn last_seq(&self, topic: &str) -> u64 {
        let Some(job) = job_of(topic) else {
            return 0;
        };
        if let Some(w) = lock(&self.writers).get(&job)
            && !w.pending.is_empty()
        {
            return w.pending_last;
        }
        let Some(path) = self.indexed_path(&job).map(|p| self.dir.join(p)) else {
            return 0;
        };
        File::open(path)
            .and_then(|mut f| scan(&mut f))
            .map_or(0, |(_, frames)| frames.last().map_or(0, |f| f.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::EventBus;
    use crate::test_support::TempDir;

    const JOB: [u8; 16] = [0x11; 16];
    const RUN: [u8; 16] = [0x22; 16];

    struct Setup {
        t: TempDir,
        db: Arc<Database>,
        logs: Arc<JobLogs>,
        bus: Arc<EventBus>,
    }

    fn setup(name: &str, masker: Arc<dyn Masker>) -> Setup {
        let t = TempDir::new(name);
        let db = Arc::new(Database::open(t.path()).unwrap());
        let logs = JobLogs::new(t.path(), Arc::clone(&db), masker).unwrap();
        let bus = bus_over(&logs);
        Setup { t, db, logs, bus }
    }

    /// A bus (one engine run) whose job topics replay from `logs`.
    fn bus_over(logs: &Arc<JobLogs>) -> Arc<EventBus> {
        let bus = EventBus::with_sources("epoch".into(), vec![Arc::clone(logs) as _]);
        bus.set_log_sink(Arc::clone(logs) as _);
        bus
    }

    fn topic() -> String {
        format!("job/{}", uuid_string(&JOB))
    }

    async fn job_row(db: &Database) {
        db.write(|c| {
            c.execute(
                "INSERT INTO jobs (id, kind, state, input_hash, input, correlation_id, created_at)
                 VALUES (?1, 't', 'running', 'h', '{}', ?1, 'now')",
                [JOB.as_slice()],
            )
        })
        .await
        .unwrap();
    }

    /// `batches` log events of 10 lines (~1 KiB each), so several frames.
    fn write(s: &Setup, batches: usize) {
        let pad = "x".repeat(1000);
        for b in 0..batches {
            for i in 0..10 {
                match s.logs.accept(
                    &JOB,
                    Stream::Stdout,
                    Some("build"),
                    &format!("{b}.{i} {pad}"),
                ) {
                    Accepted::Line(l) => s.bus.log_line(&topic(), l),
                    other => panic!("{other:?}"),
                }
            }
            s.bus.flush_logs();
        }
    }

    #[tokio::test]
    async fn lines_are_stored_in_frames_and_replay_with_their_seq_after_a_restart() {
        let s = setup("joblogs-replay", Arc::new(NoMasking));
        job_row(&s.db).await;
        s.logs.begin(JOB, RUN).await.unwrap();
        write(&s, 20);
        // A state event between batches takes a seq too.
        s.bus
            .publish(&topic(), "progress", json!({ "step": "build" }));
        write(&s, 5);
        s.logs.finish(JOB).await.unwrap();

        let path = s.t.path().join(format!(
            "logs/{}/{}.jsonl.zst",
            uuid_string(&RUN),
            uuid_string(&JOB)
        ));
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.len() < 250 * 1000 / 5, "compressed: {}", bytes.len());
        // Standard zstd reads it: the header frames are skippable.
        let plain = zstd::stream::decode_all(&bytes[..]).unwrap();
        let records: Vec<Value> = plain
            .split(|b| *b == b'\n')
            .filter(|l| !l.is_empty())
            .map(|l| serde_json::from_slice(l).unwrap())
            .collect();
        assert_eq!(records.len(), 250);
        assert_eq!(records[0]["seq"], 1);
        assert_eq!(records[0]["stream"], "stdout");
        assert_eq!(records[0]["step"], "build");
        assert_eq!(records[249]["seq"], 26, "seq 21 was the progress event");
        let (_, frames) = scan(&mut File::open(&path).unwrap()).unwrap();
        assert!(frames.len() > 2, "{frames:?}");

        let (count, size, first, last): (i64, i64, Option<String>, Option<String>) = s
            .db
            .read(|c| {
                c.query_row(
                    "SELECT line_count, byte_size, first_ts, last_ts FROM log_index WHERE job_id = ?1",
                    [JOB.as_slice()],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
            })
            .await
            .unwrap();
        assert_eq!((count, size), (250, bytes.len() as i64));
        assert!(first.is_some() && last.is_some());

        // The next engine run: a new bus continues after the file's last seq, and replays the
        // log events with the seq they had.
        let restarted = bus_over(&s.logs);
        assert_eq!(s.logs.last_seq(&topic()), 26);
        let replay = s.logs.replay(&topic(), 18, 100);
        let seqs: Vec<u64> = replay.iter().map(|e| e.seq).collect();
        assert_eq!(seqs, [19, 20, 22, 23, 24, 25, 26]);
        assert_eq!(replay[0].kind, "log");
        let lines = replay[0].data["lines"].as_array().unwrap();
        assert_eq!(lines.len(), 10);
        assert!(lines[0]["line"].as_str().unwrap().starts_with("18.0 "));
        assert!(lines[0].get("seq").is_none());
        assert_eq!(restarted.publish(&topic(), "progress", json!({})), 27);
    }

    #[tokio::test]
    async fn range_reads_return_whole_batches_and_include_the_frame_in_memory() {
        let s = setup("joblogs-read", Arc::new(NoMasking));
        job_row(&s.db).await;
        s.logs.begin(JOB, RUN).await.unwrap();
        write(&s, 12);
        // Still running: part of it is only in memory.
        let page = s.logs.read(&JOB, 5, 25).unwrap();
        assert_eq!(
            page.lines.len(),
            30,
            "three batches of 10 for a limit of 25"
        );
        let seqs: Vec<u64> = page
            .lines
            .iter()
            .map(|l| l["seq"].as_u64().unwrap())
            .collect();
        assert_eq!((seqs[0], seqs[29]), (5, 7));
        assert_eq!(page.next_seq, Some(8));
        let page = s.logs.read(&JOB, 11, 1000).unwrap();
        assert_eq!(page.lines.len(), 20);
        assert_eq!(page.next_seq, None);
        // A limit below one batch still returns the batch.
        assert_eq!(s.logs.read(&JOB, 1, 1).unwrap().lines.len(), 10);
        s.logs.finish(JOB).await.unwrap();
        assert_eq!(s.logs.read(&JOB, 1, 1000).unwrap().lines.len(), 120);
        // A job without a log.
        assert!(s.logs.read(&[9; 16], 1, 10).unwrap().lines.is_empty());
    }

    #[tokio::test]
    async fn long_lines_are_cut_and_output_past_the_cap_is_dropped() {
        let t = TempDir::new("joblogs-cap");
        let db = Arc::new(Database::open(t.path()).unwrap());
        let mut logs = JobLogs::new(t.path(), db, Arc::new(NoMasking)).unwrap();
        Arc::get_mut(&mut logs).unwrap().cap = 40_000;
        let long = "é".repeat(MAX_LINE_BYTES); // two bytes each: cut on a boundary
        let Accepted::Line(l) = logs.accept(&JOB, Stream::Stderr, None, &long) else {
            panic!()
        };
        let text = l["line"].as_str().unwrap();
        assert!(text.ends_with(TRUNCATION_MARKER));
        assert!(text.len() <= MAX_LINE_BYTES + TRUNCATION_MARKER.len());
        assert_eq!(l["stream"], "stderr");
        assert!(matches!(
            logs.accept(&JOB, Stream::Stdout, None, &long),
            Accepted::Line(_)
        ));
        assert_eq!(
            logs.accept(&JOB, Stream::Stdout, None, &long),
            Accepted::CapReached
        );
        assert_eq!(
            logs.accept(&JOB, Stream::Stdout, None, "short"),
            Accepted::Dropped
        );
        // Other jobs aren't affected.
        assert!(matches!(
            logs.accept(&[2; 16], Stream::Stdout, None, "x"),
            Accepted::Line(_)
        ));
    }

    struct Secret;
    impl Masker for Secret {
        fn mask(&self, _job: &[u8; 16], line: &str) -> String {
            line.replace("s3cret", "******")
        }
    }

    #[tokio::test]
    async fn lines_are_masked_before_anything_else_sees_them() {
        let s = setup("joblogs-mask", Arc::new(Secret));
        job_row(&s.db).await;
        s.logs.begin(JOB, RUN).await.unwrap();
        let Accepted::Line(l) = s.logs.accept(&JOB, Stream::Stdout, None, "token=s3cret") else {
            panic!()
        };
        assert_eq!(l["line"], "token=******");
        s.bus.log_line(&topic(), l);
        s.bus.flush_logs();
        s.logs.finish(JOB).await.unwrap();
        let dir = s.t.path().join("logs");
        let path = dir.join(format!(
            "{}/{}.jsonl.zst",
            uuid_string(&RUN),
            uuid_string(&JOB)
        ));
        let plain = zstd::stream::decode_all(&std::fs::read(path).unwrap()[..]).unwrap();
        let text = String::from_utf8(plain).unwrap();
        assert!(
            text.contains("token=******") && !text.contains("s3cret"),
            "{text}"
        );
    }

    #[tokio::test]
    async fn a_frame_cut_short_by_a_crash_is_dropped_and_the_log_continues() {
        let s = setup("joblogs-crash", Arc::new(NoMasking));
        job_row(&s.db).await;
        s.logs.begin(JOB, RUN).await.unwrap();
        write(&s, 3);
        s.logs.flush(&JOB);
        let path = lock(&s.logs.writers)[&JOB].path.clone();
        // The engine dies mid-write: half a frame at the end, the writer gone.
        lock(&s.logs.writers).remove(&JOB);
        let mut f = OpenOptions::new().append(true).open(&path).unwrap();
        f.write_all(&HEADER_MAGIC.to_le_bytes()).unwrap();
        f.write_all(&HEADER_LEN.to_le_bytes()).unwrap();
        f.write_all(&[7; 20]).unwrap();
        drop(f);
        assert_eq!(
            s.logs.read(&JOB, 1, 1000).unwrap().lines.len(),
            30,
            "read stops at the cut"
        );

        // The next engine run continues the same file.
        let logs = JobLogs::new(s.t.path(), Arc::clone(&s.db), Arc::new(NoMasking)).unwrap();
        let bus = bus_over(&logs);
        logs.begin(JOB, RUN).await.unwrap();
        let Accepted::Line(l) = logs.accept(&JOB, Stream::System, None, "resumed") else {
            panic!()
        };
        bus.log_line(&topic(), l);
        bus.flush_logs();
        logs.finish(JOB).await.unwrap();
        let page = logs.read(&JOB, 1, 1000).unwrap();
        assert_eq!(page.lines.len(), 31);
        assert_eq!(
            page.lines[30]["seq"], 4,
            "seq continues after the file's last"
        );
        assert_eq!(page.lines[30]["line"], "resumed");
    }
}
