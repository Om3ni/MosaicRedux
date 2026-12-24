//! The slipway: where a new install is laid down before its server is downloaded into it
//! (`build-plan.md`, amendment of 2026-12-24, item 4 and its decided points 1 to 4). A folder is
//! laid only when it's empty, or doesn't exist yet; the lay is marked in the install's quarters,
//! so an Overwatch restarted before the download lands still serves that folder, and nothing else
//! without a stub is ever served. The mark goes once the first download verifies; until then the install is Not installed, stub or no stub.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::error::{Code, Error, Result};
use crate::install::Install;
use crate::quarters::Quarters;
use crate::standing_orders::{self, Branch};

/// In the quarters while the install is laid and its server not yet downloaded.
const MARK: &str = "slipway.json";

/// Lays `path` as a new install on `branch`: the folder is made if it doesn't exist and must be
/// empty if it does. The branch goes into the standing orders for the download to use.
/// `root` is where the Overwatches' quarters live (`quarters::root`).
pub fn lay(root: &Path, path: &Path, branch: Branch) -> Result<(Install, Quarters)> {
    match fs::read_dir(path) {
        Ok(mut entries) => {
            if entries.next().is_some() {
                return Err(Error::new(Code::FolderNotEmpty, format!("{} isn't empty; a new server is only set up in an empty folder", path.display())).with("path", path.display()));
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            fs::create_dir_all(path).map_err(|error| Error::file(Code::InstallUnreadable, "create", path, &error))?;
        }
        Err(error) => return Err(Error::file(Code::InstallUnreadable, "read", path, &error)),
    }
    let install = Install::unbuilt(path)?;
    let quarters = Quarters::at(root, &install)?;
    let orders = standing_orders::read(&quarters)?;
    standing_orders::write(&quarters, &standing_orders::StandingOrders { branch, ..orders })?;
    crate::os::file::replace(&quarters.path(MARK), br#"{"format": 1}"#)?;
    // The quarters were made here, so the Overwatch won't see them as fresh: its first ledger is
    // begun here as it would begin it, and only where there's none.
    let named = install.root().display().to_string();
    if crate::ledger::read(quarters.dir(), &named) == crate::ledger::Read::Missing {
        crate::ledger::write(quarters.dir(), &crate::ledger::Ledger::new(named))?;
    }
    Ok((install, quarters))
}

/// Opens an install to serve: one with its stub, or one laid and still waiting for its server.
pub fn open(root: &Path, path: &Path) -> Result<Install> {
    match Install::open(path) {
        Err(refused) if refused.code() == Code::NotAConanInstall => {
            let Ok(install) = Install::unbuilt(path) else { return Err(refused) };
            // Looked at without making the quarters: a folder that was never laid leaves no trace.
            if marked(&root.join(install.id()).join(MARK))? { Ok(install) } else { Err(refused) }
        }
        other => other,
    }
}

/// Whether the install is laid and waiting for its server.
pub fn laid(quarters: &Quarters) -> Result<bool> {
    marked(&quarters.path(MARK))
}

fn marked(mark: &Path) -> Result<bool> {
    match fs::metadata(mark) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(Error::file(Code::DataFolder, "read", mark, &error)),
    }
}

/// The first download has verified: the install no longer waits on the slipway.
pub fn launched(quarters: &Quarters) -> Result<()> {
    quarters.remove(MARK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_empty_folder_is_laid_and_only_a_laid_one_is_served_without_its_stub() {
        let root = std::env::temp_dir().join(format!("mosaic-slipway-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let kept = root.join("quarters");
        let full = root.join("full");
        fs::create_dir_all(&full).expect("full");
        fs::write(full.join("anything.txt"), b"x").expect("plant");
        assert_eq!(lay(&kept, &full, Branch::Enhanced).expect_err("refused").code(), Code::FolderNotEmpty);
        assert_eq!(open(&kept, &full).expect_err("not laid").code(), Code::NotAConanInstall, "a stubless folder that wasn't laid is never served");
        assert!(!kept.exists(), "and looking leaves no quarters behind");
        let fresh = root.join("fresh");
        let (install, quarters) = lay(&kept, &fresh, Branch::Legacy).expect("lay");
        assert!(laid(&quarters).expect("look"));
        assert!(matches!(crate::ledger::read(quarters.dir(), &install.root().display().to_string()), crate::ledger::Read::Fine(_)), "a first ledger, as a fresh Overwatch begins one");
        assert_eq!(standing_orders::read(&quarters).expect("orders").branch, Branch::Legacy);
        assert_eq!(open(&kept, &fresh).expect("served").root(), install.root());
        launched(&quarters).expect("launched");
        assert_eq!(open(&kept, &fresh).expect_err("no longer laid").code(), Code::NotAConanInstall);
        fs::remove_dir_all(root).expect("clean up");
    }
}
