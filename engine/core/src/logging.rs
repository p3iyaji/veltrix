//! The engine's own log (Engine Spec §15.1; backlog E03-09).
//!
//! - **Format:** one JSON object per line (`tracing` with the JSON formatter): `timestamp`,
//!   `level`, `target`, `fields.message`, and the enclosing spans, which carry the
//!   `connection_id`, `correlation_id` and `operation`.
//! - **Files:** `<logs>/engine-YYYY-MM-DD.log` (UTC date), owner-only. A new file each day; at most
//!   [`KEEP_FILES`] files and [`MAX_TOTAL_BYTES`] in total, oldest deleted first. If today's file
//!   alone reaches the cap, one notice is written and further lines are dropped until the next
//!   day: the log never fills the disk.
//! - **Level:** `info`. `debug` can be switched on (Settings → `engine.debug_logging`) and turns
//!   itself off after [`DEBUG_WINDOW`].
//! - **No secrets:** the session token and secret values are never passed to a log macro; secret
//!   types redact themselves in `Debug` (§10.4).
//!
//! Panics are logged before the default hook prints them to stderr.

use std::fs::{self, File};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tracing::level_filters::LevelFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::{Registry, reload};

use crate::instance::rfc3339_utc;
use crate::secure_fs;

/// Log files kept, today's included (§15.1: 7 days).
pub const KEEP_FILES: usize = 7;
/// Size cap for all log files together (§15.1: 50 MB).
pub const MAX_TOTAL_BYTES: u64 = 50 * 1024 * 1024;
/// How long `debug` stays on (§15.1).
pub const DEBUG_WINDOW: Duration = Duration::from_secs(3600);

const PREFIX: &str = "engine-";
const SUFFIX: &str = ".log";

/// The current log level and when `debug` ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelState {
    /// `"info"` or `"debug"`.
    pub level: &'static str,
    /// When `debug` switches itself off (RFC 3339), if on.
    pub debug_until: Option<String>,
}

/// Run-time control of the engine log.
#[derive(Debug)]
pub struct Logging {
    level: reload::Handle<LevelFilter, Registry>,
    /// Bumped on every change, so an expired timer can't undo a newer choice.
    generation: AtomicU64,
    debug_until: Mutex<Option<u64>>,
    dir: PathBuf,
}

impl Logging {
    /// Builds the subscriber writing to `dir` and its control handle. [`init`] installs it.
    pub fn new(dir: &Path) -> io::Result<(Arc<Self>, impl tracing::Subscriber + Send + Sync)> {
        secure_fs::ensure_private_dir(dir)?;
        let writer = RollingFile::new(dir.to_path_buf(), KEEP_FILES, MAX_TOTAL_BYTES);
        let (filter, level) = reload::Layer::new(LevelFilter::INFO);
        let format = tracing_subscriber::fmt::layer()
            .json()
            .with_current_span(true)
            .with_span_list(true)
            .with_writer(Mutex::new(writer));
        let subscriber = Registry::default().with(filter).with(format);
        let logging = Arc::new(Self {
            level,
            generation: AtomicU64::new(0),
            debug_until: Mutex::new(None),
            dir: dir.to_path_buf(),
        });
        Ok((logging, subscriber))
    }

    /// The log directory.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The current level.
    pub fn state(&self) -> LevelState {
        let until = self.debug_until.lock().ok().and_then(|u| *u);
        LevelState {
            level: if until.is_some() { "debug" } else { "info" },
            debug_until: until.map(rfc3339_utc),
        }
    }

    /// Switches `debug` on for [`DEBUG_WINDOW`] (again from now, if already on), or back off.
    /// Must be called inside a Tokio runtime: the switch-off is a timer task.
    pub fn set_debug(self: &Arc<Self>, on: bool) -> LevelState {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let until = on.then(|| unix_now() + DEBUG_WINDOW.as_secs());
        let _ = self.level.modify(|f| {
            *f = if on {
                LevelFilter::DEBUG
            } else {
                LevelFilter::INFO
            }
        });
        if let Ok(mut u) = self.debug_until.lock() {
            *u = until;
        }
        tracing::info!(
            debug = on,
            "engine log level set to {}",
            if on { "debug for 1 hour" } else { "info" }
        );
        if on {
            let this = Arc::clone(self);
            tokio::spawn(async move {
                tokio::time::sleep(DEBUG_WINDOW).await;
                if this.generation.load(Ordering::SeqCst) == generation {
                    this.set_debug(false);
                }
            });
        }
        self.state()
    }
}

