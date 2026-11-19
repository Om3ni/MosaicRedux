//! The run's log: binding a server run to its `ConanSandbox*.log` by the `Log file open`
//! stamp, and reading what that run said (`conan-recovery.md` §2,
//! `docs/evidence/conan-run-identity.md`). Never by the file's NTFS times, which tunneling
//! makes lie, and never by its name alone: a refused second launch writes
//! `ConanSandbox_2.log`, and the next boot renames the last run's log to a `-backup-`.

use std::collections::VecDeque;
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
/// The server taking an exit request: within 3 to 430 ms of `WM_CLOSE` in every observed stop
/// (`docs/evidence/conan-official-launcher-shutdown.md`, `conan-start-2026-11-08.md` §2). Its
/// reason, `Win RequestExit`, doesn't name who asked, so where it lies in the log decides.
const EXIT_REQUESTED: &str = "]LogCore: Engine exit requested";
/// The server's own id for a run, written by Unreal's crash handler early in boot:
/// `Session CrashGUID >   UECC-Windows-<32 hex>` between two banner lines
/// (`docs/evidence/conan-run-identity.md`, crash reporting, update of 2026-10-25).
const CRASH_GUID: &str = "Session CrashGUID >";
const CRASH_GUID_PREFIX: &str = "UECC-";
/// A mod the server mounted at boot, as builds before 26672347 said it
/// (`docs/evidence/conan-server-stats-2026-11-19.md` finding 7).
const MOUNTED_MOD: &str = "LogModManager: Mounting mod pak file: ";
/// The same, as build 26672347 says it: `LogModManager: Mod '<name>' (<folder>) mounted
/// successfully from <path>.` (`docs/evidence/conan-mods.md`, update of 2026-11-19).
const MOUNTED_MOD_SINCE: &str = ") mounted successfully from ";
/// The most mounted mods a run's record keeps; far more than any mod list holds.
const MOST_MODS: usize = 512;
/// How many of the run's last lines are kept for its crash record (`conan-recovery.md`
/// §4.10). Each is at most `MAX_LINE`, so the window is bounded.
pub const TAIL_LINES: usize = 200;
/// How long after a process's creation its log may open and still be its log. Observed:
/// 0–2 s; the ceiling is *verify* on a slow boot (`conan-run-identity.md`, 2026-10-25, later).
const BINDING_WINDOW_SECONDS: i64 = 60;
/// Enough of a file to hold its first line.
const FIRST_LINE_BYTES: usize = 512;
/// The most of a log one look reads; the rest waits for the next look. A long run's log is
/// never read whole into memory, and doesn't stall the watch, when the Overwatch reattaches.
const READ_BUDGET: u64 = 64 * 1024 * 1024;
/// How much of the log is read at once.
const CHUNK: usize = 64 * 1024;
/// A longer line is heard by its start only. Every line listened for is a fraction of this,
/// with its marker in the first few hundred bytes.
const MAX_LINE: usize = 4096;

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
    /// Where the latest `Engine exit requested` line at or after the binding's offset begins,
    /// as a byte position in the log. A stop counts it only at or after its own `log_mark`.
    pub exit_requested: Option<u64>,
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
    Ok(opened(path)?.and_then(|(_, stamp)| stamp))
}

/// The file, open, and the stamp on its first line; None when there's no such file.
fn opened(path: &Path) -> Result<Option<(File, Option<String>)>> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(unreadable(path, &error)),
    };
    let mut head = vec![0u8; FIRST_LINE_BYTES];
    let read = file.read(&mut head).map_err(|error| unreadable(path, &error))?;
    let text = String::from_utf8_lossy(&head[..read]);
    let first = text.trim_start_matches('\u{feff}').lines().next().unwrap_or("");
    let stamp = first
        .strip_prefix(OPEN)
        .map(str::trim_end)
        .filter(|stamp| LocalTime::parse_log_stamp(stamp).is_some())
        .map(str::to_string);
    Ok(Some((file, stamp)))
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

/// What a look at the run's log found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    /// Everything the run has said so far: the log was read to its end.
    Said(Said),
    /// Part of a long log is still unread. Nothing may be concluded from it until a later look.
    Behind,
    /// No file carries the run's open stamp.
    NoLog,
}

