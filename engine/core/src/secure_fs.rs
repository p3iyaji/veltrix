//! Owner-only directories and atomic private files (Engine Spec §3.2, §3.3).
//!
//! - **Unix:** directories are `0700` and must be owned by the engine's effective UID; files are
//!   created `0600`. An existing directory that we own but that is more open is tightened. One
//!   owned by someone else, or a symlink, is refused: the engine never trusts a location another
//!   user controls.
//! - **Windows:** directories get a protected DACL granting full access only to the current user
//!   SID and SYSTEM, inherited by everything created inside. Files therefore inherit owner-only
//!   access.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

/// Creates `dir` (and missing parents) and makes it owner-only.
pub fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    imp::ensure_private_dir(dir)
}

/// The engine's effective UID.
#[cfg(unix)]
pub fn euid() -> u32 {
    imp::euid()
}

/// Checks that an existing directory is private to the current user without changing it.
/// Used for `$XDG_RUNTIME_DIR`, which the system creates (Unix only).
#[cfg(unix)]
pub fn is_private_user_dir(dir: &Path) -> bool {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    match fs::symlink_metadata(dir) {
        Ok(m) => m.is_dir() && m.uid() == imp::euid() && m.permissions().mode() & 0o077 == 0,
        Err(_) => false,
    }
}

/// Opens (creating if needed) a file readable and writable only by the owner, without truncating.
pub fn open_private_file(path: &Path) -> io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    opts.open(path)
}

/// Writes `contents` to `path` atomically: a temporary file in the same directory is written,
/// flushed to disk and renamed over `path`. Readers see the old file or the new one, never a
/// partial one. The file is `0600` on Unix and inherits the owner-only ACL on Windows.
pub fn write_private_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no parent"))?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let mut tmp_name = name.to_os_string();
    tmp_name.push(format!(".{}.tmp", std::process::id()));
    let tmp = dir.join(tmp_name);

    // A leftover from a crashed engine with the same PID is ours to replace.
    match fs::remove_file(&tmp) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let result = (|| {
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        f.write_all(contents)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)?;
        #[cfg(unix)]
        File::open(dir)?.sync_all()?; // make the rename itself durable
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

#[cfg(unix)]
mod imp {
    use std::fs::{self, DirBuilder};
    use std::io;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    use std::path::Path;

    #[allow(unsafe_code)]
    pub(super) fn euid() -> u32 {
        // SAFETY: geteuid has no preconditions, can't fail and touches no memory we own.
        unsafe { libc::geteuid() }
    }

    pub(super) fn ensure_private_dir(dir: &Path) -> io::Result<()> {
        // Missing parents are created 0700 too, as the XDG specification asks.
        DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        let m = fs::symlink_metadata(dir)?;
        if !m.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "{} is not a directory (a symlink is not accepted)",
                    dir.display()
                ),
            ));
        }
        if m.uid() != euid() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!(
                    "{} is owned by another user (UID {}), so the engine won't use it",
                    dir.display(),
                    m.uid()
                ),
            ));
        }
        if m.permissions().mode() & 0o777 != 0o700 {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    }
}

#[cfg(windows)]
mod imp {
    use std::io;
    use std::path::Path;

    pub(super) fn ensure_private_dir(dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let m = std::fs::symlink_metadata(dir)?;
        if !m.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "{} is not a directory (a link is not accepted)",
                    dir.display()
                ),
            ));
        }
        crate::win_security::set_owner_only_dacl(dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn atomic_write_replaces_and_leaves_no_temp_file() {
        let t = TempDir::new("atomic");
        let dir = t.path().join("run");
        ensure_private_dir(&dir).unwrap();
        let f = dir.join("engine.json");
        write_private_atomic(&f, b"one").unwrap();
        write_private_atomic(&f, b"two").unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"two");
        let names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("engine.json")]);
    }

    #[cfg(unix)]
    #[test]
    fn unix_modes_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let t = TempDir::new("modes");
        let dir = t.path().join("a/b");
        ensure_private_dir(&dir).unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&t.path().join("a")), 0o700);

        // An existing, too-open directory that we own is tightened.
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        ensure_private_dir(&dir).unwrap();
        assert_eq!(mode(&dir), 0o700);

        let f = dir.join("engine.json");
        write_private_atomic(&f, b"{}").unwrap();
        assert_eq!(mode(&f), 0o600);
        let l = open_private_file(&dir.join("engine.lock")).unwrap();
        drop(l);
        assert_eq!(mode(&dir.join("engine.lock")), 0o600);
        assert!(is_private_user_dir(&dir));
    }

    #[cfg(unix)]
    #[test]
    fn unix_symlinked_dir_is_refused() {
        let t = TempDir::new("symlink");
        let real = t.path().join("real");
        fs::create_dir(&real).unwrap();
        let link = t.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(ensure_private_dir(&link).is_err());
        assert!(!is_private_user_dir(&link));
        // A symlinked lock file is refused too (O_NOFOLLOW).
        let target = real.join("target");
        fs::write(&target, b"").unwrap();
        std::os::unix::fs::symlink(&target, real.join("engine.lock")).unwrap();
        assert!(open_private_file(&real.join("engine.lock")).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn windows_dacl_is_owner_and_system_only() {
        use crate::win_security::{canonical_dacl_sddl, dacl_sddl, owner_only_sddl};
        // "D:P(A;OICI;FA;;;<user>)(A;OICI;FA;;;SY)" in Windows' spelling of the user.
        let expected = canonical_dacl_sddl(&owner_only_sddl().unwrap()).unwrap();
        let aces = |sddl: &str| sddl[sddl.find('(').unwrap()..].to_owned();
        let user = expected
            .split(")(")
            .next()
            .unwrap()
            .rsplit(';')
            .next()
            .unwrap()
            .to_owned();

        let t = TempDir::new("dacl");
        let dir = t.path().join("run");
        ensure_private_dir(&dir).unwrap();
        let dacl = dacl_sddl(&dir).unwrap();
        // Protected ("P"; Windows may add "AI", auto-inherited), and exactly our two entries.
        assert!(dacl.starts_with("D:P"), "{dacl}");
        assert_eq!(aces(&dacl), aces(&expected), "{dacl}");

        // Files created inside inherit exactly those two entries.
        let f = dir.join("engine.json");
        write_private_atomic(&f, b"{}").unwrap();
        let file_dacl = dacl_sddl(&f).unwrap();
        assert!(
            file_dacl.contains(&format!("(A;ID;FA;;;{user})")),
            "{file_dacl}"
        );
        assert!(file_dacl.contains("(A;ID;FA;;;SY)"), "{file_dacl}");
        assert_eq!(file_dacl.matches("(A;").count(), 2, "{file_dacl}");
    }
}
