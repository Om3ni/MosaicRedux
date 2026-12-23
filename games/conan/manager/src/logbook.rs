//! The logbook: the Logs screen's two readouts, read in pieces (`ui-spec.md`, amendment of
//! 2026-11-22, the Logs screen; the original app's `LogsView`). The server's own log, as its
//! console, and SteamCMD's `logs\console_log.txt`, where SteamCMD writes every line it prints,
//! timestamped (seen 2026-11-22). Only these known files, never a path a window names
//! (`CLAUDE.md` §8). The window can't read a file, so it asks for the next piece from where it
//! left off; each piece fits one conduit message.
//!
//! A file is known by its path and its creation time: a log rotated into a `-backup-` and written
//! anew under the same name has a new creation time, so a reader starts over rather than reading the
//! new file from the old one's offset.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::error::{Code, Error, Result};

/// How far back a first read starts: the original's cap (the user, 2026-11-22: "the last ~160 KB").
pub const FIRST_READ: u64 = 160 * 1024;
/// The most text one piece carries, so it fits a 64 KiB conduit message with its framing.
pub const PIECE: u64 = 40 * 1024;

/// Where a reader is: which file, and how far into it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub file: String,
    pub offset: u64,
}

/// One piece of a log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    pub place: Place,
    /// The file isn't the one the reader had, or shrank: whatever was shown is from another file.
    pub restarted: bool,
    /// More is there already, past this piece.
    pub more: bool,
}

/// How a reader reads: how far back from the end a first read starts, and the most text a piece
/// takes from the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reach {
    pub back: u64,
    pub piece: u64,
}

/// The Logs screen's console: the last 160 KB, then on, 40 KB at most a piece.
pub const CONSOLE: Reach = Reach { back: FIRST_READ, piece: PIECE };

/// The next piece of `path` after `from`; None when there's no such file (yet).
pub fn read(path: &Path, from: Option<&Place>) -> Result<Option<Piece>> {
    read_with(path, from, CONSOLE)
}

/// The next piece of `path` after `from`, read as `reach` says; None when there's no such file (yet).
pub fn read_with(path: &Path, from: Option<&Place>, reach: Reach) -> Result<Option<Piece>> {
    let failed = |doing: &str, error: std::io::Error| Error::file(Code::DataFolder, doing, path, &error);
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(failed("open", error)),
    };
    let meta = file.metadata().map_err(|error| failed("read the size of", error))?;
    let born = meta.created().map_err(|error| failed("read when it was made,", error))?;
    let born = born.duration_since(UNIX_EPOCH).map_err(|_| Error::new(Code::DataFolder, format!("{} says it was made before 1970", path.display())))?.as_nanos();
    let identity = format!("{}|{born}", path.display());
    let size = meta.len();
    let (start, restarted) = match from {
        Some(place) if place.file == identity && place.offset <= size => (place.offset, false),
        Some(_) => (size.saturating_sub(reach.back), true),
        None => (size.saturating_sub(reach.back), false),
    };
    let take = (size - start).min(reach.piece);
    file.seek(SeekFrom::Start(start)).map_err(|error| failed("seek in", error))?;
    let mut bytes = Vec::new();
    (&mut file).take(take).read_to_end(&mut bytes).map_err(|error| failed("read", error))?;
    // A first read starts at the beginning of a line; every piece ends at the end of one, unless a
    // single line is longer than a piece.
    let mut skipped = 0;
    if (from.is_none() || restarted)
        && start > 0
        && let Some(newline) = bytes.iter().position(|&byte| byte == b'\n')
    {
        skipped = newline + 1;
    }
    let mut end = bytes.len();
    if start + take < size
        && let Some(newline) = bytes.iter().rposition(|&byte| byte == b'\n')
        && newline + 1 > skipped
    {
        end = newline + 1;
    }
    let text = String::from_utf8_lossy(&bytes[skipped..end]).replace('\r', "");
    let offset = start + end as u64;
    Ok(Some(Piece { text, place: Place { file: identity, offset }, restarted, more: offset < size }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A fresh folder for one test, and the log's path in it.
    pub(crate) fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("mosaic-logbook-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        dir.join("ConanSandbox.log")
    }

    #[test]
    fn a_log_is_read_on_from_where_the_reader_left_off() {
        let path = scratch("on");
        assert_eq!(read(&path, None).expect("none"), None, "no file yet is no piece");
        std::fs::write(&path, "one\r\ntwo\r\n").expect("write");
        let first = read(&path, None).expect("read").expect("piece");
        assert_eq!((first.text.as_str(), first.restarted, first.more), ("one\ntwo\n", false, false));
        let again = read(&path, Some(&first.place)).expect("read").expect("piece");
        assert_eq!(again.text, "", "nothing new");
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).expect("open");
        std::io::Write::write_all(&mut file, b"three\r\n").expect("append");
        drop(file);
        assert_eq!(read(&path, Some(&again.place)).expect("read").expect("piece").text, "three\n");
        std::fs::remove_dir_all(path.parent().expect("dir")).expect("clean up");
    }

    #[test]
    fn a_first_read_starts_near_the_end_on_a_line_and_comes_in_pieces() {
        let path = scratch("big");
        let line = "x".repeat(99) + "\n";
        std::fs::write(&path, line.repeat(4000)).expect("write");
        let first = read(&path, None).expect("read").expect("piece");
        assert!(first.text.starts_with('x') && first.text.ends_with('\n') && first.more, "a whole line, and more to come");
        assert!(first.text.len() as u64 <= PIECE);
        let mut total = first.text.len() as u64;
        let mut place = first.place;
        loop {
            let next = read(&path, Some(&place)).expect("read").expect("piece");
            total += next.text.len() as u64;
            place = next.place;
            if !next.more {
                break;
            }
        }
        assert!(total <= FIRST_READ && total > FIRST_READ - 200, "{total}");
        std::fs::remove_dir_all(path.parent().expect("dir")).expect("clean up");
    }

    #[test]
    fn a_file_made_anew_or_shrunk_starts_over() {
        let path = scratch("anew");
        std::fs::write(&path, "old run\n".repeat(10)).expect("write");
        let first = read(&path, None).expect("read").expect("piece");
        let shrunk = Place { file: first.place.file.clone(), offset: first.place.offset + 1000 };
        assert!(read(&path, Some(&shrunk)).expect("read").expect("piece").restarted, "shorter than the reader's place");
        let other = Place { file: "another file|1".into(), offset: 3 };
        let anew = read(&path, Some(&other)).expect("read").expect("piece");
        assert!(anew.restarted && anew.text.starts_with("old run"));
        std::fs::remove_dir_all(path.parent().expect("dir")).expect("clean up");
    }
}
