//! The machine's memory now: how much is free to be used, physically and against the commit
//! limit. A process's own peaks are read through its handle (`process::Process::peaks`).

use std::mem::size_of;

use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

use super::last_error;
use crate::error::{Error, Result};

/// Bytes available now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Available {
    /// Physical memory that can be used without paging anything out.
    pub physical: u64,
    /// What can still be committed before the commit limit (RAM plus page file) is reached.
    pub commit: u64,
}

pub fn available() -> Result<Available> {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: a valid out-pointer whose size is in `dwLength`, as the call requires.
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
        return Err(Error::os("GlobalMemoryStatusEx", last_error()));
    }
    Ok(Available { physical: status.ullAvailPhys, commit: status.ullAvailPageFile })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_machine_has_some_memory_free() {
        let free = available().expect("memory status");
        assert!(free.physical > 0 && free.commit > 0, "{free:?}");
    }
}
