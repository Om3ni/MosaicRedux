//! The ledger: the manager's one durable record for an install (`conan-recovery.md` §1).
//! What Mosaic set out to do and how far it had proven itself; never evidence of what
//! happened, which only the world shows. One small `ledger.json`, rewritten whole and
//! atomically (`os::file::replace`). An unreadable ledger is never treated as an empty one
//! (`CLAUDE.md` §4).
//!
//! Slice 2.3 keeps `run` and `last_exit`, and reads `stop`. The other fields of §1.2
//! (`operation`, `countdown`, …) arrive with the slices that write them; a field this manager
//! doesn't know makes the ledger unreadable, never silently dropped.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::calendar::Ticks;
use crate::error::{Code, Error, Result};
use crate::os::file;
use crate::reckoning::ExitClass;

/// The format this manager writes and the newest it reads. Format 2 added `last_exit`; a
/// format-1 ledger reads as one with no exit recorded, and is written back as format 2.
pub const FORMAT: u32 = 2;
/// Every format this manager reads: its own, and format 1, which had no `last_exit`.
const READS: [u32; 2] = [1, FORMAT];
const FILE: &str = "ledger.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ledger {
    pub format: u32,
    /// The install's final path.
    pub install: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<RecordedRun>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<StopRecord>,
    /// How the last run this install's manager knew of ended (`conan-lifecycle.md`,
    /// amendment of 2026-10-25: how a run ended is not a state). Written in the same write
    /// that forgets the run, so it survives a manager restart or upgrade.
    /// Boxed so a fine ledger is no larger to pass around than a failed read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_exit: Option<Box<ExitRecord>>,
}

/// A classified exit, as recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExitRecord {
    pub class: ExitClass,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub pid: u32,
    /// The run's creation time, as FILETIME ticks.
    pub created: u64,
    /// Only for an exit the manager watched (it held the process handle).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<u32>,
    pub recoverable: bool,
    /// When the manager classified it, as FILETIME ticks.
    pub observed: u64,
    /// A crash's record folder (`inquest`), when one was written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crash_record: Option<String>,
}

/// The server run Mosaic knows (§2.1): its identity, its stub's, and its log binding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordedRun {
    pub pid: u32,
    /// Creation time, as FILETIME ticks.
    pub created: u64,
    /// The program's final path.
    pub image: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stub_pid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stub_created: Option<u64>,
    /// The `Log file open` stamp of this run's log, as written there; absent when no log
    /// could be bound, so the exit can't be verified (`log_missing`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_open_stamp: Option<String>,
    /// Where in that log this run's verification starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_offset: Option<u64>,
    pub origin: Origin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum Origin {
    /// Mosaic started it.
    Spawned,
    /// The user told Mosaic to manage a server it found running.
    Adopted,
}

/// A stop Mosaic requested for `run` (§1.2). Written by the stop (slice 3.1); read here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StopRecord {
    pub op_id: String,
    pub requested_at: String,
    pub acknowledged: bool,
}

/// What reading the ledger found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    Fine(Ledger),
    /// The quarters exist but hold no ledger: history was lost, not absent (§1.4).
    Missing,
    /// It exists but can't be read or parsed, or names another install.
    Unreadable(String),
    /// A newer manager wrote it, in a format this one doesn't know.
    Newer(u32),
}

impl Ledger {
    pub fn new(install: String) -> Ledger {
        Ledger { format: FORMAT, install, run: None, stop: None, last_exit: None }
    }
}

pub fn read(dir: &Path, install: &str) -> Read {
    let bytes = match fs::read(dir.join(FILE)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Read::Missing,
        Err(error) => return Read::Unreadable(format!("can't read {FILE}: {error}")),
    };
    let value: Value = match serde_json::from_slice(&bytes) {
        Ok(value) => value,
        Err(error) => return Read::Unreadable(format!("{FILE} isn't valid JSON: {error}")),
    };
    match value.get("format").and_then(Value::as_u64) {
        Some(format) if format > u64::from(FORMAT) => return Read::Newer(format as u32),
        Some(format) if READS.iter().any(|&known| u64::from(known) == format) => {}
        Some(format) => return Read::Unreadable(format!("{FILE} is format {format}, which no manager writes")),
        None => return Read::Unreadable(format!("{FILE} has no format number")),
    }
    match serde_json::from_value::<Ledger>(value) {
        // An older format is a subset of this one, so it's held (and written back) as this one.
        Ok(ledger) if ledger.install == install => Read::Fine(Ledger { format: FORMAT, ..ledger }),
        Ok(ledger) => Read::Unreadable(format!("{FILE} belongs to {}, not {install}", ledger.install)),
        Err(error) => Read::Unreadable(format!("{FILE} doesn't match format {FORMAT}: {error}")),
    }
}

/// Writes the ledger whole. A failure is the caller's result: an operation whose intent
/// can't be recorded doesn't start (§1.3).
pub fn write(dir: &Path, ledger: &Ledger) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(ledger)
        .map_err(|error| Error::new(Code::DataFolder, format!("Can't encode the ledger: {error}")))?;
    file::replace(&dir.join(FILE), &bytes)
        .map_err(|error| error.recode(Code::DataFolder, "Can't write the manager's ledger"))
}

