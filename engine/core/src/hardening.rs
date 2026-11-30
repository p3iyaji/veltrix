//! Process hardening at start-up (Engine Spec §3.3 step 0; SR-11, SR-12; backlog E03-06).
//!
//! - **No elevated runs.** The engine refuses to start as root (Unix) or with an elevated
//!   Administrator token (Windows), exit code 4. A compromised job or plug-in must never inherit
//!   full control of the machine.
//! - **No core dumps.** Secrets are decrypted in the engine's memory, so a crash must not write
//!   that memory to disk: `RLIMIT_CORE` is set to 0 (Unix) and, on Linux, the process is marked
//!   non-dumpable, which also stops other processes of the same user from attaching a debugger.
//!
//! **Test override.** GitHub's Windows runners run everything elevated. *Debug* builds accept
//! `VELTRIX_ALLOW_ELEVATED=1` so the test suite can run there; release builds ignore it (the
//! check below compiles to `false`), so a shipped engine always refuses.

use std::fmt;
use std::io;

/// The environment variable that lets a debug build run elevated (tests only).
pub const ALLOW_ELEVATED_ENV: &str = "VELTRIX_ALLOW_ELEVATED";

/// How the engine is running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Privilege {
    /// An ordinary user.
    Normal,
    /// Root or an elevated Administrator token.
    Elevated,
}

/// Why the engine refused to start.
#[derive(Debug)]
pub enum Refusal {
    /// Running as root or elevated.
    Elevated,
    /// The privilege level couldn't be determined; the engine doesn't guess.
    Unknown(io::Error),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Elevated if cfg!(windows) => f.write_str(
                "refusing to run as Administrator (elevated). Start VELTRIX normally, without \"Run as administrator\"",
            ),
            Self::Elevated => f.write_str(
                "refusing to run as root. Start VELTRIX as your own user, without sudo",
            ),
            Self::Unknown(e) => write!(f, "can't tell whether the engine is elevated: {e}"),
        }
    }
}

impl std::error::Error for Refusal {}

/// The current process's privilege.
pub fn current_privilege() -> io::Result<Privilege> {
    imp::current_privilege()
}

/// Refuses elevated runs unless a debug build was told to allow them (tests).
pub fn refuse_elevated() -> Result<(), Refusal> {
    let allowed = override_allowed(
        std::env::var(ALLOW_ELEVATED_ENV).ok().as_deref(),
        cfg!(debug_assertions),
    );
    match current_privilege() {
        Ok(Privilege::Normal) => Ok(()),
        Ok(Privilege::Elevated) if allowed => Ok(()),
        Ok(Privilege::Elevated) => Err(Refusal::Elevated),
        Err(e) => Err(Refusal::Unknown(e)),
    }
}

/// The override applies only to debug builds and only to the exact value `1`.
fn override_allowed(value: Option<&str>, debug_build: bool) -> bool {
    debug_build && value == Some("1")
}

/// Disables core dumps (SR-12). Best effort per OS: Windows has no per-process switch here
/// (Windows Error Reporting keeps crash dumps local and off unless configured).
pub fn disable_core_dumps() -> io::Result<()> {
    imp::disable_core_dumps()
}

#[cfg(unix)]
#[allow(unsafe_code)] // libc calls; each block has a SAFETY comment.
mod imp {
    use std::io;

    use super::Privilege;

    pub fn current_privilege() -> io::Result<Privilege> {
        // Both IDs: a set-user-ID root binary has euid 0, and `sudo -E` keeps uid 0.
        // SAFETY: getuid and geteuid can't fail and touch no memory.
        let (uid, euid) = unsafe { (libc::getuid(), libc::geteuid()) };
        Ok(if uid == 0 || euid == 0 {
            Privilege::Elevated
        } else {
            Privilege::Normal
        })
    }

    pub fn disable_core_dumps() -> io::Result<()> {
        let zero = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: `zero` is a valid rlimit that outlives the call.
        if unsafe { libc::setrlimit(libc::RLIMIT_CORE, &zero) } != 0 {
            return Err(io::Error::last_os_error());
        }
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            // SAFETY: PR_SET_DUMPABLE takes an integer argument and touches no memory.
            if unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) } != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
mod imp {
    use std::io;

    use super::Privilege;

    pub fn current_privilege() -> io::Result<Privilege> {
        Ok(if crate::win_security::current_process_is_elevated()? {
            Privilege::Elevated
        } else {
            Privilege::Normal
        })
    }

    pub fn disable_core_dumps() -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_override_needs_a_debug_build_and_exactly_1() {
        assert!(override_allowed(Some("1"), true));
        assert!(
            !override_allowed(Some("1"), false),
            "release builds ignore it"
        );
        assert!(!override_allowed(Some("true"), true));
        assert!(!override_allowed(Some(""), true));
        assert!(!override_allowed(None, true));
    }

    #[test]
    fn privilege_can_be_read() {
        assert!(current_privilege().is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn core_dumps_are_off_afterwards() {
        disable_core_dumps().unwrap();
        let mut lim = libc::rlimit {
            rlim_cur: 1,
            rlim_max: 1,
        };
        #[allow(unsafe_code)]
        // SAFETY: `lim` is a valid out-pointer for the call.
        let rc = unsafe { libc::getrlimit(libc::RLIMIT_CORE, &mut lim) };
        assert_eq!(rc, 0);
        assert_eq!((lim.rlim_cur, lim.rlim_max), (0, 0));
        #[cfg(target_os = "linux")]
        {
            // SAFETY: PR_GET_DUMPABLE takes no pointer arguments.
            #[allow(unsafe_code)]
            let dumpable = unsafe { libc::prctl(libc::PR_GET_DUMPABLE, 0, 0, 0, 0) };
            assert_eq!(dumpable, 0);
        }
    }
}
