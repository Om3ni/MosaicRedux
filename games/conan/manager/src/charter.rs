//! The charter: keys read from the server's own inis (`ConanSandbox\Saved\Config\WindowsServer`),
//! for the facts the window shows about how to join: the join password and the admin password.
//! Read when asked. Written only for the RCON switch and password (step A6, `conan-rcon.md`
//! decision 2), one key at a time, while the server is Stopped, keeping every other byte; the
//! settings screen's writer, with the config doc's whole fidelity rules, comes with step A7
//! (`conan-config.md`). A file that can't be read is an error,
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
/// Home's Essentials (`conan-config.md`, A7 opening of 2026-11-19; `docs/evidence/conan-essentials-2026-11-19.md`).
pub const SERVER_NAME: Key = Key { file: "Engine.ini", section: "[OnlineSubsystem]", name: "ServerName" };
pub const REGION: Key = Key { file: "ServerSettings.ini", section: "[ServerSettings]", name: "serverRegion" };
pub const PVP: Key = Key { file: "ServerSettings.ini", section: "[ServerSettings]", name: "PVPEnabled" };
/// `ServerSettings.ini`'s own `ServerPassword`, never written: only read, to warn when it holds a
/// second join password (A7 opening of 2026-11-22, item 6).
pub const SECOND_JOIN_PASSWORD: Key = Key { file: "ServerSettings.ini", section: "[ServerSettings]", name: "ServerPassword" };
/// RCON's switch, port and password: `Game.ini`, `[RconPlugin]` (`docs/evidence/conan-essentials-2026-11-19.md`
/// row 10; `docs/evidence/conan-rcon-2026-11-22.md`).
pub const RCON_ENABLED: Key = Key { file: "Game.ini", section: "[RconPlugin]", name: "RconEnabled" };
pub const RCON_PORT: Key = Key { file: "Game.ini", section: "[RconPlugin]", name: "RconPort" };
pub const RCON_PASSWORD: Key = Key { file: "Game.ini", section: "[RconPlugin]", name: "RconPassword" };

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

/// Sets `key` to `value`, keeping every other line, the file's line ending and its first line
/// as they are (`docs/evidence/conan-config-writes.md` row 4). A key missing from its section is
/// added at the section's end; a missing section is added at the file's end. The file must exist
/// and be read first: a file that can't be read is never written as if empty (`CLAUDE.md` §4).
/// The caller makes sure the server isn't running (`CLAUDE.md` §4).
pub fn write(install: &Install, key: Key, value: &str) -> Result<()> {
    let path = path(install, key);
    let text = fs::read_to_string(&path).map_err(|error| Error::file(Code::SettingsUnreadable, "read", &path, &error))?;
    crate::os::file::replace(&path, with_value(&text, key, value).as_bytes())
}

/// `text` with `key` set to `value`.
fn with_value(text: &str, key: Key, value: &str) -> String {
    let ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split(ending).map(str::to_string).collect();
    let trailing = lines.last().is_some_and(String::is_empty);
    if trailing {
        lines.pop();
    }
    let set = format!("{}={value}", key.name);
    let section = lines.iter().position(|line| line.trim().eq_ignore_ascii_case(key.section));
    match section {
        None => {
            lines.push(key.section.to_string());
            lines.push(set);
        }
        Some(start) => {
            let end = lines.iter().skip(start + 1).position(|line| line.trim_start().starts_with('[')).map_or(lines.len(), |at| start + 1 + at);
            let found = (start + 1..end).find(|&at| lines[at].split_once('=').is_some_and(|(name, _)| name.trim().eq_ignore_ascii_case(key.name)));
            match found {
                Some(at) => lines[at] = set,
                None => lines.insert(end, set),
            }
        }
    }
    let mut out = lines.join(ending);
    if trailing {
        out.push_str(ending);
    }
    out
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
    fn a_key_is_written_in_place_keeping_every_other_byte() {
        const GAME: &str = ";METADATA=(Diff=true, UseCommands=true)\r\n[RconPlugin]\r\nRconEnabled=False\r\nRconPort=25575\r\nRconMaxKarma=60\r\nRconPassword=\r\n[Other]\r\nX=1\r\n";
        let on = with_value(GAME, RCON_ENABLED, "True");
        assert_eq!(on, GAME.replace("RconEnabled=False", "RconEnabled=True"), "only that line changes");
        let set = with_value(&on, RCON_PASSWORD, "pw");
        assert_eq!(value(&set, RCON_PASSWORD).as_deref(), Some("pw"));
        assert_eq!(value(&set, RCON_ENABLED).as_deref(), Some("True"));
        assert!(set.ends_with("[Other]\r\nX=1\r\n") && set.starts_with(";METADATA="));
        // A key missing from its section goes at the section's end; a missing section at the file's end.
        let missing = with_value(";METADATA=x\r\n[RconPlugin]\r\nRconPort=1\r\n[Other]\r\nX=1\r\n", RCON_PASSWORD, "pw");
        assert_eq!(missing, ";METADATA=x\r\n[RconPlugin]\r\nRconPort=1\r\nRconPassword=pw\r\n[Other]\r\nX=1\r\n");
        let no_section = with_value("[Other]\r\nX=1\r\n", RCON_ENABLED, "True");
        assert_eq!(no_section, "[Other]\r\nX=1\r\n[RconPlugin]\r\nRconEnabled=True\r\n");
        let lf = with_value("[RconPlugin]\nRconEnabled=False\n", RCON_ENABLED, "True");
        assert_eq!(lf, "[RconPlugin]\nRconEnabled=True\n", "the file's own line ending is kept");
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
