#![cfg(test)]
//! Phase 1's facts observed on real processes: the stand-in plays the stub and the server
//! inside a temporary install, so the census, identity, vitals, windows and ports are read
//! from Windows exactly as they will be for a real server.

use std::fs;
use std::io::{BufRead, BufReader};
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use mosaic_conan::census::{self, Role};
use mosaic_conan::identity::{self, Recheck};
use mosaic_conan::install::{CONTROL_WINDOW_CLASS, Install};
use mosaic_conan::os::endpoint::{Endpoint, Protocol};
use mosaic_conan::{survey, vitals};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};

/// A temporary install with the stand-in running as its stub and server.
struct Stage {
    root: PathBuf,
    stub: Child,
    server_pid: u32,
    ports: [u16; 2],
    others: Vec<Child>,
}

static NEXT_STAGE: AtomicU32 = AtomicU32::new(0);

impl Stage {
    fn start() -> Stage {
        let root = std::env::temp_dir().join(format!(
            "mosaic-stage-{}-{}",
            std::process::id(),
            NEXT_STAGE.fetch_add(1, Ordering::Relaxed)
        ));
        let server = root.join(r"ConanSandbox\Binaries\Win64\ConanSandboxServer-Win64-Shipping.exe");
        fs::create_dir_all(server.parent().expect("server folder")).expect("create the install layout");
        install_standin(&root.join("ConanSandboxServer.exe"));
        install_standin(&server);
        let mut stub = Command::new(root.join("ConanSandboxServer.exe"))
            .arg("stub")
            .arg(&server)
            .stdout(Stdio::piped())
            .spawn()
            .expect("start the stand-in stub");
        // The server inherits the stub's stdout and announces itself once it's ready.
        let mut line = String::new();
        BufReader::new(stub.stdout.take().expect("stub stdout")).read_line(&mut line).expect("read ready line");
        let words: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(words.first(), Some(&"ready"), "unexpected stand-in output: {line:?}");
        let number = |i: usize| words[i].parse::<u32>().expect("a number");
        Stage { root, stub, server_pid: number(1), ports: [number(2) as u16, number(3) as u16], others: Vec::new() }
    }

    fn install(&self) -> Install {
        Install::open(&self.root).expect("open the staged install")
    }

    /// Another program running from the install, as the crash reporter would.
    fn run_other(&mut self) -> u32 {
        let reporter = self.root.join(r"Engine\Binaries\Win64\CrashReportClient.exe");
        fs::create_dir_all(reporter.parent().expect("reporter folder")).expect("create reporter folder");
        install_standin(&reporter);
        let child = Command::new(&reporter).arg("idle").stdin(Stdio::piped()).spawn().expect("start idle stand-in");
        let pid = child.id();
        self.others.push(child);
        pid
    }

    fn kill_server(&mut self) {
        terminate(self.server_pid);
        self.stub.wait().expect("the stub exits when its server does");
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        terminate(self.server_pid);
        let _ = self.stub.wait();
        for other in &mut self.others {
            let _ = other.kill();
            let _ = other.wait();
        }
        if let Err(error) = fs::remove_dir_all(&self.root) {
            eprintln!("left {} behind: {error}", self.root.display());
        }
    }
}

fn install_standin(at: &Path) {
    fs::copy(env!("CARGO_BIN_EXE_conan-standin"), at).expect("copy the stand-in");
}

/// Test-only: ends a stand-in process. The manager itself never holds this right.
fn terminate(pid: u32) {
    // SAFETY: plain calls; a PID that's already gone just fails to open.
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if !handle.is_null() {
            TerminateProcess(handle, 1);
            CloseHandle(handle);
        }
    }
}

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
