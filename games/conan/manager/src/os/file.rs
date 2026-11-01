//! Replacing a file whole without truncating the old content in place
//! (`conan-recovery.md` §1.3). A reported `ReplaceFileW` error can move or remove the
//! target name; its caller must reread the actual file before another decision.
//! The new content is written beside it as
//! `<name>.new` and flushed to disk, then swapped in with `ReplaceFileW` (or moved into place
//! with write-through when there's nothing to replace yet).

use std::ffi::OsString;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW, ReplaceFileW};

use super::{last_error, wide};
use crate::error::{Code, Error, Result};

pub fn replace(path: &Path, content: &[u8]) -> Result<()> {
    let staged = staged(path);
    let failed = |doing: &str, error: std::io::Error| {
        Error::new(Code::OsCall, format!("Can't {doing} {}: {error}", staged.display()))
            .with("path", staged.display())
            .with_os_error(&error)
    };
    let mut file = File::create(&staged).map_err(|error| failed("create", error))?;
    file.write_all(content).map_err(|error| failed("write", error))?;
    // FlushFileBuffers: the new content is on disk before it can replace the old.
    file.sync_all().map_err(|error| failed("flush", error))?;
    drop(file);
    let (target, source) = (wide(path.as_os_str()), wide(staged.as_os_str()));
    if path.exists() {
        // SAFETY: two null-terminated paths that outlive the call; no backup file.
        let replaced = unsafe {
            ReplaceFileW(target.as_ptr(), source.as_ptr(), std::ptr::null(), 0, std::ptr::null(), std::ptr::null())
        };
        if replaced == 0 {
            return Err(Error::os("ReplaceFileW", last_error()).with("path", path.display()));
        }
    } else {
        // SAFETY: two null-terminated paths that outlive the call.
        if unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
            return Err(Error::os("MoveFileExW", last_error()).with("path", path.display()));
        }
    }
    Ok(())
}

/// `ledger.json` → `ledger.json.new`.
fn staged(path: &Path) -> PathBuf {
    let mut name: OsString = path.as_os_str().to_owned();
    name.push(".new");
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("mosaic-file-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("scratch folder");
        folder
    }

    #[test]
    fn writes_a_new_file_and_replaces_an_existing_one_leaving_no_staged_copy() {
        let folder = scratch("replace");
        let path = folder.join("ledger.json");
        replace(&path, b"first").expect("create");
        assert_eq!(std::fs::read(&path).expect("read"), b"first");
        replace(&path, b"second").expect("replace");
        assert_eq!(std::fs::read(&path).expect("read"), b"second");
        assert!(!staged(&path).exists(), "the staged copy was swapped in, not left behind");
        std::fs::remove_dir_all(folder).expect("clean up");
    }

    #[test]
    fn a_failed_write_is_an_error_and_leaves_the_old_file() {
        let folder = scratch("fail");
        let path = folder.join("ledger.json");
        replace(&path, b"kept").expect("create");
        // A folder where the staged file must go makes its creation fail.
        std::fs::create_dir(staged(&path)).expect("block the staged name");
        assert!(replace(&path, b"lost").is_err());
        assert_eq!(std::fs::read(&path).expect("read"), b"kept");
        std::fs::remove_dir_all(folder).expect("clean up");
    }
}
