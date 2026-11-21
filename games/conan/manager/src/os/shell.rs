//! Handing something to Windows' shell to open, as a double-click would: a web address to the
//! person's default browser, or a folder in Explorer with one file selected. For the window's
//! shell (`signpost`), which validates what it hands over; nothing here decides what may be
//! opened. Nothing is run from what's opened: an address goes to the browser registered for
//! `https`, a folder to Explorer.

use std::ffi::OsStr;
use std::path::Path;

use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::wide;
use crate::error::{Code, Error, Result};

/// ShellExecuteW reports success with a value above 32 (its documented contract).
const SUCCESS_ABOVE: isize = 32;

/// Opens an `https` address in the default browser.
pub fn open_address(address: &str) -> Result<()> {
    execute(OsStr::new(address), None)
}

/// Opens Explorer on the folder holding `file`, with `file` selected. `file` must hold no `"`,
/// which no Windows path can.
pub fn show_in_folder(file: &Path) -> Result<()> {
    let shown = file.as_os_str().to_string_lossy();
    if shown.contains('"') {
        return Err(Error::new(Code::OsCall, "A path with a quote can't be shown"));
    }
    let explorer = std::env::var_os("SystemRoot")
        .map(|root| Path::new(&root).join("explorer.exe"))
        .ok_or_else(|| Error::new(Code::OsCall, "SystemRoot isn't set, so Explorer can't be found"))?;
    execute(explorer.as_os_str(), Some(OsStr::new(&format!("/select,\"{shown}\""))))
}

fn execute(file: &OsStr, parameters: Option<&OsStr>) -> Result<()> {
    let (verb, file) = (wide(OsStr::new("open")), wide(file));
    let parameters = parameters.map(wide);
    // SAFETY: every pointer is to a NUL-terminated UTF-16 buffer that outlives the call, or null
    // where the call allows it (no window, no parameters, no working folder).
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            parameters.as_ref().map_or(std::ptr::null(), |parameters| parameters.as_ptr()),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    let code = result as isize;
    if code > SUCCESS_ABOVE {
        return Ok(());
    }
    // Its failures are the small error numbers 0 to 32.
    let os_error = u32::try_from(code).map_err(|_| Error::new(Code::OsCall, format!("ShellExecuteW returned {code}")))?;
    Err(Error::os("ShellExecuteW", os_error))
}
