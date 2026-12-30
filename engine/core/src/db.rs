//! The engine database, `<data>/engine.db` (SQLite Schema Specification §2–4, §10; Engine Spec
//! §5.2, §8.2, §9.1; backlog E05-01).
//!
//! - **Bundled SQLite** (rusqlite `bundled`): the same version and JSON functions on every OS.
//! - **One writer**: a dedicated thread owns the only read-write connection. Every write is a
//!   closure sent to it and run in its own `BEGIN IMMEDIATE` transaction, so writes are
//!   serialised and atomic. A panic in the writer aborts the process (§3.6): continuing could
//!   leave state half-written.
//! - **Four readers**: read-only connections (`query_only`) used from blocking tasks. WAL lets
//!   them read a consistent snapshot while the writer works.
//! - **Pragmas on every connection** (§2): WAL, `synchronous = FULL`, foreign keys on,
//!   `busy_timeout = 5000`, `trusted_schema = OFF`, `cell_size_check = ON`.
//! - **Migrations**: a small built-in runner (owner decision 2026-11-30, replacing refinery). The
//!   SQL files are embedded from `schemas/sqlite/engine/`; `PRAGMA user_version` records the
//!   version; each migration runs in one transaction and must leave `foreign_key_check` empty.
//!   A database newer than this engine is refused (`DB_SCHEMA_TOO_NEW`). Backups before
//!   migrating and restore on failure come with the first migration after V1 (E05-02).
//! - **Integrity**: `PRAGMA quick_check` at every start.
//! - **Idle checkpoint**: `wal_checkpoint(TRUNCATE)` after 5 minutes without writes.

use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};
use tokio::sync::{Semaphore, oneshot};

use crate::secure_fs;

/// File name inside `<data>`.
pub const ENGINE_DB: &str = "engine.db";
/// Read connections in the pool (§2).
pub const READERS: usize = 4;
/// Checkpoint after this long without a write (§2).
pub const IDLE_CHECKPOINT: Duration = Duration::from_secs(300);

/// Embedded migrations, in order. Version `n` is at index `n - 1`.
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "initial",
        sql: include_str!("../../../schemas/sqlite/engine/V1__initial.sql"),
    },
    Migration {
        version: 2,
        name: "state_seq",
        sql: include_str!("../../../schemas/sqlite/engine/V2__state_seq.sql"),
    },
    Migration {
        version: 3,
        name: "job_limits",
        sql: include_str!("../../../schemas/sqlite/engine/V3__job_limits.sql"),
    },
    Migration {
        version: 4,
        name: "run_pins",
        sql: include_str!("../../../schemas/sqlite/engine/V4__run_pins.sql"),
    },
    Migration {
        version: 5,
        name: "project_erasure",
        sql: include_str!("../../../schemas/sqlite/engine/V5__project_erasure.sql"),
    },
    Migration {
        version: 6,
        name: "server_lock",
        sql: include_str!("../../../schemas/sqlite/engine/V6__server_lock.sql"),
    },
];

/// One forward-only schema migration.
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    /// Schema version it produces.
    pub version: u32,
    /// Short name (the `V<n>__<name>.sql` file name).
    pub name: &'static str,
    /// The SQL.
    pub sql: &'static str,
}

/// The newest schema version this engine knows.
pub fn latest_version() -> u32 {
    MIGRATIONS.last().map_or(0, |m| m.version)
}

/// Database errors.
#[derive(Debug)]
pub enum DbError {
    /// SQLite reported an error.
    Sqlite(rusqlite::Error),
    /// The database was written by a newer engine (`DB_SCHEMA_TOO_NEW`).
    SchemaTooNew {
        /// Version found in the file.
        found: u32,
        /// Newest version this engine knows.
        supported: u32,
    },
    /// A migration failed and was rolled back (`DB_MIGRATION_FAILED`).
    Migration {
        /// The migration's version.
        version: u32,
        /// What went wrong.
        reason: String,
    },
    /// `quick_check` found damage (`DB_CORRUPT`).
    Corrupt(String),
    /// Preparing the file failed.
    Io(std::io::Error),
    /// The writer thread has stopped.
    WriterGone,
}

