//! Who a process is: PID + final image path + creation time (`CLAUDE.md` §2). Windows
//! reuses PIDs; it never reuses all three together.

use std::fmt;
use std::path::PathBuf;

use crate::calendar::Ticks;
use crate::error::Result;
use crate::os::path::final_path;
use crate::os::process::{self, Opened};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessIdentity {
    pub pid: u32,
    /// The program's final path.
    pub image: PathBuf,
    pub created: CreationTime,
}

/// When Windows created a process, to its full 100 ns resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct CreationTime(u64);

/// What a recorded identity names now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recheck {
    /// The same process, still running.
    Same,
    /// That process is no longer running.
    Exited,
    /// The PID now belongs to a different process.
    Replaced,
    /// A process has the PID, but Windows won't let this user check which one.
    Inaccessible,
}

impl CreationTime {
    /// From a Windows FILETIME: 100 ns ticks since 1601-01-01 UTC.
    pub fn from_filetime(ticks: u64) -> CreationTime {
        CreationTime(ticks)
    }

    pub fn filetime(self) -> u64 {
        self.0
    }

    pub fn ticks(self) -> Ticks {
        Ticks(self.0)
    }
}

impl fmt::Display for CreationTime {
    /// ISO 8601 in UTC, with all seven fractional digits.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.ticks(), f)
    }
}

/// Checks whether a recorded identity still names the same running process.
pub fn recheck(identity: &ProcessIdentity) -> Result<Recheck> {
    let process = match process::open(identity.pid)? {
        Opened::Open(process) => process,
        Opened::Gone => return Ok(Recheck::Exited),
        Opened::Denied => return Ok(Recheck::Inaccessible),
    };
    if process.times()?.created != identity.created.filetime() {
        return Ok(Recheck::Replaced);
    }
    // Exit first: an exited process's image path can no longer be read.
    if process.has_exited()? {
        return Ok(Recheck::Exited);
    }
    if final_path(&process.image_path()?)? != identity.image {
        return Ok(Recheck::Replaced);
    }
    Ok(Recheck::Same)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_creation_time_prints_as_its_calendar_moment() {
        let created = CreationTime::from_filetime(116_444_736_000_000_000);
        assert_eq!(created.to_string(), created.ticks().to_string());
        assert_eq!(created.to_string(), "1970-01-01T00:00:00.0000000Z");
    }

    fn me() -> ProcessIdentity {
        let Opened::Open(process) = process::open(std::process::id()).expect("open self") else {
            panic!("this process should open");
        };
        ProcessIdentity {
            pid: process.pid(),
            image: final_path(&process.image_path().expect("image")).expect("final image"),
            created: CreationTime::from_filetime(process.times().expect("times").created),
        }
    }

    #[test]
    fn a_live_process_is_the_same() {
        assert_eq!(recheck(&me()).expect("recheck"), Recheck::Same);
    }

    #[test]
    fn a_different_creation_time_means_the_pid_was_reused() {
        let mut other = me();
        other.created = CreationTime::from_filetime(other.created.filetime() - 1);
        assert_eq!(recheck(&other).expect("recheck"), Recheck::Replaced);
    }

    #[test]
    fn a_different_image_means_a_different_process() {
        let mut other = me();
        other.image = PathBuf::from(r"C:\elsewhere\program.exe");
        assert_eq!(recheck(&other).expect("recheck"), Recheck::Replaced);
    }

    #[test]
    fn an_exited_process_is_exited_whether_or_not_its_pid_was_freed() {
        let mut child = std::process::Command::new("cmd").args(["/c", "exit 0"]).spawn().expect("spawn cmd");
        let Opened::Open(process) = process::open(child.id()).expect("open child") else {
            panic!("the child should open");
        };
        let identity = ProcessIdentity {
            pid: process.pid(),
            image: final_path(&process.image_path().expect("image")).expect("final image"),
            created: CreationTime::from_filetime(process.times().expect("times").created),
        };
        child.wait().expect("wait for cmd");
        // Our handle keeps the exited process's record alive: same PID, same time.
        assert_eq!(recheck(&identity).expect("recheck while held"), Recheck::Exited);
        drop(process);
        drop(child);
        // Once released, the PID is either free or someone else's. Never the same.
        assert!(matches!(recheck(&identity).expect("recheck after"), Recheck::Exited | Recheck::Replaced));
    }
}
