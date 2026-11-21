//! The mod list: `ConanSandbox\Mods\modlist.txt`, one absolute `.pak` path per line, read by
//! the server at boot (`docs/evidence/conan-mods.md` finding 1). It is the truth; the Overwatch
//! keeps no second list (`conan-mods.md` §1). The preflight reads it to prove every line
//! resolves before a start; step A4.1 adds what the window edits it by: each line's kind, the
//! file's base, the writer's format, the checks on a wanted list and how a queued list settles
//! (`conan-mods.md`, A4.1's contract). There is never a second reader.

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

impl Unresolved {
    /// Its stable code, as the snapshot carries it.
    pub fn code(&self) -> &'static str {
        match self {
            Unresolved::NotAbsolute => "not_absolute",
            Unresolved::Missing => "missing",
            Unresolved::Unreadable(_) => "unreadable",
        }
    }
}

// ---- the list as the window edits it (`conan-mods.md`, A4.1's contract) ---------------------

/// The `base` of a file that doesn't exist.
pub const ABSENT: &str = "absent";

/// Where a line's mod comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// A path through `\workshop\content\440900\<id>\`: the id is the folder's digits.
    Workshop(String),
    /// Any other path: a cook output, a copy, a file the user pointed at.
    Local,
}

/// What a line's path says it is.
pub fn kind(path: &Path) -> Kind {
    let parts: Vec<String> = path.components().map(|part| part.as_os_str().to_string_lossy().to_lowercase()).collect();
    let found = parts.windows(4).find(|run| run[0] == "workshop" && run[1] == "content" && run[2] == "440900");
    match found {
        Some(run) if !run[3].is_empty() && run[3].bytes().all(|byte| byte.is_ascii_digit()) => Kind::Workshop(run[3].clone()),
        _ => Kind::Local,
    }
}

/// The name a line is shown by until the mod's own `modinfo.json` is read (A4.3): its file's
/// stem.
pub fn shown_name(path: &Path) -> String {
    path.file_stem().map_or_else(|| path.display().to_string(), |stem| stem.to_string_lossy().into_owned())
}

/// A local line's picture (user, 2026-11-20): for a cook output,
/// `<DevKitRoot>\UE4\Saved\Mods\<Mod>\Output\<file>.pak`, the mod's own
/// `<DevKitRoot>\UE4\Content\Mods\<Mod>\preview.png` (`docs/evidence/conan-mods.md`, update of
/// 2026-11-20). None for any other path; whether the file exists is the caller's to ask.
pub fn dev_kit_preview(pak: &Path) -> Option<PathBuf> {
    let parts: Vec<&std::ffi::OsStr> = pak.components().map(|part| part.as_os_str()).collect();
    let folded: Vec<String> = parts.iter().map(|part| part.to_string_lossy().to_lowercase()).collect();
    let at = folded.windows(6).position(|run| run[0] == "ue4" && run[1] == "saved" && run[2] == "mods" && run[4] == "output" && run[5].ends_with(".pak"))?;
    if at + 6 != folded.len() {
        return None;
    }
    let root: PathBuf = parts[..at].iter().collect();
    Some(root.join("UE4").join("Content").join("Mods").join(parts[at + 3]).join("preview.png"))
}

/// The file as read now: its base, for a later edit to be checked against, and its lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub base: String,
    pub entries: Vec<Entry>,
}

/// The install's `modlist.txt` with its base. A file that exists but can't be read is an error,
/// never an empty list (`CLAUDE.md` §4).
pub fn listing(install: &Install) -> Result<Listing> {
    let path = install.modlist();
    match fs::read(&path) {
        Ok(bytes) => {
            let base = base_of(&bytes);
            let text = String::from_utf8(bytes).map_err(|error| {
                Error::new(Code::ModlistUnreadable, format!("{} isn't UTF-8 text: {error}", path.display())).with("path", path.display())
            })?;
            Ok(Listing { base, entries: parse(&text) })
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Listing { base: ABSENT.to_string(), entries: Vec::new() }),
        Err(error) => Err(Error::file(Code::ModlistUnreadable, "read", &path, &error)),
    }
}

