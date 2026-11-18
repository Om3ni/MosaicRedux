//! Ending a process: the Overwatch's one way to do it, used only by an explicit force
//! (`conan-lifecycle.md` §4 and its amendment of 2026-10-26, item 4). Nothing else in the
//! Overwatch holds the terminate right: `process` opens query-only handles.
//!
//! The process is named by its whole identity (`CLAUDE.md` §2), and checked through the same
//! handle that terminates it. An open handle keeps its process from being replaced, so the
//! process proven here is the one ended.

use std::os::windows::io::AsRawHandle;

use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess,
};

use super::process::Process;
use super::{last_error, owned};
use crate::error::{Error, Result};
use crate::identity::ProcessIdentity;
use crate::os::path::final_path;

/// What `terminate` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Termination {
    /// The process was told to end. Windows ends it asynchronously; its handle signals when
    /// it has.
    Ended,
    /// It had already exited: there was nothing to end.
    Exited,
    /// The PID belongs to a different process now. Nothing was done.
    Replaced,
    /// Windows won't give this user the right to end it. Nothing was done.
    Denied,
}

/// Ends the process `identity` names, with `exit_code`, after proving it's that process.
pub fn terminate(identity: &ProcessIdentity, exit_code: u32) -> Result<Termination> {
    let rights = PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
    // SAFETY: no pointer arguments.
    let raw = unsafe { OpenProcess(rights, 0, identity.pid) };
    if raw.is_null() {
        return match last_error() {
            ERROR_INVALID_PARAMETER => Ok(Termination::Exited),
            ERROR_ACCESS_DENIED => Ok(Termination::Denied),
            error => Err(Error::os("OpenProcess", error).with("pid", identity.pid)),
        };
    }
    let process = Process::from_handle(identity.pid, owned(raw));
    if process.times()?.created != identity.created.filetime() {
        return Ok(Termination::Replaced);
    }
    // Exit first: an exited process's image path can no longer be read.
    if process.has_exited()? {
        return Ok(Termination::Exited);
    }
    if final_path(&process.image_path()?)? != identity.image {
        return Ok(Termination::Replaced);
    }
    // SAFETY: an open handle granted PROCESS_TERMINATE, to the process just proven.
    if unsafe { TerminateProcess(process.handle().as_raw_handle(), exit_code) } == 0 {
        let error = last_error();
        // It exited between the check and the call.
        if process.has_exited()? {
            return Ok(Termination::Exited);
        }
        return Err(Error::os("TerminateProcess", error).with("pid", identity.pid));
    }
    Ok(Termination::Ended)
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

    use super::*;
    use crate::identity::CreationTime;
    use crate::os::process::{self, Opened};

    fn identity_of(pid: u32) -> ProcessIdentity {
        let Opened::Open(process) = process::open(pid).expect("open") else { panic!("the child should open") };
        ProcessIdentity {
            pid,
            image: final_path(&process.image_path().expect("image")).expect("final image"),
            created: CreationTime::from_filetime(process.times().expect("times").created),
        }
    }

    /// A child that runs for a minute on its own, with no grandchild to outlive it.
    fn waiting_child() -> std::process::Child {
        Command::new("ping").args(["-n", "60", "127.0.0.1"]).stdout(Stdio::null()).spawn().expect("spawn")
    }

    #[test]
    fn the_named_process_is_ended_with_the_code_given() {
        let mut child = waiting_child();
        let identity = identity_of(child.id());
        assert_eq!(terminate(&identity, 7).expect("terminate"), Termination::Ended);
        assert_eq!(child.wait().expect("wait").code(), Some(7));
        assert_eq!(terminate(&identity, 7).expect("again"), Termination::Exited, "a second force finds nothing to end");
    }

    #[test]
    fn a_different_creation_time_or_image_is_refused_and_nothing_is_ended() {
        let mut child = waiting_child();
        let identity = identity_of(child.id());
        let reused = ProcessIdentity { created: CreationTime::from_filetime(identity.created.filetime() + 1), ..identity.clone() };
        assert_eq!(terminate(&reused, 7).expect("terminate"), Termination::Replaced);
        let renamed = ProcessIdentity { image: identity.image.with_file_name("other.exe"), ..identity.clone() };
        assert_eq!(terminate(&renamed, 7).expect("terminate"), Termination::Replaced);
        assert!(child.try_wait().expect("poll").is_none(), "still running");
        child.kill().expect("clean up");
        child.wait().expect("reap");
    }
}
