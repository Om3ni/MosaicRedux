//! Windows mechanisms with no Conan knowledge. Each file wraps one family of calls. All of
//! them read, except two the Overwatch needs in order to exist (holding its mutex,
//! `mutex::hold`, and securing its pipe, `security`), the start's spawn (`spawn`, which
//! creates a program suspended and resumes it, or ends it before it has ever run), the
//! stop's one message (`window::close`, which posts `WM_CLOSE`), the force (`terminate`), and
//! a GUI shell's start of an Overwatch unelevated (`unelevated`), and its hand-over of a web address
//! or a folder to Windows' shell to open (`shell`). Only this game uses them today,
//! so they live here, written to move to `core/` as a file move when a second game needs them
//! (`CLAUDE.md` §5).

pub mod adapters;
pub mod clock;
pub mod endpoint;
pub mod file;
pub mod job;
pub mod load;
pub mod memory;
pub mod mutex;
pub mod path;
pub mod process;
pub mod security;
pub mod shell;
pub mod signature;
pub mod spawn;
pub mod terminate;
pub mod unelevated;
pub mod web;
pub mod window;

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{FromRawHandle, OwnedHandle};

use windows_sys::Win32::Foundation::{GetLastError, HANDLE};

/// A null-terminated UTF-16 copy of `text`, for a `PCWSTR` argument.
fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(Some(0)).collect()
}

fn last_error() -> u32 {
    // SAFETY: reads the calling thread's last-error value; no preconditions.
    unsafe { GetLastError() }
}

/// Takes ownership of a handle a Windows call just returned, so it's closed exactly once.
/// The caller has already checked that the call succeeded.
fn owned(handle: HANDLE) -> OwnedHandle {
    // SAFETY: `handle` is a valid, open handle that nothing else owns.
    unsafe { OwnedHandle::from_raw_handle(handle) }
}
