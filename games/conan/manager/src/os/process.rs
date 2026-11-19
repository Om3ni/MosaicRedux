//! Processes, read only: the system-wide list, and a handle opened with the limited query
//! right plus SYNCHRONIZE (to see an exit). No right asked for here can terminate a
//! process, write to it, or read its memory; the one module that ends a process is
//! `terminate`, which reads its target's identity through this type.

use std::ffi::OsString;
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::path::PathBuf;

use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES,
    FILETIME, INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, GetProcessIoCounters, GetProcessTimes, IO_COUNTERS, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW,
    WaitForSingleObject,
};

use super::{last_error, owned};
use crate::error::{Error, Result};

/// One row of the system's process list. The image name is only a label: it identifies
/// nothing, because any program can carry any name.
#[derive(Debug, Clone)]
pub struct Listed {
    pub pid: u32,
    pub parent: u32,
    pub image_name: OsString,
}

/// Every process on the machine at one instant.
pub fn list() -> Result<Vec<Listed>> {
    // SAFETY: no pointer arguments.
    let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if raw == INVALID_HANDLE_VALUE {
        return Err(Error::os("CreateToolhelp32Snapshot", last_error()));
    }
    let snapshot = owned(raw);
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut listed = Vec::new();
    // SAFETY: `entry` is a properly sized PROCESSENTRY32W for each call.
    let mut more = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) } != 0;
    while more {
        let name_len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
        listed.push(Listed {
            pid: entry.th32ProcessID,
            parent: entry.th32ParentProcessID,
            image_name: OsString::from_wide(&entry.szExeFile[..name_len]),
        });
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) } != 0;
    }
    match last_error() {
        ERROR_NO_MORE_FILES => Ok(listed),
        error => Err(Error::os("Process32NextW", error)),
    }
}

/// The outcome of asking Windows for a process by PID.
pub enum Opened {
    Open(Process),
    /// No process has this PID now.
    Gone,
    /// A process has this PID, but Windows won't let this user query it.
    Denied,
}

/// An open, query-only handle to one process. It stays valid after the process exits, so
/// the facts read through it always describe the same process.
pub struct Process {
    pid: u32,
    handle: OwnedHandle,
    /// Granted SYNCHRONIZE. A few processes grant the limited query right but not this one;
    /// for them, whether they've exited can't be read.
    can_wait: bool,
}

/// CPU time, creation and exit time, in 100 ns units. `created` and `exited` count from
/// 1601-01-01 UTC; `exited` is 0 while the process runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Times {
    pub created: u64,
    pub exited: u64,
    pub kernel: u64,
    pub user: u64,
}

/// Cumulative I/O since the process started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Io {
    pub read_bytes: u64,
    pub write_bytes: u64,
    pub other_bytes: u64,
    pub read_ops: u64,
    pub write_ops: u64,
    pub other_ops: u64,
}

/// The memory the process holds now, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    /// Its working set: the physical memory it occupies now. What the server's own status report
    /// gives as its memory (`docs/evidence/conan-server-stats-2026-11-19.md` §4).
    pub working_set: u64,
    /// Its private commit (`PagefileUsage`).
    pub commit: u64,
    pub peaks: Peaks,
}

/// The most memory the process has held at once, in bytes, over its life so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Peaks {
    /// Its largest working set: physical memory it occupied.
    pub working_set: u64,
    /// Its largest private commit (`PeakPagefileUsage`): what it charged against the
    /// system's commit limit.
    pub commit: u64,
}

pub fn open(pid: u32) -> Result<Opened> {
    for (rights, can_wait) in
        [(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, true), (PROCESS_QUERY_LIMITED_INFORMATION, false)]
    {
        // SAFETY: no pointer arguments.
        let raw = unsafe { OpenProcess(rights, 0, pid) };
        if !raw.is_null() {
            return Ok(Opened::Open(Process { pid, handle: owned(raw), can_wait }));
        }
        match last_error() {
            ERROR_INVALID_PARAMETER => return Ok(Opened::Gone),
            ERROR_ACCESS_DENIED => {}
            error => return Err(Error::os("OpenProcess", error).with("pid", pid)),
        }
    }
    Ok(Opened::Denied)
}

impl Process {
    /// Wraps a handle `terminate` opened with the limited query right and SYNCHRONIZE (and
    /// its own terminate right), so its identity is read the same way as everywhere else.
    pub(super) fn from_handle(pid: u32, handle: OwnedHandle) -> Process {
        Process { pid, handle, can_wait: true }
    }

