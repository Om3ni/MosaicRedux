//! The charter: keys read from the server's own inis (`ConanSandbox\Saved\Config\WindowsServer`),
//! for the facts the window shows about how to join: the join password and the admin password.
//! Read only, and read when asked; the settings screen's reader and writer, with the config doc's
//! fidelity rules, come with step A7 (`conan-config.md`). A file that can't be read is an error,
//! never an empty one (`CLAUDE.md` §4). The values are secrets: never logged, journaled or put in
//! a snapshot (`CLAUDE.md` §8).

use std::fs;
use std::path::PathBuf;

use crate::error::{Code, Error, Result};
use crate::install::Install;

/// Where one key lives: its file under `Config\WindowsServer`, its section, its name.
#[derive(Debug, Clone, Copy)]
pub struct Key {
    pub file: &'static str,
    pub section: &'static str,
    pub name: &'static str,
}

/// The join password: `Engine.ini`, `[OnlineSubsystem]`. The original app read it there, and the
/// main install keeps its value there while `ServerSettings.ini` holds an empty `ServerPassword=`
/// (`docs/evidence/conan-server-stats-2026-11-19.md` §6). Which wins when both hold a value is
/// *verify*.
pub const JOIN_PASSWORD: Key = Key { file: "Engine.ini", section: "[OnlineSubsystem]", name: "ServerPassword" };
/// The admin password: `ServerSettings.ini`, `[ServerSettings]`.
pub const ADMIN_PASSWORD: Key = Key { file: "ServerSettings.ini", section: "[ServerSettings]", name: "AdminPassword" };

/// The ini that holds `key`.
pub fn path(install: &Install, key: Key) -> PathBuf {
    install.saved().join("Config").join("WindowsServer").join(key.file)
}

/// The value of `key`; None when it's absent or empty, which for a password means none is set.
pub fn read(install: &Install, key: Key) -> Result<Option<String>> {
    let path = path(install, key);
    let text = fs::read_to_string(&path).map_err(|error| Error::file(Code::SettingsUnreadable, "read", &path, &error))?;
    Ok(value(&text, key))
}

fn value(text: &str, key: Key) -> Option<String> {
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line.eq_ignore_ascii_case(key.section);
            continue;
        }
        if inside
            && let Some((name, value)) = line.split_once('=')
            && name.trim().eq_ignore_ascii_case(key.name)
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

    const SETTINGS: &str = ";METADATA=(Diff=true, UseCommands=true)\r\n[ServerSettings]\r\nAdminPassword=letmein\r\nServerPassword=\r\nMaxNudity=2\r\n[Other]\r\nAdminPassword=not this one\r\n";
    const ENGINE: &str = "[OnlineSubsystem]\r\nServerName=Test\r\nServerPassword=opensesame\r\n[Core.System]\r\nPaths=x\r\n";

    #[test]
    fn a_key_is_read_from_its_own_section_and_an_empty_one_is_none() {
        assert_eq!(value(SETTINGS, ADMIN_PASSWORD).as_deref(), Some("letmein"));
        let lower = Key { name: "adminpassword", ..ADMIN_PASSWORD };
        assert_eq!(value(SETTINGS, lower).as_deref(), Some("letmein"), "keys are matched as the server matches them, by name");
        let missing = Key { name: "Missing", ..ADMIN_PASSWORD };
        assert_eq!(value(SETTINGS, missing), None);
        let other = Key { section: "[Other]", ..ADMIN_PASSWORD };
        assert_eq!(value(SETTINGS, other).as_deref(), Some("not this one"), "each section is its own");
    }

    #[test]
    fn the_join_password_is_engine_ini_s_not_server_settings_empty_one() {
        assert_eq!(value(ENGINE, JOIN_PASSWORD).as_deref(), Some("opensesame"));
        assert_eq!(value(SETTINGS, JOIN_PASSWORD), None, "ServerSettings.ini's ServerPassword= is never read as the join password");
    }

    #[test]
    fn a_file_that_cant_be_read_is_an_error() {
        let root = std::env::temp_dir().join(format!("mosaic-charter-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(r"ConanSandbox\Saved")).expect("layout");
        fs::write(root.join(crate::install::STUB), b"").expect("stub");
        let install = Install::open(&root).expect("install");
        assert_eq!(read(&install, ADMIN_PASSWORD).expect_err("no file").code(), Code::SettingsUnreadable);
        assert_eq!(read(&install, JOIN_PASSWORD).expect_err("no file").code(), Code::SettingsUnreadable);
        let _ = fs::remove_dir_all(&root);
    }
}
