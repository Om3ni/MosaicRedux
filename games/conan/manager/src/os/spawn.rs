//! Starting a program the way the Overwatch starts a server's stub (`conan-lifecycle.md` §3 and
//! its amendment of 2026-11-08):
//! - **created suspended,** so its identity is on record before it runs a single instruction
//!   of its own (`conan-recovery.md` §4.1);
//! - **outside any job,** so nothing that ends the Overwatch, or whatever started the Overwatch,
//!   ends it. A job that won't let it leave refuses the start; it's never spawned inside it;
//! - **inheriting none of the Overwatch's handles,** so it never holds the Overwatch's claim,
//!   pipe or files open after the Overwatch has gone;
//! - **with no console of the Overwatch's,** so a Ctrl+C or a closed console window never
//!   reaches it.
//!
//! Then it's resumed, or, when it must not run after all, ended before it ever has.

use std::ffi::OsString;
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr;

use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::JobObjects::IsProcessInJob;
use windows_sys::Win32::System::Threading::{
    CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_SUSPENDED, CreateProcessW, DETACHED_PROCESS,
    GetCurrentProcess, GetProcessIdOfThread, INFINITE, OpenThread, PROCESS_INFORMATION, ResumeThread, STARTUPINFOW,
    THREAD_QUERY_LIMITED_INFORMATION, THREAD_SUSPEND_RESUME, TerminateProcess, WaitForSingleObject,
};

use super::process::Process;
use super::{last_error, owned, wide};
use crate::error::{Code, Error, Result};

/// The exit code of a program ended before it ever ran (`Suspended::abandon`).
pub const ABANDONED_EXIT_CODE: u32 = 1;

/// A program created suspended: it exists, with its identity, and hasn't run.
pub struct Suspended {
    process: Process,
    thread: OwnedHandle,
    thread_id: u32,
}

/// What resuming a recorded program's first thread found (`resume_recorded`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resumption {
    /// It was suspended, and now runs. `was` is the suspend count it had (1 when created
    /// suspended and never touched since).
    Resumed { was: u32 },
    /// It was already running: nothing changed.
    AlreadyRunning,
    /// No thread has that id now.
    Gone,
    /// The thread id belongs to another process now. Nothing was done.
    NotItsThread,
}

/// Creates `program` suspended, in `folder`, with `arguments`.
pub fn suspended(program: &Path, arguments: &[String], folder: &Path) -> Result<Suspended> {
    let application = wide(program.as_os_str());
    let mut line = wide(&command_line(program, arguments)?);
    let directory = wide(folder.as_os_str());
    let startup = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut created = PROCESS_INFORMATION::default();
    let flags = CREATE_SUSPENDED | CREATE_BREAKAWAY_FROM_JOB | DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    // SAFETY: every string is null-terminated and outlives the call; `line` is writable, as
    // CreateProcessW requires; `startup` and `created` are valid for the sizes they declare.
    // No handle is inherited (bInheritHandles = 0) and the environment is the Overwatch's own.
    let ok = unsafe {
        CreateProcessW(
            application.as_ptr(),
            line.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            0,
            flags,
            ptr::null(),
            directory.as_ptr(),
            &startup,
            &mut created,
        )
    };
    if ok == 0 {
        let error = last_error();
        // A job that doesn't allow breakaway refuses the whole call.
        if error == ERROR_ACCESS_DENIED && overwatch_in_job()? {
            return Err(job_holds_children());
        }
        let reason = std::io::Error::from_raw_os_error(error as i32);
        return Err(Error::new(Code::SpawnFailed, format!("Windows couldn't start {}: {reason}", program.display()))
            .with("path", program.display())
            .with("os_error", error));
    }
    let process = Process::from_handle(created.dwProcessId, owned(created.hProcess));
    Ok(Suspended { process, thread: owned(created.hThread), thread_id: created.dwThreadId })
}

impl Suspended {
    pub fn process(&self) -> &Process {
        &self.process
    }

    /// Its first thread's id: how a program recorded but never resumed is found again
    /// (`resume_recorded`).
    pub fn thread_id(&self) -> u32 {
        self.thread_id
    }

    /// Whether it ended up in a job after all. A breakaway that succeeded leaves it in none;
    /// this is the check that it did.
    pub fn in_job(&self) -> Result<bool> {
        in_job(self.process.handle().as_raw_handle())
    }

    /// Lets it run.
    pub fn resume(&self) -> Result<()> {
        // SAFETY: the thread handle CreateProcessW returned, with every access right.
        if unsafe { ResumeThread(self.thread.as_raw_handle()) } == u32::MAX {
            return Err(Error::os("ResumeThread", last_error()).with("pid", self.process.pid()));
        }
        Ok(())
    }

