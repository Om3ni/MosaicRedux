#![cfg(test)]
//! `serve`'s clean exits through the real binary: Ctrl+C, and its console closing. The Overwatch
//! runs inside a pseudo console (ConPTY), Windows' own way to host a console program, so both
//! are the real console events and no window opens. Each exit must leave nothing behind: the
//! claim released and the pipe gone (`CLAUDE.md` §3).

mod common;

use std::ffi::c_void;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use std::{mem, ptr};

use common::{data_root, remove_install, scratch_install};
use conan_dlo::install::Install;
use conan_dlo::os::mutex;
use mosaic_core::conduit::client::open_pipe;
use mosaic_core::conduit::code;
use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::System::Console::{COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, SetConsoleCtrlHandler};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess,
    InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
    PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
};

/// `serve` for a temporary install, hosted in a pseudo console.
struct Hosted {
    install: PathBuf,
    console: Option<HPCON>,
    input: File,
    output: Arc<Mutex<Vec<u8>>>,
    reader: Option<JoinHandle<()>>,
    process: OwnedHandle,
}

/// An anonymous pipe: (read end, write end).
fn pipe() -> (OwnedHandle, OwnedHandle) {
    let (mut read, mut write) = (ptr::null_mut(), ptr::null_mut());
    // SAFETY: two valid out-pointers; default security and size.
    assert_ne!(unsafe { CreatePipe(&mut read, &mut write, ptr::null(), 0) }, 0, "CreatePipe");
    // SAFETY: both handles were just created, and nothing else owns them.
    unsafe { (OwnedHandle::from_raw_handle(read), OwnedHandle::from_raw_handle(write)) }
}

impl Hosted {
    fn start() -> Hosted {
        let install = scratch_install("exit");
        let (console_input, input) = pipe();
        let (output, console_output) = pipe();
        let mut console: HPCON = 0;
        // Wide, so the long start report doesn't wrap.
        let size = COORD { X: 1000, Y: 50 };
        // SAFETY: open pipe ends and a valid out-pointer.
        let created = unsafe {
            CreatePseudoConsole(size, console_input.as_raw_handle(), console_output.as_raw_handle(), 0, &mut console)
        };
        assert_eq!(created, 0, "CreatePseudoConsole");
        // The pseudo console keeps its own copies of its ends.
        drop((console_input, console_output));

        let mut list_size = 0usize;
        // SAFETY: a null list asks for the size needed; failing with that size is expected.
        unsafe { InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &mut list_size) };
        let mut list = vec![0u64; list_size.div_ceil(mem::size_of::<u64>())];
        let attributes: LPPROC_THREAD_ATTRIBUTE_LIST = list.as_mut_ptr().cast();
        // SAFETY: the buffer holds `list_size` bytes; the pseudo console handle is passed by
        // value, as the attribute requires, and outlives the list.
        unsafe {
            assert_ne!(InitializeProcThreadAttributeList(attributes, 1, 0, &mut list_size), 0, "attribute list");
            assert_ne!(
                UpdateProcThreadAttribute(
                    attributes,
                    0,
                    PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                    console as *const c_void,
                    mem::size_of::<HPCON>(),
                    ptr::null_mut(),
                    ptr::null(),
                ),
                0,
                "pseudo console attribute"
            );
        }
        let mut startup = STARTUPINFOEXW::default();
        startup.StartupInfo.cb = mem::size_of::<STARTUPINFOEXW>() as u32;
        startup.lpAttributeList = attributes;
        // Empty standard handles, or the child takes this test's redirected ones instead of
        // the pseudo console's.
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        let line = format!("\"{}\" serve --install \"{}\"", env!("CARGO_BIN_EXE_DLO"), install.display());
        let mut command: Vec<u16> = line.encode_utf16().chain(Some(0)).collect();
        let environment = environment_with_data_root(&data_root(&install));
        let mut info = PROCESS_INFORMATION::default();
        // A child inherits its parent's "ignore Ctrl+C" flag, and this test's own launcher can
        // set it; then the Overwatch never sees the Ctrl+C typed below. Clear it so the child
        // starts as from an ordinary console.
        // SAFETY: a null handler with FALSE only clears this process's ignore flag.
        assert_ne!(unsafe { SetConsoleCtrlHandler(None, 0) }, 0, "clear the Ctrl+C ignore flag");
        // SAFETY: a null-terminated, writable command line; no handles inherited; the startup
        // information and its attribute list are alive for the call.
        let spawned = unsafe {
            CreateProcessW(
                ptr::null(),
                command.as_mut_ptr(),
                ptr::null(),
                ptr::null(),
                0,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
                environment.as_ptr().cast(),
                ptr::null(),
                &startup.StartupInfo,
                &mut info,
            )
        };
        // SAFETY: initialized above, and no longer needed once the process exists.
        unsafe { DeleteProcThreadAttributeList(attributes) };
        assert_ne!(spawned, 0, "CreateProcessW: {}", std::io::Error::last_os_error());
        // SAFETY: CreateProcessW returned both handles, and nothing else owns them.
        let process = unsafe { OwnedHandle::from_raw_handle(info.hProcess) };
        drop(unsafe { OwnedHandle::from_raw_handle(info.hThread) });

