//! Test fixture only, never shipped: stands in for Conan's stub and server, so the
//! manager's tests observe real processes without a real server.
//!
//!   conan-standin stub <server-program>   starts <server-program> as the server and exits
//!                                         with its exit code, as the real stub does
//!   conan-standin server                  behaves as a booting server does, in the install
//!                                         it was copied into: rotates the last run's log to
//!                                         a `-backup-`, opens `ConanSandbox.log` with its
//!                                         `Log file open` stamp, opens the world with its
//!                                         `-wal` and `-shm`, opens a hidden window of the
//!                                         control-window class, binds two UDP ports on
//!                                         127.0.0.1 and announces them in the log, prints
//!                                         "ready <pid> <port> <port>", and runs until the
//!                                         window gets WM_CLOSE. Then it exits cleanly:
//!                                         `LogExit: Exiting.`, `Log file closed`, the `-wal`
//!                                         and `-shm` removed, exit code 0.
//!   conan-standin idle                    runs until its stdin closes
//!
//! Variations, by environment variable (inherited from the stub):
//!   STANDIN_KEEP_WAL=1      leave `-wal`/`-shm` behind at the clean exit
//!   STANDIN_NO_QUERY_PORT=1 never announce the query port, so it never looks ready
//!
//! Formats: `docs/evidence/conan-run-identity.md` (2026-10-25, later).

use std::error::Error;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::net::UdpSocket;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::ptr;

use mosaic_conan::calendar::Ticks;
use mosaic_conan::install::CONTROL_WINDOW_CLASS;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG,
    PostQuitMessage, RegisterClassW, WM_DESTROY, WNDCLASSW, WS_OVERLAPPEDWINDOW,
};

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match args.first().and_then(|arg| arg.to_str()) {
        Some("stub") => {
            let server = args.get(1).ok_or("stub needs the server program")?;
            let status = Command::new(server).arg("server").status()?;
            Ok(ExitCode::from(status.code().unwrap_or(1) as u8))
        }
        Some("server") => serve(),
        Some("idle") => {
            io::stdin().read_to_end(&mut Vec::new())?;
            Ok(ExitCode::SUCCESS)
        }
        _ => Err("usage: conan-standin stub <server-program> | server | idle".into()),
    }
}

/// The server's log, held open as the real one is (others may read it, not rename it).
struct Log {
    file: File,
}

impl Log {
    /// Rotates the last run's log the way the server does, then opens this run's.
    fn open(logs: &Path) -> Result<Log, Box<dyn Error>> {
        fs::create_dir_all(logs)?;
        let current = logs.join("ConanSandbox.log");
        if let Ok(meta) = fs::metadata(&current) {
            let stamp = utc_name(Ticks::from(meta.modified()?));
            fs::rename(&current, logs.join(format!("ConanSandbox-backup-{stamp}.log")))?;
        }
        let file = OpenOptions::new().create_new(true).write(true).share_mode(FILE_SHARE_READ).open(&current)?;
        let mut log = Log { file };
        let stamp = Ticks::now().local()?.log_stamp();
        log.raw(&format!("\u{feff}Log file open, {stamp}"))?;
        // Unreal's per-run crash id, as the real server writes it early in boot.
        let banner = "Session CrashGUID >====================================================";
        log.raw(&format!("LogInit: {banner}"))?;
        log.raw(&format!("         Session CrashGUID >   {}", crash_guid()))?;
        log.raw(&format!("         {banner}"))?;
        Ok(log)
    }

    /// A line with the server's `[YYYY.MM.DD-HH.MM.SS:mmm][frame]` prefix, in UTC.
    fn line(&mut self, text: &str) -> io::Result<()> {
        let now = Ticks::now().to_string();
        let prefix = format!("[{}.{}.{}-{}.{}.{}:{}][  0]", &now[0..4], &now[5..7], &now[8..10], &now[11..13], &now[14..16], &now[17..19], &now[20..23]);
        self.raw(&format!("{prefix}{text}"))
    }