/// Starts logging to `dir` for the whole process and logs panics. Call once, early in `serve`.
pub fn init(dir: &Path) -> io::Result<Arc<Logging>> {
    let (logging, subscriber) = Logging::new(dir)?;
    tracing::subscriber::set_global_default(subscriber)
        .map_err(|e| io::Error::new(io::ErrorKind::AlreadyExists, e.to_string()))?;
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        tracing::error!(%location, "panic: {payload}");
        default_hook(info);
    }));
    Ok(logging)
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The newest engine log file in `dir`, if any (for diagnostics).
pub fn newest_log(dir: &Path) -> Option<PathBuf> {
    let mut files = log_files(dir);
    files.pop().map(|(p, _)| p)
}

/// Engine log files in `dir`, oldest first, with their sizes. The date in the name sorts them.
fn log_files(dir: &Path) -> Vec<(PathBuf, u64)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<(PathBuf, u64)> = entries
        .filter_map(Result::ok)
        .filter(|e| is_log_name(&e.file_name().to_string_lossy()))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| (e.path(), m.len()))
        })
        .collect();
    files.sort();
    files
}

/// `engine-YYYY-MM-DD.log` only: other files in the directory (such as `engine-stderr.log`) are
/// neither counted nor deleted.
fn is_log_name(name: &str) -> bool {
    let Some(date) = name
        .strip_prefix(PREFIX)
        .and_then(|n| n.strip_suffix(SUFFIX))
    else {
        return false;
    };
    let b = date.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            _ => c.is_ascii_digit(),
        })
}

/// Appends to the day's log file; rotates at midnight UTC and enforces the limits.
#[derive(Debug)]
struct RollingFile {
    dir: PathBuf,
    keep: usize,
    max_total: u64,
    /// Open file, its UTC day number and size.
    current: Option<(File, u64, u64)>,
    /// Sizes of the older files kept.
    older: u64,
    /// Today's lines are being dropped because the cap was reached.
    capped: bool,
}

impl RollingFile {
    fn new(dir: PathBuf, keep: usize, max_total: u64) -> Self {
        Self {
            dir,
            keep,
            max_total,
            current: None,
            older: 0,
            capped: false,
        }
    }

    fn file_name(day: u64) -> String {
        // rfc3339_utc gives YYYY-MM-DDT…; the date part names the file.
        let date = rfc3339_utc(day * 86_400);
        format!("{PREFIX}{}{SUFFIX}", &date[..10])
    }

    /// Opens the file for `day`, deleting what the limits no longer allow.
    fn open_day(&mut self, day: u64) -> io::Result<()> {
        self.current = None;
        self.capped = false;
        let path = self.dir.join(Self::file_name(day));
        let mut file = secure_fs::open_private_file(&path)?;
        let size = file.seek(SeekFrom::End(0))?;
        let mut older: Vec<(PathBuf, u64)> = log_files(&self.dir)
            .into_iter()
            .filter(|(p, _)| *p != path)
            .collect();
        // Count: today's plus at most keep - 1 older ones. Size: drop the oldest first.
        while older.len() >= self.keep
            || (!older.is_empty()
                && older.iter().map(|(_, s)| s).sum::<u64>() + size > self.max_total)
        {
            let (old, _) = older.remove(0);
            let _ = fs::remove_file(old);
        }
        self.older = older.iter().map(|(_, s)| s).sum();
        self.current = Some((file, day, size));
        Ok(())
    }

    fn write_on(&mut self, day: u64, buf: &[u8]) -> io::Result<usize> {
        if self.current.as_ref().map(|(_, d, _)| *d) != Some(day) {
            self.open_day(day)?;
        }
        if self.capped {
            return Ok(buf.len());
        }
        let len = buf.len() as u64;
        let over = |older: u64, size: u64| older + size + len > self.max_total;
        if let Some((_, _, size)) = &self.current
            && over(self.older, *size)
            && self.older > 0
        {
            // Make room by deleting older days first.
            let size = *size;
            let mut older: Vec<(PathBuf, u64)> = log_files(&self.dir);
            older.retain(|(p, _)| {
                p.file_name().map(|n| n.to_string_lossy().into_owned())
                    != Some(Self::file_name(day))
            });
            while !older.is_empty()
                && older.iter().map(|(_, s)| s).sum::<u64>() + size + len > self.max_total
            {
                let (old, _) = older.remove(0);
                let _ = fs::remove_file(old);
            }
            self.older = older.iter().map(|(_, s)| s).sum();
        }
        let Some((file, _, size)) = self.current.as_mut() else {
            return Ok(buf.len());
        };
        if self.older + *size + len > self.max_total {
            let notice = b"{\"level\":\"WARN\",\"fields\":{\"message\":\"engine log size cap reached; further lines are dropped until tomorrow\"}}\n";
            file.write_all(notice)?;
            *size += notice.len() as u64;
            self.capped = true;
            return Ok(buf.len());
        }
        file.write_all(buf)?;
        *size += len;
        Ok(buf.len())
    }
}

