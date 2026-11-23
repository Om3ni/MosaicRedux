//! Test fixture only, never shipped: stands in for Conan's stub and server, so the
//! Overwatch's tests observe real processes without a real server.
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
//!                                         window gets WM_CLOSE. While the window lives it
//!                                         writes a byte to `Saved\standin-heartbeat` every
//!                                         250 ms, so it's never still the way a stalled
//!                                         server is: a real one's game loop never idles to
//!                                         zero. WM_CLOSE is answered as the real server
//!                                         answers it: `Engine exit requested` in the log,
//!                                         then the window goes. Then it exits cleanly:
//!                                         `LogExit: Exiting.`, `Log file closed`, the `-wal`
//!                                         and `-shm` removed, exit code 0.
//!   conan-standin idle                    runs until its stdin closes
//!   ConanSandboxServer.exe -Port=<n> -QueryPort=<n>
//!                                         as an Overwatch starts the real stub: by its own name,
//!                                         with Conan's arguments. It starts the server beside
//!                                         it as the real stub does (`ConanSandbox`, then the
//!                                         arguments), waits, and exits with its code; the
//!                                         server binds and announces the ports it was given
//!
//! Variations, by environment variable (inherited from the stub):
//!   STANDIN_RCON_PORT=<n>      also listen for RCON on TCP 127.0.0.1:n from boot, as the real
//!                              server does (`docs/evidence/conan-rcon-2026-11-22.md`): Source
//!                              RCON, the password in STANDIN_RCON_PASSWORD, each answer carrying
//!                              the id of the request before it, `ListPlayers`, `broadcast` and
//!                              a short `help` answered as observed, anything else as
//!                              `Unknown command`
//!   STANDIN_KEEP_WAL=1         leave `-wal`/`-shm` behind at the clean exit
//!   STANDIN_NO_QUERY_PORT=1    never announce the query port, so it never looks ready
//!   STANDIN_NO_WINDOW=1        never open the control window; idle, using no CPU, until
//!                              ended from outside
//!   STANDIN_IGNORE_CLOSE=1     keep the window when WM_CLOSE arrives, as a hung server would,
//!                              and log nothing
//!   STANDIN_WINDOW_LINGERS=1   take WM_CLOSE (`Engine exit requested` in the log) but keep
//!                              the window until `Saved\standin-release` exists, then go on
//!                              as usual: the server Mosaic started on 2026-11-08, which kept
//!                              its window for 65 s (`docs/evidence/conan-start-2026-11-08.md`,
//!                              finding 6)
//!   STANDIN_TEARDOWN_MS=<n>    after the window goes, spend n ms at one busy core with no
//!                              I/O and no log line before the clean exit: the long silent
//!                              teardown (`docs/evidence/conan-official-launcher-shutdown.md`)
//!   STANDIN_HANG_ON_CLOSE=1    after the window goes, stop doing anything at all: no CPU,
//!                              no I/O, never exits
//!   STANDIN_DIE_ON_CLOSE=<n>   after the window goes, exit at once with code n: no
//!                              `Log file closed`, `-wal`/`-shm` left behind
//!   STANDIN_TWO_WINDOWS=1      open two control windows, so an Overwatch can't choose one to
//!                              post its stop to: every post fails
//!   STANDIN_BOOT_MS=<n>        announce the ports only n ms after the window opens: a
//!                              boot, while the window's heartbeat goes on
//!   STANDIN_FAIL_BOOT_MS=<n>   never announce the ports; exit with code 3, n ms after the
//!                              window opens: a server that dies while booting
//!   STANDIN_STUB_EXIT=<n>      as a stub started by its own name: exit at once with code n,
//!                              starting no server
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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use conan_dlo::assay;
use conan_dlo::calendar::Ticks;
use conan_dlo::install::{CONTROL_WINDOW_CLASS, SERVER, STUB};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, MSG,
    PostQuitMessage, RegisterClassW, SetTimer, WM_CLOSE, WM_DESTROY, WM_TIMER, WNDCLASSW, WS_OVERLAPPEDWINDOW,
};

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match args.first().and_then(|arg| arg.to_str()) {
        Some("stub") => {
            let server = args.get(1).ok_or("stub needs the server program")?;
            let status = Command::new(server).arg("server").status()?;
            Ok(ExitCode::from(status.code().unwrap_or(1) as u8))
        }
        Some("server") => serve(Asked::default()),
        Some("idle") => {
            io::stdin().read_to_end(&mut Vec::new())?;
            Ok(ExitCode::SUCCESS)
        }
        // As an Overwatch starts it: by its own name, with Conan's arguments.
        _ => as_launched(&args),
    }
}

