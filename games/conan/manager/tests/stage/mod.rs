//! The stage: a scratch install with the stand-in (`src/bin/conan-standin.rs`) running as its
//! stub and server, so the manager's tests observe real processes, windows, ports, logs and
//! world files without a real server. Test-only, it can do what the manager never may:
//! close the stand-in's window or terminate it.
// Each test file includes this module and uses only part of it.
#![allow(dead_code)]

use std::fs;
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard};

use mosaic_conan::install::Install;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows_sys::Win32::System::Threading::{CREATE_SUSPENDED, OpenProcess, PROCESS_TERMINATE, TerminateProcess};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE};
use windows_sys::core::BOOL;

use crate::common::{remove_install, scratch_folder};

const SERVER: &str = r"ConanSandbox\Binaries\Win64\ConanSandboxServer-Win64-Shipping.exe";
/// A test binary runs its cases in parallel, but a briefly uninspectable Conan stand-in
/// from one case is a named suspect to every other case's census. Keep their lifetimes
/// separate so a world-in-use assertion describes its own scratch install.
static STAGE: Mutex<()> = Mutex::new(());

pub struct Stage {
    _one_at_a_time: MutexGuard<'static, ()>,
    pub root: PathBuf,
    pub stub: Child,
    pub server_pid: u32,
    pub ports: [u16; 2],
    others: Vec<Child>,
}

impl Stage {
    pub fn start() -> Stage {
        Stage::boot(lay_out(), &[])
    }

    /// A run with the stand-in's variations (`STANDIN_KEEP_WAL`, `STANDIN_NO_QUERY_PORT`).
    pub fn start_with(variations: &[(&str, &str)]) -> Stage {
        Stage::boot(lay_out(), variations)
    }

    /// Boots the stand-in in an install already laid out.
    pub fn boot(root: PathBuf, variations: &[(&str, &str)]) -> Stage {
        // A failed test must not prevent the remaining tests from reporting their results.
        let one_at_a_time = STAGE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let (stub, server_pid, ports) = launch(&root, variations);
        Stage { _one_at_a_time: one_at_a_time, root, stub, server_pid, ports, others: Vec::new() }
    }

    /// Boots it again in the same install, after the last run has ended: the next run
    /// rotates the last one's log, as the real server does.
    pub fn reboot(&mut self, variations: &[(&str, &str)]) {
        (self.stub, self.server_pid, self.ports) = launch(&self.root, variations);
    }

    pub fn install(&self) -> Install {
        Install::open(&self.root).expect("open the staged install")
    }

    /// Another program running from the install, as the crash reporter would.
    pub fn run_other(&mut self) -> u32 {
        let reporter = self.root.join(r"Engine\Binaries\Win64\CrashReportClient.exe");
        fs::create_dir_all(reporter.parent().expect("reporter folder")).expect("create reporter folder");
        install_standin(&reporter);
        let child = Command::new(&reporter).arg("idle").stdin(Stdio::piped()).spawn().expect("start idle stand-in");
        let pid = child.id();
        self.others.push(child);
        pid
    }

    /// A second process running the server's program from the install, idle: it opens
    /// nothing, but a manager can't tell it from a server holding the world.
    pub fn run_second_server(&mut self) -> u32 {
        let child = Command::new(self.root.join(SERVER)).arg("idle").stdin(Stdio::piped()).spawn().expect("start a second server");
        let pid = child.id();
        self.others.push(child);
        pid
    }

    /// A stub started suspended and never resumed: the leftover of a spawn the manager
    /// didn't finish (`conan-recovery.md` §4.1).
    pub fn suspended_stub(&mut self) -> u32 {
        let child = Command::new(self.root.join("ConanSandboxServer.exe"))
            .arg("idle")
            .creation_flags(CREATE_SUSPENDED)
            .spawn()
            .expect("start a suspended stub");
        let pid = child.id();
        self.others.push(child);
        pid
    }

    /// Ends the server as a crash would: no clean exit sequence.
    pub fn kill_server(&mut self) {
        terminate(self.server_pid);
        self.stub.wait().expect("the stub exits when its server does");
    }

