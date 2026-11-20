// No console window of its own, in any build (user, 2026-11-20): the window says what it
// has to say in the window, and the Overwatch keeps its own records.
#![windows_subsystem = "windows"]

fn main() {
    if let Err(error) = mosaic_conan_app::run() {
        eprintln!("The Conan window couldn't run: {error}");
        std::process::exit(1);
    }
}
