//! The assay: what the world's files on disk say about the last save. Two tests, both read
//! only as far as the install goes: whether `game_0.db-wal` or `-shm` lie beside the world,
//! and `PRAGMA integrity_check` on a copy of it (`conan-lifecycle.md` §4.5,
//! `conan-recovery.md` §4.2 and its amendment of 2026-10-26, item 2).
//!
//! The copy is made in the install's quarters, never in the game's folders, and removed
//! after the check. An integrity check alone proves nothing about game state (the
//! force-killed world passes it, `docs/evidence/conan-saves.md` finding 4): it is the last
//! of the clean-exit checks, never a substitute for them.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rusqlite::{Connection, ErrorCode};

use crate::error::{Code, Error, Result};
use crate::install::Install;
use crate::quarters::Quarters;

const FOLDER: &str = "assay";
const COMPANIONS: [&str; 2] = ["-wal", "-shm"];
/// The most problems `integrity_check` is asked to list; enough to say what's wrong.
const MOST_PROBLEMS: u32 = 20;

/// What the integrity check on a copy found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Assay {
    /// `integrity_check` answered `ok`.
    Sound,
    /// The check ran and found the database damaged, or not a database at all.
    Failed(Vec<String>),
    /// The copy or the check couldn't be made: nothing is known about the world.
    Unreadable(String),
    /// A server from the install ran (or may have) around the copy, or the world or its
    /// companions changed while it was copied: something may have it open.
    WorldInUse,
}

impl Assay {
    /// The exit's reason when the world isn't proven sound.
    pub fn refusal(&self) -> Option<&'static str> {
        match self {
            Assay::Sound => None,
            Assay::Failed(_) => Some("integrity_failed"),
            Assay::Unreadable(_) => Some("integrity_unreadable"),
            Assay::WorldInUse => Some("world_in_use"),
        }
    }
}

/// An assay and what tidying up after it couldn't do. A copy that can't be removed never
/// changes what the check found.
#[derive(Debug)]
pub struct Assayed {
    pub assay: Assay,
    pub problems: Vec<String>,
}

/// A SQLite database's `-wal` and `-shm`, beside it.
pub fn companions(db: &Path) -> [PathBuf; 2] {
    COMPANIONS.map(|suffix| {
        let mut name = db.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    })
}

