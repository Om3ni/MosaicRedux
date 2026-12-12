//! The charter: keys read from and written to the server's own inis
//! (`ConanSandbox\Saved\Config\WindowsServer`), one key at a time, keeping every other byte
//! (`conan-config.md` §3; `docs/evidence/conan-config-writes.md` row 4). The callers make sure the
//! server isn't running when they write (`CLAUDE.md` §4). A file that can't be read is an error,
//! never an empty one. Some values are secrets: never logged, journaled or put in a snapshot
//! (`CLAUDE.md` §8).

use std::fs;
use std::path::PathBuf;

use crate::error::{Code, Error, Result};
use crate::install::Install;

/// Where one key lives: its file under `Config\WindowsServer`, its section, its name, and which of
/// its lines when a section repeats it (Engine.ini's `[Core.System]` holds `Paths=` 82 times).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key<'a> {
    pub file: &'a str,
    /// With its brackets, as the file writes it: `[ServerSettings]`.
    pub section: &'a str,
    pub name: &'a str,
    /// Which line of `name` in its section, from 0: 0 for every key that appears once.
    pub at: usize,
}

/// A key that appears once in its section.
pub const fn key<'a>(file: &'a str, section: &'a str, name: &'a str) -> Key<'a> {
    Key { file, section, name, at: 0 }
}

/// The four inis the settings are read from and written to (`conan-config.md`, the amendment of
/// 2026-11-18, item 5). Never another file, never a path from a request.
pub const FILES: [&str; 4] = ["ServerSettings.ini", "Engine.ini", "Game.ini", "Input.ini"];

/// The join password: `Engine.ini`, `[OnlineSubsystem]`. The original app read it there, and the
/// main install keeps its value there while `ServerSettings.ini` holds an empty `ServerPassword=`
/// (`docs/evidence/conan-server-stats-2026-11-19.md` §6). Which wins when both hold a value is
/// *verify*.
pub const JOIN_PASSWORD: Key<'static> = key("Engine.ini", "[OnlineSubsystem]", "ServerPassword");
/// The admin password: `ServerSettings.ini`, `[ServerSettings]`.
pub const ADMIN_PASSWORD: Key<'static> = key("ServerSettings.ini", "[ServerSettings]", "AdminPassword");
/// Home's Essentials (`conan-config.md`, A7 opening of 2026-11-19; `docs/evidence/conan-essentials-2026-11-19.md`).
pub const SERVER_NAME: Key<'static> = key("Engine.ini", "[OnlineSubsystem]", "ServerName");
pub const REGION: Key<'static> = key("ServerSettings.ini", "[ServerSettings]", "serverRegion");
pub const PVP: Key<'static> = key("ServerSettings.ini", "[ServerSettings]", "PVPEnabled");
/// `ServerSettings.ini`'s own `ServerPassword`, never written: only read, to warn when it holds a
/// second join password (A7 opening of 2026-11-22, item 6).
pub const SECOND_JOIN_PASSWORD: Key<'static> = key("ServerSettings.ini", "[ServerSettings]", "ServerPassword");
/// RCON's switch, port and password: `Game.ini`, `[RconPlugin]` (`docs/evidence/conan-essentials-2026-11-19.md`
/// row 10; `docs/evidence/conan-rcon-2026-11-22.md`).
pub const RCON_ENABLED: Key<'static> = key("Game.ini", "[RconPlugin]", "RconEnabled");
pub const RCON_PORT: Key<'static> = key("Game.ini", "[RconPlugin]", "RconPort");
pub const RCON_PASSWORD: Key<'static> = key("Game.ini", "[RconPlugin]", "RconPassword");

/// The ini that holds `key`.
pub fn path(install: &Install, key: Key<'_>) -> PathBuf {
    file_path(install, key.file)
}

/// Where one of the four inis is.
pub fn file_path(install: &Install, file: &str) -> PathBuf {
    install.saved().join("Config").join("WindowsServer").join(file)
}

/// The whole text of one of the four inis: read once for many keys. A file that can't be read is
/// an error, never an empty one.
pub fn file_text(install: &Install, file: &str) -> Result<String> {
    let path = file_path(install, file);
    fs::read_to_string(&path).map_err(|error| Error::file(Code::SettingsUnreadable, "read", &path, &error))
}

/// The value of `key`; None when it's absent or empty, which for a password means none is set.
pub fn read(install: &Install, key: Key<'_>) -> Result<Option<String>> {
    Ok(value(&file_text(install, key.file)?, key))
}

/// The value of `key` as written, empty included; None only when it's absent.
pub fn read_held(install: &Install, key: Key<'_>) -> Result<Option<String>> {
    Ok(held(&file_text(install, key.file)?, key))
}

/// Sets `key` to `value`, or takes it out when `value` is None (`write`, `remove`).
pub fn put(install: &Install, key: Key<'_>, value: Option<&str>) -> Result<()> {
    match value {
        Some(value) => write(install, key, value),
        None => remove(install, key),
    }
}

/// Sets `key` to `value`, keeping every other line, the file's line ending and its first line
/// as they are (`docs/evidence/conan-config-writes.md` row 4). A key missing from its section is
/// added at the section's end; a missing section is added at the file's end. The file must exist
/// and be read first: a file that can't be read is never written as if empty (`CLAUDE.md` §4).
/// The caller makes sure the server isn't running (`CLAUDE.md` §4).
pub fn write(install: &Install, key: Key<'_>, value: &str) -> Result<()> {
    let path = path(install, key);
    let text = fs::read_to_string(&path).map_err(|error| Error::file(Code::SettingsUnreadable, "read", &path, &error))?;
    crate::os::file::replace(&path, with_value(&text, key, value).as_bytes())
}

