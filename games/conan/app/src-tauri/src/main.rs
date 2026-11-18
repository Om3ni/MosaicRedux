// A release build has no console window of its own.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(error) = mosaic_conan_app::run() {
        eprintln!("The Conan window couldn't run: {error}");
        std::process::exit(1);
    }
}
