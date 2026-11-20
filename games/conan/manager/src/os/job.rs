//! A kill-on-close job for a short-lived helper the Overwatch ends itself: SteamCMD's app-info
//! check, whose children (SteamCMD restarts itself after updating) end with it. **Never for a
//! server, or a SteamCMD downloading an update:** those are spawned detached so they outlive the
//! Overwatch (`CLAUDE.md` §3, `conan-recovery.md` §4.6).

use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::process::Child;

use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
};

use super::{last_error, owned};
use crate::error::{Error, Result};

/// A job holding one helper and everything it starts. Dropping it ends them all.
pub struct Leash(OwnedHandle);

impl Leash {
    /// Puts `child` in a new kill-on-close job. A child it started before this call isn't in the
    /// job: the window between spawn and this call is the cost of `std::process`.
    pub fn hold(child: &Child) -> Result<Leash> {
        // SAFETY: no name and no security attributes: a private job.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return Err(Error::os("CreateJobObjectW", last_error()));
        }
        let job = owned(job);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: `limits` is the structure the class names, and outlives the call.
        let set = unsafe {
            SetInformationJobObject(job.as_raw_handle(), JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32)
        };
        if set == 0 {
            return Err(Error::os("SetInformationJobObject", last_error()));
        }
        // SAFETY: both handles are open: the job just made, and the child std::process owns.
        if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } == 0 {
            return Err(Error::os("AssignProcessToJobObject", last_error()));
        }
        Ok(Leash(job))
    }

    /// Ends every process in the job now.
    pub fn end(&self) -> Result<()> {
        // SAFETY: the job handle this leash owns.
        if unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) } == 0 {
            return Err(Error::os("TerminateJobObject", last_error()));
        }
        Ok(())
    }
}