    /// The process, for watching it once it runs.
    pub fn into_process(self) -> Process {
        self.process
    }

    /// Ends a program that has never run, and waits until it's gone. Only for one never
    /// resumed: it has executed nothing of its own, so ending it loses nothing. It's how a
    /// start that can't be recorded is undone (write before act, `conan-recovery.md` §1.3).
    pub fn abandon(self) -> Result<()> {
        let pid = self.process.pid();
        let handle = self.process.handle().as_raw_handle();
        // SAFETY: the process handle CreateProcessW returned, with every access right.
        if unsafe { TerminateProcess(handle, ABANDONED_EXIT_CODE) } == 0 {
            return Err(Error::os("TerminateProcess", last_error()).with("pid", pid));
        }
        // It never ran, so it's gone as soon as Windows has torn it down. This waits for that
        // fact, not for a time.
        // SAFETY: the same handle, which has SYNCHRONIZE.
        if unsafe { WaitForSingleObject(handle, INFINITE) } != WAIT_OBJECT_0 {
            return Err(Error::os("WaitForSingleObject", last_error()).with("pid", pid));
        }
        Ok(())
    }
}

/// Resumes the first thread of the recorded program `pid`, if it's still suspended: what a
/// Overwatch does for a start it recorded but may not have resumed before it stopped
/// (`conan-recovery.md` §4.1, `spawned`, and its amendment of 2026-11-08). Resuming a thread
/// that runs changes nothing, so this is safe to repeat. The caller has proven `pid` is the
/// recorded program (its creation time and path); the thread is proven to be its.
pub fn resume_recorded(pid: u32, thread_id: u32) -> Result<Resumption> {
    // SAFETY: no pointer arguments.
    let raw = unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_QUERY_LIMITED_INFORMATION, 0, thread_id) };
    if raw.is_null() {
        return match last_error() {
            ERROR_INVALID_PARAMETER => Ok(Resumption::Gone),
            error => Err(Error::os("OpenThread", error).with("thread", thread_id)),
        };
    }
    let thread = owned(raw);
    // SAFETY: an open thread handle with the limited query right.
    let owner = unsafe { GetProcessIdOfThread(thread.as_raw_handle()) };
    if owner == 0 {
        return Err(Error::os("GetProcessIdOfThread", last_error()).with("thread", thread_id));
    }
    // A thread id is reused once its thread has gone: this must be the program's own.
    if owner != pid {
        return Ok(Resumption::NotItsThread);
    }
    // SAFETY: an open thread handle with THREAD_SUSPEND_RESUME.
    match unsafe { ResumeThread(thread.as_raw_handle()) } {
        u32::MAX => Err(Error::os("ResumeThread", last_error()).with("pid", pid).with("thread", thread_id)),
        0 => Ok(Resumption::AlreadyRunning),
        was => Ok(Resumption::Resumed { was }),
    }
}

/// `"<program>" <arguments>`. Each argument must reach the program as written, so one that a
/// command line would split or unquote is refused, never escaped into something else.
fn command_line(program: &Path, arguments: &[String]) -> Result<OsString> {
    let mut line = OsString::from("\"");
    line.push(program.as_os_str());
    line.push("\"");
    for argument in arguments {
        if argument.is_empty() || argument.chars().any(|c| c.is_whitespace() || c == '"') {
            return Err(Error::new(Code::SpawnFailed, format!("The argument {argument:?} can't be passed as one word"))
                .with("argument", argument));
        }
        line.push(" ");
        line.push(argument);
    }
    Ok(line)
}

/// Whether the Overwatch itself runs in a job.
fn overwatch_in_job() -> Result<bool> {
    // SAFETY: a pseudo-handle for this process, always valid.
    in_job(unsafe { GetCurrentProcess() })
}

fn in_job(process: HANDLE) -> Result<bool> {
    let mut result = 0;
    // SAFETY: `process` is an open process handle; a null job asks about any job; `result`
    // is a valid out-pointer.
    if unsafe { IsProcessInJob(process, ptr::null_mut(), &mut result) } == 0 {
        return Err(Error::os("IsProcessInJob", last_error()));
    }
    Ok(result != 0)
}

