//! The quarters: an install's own folder in the Overwatch's data directory,
//! `%LOCALAPPDATA%\Mosaic\conan\<install id>\` (`conan-recovery.md` §1.1, D1). It holds the
//! ledger, the journal and the memoir, with `install.json` naming the install for humans.
//! Nothing of Mosaic's is ever written in the game's folders (`CLAUDE.md` §12).

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::calendar::Ticks;
use crate::error::{Code, Error, Result};
use crate::install::Install;
use crate::os::file;

const INSTALL_FILE: &str = "install.json";
/// A retired folder keeps its history under this suffix (`adopt_ledger`).
const RETIRED_MARK: &str = ".adopted-";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct InstallRecord {
    install: String,
}

#[derive(Debug, Clone)]
pub struct Quarters {
    dir: PathBuf,
    /// The folder didn't exist before this Overwatch opened it.
    fresh: bool,
}

/// An install an Overwatch has kept records for: its quarters folder's id, and the install it
/// names. Its Overwatch may or may not be running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub id: String,
    pub dir: PathBuf,
    /// The install's final path, as its `install.json` names it.
    pub install: String,
}

/// Where every install's quarters live: `%LOCALAPPDATA%\Mosaic\conan\`.
pub fn root() -> Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or_else(|| {
        Error::new(Code::DataFolder, "LOCALAPPDATA isn't set, so the Overwatch has nowhere to keep its records")
    })?;
    Ok(Path::new(&local).join("Mosaic").join("conan"))
}

/// Every install whose quarters are under `root`, retired folders aside, sorted by id: the
/// installs a GUI knows (`gui-plumbing.md`, amendment of 2026-11-17, item 1). A folder or an
/// entry that can't be read is named in the problems, never guessed at, never dropped unsaid.
/// No `root` yet means no Overwatch has ever run: none, and no problem.
pub fn kept(root: &Path) -> (Vec<Kept>, Vec<String>) {
    let (mut kept, mut problems) = (Vec::new(), Vec::new());
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return (kept, problems),
        Err(error) => {
            problems.push(format!("can't list {}: {error}", root.display()));
            return (kept, problems);
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                problems.push(format!("can't read an entry of {}: {error}", root.display()));
                continue;
            }
        };
        let dir = entry.path();
        let id = entry.file_name().to_string_lossy().into_owned();
        if id.contains(RETIRED_MARK) {
            continue;
        }
        match fs::metadata(&dir) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => continue,
            Err(error) => {
                problems.push(format!("can't check {}: {error}", dir.display()));
                continue;
            }
        }
        match read_install_record(&dir.join(INSTALL_FILE)) {
            Ok(Some(record)) => kept.push(Kept { id, dir, install: record.install }),
            Ok(None) => problems.push(format!("{} names no install", dir.display())),
            Err(error) => problems.push(error.to_string()),
        }
    }
    kept.sort_by(|a, b| a.id.cmp(&b.id));
    (kept, problems)
}

/// Another install's quarters whose install folder no longer exists: probably the same
/// install, moved (D1). Reported; adopted only on request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Orphan {
    pub id: String,
    pub install: String,
    /// When its ledger was last written, if it has one.
    pub last_written: Option<String>,
}

impl Quarters {
    /// The install's quarters under `%LOCALAPPDATA%\Mosaic\conan\`, created on first use.
    pub fn open(install: &Install) -> Result<Quarters> {
        Quarters::at(&root()?, install)
    }

