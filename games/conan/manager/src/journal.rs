//! The journal: every decision the manager makes about its install, with its reason and
//! facts, as append-only JSON lines (`conan-automation.md` §6, `conan-recovery.md` §3 step
//! 5). It answers "why is my server shown as Foreign?" and, later, "why did it restart at
//! 3 am?". It's the history the GUI shows; the memoir (`memoir.rs`) is the diagnostics.
//! Bounded to ten files of 4 MiB (user decision, 2026-10-25).

use serde::Serialize;
use serde_json::{Map, Value};

use crate::calendar::Ticks;
use crate::error::{Code, Error, Result};
use crate::quarters::Quarters;
use crate::rolling::Rolling;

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
        let file = Rolling::open(quarters.dir(), "journal", "jsonl", MAX_BYTES, KEEP).map_err(|error| {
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
        let line = serde_json::to_string(&Entry { at: Ticks::now().to_string(), event, facts })
            .map_err(|error| Error::new(Code::DataFolder, format!("Can't encode a journal entry: {error}")))?;
        self.file.append(&line).map_err(|error| {
            Error::new(Code::DataFolder, format!("Can't write the journal: {error}")).with_os_error(&error)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::Install;
    use serde_json::json;

    #[test]
    fn each_decision_is_one_json_line_with_its_time_event_and_facts() {
        let root = std::env::temp_dir().join(format!("mosaic-journal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let quarters = Quarters::at(&root, &Install::at_final_path(std::path::PathBuf::from(r"C:\Conan"))).expect("quarters");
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
}
