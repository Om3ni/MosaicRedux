//! The waybill: setting edits waiting for the server to stop (`conan-config.md` §3 and the A7
//! openings of 2026-11-19 and 2026-11-22). While the server runs it owns its inis and discards any
//! write made after its boot (`docs/evidence/conan-config-writes.md` T2), so an edit made then is
//! kept here with its *base*, the value the file held when it was first asked for, and settled at
//! the next stop: written if the file still holds the base, dropped if it already holds the edit,
//! and otherwise put to the user as a conflict with all three values. Never resolved silently.
//!
//! Kept in the install's data folder, so it survives an Overwatch restart; a waybill that exists but
//! can't be read is an error, never "nothing queued" (`CLAUDE.md` §4). The settings here are the ones
//! Home edits; A7.2's Settings screen brings the rest.

use std::fs;
use std::io::ErrorKind;

use serde::{Deserialize, Serialize};

use crate::charter::{self, Key};
use crate::error::{Code, Error, Result};
use crate::os::file;
use crate::quarters::Quarters;

const FILE: &str = "pending-settings.json";
const FORMAT: u32 = 1;

/// A setting Home edits, by the server's own key (`docs/evidence/conan-essentials-2026-11-19.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum Setting {
    ServerName,
    JoinPassword,
    AdminPassword,
    Region,
    Pvp,
    RconEnabled,
    RconPort,
    RconPassword,
}

/// How a setting's value is checked and compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    /// Never put in a snapshot, a journal or a log (`CLAUDE.md` §8).
    Secret,
    /// The region's 0–5, as Funcom's launcher lists them; any other the file holds is shown as itself.
    Region,
    /// A TCP or UDP port, 1–65535.
    Port,
    /// `True` or `False`, compared without case.
    Switch,
}

impl Setting {
    pub const ALL: [Setting; 8] = [Setting::ServerName, Setting::JoinPassword, Setting::AdminPassword, Setting::Region, Setting::Pvp, Setting::RconEnabled, Setting::RconPort, Setting::RconPassword];

    pub fn key(self) -> Key {
        match self {
            Setting::ServerName => charter::SERVER_NAME,
            Setting::JoinPassword => charter::JOIN_PASSWORD,
            Setting::AdminPassword => charter::ADMIN_PASSWORD,
            Setting::Region => charter::REGION,
            Setting::Pvp => charter::PVP,
            Setting::RconEnabled => charter::RCON_ENABLED,
            Setting::RconPort => charter::RCON_PORT,
            Setting::RconPassword => charter::RCON_PASSWORD,
        }
    }

    pub fn kind(self) -> Kind {
        match self {
            Setting::ServerName => Kind::Text,
            Setting::JoinPassword | Setting::AdminPassword | Setting::RconPassword => Kind::Secret,
            Setting::Region => Kind::Region,
            Setting::RconPort => Kind::Port,
            Setting::Pvp | Setting::RconEnabled => Kind::Switch,
        }
    }

    /// The value as it will be written, or why it can't be. Empty is "none" for a password
    /// and an open server for the join password; RCON's password is never empty (`conan-rcon.md`).
    pub fn checked(self, value: &str) -> std::result::Result<String, String> {
        let value = value.trim();
        if value.contains(['\r', '\n']) || value.len() > 256 {
            return Err("a value is one line of at most 256 characters".into());
        }
        match self.kind() {
            Kind::Switch if value.eq_ignore_ascii_case("true") => Ok("True".into()),
            Kind::Switch if value.eq_ignore_ascii_case("false") => Ok("False".into()),
            Kind::Switch => Err("a switch is True or False".into()),
            Kind::Region => match value.parse::<u8>() {
                Ok(region) if region <= 5 => Ok(region.to_string()),
                _ => Err("a region is 0 to 5, as Funcom's launcher lists them".into()),
            },
            Kind::Port => match value.parse::<u16>() {
                Ok(port) if port != 0 => Ok(port.to_string()),
                _ => Err("a port is 1 to 65535".into()),
            },
            Kind::Secret if self == Setting::RconPassword && (value.is_empty() || value.contains(' ')) => Err("an RCON password is 1 to 256 characters, with no spaces".into()),
            Kind::Secret | Kind::Text => Ok(value.to_string()),
        }
    }

    /// Whether two values are the same setting, by the setting's kind (`conan-config.md` §4):
    /// switches without case, the rest by their bytes. None and empty are both "nothing set".
    pub fn same(self, a: Option<&str>, b: Option<&str>) -> bool {
        let (a, b) = (a.unwrap_or_default(), b.unwrap_or_default());
        match self.kind() {
            Kind::Switch => a.eq_ignore_ascii_case(b),
            Kind::Region | Kind::Port => a.parse::<i64>().ok().zip(b.parse::<i64>().ok()).map_or(a == b, |(a, b)| a == b),
            Kind::Text | Kind::Secret => a == b,
        }
    }
}