/// The ports a run was asked to bind; 0 lets Windows choose, as the stage's own runs do.
#[derive(Debug, Default, Clone, Copy)]
struct Asked {
    game: u16,
    query: u16,
}

/// The stand-in started the way an Overwatch starts a server: the stub by its own name, with
/// `-Port=` and `-QueryPort=`, which it passes on to its server as the real stub does, after
/// `ConanSandbox`.
fn as_launched(args: &[OsString]) -> Result<ExitCode, Box<dyn Error>> {
    let exe = std::env::current_exe()?;
    let name = exe.file_name().ok_or("the stand-in has no file name")?;
    if name.eq_ignore_ascii_case(STUB) {
        if let Some(code) = number("STANDIN_STUB_EXIT") {
            return Ok(ExitCode::from(code as u8));
        }
        let folder = exe.parent().ok_or("the stub has no folder")?;
        let server = folder.join("ConanSandbox").join("Binaries").join("Win64").join(SERVER);
        let status = Command::new(server).arg("ConanSandbox").args(args).status()?;
        return Ok(ExitCode::from(status.code().unwrap_or(1) as u8));
    }
    if name.eq_ignore_ascii_case(SERVER) {
        let mut asked = Asked::default();
        for arg in args.iter().filter_map(|arg| arg.to_str()) {
            if let Some(port) = arg.strip_prefix("-Port=") {
                asked.game = port.parse()?;
            }
            if let Some(port) = arg.strip_prefix("-QueryPort=") {
                asked.query = port.parse()?;
            }
        }
        return serve(asked);
    }
    Err("usage: conan-standin stub <server-program> | server | idle, or as ConanSandboxServer.exe -Port=<n> -QueryPort=<n>".into())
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

fn serve(asked: Asked) -> Result<ExitCode, Box<dyn Error>> {
    // <install>\ConanSandbox\Binaries\Win64\<this program>
    let exe = std::env::current_exe()?;
    let install = exe.ancestors().nth(4).ok_or("the stand-in isn't inside an install")?.to_path_buf();
    let saved = install.join("ConanSandbox").join("Saved");
    let mut log = Log::open(&saved.join("Logs"))?;
    let world = saved.join("game_0.db");
    if !world.exists() {
        File::create(&world)?;
    }
    let companions = assay::companions(&world);
    for companion in &companions {
        File::create(companion)?;
    }

    let game = UdpSocket::bind(("127.0.0.1", asked.game))?;
    let query = UdpSocket::bind(("127.0.0.1", asked.query))?;
    let (game_port, query_port) = (game.local_addr()?.port(), query.local_addr()?.port());
    if variation("STANDIN_NO_WINDOW") {
        announce(&mut log, game_port, query_port)?;
        idle_forever();
    }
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
    let create = || {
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
        if window.is_null() { Err(io::Error::last_os_error()) } else { Ok(window) }
    };
    let window = create()?;
    if variation("STANDIN_TWO_WINDOWS") {
        create()?;
    }
    SAVED.get_or_init(|| saved.clone());
    // SAFETY: the window was just created on this thread; no timer callback, so WM_TIMER is
    // dispatched to `procedure`.
    if unsafe { SetTimer(window, 1, HEARTBEAT_MS, None) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    if let Some(port) = number("STANDIN_RCON_PORT") {
        let password = std::env::var("STANDIN_RCON_PASSWORD").unwrap_or_default();
        let listener = std::net::TcpListener::bind(("127.0.0.1", u16::try_from(port)?))?;
        std::thread::spawn(move || rcon_listen(&listener, &password));
    }
    // The boot: ready at once, after STANDIN_BOOT_MS, or never, dying after STANDIN_FAIL_BOOT_MS.
    // Either wait runs on its own thread, so the window's heartbeat goes on meanwhile.
    let log = Arc::new(Mutex::new(log));
    LOG.get_or_init(|| Arc::clone(&log));
    if let Some(ms) = number("STANDIN_FAIL_BOOT_MS") {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(u64::from(ms)));
            std::process::exit(3);
        });
    } else if let Some(ms) = number("STANDIN_BOOT_MS") {
        let log = Arc::clone(&log);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(u64::from(ms)));
            if let Ok(mut log) = log.lock() {
                let _ = announce(&mut log, game_port, query_port);
            }
        });
    } else {
        announce(&mut *held(&log)?, game_port, query_port)?;
    }
    let mut message = MSG::default();
    // SAFETY: a valid MSG out-pointer; GetMessageW returns -1 on error and 0 on WM_QUIT.
    while unsafe { GetMessageW(&mut message, ptr::null_mut(), 0, 0) } > 0 {
        // SAFETY: dispatches the message just retrieved.
        unsafe { DispatchMessageW(&message) };
    }
    if variation("STANDIN_HANG_ON_CLOSE") {
        idle_forever();
    }
    if let Some(code) = number("STANDIN_DIE_ON_CLOSE") {
        std::process::exit(code as i32);
    }
    if let Some(ms) = number("STANDIN_TEARDOWN_MS") {
        let until = Instant::now() + Duration::from_millis(u64::from(ms));
        while Instant::now() < until {
            std::hint::spin_loop();
        }
    }
    // The clean exit sequence.
    let mut log = held(&log)?;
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

