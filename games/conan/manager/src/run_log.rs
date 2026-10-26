//! The run's log: binding a server run to its `ConanSandbox*.log` by the `Log file open`
//! stamp, and reading what that run said (`conan-recovery.md` §2,
//! `docs/evidence/conan-run-identity.md`). Never by the file's NTFS times, which tunneling
//! makes lie, and never by its name alone: a refused second launch writes
//! `ConanSandbox_2.log`, and the next boot renames the last run's log to a `-backup-`.

use std::fs::{self, File};
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::calendar::{LocalTime, Ticks};
use crate::error::{Code, Error, Result};
use crate::install::Install;

const STEM: &str = "conansandbox";
const OPEN: &str = "Log file open, ";
const CLOSED: &str = "]Log file closed, ";
const GAME_DRIVER: &str = "Name:GameNetDriver ";
const GAME_PORT: &str = "IpNetDriver listening on port ";
const STARTUP_REPORT: &str = "LogServerStats: Startup report.";
const QUERY_PORT: &str = " QueryPort=";
/// How long after a process's creation its log may open and still be its log. Observed:
/// 0–2 s; the ceiling is *verify* on a slow boot (`conan-run-identity.md`, 2026-10-25, later).
const BINDING_WINDOW_SECONDS: i64 = 60;
/// Enough of a file to hold its first line.
const FIRST_LINE_BYTES: usize = 512;

/// Where a run's verification starts: its log's open stamp and a byte offset in that log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub open_stamp: String,
    pub offset: u64,
}

/// What a run's log has said so far.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Said {
    /// From `IpNetDriver listening on port N` on the game net driver.
    pub game_port: Option<u16>,
    /// From `LogServerStats: Startup report. … QueryPort=N`.
    pub query_port: Option<u16>,
    /// `Log file closed` appeared after the binding's offset (never before it: §2.5).
    pub closed: bool,
}

/// Every `ConanSandbox*.log` with a readable open stamp, as (path, stamp text).
fn candidates(install: &Install) -> Result<Vec<(PathBuf, String)>> {
    let entries = match fs::read_dir(install.logs()) {
        Ok(entries) => entries,
        // A server that has never booted has no Logs folder.
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(unreadable(&install.logs(), &error)),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| unreadable(&install.logs(), &error))?;
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if !(name.starts_with(STEM) && name.ends_with(".log")) {
            continue;
        }
        if let Some(stamp) = open_stamp(&entry.path())? {
            found.push((entry.path(), stamp));
        }
    }
    found.sort();
    Ok(found)
}

/// The `Log file open` stamp on a file's first line, if it has one.
fn open_stamp(path: &Path) -> Result<Option<String>> {
    let mut head = vec![0u8; FIRST_LINE_BYTES];
    let read = match File::open(path).and_then(|mut file| file.read(&mut head)) {
        Ok(read) => read,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(unreadable(path, &error)),
    };
    let text = String::from_utf8_lossy(&head[..read]);
    let first = text.trim_start_matches('\u{feff}').lines().next().unwrap_or("");
    Ok(first
        .strip_prefix(OPEN)
        .map(str::trim_end)
        .filter(|stamp| LocalTime::parse_log_stamp(stamp).is_some())
        .map(str::to_string))
}

/// The log of the run created at `created`: the candidate whose open stamp is at or after
/// that moment (local, to the second) and within the binding window; the earliest wins.
pub fn find_by_creation(install: &Install, created: Ticks) -> Result<Option<(PathBuf, String)>> {
    let created = created.local()?.seconds();
    let mut best: Option<(i64, PathBuf, String)> = None;
    for (path, stamp) in candidates(install)? {
        let Some(at) = LocalTime::parse_log_stamp(&stamp) else { continue };
        let after = at.seconds() - created;
        if (0..=BINDING_WINDOW_SECONDS).contains(&after) && best.as_ref().is_none_or(|(least, ..)| after < *least) {
            best = Some((after, path, stamp));
        }
    }
    Ok(best.map(|(_, path, stamp)| (path, stamp)))
}

