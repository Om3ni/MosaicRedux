//! The journal: every decision the Overwatch makes about its install, with its reason and
//! facts, as append-only JSON lines (`conan-automation.md` §6, `conan-recovery.md` §3 step
//! 5). It answers "why is my server shown as Foreign?" and, later, "why did it restart at
//! 3 am?". It's the history the GUI shows; the memoir (`memoir.rs`) is the diagnostics.
//! Bounded to ten files of 4 MiB (user decision, 2026-10-25). It's read back too: `op_status`
//! finds an ended operation's `op_done` here (`conan-recovery.md` §5).

use std::fs;
use std::io::ErrorKind;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::calendar::Ticks;
use crate::error::{Code, Error, Result};
use crate::quarters::Quarters;
use crate::rolling::Rolling;

/// The journal's file in the quarters: `journal.jsonl`, rolled to numbered copies.
pub const STEM: &str = "journal";
pub const EXT: &str = "jsonl";

const MAX_BYTES: u64 = 4 * 1024 * 1024;
const KEEP: usize = 10;

pub struct Journal {
    file: Rolling,
}

#[derive(Serialize)]
struct Entry<'a> {
    at: String,
    event: &'a str,
    #[serde(flatten)]
    facts: Map<String, Value>,
}

impl Journal {
    pub fn open(quarters: &Quarters) -> Result<Journal> {
        let file = Rolling::open(quarters.dir(), STEM, EXT, MAX_BYTES, KEEP).map_err(|error| {
            Error::new(Code::DataFolder, format!("Can't open the journal in {}: {error}", quarters.dir().display()))
                .with_os_error(&error)
        })?;
        Ok(Journal { file })
    }

    /// Records one decision. `facts` is an object of what drove it.
    pub fn record(&mut self, event: &str, facts: Value) -> Result<()> {
        let facts = match facts {
            Value::Object(facts) => facts,
            Value::Null => Map::new(),
            other => Map::from_iter([("facts".to_string(), other)]),
        };
        // A fact named like the entry's own keys would write a line with the key twice, and the
        // reader would keep one: refused, so the caller's mistake is seen.
        if let Some(key) = ["at", "event"].into_iter().find(|key| facts.contains_key(*key)) {
            return Err(Error::new(Code::DataFolder, format!("A journal fact can't be named `{key}`: the entry's own key ({event})")));
        }
        let line = serde_json::to_string(&Entry { at: Ticks::now().to_string(), event, facts })
            .map_err(|error| Error::new(Code::DataFolder, format!("Can't encode a journal entry: {error}")))?;
        self.file.append(&line).map_err(|error| {
            Error::new(Code::DataFolder, format!("Can't write the journal: {error}")).with_os_error(&error)
        })
    }

    /// The newest `event` entry whose `key` holds `value`, from the current file back through
    /// the rolled ones; None when no file holds one. A file that exists but can't be read, or a
    /// line that names `value` but isn't JSON, is an error: what it holds isn't known, and is
    /// never taken for "not there" (`CLAUDE.md` §4).
    pub fn newest(&self, event: &str, key: &str, value: &str) -> Result<Option<Map<String, Value>>> {
        let mut found = None;
        self.scan(value, |entry| {
            let it = entry.get("event").and_then(Value::as_str) == Some(event) && entry.get(key).and_then(Value::as_str) == Some(value);
            if it {
                found = Some(entry);
            }
            it
        })?;
        Ok(found)
    }

    /// The newest `count` `event` entries, oldest first, from the current file back through the
    /// rolled ones, by the same rules as `newest`.
    pub fn latest(&self, event: &str, count: usize) -> Result<Vec<Map<String, Value>>> {
        let mut found = Vec::new();
        if count == 0 {
            return Ok(found);
        }
        let needle = format!("\"event\":\"{event}\"");
        self.scan(&needle, |entry| {
            if entry.get("event").and_then(Value::as_str) == Some(event) {
                found.push(entry);
            }
            found.len() >= count
        })?;
        found.reverse();
        Ok(found)
    }