/// Takes `key`'s line out of its file, keeping every other line; nothing changes when it's absent.
/// The file must exist and be read first, as for `write`. The caller makes sure the server isn't
/// running.
pub fn remove(install: &Install, key: Key<'_>) -> Result<()> {
    let path = path(install, key);
    let text = fs::read_to_string(&path).map_err(|error| Error::file(Code::SettingsUnreadable, "read", &path, &error))?;
    crate::os::file::replace(&path, without(&text, key).as_bytes())
}

/// A file's lines, its line ending, and whether it ends with one.
struct Lines {
    lines: Vec<String>,
    ending: &'static str,
    trailing: bool,
}

impl Lines {
    fn of(text: &str) -> Lines {
        let ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let mut lines: Vec<String> = text.split(ending).map(str::to_string).collect();
        let trailing = lines.last().is_some_and(String::is_empty);
        if trailing {
            lines.pop();
        }
        Lines { lines, ending, trailing }
    }

    /// The first line of `section` (its header), and the line after its last.
    fn section(&self, section: &str) -> Option<(usize, usize)> {
        let start = self.lines.iter().position(|line| line.trim().eq_ignore_ascii_case(section))?;
        let end = self.lines.iter().skip(start + 1).position(|line| line.trim_start().starts_with('[')).map_or(self.lines.len(), |at| start + 1 + at);
        Some((start, end))
    }

    /// The line that holds `key`'s occurrence, if any.
    fn find(&self, key: Key<'_>) -> Option<usize> {
        let (start, end) = self.section(key.section)?;
        (start + 1..end).filter(|&at| self.lines[at].split_once('=').is_some_and(|(name, _)| name.trim().eq_ignore_ascii_case(key.name))).nth(key.at)
    }

    fn text(self) -> String {
        let mut out = self.lines.join(self.ending);
        if self.trailing {
            out.push_str(self.ending);
        }
        out
    }
}

/// `text` with `key` set to `value`. A key missing from its section is added at the section's end;
/// a missing section at the file's end.
pub fn with_value(text: &str, key: Key<'_>, value: &str) -> String {
    let mut file = Lines::of(text);
    let set = format!("{}={value}", key.name);
    match (file.find(key), file.section(key.section)) {
        (Some(at), _) => file.lines[at] = set,
        (None, Some((_, end))) => file.lines.insert(end, set),
        (None, None) => {
            file.lines.push(key.section.to_string());
            file.lines.push(set);
        }
    }
    file.text()
}

/// `text` without `key`'s line.
pub fn without(text: &str, key: Key<'_>) -> String {
    let mut file = Lines::of(text);
    if let Some(at) = file.find(key) {
        file.lines.remove(at);
    }
    file.text()
}

/// The value of `key` in `text`; None when it's absent or empty.
pub fn value(text: &str, key: Key<'_>) -> Option<String> {
    held(text, key).filter(|value| !value.is_empty())
}

/// The value of `key` in `text` as written, empty included; None only when it's absent.
pub fn held(text: &str, key: Key<'_>) -> Option<String> {
    let mut inside = false;
    let mut seen = 0;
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
            if seen == key.at {
                return Some(value.trim().to_string());
            }
            seen += 1;
        }
    }
    None
}

/// Every key of `section` in `text`, in the file's order, with its value as written (trimmed).
pub fn entries<'t>(text: &'t str, section: &str) -> Vec<(&'t str, &'t str)> {
    let mut inside = false;
    let mut found = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line.eq_ignore_ascii_case(section);
            continue;
        }
        if inside
            && !line.starts_with(';')
            && let Some((name, value)) = line.split_once('=')
        {
            found.push((name.trim(), value.trim()));
        }
    }
    found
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
    fn a_section_s_entries_come_in_file_order_and_comments_are_left_out() {
        assert_eq!(entries(SETTINGS, "[ServerSettings]"), vec![("AdminPassword", "letmein"), ("ServerPassword", ""), ("MaxNudity", "2")]);
        assert_eq!(entries(";METADATA=x\r\n[A]\r\n;note\r\nAdminPassword = y\r\n", "[A]"), vec![("AdminPassword", "y")], "spaces around = are the hosted file's");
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
    fn a_repeated_key_is_read_written_and_removed_by_its_occurrence() {
        const ENGINE: &str = "[Core.System]\r\nPaths=a\r\nPaths=b\r\nPaths=c\r\n[Other]\r\nX=\r\n";
        let second = Key { at: 1, ..key("Engine.ini", "[Core.System]", "Paths") };
        assert_eq!(value(ENGINE, second).as_deref(), Some("b"));
        assert_eq!(with_value(ENGINE, second, "B"), ENGINE.replace("Paths=b", "Paths=B"), "only that line");
        assert_eq!(without(ENGINE, second), ENGINE.replace("Paths=b\r\n", ""));
        let empty = key("Engine.ini", "[Other]", "X");
        assert_eq!((value(ENGINE, empty), held(ENGINE, empty).as_deref()), (None, Some("")), "empty is held, but no value");
        assert_eq!(without(ENGINE, key("Engine.ini", "[Other]", "Absent")), ENGINE, "an absent key changes nothing");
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