/// Sets an unreadable ledger aside as `ledger.json.unreadable-<utc>`, never deleting it,
/// and starts a fresh one (§1.4 Discard). Returns where the old one went, if there was one.
pub fn discard(dir: &Path, install: &str) -> Result<Option<PathBuf>> {
    let current = dir.join(FILE);
    let kept = match fs::metadata(&current) {
        Ok(_) => {
            let aside = dir.join(format!("{FILE}.unreadable-{}", Ticks::now().compact()));
            fs::rename(&current, &aside).map_err(|error| {
                Error::new(Code::DataFolder, format!("Can't set the unreadable ledger aside: {error}")).with_os_error(&error)
            })?;
            Some(aside)
        }
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => {
            return Err(Error::new(Code::DataFolder, format!("Can't check the ledger: {error}")).with_os_error(&error));
        }
    };
    write(dir, &Ledger::new(install.into()))?;
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::Install;
    use crate::quarters::Quarters;

    const INSTALL: &str = r"C:\Conan";

    fn quarters(name: &str) -> (PathBuf, Quarters) {
        let root = std::env::temp_dir().join(format!("mosaic-ledger-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let quarters = Quarters::at(&root, &Install::at_final_path(PathBuf::from(INSTALL))).expect("quarters");
        (root, quarters)
    }

    fn run() -> RecordedRun {
        RecordedRun {
            pid: 7364,
            created: 134_000_000_000_000_000,
            image: r"C:\Conan\ConanSandbox\Binaries\Win64\ConanSandboxServer-Win64-Shipping.exe".into(),
            stub_pid: Some(7360),
            stub_created: Some(133_999_999_999_000_000),
            log_open_stamp: Some("10/25/26 19:27:36".into()),
            log_offset: Some(42),
            origin: Origin::Adopted,
        }
    }

    #[test]
    fn a_written_ledger_reads_back_and_a_missing_one_is_missing() {
        let (root, quarters) = quarters("round-trip");
        assert_eq!(read(quarters.dir(), INSTALL), Read::Missing);
        let ledger = Ledger { run: Some(run()), ..Ledger::new(INSTALL.into()) };
        write(quarters.dir(), &ledger).expect("write");
        assert_eq!(read(quarters.dir(), INSTALL), Read::Fine(ledger));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_torn_garbage_unknown_or_foreign_ledger_is_unreadable_never_empty() {
        let (root, quarters) = quarters("torn");
        let written = serde_json::to_string(&Ledger { run: Some(run()), ..Ledger::new(INSTALL.into()) }).expect("json");
        for planted in [
            written[..written.len() / 2].to_string(),
            "\u{0}garbage".to_string(),
            r#"{"install":"C:\\Conan"}"#.to_string(),
            r#"{"format":1,"install":"C:\\Conan","operation":{"op_id":"x"}}"#.to_string(),
            r#"{"format":0,"install":"C:\\Conan"}"#.to_string(),
            r#"{"format":1,"install":"D:\\Other"}"#.to_string(),
        ] {
            fs::write(quarters.path(FILE), &planted).expect("plant");
            assert!(matches!(read(quarters.dir(), INSTALL), Read::Unreadable(_)), "{planted}");
        }
        fs::write(quarters.path(FILE), r#"{"format":3,"install":"C:\\Conan"}"#).expect("plant");
        assert_eq!(read(quarters.dir(), INSTALL), Read::Newer(3));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_format_1_ledger_reads_as_one_with_no_exit_and_is_written_back_as_format_2() {
        let (root, quarters) = quarters("format-1");
        let run = serde_json::to_value(run()).expect("run");
        fs::write(quarters.path(FILE), serde_json::json!({"format": 1, "install": INSTALL, "run": run}).to_string()).expect("plant");
        let Read::Fine(ledger) = read(quarters.dir(), INSTALL) else { panic!("a format-1 ledger reads") };
        assert_eq!((ledger.format, ledger.last_exit.as_ref(), ledger.run.as_ref()), (FORMAT, None, Some(&self::run())));
        let exit = ExitRecord {
            class: ExitClass::Crashed,
            reason: Some("exit_code_nonzero".into()),
            pid: 7364,
            created: 134_000_000_000_000_000,
            exit_code: Some(1),
            recoverable: false,
            observed: 134_000_000_100_000_000,
            crash_record: None,
        };
        let next = Ledger { run: None, last_exit: Some(Box::new(exit)), ..ledger };
        write(quarters.dir(), &next).expect("write");
        let written: Value = serde_json::from_slice(&fs::read(quarters.path(FILE)).expect("read")).expect("json");
        assert_eq!(written["format"], 2);
        assert_eq!(read(quarters.dir(), INSTALL), Read::Fine(next));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn discard_sets_the_old_ledger_aside_and_starts_fresh() {
        let (root, quarters) = quarters("discard");
        fs::write(quarters.path(FILE), "torn{").expect("plant");
        let aside = discard(quarters.dir(), INSTALL).expect("discard").expect("set aside");
        assert_eq!(fs::read_to_string(&aside).expect("kept"), "torn{", "never deleted");
        assert_eq!(read(quarters.dir(), INSTALL), Read::Fine(Ledger::new(INSTALL.into())));
        fs::remove_dir_all(root).expect("clean up");
    }
}