        // The console's output must be drained, or the Overwatch blocks writing to it.
        let output_text = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&output_text);
        let mut output = File::from(output);
        let reader = thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            while let Ok(read) = output.read(&mut chunk) {
                if read == 0 {
                    break;
                }
                sink.lock().expect("output").extend_from_slice(&chunk[..read]);
            }
        });
        let hosted = Hosted {
            install,
            console: Some(console),
            input: File::from(input),
            output: output_text,
            reader: Some(reader),
            process,
        };
        // The start report, as `daemon::StartReport` writes it.
        hosted.wait_for_output("{\"serving\":");
        hosted
    }

    fn output(&self) -> String {
        String::from_utf8_lossy(&self.output.lock().expect("output")).into_owned()
    }

    /// Waits, bounded, until the console shows `text`. The console passes output on a moment
    /// after the Overwatch writes it, so this also covers what it wrote just before exiting.
    fn wait_for_output(&self, text: &str) {
        for _ in 0..1_000 {
            if self.output().contains(text) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("the Overwatch never said {text:?}:\n{}", self.output());
    }

    fn has_exited(&self) -> bool {
        // SAFETY: the process handle is open.
        unsafe { WaitForSingleObject(self.process.as_raw_handle(), 0) == WAIT_OBJECT_0 }
    }

    /// Presses Ctrl+C in the Overwatch's console.
    fn press_ctrl_c(&mut self) {
        self.input.write_all(b"\x03").expect("type Ctrl+C");
    }

    /// Closes the Overwatch's console, as closing its window would.
    fn close_console(&mut self) {
        if let Some(console) = self.console.take() {
            // SAFETY: created above and closed only here.
            unsafe { ClosePseudoConsole(console) };
        }
    }

    /// Waits, bounded, for the Overwatch to exit, and returns its exit code.
    fn exit_code(&self) -> u32 {
        // SAFETY: the process handle is open.
        let waited = unsafe { WaitForSingleObject(self.process.as_raw_handle(), 15_000) };
        assert_ne!(waited, WAIT_TIMEOUT, "the Overwatch didn't exit:\n{}", self.output());
        let mut code = 0u32;
        // SAFETY: an open process handle and a valid out-pointer.
        assert_ne!(unsafe { GetExitCodeProcess(self.process.as_raw_handle(), &mut code) }, 0, "exit code");
        code
    }

    /// The claim is released and the pipe is gone.
    async fn assert_left_nothing_behind(&self) {
        let install = Install::open(&self.install).expect("open install");
        assert!(!mutex::exists(&install.overwatch_mutex_name().expect("mutex name")).expect("probe the claim"), "the claim is released");
        let pipe = install.overwatch_pipe_name().expect("pipe name");
        let gone = open_pipe(&pipe).await.expect_err("the pipe is gone");
        assert_eq!(gone.code, code::OVERWATCH_NOT_RUNNING);
    }
}

impl Drop for Hosted {
    fn drop(&mut self) {
        if !self.has_exited() {
            // SAFETY: the process handle is open and was created with full access.
            unsafe { TerminateProcess(self.process.as_raw_handle(), 1) };
        }
        self.close_console();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
        remove_install(&self.install);
    }
}

/// This process's environment with `LOCALAPPDATA` pointed at `data`, as the block
/// CreateProcessW takes: `KEY=value` strings, each null-terminated, then one more null.
fn environment_with_data_root(data: &Path) -> Vec<u16> {
    let mut block = Vec::new();
    let mut add = |key: &OsStr, value: &OsStr| {
        block.extend(key.encode_wide());
        block.push(u16::from(b'='));
        block.extend(value.encode_wide());
        block.push(0);
    };
    for (key, value) in std::env::vars_os().filter(|(key, _)| !key.eq_ignore_ascii_case("LOCALAPPDATA")) {
        add(&key, &value);
    }
    add(OsStr::new("LOCALAPPDATA"), data.as_os_str());
    block.push(0);
    block
}

#[tokio::test]
async fn ctrl_c_stops_the_overwatch_cleanly_and_releases_everything() {
    let mut overwatch = Hosted::start();
    overwatch.press_ctrl_c();
    assert_eq!(overwatch.exit_code(), 0, "{}", overwatch.output());
    overwatch.wait_for_output("Overwatch: stopping on Ctrl+C");
    overwatch.wait_for_output("Overwatch: released");
    overwatch.assert_left_nothing_behind().await;
}

#[tokio::test]
async fn closing_the_console_stops_the_overwatch_cleanly_and_releases_everything() {
    let mut overwatch = Hosted::start();
    overwatch.close_console();
    assert_eq!(overwatch.exit_code(), 0, "{}", overwatch.output());
    overwatch.assert_left_nothing_behind().await;
}
