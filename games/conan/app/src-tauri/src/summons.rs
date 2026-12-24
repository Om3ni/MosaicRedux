//! The summons: starts an install's Overwatch when none answers (`gui-plumbing.md` §4, and its
//! amendment of 2026-11-17, item 2). The Overwatch is started detached and outside every job, so
//! it never depends on this window (`CLAUDE.md` §3). It says once, on stdout, whether it serves
//! (`StartReport`); that one line is read, and the pipe let go, so the window never holds a pipe
//! it doesn't read. Its other output goes nowhere: its memoir is the record.
//!
//! A window run as administrator still starts the Overwatch unelevated, as the desktop's user
//! (`conan-lifecycle.md`, amendment of 2026-10-25, elevation; `conan_dlo::os::unelevated`):
//! an elevated Overwatch would refuse to serve, and rightly.
//!
//! Ready is the Overwatch's own report that it serves, a process fact. An Overwatch that exits
//! instead has refused or failed, and its report, or its exit code, says which.

use std::ffi::OsStr;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use conan_dlo::daemon::StartReport;
use conan_dlo::error::Code;
use conan_dlo::install::Install;
use conan_dlo::os::{security, unelevated};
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
const OVERWATCH_EXE: &str = "DLO.exe";

pub mod code {
    /// `DLO.exe` isn't beside this window's program.
    pub const OVERWATCH_MISSING: &str = "overwatch_missing";
    /// This window runs inside a Windows job that keeps the programs it starts, so an Overwatch it
    /// started would end with the window. It's never started there.
    pub const WINDOW_IN_JOB: &str = "window_in_job";
    /// Windows wouldn't start the Overwatch.
    pub const OVERWATCH_SPAWN_FAILED: &str = "overwatch_spawn_failed";
    /// The Overwatch exited, or closed its output, without saying whether it serves.
    pub const OVERWATCH_UNREPORTED: &str = "overwatch_unreported";
}

/// What the Overwatch said on stdout: its one line, or nothing before its output closed.
enum Heard {
    Line(String),
    /// Closed with no report; the exit code when it's already known.
    Closed(Option<i32>),
}

/// Starts `install`'s Overwatch, and returns once it serves. An Overwatch already serving the install
/// (it started between the window's look and this) counts as served. Its refusal is the result,
/// as its typed error.
pub async fn summon(install: &Install) -> Result<(), WireError> {
    summon_at(install.root(), &[]).await
}

/// Starts an Overwatch that first lays `folder` as a new install on `branch` (`enhanced` or
/// `legacy`; `conan_dlo::slipway`), then serves it. The Overwatch checks the folder is empty and
/// refuses otherwise; that refusal is the result.
pub async fn lay(folder: &Path, branch: &str) -> Result<(), WireError> {
    summon_at(folder, &["--lay", branch]).await
}

async fn summon_at(folder: &Path, extra: &[&str]) -> Result<(), WireError> {
    let program = overwatch_program()?;
    let root = folder.to_path_buf();
    let mut arguments: Vec<std::ffi::OsString> = vec!["serve".into(), "--install".into(), root.clone().into_os_string()];
    arguments.extend(extra.iter().map(std::ffi::OsString::from));
    let elevated = security::is_elevated().map_err(|error| error.wire().clone())?;
    let heard = if elevated {
        tokio::task::spawn_blocking(move || hear_unelevated(&program, &arguments))
            .await
            .map_err(|error| WireError::new(code::OVERWATCH_UNREPORTED, format!("Reading the Overwatch's report failed: {error}")))??
    } else {
        hear_detached(&program, &arguments).await?
    };
    match heard {
        Heard::Line(line) => match serde_json::from_str::<StartReport>(&line) {
            Ok(StartReport::Serving { .. }) => Ok(()),
            Ok(StartReport::Refused(error)) if error.code == Code::OverwatchAlreadyRunning.as_str() => Ok(()),
            Ok(StartReport::Refused(error)) => Err(error),
            Err(error) => Err(WireError::new(code::OVERWATCH_UNREPORTED, format!("The Overwatch's report can't be read: {error}")).with("line", line.trim_end())),
        },
        Heard::Closed(exit) => {
            let mut error = WireError::new(code::OVERWATCH_UNREPORTED, "The Overwatch stopped without saying whether it serves");
            if let Some(exit) = exit {
                error = error.with("exit_code", exit);
            }
            Err(error)
        }
    }
}

