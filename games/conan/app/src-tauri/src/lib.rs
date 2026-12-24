//! The Conan window's shell (`gui-plumbing.md` §4): a relay between the window and the install's
//! Overwatch, and nothing more. It finds the installs the Overwatches keep records for (`roster`),
//! starts an Overwatch when none answers (`summons`), carries requests and events between the
//! window and the Overwatch's pipe (`courier`), asks the person for a folder or a file
//! (`picker`), and opens a mod's Workshop page in their own browser (`signpost`). No rule about
//! the server lives here, and closing the window affects nothing but the window (`CLAUDE.md` §3).

mod courier;
mod picker;
mod roster;
mod signpost;
mod summons;

/// Runs the window until it's closed.
pub fn run() -> tauri::Result<()> {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(courier::Courier::default())
        .invoke_handler(tauri::generate_handler![roster::installs, roster::add_install, roster::new_install, picker::pick_file, signpost::open_workshop_page, signpost::show_mod_file, signpost::show_place, courier::watch, courier::call])
        .run(tauri::generate_context!())
}
