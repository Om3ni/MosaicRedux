//! The docket: the mod-list edit waiting for the server to stop, kept in the install's data
//! folder so it survives an Overwatch restart (`conan-mods.md`, A4.1's contract), and the
//! copies of `modlist.txt` kept before each write, so a write can be undone by hand. A docket
//! that exists but can't be read is an error, never "nothing queued" (`CLAUDE.md` §4).

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::calendar::Ticks;
use crate::error::{Code, Error, Result};
use crate::os::file;
use crate::quarters::Quarters;

const FILE: &str = "pending-modlist.json";
const KEPT: &str = "modlists";
/// How many replaced `modlist.txt` files are kept.
const KEEP: usize = 20;

/// The queued edit: the list the user wants, the file's base when it was first queued, and,
/// once the file turned out to hold something else, the file's list at that moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Docket {
    pub base: String,
    pub paths: Vec<PathBuf>,
    pub queued_at: String,
    #[serde(default)]
    pub conflict: Option<Vec<PathBuf>>,
}

/// The queued edit, if there is one.
pub fn read(quarters: &Quarters) -> Result<Option<Docket>> {
    let path = quarters.path(FILE);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(Error::file(Code::DataFolder, "read", &path, &error)),
    };
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|error| Error::new(Code::DataFolder, format!("{} isn't a docket: {error}", path.display())).with("path", path.display()))
}

/// Records the queued edit, replacing any before it.
pub fn write(quarters: &Quarters, docket: &Docket) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(docket).map_err(|error| Error::new(Code::DataFolder, format!("The docket can't be encoded: {error}")))?;
    file::replace(&quarters.path(FILE), &bytes).map_err(|error| Error::new(Code::DataFolder, error.to_string()))
}

/// Clears the queued edit; one already gone is cleared.
pub fn clear(quarters: &Quarters) -> Result<()> {
    quarters.remove(FILE)
}

/// Workshop items asked for while the server ran (`conan-mods.md`, A4.3 opening, item 1):
/// downloaded in the next start's update stage and added to the list before its spawn. Kept apart
/// from the queued list edit, which settles at the stop and doesn't wait for a download.
const ADDS: &str = "pending-workshop.json";

/// The Workshop items waiting for the next start; none when there's no file.
pub fn workshop_adds(quarters: &Quarters) -> Result<Vec<String>> {
    let path = quarters.path(ADDS);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(Error::file(Code::DataFolder, "read", &path, &error)),
    };
    serde_json::from_slice(&bytes).map_err(|error| Error::new(Code::DataFolder, format!("{} isn't a list of Workshop ids: {error}", path.display())).with("path", path.display()))
}

/// Records the Workshop items waiting; an empty list removes the file.
pub fn keep_workshop_adds(quarters: &Quarters, ids: &[String]) -> Result<()> {
    if ids.is_empty() {
        return quarters.remove(ADDS);
    }
    let path = quarters.path(ADDS);
    let bytes = serde_json::to_vec(ids).map_err(|error| Error::new(Code::DataFolder, format!("The Workshop list can't be encoded: {error}")))?;
    file::replace(&path, &bytes).map_err(|error| Error::new(Code::DataFolder, error.to_string()))
}

/// Keeps a copy of the `modlist.txt` about to be replaced, named by the moment, and drops the
/// oldest past `KEEP`. Returns the copy's path.
pub fn keep_replaced(quarters: &Quarters, bytes: &[u8], now: Ticks) -> Result<PathBuf> {
    let dir = quarters.path(KEPT);
    fs::create_dir_all(&dir).map_err(|error| Error::file(Code::DataFolder, "create", &dir, &error))?;
    let name = format!("modlist {}.txt", now.to_string().replace(':', "-"));
    let copy = dir.join(name);
    file::replace(&copy, bytes).map_err(|error| Error::new(Code::DataFolder, error.to_string()))?;
    let mut kept: Vec<PathBuf> = fs::read_dir(&dir)
        .map_err(|error| Error::file(Code::DataFolder, "list", &dir, &error))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "txt"))
        .collect();
    // The names sort by their moment.
    kept.sort();
    let surplus = kept.len().saturating_sub(KEEP);
    for old in kept.into_iter().take(surplus) {
        fs::remove_file(&old).map_err(|error| Error::file(Code::DataFolder, "remove", &old, &error))?;
    }
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::Install;

    fn quarters(tag: &str) -> (PathBuf, Quarters) {
        let root = std::env::temp_dir().join(format!("mosaic-docket-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let install_root = root.join("install");
        fs::create_dir_all(&install_root).expect("install");
        fs::write(install_root.join(crate::install::STUB), b"").expect("stub");
        let install = Install::open(&install_root).expect("open");
        let quarters = Quarters::at(&root.join("data"), &install).expect("quarters");
        (root, quarters)
    }

    #[test]
    fn a_docket_is_kept_read_back_and_cleared() {
        let (root, quarters) = quarters("round");
        assert_eq!(read(&quarters).expect("none yet"), None);
        let docket = Docket { base: "absent".into(), paths: vec![PathBuf::from(r"C:\A.pak")], queued_at: "t".into(), conflict: None };
        write(&quarters, &docket).expect("write");
        assert_eq!(read(&quarters).expect("read"), Some(docket));
        clear(&quarters).expect("clear");
        clear(&quarters).expect("clear again");
        assert_eq!(read(&quarters).expect("gone"), None);
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn workshop_adds_are_kept_until_cleared_and_never_read_as_none_when_broken() {
        let (root, quarters) = quarters("adds");
        assert!(workshop_adds(&quarters).expect("none").is_empty());
        keep_workshop_adds(&quarters, &["11".to_string(), "22".to_string()]).expect("keep");
        assert_eq!(workshop_adds(&quarters).expect("read"), vec!["11".to_string(), "22".to_string()]);
        keep_workshop_adds(&quarters, &[]).expect("clear");
        assert!(!quarters.path(ADDS).exists());
        fs::write(quarters.path(ADDS), b"{").expect("plant");
        assert_eq!(workshop_adds(&quarters).expect_err("broken").code(), Code::DataFolder);
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_docket_that_cant_be_read_is_an_error_never_nothing_queued() {
        let (root, quarters) = quarters("bad");
        fs::write(quarters.path(FILE), b"{not json").expect("plant");
        assert_eq!(read(&quarters).expect_err("unreadable").code(), Code::DataFolder);
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn replaced_files_are_kept_newest_twenty() {
        let (root, quarters) = quarters("kept");
        for second in 0..23u64 {
            keep_replaced(&quarters, format!("{second}").as_bytes(), Ticks(134_000_000_000_000_000 + second * 10_000_000)).expect("keep");
        }
        let mut kept: Vec<PathBuf> = fs::read_dir(quarters.path(KEPT)).expect("list").map(|entry| entry.expect("entry").path()).collect();
        kept.sort();
        assert_eq!(kept.len(), KEEP);
        assert_eq!(fs::read(&kept[0]).expect("oldest kept"), b"3");
        assert_eq!(fs::read(&kept[KEEP - 1]).expect("newest"), b"22");
        fs::remove_dir_all(root).expect("clean up");
    }
}
