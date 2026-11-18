//! The mod list: `ConanSandbox\Mods\modlist.txt`, one absolute `.pak` path per line, read by
//! the server at boot (`docs/evidence/conan-mods.md` finding 1). It is the truth; the Overwatch
//! keeps no second list (`conan-mods.md` §1). Slice 4.1 reads it to prove every line resolves
//! before a start. 9.1 extends this reader (Workshop and local entries); there is never a second.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::error::{Code, Error, Result};
use crate::install::Install;

/// One mod line, as written, with its line number (from 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub line: usize,
    pub path: PathBuf,
}

/// Why a line doesn't lead to a mod the server could read.
#[derive(Debug)]
pub enum Unresolved {
    /// Not an absolute path: the only form observed (finding 1). What the server makes of any
    /// other is unknown, so it isn't guessed.
    NotAbsolute,
    Missing,
    /// It exists but can't be opened for reading, or isn't a file.
    Unreadable(String),
}

/// The install's mod lines. None: there's no `modlist.txt`, so the server boots without mods.
/// A file that exists but can't be read is an error, never an empty list (`CLAUDE.md` §4).
pub fn read(install: &Install) -> Result<Option<Vec<Entry>>> {
    let path = install.modlist();
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(Error::file(Code::ModlistUnreadable, "read", &path, &error)),
    };
    let text = String::from_utf8(bytes).map_err(|error| {
        Error::new(Code::ModlistUnreadable, format!("{} isn't UTF-8 text: {error}", path.display())).with("path", path.display())
    })?;
    Ok(Some(parse(&text)))
}

/// Every non-blank line, after a byte-order mark and each line's carriage return.
fn parse(text: &str) -> Vec<Entry> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    text.split('\n')
        .enumerate()
        .map(|(index, line)| (index + 1, line.strip_suffix('\r').unwrap_or(line)))
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(line, path)| Entry { line, path: PathBuf::from(path) })
        .collect()
}

/// Whether the line leads to a file that can be opened for reading.
pub fn resolve(path: &Path) -> std::result::Result<(), Unresolved> {
    if !path.is_absolute() {
        return Err(Unresolved::NotAbsolute);
    }
    match fs::File::open(path).and_then(|file| file.metadata()) {
        Ok(meta) if meta.is_file() => Ok(()),
        Ok(_) => Err(Unresolved::Unreadable("it isn't a file".into())),
        Err(error) if error.kind() == ErrorKind::NotFound => Err(Unresolved::Missing),
        Err(error) => Err(Unresolved::Unreadable(error.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_numbered_as_written_and_blank_ones_skipped() {
        let entries = parse("\u{feff}C:\\Mods\\A.pak\r\n\r\n   \r\nC:\\Workshop\\440900\\3808258565\\B.pak\r\n");
        assert_eq!(
            entries,
            vec![
                Entry { line: 1, path: PathBuf::from(r"C:\Mods\A.pak") },
                Entry { line: 4, path: PathBuf::from(r"C:\Workshop\440900\3808258565\B.pak") },
            ]
        );
        assert_eq!(parse("C:\\A.pak"), vec![Entry { line: 1, path: PathBuf::from(r"C:\A.pak") }]);
        assert!(parse("").is_empty());
    }

    #[test]
    fn a_line_resolves_only_to_a_readable_file_at_an_absolute_path() {
        let folder = std::env::temp_dir().join(format!("mosaic-modlist-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("folder");
        let pak = folder.join("Mod.pak");
        fs::write(&pak, b"pak").expect("pak");
        assert!(resolve(&pak).is_ok());
        assert!(matches!(resolve(Path::new("Mod.pak")), Err(Unresolved::NotAbsolute)));
        assert!(matches!(resolve(Path::new(r"C:Mod.pak")), Err(Unresolved::NotAbsolute)), "drive-relative");
        assert!(matches!(resolve(Path::new(r"*Mod.pak")), Err(Unresolved::NotAbsolute)));
        assert!(matches!(resolve(&folder.join("Gone.pak")), Err(Unresolved::Missing)));
        assert!(matches!(resolve(&folder), Err(Unresolved::Unreadable(_))), "a folder isn't a mod");
        fs::remove_dir_all(folder).expect("clean up");
    }
}
