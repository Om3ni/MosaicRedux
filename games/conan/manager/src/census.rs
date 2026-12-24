//! The census: every process running from one install, found by its program's final path,
//! never by its name. `take` observes the machine; `classify` is the pure rule.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::identity::{CreationTime, ProcessIdentity};
use crate::install::{Install, SERVER, STUB};
use crate::os::path::final_path;
use crate::os::process::{self, Listed, Opened, Process};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
/// In TypeScript, `ProcessRole`: the conduit already has a `Role` (operator, observer).
#[ts(export, export_to = "games/conan/bindings/", rename = "ProcessRole")]
pub enum Role {
    Server,
    Stub,
    /// Any other program running from the install, such as Unreal's crash reporter
    /// (`docs/evidence/conan-process-layout.md` §3).
    Other,
}

/// A process running from the install. `H` is what the census keeps of it: an open
/// handle when observed, nothing in tests.
#[derive(Debug)]
pub struct Resident<H> {
    pub identity: ProcessIdentity,
    pub parent: u32,
    pub role: Role,
    /// For the server: its parent is a stub from this install, created no later than it.
    /// A parent PID alone can be stale, so the creation order is checked too.
    pub started_by_stub: bool,
    pub handle: H,
}

/// A process this user can't inspect, so where its program lives is unknown.
#[derive(Debug, Clone)]
pub struct Blind {
    pub pid: u32,
    pub image_name: OsString,
    pub reason: Error,
}

impl Blind {
    /// Named like one of the server's programs, so it could be this install's server.
    pub fn is_suspect(&self) -> bool {
        self.image_name.eq_ignore_ascii_case(STUB) || self.image_name.eq_ignore_ascii_case(SERVER)
    }
}

#[derive(Debug)]
pub enum Observed<H> {
    Located { pid: u32, parent: u32, image: PathBuf, created: CreationTime, handle: H },
    Blind(Blind),
}

#[derive(Debug)]
pub struct Census<H> {
    pub residents: Vec<Resident<H>>,
    pub blind: Vec<Blind>,
}

impl<H> Census<H> {
    /// Uninspectable processes named like a server program. A name proves nothing, but
    /// while one exists, "no server runs from this install" can't be said (user decision,
    /// 2026-10-25).
    pub fn suspects(&self) -> impl Iterator<Item = &Blind> {
        self.blind.iter().filter(|blind| blind.is_suspect())
    }

    /// This name-based warning catches the known Conan binaries, but cannot establish
    /// where other uninspectable processes run. It is not proof of a Stopped server.
    pub fn has_named_suspects(&self) -> bool {
        self.suspects().next().is_some()
    }

    /// A server from the install runs, or one might (a suspect), so the world may be open:
    /// whether a run left `-wal`/`-shm` behind, or a copy is the last run's world, can't be
    /// known (`conan-recovery.md`, amendments of 2026-10-25 item 1 and 2026-10-26 item 2).
    pub fn world_occupied(&self) -> bool {
        self.residents.iter().any(|resident| resident.role == Role::Server) || self.has_named_suspects()
    }
}

/// Sorts observations into the install's residents and the processes nobody could inspect.
pub fn classify<H>(install: &Install, observed: Vec<Observed<H>>) -> Census<H> {
    let (stub, server) = (install.stub(), install.server());
    let mut residents = Vec::new();
    let mut blind = Vec::new();
    for observation in observed {
        match observation {
            Observed::Located { pid, parent, image, created, handle } if install.contains(&image) => {
                let role = if image == server {
                    Role::Server
                } else if image == stub {
                    Role::Stub
                } else {
                    Role::Other
                };
                let identity = ProcessIdentity { pid, image, created };
                residents.push(Resident { identity, parent, role, started_by_stub: false, handle });
            }
            Observed::Located { .. } => {}
            Observed::Blind(process) => blind.push(process),
        }
    }
    let stubs: Vec<(u32, CreationTime)> = residents
        .iter()
        .filter(|resident| resident.role == Role::Stub)
        .map(|resident| (resident.identity.pid, resident.identity.created))
        .collect();
    for resident in residents.iter_mut().filter(|resident| resident.role == Role::Server) {
        resident.started_by_stub =
            stubs.iter().any(|&(pid, created)| pid == resident.parent && created <= resident.identity.created);
    }
    residents.sort_by_key(|resident| (resident.role, resident.identity.pid));
    Census { residents, blind }
}

/// Observes every process on the machine and keeps an open handle to each resident. While
/// a handle is held, Windows can't give that PID to another process, so facts later read by
/// PID (windows, ports) still describe the same process.
pub fn take(install: &Install) -> Result<Census<Process>> {
    let mut observed = Vec::new();
    for listed in process::list()? {
        if let Some(observation) = observe(listed) {
            observed.push(observation);
        }
    }
    Ok(classify(install, observed))
}

/// Whether a file lies in an install a Conan server may be running from (`build-plan.md`,
/// amendment of 2026-12-24, item 6): the nearest folder above it that is an install, by its
/// stub, and that install's census. A file in no install is in no server's hands.
pub fn file_in_use(file: &Path) -> Result<bool> {
    for folder in file.ancestors().skip(1) {
        match Install::open(folder) {
            Ok(install) => return world_occupied(&install),
            Err(error) if error.code() == crate::error::Code::NotAConanInstall => {}
            Err(error) => return Err(error),
        }
    }
    Ok(false)
}