/// The file whose open stamp is the recorded one: `ConanSandbox.log`, or a `-backup-` if
/// the server has been booted again since.
pub fn find_by_stamp(install: &Install, stamp: &str) -> Result<Option<PathBuf>> {
    Ok(candidates(install)?.into_iter().find(|(_, found)| found == stamp).map(|(path, _)| path))
}

/// Reads a run's log as it grows, from the start (the ports are announced early in boot),
/// keeping what it has said.
#[derive(Debug)]
pub struct Tail {
    path: PathBuf,
    offset: u64,
    cursor: u64,
    partial: Vec<u8>,
    said: Said,
}

impl Tail {
    pub fn new(path: PathBuf, offset: u64) -> Tail {
        Tail { path, offset, cursor: 0, partial: Vec::new(), said: Said::default() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads whatever was appended since the last call and returns everything said so far.
    pub fn advance(&mut self) -> Result<Said> {
        let mut file = File::open(&self.path).map_err(|error| unreadable(&self.path, &error))?;
        let length = file.metadata().map_err(|error| unreadable(&self.path, &error))?.len();
        if length < self.cursor {
            return Err(Error::new(Code::OsCall, format!("{} shrank while being read", self.path.display()))
                .with("path", self.path.display()));
        }
        file.seek(SeekFrom::Start(self.cursor)).map_err(|error| unreadable(&self.path, &error))?;
        let mut appended = Vec::new();
        file.take(length - self.cursor).read_to_end(&mut appended).map_err(|error| unreadable(&self.path, &error))?;
        let start = self.cursor - self.partial.len() as u64;
        self.cursor += appended.len() as u64;
        let mut text = std::mem::take(&mut self.partial);
        text.extend_from_slice(&appended);
        let mut line_start = start;
        let mut rest = &text[..];
        while let Some(end) = rest.iter().position(|&byte| byte == b'\n') {
            self.hear(&String::from_utf8_lossy(&rest[..end]), line_start);
            line_start += end as u64 + 1;
            rest = &rest[end + 1..];
        }
        self.partial = rest.to_vec();
        Ok(self.said)
    }

    fn hear(&mut self, line: &str, at: u64) {
        if line.contains(CLOSED) && at >= self.offset {
            self.said.closed = true;
        }
        if line.contains(GAME_DRIVER)
            && let Some(port) = number_after(line, GAME_PORT)
        {
            self.said.game_port = Some(port);
        }
        if line.contains(STARTUP_REPORT)
            && let Some(port) = number_after(line, QUERY_PORT)
        {
            self.said.query_port = Some(port);
        }
    }
}

fn number_after(line: &str, marker: &str) -> Option<u16> {
    let (_, rest) = line.split_once(marker)?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

fn unreadable(path: &Path, error: &std::io::Error) -> Error {
    Error::new(Code::OsCall, format!("Can't read {}: {error}", path.display())).with("path", path.display()).with_os_error(error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Real lines from a DSL boot (`conan-run-identity.md`, 2026-10-25, later).
    const BOOT: &str = "\u{feff}Log file open, 10/25/26 19:27:36\r\n\
        LogWindows: Custom abort handler registered for crash reporting.\r\n\
        [2026.10.25-23.27.42:971][  0]LogNet: Name:GameNetDriver Def:GameNetDriver IpNetDriver_2147480880 IpNetDriver listening on port 7777\r\n\
        [2026.10.25-23.28.05:672][  0]LogServerStats: Startup report. StartupTime=30 Name=Vivarium-Dev Map=ConanSandbox QueryPort=27015 Type=2 Region=1 MaxPlayers=40\r\n";
    const CLOSE: &str = "[2026.10.26-00.31.35:159][870]LogExit: Exiting.\r\n[2026.10.26-00.31.35:192][870]Log file closed, 10/25/26 20:31:35\r\n";

    fn install(name: &str) -> (PathBuf, Install) {
        let root = std::env::temp_dir().join(format!("mosaic-runlog-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let install = Install::at_final_path(root.clone());
        fs::create_dir_all(install.logs()).expect("logs");
        (root, install)
    }

    fn ticks_at_local(stamp: &str) -> Ticks {
        // Find the UTC moment whose local wall clock reads `stamp`, by stepping from now.
        let target = LocalTime::parse_log_stamp(stamp).expect("stamp").seconds();
        let now = Ticks::now();
        let local_now = now.local().expect("local").seconds();
        Ticks((now.0 as i64 + (target - local_now) * 10_000_000) as u64)
    }

    #[test]
    fn hears_the_ports_and_a_close_only_after_the_offset() {
        let (root, install) = install("said");
        let path = install.logs().join("ConanSandbox.log");
        fs::write(&path, BOOT).expect("boot");
        let mut tail = Tail::new(path.clone(), 0);
        assert_eq!(tail.advance().expect("read"), Said { game_port: Some(7777), query_port: Some(27015), closed: false });
        fs::OpenOptions::new().append(true).open(&path).expect("open").write_all(CLOSE.as_bytes()).expect("close");
        assert!(tail.advance().expect("read").closed);

        // The same file read with an offset past the close: the close is stale (§2.5).
        let length = fs::metadata(&path).expect("meta").len();
        let mut late = Tail::new(path, length);
        assert_eq!(late.advance().expect("read"), Said { game_port: Some(7777), query_port: Some(27015), closed: false });
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_line_split_across_reads_is_heard_once_whole() {
        let (root, install) = install("split");
        let path = install.logs().join("ConanSandbox.log");
        let (head, tail_text) = BOOT.split_at(BOOT.len() - 40);
        fs::write(&path, head).expect("head");
        let mut tail = Tail::new(path.clone(), 0);
        assert_eq!(tail.advance().expect("read").query_port, None);
        fs::OpenOptions::new().append(true).open(&path).expect("open").write_all(tail_text.as_bytes()).expect("rest");
        assert_eq!(tail.advance().expect("read").query_port, Some(27015));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn binds_by_open_stamp_never_by_name_and_finds_a_rotated_log() {
        let (root, install) = install("bind");
        let logs = install.logs();
        // An earlier run's rotated log, ours, a refused second launch's, and a non-log.
        fs::write(logs.join("ConanSandbox-backup-2026.10.25-20.09.11.log"), format!("\u{feff}Log file open, 10/25/26 15:42:50\r\n{CLOSE}")).expect("old");
        fs::write(logs.join("ConanSandbox.log"), BOOT).expect("ours");
        fs::write(logs.join("ConanSandbox_2.log"), "\u{feff}Log file open, 10/25/26 19:27:58\r\nServer already running\r\n").expect("refused");
        fs::write(logs.join("ServerCommandLog.log"), "\u{feff}Log file open, 10/25/26 19:27:36\r\n").expect("command log");

        let created = ticks_at_local("10/25/26 19:27:35");
        let (path, stamp) = find_by_creation(&install, created).expect("find").expect("bound");
        assert_eq!((path.file_name().expect("name").to_str(), stamp.as_str()), (Some("ConanSandbox.log"), "10/25/26 19:27:36"));
        // A process created after every log opened has no log.
        assert_eq!(find_by_creation(&install, ticks_at_local("10/25/26 19:30:00")).expect("find"), None);

        // After a later boot rotates our log away, its stamp still finds it.
        fs::rename(logs.join("ConanSandbox.log"), logs.join("ConanSandbox-backup-2026.10.26-00.31.35.log")).expect("rotate");
        let found = find_by_stamp(&install, "10/25/26 19:27:36").expect("find").expect("found");
        assert!(found.ends_with("ConanSandbox-backup-2026.10.26-00.31.35.log"));
        assert_eq!(find_by_stamp(&install, "01/01/26 00:00:00").expect("find"), None, "a missing log is missing");
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn an_install_that_never_booted_has_no_logs_rather_than_an_error() {
        let root = std::env::temp_dir().join(format!("mosaic-runlog-none-{}", std::process::id()));
        assert_eq!(find_by_stamp(&Install::at_final_path(root), "10/25/26 19:27:36").expect("find"), None);
    }
}
