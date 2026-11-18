//! The inquest: Mosaic's own record of a crash (`conan-recovery.md` §4.10). The server's
//! crash reporting can't be relied on (no `Saved\Crashes\` after a real unclean exit,
//! `docs/evidence/conan-run-identity.md` finding 6), so when a run dies (it Crashed, or a
//! stop Mosaic asked for didn't see it out cleanly: `Exit::died`) the Overwatch writes down
//! everything it knows: the run's identity, its exit code and what it
//! means, the facts the class was drawn from, the totals the run died with, the server's own
//! crash id, and the run's last log lines. One folder per crash,
//! `crashes\<run created, UTC>-<pid>\` in the install's quarters; the newest `KEEP` are kept.
//!
//! First version (slice 2.3, user decision 2026-10-25); the operations under way joined in 4.3.
//! Two parts of §4.10 join with the slices that make them possible (`build-plan.md`, amendment of
//! 2026-11-08, slice 4.3 opening): the countdown with 10.1, which brings countdowns, and the
//! trailing vitals window (`vitals.jsonl`) with 10.4, which reads it.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::calendar::Ticks;
use crate::error::Result;
use crate::ledger::RecordedRun;
use crate::os::file;
use crate::os::process::Process;
use crate::quarters::{self, Quarters};
use crate::reckoning::{Exit, Sighting};
use crate::run_log::Tail;

const FOLDER: &str = "crashes";
const RECORD: &str = "crash.json";
const LOG_TAIL: &str = "log-tail.log";
/// A record still being written; renamed into place whole.
const PARTIAL: &str = ".partial";
/// Records kept. Older ones are pruned, and each pruning is journaled (§4.10).
pub const KEEP: usize = 20;
/// The format of `crash.json`, for whatever reads it later. 2 adds
/// `classification.exit_requested`: the run's log shows its exit requested, whoever asked
/// (`conan-recovery.md`, amendment of 2026-11-08, an exit requested outside Mosaic). 3 adds
/// `under_way`: the stop, start and restart on record when the run died (amendment of
/// 2026-11-08, slice 4.3 opening, item 6).
const FORMAT: u32 = 3;
const TICKS_PER_SECOND: f64 = 10_000_000.0;
/// A record folder's name begins with the run's creation time as `Ticks::compact` writes it
/// (`d` is a digit), then `-` and the PID: `2026-10-26T01-36-28Z-28488`.
const NAMED_AT: &str = "dddd-dd-ddTdd-dd-ddZ-";

/// The last look at a watched run, through the handle held at its exit: the totals it died
/// with, when it died, and what the look before saw of its window and ports.
#[derive(Debug, Clone)]
pub struct LastSeen {
    exited: Option<u64>,
    facts: Value,
}

impl LastSeen {
    pub fn take(sighting: &Sighting, process: &Process) -> LastSeen {
        let times = process.times();
        let exited = times.as_ref().ok().map(|times| times.exited).filter(|&exited| exited != 0);
        let cpu = times.map(|times| json!({"kernel_seconds": seconds(times.kernel), "user_seconds": seconds(times.user)}));
        let io = process.io().map(|io| {
            json!({
                "read_bytes": io.read_bytes,
                "write_bytes": io.write_bytes,
                "other_bytes": io.other_bytes,
                "read_ops": io.read_ops,
                "write_ops": io.write_ops,
                "other_ops": io.other_ops,
            })
        });
        let facts = json!({
            "control_window": sighting.control_window,
            "udp_ports": sighting.udp_ports,
            "cpu": reading(cpu),
            "io": reading(io),
        });
        LastSeen { exited, facts }
    }
}

/// What the inquest is told.
pub struct Inquiry<'a> {
    pub run: &'a RecordedRun,
    pub exit: &'a Exit,
    /// The run's log, if it was found.
    pub tail: Option<&'a Tail>,
    /// Only for an exit the Overwatch watched.
    pub last_seen: Option<LastSeen>,
    /// The operations on record when it died, `{stop, start, restart}`, as the snapshot shows
    /// them; each null when none was under way.
    pub under_way: Value,
}

