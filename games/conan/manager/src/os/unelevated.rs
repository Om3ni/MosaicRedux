//! Starting a program unelevated from a process that runs elevated (`conan-lifecycle.md`,
//! amendment of 2026-10-25, elevation): with the token of the desktop's shell, so it runs as the
//! user's ordinary session runs, through `CreateProcessWithTokenW`. The secondary logon service
//! creates the process, so it's in no job of the caller's. Its stdout is a pipe whose read end
//! the caller gets; it has a console of its own, hidden.
//!
//! The pipe given in `STARTF_USESTDHANDLES` reaches the program through the secondary logon
//! service: observed with the Conan window run as administrator, whose manager started
//! unelevated, as the same user, and reported through it (`docs/evidence/conan-window-2026-11-17.md`
//! §6).

use std::ffi::OsStr;
use std::fs::File;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr;

use windows_sys::Win32::Foundation::{HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation};
use windows_sys::Win32::Security::{
    DuplicateTokenEx, SECURITY_ATTRIBUTES, SecurityImpersonation, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID,
    TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_QUERY, TokenPrimary,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CREATE_NEW_CONSOLE, CREATE_NEW_PROCESS_GROUP, CreateProcessWithTokenW, OpenProcess, OpenProcessToken,
    PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, STARTF_USESHOWWINDOW, STARTF_USESTDHANDLES, STARTUPINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId, SW_HIDE};

use super::{last_error, owned};
use crate::error::{Code, Error, Result};

/// A program started unelevated: its process, and the read end of its stdout.
pub struct Started {
    pub process: OwnedHandle,
    pub stdout: File,
}

/// Starts `program` with `arguments`, unelevated, as the desktop's user.
pub fn start(program: &Path, arguments: &[&OsStr]) -> Result<Started> {
    let token = shell_token()?;
    let (read, write) = pipe()?;
    let mut command: Vec<u16> = command_line(program.as_os_str(), arguments).encode_wide().chain(Some(0)).collect();
    let mut startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        dwFlags: STARTF_USESTDHANDLES | STARTF_USESHOWWINDOW,
        wShowWindow: SW_HIDE as u16,
        hStdOutput: write.as_raw_handle(),
        ..Default::default()
    };
    startup.hStdInput = ptr::null_mut();
    startup.hStdError = ptr::null_mut();
    let mut info = PROCESS_INFORMATION::default();
    // SAFETY: a primary token, a mutable null-terminated command line, a STARTUPINFOW whose size
    // is set and whose stdout handle is open and inheritable, and a valid out-pointer.
    let ok = unsafe {
        CreateProcessWithTokenW(
            token.as_raw_handle(),
            0,
            ptr::null(),
            command.as_mut_ptr(),
            CREATE_NEW_CONSOLE | CREATE_NEW_PROCESS_GROUP,
            ptr::null(),
            ptr::null(),
            &startup,
            &mut info,
        )
    };
    if ok == 0 {
        return Err(Error::os("CreateProcessWithTokenW", last_error()).recode(Code::SpawnFailed, "Windows wouldn't start the program as the desktop's user"));
    }
    // Only the program writes to its stdout now: this end goes, so its exit closes the pipe.
    drop(write);
    drop(owned(info.hThread));
    Ok(Started { process: owned(info.hProcess), stdout: File::from(read) })
}

/// A primary token of the desktop shell's process: the user's ordinary, unelevated rights.
fn shell_token() -> Result<OwnedHandle> {
    // SAFETY: no arguments.
    let shell = unsafe { GetShellWindow() };
    if shell.is_null() {
        return Err(Error::new(Code::SpawnFailed, "There's no desktop shell to start the program as"));
    }
    let mut pid = 0;
    // SAFETY: a window handle Windows just returned, and a valid out-pointer.
    unsafe { GetWindowThreadProcessId(shell, &mut pid) };
    if pid == 0 {
        return Err(Error::os("GetWindowThreadProcessId", last_error()));
    }
    // SAFETY: no pointers; a null result is checked.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err(Error::os("OpenProcess", last_error()));
    }
    let process = owned(process);
    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: an open process handle and a valid out-pointer.
    if unsafe { OpenProcessToken(process.as_raw_handle(), TOKEN_DUPLICATE, &mut token) } == 0 {
        return Err(Error::os("OpenProcessToken", last_error()));
    }
    let token = owned(token);
    let mut primary: HANDLE = ptr::null_mut();
    let access = TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY | TOKEN_DUPLICATE | TOKEN_ADJUST_DEFAULT | TOKEN_ADJUST_SESSIONID;
    // SAFETY: an open token handle, no attributes, and a valid out-pointer.
    if unsafe { DuplicateTokenEx(token.as_raw_handle(), access, ptr::null(), SecurityImpersonation, TokenPrimary, &mut primary) } == 0 {
        return Err(Error::os("DuplicateTokenEx", last_error()));
    }
    Ok(owned(primary))
}

/// A pipe: its read end, kept here and never inherited, and its write end, inheritable, for the
/// program's stdout.
fn pipe() -> Result<(OwnedHandle, OwnedHandle)> {
    let inheritable = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: ptr::null_mut(), bInheritHandle: 1 };
    let (mut read, mut write): (HANDLE, HANDLE) = (ptr::null_mut(), ptr::null_mut());
    // SAFETY: valid out-pointers and attributes.
    if unsafe { CreatePipe(&mut read, &mut write, &inheritable, 0) } == 0 {
        return Err(Error::os("CreatePipe", last_error()));
    }
    let (read, write) = (owned(read), owned(write));
    // SAFETY: an open handle this process owns.
    if unsafe { SetHandleInformation(read.as_raw_handle(), HANDLE_FLAG_INHERIT, 0) } == 0 {
        return Err(Error::os("SetHandleInformation", last_error()));
    }
    Ok((read, write))
}

/// A command line `CommandLineToArgvW` splits back into `program` and `arguments` exactly: each
/// quoted, a backslash run before a quote doubled, and a quote escaped.
fn command_line(program: &OsStr, arguments: &[&OsStr]) -> std::ffi::OsString {
    let mut line = std::ffi::OsString::new();
    for (n, part) in std::iter::once(program).chain(arguments.iter().copied()).enumerate() {
        if n > 0 {
            line.push(" ");
        }
        line.push(quoted(&part.to_string_lossy()));
    }
    line
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in text.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
                out.push('"');
                slashes = 0;
                continue;
            }
            _ => {}
        }
        if c != '\\' {
            out.extend(std::iter::repeat_n('\\', slashes));
            slashes = 0;
            out.push(c);
        }
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_line_splits_back_into_its_parts() {
        assert_eq!(quoted(r"C:\Conan Exiles\server"), r#""C:\Conan Exiles\server""#);
        assert_eq!(quoted(r"C:\Install\"), r#""C:\Install\\""#, "a trailing backslash would escape the closing quote");
        assert_eq!(quoted(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(quoted(r#"a\"b"#), r#""a\\\"b""#);
        let line = command_line(OsStr::new(r"C:\Mosaic\mosaic-conan.exe"), &[OsStr::new("serve"), OsStr::new("--install"), OsStr::new(r"D:\Conan Server")]);
        assert_eq!(line, r#""C:\Mosaic\mosaic-conan.exe" "serve" "--install" "D:\Conan Server""#);
    }
}
