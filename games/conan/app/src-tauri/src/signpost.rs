//! The signpost: a mod's Workshop page opened in the person's own web browser, a separate
//! program (`conan-mods.md`, amendment of 2026-11-21, item 2). The window sends only the item's
//! id; the address is built here from its digits, and nothing else is ever opened. Windows'
//! own `explorer.exe` hands the address to the default browser.

use std::process::Command;

use mosaic_core::conduit::Error as WireError;

/// A Workshop item's page, for an id of digits only.
pub fn page(id: &str) -> Option<String> {
    (!id.is_empty() && id.len() <= 20 && id.bytes().all(|byte| byte.is_ascii_digit())).then(|| format!("https://steamcommunity.com/sharedfiles/filedetails/?id={id}"))
}

/// Opens the item's page in the default browser.
#[tauri::command]
pub fn open_workshop_page(id: String) -> Result<(), WireError> {
    let address = page(&id).ok_or_else(|| WireError::new(code::NOT_A_WORKSHOP_ID, "That isn't a Workshop item's id"))?;
    let root = std::env::var_os("SystemRoot").ok_or_else(|| WireError::new(code::BROWSER_UNAVAILABLE, "SystemRoot isn't set, so the browser can't be opened"))?;
    let explorer = std::path::Path::new(&root).join("explorer.exe");
    // explorer.exe answers at once and leaves the page to the browser; its exit code says nothing
    // about the page, so only a failure to run it is reported.
    Command::new(explorer)
        .arg(&address)
        .spawn()
        .map(|_| ())
        .map_err(|error| WireError::new(code::BROWSER_UNAVAILABLE, format!("The browser couldn't be opened: {error}")))
}

mod code {
    pub const NOT_A_WORKSHOP_ID: &str = "not_a_workshop_id";
    pub const BROWSER_UNAVAILABLE: &str = "browser_unavailable";
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_a_workshop_item_s_own_page_is_ever_built() {
        assert_eq!(super::page("864199675").as_deref(), Some("https://steamcommunity.com/sharedfiles/filedetails/?id=864199675"));
        assert_eq!(super::page("86419&x=1"), None);
        assert_eq!(super::page("https://evil.example"), None);
        assert_eq!(super::page(""), None);
    }
}