impl DbError {
    /// The VELTRIX error code, for logs and IPC errors.
    pub fn code(&self) -> &'static str {
        match self {
            Self::SchemaTooNew { .. } => "DB_SCHEMA_TOO_NEW",
            Self::Migration { .. } => "DB_MIGRATION_FAILED",
            Self::Corrupt(_) => "DB_CORRUPT",
            Self::Sqlite(_) | Self::Io(_) | Self::WriterGone => "DB_ERROR",
        }
    }
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite(e) => write!(f, "database error: {e}"),
            Self::SchemaTooNew { found, supported } => write!(
                f,
                "the database is from a newer VELTRIX (schema {found}; this engine knows up to {supported}). Update VELTRIX"
            ),
            Self::Migration { version, reason } => {
                write!(f, "database migration {version} failed: {reason}")
            }
            Self::Corrupt(detail) => write!(f, "the database is damaged: {detail}"),
            Self::Io(e) => write!(f, "can't prepare the database file: {e}"),
            Self::WriterGone => f.write_str("the database writer has stopped"),
        }
    }
}

impl std::error::Error for DbError {}

impl From<rusqlite::Error> for DbError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sqlite(e)
    }
}

/// Applies the per-connection pragmas (§2). `journal_mode` is set by the writer only.
pub(crate) fn apply_pragmas(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "PRAGMA synchronous = FULL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;
         PRAGMA trusted_schema = OFF;
         PRAGMA cell_size_check = ON;",
    )
}

/// Brings `conn` to the latest schema. Returns the version before migrating.
///
/// On a brand-new database, `auto_vacuum = INCREMENTAL` is set first: it only takes effect
/// before the first table exists (SQLite spec open item O1).
pub fn migrate(conn: &mut Connection) -> Result<u32, DbError> {
    migrate_with(conn, MIGRATIONS)
}

fn migrate_with(conn: &mut Connection, migrations: &[Migration]) -> Result<u32, DbError> {
    run_migrations(conn, migrations, ("engine_meta", "schema_version"))
}

/// Brings `conn` to the newest of `migrations`, recording the version in `PRAGMA user_version`
/// and in `meta` (a `(table, key)` the migrations create). Shared by `engine.db` and `vault.db`.
pub fn run_migrations(
    conn: &mut Connection,
    migrations: &[Migration],
    meta: (&str, &str),
) -> Result<u32, DbError> {
    let current: u32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let latest = migrations.last().map_or(0, |m| m.version);
    if current > latest {
        return Err(DbError::SchemaTooNew {
            found: current,
            supported: latest,
        });
    }
    if current == 0 {
        let tables: i64 = conn.query_row(
            "SELECT count(*) FROM sqlite_schema WHERE type = 'table'",
            [],
            |r| r.get(0),
        )?;
        if tables == 0 {
            conn.execute_batch("PRAGMA auto_vacuum = INCREMENTAL;")?;
        }
    }
    for m in migrations.iter().filter(|m| m.version > current) {
        let failed = |reason: String| DbError::Migration {
            version: m.version,
            reason,
        };
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| failed(e.to_string()))?;
        tx.execute_batch(m.sql).map_err(|e| failed(e.to_string()))?;
        tx.pragma_update(None, "user_version", m.version)
            .map_err(|e| failed(e.to_string()))?;
        tx.execute(
            &format!(
                "INSERT INTO {} (key, value) VALUES (?1, ?2)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                meta.0
            ),
            [meta.1.to_owned(), m.version.to_string()],
        )
        .map_err(|e| failed(e.to_string()))?;
        let dangling = foreign_key_problems(&tx).map_err(|e| failed(e.to_string()))?;
        if dangling > 0 {
            return Err(failed(format!("{dangling} row(s) fail foreign_key_check")));
        }
        // Dropping `tx` without commit rolls back on every error path above.
        tx.commit().map_err(|e| failed(e.to_string()))?;
        tracing::info!(version = m.version, name = m.name, "database migrated");
    }
    Ok(current)
}

fn foreign_key_problems(tx: &Transaction<'_>) -> rusqlite::Result<usize> {
    let mut stmt = tx.prepare("PRAGMA foreign_key_check")?;
    let mut rows = stmt.query([])?;
    let mut n = 0;
    while rows.next()?.is_some() {
        n += 1;
    }
    Ok(n)
}

/// `PRAGMA quick_check` (§2): `Ok` when the result is `ok`.
pub fn quick_check(conn: &Connection) -> Result<(), DbError> {
    let mut stmt = conn.prepare("PRAGMA quick_check")?;
    let problems: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<_>>()?;
    if problems == ["ok"] {
        Ok(())
    } else {
        Err(DbError::Corrupt(
            problems.into_iter().take(5).collect::<Vec<_>>().join("; "),
        ))
    }
}

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