/// `game_0.db-wal` or `-shm` beside the world. A check that can't be made is an error, never
/// a "no" (`CLAUDE.md` §4).
pub fn wal_present(install: &Install) -> Result<bool> {
    for companion in companions(&install.world()) {
        if exists(&companion)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Copies the world into the quarters under `name` and runs `integrity_check` on the copy.
/// `occupied` says whether a server from the install may have the world open now
/// (`census::world_occupied`); it's asked before the copy and again after it, so a server
/// that started in between is caught (`conan-recovery.md`, amendment of 2026-10-26, item 2).
pub fn world(install: &Install, quarters: &Quarters, name: &str, occupied: impl Fn() -> Result<bool>) -> Assayed {
    let folder = quarters.path(FOLDER);
    let copy = folder.join(format!("game_0-{name}.db"));
    let assay = match copy_unchanged(install, &folder, &copy, occupied) {
        Ok(true) => check(&copy),
        Ok(false) => Assay::WorldInUse,
        Err(error) => Assay::Unreadable(error.to_string()),
    };
    let problems = std::iter::once(copy.clone()).chain(companions(&copy)).filter_map(|path| remove(&path).err()).collect();
    Assayed { assay, problems }
}

/// Copies the world to `copy`. False if a server from the install may have had it open, or
/// the world or its companions changed meanwhile.
fn copy_unchanged(install: &Install, folder: &Path, copy: &Path, occupied: impl Fn() -> Result<bool>) -> Result<bool> {
    let world = install.world();
    if occupied()? {
        return Ok(false);
    }
    let before = state(&world)?;
    if wal_present(install)? {
        return Ok(false);
    }
    fs::create_dir_all(folder).map_err(|error| Error::file(Code::DataFolder, "create", folder, &error))?;
    fs::copy(&world, copy).map_err(|error| Error::file(Code::OsCall, "copy the world to", copy, &error))?;
    Ok(state(&world)? == before && !wal_present(install)? && !occupied()?)
}

/// The world's size and last write, to tell whether it changed while it was copied.
fn state(world: &Path) -> Result<(u64, SystemTime)> {
    let meta = fs::metadata(world).map_err(|error| Error::file(Code::OsCall, "read", world, &error))?;
    let modified = meta.modified().map_err(|error| Error::file(Code::OsCall, "read the write time of", world, &error))?;
    Ok((meta.len(), modified))
}

/// Opened read-write, as the saves design opens its copies: it's the manager's own copy, and
/// SQLite may need to create its companions beside it to read a WAL-mode database.
fn check(copy: &Path) -> Assay {
    let answers = Connection::open(copy).and_then(|connection| {
        let mut statement = connection.prepare(&format!("PRAGMA integrity_check({MOST_PROBLEMS})"))?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<Vec<String>>>()
    });
    match answers {
        Ok(answers) if answers == ["ok"] => Assay::Sound,
        Ok(answers) => Assay::Failed(answers),
        Err(rusqlite::Error::SqliteFailure(error, detail))
            if matches!(error.code, ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) =>
        {
            Assay::Failed(vec![detail.unwrap_or_else(|| error.to_string())])
        }
        Err(error) => Assay::Unreadable(format!("integrity_check on {} failed: {error}", copy.display())),
    }
}

fn exists(path: &Path) -> Result<bool> {
    match fs::metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(Error::file(Code::OsCall, "check", path, &error)),
    }
}

fn remove(path: &Path) -> std::result::Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("can't remove the assay copy {}: {error}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch install holding only a world, and its quarters.
    struct Bench {
        root: PathBuf,
        install: Install,
        quarters: Quarters,
    }

    impl Bench {
        fn new(name: &str) -> Bench {
            let root = std::env::temp_dir().join(format!("mosaic-assay-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            let folder = root.join("install");
            fs::create_dir_all(folder.join(r"ConanSandbox\Saved")).expect("install layout");
            fs::write(folder.join(crate::install::STUB), b"").expect("stub");
            let install = Install::open(&folder).expect("install");
            let quarters = Quarters::at(&root.join("data"), &install).expect("quarters");
            Bench { root, install, quarters }
        }

        fn world(&self) -> PathBuf {
            self.install.world()
        }

        /// A real WAL-mode SQLite world with one table, closed cleanly.
        fn sound_world(&self) {
            let connection = Connection::open(self.world()).expect("create world");
            connection.pragma_update(None, "journal_mode", "wal").expect("wal mode");
            connection.execute_batch("CREATE TABLE actor_position (id INTEGER PRIMARY KEY); INSERT INTO actor_position VALUES (1);").expect("table");
            connection.close().expect("close cleanly");
        }

        fn copies_left(&self) -> usize {
            fs::read_dir(self.quarters.path(FOLDER)).map(|entries| entries.count()).unwrap_or(0)
        }
    }

    fn vacant() -> Result<bool> {
        Ok(false)
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn a_sound_world_passes_and_its_copy_is_removed() {
        let bench = Bench::new("sound");
        bench.sound_world();
        let assayed = world(&bench.install, &bench.quarters, "op-1", vacant);
        assert_eq!((assayed.assay, assayed.problems), (Assay::Sound, Vec::new()));
        assert_eq!(bench.copies_left(), 0);
        assert!(!wal_present(&bench.install).expect("check"), "the install's world is left as it was");
    }

    #[test]
    fn a_file_that_isnt_a_database_fails_rather_than_reading_as_empty() {
        let bench = Bench::new("garbage");
        fs::write(bench.world(), vec![0x5A_u8; 8192]).expect("plant");
        let assayed = world(&bench.install, &bench.quarters, "op-1", vacant);
        assert!(matches!(assayed.assay, Assay::Failed(_)), "{:?}", assayed.assay);
        assert_eq!(assayed.assay.refusal(), Some("integrity_failed"));
        assert_eq!(bench.copies_left(), 0);
    }

    #[test]
    fn a_damaged_page_fails() {
        let bench = Bench::new("damaged");
        bench.sound_world();
        let mut bytes = fs::read(bench.world()).expect("read world");
        // Past the 100-byte header, inside the first page's b-tree: a table whose cells no
        // longer make sense.
        for byte in &mut bytes[100..400] {
            *byte = 0xFF;
        }
        fs::write(bench.world(), bytes).expect("damage");
        assert!(matches!(world(&bench.install, &bench.quarters, "op-1", vacant).assay, Assay::Failed(_)));
    }

    #[test]
    fn a_missing_world_is_unreadable_never_sound() {
        let bench = Bench::new("missing");
        let assay = world(&bench.install, &bench.quarters, "op-1", vacant).assay;
        assert!(matches!(assay, Assay::Unreadable(_)), "{assay:?}");
        assert_eq!(assay.refusal(), Some("integrity_unreadable"));
    }

    #[test]
    fn companions_beside_the_world_mean_it_is_in_use() {
        let bench = Bench::new("in-use");
        bench.sound_world();
        let [wal, _] = companions(&bench.world());
        fs::write(wal, b"").expect("plant");
        assert!(wal_present(&bench.install).expect("check"));
        assert_eq!(world(&bench.install, &bench.quarters, "op-1", vacant).assay, Assay::WorldInUse);
        assert_eq!(bench.copies_left(), 0);
    }

    #[test]
    fn a_server_running_from_the_install_refuses_the_copy() {
        let bench = Bench::new("occupied");
        bench.sound_world();
        assert_eq!(world(&bench.install, &bench.quarters, "op-1", || Ok(true)).assay, Assay::WorldInUse);
        assert_eq!(bench.copies_left(), 0);
    }

    #[test]
    fn a_server_that_starts_during_the_copy_refuses_it() {
        let bench = Bench::new("started");
        bench.sound_world();
        let asked = std::cell::Cell::new(0);
        let starts_after_the_first_look = || {
            asked.set(asked.get() + 1);
            Ok(asked.get() > 1)
        };
        assert_eq!(world(&bench.install, &bench.quarters, "op-1", starts_after_the_first_look).assay, Assay::WorldInUse);
        assert_eq!(asked.get(), 2, "asked before and after the copy");
        assert_eq!(bench.copies_left(), 0);
    }

    #[test]
    fn a_census_that_cant_be_taken_is_unreadable_never_sound() {
        let bench = Bench::new("blind");
        bench.sound_world();
        let failing = || Err(Error::new(Code::OsCall, "the process list can't be read"));
        assert!(matches!(world(&bench.install, &bench.quarters, "op-1", failing).assay, Assay::Unreadable(_)));
    }
}
