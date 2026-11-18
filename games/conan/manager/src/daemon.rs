//! The manager as a long-running process (`mosaic-conan serve`): claim the install, open its
//! quarters, start the overwatch and the switchboard, and serve until Ctrl+C or the console
//! closes. A server is stopped only when a client asks (the overwatch's Stop and Force), and
//! the manager's own exit leaves every server running (`CLAUDE.md` §3).

use std::ffi::OsStr;
use std::io::Write;

use mosaic_core::conduit::Error as WireError;
use serde::{Deserialize, Serialize};
use tokio::signal::windows::{ctrl_c, ctrl_close};

use crate::bulletin::Bulletin;
use crate::claim::Claim;
use crate::error::{Code, Error, Result};
use crate::install::Install;
use crate::memoir::Memoir;
use crate::os::security;
use crate::overwatch::Overwatch;
use crate::protocol::{MANAGER_VERSION, Snapshot};
use crate::quarters::Quarters;
use crate::switchboard::Switchboard;

/// What `serve` says on stdout, once, as one line of JSON: that it serves, and on which pipe, or
/// that it refused, with its typed error (`gui-plumbing.md`, amendment of 2026-11-17, item 2).
/// Whoever started the manager reads this line and no other, then may close its end: the
/// manager never needs it again. A GUI's shell reads it with this same type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum StartReport {
    Serving { install: String, pipe: String, pid: u32, version: String },
    Refused(WireError),
}

impl StartReport {
    /// Writes the report as its one line. A reader that has already gone can't be told, and
    /// the manager serves on regardless: the write's failure is ignored, never fatal.
    pub fn say(&self) {
        if let Ok(line) = serde_json::to_string(self) {
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{line}").and_then(|()| out.flush());
        }
    }
}

/// Serves the install. `announce` is called with the pipe's name once the pipe exists and
/// clients can connect.
pub fn run(install: &Install, announce: impl FnOnce(&OsStr)) -> Result<()> {
    // Before the claim, so an elevated attempt holds nothing and creates nothing.
    refuse_if_elevated(security::is_elevated()?)?;
    // The claim comes next: a second manager is refused before it creates anything.
    let claim = Claim::take(install)?;
    let quarters = Quarters::open(install)?;
    let memoir = Memoir::open(&quarters)?;
    memoir.note(format!(
        "manager {MANAGER_VERSION} (pid {}) holds {} as {}; records in {}",
        std::process::id(),
        install.root().display(),
        claim.name().to_string_lossy(),
        quarters.dir().display()
    ));
    let pipe_name = install.manager_pipe_name()?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| {
            Error::new(Code::OsCall, format!("Can't start the manager's runtime: {error}")).with_os_error(&error)
        })?;
    let served = runtime.block_on(async {
        let signal_failure = |error: std::io::Error| {
            Error::new(Code::OsCall, format!("Can't watch for Ctrl+C or the console closing: {error}"))
                .with_os_error(&error)
        };
        let mut interrupted = ctrl_c().map_err(signal_failure)?;
        let mut closed = ctrl_close().map_err(signal_failure)?;
        let switchboard = Switchboard::open(&pipe_name, memoir.clone())?;
        let bulletin = Bulletin::new(Snapshot::opening(install.root().display().to_string()));
        let snapshots = bulletin.subscribe();
        let overwatch = Overwatch::start(install.clone(), quarters, memoir.clone(), bulletin)?;
        announce(&pipe_name);
        let said = memoir.clone();
        let shutdown = async move {
            tokio::select! {
                _ = interrupted.recv() => said.note("manager: stopping on Ctrl+C"),
                _ = closed.recv() => said.note("manager: stopping because the console closed"),
            }
        };
        let served = switchboard.run(snapshots, overwatch.orders(), shutdown).await;
        overwatch.stop();
        served
    });
    if let Err(error) = &served {
        memoir.note(format!("manager: stopped serving: {error}"));
    }
    served?;
    memoir.note(format!("manager: released {}", claim.name().to_string_lossy()));
    Ok(())
}

/// The manager never runs elevated (`conan-lifecycle.md`, amendment of 2026-10-25,
/// elevation). Its pipe would then admit only elevated clients, so the GUI and the Hub would
/// see a running manager as unreachable. Relabelling the pipe to let them in would let any
/// unelevated program command an elevated process that launches programs: a way past UAC.
fn refuse_if_elevated(elevated: bool) -> Result<()> {
    if !elevated {
        return Ok(());
    }
    Err(Error::new(
        Code::ManagerElevated,
        "The manager won't run with administrator rights; start it without \"Run as administrator\"",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_elevated_manager_refuses_to_serve_and_an_unelevated_one_carries_on() {
        assert_eq!(refuse_if_elevated(true).expect_err("refused").code(), Code::ManagerElevated);
        assert!(refuse_if_elevated(false).is_ok());
    }
}