/// `DLO.exe`, beside this window's program.
fn overwatch_program() -> Result<PathBuf, WireError> {
    let program = std::env::current_exe()
        .map_err(|error| WireError::new(code::OVERWATCH_MISSING, format!("This window can't find its own program: {error}")))?
        .with_file_name(OVERWATCH_EXE);
    if !program.is_file() {
        return Err(WireError::new(code::OVERWATCH_MISSING, format!("The Overwatch, {}, isn't installed beside this window", program.display()))
            .with("path", program.display()));
    }
    Ok(program)
}

/// Starts the Overwatch detached and out of this window's job, and hears its report.
async fn hear_detached(program: &Path, arguments: &[std::ffi::OsString]) -> Result<Heard, WireError> {
    let mut child = Command::new(program)
        .args(arguments)
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| match error.raw_os_error() {
            Some(ACCESS_DENIED) => WireError::new(
                code::WINDOW_IN_JOB,
                "This window runs inside a Windows job that would end the Overwatch with it, so it won't start one there. Start the Overwatch yourself, or this window from outside that job",
            ),
            _ => WireError::new(code::OVERWATCH_SPAWN_FAILED, format!("Windows wouldn't start the Overwatch: {error}")).with_os_error(&error),
        })?;
    let stdout = child.stdout.take().ok_or_else(|| WireError::new(code::OVERWATCH_UNREPORTED, "The Overwatch was started without its report"))?;
    let mut line = String::new();
    // The pipe is let go when this returns, whatever was heard; dropping the child neither waits
    // for it nor ends it.
    match AsyncBufReader::new(stdout).read_line(&mut line).await {
        Ok(0) => Ok(Heard::Closed(child.try_wait().ok().flatten().and_then(|status| status.code()))),
        Ok(_) => Ok(Heard::Line(line)),
        Err(error) => Err(WireError::new(code::OVERWATCH_UNREPORTED, format!("The Overwatch's report can't be read: {error}")).with_os_error(&error)),
    }
}

/// Starts the Overwatch as the desktop's user, unelevated, and hears its report. Blocking: run off
/// the async runtime.
fn hear_unelevated(program: &Path, arguments: &[std::ffi::OsString]) -> Result<Heard, WireError> {
    let arguments: Vec<&OsStr> = arguments.iter().map(std::ffi::OsString::as_os_str).collect();
    let started = unelevated::start(program, &arguments).map_err(|error| error.wire().clone())?;
    let mut line = String::new();
    match BufReader::new(started.stdout).read_line(&mut line) {
        Ok(0) => Ok(Heard::Closed(None)),
        Ok(_) => Ok(Heard::Line(line)),
        Err(error) => Err(WireError::new(code::OVERWATCH_UNREPORTED, format!("The Overwatch's report can't be read: {error}")).with_os_error(&error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `DLO.exe` as cargo built it, beside this test's own folder (`target\debug`).
    fn built_overwatch() -> PathBuf {
        let test = std::env::current_exe().expect("the test's program");
        test.parent().and_then(Path::parent).expect("target\\debug").join(OVERWATCH_EXE)
    }

    /// Cargo runs every test inside a Windows job that forbids leaving it (`CLAUDE.md` §9). A
    /// Overwatch started from inside it would end with it, so none is started: the refusal is said.
    #[tokio::test]
    async fn inside_a_job_that_keeps_its_children_no_overwatch_is_started() {
        let program = built_overwatch();
        assert!(program.is_file(), "build the Overwatch first: {}", program.display());
        let refused = hear_detached(&program, &["serve".into(), "--install".into(), r"C:\no\such\install".into()]).await.err().expect("refused inside cargo's job");
        assert_eq!(refused.code, code::WINDOW_IN_JOB, "{refused:?}");
    }
}