/// The open engine database: the writer thread and the read pool.
#[derive(Debug)]
pub struct Database {
    path: PathBuf,
    writer: Option<mpsc::Sender<Job>>,
    writer_thread: Option<JoinHandle<()>>,
    readers: Arc<ReadPool>,
}

#[derive(Debug)]
struct ReadPool {
    idle: Mutex<Vec<Connection>>,
    permits: Semaphore,
}

impl Database {
    /// Opens (creating if needed) `<data>/engine.db`, migrates it, checks it, and starts the
    /// writer thread and the read pool. Blocking; call before serving.
    pub fn open(data_dir: &Path) -> Result<Self, DbError> {
        let path = data_dir.join(ENGINE_DB);
        // Create the file owner-only before SQLite does; `<data>` is already private.
        drop(secure_fs::open_private_file(&path).map_err(DbError::Io)?);

        let mut writer = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let from = migrate_fresh_or_existing(&mut writer)?;
        let mode: String =
            writer.pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get(0))?;
        if !mode.eq_ignore_ascii_case("wal") {
            return Err(DbError::Corrupt(format!(
                "journal_mode is {mode}, expected wal"
            )));
        }
        apply_pragmas(&writer)?;
        quick_check(&writer)?;
        tracing::info!(
            path = %path.display(),
            schema = latest_version(),
            migrated_from = from,
            sqlite = rusqlite::version(),
            "database open"
        );

        let mut readers = Vec::with_capacity(READERS);
        for _ in 0..READERS {
            let r = Connection::open_with_flags(
                &path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            apply_pragmas(&r)?;
            r.execute_batch("PRAGMA query_only = ON;")?;
            readers.push(r);
        }

        let (tx, rx) = mpsc::channel::<Job>();
        let writer_thread = std::thread::Builder::new()
            .name("db-writer".into())
            .spawn(move || writer_loop(writer, rx))
            .map_err(DbError::Io)?;
        Ok(Self {
            path,
            writer: Some(tx),
            writer_thread: Some(writer_thread),
            readers: Arc::new(ReadPool {
                idle: Mutex::new(readers),
                permits: Semaphore::new(READERS),
            }),
        })
    }

