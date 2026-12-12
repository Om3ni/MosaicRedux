//! The waybill: setting edits waiting for the server to stop (`conan-config.md` §3 and the A7
//! openings of 2026-11-19 and 2026-11-22). While the server runs it owns its inis and discards any
//! write made after its boot (`docs/evidence/conan-config-writes.md` T2), so an edit made then is
//! kept here with its *base*, the value the file held when it was first asked for, and settled at
//! the next stop: written if the file still holds the base, dropped if it already holds the edit,
//! and otherwise put to the user as a conflict with all three values. Never resolved silently. An
//! edit from the raw view may take a key out (A7.2b): it's already there when the key is gone.
//!
//! Kept in the install's data folder, so it survives an Overwatch restart; a waybill that exists but
//! can't be read is an error, never "nothing queued" (`CLAUDE.md` §4). The settings here are the ones
//! Home and the Settings screen edit (`articles`).

use std::fs;
use std::io::ErrorKind;

use serde::{Deserialize, Serialize};

use crate::articles::{Kind, Setting};
use crate::error::{Code, Error, Result};
use crate::os::file;
use crate::quarters::Quarters;

const FILE: &str = "pending-settings.json";
/// Format 2 names a setting by its article id, `other:` key or `ini:` key (A7.2), and an edit's
/// value may be null, taking the key out (A7.2b; format 2 hasn't been released without it). Format
/// 1 named only Home's eight, by the same ids, each with a value, so it reads as format 2 unchanged.
const FORMAT: u32 = 2;
const FORMATS_READ: [u32; 2] = [1, 2];

/// One queued edit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub setting: Setting,
    /// The file's value when the edit was first asked for; None: absent or empty.
    pub base: Option<String>,
    /// None: take the key out of its file.
    pub value: Option<String>,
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

/// The rule (§3 item 2), pure, comparing as the setting's `kind` does. `held`: the key's value as the
/// file writes it, empty included; None when the key is absent.
pub fn settling(edit: &Edit, kind: Kind, held: Option<&str>) -> Settling {
    let already = match &edit.value {
        Some(value) => kind.same(held, Some(value)),
        None => held.is_none(),
    };
    if already {
        Settling::Already
    } else if kind.same(held, edit.base.as_deref()) {
        Settling::Write
    } else {
        Settling::Conflict(held.filter(|value| !value.is_empty()).map(str::to_string))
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
    if !FORMATS_READ.contains(&waybill.format) {
        return Err(Error::new(Code::DataFolder, format!("{} is format {}; this Overwatch reads formats 1 and {FORMAT}", path.display(), waybill.format)));
    }
    Ok(Waybill { format: FORMAT, edits: waybill.edits })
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
    use crate::articles::Kind;

    fn edit(setting: &str, base: Option<&str>, value: &str) -> Edit {
        Edit { setting: Setting::named(setting), base: base.map(str::to_string), value: Some(value.into()), queued_at: "t".into(), conflict: None }
    }

    #[test]
    fn an_edit_settles_by_what_the_file_holds_at_the_stop() {
        let name = edit("server_name", Some("Old"), "New");
        assert_eq!(settling(&name, Kind::Text, Some("Old")), Settling::Write);
        assert_eq!(settling(&name, Kind::Text, Some("New")), Settling::Already);
        assert_eq!(settling(&name, Kind::Text, Some("In-game")), Settling::Conflict(Some("In-game".into())));
        let pvp = edit("pvp", Some("False"), "True");
        assert_eq!(settling(&pvp, Kind::Switch, Some("false")), Settling::Write, "a switch compares without case");
        assert_eq!(settling(&pvp, Kind::Switch, Some("TRUE")), Settling::Already);
        let password = edit("join_password", None, "secret");
        assert_eq!(settling(&password, Kind::Secret, Some("")), Settling::Write, "empty and absent are both nothing set");
        let xp = edit("xp_rate", Some("1"), "2");
        assert_eq!(settling(&xp, Kind::Decimal, Some("0.99999994")), Settling::Write, "the server's float noise is still the base");
        assert_eq!(settling(&xp, Kind::Decimal, Some("0.5")), Settling::Conflict(Some("0.5".into())), "an in-game change asks");
        let out = Edit { value: None, ..edit("other:Gone", Some("3"), "") };
        assert_eq!(settling(&out, Kind::Raw, Some("3")), Settling::Write, "taken out while it still holds the base");
        assert_eq!(settling(&out, Kind::Raw, None), Settling::Already, "already gone");
        assert_eq!(settling(&out, Kind::Raw, Some("4")), Settling::Conflict(Some("4".into())));
        assert_eq!(settling(&edit("other:New", None, "1"), Kind::Raw, None), Settling::Write, "a key added while it's still absent");
    }

    #[test]
    fn a_waybill_survives_and_one_that_cant_be_read_is_an_error() {
        let (root, quarters) = Quarters::scratch("waybill");
        assert_eq!(read(&quarters).expect("none").edits, Vec::new());
        let kept = Waybill { format: FORMAT, edits: vec![edit("server_name", Some("Old"), "New")] };
        write(&quarters, &kept).expect("write");
        assert_eq!(read(&quarters).expect("read"), kept);
        write(&quarters, &Waybill::default()).expect("empty");
        assert!(!quarters.path(FILE).exists(), "nothing queued leaves no file");
        fs::write(quarters.path(FILE), b"{").expect("torn");
        assert!(read(&quarters).is_err(), "never read as nothing queued");
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_format_1_waybill_is_read_with_its_edits_never_dropped() {
        let (root, quarters) = Quarters::scratch("waybill-format-1");
        fs::write(quarters.path(FILE), br#"{"format":1,"edits":[{"setting":"region","base":"1","value":"0","queued_at":"t","conflict":null}]}"#).expect("format 1");
        let read = read(&quarters).expect("read");
        assert_eq!(read.edits, vec![edit("region", Some("1"), "0")]);
        assert_eq!(read.format, FORMAT, "written back as the current format");
        fs::write(quarters.path(FILE), br#"{"format":3,"edits":[]}"#).expect("future");
        assert!(super::read(&quarters).is_err(), "a format this Overwatch doesn't know is an error");
        fs::remove_dir_all(root).expect("clean up");
    }
}