    /// Ends the server as a crash with Windows status `code` would.
    pub fn crash_server(&mut self, code: u32) {
        terminate_with(self.server_pid, code);
        self.stub.wait().expect("the stub exits when its server does");
    }

    /// Closes the server as Funcom's launcher does, with WM_CLOSE to its control window, and
    /// waits for the clean exit.
    pub fn close_server(&mut self) {
        let window = window_of(self.server_pid).expect("the stand-in's control window");
        // SAFETY: a window handle just enumerated; posting is harmless if it's gone.
        assert_ne!(unsafe { PostMessageW(window, WM_CLOSE, 0, 0) }, 0, "post WM_CLOSE");
        let status = self.stub.wait().expect("the stub exits when its server does");
        assert_eq!(status.code(), Some(0), "the stand-in exits cleanly");
    }

    pub fn log(&self) -> PathBuf {
        self.install().logs().join("ConanSandbox.log")
    }

    pub fn world(&self) -> PathBuf {
        self.install().world()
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
        remove_install(&self.root);
    }
}

/// Starts the stand-in stub, which starts its server; returns once the server is ready.
fn launch(root: &Path, variations: &[(&str, &str)]) -> (Child, u32, [u16; 2]) {
    let mut command = Command::new(root.join("ConanSandboxServer.exe"));
    command.arg("stub").arg(root.join(SERVER)).stdout(Stdio::piped());
    for (key, value) in variations {
        command.env(key, value);
    }
    let mut stub = command.spawn().expect("start the stand-in stub");
    // The server inherits the stub's stdout and announces itself once it's ready.
    let mut line = String::new();
    BufReader::new(stub.stdout.take().expect("stub stdout")).read_line(&mut line).expect("read ready line");
    let words: Vec<&str> = line.split_whitespace().collect();
    assert_eq!(words.first(), Some(&"ready"), "unexpected stand-in output: {line:?}");
    let number = |i: usize| words[i].parse::<u32>().expect("a number");
    (stub, number(1), [number(2) as u16, number(3) as u16])
}

/// A scratch install with the stand-in copied in as the stub and the server, and a `Saved`
/// folder to plant a world in before `Stage::boot`.
pub fn lay_out() -> PathBuf {
    let root = scratch_folder("stage");
    let server = root.join(SERVER);
    fs::create_dir_all(server.parent().expect("server folder")).expect("create the install layout");
    install_standin(&root.join("ConanSandboxServer.exe"));
    install_standin(&server);
    fs::create_dir_all(root.join(r"ConanSandbox\Saved")).expect("create the Saved folder");
    root
}

fn install_standin(at: &Path) {
    fs::copy(env!("CARGO_BIN_EXE_conan-standin"), at).expect("copy the stand-in");
}

/// Test-only: ends a stand-in process. The manager itself never holds this right.
pub fn terminate(pid: u32) {
    terminate_with(pid, 1);
}

/// Ends a stand-in process with `code` as its exit code, as a crash with that status would.
fn terminate_with(pid: u32, code: u32) {
    // SAFETY: plain calls; a PID that's already gone just fails to open.
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if !handle.is_null() {
            TerminateProcess(handle, code);
            CloseHandle(handle);
        }
    }
}

/// The first top-level window a process owns.
fn window_of(pid: u32) -> Option<HWND> {
    struct Search {
        pid: u32,
        found: Option<HWND>,
    }
    unsafe extern "system" fn visit(window: HWND, search: LPARAM) -> BOOL {
        // SAFETY: `search` is the `&mut Search` passed to EnumWindows, alive for the call.
        let search = unsafe { &mut *(search as *mut Search) };
        let mut owner = 0;
        // SAFETY: a valid out-pointer.
        unsafe { GetWindowThreadProcessId(window, &mut owner) };
        if owner == search.pid {
            search.found = Some(window);
            return 0;
        }
        1
    }
    let mut search = Search { pid, found: None };
    // SAFETY: `search` outlives the enumeration; the callback touches it only through LPARAM.
    unsafe { EnumWindows(Some(visit), &mut search as *mut Search as LPARAM) };
    search.found
}
