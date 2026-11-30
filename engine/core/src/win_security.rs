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
    PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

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

/// The current process user's SID, as a string (`S-1-5-21-…`).
pub fn current_user_sid() -> io::Result<String> {
    // SAFETY: standard token query. The token handle is closed on every path, the buffer is
    // sized by the first GetTokenInformation call, and the SID string is freed by LocalBox.
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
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
