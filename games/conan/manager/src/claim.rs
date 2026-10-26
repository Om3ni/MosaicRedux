//! The claim: this manager's hold on its install (`CLAUDE.md` §3, one manager per install).
//! It's the install's named mutex, held for the life of the process. Windows releases it
//! when the process ends, a crash included, so a dead manager never blocks the next one.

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
    /// Claims the install, or refuses because another manager holds it.
    pub fn take(install: &Install) -> Result<Claim> {
        let name = install.manager_mutex_name()?;
        match mutex::hold(&name)? {
            Hold::Held(handle) => Ok(Claim { _mutex: handle, name }),
            Hold::Taken => Err(Error::new(
                Code::ManagerAlreadyRunning,
                format!("A Mosaic manager is already running for {}", install.root().display()),
            )
            .with("install", install.root().display())
            .with("mutex", name.to_string_lossy())),
        }
    }

    pub fn name(&self) -> &OsStr {
        &self.name
    }
}