/// One queued edit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub setting: Setting,
    /// The file's value when the edit was first asked for; None: absent or empty.
    pub base: Option<String>,
    pub value: String,
    pub queued_at: String,
    /// Once the file turned out to hold something else: what it held.
    #[serde(default)]
    pub conflict: Option<Option<String>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Waybill {
    pub format: u32,
    pub edits: Vec<Edit>,
}

/// What settling one edit at the stop does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Settling {
    /// The file still holds the base: write the edit.
    Write,
    /// The file already holds the edit's value: nothing to write.
    Already,
    /// The file holds something else: ask, with this value.
    Conflict(Option<String>),
}

/// The rule (§3 item 2), pure.
pub fn settling(edit: &Edit, file: Option<&str>) -> Settling {
    if edit.setting.same(file, Some(&edit.value)) {
        Settling::Already
    } else if edit.setting.same(file, edit.base.as_deref()) {
        Settling::Write
    } else {
        Settling::Conflict(file.map(str::to_string))
    }
}

/// The queued edits; none when no waybill is kept.
pub fn read(quarters: &Quarters) -> Result<Waybill> {
    let path = quarters.path(FILE);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Waybill { format: FORMAT, edits: Vec::new() }),
        Err(error) => return Err(Error::file(Code::DataFolder, "read", &path, &error)),
    };
    let waybill: Waybill = serde_json::from_slice(&bytes).map_err(|error| Error::new(Code::DataFolder, format!("{} isn't a waybill: {error}", path.display())).with("path", path.display()))?;
    if waybill.format != FORMAT {
        return Err(Error::new(Code::DataFolder, format!("{} is format {}; this Overwatch reads format {FORMAT}", path.display(), waybill.format)));
    }
    Ok(waybill)
}

/// Keeps the queued edits; with none left, the file goes.
pub fn write(quarters: &Quarters, waybill: &Waybill) -> Result<()> {
    if waybill.edits.is_empty() {
        return quarters.remove(FILE);
    }
    let bytes = serde_json::to_vec_pretty(&Waybill { format: FORMAT, edits: waybill.edits.clone() })
        .map_err(|error| Error::new(Code::DataFolder, format!("The waybill can't be encoded: {error}")))?;
    file::replace(&quarters.path(FILE), &bytes).map_err(|error| Error::new(Code::DataFolder, error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(setting: Setting, base: Option<&str>, value: &str) -> Edit {
        Edit { setting, base: base.map(str::to_string), value: value.into(), queued_at: "t".into(), conflict: None }
    }

    #[test]
    fn an_edit_settles_by_what_the_file_holds_at_the_stop() {
        let name = edit(Setting::ServerName, Some("Old"), "New");
        assert_eq!(settling(&name, Some("Old")), Settling::Write);
        assert_eq!(settling(&name, Some("New")), Settling::Already);
        assert_eq!(settling(&name, Some("In-game")), Settling::Conflict(Some("In-game".into())));
        let pvp = edit(Setting::Pvp, Some("False"), "True");
        assert_eq!(settling(&pvp, Some("false")), Settling::Write, "a switch compares without case");
        assert_eq!(settling(&pvp, Some("TRUE")), Settling::Already);
        let password = edit(Setting::JoinPassword, None, "secret");
        assert_eq!(settling(&password, Some("")), Settling::Write, "empty and absent are both nothing set");
        let region = edit(Setting::Region, Some("1"), "0");
        assert_eq!(settling(&region, Some("01")), Settling::Write, "a number compares as a number");
    }

    #[test]
    fn values_are_checked_by_their_setting() {
        assert_eq!(Setting::Pvp.checked("true"), Ok("True".into()));
        assert!(Setting::Pvp.checked("yes").is_err());
        assert_eq!(Setting::Region.checked(" 5 "), Ok("5".into()));
        assert!(Setting::Region.checked("6").is_err() && Setting::Region.checked("x").is_err());
        assert_eq!(Setting::RconPort.checked("25575"), Ok("25575".into()));
        assert!(Setting::RconPort.checked("0").is_err() && Setting::RconPort.checked("70000").is_err());
        assert_eq!(Setting::JoinPassword.checked(""), Ok(String::new()), "an open server");
        assert!(Setting::RconPassword.checked("").is_err() && Setting::RconPassword.checked("a b").is_err());
        assert!(Setting::ServerName.checked("a\nb").is_err());
    }

    #[test]
    fn a_waybill_survives_and_one_that_cant_be_read_is_an_error() {
        let (root, quarters) = Quarters::scratch("waybill");
        assert_eq!(read(&quarters).expect("none").edits, Vec::new());
        let kept = Waybill { format: FORMAT, edits: vec![edit(Setting::ServerName, Some("Old"), "New")] };
        write(&quarters, &kept).expect("write");
        assert_eq!(read(&quarters).expect("read"), kept);
        write(&quarters, &Waybill::default()).expect("empty");
        assert!(!quarters.path(FILE).exists(), "nothing queued leaves no file");
        fs::write(quarters.path(FILE), b"{").expect("torn");
        assert!(read(&quarters).is_err(), "never read as nothing queued");
        fs::remove_dir_all(root).expect("clean up");
    }
}