/// The log, shared with the boot's thread.
fn held(log: &Mutex<Log>) -> Result<MutexGuard<'_, Log>, Box<dyn Error>> {
    log.lock().map_err(|_| "the log's lock was poisoned".into())
}

/// Writes the ports to the log, as the real server does, and tells the stage it's ready.
fn announce(log: &mut Log, game_port: u16, query_port: u16) -> Result<(), Box<dyn Error>> {
    log.line(&format!(
        "LogNet: Name:GameNetDriver Def:GameNetDriver IpNetDriver_2147480880 IpNetDriver listening on port {game_port}"
    ))?;
    if !variation("STANDIN_NO_QUERY_PORT") {
        log.line(&format!(
            "LogServerStats: Startup report. StartupTime=0 Name=StandIn Map=ConanSandbox QueryPort={query_port} Type=2 Region=1 MaxPlayers=1"
        ))?;
    }
    println!("ready {} {game_port} {query_port}", std::process::id());
    io::stdout().flush()?;
    Ok(())
}

/// Does nothing, using no CPU and no I/O, until something ends the process.
fn idle_forever() -> ! {
    loop {
        std::thread::park();
    }
}

fn variation(name: &str) -> bool {
    std::env::var_os(name).is_some()
}

fn number(name: &str) -> Option<u32> {
    std::env::var(name).ok()?.parse().ok()
}

/// The install's `Saved` folder, where the heartbeat goes and the release is looked for; set
/// once the window exists.
static SAVED: OnceLock<PathBuf> = OnceLock::new();
/// The log, for the window procedure to answer WM_CLOSE in.
static LOG: OnceLock<Arc<Mutex<Log>>> = OnceLock::new();
/// WM_CLOSE has been taken, and the window is kept until the release (STANDIN_WINDOW_LINGERS).
static LINGERING: AtomicBool = AtomicBool::new(false);
const HEARTBEAT_MS: u32 = 250;
/// Exit code when the stand-in can't write the line an Overwatch will look for.
const LOG_UNWRITABLE: i32 = 4;