    /// The install's quarters under `root`, created on first use.
    pub fn at(root: &Path, install: &Install) -> Result<Quarters> {
        let dir = root.join(install.id());
        let fresh = !dir.exists();
        fs::create_dir_all(&dir).map_err(|error| unusable(&dir, "create", &error))?;
        let quarters = Quarters { dir, fresh };
        let named = install.root().display().to_string();
        match quarters.install_record()? {
            None => {
                let record = InstallRecord { install: named };
                file::replace(&quarters.path(INSTALL_FILE), &to_json(&record)?)
                    .map_err(|error| error.recode(Code::DataFolder, "Can't name the install in its data folder"))?;
            }
            Some(record) if record.install == named => {}
            Some(record) => {
                return Err(Error::new(
                    Code::DataFolder,
                    format!("The data folder {} belongs to {}, not {named}", quarters.dir.display(), record.install),
                )
                .with("folder", quarters.dir.display())
                .with("names", record.install));
            }
        }
        Ok(quarters)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn fresh(&self) -> bool {
        self.fresh
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// Removes one of the install's own files; one already gone is removed.
    pub fn remove(&self, name: &str) -> Result<()> {
        let path = self.path(name);
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(Error::file(Code::DataFolder, "remove", &path, &error)),
        }
    }

    fn install_record(&self) -> Result<Option<InstallRecord>> {
        read_install_record(&self.path(INSTALL_FILE))
    }

    /// Sibling quarters whose install folder no longer exists. A sibling (or an entry) that
    /// can't be read is skipped and named in the returned list of problems, never guessed at
    /// and never dropped unsaid.
    pub fn orphans(&self) -> (Vec<Orphan>, Vec<String>) {
        let Some(root) = self.dir.parent() else {
            return (Vec::new(), Vec::new());
        };
        let (siblings, mut problems) = kept(root);
        let mut orphans = Vec::new();
        for sibling in siblings.into_iter().filter(|sibling| sibling.dir != self.dir) {
            match fs::metadata(&sibling.install) {
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    let ledger = sibling.dir.join("ledger.json");
                    let last_written = match fs::metadata(&ledger).and_then(|meta| meta.modified()) {
                        Ok(time) => Some(Ticks::from(time).to_string()),
                        Err(error) if error.kind() == ErrorKind::NotFound => None,
                        Err(error) => {
                            problems.push(format!("can't check {}: {error}", ledger.display()));
                            None
                        }
                    };
                    orphans.push(Orphan { id: sibling.id, install: sibling.install, last_written });
                }
                Ok(_) => {}
                Err(error) => problems.push(format!("can't check {}: {error}", sibling.install)),
            }
        }
        (orphans, problems)
    }

    /// Another quarters folder by id, as `orphans` listed it.
    pub fn sibling(&self, id: &str) -> Option<PathBuf> {
        let valid = id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit());
        let dir = self.dir.parent()?.join(id);
        (valid && dir != self.dir && dir.is_dir()).then_some(dir)
    }

    /// Renames an adopted orphan's folder aside, so its history is kept and it's never
    /// offered again. Returns the new name.
    pub fn retire(&self, dir: &Path) -> Result<PathBuf> {
        let mut name = dir.as_os_str().to_owned();
        name.push(format!("{RETIRED_MARK}{}", Ticks::now().compact()));
        let retired = PathBuf::from(name);
        fs::rename(dir, &retired).map_err(|error| unusable(dir, "rename", &error))?;
        Ok(retired)
    }
}

fn read_install_record(path: &Path) -> Result<Option<InstallRecord>> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(|error| {
            Error::new(Code::DataFolder, format!("{} can't be read: {error}", path.display())).with("path", path.display())
        }),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(unusable(path, "read", &error)),
    }
}

/// A data-folder record, encoded for humans as well as the Overwatch.
pub(crate) fn to_json<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    serde_json::to_vec_pretty(value)
        .map_err(|error| Error::new(Code::DataFolder, format!("Can't encode a record: {error}")))
}

/// A data-folder path that couldn't be used, as a typed error.
pub(crate) fn unusable(path: &Path, doing: &str, error: &std::io::Error) -> Error {
    Error::file(Code::DataFolder, doing, path, error)
}