    /// Hands `take` each entry whose line holds `needle`, newest first, until it says it's done.
    fn scan(&self, needle: &str, mut take: impl FnMut(Map<String, Value>) -> bool) -> Result<()> {
        for n in 0..KEEP {
            let path = self.file.path(n);
            let text = match fs::read_to_string(&path) {
                Ok(text) => text,
                // Fewer files than the journal may keep have been written so far.
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(Error::new(Code::DataFolder, format!("Can't read the journal file {}: {error}", path.display())).with_os_error(&error));
                }
            };
            // Only a line naming the needle can be one; the rest aren't parsed.
            for line in text.lines().rev().filter(|line| line.contains(needle)) {
                let entry: Map<String, Value> = serde_json::from_str(line).map_err(|error| {
                    Error::new(Code::DataFolder, format!("A line of the journal file {} isn't JSON: {error}", path.display()))
                })?;
                if take(entry) {
                    return Ok(());
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_fact_named_like_the_entry_s_own_keys_is_refused() {
        let (root, quarters) = Quarters::scratch("journal-reserved");
        let mut journal = Journal::open(&quarters).expect("open");
        assert!(journal.record("schedule_skipped", json!({"at": "21:11"})).is_err());
        assert!(journal.record("schedule_skipped", json!({"event": "x"})).is_err());
        assert!(journal.record("schedule_skipped", json!({"slot": "21:11"})).is_ok());
        std::fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn each_decision_is_one_json_line_with_its_time_event_and_facts() {
        let (root, quarters) = Quarters::scratch("journal");
        let mut journal = Journal::open(&quarters).expect("open");
        journal.record("reconciled", json!({"state": "foreign", "pid": 7364})).expect("record");
        journal.record("adopted", Value::Null).expect("record");
        let text = std::fs::read_to_string(quarters.path("journal.jsonl")).expect("read");
        let lines: Vec<Value> = text.lines().map(|line| serde_json::from_str(line).expect("json line")).collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["event"], json!("reconciled"));
        assert_eq!(lines[0]["state"], json!("foreign"));
        assert!(lines[0]["at"].as_str().expect("at").ends_with('Z'));
        assert_eq!(lines[1]["event"], json!("adopted"));
        std::fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn the_newest_matching_entry_is_found_back_through_rolled_files_and_a_torn_one_is_an_error() {
        let (root, quarters) = Quarters::scratch("journal-newest");
        let mut journal = Journal::open(&quarters).expect("open");
        journal.record("op_done", json!({"op_id": "stop-1", "n": 1})).expect("record");
        journal.record("op_done", json!({"op_id": "stop-1", "n": 2})).expect("record");
        journal.record("stop_requested", json!({"op_id": "stop-2"})).expect("record");
        let found = journal.newest("op_done", "op_id", "stop-1").expect("read").expect("found");
        assert_eq!(found["n"], json!(2), "the newest");
        assert_eq!(journal.newest("op_done", "op_id", "stop-2").expect("read"), None, "another event of that op isn't it");
        assert_eq!(journal.newest("op_done", "op_id", "stop-9").expect("read"), None);
        // An older, rolled file is searched too.
        let rolled = journal.file.path(1);
        std::fs::write(&rolled, format!("{}\n", json!({"at": "x", "event": "op_done", "op_id": "start-1"}))).expect("plant a rolled file");
        assert!(journal.newest("op_done", "op_id", "start-1").expect("read").is_some());
        // A line naming the op that isn't JSON leaves its outcome unknown, never absent.
        std::fs::write(&rolled, "{\"event\":\"op_done\",\"op_id\":\"start-1\"\n").expect("plant a torn line");
        assert!(journal.newest("op_done", "op_id", "start-1").is_err());
        std::fs::remove_file(&rolled).expect("unplant");
        let latest = journal.latest("op_done", 5).expect("read");
        assert_eq!(latest.iter().map(|entry| entry["n"].clone()).collect::<Vec<_>>(), vec![json!(1), json!(2)], "oldest first");
        assert_eq!(journal.latest("op_done", 1).expect("read")[0]["n"], json!(2), "the newest when fewer are asked");
        std::fs::remove_dir_all(root).expect("clean up");
    }
}
