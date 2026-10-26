//! Named mutexes: whether one exists, and holding one for as long as this process runs.
//! Holding means the name exists while its handle is open; the mutex is never waited on
//! or owned. Windows closes the handle when the process ends, even in a crash.

use std::ffi::OsStr;
use std::os::windows::io::OwnedHandle;

use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND};
use windows_sys::Win32::System::Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};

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

/// The outcome of trying to create a named mutex.
pub enum Hold {
    /// This process created it, and the name exists until the handle is dropped.
    Held(OwnedHandle),
    /// It already existed, created by someone else.
    Taken,
}

/// Creates the named mutex, unless it already exists. Atomic: of two processes racing for
/// one name, exactly one gets `Held`.
pub fn hold(name: &OsStr) -> Result<Hold> {
    let name_wide = wide(name);
    // SAFETY: a null-terminated name that outlives the call; default security; not owned.
    let raw = unsafe { CreateMutexW(std::ptr::null(), 0, name_wide.as_ptr()) };
    let error = last_error();
    if raw.is_null() {
        // Access denied: it exists, created by a context this user can't open.
        return match error {
            ERROR_ACCESS_DENIED => Ok(Hold::Taken),
            error => Err(Error::os("CreateMutexW", error).with("name", name.display())),
        };
    }
    let handle = owned(raw);
    if error == ERROR_ALREADY_EXISTS {
        drop(handle);
        return Ok(Hold::Taken);
    }
    Ok(Hold::Held(handle))
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn only_the_first_holder_holds() {
        let name = OsStr::new(&format!(r"Local\mosaic-test-hold-{}", std::process::id())).to_owned();
        let Hold::Held(first) = hold(&name).expect("first hold") else {
            panic!("the first hold should succeed");
        };
        assert!(matches!(hold(&name).expect("second hold"), Hold::Taken));
        assert!(exists(&name).expect("still held"));
        drop(first);
        assert!(matches!(hold(&name).expect("hold after release"), Hold::Held(_)));
    }
}