    /// The database file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// A separate read-only connection, for code that must read synchronously (event replay
    /// under the event bus's lock, E06-02).
    pub fn open_reader(&self) -> Result<Connection, DbError> {
        let r = Connection::open_with_flags(
            &self.path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        apply_pragmas(&r)?;
        r.execute_batch("PRAGMA query_only = ON;")?;
        Ok(r)
    }

    /// Runs `f` in one `BEGIN IMMEDIATE` transaction on the writer: committed if `f` returns
    /// `Ok`, rolled back otherwise.
    pub async fn write<R, F>(&self, f: F) -> Result<R, DbError>
    where
        R: Send + 'static,
        F: FnOnce(&Transaction<'_>) -> rusqlite::Result<R> + Send + 'static,
    {
        self.write_then(f, |_| {}).await
    }

    /// Like [`Database::write`], then runs `then` on the writer with the outcome: after the
    /// commit, or after the rollback. Writes are committed one at a time, so `then` sees them
    /// in commit order (state events are published this way, E06-02).
    pub async fn write_then<R, F, T>(&self, f: F, then: T) -> Result<R, DbError>
    where
        R: Send + 'static,
        F: FnOnce(&Transaction<'_>) -> rusqlite::Result<R> + Send + 'static,
        T: FnOnce(&rusqlite::Result<R>) + Send + 'static,
    {
        let (reply, answer) = oneshot::channel();
        let job: Job = Box::new(move |conn: &mut Connection| {
            let result = (|| {
                let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let r = f(&tx)?;
                tx.commit()?;
                Ok(r)
            })();
            then(&result);
            let _ = reply.send(result);
        });
        self.writer
            .as_ref()
            .ok_or(DbError::WriterGone)?
            .send(job)
            .map_err(|_| DbError::WriterGone)?;
        answer
            .await
            .map_err(|_| DbError::WriterGone)?
            .map_err(DbError::Sqlite)
    }

    /// Runs `f` on one of the read-only connections, off the async threads.
    pub async fn read<R, F>(&self, f: F) -> Result<R, DbError>
    where
        R: Send + 'static,
        F: FnOnce(&Connection) -> rusqlite::Result<R> + Send + 'static,
    {
        let _permit = self
            .readers
            .permits
            .acquire()
            .await
            .map_err(|_| DbError::WriterGone)?;
        let conn = self
            .readers
            .idle
            .lock()
            .ok()
            .and_then(|mut idle| idle.pop())
            .ok_or(DbError::WriterGone)?;
        let pool = Arc::clone(&self.readers);
        tokio::task::spawn_blocking(move || {
            let result = f(&conn);
            if let Ok(mut idle) = pool.idle.lock() {
                idle.push(conn);
            }
            result.map_err(DbError::Sqlite)
        })
        .await
        .map_err(|_| DbError::WriterGone)?
    }
}

impl Drop for Database {
    /// Stops the writer after its queued writes, checkpoints, and closes.
    fn drop(&mut self) {
        drop(self.writer.take());
        if let Some(t) = self.writer_thread.take() {
            let _ = t.join();
        }
    }
}

/// A new file has no tables and `user_version` 0; an existing one may need migrating.
fn migrate_fresh_or_existing(conn: &mut Connection) -> Result<u32, DbError> {
    apply_pragmas(conn)?;
    migrate(conn)
}

fn writer_loop(mut conn: Connection, jobs: mpsc::Receiver<Job>) {
    let mut dirty = false;
    loop {
        match jobs.recv_timeout(IDLE_CHECKPOINT) {
            Ok(job) => {
                // §3.6: a panic in the writer aborts the process rather than leaving state
                // half-written. The panic hook has already logged it.
                if catch_unwind(AssertUnwindSafe(|| job(&mut conn))).is_err() {
                    tracing::error!("database writer panicked; aborting the engine");
                    std::process::abort();
                }
                dirty = true;
            }
            Err(RecvTimeoutError::Timeout) => {
                if dirty {
                    checkpoint(&conn);
                    dirty = false;
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    checkpoint(&conn);
}

fn checkpoint(conn: &Connection) {
    if let Err(e) = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);") {
        tracing::warn!("WAL checkpoint failed: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn the_embedded_schema_matches_the_engine_constant() {
        assert_eq!(latest_version(), crate::DB_SCHEMA_VERSION);
        for (i, m) in MIGRATIONS.iter().enumerate() {
            assert_eq!(m.version as usize, i + 1, "versions are 1, 2, 3, …");
        }
    }

    #[test]
    fn a_newer_database_is_refused() {
        let t = TempDir::new("db-newer");
        let path = t.path().join(ENGINE_DB);
        let conn = Connection::open(&path).unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
        drop(conn);
        let e = Database::open(t.path()).unwrap_err();
        assert_eq!(e.code(), "DB_SCHEMA_TOO_NEW", "{e}");
    }

    #[test]
    fn a_failing_migration_rolls_back_completely() {
        let mut conn = Connection::open_in_memory().unwrap();
        apply_pragmas(&conn).unwrap();
        migrate_with(&mut conn, &MIGRATIONS[..1]).unwrap();
        let broken = [
            MIGRATIONS[0],
            Migration {
                version: 2,
                name: "broken",
                sql: "CREATE TABLE half_done (x INTEGER) STRICT;
                      INSERT INTO half_done VALUES ('not a number');",
            },
        ];
        let e = migrate_with(&mut conn, &broken).unwrap_err();
        assert_eq!(e.code(), "DB_MIGRATION_FAILED", "{e}");
        let version: u32 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, 1, "still at the last good version");
        let leftovers: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_schema WHERE name = 'half_done'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(leftovers, 0, "nothing of the failed migration remains");
    }

    #[test]
    fn a_migration_that_leaves_dangling_references_is_rejected() {
        let mut conn = Connection::open_in_memory().unwrap();
        apply_pragmas(&conn).unwrap();
        let bad = [Migration {
            version: 1,
            name: "dangling",
            sql: "CREATE TABLE engine_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
                  CREATE TABLE parent (id INTEGER PRIMARY KEY) STRICT;
                  CREATE TABLE child (p INTEGER REFERENCES parent(id)) STRICT;
                  PRAGMA defer_foreign_keys = ON;
                  INSERT INTO child VALUES (7);",
        }];
        let e = migrate_with(&mut conn, &bad).unwrap_err();
        assert_eq!(e.code(), "DB_MIGRATION_FAILED", "{e}");
    }

    fn pragma(conn: &Connection, name: &str) -> String {
        conn.query_row(&format!("PRAGMA {name}"), [], |r| {
            let v: rusqlite::types::Value = r.get(0)?;
            Ok(match v {
                rusqlite::types::Value::Integer(i) => i.to_string(),
                rusqlite::types::Value::Text(t) => t,
                other => format!("{other:?}"),
            })
        })
        .unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn open_creates_a_migrated_database_with_the_pragmas() {
        let t = TempDir::new("db-open");
        let db = Database::open(t.path()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(db.path()).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let (version, meta, auto_vacuum, journal) = db
            .read(|c| {
                Ok((
                    pragma(c, "user_version"),
                    c.query_row(
                        "SELECT value FROM engine_meta WHERE key = 'schema_version'",
                        [],
                        |r| r.get::<_, String>(0),
                    )?,
                    pragma(c, "auto_vacuum"),
                    pragma(c, "journal_mode"),
                ))
            })
            .await
            .unwrap();
        assert_eq!(version, latest_version().to_string());
        assert_eq!(meta, latest_version().to_string());
        assert_eq!(auto_vacuum, "2", "INCREMENTAL");
        assert_eq!(journal, "wal");
        // Every connection: the writer and each reader.
        let writer = db
            .write(|tx| {
                Ok((
                    pragma(tx, "synchronous"),
                    pragma(tx, "foreign_keys"),
                    pragma(tx, "busy_timeout"),
                    pragma(tx, "trusted_schema"),
                    pragma(tx, "cell_size_check"),
                ))
            })
            .await
            .unwrap();
        assert_eq!(
            writer,
            (
                "2".into(),
                "1".into(),
                "5000".into(),
                "0".into(),
                "1".into()
            )
        );
        for _ in 0..READERS {
            let r = db
                .read(|c| Ok((pragma(c, "foreign_keys"), pragma(c, "query_only"))))
                .await
                .unwrap();
            assert_eq!(r, ("1".into(), "1".into()));
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn writes_are_atomic_and_readers_see_commits() {
        let t = TempDir::new("db-write");
        let db = Database::open(t.path()).unwrap();
        db.write(|tx| {
            tx.execute(
                "INSERT INTO settings VALUES ('global', 'theme', '\"dark\"', 't')",
                [],
            )
        })
        .await
        .unwrap();
        // A failing write leaves nothing behind.
        let e = db
            .write(|tx| {
                tx.execute(
                    "INSERT INTO settings VALUES ('global', 'density', '\"compact\"', 't')",
                    [],
                )?;
                tx.execute(
                    "INSERT INTO settings VALUES ('global', 'bad', 'not json', 't')",
                    [],
                )
            })
            .await
            .unwrap_err();
        assert_eq!(e.code(), "DB_ERROR");
        let keys: Vec<String> = db
            .read(|c| {
                let mut s = c.prepare("SELECT key FROM settings ORDER BY key")?;
                s.query_map([], |r| r.get(0))?.collect()
            })
            .await
            .unwrap();
        assert_eq!(keys, ["theme"]);
        // Readers can't write.
        let e = db
            .read(|c| c.execute("DELETE FROM settings", []))
            .await
            .unwrap_err();
        assert!(
            e.to_string().contains("readonly") || e.to_string().contains("read-only"),
            "{e}"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn four_readers_work_at_once() {
        let t = TempDir::new("db-readers");
        let db = std::sync::Arc::new(Database::open(t.path()).unwrap());
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(READERS));
        let mut tasks = Vec::new();
        for _ in 0..READERS {
            let (db, barrier) = (std::sync::Arc::clone(&db), std::sync::Arc::clone(&barrier));
            tasks.push(tokio::spawn(async move {
                db.read(move |c| {
                    // All four hold a connection at the same moment, or this waits forever.
                    barrier.wait();
                    c.query_row("SELECT count(*) FROM engine_flags", [], |r| {
                        r.get::<_, i64>(0)
                    })
                })
                .await
            }));
        }
        for t in tasks {
            // 'retention' and (since migration 5) 'erasure'.
            assert_eq!(t.await.unwrap().unwrap(), 2);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn reopening_keeps_the_data_and_does_not_migrate_again() {
        let t = TempDir::new("db-reopen");
        {
            let db = Database::open(t.path()).unwrap();
            db.write(|tx| tx.execute("INSERT INTO settings VALUES ('global', 'k', '1', 't')", []))
                .await
                .unwrap();
        }
        let db = Database::open(t.path()).unwrap();
        let n: i64 = db
            .read(|c| c.query_row("SELECT count(*) FROM settings", [], |r| r.get(0)))
            .await
            .unwrap();
        assert_eq!(n, 1);
    }
}
