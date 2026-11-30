//! Single instance per OS user (Engine Spec §3.3 step 1) and `engine.json` (step 4).

use std::fs::{File, TryLockError};
use std::io;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::paths::EnginePaths;
use crate::secure_fs;
use crate::{ENGINE_VERSION, IPC_PROTOCOL_MAX, IPC_PROTOCOL_MIN};

/// Holds `<run>/engine.lock` for the life of the process.
///
/// The OS releases the lock when the process exits for any reason, including a crash or
/// `SIGKILL`, so a stale lock can't block the next start. The lock file itself is left in place.
#[derive(Debug)]
pub struct InstanceLock {
    _file: File,
}

/// Why the engine couldn't become the single instance.
#[derive(Debug)]
pub enum LockError {
    /// Another engine of this OS user holds the lock (exit code 3).
    AlreadyRunning,
    /// The lock file couldn't be opened or locked.
    Io(io::Error),
}

impl InstanceLock {
    /// Takes the exclusive lock without waiting.
    pub fn acquire(paths: &EnginePaths) -> Result<Self, LockError> {
        let file = secure_fs::open_private_file(&paths.lock_file()).map_err(LockError::Io)?;
        match file.try_lock() {
            Ok(()) => Ok(Self { _file: file }),
            Err(TryLockError::WouldBlock) => Err(LockError::AlreadyRunning),
            Err(TryLockError::Error(e)) => Err(LockError::Io(e)),
        }
    }
}

/// Contents of `engine.json` (Engine Spec §3.3).
///
/// `endpoint` and `token` are added by E04-01 and E04-03, when the IPC endpoint exists. Until a
/// client finds both, it treats the engine as not ready.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineInfo {
    /// Engine process ID.
    pub pid: u32,
    /// Start time, RFC 3339 UTC with second precision.
    pub started_at: String,
}

impl EngineInfo {
    /// Info for the current process, started now.
    pub fn current() -> Self {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self {
            pid: std::process::id(),
            started_at: rfc3339_utc(secs),
        }
    }

    /// JSON text. Every value is a number or a string built from digits, dots, dashes and
    /// colons, so no escaping is needed. When E04 adds the endpoint path, this moves to serde.
    pub fn to_json(&self) -> String {
        format!(
            "{{\n  \"pid\": {},\n  \"engine_version\": \"{}\",\n  \"protocol\": {{ \"min\": \"{}\", \"max\": \"{}\" }},\n  \"started_at\": \"{}\"\n}}\n",
            self.pid, ENGINE_VERSION, IPC_PROTOCOL_MIN, IPC_PROTOCOL_MAX, self.started_at
        )
    }

    /// Writes `<run>/engine.json` atomically, owner-only.
    pub fn write(&self, paths: &EnginePaths) -> io::Result<()> {
        secure_fs::write_private_atomic(&paths.info_file(), self.to_json().as_bytes())
    }
}

/// Formats seconds since the Unix epoch as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn rfc3339_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Days since 1970-01-01 to a proleptic Gregorian date (Howard Hinnant's algorithm).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn timestamps() {
        assert_eq!(rfc3339_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339_utc(1_709_164_799), "2024-02-28T23:59:59Z");
        assert_eq!(rfc3339_utc(1_795_597_923), "2026-11-25T09:12:03Z");
        assert_eq!(rfc3339_utc(4_102_444_800), "2100-01-01T00:00:00Z");
    }

    #[test]
    fn json_shape() {
        let info = EngineInfo {
            pid: 41233,
            started_at: "2026-11-25T09:12:03Z".into(),
        };
        let json = info.to_json();
        assert!(json.contains("\"pid\": 41233,"));
        assert!(json.contains(&format!("\"engine_version\": \"{ENGINE_VERSION}\"")));
        assert!(json.contains("\"protocol\": { \"min\": \"1.0\", \"max\": \"1.0\" }"));
        assert!(json.contains("\"started_at\": \"2026-11-25T09:12:03Z\""));
    }

    #[test]
    fn second_lock_in_the_same_process_is_refused_until_released() {
        let t = TempDir::new("lock");
        let run = t.path().join("run");
        secure_fs::ensure_private_dir(&run).unwrap();
        let paths = EnginePaths {
            data: t.path().to_path_buf(),
            run: run.clone(),
            logs: t.path().join("logs"),
            run_in_xdg_runtime_dir: false,
        };
        let first = InstanceLock::acquire(&paths).unwrap();
        assert!(matches!(
            InstanceLock::acquire(&paths),
            Err(LockError::AlreadyRunning)
        ));
        drop(first);
        assert!(InstanceLock::acquire(&paths).is_ok());
    }
}
