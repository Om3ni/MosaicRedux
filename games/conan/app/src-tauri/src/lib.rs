//! The Conan window's shell (`gui-plumbing.md` §4): a relay between the window and the install's
//! manager, and nothing more. It finds the installs the managers keep records for (`roster`),
//! starts a manager when none answers (`summons`), and carries requests and events between the
//! window and the manager's pipe (`courier`). No rule about the server lives here, and closing
//! the window affects nothing but the window (`CLAUDE.md` §3).

mod courier;
mod roster;
mod summons;

/// Runs the window until it's closed.
pub fn run() -> tauri::Result<()> {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(courier::Courier::default())
        .invoke_handler(tauri::generate_handler![roster::installs, roster::add_install, courier::watch, courier::call])
        .run(tauri::generate_context!())
}