/// A file's base: the SHA-1 of its bytes.
pub fn base_of(bytes: &[u8]) -> String {
    sha1_smol::Sha1::from(bytes).digest().to_string()
}

/// The file's bytes for these paths, in the format both installs hold: one path per line, CRLF,
/// a final newline, no byte-order mark (`docs/evidence/conan-mods.md` finding 1).
pub fn render(paths: &[PathBuf]) -> Vec<u8> {
    paths.iter().flat_map(|path| format!("{}\r\n", path.display()).into_bytes()).collect()
}

/// Why a wanted list is refused; each names the line it's about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    NotAbsolute(String),
    NotAPak(String),
    Twice(String),
    /// A line being added doesn't resolve to a readable file: its code and its path.
    Unresolved(&'static str, String),
}

/// Checks the list the window wants against the one the file holds. Every line: absolute, a
/// `.pak`, listed once (compared case-insensitively, as Windows compares paths). A line being
/// added must resolve; a line already listed is kept even when its file is missing.
pub fn check(current: &[Entry], wanted: &[String]) -> std::result::Result<Vec<PathBuf>, Refusal> {
    let known: Vec<String> = current.iter().map(|entry| entry.path.display().to_string().to_lowercase()).collect();
    let mut seen: Vec<String> = Vec::new();
    let mut paths = Vec::new();
    for line in wanted {
        let line = line.trim();
        let path = PathBuf::from(line);
        if !path.is_absolute() {
            return Err(Refusal::NotAbsolute(line.to_string()));
        }
        if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("pak")) {
            return Err(Refusal::NotAPak(line.to_string()));
        }
        let folded = line.to_lowercase();
        if seen.contains(&folded) {
            return Err(Refusal::Twice(line.to_string()));
        }
        if !known.contains(&folded)
            && let Err(why) = resolve(&path)
        {
            return Err(Refusal::Unresolved(why.code(), line.to_string()));
        }
        seen.push(folded);
        paths.push(path);
    }
    Ok(paths)
}

/// What a queued list does when the file may be written again (`conan-config.md` §3.2, as the
/// A4.1 contract applies it to `modlist.txt`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Settling {
    /// The file still holds the base: write the queued list.
    Write,
    /// The file already holds the queued list: nothing to do.
    Already,
    /// The file holds something else: the user chooses.
    Conflict,
}

