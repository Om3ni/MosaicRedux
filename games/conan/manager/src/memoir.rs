//! The memoir: the Overwatch's own account of what it did, line by line as it happens. Which
//! pipe it opened, which client it refused and why, what it reconciled, what failed. It's
//! diagnostics, for whoever investigates. The journal (`journal.rs`) is the other record:
//! the decision history the GUI shows. Kept in the install's quarters, bounded to five files
//! of 1 MiB (user decision, 2026-10-25), so an Overwatch with no window open is still observable.
//! When the Overwatch has a console, each line is copied there too.

use std::fmt::Display;
use std::io::Write;
use std::sync::{Arc, Mutex};

use crate::calendar::Ticks;
use crate::error::{Code, Error, Result};
use crate::quarters::Quarters;
use crate::rolling::Rolling;

const MAX_BYTES: u64 = 1024 * 1024;
const KEEP: usize = 5;

#[derive(Clone)]
pub struct Memoir {
    inner: Arc<Mutex<Inner>>,
}

struct Inner {
    file: Rolling,
    /// The first failure to write the file, kept so the snapshot can say the record is
    /// incomplete rather than look healthy.
    failure: Option<String>,
}

impl Memoir {
    pub fn open(quarters: &Quarters) -> Result<Memoir> {
        let file = Rolling::open(quarters.dir(), "memoir", "log", MAX_BYTES, KEEP).map_err(|error| {
            Error::new(Code::DataFolder, format!("Can't open the Overwatch's memoir in {}: {error}", quarters.dir().display()))
                .with_os_error(&error)
        })?;
        Ok(Memoir { inner: Arc::new(Mutex::new(Inner { file, failure: None })) })
    }

    /// Records one line, stamped with the time.
    pub fn note(&self, line: impl Display) {
        let line = format!("{} {line}", Ticks::now());
        // The console copy is a courtesy: it may not exist, or may have closed under us
        // (`tests/serve_exit.rs`). The file is the record, so a failed console write is
        // ignored on purpose.
        let _ = writeln!(std::io::stderr().lock(), "{line}");
        // A poisoned lock means a thread panicked while writing; the file is still usable.
        let mut inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Err(error) = inner.file.append(&line)
            && inner.failure.is_none()
        {
            let _ = writeln!(std::io::stderr().lock(), "memoir: can't write the log file: {error}");
            inner.failure = Some(error.to_string());
        }
    }

    /// A memoir in a scratch data folder, for tests of the parts that write to one.
    #[cfg(test)]
    pub(crate) fn scratch(name: &str) -> Memoir {
        let root = std::env::temp_dir().join(format!("mosaic-memoir-{name}-{}", std::process::id()));
        let install = crate::install::Install::at_final_path(std::path::PathBuf::from(format!(r"C:\Scratch\{name}")));
        let quarters = Quarters::at(&root, &install).expect("scratch quarters");
        Memoir::open(&quarters).expect("scratch memoir")
    }

    /// Why the memoir's file is incomplete, if it is.
    pub fn failure(&self) -> Option<String> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).failure.clone()
    }
}
