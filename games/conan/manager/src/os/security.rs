//! Security descriptors: one that grants only the current user, for the Overwatch's pipe, and
//! an object's access list read back as SDDL, so what Windows enforces can be checked. Also
//! this process's own token: its user and whether it's elevated.

use std::ffi::c_void;
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::ptr;

use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, HANDLE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1, SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{
    DACL_SECURITY_INFORMATION, GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_ELEVATION,
    TOKEN_QUERY, TOKEN_USER, TokenElevation, TokenUser,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::core::PWSTR;

use super::{last_error, owned, wide};
use crate::error::{Error, Result};

/// This process's access token, opened to query.
fn own_token() -> Result<OwnedHandle> {
    let mut raw = ptr::null_mut();
    // SAFETY: a valid out-pointer for the token handle.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) } == 0 {
        return Err(Error::os("OpenProcessToken", last_error()));
    }
    Ok(owned(raw))
}

/// Whether this process runs with administrator rights (UAC elevation).
pub fn is_elevated() -> Result<bool> {
    let token = own_token()?;
    let mut elevation = TOKEN_ELEVATION::default();
    let mut written = 0u32;
    // SAFETY: the buffer is a TOKEN_ELEVATION and its exact size is passed.
    let ok = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut written,
        )
    };
    if ok == 0 {
        return Err(Error::os("GetTokenInformation", last_error()));
    }
    Ok(elevation.TokenIsElevated != 0)
}

/// The SID of the account this process runs as, e.g. `S-1-5-21-…-1001`.
pub fn current_user_sid() -> Result<String> {
    let token = own_token()?;
    let mut needed = 0u32;
    // SAFETY: a null buffer of length 0 asks for the size needed.
    unsafe { GetTokenInformation(token.as_raw_handle(), TokenUser, ptr::null_mut(), 0, &mut needed) };
    if last_error() != ERROR_INSUFFICIENT_BUFFER {
        return Err(Error::os("GetTokenInformation", last_error()));
    }
    // u64 cells keep the TOKEN_USER (and the SID after it) aligned.
    let mut buffer = vec![0u64; (needed as usize).div_ceil(size_of::<u64>())];
    // SAFETY: the buffer holds at least `needed` bytes.
    let ok = unsafe {
        GetTokenInformation(token.as_raw_handle(), TokenUser, buffer.as_mut_ptr().cast(), needed, &mut needed)
    };
    if ok == 0 {
        return Err(Error::os("GetTokenInformation", last_error()));
    }
    // SAFETY: GetTokenInformation(TokenUser) filled the buffer with a TOKEN_USER.
    let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
    let mut text: PWSTR = ptr::null_mut();
    // SAFETY: the SID points into `buffer`, alive for the call.
    if unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) } == 0 {
        return Err(Error::os("ConvertSidToStringSidW", last_error()));
    }
    Ok(take_local_string(text))
}

/// Security attributes whose access list grants full access to the current user and to no
/// one else, and which inherit nothing (`docs/design/gui-plumbing.md` §1).
pub struct OnlyCurrentUser {
    descriptor: PSECURITY_DESCRIPTOR,
    attributes: SECURITY_ATTRIBUTES,
}

impl OnlyCurrentUser {
    pub fn new() -> Result<OnlyCurrentUser> {
        let sddl = format!("D:P(A;;GA;;;{})", current_user_sid()?);
        let sddl_wide = wide(sddl.as_ref());
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: a null-terminated SDDL string and a valid out-pointer.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl_wide.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(Error::os("ConvertStringSecurityDescriptorToSecurityDescriptorW", last_error()));
        }
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        Ok(OnlyCurrentUser { descriptor, attributes })
    }

    /// A pointer to the SECURITY_ATTRIBUTES, valid while `self` is.
    pub fn as_attributes(&mut self) -> *mut c_void {
        (&mut self.attributes as *mut SECURITY_ATTRIBUTES).cast()
    }
}

// SAFETY: the descriptor is heap memory this value alone owns and frees; nothing about it
// is tied to the thread that created it.
unsafe impl Send for OnlyCurrentUser {}

impl Drop for OnlyCurrentUser {
    fn drop(&mut self) {
        // SAFETY: the descriptor was allocated by ConvertStringSecurityDescriptor… with
        // LocalAlloc, and nothing else frees it.
        unsafe { LocalFree(self.descriptor) };
    }
}

/// The access list of a kernel object (a pipe, a mutex …) as SDDL, e.g. `D:P(A;;FA;;;S-…)`.
/// Its handle needs READ_CONTROL.
pub fn dacl_sddl(object: &impl AsRawHandle) -> Result<String> {
    let handle: HANDLE = object.as_raw_handle();
    let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
    // SAFETY: valid out-pointers; the others are null because they aren't requested.
    let status = unsafe {
        GetSecurityInfo(
            handle,
            SE_KERNEL_OBJECT,
            DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut descriptor,
        )
    };
    if status != 0 {
        return Err(Error::os("GetSecurityInfo", status));
    }
    let mut text: PWSTR = ptr::null_mut();
    // SAFETY: the descriptor came from GetSecurityInfo just above.
    let ok = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut text,
            ptr::null_mut(),
        )
    };
    let error = last_error();
    // SAFETY: GetSecurityInfo allocated the descriptor with LocalAlloc.
    unsafe { LocalFree(descriptor) };
    if ok == 0 {
        return Err(Error::os("ConvertSecurityDescriptorToStringSecurityDescriptorW", error));
    }
    Ok(take_local_string(text))
}

/// Copies a LocalAlloc'd, null-terminated wide string, then frees it.
fn take_local_string(text: PWSTR) -> String {
    // SAFETY: `text` is a null-terminated string the caller got from Windows.
    let len = (0..).take_while(|&i| unsafe { *text.add(i) } != 0).count();
    // SAFETY: `len` characters precede the terminator.
    let copied = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, len) });
    // SAFETY: allocated by Windows with LocalAlloc, and freed only here.
    unsafe { LocalFree(text.cast()) };
    copied
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_current_user_has_a_user_sid() {
        let sid = current_user_sid().expect("sid");
        assert!(sid.starts_with("S-1-5-"), "{sid}");
    }

    #[test]
    fn elevation_agrees_with_windows_own_report() {
        // A child inherits this process's token, so whoami reports the same elevation.
        // Elevated tokens carry the High mandatory label, S-1-16-12288; unelevated ones Medium.
        // By absolute path: another `whoami` (Git's, say) can come first on the PATH.
        let windows = std::env::var_os("SystemRoot").expect("SystemRoot is set");
        let whoami = std::path::Path::new(&windows).join(r"System32\whoami.exe");
        let groups = std::process::Command::new(whoami).args(["/groups", "/fo", "csv"]).output().expect("run whoami");
        let report = String::from_utf8_lossy(&groups.stdout);
        assert!(report.contains("S-1-16-"), "whoami listed no mandatory label:\n{report}");
        assert_eq!(is_elevated().expect("elevation"), report.contains("S-1-16-12288"));
    }

    #[test]
    fn the_descriptor_parses() {
        let mut only_me = OnlyCurrentUser::new().expect("descriptor");
        assert!(!only_me.as_attributes().is_null());
    }
}
