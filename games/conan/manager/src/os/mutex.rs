//! Named mutexes, observed only: whether one exists. Never creates or takes one.

use std::ffi::OsStr;

use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND};
use windows_sys::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};

use super::{last_error, owned, wide};
use crate::error::{Error, Result};

/// Whether a mutex with this name exists. One that exists but refuses this user still exists.
pub fn exists(name: &OsStr) -> Result<bool> {
    let name_wide = wide(name);
    // SAFETY: `name_wide` is a null-terminated wide string that outlives the call.
    let raw = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name_wide.as_ptr()) };
    if !raw.is_null() {
        drop(owned(raw));
        return Ok(true);
    }
    match last_error() {
        ERROR_FILE_NOT_FOUND => Ok(false),
        ERROR_ACCESS_DENIED => Ok(true),
        error => Err(Error::os("OpenMutexW", error).with("name", name.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Threading::CreateMutexW;

    #[test]
    fn sees_a_mutex_only_while_it_exists() {
        let name = OsStr::new(&format!(r"Local\mosaic-test-mutex-{}", std::process::id())).to_owned();
        assert!(!exists(&name).expect("probe before"));
        let name_wide = wide(&name);
        // SAFETY: a null-terminated name; default security; not taken.
        let raw = unsafe { CreateMutexW(std::ptr::null(), 0, name_wide.as_ptr()) };
        assert!(!raw.is_null());
        let held = owned(raw);
        assert!(exists(&name).expect("probe while held"));
        drop(held);
        assert!(!exists(&name).expect("probe after"));
    }
}
