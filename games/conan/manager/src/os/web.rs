//! One HTTPS request through Windows' own WinHTTP (`conan-automation.md`, amendment of
//! 2026-11-20, item 1): TLS and certificates are Windows'. It sends no cookies and no user
//! name; the agent is Mosaic's name only. Each step is bounded: WinHTTP's own timeouts on the
//! transport, and a most-bytes limit on what's read, so a server can't feed it without end.

use std::ffi::OsStr;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
};

use super::{last_error, wide};
use crate::error::{Error, Result};

/// The agent WinHTTP names itself by: the program, nothing about the person.
const AGENT: &str = "Mosaic-Overwatch";
/// WinHTTP's transport bounds, in milliseconds: name lookup, connect, send, each receive.
const RESOLVE_MS: i32 = 15_000;
const CONNECT_MS: i32 = 15_000;
const SEND_MS: i32 = 30_000;
const RECEIVE_MS: i32 = 60_000;

/// What came back: the status code and the body, whole.
#[derive(Debug)]
pub struct Answer {
    pub status: u32,
    pub body: Vec<u8>,
}

/// A request: `GET` with no body, or `POST` with a form body.
pub enum Ask<'a> {
    Get,
    PostForm(&'a str),
}

/// A WinHTTP handle, closed when dropped.
struct Handle(*mut core::ffi::c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a handle WinHTTP returned, closed once, here.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn failed(call: &'static str) -> Error {
    Error::os(call, last_error())
}

/// Asks `https://host/path` and reads at most `most` bytes of the answer; more is an error,
/// never a truncated body taken as whole.
pub fn ask(host: &str, path: &str, ask: Ask<'_>, most: usize) -> Result<Answer> {
    let (agent, host_w, path_w) = (wide(OsStr::new(AGENT)), wide(OsStr::new(host)), wide(OsStr::new(path)));
    let verb = wide(OsStr::new(match ask {
        Ask::Get => "GET",
        Ask::PostForm(_) => "POST",
    }));
    // SAFETY: every pointer passed is a null-terminated UTF-16 string that outlives the call, or
    // null where the call allows it; every handle is checked before use and closed by `Handle`.
    unsafe {
        let session = WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0);
        if session.is_null() {
            return Err(failed("WinHttpOpen"));
        }
        let session = Handle(session);
        if WinHttpSetTimeouts(session.0, RESOLVE_MS, CONNECT_MS, SEND_MS, RECEIVE_MS) == 0 {
            return Err(failed("WinHttpSetTimeouts"));
        }
        let connection = WinHttpConnect(session.0, host_w.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0);
        if connection.is_null() {
            return Err(failed("WinHttpConnect").with("host", host));
        }
        let connection = Handle(connection);
        let request = WinHttpOpenRequest(connection.0, verb.as_ptr(), path_w.as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE);
        if request.is_null() {
            return Err(failed("WinHttpOpenRequest"));
        }
        let request = Handle(request);
        let sent = match ask {
            Ask::Get => WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0),
            Ask::PostForm(form) => {
                let headers = wide(OsStr::new("Content-Type: application/x-www-form-urlencoded\r\n"));
                let length = u32::try_from(form.len()).map_err(|_| Error::new(crate::error::Code::OsCall, "The form is too long to send"))?;
                WinHttpSendRequest(request.0, headers.as_ptr(), u32::MAX, form.as_ptr().cast(), length, length, 0)
            }
        };
        if sent == 0 {
            return Err(failed("WinHttpSendRequest").with("host", host));
        }
        if WinHttpReceiveResponse(request.0, null_mut()) == 0 {
            return Err(failed("WinHttpReceiveResponse").with("host", host));
        }
        let mut status = 0u32;
        let mut size = size_of::<u32>() as u32;
        if WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), (&raw mut status).cast(), &mut size, null_mut()) == 0 {
            return Err(failed("WinHttpQueryHeaders"));
        }
        let mut body = Vec::new();
        loop {
            let mut available = 0u32;
            if WinHttpQueryDataAvailable(request.0, &mut available) == 0 {
                return Err(failed("WinHttpQueryDataAvailable").with("host", host));
            }
            if available == 0 {
                break;
            }
            if body.len() + available as usize > most {
                return Err(Error::new(crate::error::Code::OsCall, format!("{host}'s answer is larger than {most} bytes")).with("host", host));
            }
            let start = body.len();
            body.resize(start + available as usize, 0);
            let mut read = 0u32;
            if WinHttpReadData(request.0, body[start..].as_mut_ptr().cast(), available, &mut read) == 0 {
                return Err(failed("WinHttpReadData").with("host", host));
            }
            body.truncate(start + read as usize);
        }
        Ok(Answer { status, body })
    }
}