/// Reads a run's log as it grows, from the start (the ports are announced early in boot),
/// keeping what it has said. It holds a bounded window of the file, never the file.
#[derive(Debug)]
pub struct Tail {
    stamp: String,
    path: PathBuf,
    offset: u64,
    /// Bytes taken in so far.
    cursor: u64,
    /// Where the line held in `partial` began.
    line_start: u64,
    partial: Vec<u8>,
    said: Said,
    /// The last `TAIL_LINES` lines at or after the offset: this run's, never an earlier one's.
    recent: VecDeque<String>,
    crash_guid: Option<String>,
    /// The run's startup report and its latest status report (`sitrep`), at or after the offset.
    startup: Option<crate::sitrep::Startup>,
    status: Option<crate::sitrep::Status>,
    /// The `.pak` paths the run mounted, in order, at or after the offset.
    mounted: Vec<String>,
    budget: u64,
}

impl Tail {
    /// The log stamped `stamp`, to be read from its start; a close counts only at or after
    /// `offset`. None when no file carries the stamp.
    pub fn find(install: &Install, stamp: &str, offset: u64) -> Result<Option<Tail>> {
        Ok(find_by_stamp(install, stamp)?.map(|path| Tail {
            stamp: stamp.to_string(),
            path,
            offset,
            cursor: 0,
            line_start: 0,
            partial: Vec::new(),
            said: Said::default(),
            recent: VecDeque::new(),
            crash_guid: None,
            startup: None,
            status: None,
            mounted: Vec::new(),
            budget: READ_BUDGET,
        }))
    }

