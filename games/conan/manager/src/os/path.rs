//! Final paths: the one spelling Windows itself resolves a path to. Junctions, short (8.3)
//! names, `.` and `..`, and letter case can't make one folder look like two.

use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::ptr;

use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_NAME_NORMALIZED, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, GetFinalPathNameByHandleW, OPEN_EXISTING, VOLUME_NAME_DOS,
};

use super::{last_error, owned, wide};
use crate::error::{Error, Result};

/// Resolves an existing file or folder to its final path, without the `\\?\` prefix.
/// Opens it with no access rights and every share mode, so it can't disturb a writer.
pub fn final_path(path: &Path) -> Result<PathBuf> {
    let name = wide(path.as_os_str());
    // SAFETY: `name` is a null-terminated wide string that outlives the call.
    let raw = unsafe {
        CreateFileW(
            name.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            ptr::null_mut(),
        )
    };
    if raw == INVALID_HANDLE_VALUE {
        return Err(Error::os("CreateFileW", last_error()).with("path", path.display()));
    }
    let file = owned(raw);
    let mut buffer = vec![0u16; 512];
    loop {
        // SAFETY: the buffer's length is passed, and the handle is open for the call.
        let written = unsafe {
            GetFinalPathNameByHandleW(
                file.as_raw_handle(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                FILE_NAME_NORMALIZED | VOLUME_NAME_DOS,
            )
        } as usize;
        if written == 0 {
            return Err(Error::os("GetFinalPathNameByHandleW", last_error()).with("path", path.display()));
        }
        if written < buffer.len() {
            return Ok(without_verbatim_prefix(OsString::from_wide(&buffer[..written])));
        }
        // Too small: `written` is the size needed, terminator included.
        buffer.resize(written, 0);
    }
}

/// `\\?\C:\x` → `C:\x`; `\\?\UNC\server\share` → `\\server\share`.
fn without_verbatim_prefix(path: OsString) -> PathBuf {
    let text: Vec<u16> = path.encode_wide().collect();
    let unc: Vec<u16> = r"\\?\UNC\".encode_utf16().collect();
    let verbatim: Vec<u16> = r"\\?\".encode_utf16().collect();
    let resolved = if let Some(rest) = text.strip_prefix(unc.as_slice()) {
        r"\\".encode_utf16().chain(rest.iter().copied()).collect()
    } else if let Some(rest) = text.strip_prefix(verbatim.as_slice()) {
        rest.to_vec()
    } else {
        text
    };
    PathBuf::from(OsString::from_wide(&resolved))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_the_verbatim_prefixes() {
        assert_eq!(without_verbatim_prefix(r"\\?\C:\Mosaic".into()), PathBuf::from(r"C:\Mosaic"));
        assert_eq!(without_verbatim_prefix(r"\\?\UNC\box\share\x".into()), PathBuf::from(r"\\box\share\x"));
        assert_eq!(without_verbatim_prefix(r"C:\plain".into()), PathBuf::from(r"C:\plain"));
    }

    #[test]
    fn letter_case_and_dot_segments_resolve_to_one_spelling() {
        let here = std::env::current_dir().expect("current dir");
        let resolved = final_path(&here).expect("final path of the current dir");
        let shouted = PathBuf::from(here.to_string_lossy().to_uppercase()).join(".").join("..").join(
            here.file_name().expect("current dir has a name"),
        );
        assert_eq!(final_path(&shouted).expect("final path of the respelled dir"), resolved);
    }

    #[test]
    fn a_missing_path_is_an_error_not_an_empty_answer() {
        let error = final_path(Path::new(r"C:\definitely\not\here\mosaic")).expect_err("missing path");
        assert_eq!(error.param("call"), Some("CreateFileW"));
    }
}