pub struct Recorded {
    pub path: PathBuf,
    /// Older records removed to keep `KEEP`.
    pub pruned: Vec<PathBuf>,
    /// What couldn't be pruned; never a reason to lose the new record.
    pub problems: Vec<String>,
}

/// Writes the crash record for a run, once: a repeat for the same run (a classification
/// retried after its ledger write failed) finds it already in place.
pub fn record(quarters: &Quarters, inquiry: Inquiry<'_>) -> Result<Recorded> {
    let folder = quarters.path(FOLDER);
    let name = record_name(inquiry.run);
    let path = folder.join(&name);
    if !exists(&path)? {
        let partial = folder.join(format!("{name}{PARTIAL}"));
        // Left by an interrupted write of this same record.
        if exists(&partial)? {
            fs::remove_dir_all(&partial).map_err(|error| quarters::unusable(&partial, "clear", &error))?;
        }
        fs::create_dir_all(&partial).map_err(|error| quarters::unusable(&partial, "create", &error))?;
        file::replace(&partial.join(RECORD), &quarters::to_json(&findings(&inquiry))?)?;
        if let Some(tail) = inquiry.tail {
            let lines: String = tail.recent().map(|line| format!("{line}\r\n")).collect();
            file::replace(&partial.join(LOG_TAIL), lines.as_bytes())?;
        }
        fs::rename(&partial, &path).map_err(|error| quarters::unusable(&partial, "rename", &error))?;
    }
    let (pruned, problems) = prune(&folder);
    Ok(Recorded { path, pruned, problems })
}

fn findings(inquiry: &Inquiry<'_>) -> Value {
    let (run, exit) = (inquiry.run, inquiry.exit);
    let exited = inquiry.last_seen.as_ref().and_then(|seen| seen.exited);
    json!({
        "format": FORMAT,
        "observed": Ticks::now().to_string(),
        "run": {
            "pid": run.pid,
            "created": Ticks(run.created).to_string(),
            "image": run.image,
            "origin": run.origin,
            "stub_pid": run.stub_pid,
            "log": inquiry.tail.map(|tail| tail.path().display().to_string()),
            "log_open_stamp": run.log_open_stamp,
        },
        "crash_guid": inquiry.tail.and_then(Tail::crash_guid),
        "exit": {
            "watched": inquiry.last_seen.is_some(),
            "exit_code": exit.exit_code,
            "exit_code_hex": exit.exit_code.map(|code| format!("0x{code:08X}")),
            "meaning": exit.exit_code.and_then(meaning),
            "exited": exited.map(|at| Ticks(at).to_string()),
            "uptime_seconds": exited.map(|at| seconds(at.saturating_sub(run.created))),
        },
        "classification": {
            "class": exit.class,
            "reason": exit.reason,
            "recoverable": exit.recoverable,
            "stop_requested": exit.stop_requested,
            "exit_requested": exit.exit_requested,
            "log_closed": exit.log_closed,
            "world_files_left": exit.world_files_left,
        },
        "last_seen": inquiry.last_seen.as_ref().map(|seen| seen.facts.clone()),
        "under_way": inquiry.under_way.clone(),
        "log_tail": inquiry.tail.map(|tail| json!({
            "file": LOG_TAIL,
            "lines": tail.recent().count(),
            "after_offset": run.log_offset,
        })),
    })
}