    pub fn stamp(&self) -> &str {
        &self.stamp
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The run's last lines read so far, oldest first.
    pub fn recent(&self) -> impl Iterator<Item = &str> {
        self.recent.iter().map(String::as_str)
    }

    /// What the server reported about itself at its boot, once it has.
    pub fn startup(&self) -> Option<&crate::sitrep::Startup> {
        self.startup.as_ref()
    }

    /// The server's latest status report, written every 60 s of its uptime.
    pub fn status(&self) -> Option<&crate::sitrep::Status> {
        self.status.as_ref()
    }

    /// The mod `.pak` files the run mounted at its boot, in the order it mounted them.
    pub fn mounted(&self) -> &[String] {
        &self.mounted
    }

    /// The run's `Session CrashGUID`, once its boot has been read.
    pub fn crash_guid(&self) -> Option<&str> {
        self.crash_guid.as_deref()
    }

    /// Reads on from where the last call stopped, at most the budget.
    pub fn advance(&mut self, install: &Install) -> Result<Heard> {
        let Some(mut file) = self.open(install)? else { return Ok(Heard::NoLog) };
        let length = file.metadata().map_err(|error| unreadable(&self.path, &error))?.len();
        if length < self.cursor {
            return Err(Error::new(Code::OsCall, format!("{} shrank while being read", self.path.display()))
                .with("path", self.path.display()));
        }
        file.seek(SeekFrom::Start(self.cursor)).map_err(|error| unreadable(&self.path, &error))?;
        let mut chunk = vec![0u8; CHUNK];
        let mut left = (length - self.cursor).min(self.budget);
        while left > 0 {
            let want = usize::try_from(left).map_or(CHUNK, |left| left.min(CHUNK));
            let read = file.read(&mut chunk[..want]).map_err(|error| unreadable(&self.path, &error))?;
            if read == 0 {
                break;
            }
            self.take_in(&chunk[..read]);
            left -= read as u64;
        }
        Ok(if self.cursor < length { Heard::Behind } else { Heard::Said(self.said) })
    }

    /// How long the run's log is now, read from the file, not from how far it has been heard:
    /// every line beginning at or after it was written after this call. None when no file
    /// carries the run's stamp.
    pub fn extent(&mut self, install: &Install) -> Result<Option<u64>> {
        let Some(file) = self.open(install)? else { return Ok(None) };
        Ok(Some(file.metadata().map_err(|error| unreadable(&self.path, &error))?.len()))
    }

    /// The run's log, checked by its stamp at every open. A later boot renames it to a
    /// `-backup-` and writes a new `ConanSandbox.log` in its place: the same bytes under
    /// another name, found again by the stamp.
    fn open(&mut self, install: &Install) -> Result<Option<File>> {
        if let Some((file, Some(stamp))) = opened(&self.path)?
            && stamp == self.stamp
        {
            return Ok(Some(file));
        }
        let Some(path) = find_by_stamp(install, &self.stamp)? else { return Ok(None) };
        self.path = path;
        match opened(&self.path)? {
            Some((file, Some(stamp))) if stamp == self.stamp => Ok(Some(file)),
            _ => Err(Error::new(Code::OsCall, format!("{} moved while being found", self.path.display()))
                .with("path", self.path.display())),
        }
    }

    /// Takes in the bytes that follow the cursor, hearing each whole line.
    fn take_in(&mut self, mut bytes: &[u8]) {
        while let Some(end) = bytes.iter().position(|&byte| byte == b'\n') {
            self.hold(&bytes[..end]);
            let line = String::from_utf8_lossy(&self.partial).into_owned();
            self.partial.clear();
            self.hear(&line, self.line_start);
            self.cursor += end as u64 + 1;
            self.line_start = self.cursor;
            bytes = &bytes[end + 1..];
        }
        self.hold(bytes);
        self.cursor += bytes.len() as u64;
    }

    /// Keeps the start of the current line, up to `MAX_LINE`.
    fn hold(&mut self, bytes: &[u8]) {
        let room = MAX_LINE.saturating_sub(self.partial.len());
        self.partial.extend_from_slice(&bytes[..bytes.len().min(room)]);
    }

    fn hear(&mut self, line: &str, at: u64) {
        if line.contains(CLOSED) && at >= self.offset {
            self.said.closed = true;
        }
        if line.contains(EXIT_REQUESTED) && at >= self.offset {
            self.said.exit_requested = Some(at);
        }
        if self.crash_guid.is_none()
            && let Some((_, rest)) = line.split_once(CRASH_GUID)
            && rest.trim().starts_with(CRASH_GUID_PREFIX)
        {
            self.crash_guid = Some(rest.trim().to_string());
        }
        if at >= self.offset {
            if self.recent.len() == TAIL_LINES {
                self.recent.pop_front();
            }
            self.recent.push_back(line.trim_end_matches('\r').to_string());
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
        if at >= self.offset {
            if let Some(report) = crate::sitrep::startup(line) {
                self.startup = Some(report);
            } else if let Some(report) = crate::sitrep::status(line) {
                self.status = Some(report);
            } else if let Some(path) = mounted_path(line)
                && self.mounted.len() < MOST_MODS
            {
                self.mounted.push(path.to_string());
            }
        }
    }
}

/// The `.pak` path a mount line names, in either build's wording.
fn mounted_path(line: &str) -> Option<&str> {
    let line = line.trim_end_matches('\r').trim_end();
    if let Some((_, path)) = line.split_once(MOUNTED_MOD) {
        return Some(path.trim());
    }
    let (head, path) = line.split_once(MOUNTED_MOD_SINCE)?;
    // The sentence's full stop follows the path.
    head.contains("LogModManager: Mod '").then(|| path.strip_suffix('.').unwrap_or(path).trim())
}

fn number_after(line: &str, marker: &str) -> Option<u16> {
    let (_, rest) = line.split_once(marker)?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

fn unreadable(path: &Path, error: &std::io::Error) -> Error {
    Error::file(Code::OsCall, "read", path, error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_mounted_mod_is_read_in_either_build_s_wording() {
        let older = "[2026.11.18-04.39.46:120][  0]LogModManager: Mounting mod pak file: C:\\Mods\\Sigil.pak\r";
        assert_eq!(mounted_path(older), Some(r"C:\Mods\Sigil.pak"));
        let since = "[2026.11.19-10.49.54:124][  0]LogModManager: Mod 'Tot ! Enhanced Sudo 1.3.85' (ModAdmin) mounted successfully from C:\\DSL\\steamapps\\workshop\\content\\440900\\3721090132\\ModAdmin.pak.";
        assert_eq!(mounted_path(since), Some(r"C:\DSL\steamapps\workshop\content\440900\3721090132\ModAdmin.pak"));
        let named_like_it = "[2026.11.19-10.49.54:124][  0]LogTemp: Mod 'X' (Y) mounted successfully from C:\\X.pak.";
        assert_eq!(mounted_path(named_like_it), None, "only the mod manager's line");
        assert_eq!(mounted_path("LogModManager: Validating mod file: C:\\X.pak"), None);
    }

    /// Real lines from a DSL boot (`conan-run-identity.md`, 2026-10-25, later).
    const BOOT: &str = "\u{feff}Log file open, 10/25/26 19:27:36\r\n\
        LogWindows: Custom abort handler registered for crash reporting.\r\n\
        LogInit: Session CrashGUID >====================================================\r\n         Session CrashGUID >   UECC-Windows-0123456789ABCDEF0123456789ABCDEF\r\n         Session CrashGUID >====================================================\r\n\
        [2026.10.25-23.27.42:971][  0]LogNet: Name:GameNetDriver Def:GameNetDriver IpNetDriver_2147480880 IpNetDriver listening on port 7777\r\n\
        [2026.10.25-23.28.05:672][  0]LogServerStats: Startup report. StartupTime=30 Name=Vivarium-Dev Map=ConanSandbox QueryPort=27015 Type=2 Region=1 MaxPlayers=40\r\n";
    const CLOSE: &str = "[2026.10.26-00.31.35:159][870]LogExit: Exiting.\r\n[2026.10.26-00.31.35:192][870]Log file closed, 10/25/26 20:31:35\r\n";
    const STAMP: &str = "10/25/26 19:27:36";

    fn install(name: &str) -> (PathBuf, Install) {
        let root = std::env::temp_dir().join(format!("mosaic-runlog-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let install = Install::at_final_path(root.clone());
        fs::create_dir_all(install.logs()).expect("logs");
        (root, install)
    }

    fn ticks_at_local(stamp: &str) -> Ticks {
        // Find the UTC moment whose local wall clock reads `stamp`. The first step is a
        // guess using today's offset; correcting at the target date handles a DST change
        // between now and the fixture's 10/25/26 stamp.
        let target = LocalTime::parse_log_stamp(stamp).expect("stamp").seconds();
        let now = Ticks::now();
        let local_now = now.local().expect("local").seconds();
        let guess = Ticks((now.0 as i64 + (target - local_now) * 10_000_000) as u64);
        let local_guess = guess.local().expect("local at target date").seconds();
        let corrected = Ticks((guess.0 as i64 + (target - local_guess) * 10_000_000) as u64);
        assert_eq!(corrected.local().expect("corrected local time").seconds(), target);
        corrected
    }

    #[test]
    fn hears_the_ports_and_a_close_only_after_the_offset() {
        let (root, install) = install("said");
        let path = install.logs().join("ConanSandbox.log");
        fs::write(&path, BOOT).expect("boot");
        let mut tail = Tail::find(&install, STAMP, 0).expect("find").expect("found");
        assert_eq!(tail.advance(&install).expect("read"), Heard::Said(Said { game_port: Some(7777), query_port: Some(27015), closed: false, exit_requested: None }));
        append(&path, CLOSE);
        assert!(said(&mut tail, &install).closed);

        // The same file read with an offset past the close: the close is stale (§2.5).
        let length = fs::metadata(&path).expect("meta").len();
        let mut late = Tail::find(&install, STAMP, length).expect("find").expect("found");
        assert_eq!(late.advance(&install).expect("read"), Heard::Said(Said { game_port: Some(7777), query_port: Some(27015), closed: false, exit_requested: None }));
        fs::remove_dir_all(root).expect("clean up");
    }

    /// Real lines from the stop of 2026-11-08 (`conan-start-2026-11-08.md` §2).
    const EXIT_REQUEST: &str = "[2026.11.08-15.52.24:373][  2]LogCore: Engine exit requested (reason: Win RequestExit)\r\n\
        [2026.11.08-15.52.24:373][  3]LogCore: Engine exit requested (reason: EngineExit() was called; note: exit was already requested)\r\n";

    #[test]
    fn hears_where_the_latest_exit_request_begins_and_reads_how_long_the_log_is() {
        let (root, install) = install("exit");
        let path = install.logs().join("ConanSandbox.log");
        fs::write(&path, BOOT).expect("boot");
        let mut tail = Tail::find(&install, STAMP, 0).expect("find").expect("found");
        let mark = tail.extent(&install).expect("extent").expect("the log");
        assert_eq!(mark, BOOT.len() as u64, "the file's length, before anything has been heard");
        assert_eq!(said(&mut tail, &install).exit_requested, None);
        append(&path, EXIT_REQUEST);
        let second = mark + EXIT_REQUEST.find("\r\n").expect("two lines") as u64 + 2;
        assert_eq!(said(&mut tail, &install).exit_requested, Some(second), "the latest of the two");
        // Bound after the request (an adoption, say): the request isn't this binding's.
        let length = fs::metadata(&path).expect("meta").len();
        let mut late = Tail::find(&install, STAMP, length).expect("find").expect("found");
        assert_eq!(said(&mut late, &install).exit_requested, None);
        fs::remove_file(&path).expect("delete");
        assert_eq!(tail.extent(&install).expect("extent"), None, "no file carries the stamp");
        fs::remove_dir_all(root).expect("clean up");
    }

    fn append(path: &Path, text: &str) {
        fs::OpenOptions::new().append(true).open(path).expect("open").write_all(text.as_bytes()).expect("append");
    }

    fn said(tail: &mut Tail, install: &Install) -> Said {
        match tail.advance(install).expect("read") {
            Heard::Said(said) => said,
            other => panic!("expected the whole log, got {other:?}"),
        }
    }

    #[test]
    fn a_long_log_is_read_back_in_bounded_looks_and_concluded_only_at_its_end() {
        let (root, install) = install("long");
        let path = install.logs().join("ConanSandbox.log");
        let filler = "[2026.10.25-23.30.00:000][  1]LogTemp: chatter\r\n".repeat(2_000);
        let overlong = format!("[2026.10.25-23.40.00:000][  2]LogTemp: {}\r\n", "x".repeat(100_000));
        fs::write(&path, format!("{BOOT}{filler}{overlong}{CLOSE}")).expect("log");
        let mut tail = Tail::find(&install, STAMP, 0).expect("find").expect("found");
        tail.budget = 10_000;
        let mut behind = 0;
        let heard = loop {
            match tail.advance(&install).expect("read") {
                Heard::Behind => behind += 1,
                heard => break heard,
            }
            assert!(tail.partial.len() <= MAX_LINE, "an overlong line is held only to its start");
        };
        assert!(behind > 10, "read over many looks, never whole: {behind}");
        assert_eq!(heard, Heard::Said(Said { game_port: Some(7777), query_port: Some(27015), closed: true, exit_requested: None }));
        assert_eq!(tail.crash_guid(), Some("UECC-Windows-0123456789ABCDEF0123456789ABCDEF"));
        let recent: Vec<&str> = tail.recent().collect();
        assert_eq!(recent.len(), TAIL_LINES, "only the last lines are kept");
        assert!(recent.last().is_some_and(|line| line.contains("Log file closed")));
        assert!(recent.iter().all(|line| line.len() <= MAX_LINE));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn the_tail_holds_only_lines_after_the_offset_but_the_crash_guid_comes_from_the_boot() {
        let (root, install) = install("recent");
        let path = install.logs().join("ConanSandbox.log");
        fs::write(&path, BOOT).expect("boot");
        let length = fs::metadata(&path).expect("meta").len();
        append(&path, "[2026.10.25-23.30.00:000][  1]LogTemp: after adoption\r\n");
        let mut tail = Tail::find(&install, STAMP, length).expect("find").expect("found");
        said(&mut tail, &install);
        assert_eq!(tail.recent().collect::<Vec<_>>(), vec!["[2026.10.25-23.30.00:000][  1]LogTemp: after adoption"]);
        assert_eq!(tail.crash_guid(), Some("UECC-Windows-0123456789ABCDEF0123456789ABCDEF"));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_rotated_log_is_followed_by_its_stamp_past_the_new_run_s_log() {
        let (root, install) = install("follow");
        let logs = install.logs();
        fs::write(logs.join("ConanSandbox.log"), BOOT).expect("ours");
        let mut tail = Tail::find(&install, STAMP, 0).expect("find").expect("found");
        assert!(!said(&mut tail, &install).closed);
        // Our run closes; the next boot rotates its log and opens a longer one in its place.
        append(&logs.join("ConanSandbox.log"), CLOSE);
        fs::rename(logs.join("ConanSandbox.log"), logs.join("ConanSandbox-backup-2026.10.26-00.31.35.log")).expect("rotate");
        let newer = format!("\u{feff}Log file open, 10/25/26 21:00:00\r\n{}", "[2026.10.26-01.00.00:000][  0]LogTemp: newer\r\n".repeat(100));
        fs::write(logs.join("ConanSandbox.log"), newer).expect("newer");
        assert!(said(&mut tail, &install).closed, "our close, read from the -backup-");
        assert!(tail.path().ends_with("ConanSandbox-backup-2026.10.26-00.31.35.log"));
        // Our log deleted: nothing carries the stamp.
        fs::remove_file(tail.path()).expect("delete");
        assert_eq!(tail.advance(&install).expect("read"), Heard::NoLog);
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_line_split_across_reads_is_heard_once_whole() {
        let (root, install) = install("split");
        let path = install.logs().join("ConanSandbox.log");
        let (head, tail_text) = BOOT.split_at(BOOT.len() - 40);
        fs::write(&path, head).expect("head");
        let mut tail = Tail::find(&install, STAMP, 0).expect("find").expect("found");
        assert_eq!(said(&mut tail, &install).query_port, None);
        append(&path, tail_text);
        assert_eq!(said(&mut tail, &install).query_port, Some(27015));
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
