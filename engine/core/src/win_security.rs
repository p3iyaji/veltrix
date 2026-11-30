//! Windows security helpers: the current user's SID and owner-only DACLs (Engine Spec §3.2).
//!
//! The DACL is `D:P(A;OICI;FA;;;<user SID>)(A;OICI;FA;;;SY)`: protected (no inherited entries
//! from parents), full access for the current user and SYSTEM only, inherited by every file and
//! folder created inside.
#![allow(unsafe_code)] // Win32 security APIs; every unsafe block has a SAFETY comment.

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, HLOCAL, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW, SDDL_REVISION_1,
    SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows_sys::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetTokenInformation,
    PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, TOKEN_ELEVATION, TOKEN_QUERY,
    TOKEN_USER, TokenElevation, TokenUser,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

/// Frees memory returned by `LocalAlloc`-style Win32 APIs when dropped.
struct LocalBox(HLOCAL);

impl Drop for LocalBox {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the pointer came from a Win32 API documented to allocate with LocalAlloc,
            // and it is freed exactly once.
            unsafe { LocalFree(self.0) };
        }
    }
}

/// Reads a NUL-terminated UTF-16 string.
///
/// # Safety
/// `p` must point to a valid NUL-terminated UTF-16 string.
unsafe fn from_wide_ptr(p: *const u16) -> String {
    // SAFETY: the caller guarantees a valid NUL-terminated string.
    unsafe {
        let len = (0..).take_while(|&i| *p.add(i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
    }
}

/// Whether the current process runs with an elevated (full Administrator) token (SR-11).
pub fn current_process_is_elevated() -> io::Result<bool> {
    // SAFETY: GetCurrentProcess returns a pseudo-handle; the token handle is closed on every
    // path; TOKEN_ELEVATION is a plain u32 struct sized for the call.
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        );
        let err = io::Error::last_os_error();
        CloseHandle(token);
        if ok == 0 {
            return Err(err);
        }
        Ok(elevation.TokenIsElevated != 0)
    }
}

/// The current process user's SID, as a string (`S-1-5-21-…`).
pub fn current_user_sid() -> io::Result<String> {
    // SAFETY: GetCurrentProcess returns a pseudo-handle that needs no closing.
    unsafe { token_user_sid(GetCurrentProcess()) }
}

/// The user SID of another process, by PID.
pub fn process_user_sid(pid: u32) -> io::Result<String> {
    // SAFETY: the process handle is checked for null and closed after use.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return Err(io::Error::last_os_error());
        }
        let sid = token_user_sid(process);
        CloseHandle(process);
        sid
    }
}

/// Reads the user SID from `process`'s token.
///
/// # Safety
/// `process` must be a valid process handle with `PROCESS_QUERY_LIMITED_INFORMATION` access.
unsafe fn token_user_sid(process: HANDLE) -> io::Result<String> {
    // SAFETY: standard token query. The token handle is closed on every path, the buffer is
    // sized by the first GetTokenInformation call, and the SID string is freed by LocalBox.
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut len = 0u32;
        GetTokenInformation(token, TokenUser, null_mut(), 0, &mut len);
        // u64 elements keep the buffer suitably aligned for TOKEN_USER.
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len);
        let err = io::Error::last_os_error();
        CloseHandle(token);
        if ok == 0 {
            return Err(err);
        }
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut s: *mut u16 = null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut s) == 0 {
            return Err(io::Error::last_os_error());
        }
        let _free = LocalBox(s.cast());
        Ok(from_wide_ptr(s))
    }
}

/// A self-relative security descriptor built from SDDL, freed on drop.
#[derive(Debug)]
pub struct SecurityDescriptor(PSECURITY_DESCRIPTOR);

// SAFETY: the descriptor is immutable heap memory owned by this value; Win32 only reads it.
unsafe impl Send for SecurityDescriptor {}
// SAFETY: as above; shared references only ever pass it to read-only Win32 calls.
unsafe impl Sync for SecurityDescriptor {}