/// Windows' own names for the status codes a crashed process exits with (`ntstatus.h`).
/// Any other code is recorded as a number, never guessed at.
fn meaning(code: u32) -> Option<&'static str> {
    Some(match code {
        0x8000_0003 => "breakpoint (STATUS_BREAKPOINT)",
        0xC000_0005 => "access violation (STATUS_ACCESS_VIOLATION)",
        0xC000_0017 => "out of memory (STATUS_NO_MEMORY)",
        0xC000_001D => "illegal instruction (STATUS_ILLEGAL_INSTRUCTION)",
        0xC000_0094 => "integer divide by zero (STATUS_INTEGER_DIVIDE_BY_ZERO)",
        0xC000_00FD => "stack overflow (STATUS_STACK_OVERFLOW)",
        0xC000_013A => "ended by Ctrl+C or its console closing (STATUS_CONTROL_C_EXIT)",
        0xC000_0374 => "heap corruption (STATUS_HEAP_CORRUPTION)",
        0xC000_0409 => "fail-fast: stack buffer overrun or a fatal error report (STATUS_STACK_BUFFER_OVERRUN)",
        _ => return None,
    })
}

fn record_name(run: &RecordedRun) -> String {
    format!("{}-{}", Ticks(run.created).compact(), run.pid)
}

/// Whether a name is a record folder's, as `record_name` writes it. Anything else under
/// `crashes\` isn't the inquest's: never counted, never pruned.
fn is_record_name(name: &str) -> bool {
    let Some((at, pid)) = name.split_at_checked(NAMED_AT.len()) else { return false };
    let shaped = at.chars().zip(NAMED_AT.chars()).all(|(seen, shape)| match shape {
        'd' => seen.is_ascii_digit(),
        literal => seen == literal,
    });
    shaped && !pid.is_empty() && pid.chars().all(|c| c.is_ascii_digit())
}

/// Keeps the newest `KEEP` records. Their names begin with the run's creation time in UTC,
/// so they sort oldest first.
fn prune(folder: &Path) -> (Vec<PathBuf>, Vec<String>) {
    let (mut pruned, mut problems) = (Vec::new(), Vec::new());
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) => return (pruned, vec![format!("can't list {}: {error}", folder.display())]),
    };
    let mut records = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                problems.push(format!("can't read an entry of {}: {error}", folder.display()));
                continue;
            }
        };
        if !is_record_name(&entry.file_name().to_string_lossy()) {
            continue;
        }
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => records.push(entry.path()),
            Ok(_) => {}
            Err(error) => problems.push(format!("can't check {}: {error}", entry.path().display())),
        }
    }
    records.sort();
    let excess = records.len().saturating_sub(KEEP);
    for old in records.into_iter().take(excess) {
        match fs::remove_dir_all(&old) {
            Ok(()) => pruned.push(old),
            Err(error) => problems.push(format!("can't prune {}: {error}", old.display())),
        }
    }
    (pruned, problems)
}

fn exists(path: &Path) -> Result<bool> {
    fs::exists(path).map_err(|error| quarters::unusable(path, "check", &error))
}

/// A fact that couldn't be read is recorded as such; it never costs the record its others.
fn reading(fact: Result<Value>) -> Value {
    fact.unwrap_or_else(|error| json!({"unreadable": error.to_string()}))
}