impl Write for RollingFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.write_on(unix_now() / 86_400, buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        match self.current.as_mut() {
            Some((f, _, _)) => f.flush(),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    fn names(dir: &Path) -> Vec<String> {
        log_files(dir)
            .into_iter()
            .map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    const DAY: u64 = 20_422; // 2025-11-30

    #[test]
    fn a_new_file_each_day_and_only_the_last_seven_kept() {
        let t = TempDir::new("logs-days");
        let mut w = RollingFile::new(t.path().to_path_buf(), KEEP_FILES, MAX_TOTAL_BYTES);
        for d in 0..10 {
            w.write_on(DAY + d, b"{}\n").unwrap();
        }
        let n = names(t.path());
        assert_eq!(n.len(), KEEP_FILES);
        assert_eq!(n.first().unwrap(), "engine-2025-12-03.log");
        assert_eq!(n.last().unwrap(), "engine-2025-12-09.log");
    }

    #[test]
    fn the_size_cap_deletes_old_days_then_stops_writing() {
        let t = TempDir::new("logs-cap");
        let mut w = RollingFile::new(t.path().to_path_buf(), KEEP_FILES, 100);
        w.write_on(DAY, &[b'a'; 60]).unwrap();
        w.write_on(DAY + 1, &[b'b'; 30]).unwrap();
        // 60 + 30 + 30 > 100: yesterday's file goes.
        w.write_on(DAY + 1, &[b'c'; 30]).unwrap();
        assert_eq!(names(t.path()), ["engine-2025-12-01.log"]);
        // Today alone reaches the cap: a notice, then nothing more.
        w.write_on(DAY + 1, &[b'd'; 50]).unwrap();
        w.write_on(DAY + 1, &[b'e'; 5]).unwrap();
        let text = fs::read_to_string(t.path().join("engine-2025-12-01.log")).unwrap();
        assert!(text.contains("size cap reached"));
        assert!(
            !text.contains("ddddd"),
            "the line over the cap isn't written"
        );
        assert!(!text.contains("eeeee"), "nor anything after it");
        // The next day starts fresh.
        w.write_on(DAY + 2, b"next\n").unwrap();
        let text = fs::read_to_string(t.path().join("engine-2025-12-02.log")).unwrap();
        assert_eq!(text, "next\n");
    }

    #[test]
    fn other_files_in_the_directory_are_left_alone() {
        assert!(is_log_name("engine-2026-11-30.log"));
        assert!(!is_log_name("engine-stderr.log"));
        assert!(!is_log_name("engine-2026-11-30.log.bak"));
        let t = TempDir::new("logs-other");
        fs::write(t.path().join("engine-stderr.log"), b"panic\n").unwrap();
        let mut w = RollingFile::new(t.path().to_path_buf(), 1, 10);
        w.write_on(DAY, b"0123456789").unwrap();
        w.write_on(DAY + 1, b"x").unwrap();
        assert!(t.path().join("engine-stderr.log").exists());
        assert_eq!(names(t.path()), ["engine-2025-12-01.log"]);
        assert_eq!(
            newest_log(t.path()).unwrap().file_name().unwrap(),
            "engine-2025-12-01.log"
        );
    }

    #[cfg(unix)]
    #[test]
    fn log_files_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let t = TempDir::new("logs-mode");
        let dir = t.path().join("logs");
        secure_fs::ensure_private_dir(&dir).unwrap();
        let mut w = RollingFile::new(dir.clone(), KEEP_FILES, MAX_TOTAL_BYTES);
        w.write_on(DAY, b"{}\n").unwrap();
        let p = newest_log(&dir).unwrap();
        assert_eq!(fs::metadata(p).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[tokio::test(start_paused = true)]
    async fn debug_turns_itself_off_after_an_hour() {
        let t = TempDir::new("logs-level");
        let (logging, _subscriber) = Logging::new(t.path()).unwrap();
        assert_eq!(logging.state().level, "info");
        let s = logging.set_debug(true);
        assert_eq!(s.level, "debug");
        assert!(s.debug_until.is_some());
        tokio::time::sleep(DEBUG_WINDOW - Duration::from_secs(1)).await;
        assert_eq!(logging.state().level, "debug");
        tokio::time::sleep(Duration::from_secs(2)).await;
        tokio::task::yield_now().await;
        assert_eq!(logging.state().level, "info");
    }

    #[tokio::test(start_paused = true)]
    async fn switching_again_restarts_the_hour() {
        let t = TempDir::new("logs-again");
        let (logging, _subscriber) = Logging::new(t.path()).unwrap();
        logging.set_debug(true);
        tokio::time::sleep(Duration::from_secs(1800)).await;
        logging.set_debug(true); // another hour from now
        tokio::time::sleep(Duration::from_secs(1900)).await;
        tokio::task::yield_now().await;
        assert_eq!(
            logging.state().level,
            "debug",
            "the first timer didn't end it"
        );
        logging.set_debug(false);
        assert_eq!(logging.state().level, "info");
    }
}
