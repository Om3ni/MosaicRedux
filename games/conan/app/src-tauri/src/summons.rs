//! The summons: starts an install's manager when none answers (`gui-plumbing.md` §4, and its
//! amendment of 2026-11-17, item 2). The manager is started detached and outside every job, so
//! it never depends on this window (`CLAUDE.md` §3). It says once, on stdout, whether it serves
//! (`StartReport`); that one line is read, and the pipe let go, so the window never holds a pipe
//! it doesn't read. Its other output goes nowhere: its memoir is the record.
//!
//! A window run as administrator still starts the manager unelevated, as the desktop's user
//! (`conan-lifecycle.md`, amendment of 2026-10-25, elevation; `mosaic_conan::os::unelevated`):
//! an elevated manager would refuse to serve, and rightly.
//!
//! Ready is the manager's own report that it serves, a process fact. A manager that exits
//! instead has refused or failed, and its report, or its exit code, says which.

use std::ffi::OsStr;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use mosaic_conan::daemon::StartReport;
use mosaic_conan::error::Code;
use mosaic_conan::install::Install;
use mosaic_conan::os::{security, unelevated};
use mosaic_core::conduit::Error as WireError;
use tokio::io::{AsyncBufReadExt, BufReader as AsyncBufReader};
use tokio::process::Command;

/// Windows' process creation flags (`WinBase.h`): no console, its own Ctrl+C group, and out of
/// any job this window is in.
const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
/// `ERROR_ACCESS_DENIED`: what `CreateProcess` says when a job forbids breaking away from it.
const ACCESS_DENIED: i32 = 5;
const MANAGER_EXE: &str = "mosaic-conan.exe";

pub mod code {
    /// `mosaic-conan.exe` isn't beside this window's program.
    pub const MANAGER_MISSING: &str = "manager_missing";
    /// This window runs inside a Windows job that keeps the programs it starts, so a manager it
    /// started would end with the window. It's never started there.
    pub const WINDOW_IN_JOB: &str = "window_in_job";
    /// Windows wouldn't start the manager.
    pub const MANAGER_SPAWN_FAILED: &str = "manager_spawn_failed";
    /// The manager exited, or closed its output, without saying whether it serves.
    pub const MANAGER_UNREPORTED: &str = "manager_unreported";
}

/// What the manager said on stdout: its one line, or nothing before its output closed.
enum Heard {
    Line(String),
    /// Closed with no report; the exit code when it's already known.
    Closed(Option<i32>),
}

/// Starts `install`'s manager, and returns once it serves. A manager already serving the install
/// (it started between the window's look and this) counts as served. Its refusal is the result,
/// as its typed error.
pub async fn summon(install: &Install) -> Result<(), WireError> {
    let program = manager_program()?;
    let root = install.root().to_path_buf();
    let elevated = security::is_elevated().map_err(|error| error.wire().clone())?;
    let heard = if elevated {
        tokio::task::spawn_blocking(move || hear_unelevated(&program, &root))
            .await
            .map_err(|error| WireError::new(code::MANAGER_UNREPORTED, format!("Reading the manager's report failed: {error}")))??
    } else {
        hear_detached(&program, &root).await?
    };
    match heard {
        Heard::Line(line) => match serde_json::from_str::<StartReport>(&line) {
            Ok(StartReport::Serving { .. }) => Ok(()),
            Ok(StartReport::Refused(error)) if error.code == Code::ManagerAlreadyRunning.as_str() => Ok(()),
            Ok(StartReport::Refused(error)) => Err(error),
            Err(error) => Err(WireError::new(code::MANAGER_UNREPORTED, format!("The manager's report can't be read: {error}")).with("line", line.trim_end())),
        },
        Heard::Closed(exit) => {
            let mut error = WireError::new(code::MANAGER_UNREPORTED, "The manager stopped without saying whether it serves");
            if let Some(exit) = exit {
                error = error.with("exit_code", exit);
            }
            Err(error)
        }
    }
}

/// `mosaic-conan.exe`, beside this window's program.
fn manager_program() -> Result<PathBuf, WireError> {
    let program = std::env::current_exe()
        .map_err(|error| WireError::new(code::MANAGER_MISSING, format!("This window can't find its own program: {error}")))?
        .with_file_name(MANAGER_EXE);
    if !program.is_file() {
        return Err(WireError::new(code::MANAGER_MISSING, format!("The manager, {}, isn't installed beside this window", program.display()))
            .with("path", program.display()));
    }
    Ok(program)
}

/// Starts the manager detached and out of this window's job, and hears its report.
async fn hear_detached(program: &Path, root: &Path) -> Result<Heard, WireError> {
    let mut child = Command::new(program)
        .arg("serve")
        .arg("--install")
        .arg(root)
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| match error.raw_os_error() {
            Some(ACCESS_DENIED) => WireError::new(
                code::WINDOW_IN_JOB,
                "This window runs inside a Windows job that would end the manager with it, so it won't start one there. Start the manager yourself, or this window from outside that job",
            ),
            _ => WireError::new(code::MANAGER_SPAWN_FAILED, format!("Windows wouldn't start the manager: {error}")).with_os_error(&error),
        })?;
    let stdout = child.stdout.take().ok_or_else(|| WireError::new(code::MANAGER_UNREPORTED, "The manager was started without its report"))?;
    let mut line = String::new();
    // The pipe is let go when this returns, whatever was heard; dropping the child neither waits
    // for it nor ends it.
    match AsyncBufReader::new(stdout).read_line(&mut line).await {
        Ok(0) => Ok(Heard::Closed(child.try_wait().ok().flatten().and_then(|status| status.code()))),
        Ok(_) => Ok(Heard::Line(line)),
        Err(error) => Err(WireError::new(code::MANAGER_UNREPORTED, format!("The manager's report can't be read: {error}")).with_os_error(&error)),
    }
}

/// Starts the manager as the desktop's user, unelevated, and hears its report. Blocking: run off
/// the async runtime.
fn hear_unelevated(program: &Path, root: &Path) -> Result<Heard, WireError> {
    let arguments = [OsStr::new("serve"), OsStr::new("--install"), root.as_os_str()];
    let started = unelevated::start(program, &arguments).map_err(|error| error.wire().clone())?;
    let mut line = String::new();
    match BufReader::new(started.stdout).read_line(&mut line) {
        Ok(0) => Ok(Heard::Closed(None)),
        Ok(_) => Ok(Heard::Line(line)),
        Err(error) => Err(WireError::new(code::MANAGER_UNREPORTED, format!("The manager's report can't be read: {error}")).with_os_error(&error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `mosaic-conan.exe` as cargo built it, beside this test's own folder (`target\debug`).
    fn built_manager() -> PathBuf {
        let test = std::env::current_exe().expect("the test's program");
        test.parent().and_then(Path::parent).expect("target\\debug").join(MANAGER_EXE)
    }

    /// Cargo runs every test inside a Windows job that forbids leaving it (`CLAUDE.md` §9). A
    /// manager started from inside it would end with it, so none is started: the refusal is said.
    #[tokio::test]
    async fn inside_a_job_that_keeps_its_children_no_manager_is_started() {
        let program = built_manager();
        assert!(program.is_file(), "build the manager first: {}", program.display());
        let refused = hear_detached(&program, Path::new(r"C:\no\such\install")).await.err().expect("refused inside cargo's job");
        assert_eq!(refused.code, code::WINDOW_IN_JOB, "{refused:?}");
    }
}