fn seconds(ticks: u64) -> f64 {
    ticks as f64 / TICKS_PER_SECOND
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::Origin;
    use crate::reckoning::ExitClass;

    fn run(created: u64) -> RecordedRun {
        RecordedRun {
            pid: 7364,
            created,
            image: r"C:\Conan\ConanSandbox\Binaries\Win64\ConanSandboxServer-Win64-Shipping.exe".into(),
            stub_pid: None,
            stub_created: None,
            log_open_stamp: None,
            log_offset: None,
            origin: Origin::Adopted,
        }
    }

    const CRASHED: Exit = Exit {
        class: ExitClass::Crashed,
        reason: Some("exit_code_nonzero"),
        exit_code: Some(0xC000_0005),
        recoverable: false,
        stop_requested: false,
        forced: false,
        exit_requested: Some(false),
        log_closed: Some(false),
        world_files_left: Some(true),
    };

    #[test]
    fn a_crash_is_recorded_once_with_what_its_exit_code_means() {
        let (root, quarters) = Quarters::scratch("inquest-once");
        let run = run(134_000_000_000_000_000);
        let recorded = record(&quarters, Inquiry { run: &run, exit: &CRASHED, tail: None, last_seen: None, under_way: Value::Null }).expect("record");
        let written: Value = serde_json::from_slice(&fs::read(recorded.path.join(RECORD)).expect("read")).expect("json");
        assert_eq!(written["exit"]["exit_code_hex"], json!("0xC0000005"));
        assert_eq!(written["exit"]["meaning"], json!("access violation (STATUS_ACCESS_VIOLATION)"));
        assert_eq!(written["classification"]["world_files_left"], json!(true));
        assert_eq!((written["format"].clone(), written["classification"]["exit_requested"].clone()), (json!(3), json!(false)));
        assert_eq!(written["under_way"], Value::Null);
        assert_eq!(written["log_tail"], Value::Null, "no log was found, and none is invented");
        // A retry finds it in place and leaves it as written.
        let again = record(&quarters, Inquiry { run: &run, exit: &CRASHED, tail: None, last_seen: None, under_way: Value::Null }).expect("again");
        assert_eq!(again.path, recorded.path);
        assert_eq!(fs::read(again.path.join(RECORD)).expect("read"), serde_json::to_vec_pretty(&written).expect("json"));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn only_the_newest_records_are_kept() {
        let (root, quarters) = Quarters::scratch("inquest-prune");
        let mut paths = Vec::new();
        for n in 0..KEEP as u64 + 2 {
            let run = run(134_000_000_000_000_000 + n * 10_000_000);
            paths.push(record(&quarters, Inquiry { run: &run, exit: &CRASHED, tail: None, last_seen: None, under_way: Value::Null }).expect("record"));
        }
        let last = paths.last().expect("the last");
        assert_eq!(last.pruned.len(), 1, "one over the limit each time");
        assert!(!paths[0].path.exists() && !paths[1].path.exists(), "the oldest go");
        assert!(paths[2].path.exists() && last.path.exists());
        assert_eq!(fs::read_dir(quarters.path(FOLDER)).expect("list").count(), KEEP);
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn only_record_folders_are_counted_or_pruned() {
        let (root, quarters) = Quarters::scratch("inquest-strangers");
        let folder = quarters.path(FOLDER);
        fs::create_dir_all(&folder).expect("folder");
        // Not the inquest's: a folder someone put here, a stray file shaped like a record's
        // name, a folder whose name is almost one, and an unfinished record.
        let strangers = ["0000-notes", "2026-10-26T01-36-28Z-1", "2026-10-26T01-36-28Z-", "2026-10-26T01-36-28Z-77.partial"];
        fs::create_dir(folder.join(strangers[0])).expect("stranger");
        fs::write(folder.join(strangers[1]), b"").expect("stray file");
        fs::create_dir(folder.join(strangers[2])).expect("almost");
        fs::create_dir(folder.join(strangers[3])).expect("partial");
        let mut kept = Vec::new();
        for n in 0..KEEP as u64 {
            let run = run(134_000_000_000_000_000 + n * 10_000_000);
            kept.push(record(&quarters, Inquiry { run: &run, exit: &CRASHED, tail: None, last_seen: None, under_way: Value::Null }).expect("record"));
        }
        assert!(kept.iter().all(|recorded| recorded.pruned.is_empty()), "the strangers never count toward the limit");
        assert!(strangers.iter().all(|name| folder.join(name).exists()), "and are never removed");
        assert!(is_record_name("2026-10-26T01-36-28Z-28488"));
        assert!(!is_record_name("2026-10-26T01-36-28Z-28488x") && !is_record_name("2026-1O-26T01-36-28Z-1"));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn an_unknown_exit_code_is_a_number_never_a_guess() {
        assert_eq!(meaning(1), None);
        assert_eq!(meaning(0xC000_00FD), Some("stack overflow (STATUS_STACK_OVERFLOW)"));
    }
}