pub fn settling(queued_base: &str, queued: &[PathBuf], now: &Listing) -> Settling {
    let same = |a: &[PathBuf], b: &[Entry]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.as_os_str().eq_ignore_ascii_case(y.path.as_os_str()));
    if now.base == queued_base {
        Settling::Write
    } else if same(queued, &now.entries) {
        Settling::Already
    } else {
        Settling::Conflict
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

    #[test]
    fn a_workshop_line_is_known_by_its_folder_and_anything_else_is_local() {
        let workshop = Path::new(r"C:\DSL\steamapps\workshop\content\440900\3808258565\VivariumAdminAssets.pak");
        assert_eq!(kind(workshop), Kind::Workshop("3808258565".into()));
        assert_eq!(kind(Path::new(r"D:\Steam\STEAMAPPS\Workshop\Content\440900\42\A.pak")), Kind::Workshop("42".into()));
        assert_eq!(kind(Path::new(r"C:\CEDevKit\UE4\Saved\Mods\Sigil\Output\Sigil.pak")), Kind::Local);
        assert_eq!(kind(Path::new(r"C:\workshop\content\440900\notanid\A.pak")), Kind::Local);
        assert_eq!(kind(Path::new(r"C:\workshop\content\221100\42\A.pak")), Kind::Local, "another game's Workshop");
        assert_eq!(shown_name(workshop), "VivariumAdminAssets");
    }

    #[test]
    fn a_cook_output_s_picture_is_its_mod_s_preview_and_nothing_else_has_one() {
        let cook = Path::new(r"C:\CEDevKit\CEUE5Devkit\UE4\Saved\Mods\VivariumAdminAssets\Output\VivariumAdminAssets.pak");
        assert_eq!(dev_kit_preview(cook), Some(PathBuf::from(r"C:\CEDevKit\CEUE5Devkit\UE4\Content\Mods\VivariumAdminAssets\preview.png")));
        assert_eq!(dev_kit_preview(Path::new(r"D:\Kit\ue4\saved\MODS\Sigil\output\Sigil.pak")), Some(PathBuf::from(r"D:\Kit\UE4\Content\Mods\Sigil\preview.png")));
        assert_eq!(dev_kit_preview(Path::new(r"C:\Steam\workshop\content\440900\42\A.pak")), None);
        assert_eq!(dev_kit_preview(Path::new(r"C:\Kit\UE4\Saved\Mods\A\Output\Staged\A.pak")), None, "only the output's own pak");
        assert_eq!(dev_kit_preview(Path::new(r"C:\Mods\A.pak")), None);
    }

    #[test]
    fn the_file_is_rendered_as_both_installs_hold_it() {
        let paths = [PathBuf::from(r"C:\Mods\A.pak"), PathBuf::from(r"C:\Mods\B.pak")];
        assert_eq!(render(&paths), b"C:\\Mods\\A.pak\r\nC:\\Mods\\B.pak\r\n");
        assert!(render(&[]).is_empty());
        let reread = parse(std::str::from_utf8(&render(&paths)).expect("utf-8"));
        assert_eq!(reread.iter().map(|entry| entry.path.clone()).collect::<Vec<_>>(), paths);
    }

    #[test]
    fn a_wanted_list_is_checked_line_by_line() {
        let folder = std::env::temp_dir().join(format!("mosaic-modlist-check-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("folder");
        let new = folder.join("New.pak");
        fs::write(&new, b"pak").expect("pak");
        let gone = r"C:\Steam\workshop\content\440900\7\Gone.pak";
        let current = vec![Entry { line: 1, path: PathBuf::from(gone) }];
        let wanted = |lines: &[&str]| lines.iter().map(|line| line.to_string()).collect::<Vec<_>>();
        let new_line = new.display().to_string();
        assert_eq!(check(&current, &wanted(&[&new_line, gone])), Ok(vec![new.clone(), PathBuf::from(gone)]), "a listed line may be missing");
        assert_eq!(check(&current, &wanted(&["Mods\\A.pak"])), Err(Refusal::NotAbsolute("Mods\\A.pak".into())));
        assert_eq!(check(&current, &wanted(&[r"C:\Mods\A.zip"])), Err(Refusal::NotAPak(r"C:\Mods\A.zip".into())));
        let upper = new_line.to_uppercase();
        assert_eq!(check(&current, &wanted(&[&new_line, &upper])), Err(Refusal::Twice(upper.clone())));
        let missing = folder.join("Missing.pak").display().to_string();
        assert_eq!(check(&current, &wanted(&[&missing])), Err(Refusal::Unresolved("missing", missing.clone())), "an added line must resolve");
        assert_eq!(check(&current, &[]), Ok(Vec::new()), "an empty list is a list");
        fs::remove_dir_all(folder).expect("clean up");
    }

    #[test]
    fn a_queued_list_is_written_dropped_or_put_to_the_user() {
        let queued = vec![PathBuf::from(r"C:\A.pak"), PathBuf::from(r"C:\B.pak")];
        let listing = |base: &str, lines: &[&str]| Listing {
            base: base.into(),
            entries: lines.iter().enumerate().map(|(index, line)| Entry { line: index + 1, path: PathBuf::from(line) }).collect(),
        };
        assert_eq!(settling("b1", &queued, &listing("b1", &[r"C:\B.pak"])), Settling::Write);
        assert_eq!(settling("b1", &queued, &listing("b2", &[r"c:\a.pak", r"C:\B.pak"])), Settling::Already);
        assert_eq!(settling("b1", &queued, &listing("b2", &[r"C:\B.pak", r"C:\A.pak"])), Settling::Conflict, "order matters");
        assert_eq!(settling(ABSENT, &queued, &listing(ABSENT, &[])), Settling::Write);
        assert_eq!(base_of(b"x"), "11f6ad8ec52a2984abaafd7c3b516503785c2072");
    }
}
