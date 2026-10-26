//! A bounded, append-only text file that rolls over: `<stem>.<ext>` grows to `max_bytes`,
//! then becomes `<stem>.1.<ext>` while older ones shift up, keeping `keep` files in all and
//! dropping the oldest. The memoir and the journal both roll this way (`CLAUDE.md` §7: logs
//! are bounded).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub struct Rolling {
    dir: PathBuf,
    stem: &'static str,
    ext: &'static str,
    max_bytes: u64,
    keep: usize,
    file: File,
    size: u64,
}

impl Rolling {
    pub fn open(dir: &Path, stem: &'static str, ext: &'static str, max_bytes: u64, keep: usize) -> io::Result<Rolling> {
        let current = dir.join(format!("{stem}.{ext}"));
        let file = OpenOptions::new().create(true).append(true).open(&current)?;
        let size = file.metadata()?.len();
        Ok(Rolling { dir: dir.to_path_buf(), stem, ext, max_bytes, keep: keep.max(1), file, size })
    }

    /// Appends one line and its newline, rolling over first if it wouldn't fit. A line longer
    /// than `max_bytes` gets a file of its own.
    pub fn append(&mut self, line: &str) -> io::Result<()> {
        let bytes = line.len() as u64 + 1;
        if self.size > 0 && self.size + bytes > self.max_bytes {
            self.roll()?;
        }
        self.file.write_all(line.as_bytes())?;
        self.file.write_all(b"\n")?;
        self.file.flush()?;
        self.size += bytes;
        Ok(())
    }

    /// The file `n` rolls back: 0 is the current one.
    pub fn path(&self, n: usize) -> PathBuf {
        match n {
            0 => self.dir.join(format!("{}.{}", self.stem, self.ext)),
            n => self.dir.join(format!("{}.{n}.{}", self.stem, self.ext)),
        }
    }

    fn roll(&mut self) -> io::Result<()> {
        let oldest = self.path(self.keep - 1);
        if self.keep > 1 && oldest.exists() {
            fs::remove_file(&oldest)?;
        }
        for n in (1..self.keep.saturating_sub(1)).rev() {
            if self.path(n).exists() {
                fs::rename(self.path(n), self.path(n + 1))?;
            }
        }
        if self.keep > 1 {
            fs::rename(self.path(0), self.path(1))?;
        } else {
            fs::remove_file(self.path(0))?;
        }
        self.file = OpenOptions::new().create(true).append(true).open(self.path(0))?;
        self.size = 0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rolls_over_keeping_the_newest_files_and_dropping_the_oldest() {
        let dir = std::env::temp_dir().join(format!("mosaic-rolling-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("scratch");
        let mut log = Rolling::open(&dir, "memoir", "log", 10, 3).expect("open");
        for line in ["aaaa", "bbbb", "cccc", "dddd", "eeee"] {
            log.append(line).expect("append");
        }
        // 10 bytes hold two 5-byte lines: [eeee] [cccc dddd] [aaaa bbbb] → the first dropped.
        assert_eq!(fs::read_to_string(log.path(0)).expect("current"), "eeee\n");
        assert_eq!(fs::read_to_string(log.path(1)).expect("previous"), "cccc\ndddd\n");
        assert_eq!(fs::read_to_string(log.path(2)).expect("oldest"), "aaaa\nbbbb\n");
        log.append("ffff").expect("append");
        log.append("gggg").expect("append");
        assert_eq!(fs::read_to_string(log.path(2)).expect("oldest"), "cccc\ndddd\n");
        assert!(!log.path(3).exists(), "never more than `keep` files");
        drop(log);
        // Reopening carries on in the current file, which holds "gggg\n".
        let reopened = Rolling::open(&dir, "memoir", "log", 10, 3).expect("reopen");
        assert_eq!(reopened.size, 5);
        fs::remove_dir_all(dir).expect("clean up");
    }
}
