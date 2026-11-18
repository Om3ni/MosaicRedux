//! The survey: every fact Phase 1 can observe about one install, gathered in one pass.
//! It reports facts only. Deciding Running, Stopped or Foreign is the state model's job.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::census::{self, Blind, Role};
use crate::error::Result;
use crate::identity::ProcessIdentity;
use crate::install::Install;
use crate::os::endpoint::{self, Endpoint};
use crate::os::mutex;
use crate::os::window::{self, TopWindow};
use crate::vitals::{self, Vitals};

#[derive(Debug)]
pub struct Survey {
    pub install: PathBuf,
    pub overwatch_mutex: OsString,
    /// Whether that mutex exists. Until the Overwatch exists (slice 2.1), nothing creates it.
    pub overwatch_present: bool,
    pub residents: Vec<Surveyed>,
    /// Uninspectable processes named like a server program (`Blind::is_suspect`).
    pub suspects: Vec<Blind>,
    /// Every other uninspectable process.
    pub uninspected: Vec<Blind>,
}

impl Survey {
    /// True when no named server candidate is uninspectable and every requested fact
    /// about each identified resident was read. Other uninspectable processes remain
    /// unlocated; this is not proof that no process runs from the install.
    pub fn is_complete(&self) -> bool {
        self.suspects.is_empty()
            && self.residents.iter().all(|resident| {
                resident.vitals.is_complete() && resident.windows.is_ok() && resident.endpoints.is_ok()
            })
    }
}

/// One resident and its facts. Each fact is read separately, so one that can't be read
/// is reported in its place without hiding the others.
#[derive(Debug)]
pub struct Surveyed {
    pub identity: ProcessIdentity,
    pub parent: u32,
    pub role: Role,
    pub started_by_stub: bool,
    pub vitals: Vitals,
    pub windows: Result<Vec<TopWindow>>,
    pub endpoints: Result<Vec<Endpoint>>,
}

pub fn take(install: &Install) -> Result<Survey> {
    let overwatch_mutex = install.overwatch_mutex_name()?;
    let overwatch_present = mutex::exists(&overwatch_mutex)?;
    let census = census::take(install)?;
    let (suspects, uninspected) = census.blind.into_iter().partition(Blind::is_suspect);
    let residents = census
        .residents
        .into_iter()
        .map(|resident| Surveyed {
            vitals: vitals::sample(&resident.handle),
            windows: window::top_level_of(resident.identity.pid),
            endpoints: endpoint::owned_by(resident.identity.pid),
            identity: resident.identity,
            parent: resident.parent,
            role: resident.role,
            started_by_stub: resident.started_by_stub,
        })
        .collect();
    Ok(Survey {
        install: install.root().to_path_buf(),
        overwatch_mutex,
        overwatch_present,
        residents,
        suspects,
        uninspected,
    })
}