/// One byte of I/O: progress an Overwatch can see. A failed write only skips a beat.
fn beat() {
    if let Some(saved) = SAVED.get()
        && let Ok(mut file) = OpenOptions::new().create(true).append(true).open(saved.join("standin-heartbeat"))
    {
        let _ = file.write_all(b".");
    }
}

/// The server's answer to WM_CLOSE, in its log (`docs/evidence/conan-start-2026-11-08.md` §2).
/// A stand-in that can't write it exits at once, so no test reads its silence as a fact.
fn exit_requested() {
    let written = LOG.get().is_some_and(|log| {
        log.lock().is_ok_and(|mut log| log.line("LogCore: Engine exit requested (reason: Win RequestExit)").is_ok())
    });
    if !written {
        std::process::exit(LOG_UNWRITABLE);
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == WM_CLOSE && variation("STANDIN_IGNORE_CLOSE") {
        return 0;
    }
    if message == WM_CLOSE {
        exit_requested();
        if variation("STANDIN_WINDOW_LINGERS") {
            LINGERING.store(true, Ordering::SeqCst);
            return 0;
        }
    }
    if message == WM_TIMER {
        beat();
        if LINGERING.load(Ordering::SeqCst) && SAVED.get().is_some_and(|saved| saved.join("standin-release").exists()) {
            LINGERING.store(false, Ordering::SeqCst);
            // SAFETY: the window this procedure serves, on its own thread.
            unsafe { DestroyWindow(window) };
        }
        return 0;
    }
    if message == WM_DESTROY {
        // SAFETY: called on the window's own thread.
        unsafe { PostQuitMessage(0) };
        return 0;
    }
    // SAFETY: the default handling; for WM_CLOSE it destroys the window.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// RCON as the real server answers it (`docs/evidence/conan-rcon-2026-11-22.md` findings 3, 5, 7
/// and 10): one thread per client, a held connection, and each answer's id the id of the request
/// before it.
fn rcon_listen(listener: &std::net::TcpListener, password: &str) {
    for client in listener.incoming().flatten() {
        let password = password.to_string();
        std::thread::spawn(move || rcon_serve(client, &password));
    }
}

fn rcon_serve(mut client: std::net::TcpStream, password: &str) {
    let mut before = 0;
    let mut authenticated = false;
    loop {
        let mut size = [0u8; 4];
        if client.read_exact(&mut size).is_err() {
            return;
        }
        let Ok(size) = usize::try_from(i32::from_le_bytes(size)) else { return };
        if !(10..=4096).contains(&size) {
            return;
        }
        let mut rest = vec![0u8; size];
        if client.read_exact(&mut rest).is_err() {
            return;
        }
        let id = i32::from_le_bytes([rest[0], rest[1], rest[2], rest[3]]);
        let kind = i32::from_le_bytes([rest[4], rest[5], rest[6], rest[7]]);
        let body = String::from_utf8_lossy(&rest[8..size - 2]).into_owned();
        let (answer_id, answer, close) = if kind == 3 {
            if body == password {
                authenticated = true;
                (0, "Authenticated.".to_string(), false)
            } else {
                (-1, "Authentication failed.".to_string(), true)
            }
        } else if !authenticated {
            return;
        } else if body.eq_ignore_ascii_case("listplayers") {
            (before, "Idx | Char name | Player name | User ID | Platform ID | Platform Name
".to_string(), false)
        } else if body.eq_ignore_ascii_case("help") {
            (before, "Commands:
	ListPlayers
		Usage: listplayers
	Shutdown
		Usage: shutdown
	sql
		Usage: sql <query>.
	broadcast
		Usage: broadcast <message>
".to_string(), false)
        } else if body.to_ascii_lowercase().starts_with("broadcast ") {
            (before, "Message has been broadcast.".to_string(), false)
        } else {
            (before, format!("Unknown command: {body}"), false)
        };
        before = id;
        let Some(packet) = conan_dlo::rcon::packet(answer_id, 2, &answer) else { return };
        if client.write_all(&packet).is_err() || close {
            return;
        }
    }
}