/// Takes the census for `Census::world_occupied` alone.
pub fn world_occupied(install: &Install) -> Result<bool> {
    Ok(take(install)?.world_occupied())
}

/// One process. Whatever stops it being inspected makes it blind rather than failing the
/// whole census: one unreadable process mustn't hide the others. None: it exited first.
pub(crate) fn observe(listed: Listed) -> Option<Observed<Process>> {
    let blind = |reason: Error| Some(Observed::Blind(Blind { pid: listed.pid, image_name: listed.image_name.clone(), reason }));
    let process = match process::open(listed.pid) {
        Ok(Opened::Open(process)) => process,
        Ok(Opened::Gone) => return None,
        Ok(Opened::Denied) => {
            return blind(Error::os("OpenProcess", windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED).with("pid", listed.pid));
        }
        Err(error) => return blind(error),
    };
    let image = match process.image_path().and_then(|path| final_path(&path)) {
        Ok(image) => image,
        // An exited process's path can't be read; it's gone, not hidden.
        Err(_) if process.has_exited().unwrap_or(false) => return None,
        Err(error) => return blind(error),
    };
    let created = match process.times() {
        Ok(times) => CreationTime::from_filetime(times.created),
        Err(error) => return blind(error),
    };
    Some(Observed::Located { pid: listed.pid, parent: listed.parent, image, created, handle: process })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Code;

    fn install() -> Install {
        Install::at_final_path(PathBuf::from(r"C:\Conan"))
    }

    fn located(pid: u32, parent: u32, image: PathBuf, created: u64) -> Observed<()> {
        Observed::Located { pid, parent, image, created: CreationTime::from_filetime(created), handle: () }
    }

    fn blind(pid: u32, name: &str) -> Observed<()> {
        Observed::Blind(Blind { pid, image_name: name.into(), reason: Error::new(Code::OsCall, "denied") })
    }

    #[test]
    fn residents_are_found_by_path_and_given_their_role() {
        let install = install();
        let census = classify(
            &install,
            vec![
                located(100, 50, install.stub(), 10),
                located(104, 100, install.server(), 11),
                located(108, 104, install.root().join(r"Engine\Binaries\Win64\CrashReportClient.exe"), 12),
                // Same program name, another folder: not a resident.
                located(112, 50, PathBuf::from(r"D:\Other\ConanSandboxServer.exe"), 13),
            ],
        );
        let roles: Vec<(u32, Role)> = census.residents.iter().map(|r| (r.identity.pid, r.role)).collect();
        assert_eq!(roles, vec![(104, Role::Server), (100, Role::Stub), (108, Role::Other)]);
        assert!(census.residents[0].started_by_stub);
        assert!(!census.has_named_suspects());
    }

    #[test]
    fn a_parent_created_after_the_server_is_a_reused_pid_not_its_stub() {
        let install = install();
        let census = classify(&install, vec![located(100, 50, install.stub(), 20), located(104, 100, install.server(), 11)]);
        assert!(!census.residents[0].started_by_stub);
    }

    #[test]
    fn a_server_whose_parent_is_no_stub_is_not_started_by_one() {
        let install = install();
        let census = classify(&install, vec![located(104, 100, install.server(), 11)]);
        assert!(!census.residents[0].started_by_stub);
    }

    #[test]
    fn an_uninspectable_process_named_like_the_server_makes_the_census_incomplete() {
        let install = install();
        for name in [SERVER, STUB, "conansandboxserver.EXE"] {
            let census = classify(&install, vec![blind(4, "System"), blind(200, name)]);
            assert!(census.has_named_suspects(), "{name}");
            assert_eq!(census.suspects().map(|b| b.pid).collect::<Vec<_>>(), vec![200]);
        }
        assert!(!classify(&install, vec![blind(4, "System"), blind(8, "Registry")]).has_named_suspects());
    }

    #[test]
    fn the_world_is_occupied_by_a_server_or_a_suspect_but_not_by_a_stub_or_another_program() {
        let install = install();
        let occupied = |observed| classify(&install, observed).world_occupied();
        assert!(occupied(vec![located(104, 100, install.server(), 11)]));
        assert!(occupied(vec![blind(200, SERVER)]), "a suspect might be this install's server");
        // A stub alone hasn't opened the world: a server it starts is caught by the next look.
        assert!(!occupied(vec![located(100, 50, install.stub(), 10)]));
        let reporter = install.root().join(r"Engine\Binaries\Win64\CrashReportClient.exe");
        assert!(!occupied(vec![located(300, 1, reporter, 10), blind(4, "System")]));
    }

    #[test]
    fn a_file_in_no_install_is_in_no_server_s_hands() {
        let folder = std::env::temp_dir().join(format!("mosaic-census-loose-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        assert!(!file_in_use(&folder.join("live.db")).expect("look"));
        std::fs::remove_dir_all(folder).expect("clean up");
    }

}
