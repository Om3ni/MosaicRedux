#![cfg(test)]
//! Phase 1's facts observed on real processes: the stand-in plays the stub and the server
//! inside a temporary install, so the census, identity, vitals, windows and ports are read
//! from Windows exactly as they will be for a real server.

mod common;
mod stage;

use std::fs;
use std::net::{IpAddr, Ipv4Addr};
use std::process::{Command, Stdio};

use mosaic_conan::census::{self, Role};
use mosaic_conan::identity::{self, Recheck};
use mosaic_conan::install::{CONTROL_WINDOW_CLASS, Install};
use mosaic_conan::os::endpoint::{Endpoint, Protocol};
use mosaic_conan::{survey, vitals};
use stage::Stage;

#[test]
fn the_census_finds_the_stub_and_the_server_by_path() {
    let stage = Stage::start();
    let install = stage.install();
    let census = census::take(&install).expect("census");
    let roles: Vec<Role> = census.residents.iter().map(|resident| resident.role).collect();
    assert_eq!(roles, vec![Role::Server, Role::Stub]);
    let server = &census.residents[0];
    assert_eq!(server.identity.pid, stage.server_pid);
    assert_eq!(server.identity.image, install.server());
    assert!(server.started_by_stub, "the server's parent is the stub");
    assert_eq!(census.residents[1].identity.pid, stage.stub.id());
    assert_eq!(identity::recheck(&server.identity).expect("recheck"), Recheck::Same);
}

#[test]
fn the_survey_reports_the_control_window_and_the_ports() {
    let stage = Stage::start();
    let survey = survey::take(&stage.install()).expect("survey");
    assert!(!survey.manager_present);
    let server = survey.residents.iter().find(|r| r.role == Role::Server).expect("the server is surveyed");
    let windows = server.windows.as_ref().expect("windows");
    let control = windows.iter().find(|w| w.class == CONTROL_WINDOW_CLASS).expect("the control window");
    assert_eq!(control.title, "Conan Exiles");
    assert!(!control.visible && !control.owned);
    let endpoints = server.endpoints.as_ref().expect("endpoints");
    for port in stage.ports {
        let expected = Endpoint { protocol: Protocol::Udp, address: IpAddr::V4(Ipv4Addr::LOCALHOST), port };
        assert!(endpoints.contains(&expected), "{endpoints:?}");
    }
    assert!(!*server.vitals.exited.as_ref().expect("exit state"));
    assert!(server.vitals.cpu.is_ok());
    assert!(server.vitals.io.is_ok());
}

#[test]
fn a_junction_to_the_install_is_the_same_install() {
    let stage = Stage::start();
    let alias = stage.root.with_file_name(format!(
        "{}-alias",
        stage.root.file_name().expect("stage name").to_string_lossy()
    ));
    let made = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(&alias)
        .arg(&stage.root)
        .stdout(Stdio::null())
        .status()
        .expect("run mklink");
    assert!(made.success(), "create the test junction");
    let through_alias = Install::open(&alias);
    fs::remove_dir(&alias).expect("remove the test junction");
    let through_alias = through_alias.expect("open through the junction");
    assert_eq!(through_alias.root(), stage.install().root());
    let census = census::take(&through_alias).expect("census through the junction");
    assert!(census.residents.iter().any(|r| r.identity.pid == stage.server_pid));
}

#[test]
fn another_program_in_the_install_is_a_resident_with_role_other() {
    let mut stage = Stage::start();
    let other = stage.run_other();
    let census = census::take(&stage.install()).expect("census");
    let found = census.residents.iter().find(|r| r.identity.pid == other).expect("the other program is a resident");
    assert_eq!(found.role, Role::Other);
}

#[test]
fn a_killed_server_reads_as_exited_through_the_held_handle() {
    let mut stage = Stage::start();
    let census = census::take(&stage.install()).expect("census");
    let server = &census.residents[0];
    assert_eq!(server.role, Role::Server);
    stage.kill_server();
    assert!(vitals::sample(&server.handle).exited.expect("exit state"));
    assert_eq!(identity::recheck(&server.identity).expect("recheck"), Recheck::Exited);
}
