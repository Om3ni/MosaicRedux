//! The claim: this Overwatch's hold on its install (`CLAUDE.md` §3, one Overwatch per install).
//! It's the install's named mutex, held for the life of the process. Windows releases it
//! when the process ends, a crash included, so a dead Overwatch never blocks the next one.

use std::ffi::{OsStr, OsString};
use std::os::windows::io::OwnedHandle;

use crate::error::{Code, Error, Result};
use crate::install::Install;
use crate::os::mutex::{self, Hold};

pub struct Claim {
    _mutex: OwnedHandle,
    name: OsString,
}

impl Claim {
    /// Claims the install, or refuses because another Overwatch holds it.
    pub fn take(install: &Install) -> Result<Claim> {
        let name = install.overwatch_mutex_name()?;
        match mutex::hold(&name)? {
            Hold::Held(handle) => Ok(Claim { _mutex: handle, name }),
            Hold::Taken => Err(Error::new(
                Code::OverwatchAlreadyRunning,
                format!("A Mosaic Overwatch is already running for {}", install.root().display()),
            )
            .with("install", install.root().display())
            .with("mutex", name.to_string_lossy())),
        }
    }

    pub fn name(&self) -> &OsStr {
        &self.name
    }
}