/// The refusal when a job would keep the server: it would end whenever that job does.
pub fn job_holds_children() -> Error {
    Error::new(
        Code::OverwatchInJob,
        "The Overwatch runs inside a Windows job that keeps the programs it starts, so a server it started could be ended with that job. Start the Overwatch outside it",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A system program that runs a moment and exits with a code we chose.
    fn cmd() -> std::path::PathBuf {
        Path::new(&std::env::var_os("SystemRoot").expect("SystemRoot")).join(r"System32\cmd.exe")
    }

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    #[test]
    #[ignore = "creates a process outside any job: run outside cargo's job by tools/Gates/cargo-test.bat"]
    fn a_program_is_created_suspended_outside_any_job_and_runs_once_resumed() {
        let folder = std::env::temp_dir();
        let created = suspended(&cmd(), &args(&["/c", "exit", "7"]), &folder).expect("spawn");
        let times = created.process().times().expect("times");
        assert!(times.created > 0);
        assert_eq!(times.kernel + times.user, 0, "it hasn't run");
        assert!(!created.process().has_exited().expect("exit state"));
        assert!(!created.in_job().expect("job state"), "it left whatever job the test runs in");
        created.resume().expect("resume");
        let process = created.into_process();
        // SAFETY: the process handle, which has SYNCHRONIZE.
        assert_eq!(unsafe { WaitForSingleObject(process.handle().as_raw_handle(), INFINITE) }, WAIT_OBJECT_0);
        assert_eq!(process.exit_code().expect("exit code"), 7, "it ran with its arguments");
    }

    #[test]
    #[ignore = "creates a process outside any job: run outside cargo's job by tools/Gates/cargo-test.bat"]
    fn a_program_that_never_ran_is_ended_before_it_does() {
        let created = suspended(&cmd(), &args(&["/c", "exit", "7"]), &std::env::temp_dir()).expect("spawn");
        let pid = created.process().pid();
        let observer = match crate::os::process::open(pid).expect("open") {
            crate::os::process::Opened::Open(process) => process,
            _ => panic!("the suspended program should open"),
        };
        created.abandon().expect("abandon");
        assert!(observer.has_exited().expect("exit state"));
        assert_eq!(observer.exit_code().expect("exit code"), ABANDONED_EXIT_CODE, "ended by us, not by its own exit 7");
    }

    #[test]
    #[ignore = "creates a process outside any job: run outside cargo's job by tools/Gates/cargo-test.bat"]
    fn a_recorded_program_is_resumed_once_and_only_by_its_own_thread() {
        let created = suspended(&cmd(), &args(&["/c", "exit", "5"]), &std::env::temp_dir()).expect("spawn");
        let (pid, thread) = (created.process().pid(), created.thread_id());
        assert_eq!(resume_recorded(pid + 4, thread).expect("check"), Resumption::NotItsThread, "another PID: untouched");
        assert_eq!(created.process().times().expect("times").kernel, 0, "still suspended");
        assert_eq!(resume_recorded(pid, thread).expect("resume"), Resumption::Resumed { was: 1 });
        let process = created.into_process();
        // SAFETY: the process handle, which has SYNCHRONIZE.
        assert_eq!(unsafe { WaitForSingleObject(process.handle().as_raw_handle(), INFINITE) }, WAIT_OBJECT_0);
        assert_eq!(process.exit_code().expect("exit code"), 5);
        // An exited thread's id can still resolve for a moment; resuming it does nothing.
        let after = resume_recorded(pid, thread).expect("check");
        assert!(matches!(after, Resumption::Gone | Resumption::AlreadyRunning), "{after:?}");
    }

    #[test]
    #[ignore = "creates a process outside any job: run outside cargo's job by tools/Gates/cargo-test.bat"]
    fn a_running_thread_is_left_running() {
        let created = suspended(&cmd(), &args(&["/c", "exit", "0"]), &std::env::temp_dir()).expect("spawn");
        let (pid, thread) = (created.process().pid(), created.thread_id());
        created.resume().expect("resume");
        // It may already have finished; either way, nothing is resumed twice.
        let again = resume_recorded(pid, thread).expect("check");
        assert!(matches!(again, Resumption::AlreadyRunning | Resumption::Gone), "{again:?}");
        drop(created);
    }

    #[test]
    fn an_argument_a_command_line_would_split_is_refused() {
        let refused = suspended(&cmd(), &args(&["/c", "echo two words"]), &std::env::temp_dir()).err().expect("refused");
        assert_eq!(refused.code(), Code::SpawnFailed);
        let refused = suspended(&cmd(), &args(&["-Port=\"7777\""]), &std::env::temp_dir()).err().expect("refused");
        assert_eq!(refused.code(), Code::SpawnFailed);
    }

    #[test]
    #[ignore = "creates a process outside any job: run outside cargo's job by tools/Gates/cargo-test.bat"]
    fn a_missing_program_is_a_failed_spawn() {
        let missing = std::env::temp_dir().join("mosaic-no-such-program.exe");
        let refused = suspended(&missing, &[], &std::env::temp_dir()).err().expect("refused");
        assert_eq!(refused.code(), Code::SpawnFailed);
        assert!(refused.param("os_error").is_some());
    }
}
