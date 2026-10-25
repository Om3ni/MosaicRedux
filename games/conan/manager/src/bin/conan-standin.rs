//! Test fixture only, never shipped: stands in for Conan's stub and server, so the
//! manager's tests observe real processes without a real server.
//!
//!   conan-standin stub <server-program>   starts <server-program> as the server and exits
//!                                         with its exit code, as the real stub does
//!   conan-standin server                  opens a hidden window of the Conan control-window
//!                                         class, binds two UDP ports on 127.0.0.1, prints
//!                                         "ready <pid> <port> <port>", and runs until the
//!                                         window gets WM_CLOSE
//!   conan-standin idle                    runs until its stdin closes

use std::error::Error;
use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::net::UdpSocket;
use std::process::{Command, ExitCode};
use std::ptr;

use mosaic_conan::install::CONTROL_WINDOW_CLASS;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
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

fn serve() -> Result<ExitCode, Box<dyn Error>> {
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
    println!("ready {} {} {}", std::process::id(), game.local_addr()?.port(), query.local_addr()?.port());
    io::stdout().flush()?;
    let mut message = MSG::default();
    // SAFETY: a valid MSG out-pointer; GetMessageW returns -1 on error and 0 on WM_QUIT.
    while unsafe { GetMessageW(&mut message, ptr::null_mut(), 0, 0) } > 0 {
        // SAFETY: dispatches the message just retrieved.
        unsafe { DispatchMessageW(&message) };
    }
    Ok(ExitCode::SUCCESS)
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