    fn raw(&mut self, text: &str) -> io::Result<()> {
        self.file.write_all(text.as_bytes())?;
        self.file.write_all(b"\r\n")?;
        self.file.flush()
    }
}

/// `UECC-Windows-` and 32 hex digits, unique to this run.
fn crash_guid() -> String {
    format!("UECC-Windows-{:016X}{:016X}", u64::from(std::process::id()), Ticks::now().0)
}

/// `2026.10.25-20.09.11`, the server's backup-name form of a UTC time.
fn utc_name(ticks: Ticks) -> String {
    let at = ticks.to_string();
    format!("{}.{}.{}-{}.{}.{}", &at[0..4], &at[5..7], &at[8..10], &at[11..13], &at[14..16], &at[17..19])
}

fn serve() -> Result<ExitCode, Box<dyn Error>> {
    // <install>\ConanSandbox\Binaries\Win64\<this program>
    let exe = std::env::current_exe()?;
    let install = exe.ancestors().nth(4).ok_or("the stand-in isn't inside an install")?.to_path_buf();
    let saved = install.join("ConanSandbox").join("Saved");
    let mut log = Log::open(&saved.join("Logs"))?;
    let world = saved.join("game_0.db");
    if !world.exists() {
        File::create(&world)?;
    }
    let companions = [suffixed(&world, "-wal"), suffixed(&world, "-shm")];
    for companion in &companions {
        File::create(companion)?;
    }

    let game = UdpSocket::bind("127.0.0.1:0")?;
    let query = UdpSocket::bind("127.0.0.1:0")?;
    let class: Vec<u16> = CONTROL_WINDOW_CLASS.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = "Conan Exiles".encode_utf16().chain(Some(0)).collect();
    // SAFETY: null asks for this program's own module.
    let instance = unsafe { GetModuleHandleW(ptr::null()) };
    let window_class = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: instance,
        lpszClassName: class.as_ptr(),
        ..Default::default()
    };
    // SAFETY: the class name outlives the registration's use in this process.
    if unsafe { RegisterClassW(&window_class) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    // SAFETY: registered class, null-terminated strings, no parent or menu. Never shown.
    let window = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            ptr::null(),
        )
    };
    if window.is_null() {
        return Err(io::Error::last_os_error().into());
    }
    let (game_port, query_port) = (game.local_addr()?.port(), query.local_addr()?.port());
    log.line(&format!(
        "LogNet: Name:GameNetDriver Def:GameNetDriver IpNetDriver_2147480880 IpNetDriver listening on port {game_port}"
    ))?;
    if std::env::var_os("STANDIN_NO_QUERY_PORT").is_none() {
        log.line(&format!(
            "LogServerStats: Startup report. StartupTime=0 Name=StandIn Map=ConanSandbox QueryPort={query_port} Type=2 Region=1 MaxPlayers=1"
        ))?;
    }
    println!("ready {} {game_port} {query_port}", std::process::id());
    io::stdout().flush()?;
    let mut message = MSG::default();
    // SAFETY: a valid MSG out-pointer; GetMessageW returns -1 on error and 0 on WM_QUIT.
    while unsafe { GetMessageW(&mut message, ptr::null_mut(), 0, 0) } > 0 {
        // SAFETY: dispatches the message just retrieved.
        unsafe { DispatchMessageW(&message) };
    }
    // The clean exit sequence.
    log.line("LogExit: Exiting.")?;
    if std::env::var_os("STANDIN_KEEP_WAL").is_none() {
        for companion in &companions {
            fs::remove_file(companion)?;
        }
    }
    let stamp = Ticks::now().local()?.log_stamp();
    log.line(&format!("Log file closed, {stamp}"))?;
    Ok(ExitCode::SUCCESS)
}

fn suffixed(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == WM_DESTROY {
        // SAFETY: called on the window's own thread.
        unsafe { PostQuitMessage(0) };
        return 0;
    }
    // SAFETY: the default handling; for WM_CLOSE it destroys the window.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
