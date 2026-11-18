//! Shared by the integration tests: scratch folders under the system's temporary directory,
//! where each test builds its own install and keeps the Overwatch's records. Every Overwatch a
//! test starts gets a scratch `LOCALAPPDATA`, so no test ever writes the user's own
//! `%LOCALAPPDATA%\Mosaic`.
// Each test file includes this module and uses only part of it.
#![allow(dead_code)]

use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use conan_dlo::daemon::StartReport;
use conan_dlo::install::Install;
use conan_dlo::memoir::Memoir;
use conan_dlo::quarters::Quarters;

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A new, empty folder, unique to this test process and this call.
pub fn scratch_folder(label: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!(
        "mosaic-{label}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&folder).expect("create the scratch folder");
    folder
}

/// A scratch install: a folder holding only the stub, which the Overwatch checks for and
/// never runs.
pub fn scratch_install(label: &str) -> PathBuf {
    let install = scratch_folder(label);
    fs::write(install.join("ConanSandboxServer.exe"), b"").expect("create stub");
    install
}

/// The scratch `LOCALAPPDATA` for an Overwatch of `install`: a sibling folder, outside the
/// install, as the real one is.
pub fn data_root(install: &Path) -> PathBuf {
    let mut name = install.as_os_str().to_owned();
    name.push("-localappdata");
    PathBuf::from(name)
}

/// A memoir in `install`'s scratch data folder, for driving parts of the Overwatch directly.
pub fn scratch_memoir(install: &Path) -> Memoir {
    let install = Install::open(install).expect("open the scratch install");
    let root = data_root(install.root()).join("Mosaic").join("conan");
    Memoir::open(&Quarters::at(&root, &install).expect("scratch quarters")).expect("scratch memoir")
}

/// Removes a scratch folder, and says so when something is left behind.
pub fn remove_scratch(folder: &Path) {
    if let Err(error) = fs::remove_dir_all(folder) {
        eprintln!("left {} behind: {error}", folder.display());
    }
}

/// Removes a scratch install and its scratch data folder.
pub fn remove_install(install: &Path) {
    remove_scratch(install);
    let data = data_root(install);
    if data.exists() {
        remove_scratch(&data);
    }
}

/// `serve` for an install, keeping its records in a scratch `LOCALAPPDATA`.
pub fn serve(install: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_DLO"));
    command.arg("serve").arg("--install").arg(install).env("LOCALAPPDATA", data_root(install));
    command
}

/// Runs a CLI subcommand for an install, as a client of its Overwatch.
pub fn cli(install: &Path, command: &str, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_DLO"))
        .arg(command)
        .arg("--install")
        .arg(install)
        .args(arguments)
        .env("LOCALAPPDATA", data_root(install))
        .output()
        .expect("run the CLI")
}

/// An Overwatch serving an install, killed when dropped. One started on its own scratch install
/// removes it; one started on someone else's (a stage's) leaves it.
pub struct Overwatch {
    pub child: Child,
    pub install: PathBuf,
    pub pipe: OsString,
    owns_install: bool,
}

impl Overwatch {
    pub fn start() -> Overwatch {
        let mut overwatch = Overwatch::start_at(scratch_install("serve"));
        overwatch.owns_install = true;
        overwatch
    }

    pub fn start_at(install: PathBuf) -> Overwatch {
        let data = data_root(&install);
        Overwatch::start_with_data(install, &data)
    }

    /// An Overwatch whose `LOCALAPPDATA` is `data`, whatever the install's path.
    pub fn start_with_data(install: PathBuf, data: &Path) -> Overwatch {
        let mut command = serve(&install);
        command.env("LOCALAPPDATA", data);
        Overwatch::launch(command, install)
    }

    /// An Overwatch whose environment also holds `vars`. A server it starts inherits them: how a
    /// test asks the stand-in an Overwatch starts for one of its variations.
    pub fn start_with_env(install: PathBuf, vars: &[(&str, &str)]) -> Overwatch {
        let mut command = serve(&install);
        command.envs(vars.iter().copied());
        Overwatch::launch(command, install)
    }

    fn launch(mut command: Command, install: PathBuf) -> Overwatch {
        let mut child = command.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("start serve");
        let mut line = String::new();
        BufReader::new(child.stdout.take().expect("stdout")).read_line(&mut line).expect("read the start report");
        let report: StartReport = serde_json::from_str(&line).unwrap_or_else(|error| panic!("not a start report ({error}): {line:?}"));
        let StartReport::Serving { pipe, .. } = report else { panic!("the Overwatch refused to serve: {line}") };
        Overwatch { child, install, pipe: pipe.into(), owns_install: false }
    }

    pub fn kill(&mut self) {
        self.child.kill().expect("kill the Overwatch");
        self.child.wait().expect("reap the Overwatch");
    }
}

impl Drop for Overwatch {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if self.owns_install {
            remove_install(&self.install);
        }
    }
}
