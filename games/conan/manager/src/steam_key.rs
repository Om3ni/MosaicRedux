//! The user's own Steam Web API key, for searching the Workshop (`conan-mods.md`, amendment of
//! 2026-11-20: the Workshop is searched through Steam's Web API). A secret (`CLAUDE.md` §8): kept
//! in the install's data folder, under the user's profile, and never logged, journaled, put in a
//! snapshot or sent anywhere but Steam's API. A key file that exists but can't be read is an
//! error, never "no key".

use std::fs;
use std::io::ErrorKind;

use crate::error::{Code, Error, Result};
use crate::os::file;
use crate::quarters::Quarters;

const FILE: &str = "steam-web-api-key";

/// A key as Steam issues them: 32 hexadecimal characters.
pub fn valid(key: &str) -> bool {
    key.len() == 32 && key.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The key, if one is kept.
pub fn read(quarters: &Quarters) -> Result<Option<String>> {
    let path = quarters.path(FILE);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(Error::file(Code::DataFolder, "read", &path, &error)),
    };
    let key = text.trim();
    if valid(key) { Ok(Some(key.to_string())) } else { Err(Error::new(Code::DataFolder, format!("{} doesn't hold a Steam Web API key", path.display()))) }
}

/// Keeps the key, replacing any before it. A key not shaped as Steam's is refused.
pub fn keep(quarters: &Quarters, key: &str) -> Result<()> {
    let key = key.trim();
    if !valid(key) {
        return Err(Error::new(Code::Usage, "A Steam Web API key is 32 letters and numbers (0–9, A–F)"));
    }
    file::replace(&quarters.path(FILE), key.as_bytes()).map_err(|error| Error::new(Code::DataFolder, error.to_string()))
}

/// Forgets the key; one already gone is forgotten. Answers whether a key is kept now: never.
pub fn forget(quarters: &Quarters) -> Result<bool> {
    quarters.remove(FILE).map(|()| false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_kept_read_and_forgotten_and_a_malformed_one_is_refused() {
        let (root, quarters) = Quarters::scratch("steam-key");
        assert_eq!(read(&quarters).expect("none"), None);
        let key = "0123456789abcdef0123456789ABCDEF";
        keep(&quarters, &format!(" {key}\n")).expect("keep");
        assert_eq!(read(&quarters).expect("read").as_deref(), Some(key));
        assert_eq!(keep(&quarters, "short").expect_err("refused").code(), Code::Usage);
        assert_eq!(keep(&quarters, &"g".repeat(32)).expect_err("not hex").code(), Code::Usage);
        fs::write(quarters.path(FILE), b"garbage").expect("plant");
        assert_eq!(read(&quarters).expect_err("broken").code(), Code::DataFolder, "never read as no key");
        forget(&quarters).expect("forget");
        forget(&quarters).expect("forget again");
        assert_eq!(read(&quarters).expect("gone"), None);
        fs::remove_dir_all(root).expect("clean up");
    }
}