impl SecurityDescriptor {
    /// Parses `sddl`.
    pub fn from_sddl(sddl: &str) -> io::Result<Self> {
        let w = wide(OsStr::new(sddl));
        let mut sd: PSECURITY_DESCRIPTOR = null_mut();
        // SAFETY: the input is NUL-terminated; the output is owned by the returned value.
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                w.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(sd))
    }

    /// The raw pointer, valid while `self` lives.
    pub fn as_ptr(&self) -> PSECURITY_DESCRIPTOR {
        self.0
    }
}

impl Drop for SecurityDescriptor {
    fn drop(&mut self) {
        // SAFETY: allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW; freed once.
        unsafe { LocalFree(self.0) };
    }
}

/// The engine pipe's descriptor (Engine Spec §4.1): full access for the current user and SYSTEM
/// only, protected from inheritance.
pub fn pipe_security_descriptor() -> io::Result<SecurityDescriptor> {
    SecurityDescriptor::from_sddl(&format!("D:P(A;;GA;;;{})(A;;GA;;;SY)", current_user_sid()?))
}

/// Replaces `path`'s DACL with the owner-only one, protected from inheritance.
pub fn set_owner_only_dacl(path: &Path) -> io::Result<()> {
    let sddl = wide(OsStr::new(&owner_only_sddl()?));
    let name = wide(path.as_os_str());
    // SAFETY: the security descriptor is allocated by the conversion call and freed by LocalBox
    // after use; the DACL pointer points into it and isn't used after it is freed. Both strings
    // are NUL-terminated and outlive the calls.
    unsafe {
        let mut sd: PSECURITY_DESCRIPTOR = null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let _free = LocalBox(sd);
        let mut present = 0;
        let mut defaulted = 0;
        let mut dacl: *mut ACL = null_mut();
        if GetSecurityDescriptorDacl(sd, &mut present, &mut dacl, &mut defaulted) == 0 {
            return Err(io::Error::last_os_error());
        }
        let rc = SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            dacl,
            null_mut(),
        );
        if rc != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(rc as i32));
        }
    }
    Ok(())
}

/// The SDDL text of the owner-only DACL for the current user.
pub fn owner_only_sddl() -> io::Result<String> {
    Ok(format!(
        "D:P(A;OICI;FA;;;{})(A;OICI;FA;;;SY)",
        current_user_sid()?
    ))
}

/// Windows' own spelling of `sddl`'s DACL: it round-trips through a security descriptor, so
/// well-known SIDs come back as aliases (for example `LA` for the built-in Administrator).
pub fn canonical_dacl_sddl(sddl: &str) -> io::Result<String> {
    let w = wide(OsStr::new(sddl));
    // SAFETY: the descriptor and the output string are allocated by the calls and freed by
    // LocalBox; the input string is NUL-terminated and outlives the call.
    unsafe {
        let mut sd: PSECURITY_DESCRIPTOR = null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let _free_sd = LocalBox(sd);
        let mut s: *mut u16 = null_mut();
        if ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut s,
            null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let _free_s = LocalBox(s.cast());
        Ok(from_wide_ptr(s))
    }
}

/// `path`'s DACL in SDDL form (used by tests and, later, `doctor`).
pub fn dacl_sddl(path: &Path) -> io::Result<String> {
    let name = wide(path.as_os_str());
    // SAFETY: GetNamedSecurityInfoW allocates the descriptor (freed by LocalBox); the string
    // conversion allocates its output (freed by LocalBox). Pointers aren't used after freeing.
    unsafe {
        let mut sd: PSECURITY_DESCRIPTOR = null_mut();
        let rc = GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            &mut sd,
        );
        if rc != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(rc as i32));
        }
        let _free_sd = LocalBox(sd);
        let mut s: *mut u16 = null_mut();
        if ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut s,
            null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let _free_s = LocalBox(s.cast());
        Ok(from_wide_ptr(s))
    }
}
