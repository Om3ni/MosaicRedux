//! The signpost: a mod's Workshop page opened in the person's own web browser, a separate program
//! (`conan-mods.md`, amendment of 2026-11-21, item 2), and a mod's file shown in its folder in
//! Explorer (the user, 2026-11-21). The window sends only an item's id or a line's path; the
//! address is built here from the id's digits, and a path is shown only when it's an existing
//! `.pak` file. And one of the Setup box's places shown in its folder (user, 2026-12-24): the window
//! sends the install's id and the place's name only; the path is charted here by the Overwatch's
//! own `bearings`, so no path from the window is ever opened. Nothing is run from any of them: Windows' shell hands the address to the default browser
//! and the folder to Explorer (`conan_dlo::os::shell`).

use std::path::Path;

use mosaic_core::conduit::Error as WireError;

/// A Workshop item's page, for an id of digits only.
pub fn page(id: &str) -> Option<String> {
    (!id.is_empty() && id.len() <= 20 && id.bytes().all(|byte| byte.is_ascii_digit())).then(|| format!("https://steamcommunity.com/sharedfiles/filedetails/?id={id}"))
}

/// Opens the item's page in the default browser.
#[tauri::command]
pub fn open_workshop_page(id: String) -> Result<(), WireError> {
    let address = page(&id).ok_or_else(|| WireError::new(code::NOT_A_WORKSHOP_ID, "That isn't a Workshop item's id"))?;
    conan_dlo::os::shell::open_address(&address).map_err(|error| WireError::new(code::BROWSER_UNAVAILABLE, format!("The browser couldn't be opened: {}", error.message())))
}

/// Whether `path` may be shown in its folder: an absolute path to a `.pak` that exists as a file.
fn showable(path: &Path) -> bool {
    path.is_absolute() && path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("pak")) && path.is_file()
}

/// Shows a mod's `.pak` in its folder, selected.
#[tauri::command]
pub fn show_mod_file(path: String) -> Result<(), WireError> {
    let file = Path::new(&path);
    if !showable(file) {
        return Err(WireError::new(code::NOT_A_MOD_FILE, "That isn't a .pak file that exists, so its folder isn't opened").with("path", &path));
    }
    conan_dlo::os::shell::show_in_folder(file).map_err(|error| WireError::new(code::EXPLORER_UNAVAILABLE, format!("Its folder couldn't be opened: {}", error.message())))
}

/// Where Explorer goes for a place: the place itself, selected in its folder, when it's there;
/// else the nearest folder above it that is, selected in its own. None when nothing on the way is.
fn nearest_shown(path: &Path) -> Option<&Path> {
    path.ancestors().find(|step| step.is_absolute() && step.exists() && step.parent().is_some())
}

/// Shows one of the Setup box's places in Explorer, by the install and the place's name.
#[tauri::command]
pub fn show_place(install: String, place: String) -> Result<(), WireError> {
    let opened = crate::roster::find(&install)?;
    let quarters = conan_dlo::quarters::Quarters::open(&opened).map_err(|error| error.wire().clone())?;
    let chart = conan_dlo::bearings::chart(&opened, &quarters);
    let bearing = chart.iter().find(|bearing| bearing.name == place).ok_or_else(|| WireError::new(code::NOT_A_PLACE, "The Setup box has no place by that name").with("place", &place))?;
    let shown = nearest_shown(&bearing.path).ok_or_else(|| WireError::new(code::NOT_A_PLACE, "Nothing on the way to that place exists").with("path", bearing.path.display()))?;
    conan_dlo::os::shell::show_in_folder(shown).map_err(|error| WireError::new(code::EXPLORER_UNAVAILABLE, format!("Its folder couldn't be opened: {}", error.message())))
}

mod code {
    pub const NOT_A_WORKSHOP_ID: &str = "not_a_workshop_id";
    pub const BROWSER_UNAVAILABLE: &str = "browser_unavailable";
    pub const NOT_A_MOD_FILE: &str = "not_a_mod_file";
    pub const EXPLORER_UNAVAILABLE: &str = "explorer_unavailable";
    pub const NOT_A_PLACE: &str = "not_a_place";
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn only_a_workshop_item_s_own_page_is_ever_built() {
        assert_eq!(super::page("864199675").as_deref(), Some("https://steamcommunity.com/sharedfiles/filedetails/?id=864199675"));
        assert_eq!(super::page("86419&x=1"), None);
        assert_eq!(super::page("https://evil.example"), None);
        assert_eq!(super::page(""), None);
    }

    #[test]
    fn a_missing_place_is_shown_by_the_nearest_folder_above_it_that_exists() {
        let folder = std::env::temp_dir().join(format!("mosaic-signpost-place-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        let world = folder.join("game_0.db");
        assert_eq!(super::nearest_shown(&world.join("not").join("here")), Some(folder.as_path()));
        std::fs::write(&world, b"").expect("world");
        assert_eq!(super::nearest_shown(&world), Some(world.as_path()), "a place that's there is itself selected");
        std::fs::remove_dir_all(folder).expect("clean up");
    }

    #[test]
    fn only_an_existing_pak_is_shown_in_its_folder() {
        let folder = std::env::temp_dir().join(format!("mosaic-signpost-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        let pak = folder.join("Mod.pak");
        std::fs::write(&pak, b"pak").expect("pak");
        let exe = folder.join("Mod.exe");
        std::fs::write(&exe, b"MZ").expect("exe");
        assert!(super::showable(&pak));
        assert!(!super::showable(&exe), "never anything but a .pak");
        assert!(!super::showable(&folder.join("Gone.pak")), "never a file that isn't there");
        assert!(!super::showable(Path::new(r"Mods\Mod.pak")), "never a relative path");
        assert!(!super::showable(&folder), "never a folder");
        std::fs::remove_dir_all(folder).expect("clean up");
    }
}
