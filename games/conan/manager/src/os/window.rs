//! Top-level windows and the process that owns each. Reads class, title, visibility and
//! owner. One call sends a message: `close` posts `WM_CLOSE`, the vendor's stop
//! (`docs/evidence/conan-official-launcher-shutdown.md` finding 1).

use windows_sys::Win32::Foundation::{ERROR_INVALID_WINDOW_HANDLE, HWND, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetClassNameW, GetWindow, GetWindowTextW, GetWindowThreadProcessId,
    IsWindowVisible, PostMessageW, WM_CLOSE,
};
use windows_sys::core::BOOL;

use super::last_error;
use crate::error::{Code, Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopWindow {
    pub class: String,
    pub title: String,
    pub visible: bool,
    /// Owned by another window (a dialog or tool window), rather than standing alone.
    pub owned: bool,
}

/// Every top-level window the process owns. A window that closes while it's being read is
/// left out: it no longer exists.
pub fn top_level_of(pid: u32) -> Result<Vec<TopWindow>> {
    let mut windows = Vec::new();
    for hwnd in handles_of(pid)? {
        if let Some(window) = describe(hwnd)? {
            windows.push(window);
        }
    }
    Ok(windows)
}

/// What `close` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    /// `WM_CLOSE` was posted to the process's one window of the class.
    Posted,
    /// The process owns no window of the class now, so there was nothing to post to.
    NoWindow,
}

/// Posts `WM_CLOSE` to the one unowned top-level window of `class` that `pid` owns, as
/// Funcom's launcher does. Posting never waits for the window. The owner is checked again
/// just before the post, so a window that changed hands since the look isn't closed. More
/// than one such window is an error: which one to close would be a guess.
pub fn close(pid: u32, class: &str) -> Result<Closing> {
    let mut targets = Vec::new();
    for hwnd in handles_of(pid)? {
        if describe(hwnd)?.is_some_and(|window| window.class == class && !window.owned) {
            targets.push(hwnd);
        }
    }
    let target = match targets.as_slice() {
        [] => return Ok(Closing::NoWindow),
        [target] => *target,
        several => {
            return Err(Error::new(Code::OsCall, format!("The process owns {} windows of class {class:?}", several.len()))
                .with("pid", pid)
                .with("windows", several.len()));
        }
    };
    let mut owner = 0;
    // SAFETY: a valid out-pointer; a window closed meanwhile reports owner 0.
    unsafe { GetWindowThreadProcessId(target, &mut owner) };
    if owner != pid {
        return Ok(Closing::NoWindow);
    }
    // SAFETY: a window handle just enumerated; PostMessageW doesn't wait on the window.
    if unsafe { PostMessageW(target, WM_CLOSE, 0, 0) } == 0 {
        return match last_error() {
            ERROR_INVALID_WINDOW_HANDLE => Ok(Closing::NoWindow),
            error => Err(Error::os("PostMessageW", error).with("pid", pid)),
        };
    }
    Ok(Closing::Posted)
}

struct Search {
    pid: u32,
    windows: Vec<HWND>,
}

/// The handles of every top-level window the process owns.
fn handles_of(pid: u32) -> Result<Vec<HWND>> {
    let mut found = Search { pid, windows: Vec::new() };
    // SAFETY: `found` outlives the enumeration, and the callback only touches it through
    // the LPARAM that carries it.
    let ok = unsafe { EnumWindows(Some(collect), &mut found as *mut Search as LPARAM) };
    if ok == 0 {
        return Err(Error::os("EnumWindows", last_error()));
    }
    Ok(found.windows)
}

unsafe extern "system" fn collect(hwnd: HWND, search: LPARAM) -> BOOL {
    // SAFETY: `search` is the `&mut Search` passed to EnumWindows, alive for the call.
    let search = unsafe { &mut *(search as *mut Search) };
    let mut owner = 0;
    // SAFETY: a valid out-pointer.
    unsafe { GetWindowThreadProcessId(hwnd, &mut owner) };
    if owner == search.pid {
        search.windows.push(hwnd);
    }
    1
}

fn describe(hwnd: HWND) -> Result<Option<TopWindow>> {
    // Window class names are at most 256 characters.
    let mut class = [0u16; 257];
    // SAFETY: the buffer length is passed.
    let class_len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    if class_len == 0 {
        return match last_error() {
            ERROR_INVALID_WINDOW_HANDLE => Ok(None),
            error => Err(Error::os("GetClassNameW", error)),
        };
    }
    let mut title = [0u16; 512];
    // SAFETY: the buffer length is passed. For another process's window this reads the
    // stored caption; it doesn't send WM_GETTEXT, so a hung window can't block it.
    let title_len = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) };
    Ok(Some(TopWindow {
        class: String::from_utf16_lossy(&class[..class_len as usize]),
        title: String::from_utf16_lossy(&title[..title_len.max(0) as usize]),
        // SAFETY: plain queries on a window handle.
        visible: unsafe { IsWindowVisible(hwnd) } != 0,
        owned: !unsafe { GetWindow(hwnd, GW_OWNER) }.is_null(),
    }))
}