#[cfg(test)]
impl Quarters {
    /// A unit test's own quarters for a fixed install, in a fresh folder the test removes.
    /// `name` must be unique among the crate's tests, which run in parallel.
    pub(crate) fn scratch(name: &str) -> (PathBuf, Quarters) {
        let root = std::env::temp_dir().join(format!("mosaic-scratch-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let quarters = Quarters::at(&root, &Install::at_final_path(PathBuf::from(r"C:\Conan"))).expect("quarters");
        (root, quarters)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("mosaic-quarters-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("scratch");
        root
    }

    #[test]
    fn the_first_open_creates_and_names_the_folder_and_later_ones_find_it() {
        let root = scratch("open");
        let install = Install::at_final_path(PathBuf::from(r"C:\Conan"));
        let first = Quarters::at(&root, &install).expect("first open");
        assert!(first.fresh());
        assert_eq!(first.dir(), root.join(install.id()));
        let named: InstallRecord = serde_json::from_slice(&fs::read(first.path(INSTALL_FILE)).expect("read")).expect("parse");
        assert_eq!(named.install, r"C:\Conan");
        assert!(!Quarters::at(&root, &install).expect("second open").fresh());
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_folder_naming_another_install_is_refused() {
        let root = scratch("mismatch");
        let install = Install::at_final_path(PathBuf::from(r"C:\Conan"));
        let dir = root.join(install.id());
        fs::create_dir_all(&dir).expect("dir");
        fs::write(dir.join(INSTALL_FILE), br#"{"install":"D:\\Elsewhere"}"#).expect("plant");
        assert_eq!(Quarters::at(&root, &install).expect_err("refused").code(), Code::DataFolder);
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_sibling_whose_install_is_gone_is_an_orphan_and_retiring_keeps_it() {
        let root = scratch("orphans");
        let here = Quarters::at(&root, &Install::at_final_path(std::env::temp_dir())).expect("here");
        let gone = Install::at_final_path(PathBuf::from(r"C:\definitely\not\here\mosaic-install"));
        let old = Quarters::at(&root, &gone).expect("old");
        let (orphans, problems) = here.orphans();
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(orphans, vec![Orphan { id: gone.id(), install: gone.root().display().to_string(), last_written: None }]);
        let found = here.sibling(&gone.id()).expect("sibling");
        assert_eq!(found, old.dir());
        assert_eq!(here.sibling("not-an-id"), None);
        assert_eq!(here.sibling(&here.dir().file_name().expect("name").to_string_lossy()), None, "never itself");
        let retired = here.retire(&found).expect("retire");
        assert!(retired.exists() && !found.exists());
        assert!(here.orphans().0.is_empty(), "a retired folder is never offered again");
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn every_install_with_quarters_is_kept_and_a_retired_folder_is_not() {
        let root = scratch("kept");
        assert_eq!(kept(&root.join("no-Overwatch-yet")), (Vec::new(), Vec::new()), "no root: none, and no problem");
        let first = Install::at_final_path(std::env::temp_dir());
        let gone = Install::at_final_path(PathBuf::from(r"C:\definitely\not\here\mosaic-install"));
        let here = Quarters::at(&root, &first).expect("first");
        let old = Quarters::at(&root, &gone).expect("gone");
        let (found, problems) = kept(&root);
        assert!(problems.is_empty(), "{problems:?}");
        let mut expected = vec![
            Kept { id: first.id(), dir: here.dir().to_path_buf(), install: first.root().display().to_string() },
            Kept { id: gone.id(), dir: old.dir().to_path_buf(), install: gone.root().display().to_string() },
        ];
        expected.sort_by(|a, b| a.id.cmp(&b.id));
        assert_eq!(found, expected, "an install whose folder is gone is still kept: it's the orphans' to judge");
        here.retire(old.dir()).expect("retire");
        assert_eq!(kept(&root).0.len(), 1, "a retired folder isn't an install");
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn an_entry_that_cannot_be_checked_is_a_problem_never_a_silent_skip() {
        let root = scratch("unreadable");
        let here = Quarters::at(&root, &Install::at_final_path(std::env::temp_dir())).expect("here");
        // A junction to nowhere: listed by the folder, but its metadata can't be read.
        let dangling = root.join("0123456789abcdef0123456789abcdef01234567");
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&dangling)
            .arg(root.join("gone"))
            .output()
            .expect("mklink");
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        let (orphans, problems) = here.orphans();
        assert!(orphans.is_empty());
        assert!(problems.iter().any(|problem| problem.contains(&dangling.display().to_string())), "{problems:?}");
        fs::remove_dir(&dangling).expect("remove the junction");
        fs::remove_dir_all(root).expect("clean up");
    }
}
