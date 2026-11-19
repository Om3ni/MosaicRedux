//! The charter: keys read from the server's own `ServerSettings.ini`
//! (`ConanSandbox\Saved\Config\WindowsServer`), for the facts the window shows about how to join:
//! the join password and the admin password. Read only, and read when asked; the settings
//! screen's reader and writer, with the config doc's fidelity rules, come with step A7
//! (`conan-config.md`). A file that can't be read is an error, never an empty one (`CLAUDE.md`
//! §4). The values are secrets: never logged, journaled or put in a snapshot (`CLAUDE.md` §8).

use std::fs;
use std::path::PathBuf;

use crate::error::{Code, Error, Result};
use crate::install::Install;

const FILE: [&str; 3] = ["Config", "WindowsServer", "ServerSettings.ini"];
const SECTION: &str = "[ServerSettings]";

/// The server's settings file.
pub fn path(install: &Install) -> PathBuf {
    FILE.iter().fold(install.saved(), |path, part| path.join(part))
}

/// The value of `key` in `[ServerSettings]`; None when the key is absent or empty, which for a
/// password means none is set.
pub fn read(install: &Install, key: &str) -> Result<Option<String>> {
    let path = path(install);
    let text = fs::read_to_string(&path).map_err(|error| Error::file(Code::SettingsUnreadable, "read", &path, &error))?;
    Ok(value(&text, key))
}

fn value(text: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line.eq_ignore_ascii_case(SECTION);
            continue;
        }
        if inside
            && let Some((name, value)) = line.split_once('=')
            && name.trim().eq_ignore_ascii_case(key)
        {
            let value = value.trim();
            return (!value.is_empty()).then(|| value.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE_TEXT: &str = ";METADATA=(Diff=true, UseCommands=true)\r\n[ServerSettings]\r\nAdminPassword=letmein\r\nServerPassword=\r\nMaxNudity=2\r\n[Other]\r\nServerPassword=not this one\r\n";

    #[test]
    fn a_key_is_read_from_its_own_section_and_an_empty_one_is_none() {
        assert_eq!(value(FILE_TEXT, "AdminPassword").as_deref(), Some("letmein"));
        assert_eq!(value(FILE_TEXT, "adminpassword").as_deref(), Some("letmein"), "keys are matched as the server matches them, by name");
        assert_eq!(value(FILE_TEXT, "ServerPassword"), None, "empty: no join password, never the other section's");
        assert_eq!(value(FILE_TEXT, "Missing"), None);
    }

    #[test]
    fn a_file_that_cant_be_read_is_an_error() {
        let root = std::env::temp_dir().join(format!("mosaic-charter-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(r"ConanSandbox\Saved")).expect("layout");
        fs::write(root.join(crate::install::STUB), b"").expect("stub");
        let install = Install::open(&root).expect("install");
        assert_eq!(read(&install, "AdminPassword").expect_err("no file").code(), Code::SettingsUnreadable);
        let _ = fs::remove_dir_all(&root);
    }
}