    pub(super) fn handle(&self) -> &OwnedHandle {
        &self.handle
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// The full path of the program the process runs, as Windows recorded it at launch.
    /// Fails once the process has exited (Windows error 31), even through an open handle.
    pub fn image_path(&self) -> Result<PathBuf> {
        let mut buffer = vec![0u16; 512];
        loop {
            let mut len = buffer.len() as u32;
            // SAFETY: `len` holds the buffer's capacity in characters.
            let ok = unsafe {
                QueryFullProcessImageNameW(self.handle.as_raw_handle(), PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut len)
            };
            if ok != 0 {
                return Ok(PathBuf::from(OsString::from_wide(&buffer[..len as usize])));
            }
            match last_error() {
                // Windows paths stop at 32,767 characters.
                ERROR_INSUFFICIENT_BUFFER if buffer.len() < 32_768 => buffer.resize(buffer.len() * 2, 0),
                error => return Err(Error::os("QueryFullProcessImageNameW", error).with("pid", self.pid)),
            }
        }
    }

    pub fn times(&self) -> Result<Times> {
        let (mut created, mut exited, mut kernel, mut user) =
            (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        // SAFETY: four valid FILETIME out-pointers.
        let ok = unsafe { GetProcessTimes(self.handle.as_raw_handle(), &mut created, &mut exited, &mut kernel, &mut user) };
        if ok == 0 {
            return Err(Error::os("GetProcessTimes", last_error()).with("pid", self.pid));
        }
        Ok(Times { created: ticks(created), exited: ticks(exited), kernel: ticks(kernel), user: ticks(user) })
    }

    pub fn io(&self) -> Result<Io> {
        let mut counters = IO_COUNTERS::default();
        // SAFETY: a valid IO_COUNTERS out-pointer.
        let ok = unsafe { GetProcessIoCounters(self.handle.as_raw_handle(), &mut counters) };
        if ok == 0 {
            return Err(Error::os("GetProcessIoCounters", last_error()).with("pid", self.pid));
        }
        Ok(Io {
            read_bytes: counters.ReadTransferCount,
            write_bytes: counters.WriteTransferCount,
            other_bytes: counters.OtherTransferCount,
            read_ops: counters.ReadOperationCount,
            write_ops: counters.WriteOperationCount,
            other_ops: counters.OtherOperationCount,
        })
    }

    /// Its memory peaks, through the limited query right. Windows keeps them for the
    /// process's whole life, and they're still read through this handle after it exits
    /// (`tests::peaks_outlive_the_process`).
    pub fn peaks(&self) -> Result<Peaks> {
        self.memory().map(|memory| memory.peaks)
    }

    /// The memory it holds now, with its peaks, in one query.
    pub fn memory(&self) -> Result<Memory> {
        let mut counters = PROCESS_MEMORY_COUNTERS { cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
        // SAFETY: a valid out-pointer, with its size in `cb` as passed.
        if unsafe { K32GetProcessMemoryInfo(self.handle.as_raw_handle(), &mut counters, counters.cb) } == 0 {
            return Err(Error::os("K32GetProcessMemoryInfo", last_error()).with("pid", self.pid));
        }
        Ok(Memory {
            working_set: counters.WorkingSetSize as u64,
            commit: counters.PagefileUsage as u64,
            peaks: Peaks { working_set: counters.PeakWorkingSetSize as u64, commit: counters.PeakPagefileUsage as u64 },
        })
    }

    /// The exit code of a process that has exited. Only a holder of a handle at exit can read
    /// it (`conan-recovery.md` §2.6), which is why the watchkeeper keeps one.
    pub fn exit_code(&self) -> Result<u32> {
        let mut code = 0u32;
        // SAFETY: an open handle with the query right, and a valid out-pointer.
        if unsafe { GetExitCodeProcess(self.handle.as_raw_handle(), &mut code) } == 0 {
            return Err(Error::os("GetExitCodeProcess", last_error()).with("pid", self.pid));
        }
        Ok(code)
    }

    /// Whether the process has exited: its handle is signalled. Looks once; never waits.
    pub fn has_exited(&self) -> Result<bool> {
        if !self.can_wait {
            return Err(Error::os("WaitForSingleObject", ERROR_ACCESS_DENIED).with("pid", self.pid));
        }
        // SAFETY: the handle is open and was granted SYNCHRONIZE.
        match unsafe { WaitForSingleObject(self.handle.as_raw_handle(), 0) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => Err(Error::os("WaitForSingleObject", last_error()).with("pid", self.pid)),
        }
    }
}

fn ticks(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_includes_this_process_and_its_parent() {
        let me = std::process::id();
        let listed = list().expect("process list");
        let row = listed.iter().find(|row| row.pid == me).expect("this process is listed");
        assert_ne!(row.parent, 0);
    }

    #[test]
    fn this_process_opens_and_reports_itself() {
        let Opened::Open(process) = open(std::process::id()).expect("open self") else {
            panic!("this process should open");
        };
        assert_eq!(process.image_path().expect("image path"), std::env::current_exe().expect("current exe"));
        assert!(process.times().expect("times").created > 0);
        assert!(!process.has_exited().expect("exit state"));
        process.io().expect("io counters");
        let peaks = process.peaks().expect("memory peaks through the limited query right");
        assert!(peaks.working_set > 0 && peaks.commit > 0, "{peaks:?}");
    }

    #[test]
    fn peaks_outlive_the_process() {
        let mut child = std::process::Command::new("cmd").args(["/c", "exit 0"]).spawn().expect("start cmd");
        let Opened::Open(process) = open(child.id()).expect("open the child") else {
            panic!("the child should open");
        };
        child.wait().expect("the child exits");
        assert!(process.has_exited().expect("exit state"));
        let peaks = process.peaks().expect("peaks after the exit");
        assert!(peaks.working_set > 0 && peaks.commit > 0, "{peaks:?}");
    }

    #[test]
    fn a_pid_with_no_process_is_gone() {
        // Windows ignores a PID's low two bits, so a small odd PID could alias a real one.
        // The top of the range is never handed out.
        assert!(matches!(open(0xFFFF_FFFC).expect("open unused pid"), Opened::Gone));
    }
}
