//! The hold: where an install's worlds are stowed (`conan-saves.md`; its amendments of
//! 2026-10-25 and 2026-11-18). The one module that knows which files make up a Conan world
//! (saves §1): `game_0.db`, with its `-wal` and `-shm` when present. Everything else in
//! `ConanSandbox\Saved` is someone else's, and Conan's own backups are only ever read.
//!
//! A slot is a folder in `<install>\Mosaic-Backups\` holding one world and its `manifest.json`.
//! It's made in a staging folder, `.incoming-<op_id>`, and renamed to its name last, so a slot
//! that exists is whole; an interrupted one is left as a staging folder, listed as incomplete
//! and removed only by an explicit delete (`conan-recovery.md` §4.4).
//!
//! Two ways in: a **capture** copies the world, which stays where it is (the snapshot after a
//! stop, a manual capture); a **stow** moves it, file by file, so the world is never in neither
//! place (the snapshot before a mount or a wipe). A stow resumes itself: its staging folder is
//! named by its operation, and moving what's left is always safe.
//!
//! The rules about when (only while nothing runs from the install, one operation at a time)
//! belong to the watchkeeper; this module does the file work and says what it found. Pure of
//! policy, so it's tested without a server.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::assay::{self, Assay};
use crate::calendar::Ticks;
use crate::error::{Code, Error, Result};
use crate::install::Install;

/// The slots folder, beside the server so it travels with it (saves §2), and on the world's
/// volume so a stow is a move (saves amendment of 2026-11-18, item 1).
pub const FOLDER: &str = "Mosaic-Backups";
/// After-stop slots kept; older ones are pruned by their manifest's trigger (saves decision 1).
pub const KEEP_AFTER_STOP: usize = 20;
const MANIFEST: &str = "manifest.json";
const MANIFEST_FORMAT: u32 = 1;
const STAGING: &str = ".incoming-";
/// The game a manifest names (saves §2).
const GAME: &str = "conan_exiles";
/// Conan's rolling backups and its pre-upgrade snapshot, in `ConanSandbox\Saved`
/// (`docs/evidence/conan-saves.md` findings 2 and 5).
const ROLLING_PREFIX: &str = "game_0_backup_";
const UPGRADE_PREFIX: &str = "game_0_upgrade_tags_";
const DB: &str = ".db";
/// The file a mount's source is copied to, beside the world, before anything is moved.
const INCOMING_WORLD: &str = "game_0.db.incoming-";
/// The archive of Conan's own backups, inside the slots folder (saves amendment of 2026-11-18,
/// later still): copies, never the files Conan keeps and restores from.
const ARCHIVE: &str = "conan-archive";
/// How an archived copy is named: the kind of backup, then when Conan wrote it.
const ARCHIVED_ROLLING: &str = "game_0_backup ";
const ARCHIVED_UPGRADE: &str = "game_0_upgrade_tags ";

/// Why a slot was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum Trigger {
    /// Someone asked for it, by name.
    Manual,
    /// After a stop the Overwatch verified, or a clean exit from outside Mosaic. Pruned to the
    /// newest `KEEP_AFTER_STOP`.
    AfterStop,
    /// The world a mount replaced, moved here first. Never pruned.
    BeforeMount,
    /// The world a wipe removed, moved here first. Never pruned.
    BeforeWipe,
    /// A copy of the world before an update (`conan-automation.md`, A4.2c's contract, item 2).
    /// Never pruned (saves §3).
    BeforeUpdate,
}

impl Trigger {
    fn prefix(self) -> &'static str {
        match self {
            Trigger::Manual => "manual",
            Trigger::AfterStop => "after-stop",
            Trigger::BeforeMount => "before-mount",
            Trigger::BeforeWipe => "before-wipe",
            Trigger::BeforeUpdate => "before-update",
        }
    }
}

/// What a slot's world was found to be when it was made (`integrity_check` on the slot's own
/// copy, which folds a `-wal` into it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum SlotCheck {
    Sound,
    /// The check ran and found the world damaged. The slot is kept: it may be the only copy.
    Failed,
    /// The check couldn't be made.
    Unreadable,
}

/// A slot's `manifest.json` (saves §2). Written last, so a slot with one is whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Manifest {
    pub format: u32,
    pub game: String,
    /// The server build the world was saved under, from `appmanifest_443030.acf`; null when it
    /// couldn't be read, which a mount asks to confirm.
    pub server_build: Option<String>,
    /// ISO 8601 UTC.
    pub captured_at: String,
    pub trigger: Trigger,
    /// The operation that made it.
    pub op_id: String,
    /// For an after-stop slot: the stop it follows was verified, or the exit was clean.
    pub verified_stop: Option<bool>,
    /// The files the slot holds, by name.
    pub files: Vec<String>,
    pub check: SlotCheck,
    /// What the check listed when it failed, or why it couldn't be made.
    pub check_detail: Vec<String>,
}

/// A slot, as made or as listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub name: String,
    pub manifest: Manifest,
}

/// One of Conan's own copies of the world, which is only ever read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConanBackup {
    pub file: String,
    pub upgrade: bool,
    pub modified: Ticks,
    pub size: u64,
}

/// Everything in the hold, newest first, and what couldn't be read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Listing {
    pub slots: Vec<Slot>,
    /// Staging folders left by an interrupted capture or stow: never slots.
    pub incomplete: Vec<String>,
    /// Folders without a readable manifest, with why: not slots (saves §6).
    pub unreadable: Vec<(String, String)>,
    pub conan_backups: Vec<ConanBackup>,
    /// The archived copies of Conan's backups, newest first.
    pub archive: Vec<ConanBackup>,
}

/// What one pass of the archive did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Archived {
    /// The copies made, by their archived names.
    pub copied: Vec<String>,
    /// The oldest copies removed to keep the count.
    pub pruned: Vec<String>,
    /// What couldn't be copied or removed, each on its own: one backup's failure costs no other.
    pub problems: Vec<String>,
}

/// Where a mount's world comes from (saves §4.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Slot(String),
    /// One of Conan's backups in `ConanSandbox\Saved`, by its file name.
    ConanBackup(String),
    /// An archived copy of one of Conan's backups, by its archived name.
    Archived(String),
    /// A world file anywhere on the machine, by its absolute path: another install's, or one
    /// brought from elsewhere (`build-plan.md`, amendment of 2026-12-24, items 3, 5 and 6). It's
    /// only read; its build isn't known.
    Path(String),
}

impl Source {
    pub fn describe(&self) -> String {
        match self {
            Source::Slot(name) => format!("slot {name}"),
            Source::ConanBackup(file) => format!("Conan's backup {file}"),
            Source::Archived(file) => format!("archived copy {file}"),
            Source::Path(path) => format!("the world at {path}"),
        }
    }
}

/// A mount's source, copied beside the world and checked, before anything is moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    pub check: Assay,
    /// The build it was saved under, when known: a slot's manifest says; Conan's backups don't.
    pub server_build: Option<String>,
    /// It's Conan's pre-upgrade snapshot: from another build by definition.
    pub upgrade: bool,
}

/// One install's hold.
pub struct Hold {
    dir: PathBuf,
    saved: PathBuf,
    world: PathBuf,
    server_manifest: PathBuf,
}

impl Hold {
    pub fn of(install: &Install) -> Hold {
        Hold { dir: install.root().join(FOLDER), saved: install.saved(), world: install.world(), server_manifest: install.server_manifest() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The installed server build, from Steam's manifest; None when it can't be read, which
    /// only ever makes a mount ask to confirm.
    pub fn server_build(&self) -> Option<String> {
        crate::papers::build_in(&fs::read_to_string(&self.server_manifest).ok()?)
    }

    /// The name an automatic slot gets: its trigger, then the moment, to the second.
    pub fn automatic_name(trigger: Trigger, at: Ticks) -> String {
        format!("{} {}", trigger.prefix(), at.compact())
    }

    /// An automatic name no slot or staging folder has yet: `automatic_name`, then with ` 2`,
    /// ` 3`… after it, so two in one second never collide. Chosen before the slot is made and
    /// recorded with its operation, so a resumed one uses the same.
    pub fn free_name(&self, trigger: Trigger, at: Ticks) -> Result<String> {
        let base = Hold::automatic_name(trigger, at);
        for n in 1_u32.. {
            let name = if n == 1 { base.clone() } else { format!("{base} {n}") };
            if !exists(&self.dir.join(&name))? {
                return Ok(name);
            }
        }
        // invariant: u32 runs out only after four billion slots made in one second.
        Err(Error::new(Code::SlotExists, format!("No free name after {base}")))
    }

    /// Whether any of the world's files is in place.
    pub fn world_present(&self) -> Result<bool> {
        for path in self.world_unit(&self.world) {
            if exists(&path)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Copies the world into a new slot, leaving it in place (saves §3). `occupied` says whether
    /// a server from the install may have the world open; asked before the copy and after, as
    /// the assay asks. A slot that exists is never overwritten. A copy that fails is removed,
    /// so a partial copy never passes as a slot; one whose check fails is kept, marked.
    pub fn capture(&self, name: &str, trigger: Trigger, op_id: &str, verified_stop: Option<bool>, occupied: impl Fn() -> Result<bool>) -> Result<Slot> {
        let target = self.free_slot(name)?;
        if !exists(&self.world)? {
            return Err(no_world(&self.world));
        }
        if occupied()? {
            return Err(in_use());
        }
        let staging = self.staging(op_id);
        let made = self.copy_into(&staging, &occupied).and_then(|()| self.seal(&staging, &target, trigger, op_id, verified_stop));
        if made.is_err() {
            // The staging folder holds only a copy; the world is untouched.
            let _ = fs::remove_dir_all(&staging);
        }
        made
    }

    /// Moves the world into a new slot (the snapshot before a mount or a wipe: saves amendment
    /// of 2026-10-25), and resumes one already begun under the same `op_id`. None when no world
    /// file was there to move and nothing was staged: "no world files found" (saves §5.5). The
    /// staging folder is never removed here: once a file is moved into it, it's the only copy.
    pub fn stow(&self, name: &str, trigger: Trigger, op_id: &str, verified_stop: Option<bool>) -> Result<Option<Slot>> {
        let staging = self.staging(op_id);
        let target = self.dir.join(name);
        if let Some(slot) = self.read_slot(&target)?.filter(|slot| slot.manifest.op_id == op_id) {
            return Ok(Some(slot)); // Sealed before an interruption: done.
        }
        let target = self.free_slot(name)?;
        let begun = exists(&staging)?;
        if !begun && !self.world_present()? {
            return Ok(None);
        }
        fs::create_dir_all(&staging).map_err(|error| Error::file(Code::DataFolder, "create", &staging, &error))?;
        for (from, to) in self.world_unit(&self.world).into_iter().zip(self.world_unit(&staging.join(world_name(&self.world)))) {
            if exists(&from)? {
                fs::rename(&from, &to).map_err(|error| Error::file(Code::OsCall, "move the world's file to", &to, &error))?;
            }
        }
        self.seal(&staging, &target, trigger, op_id, verified_stop).map(Some)
    }

    /// Copies a mount's source beside the world as `game_0.db.incoming-<op_id>` and checks the
    /// copy, which is also how its `-wal`, if any, is folded in. The source is never written:
    /// a slot's world and Conan's backups stay as they are (saves §4.5).
    pub fn prepare(&self, source: &Source, op_id: &str) -> Result<Prepared> {
        let (path, server_build, upgrade) = match source {
            Source::Slot(name) => {
                if sanitize(name).as_deref() != Some(name.as_str()) {
                    return Err(name_invalid(name));
                }
                let slot = self.read_slot(&self.dir.join(name))?.ok_or_else(|| no_such_slot(name))?;
                (self.dir.join(name).join(world_name(&self.world)), slot.manifest.server_build, false)
            }
            Source::ConanBackup(file) => {
                let upgrade = conan_backup(file).ok_or_else(|| no_such_slot(file))?;
                (self.saved.join(file), None, upgrade)
            }
            Source::Archived(file) => {
                let upgrade = archived_backup(file).ok_or_else(|| no_such_slot(file))?;
                (self.dir.join(ARCHIVE).join(file), None, upgrade)
            }
            Source::Path(path) => (self.outside_world(path)?, None, false),
        };
        if !exists(&path)? {
            return Err(no_such_slot(&source.describe()));
        }
        let incoming = self.incoming(op_id);
        fs::copy(&path, &incoming).map_err(|error| Error::file(Code::OsCall, "copy the mount's source to", &incoming, &error))?;
        let [wal, _] = assay::companions(&path);
        if exists(&wal)? {
            let [incoming_wal, _] = assay::companions(&incoming);
            fs::copy(&wal, &incoming_wal).map_err(|error| Error::file(Code::OsCall, "copy the source's -wal to", &incoming_wal, &error))?;
        }
        let check = assay::check(&incoming);
        Ok(Prepared { check, server_build, upgrade })
    }

    /// Puts a prepared source in place as the world, once the world's place is empty. Its
    /// companions, if the check left any, are removed first: a `-wal` from another world must
    /// never sit beside this one (build plan, bench step 3).
    pub fn place(&self, op_id: &str) -> Result<()> {
        if self.world_present()? {
            return Err(Error::new(Code::OsCall, "The world's place isn't empty; nothing is put over a world")
                .with("path", self.world.display()));
        }
        let incoming = self.incoming(op_id);
        for companion in assay::companions(&incoming) {
            remove_file(&companion)?;
        }
        fs::rename(&incoming, &self.world).map_err(|error| Error::file(Code::OsCall, "put the mount's source in place as", &self.world, &error))
    }

    /// A world file named by path, checked as one a mount may read: an absolute path to a `.db`
    /// file that isn't this install's own world.
    fn outside_world(&self, path: &str) -> Result<PathBuf> {
        let named = Path::new(path);
        if !named.is_absolute() {
            return Err(path_invalid(path, "it isn't an absolute path"));
        }
        if !named.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("db")) {
            return Err(path_invalid(path, "it isn't a .db file"));
        }
        if !exists(named)? {
            return Err(path_invalid(path, "there's no file there"));
        }
        let found = crate::os::path::final_path(named)?;
        if !fs::metadata(&found).map_err(|error| Error::file(Code::OsCall, "read", &found, &error))?.is_file() {
            return Err(path_invalid(path, "it isn't a file"));
        }
        if exists(&self.world)? && crate::os::path::final_path(&self.world)? == found {
            return Err(path_invalid(path, "it's this install's own world"));
        }
        Ok(found)
    }

    /// Whether a prepared source still waits beside the world for `op_id`.
    pub fn prepared(&self, op_id: &str) -> Result<bool> {
        exists(&self.incoming(op_id))
    }

    /// Removes a prepared source that won't be placed.
    pub fn unprepare(&self, op_id: &str) -> Result<()> {
        let incoming = self.incoming(op_id);
        for path in std::iter::once(incoming.clone()).chain(assay::companions(&incoming)) {
            remove_file(&path)?;
        }
        Ok(())
    }

    /// Conan's rolling backups, which a wipe may delete on request (saves §5.4), each with
    /// whether its deletion worked. The upgrade snapshot is never among them.
    pub fn delete_rolling_backups(&self) -> Result<Vec<(String, std::result::Result<(), String>)>> {
        let mut done = Vec::new();
        for backup in self.backups_in(&self.saved, conan_backup)?.into_iter().filter(|backup| !backup.upgrade) {
            let path = self.saved.join(&backup.file);
            let outcome = fs::remove_file(&path).map_err(|error| format!("can't delete {}: {error}", path.display()));
            done.push((backup.file, outcome));
        }
        Ok(done)
    }

    /// Copies each of Conan's backups that isn't archived yet into the archive, then removes the
    /// oldest copies beyond `keep` (saves amendment of 2026-11-18, later still). 0 keeps none and
    /// copies nothing: the archive is off, and what it holds is left as it is. Conan's own files
    /// are only read. A copy is made under a staging name and renamed, so a copy cut short never
    /// passes as one; staging copies an interruption left are removed first.
    pub fn archive(&self, keep: u32) -> Result<Archived> {
        let mut archived = Archived::default();
        if keep == 0 {
            return Ok(archived);
        }
        let folder = self.dir.join(ARCHIVE);
        let backups = self.backups_in(&self.saved, conan_backup)?;
        if backups.is_empty() && !exists(&folder)? {
            return Ok(archived); // Nothing of Conan's to keep, and no archive to tend.
        }
        fs::create_dir_all(&folder).map_err(|error| Error::file(Code::DataFolder, "create", &folder, &error))?;
        for entry in fs::read_dir(&folder).map_err(|error| Error::file(Code::OsCall, "list", &folder, &error))? {
            let entry = entry.map_err(|error| Error::file(Code::OsCall, "list", &folder, &error))?;
            if entry.file_name().to_string_lossy().starts_with(STAGING)
                && let Err(error) = remove_file(&entry.path())
            {
                archived.problems.push(error.to_string());
            }
        }
        let held = self.backups_in(&folder, archived_backup)?;
        for backup in backups {
            let kind = if backup.upgrade { ARCHIVED_UPGRADE } else { ARCHIVED_ROLLING };
            let name = format!("{kind}{}.db", backup.modified.compact());
            if held.iter().any(|copy| copy.file == name && copy.size == backup.size) {
                continue;
            }
            if held.iter().any(|copy| copy.file == name) {
                archived.problems.push(format!("{name} is archived already with another size; {} isn't copied over it", backup.file));
                continue;
            }
            let staged = folder.join(format!("{STAGING}{name}"));
            let copied = fs::copy(self.saved.join(&backup.file), &staged)
                .and_then(|_| fs::rename(&staged, folder.join(&name)))
                .map_err(|error| format!("can't archive {}: {error}", backup.file));
            match copied {
                Ok(()) => archived.copied.push(name),
                Err(problem) => {
                    let _ = fs::remove_file(&staged);
                    archived.problems.push(problem);
                }
            }
        }
        let held = self.backups_in(&folder, archived_backup)?;
        for copy in held.iter().skip(keep as usize) {
            match fs::remove_file(folder.join(&copy.file)) {
                Ok(()) => archived.pruned.push(copy.file.clone()),
                Err(error) => archived.problems.push(format!("can't prune {}: {error}", copy.file)),
            }
        }
        Ok(archived)
    }

    /// Every slot, newest first; staging folders and unreadable folders apart; Conan's own
    /// backups, newest first. A missing slots folder is an empty hold; one that can't be read
    /// is an error, never empty (`CLAUDE.md` §4).
    pub fn list(&self) -> Result<Listing> {
        let mut listing = Listing { conan_backups: self.backups_in(&self.saved, conan_backup)?, ..Listing::default() };
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(listing),
            Err(error) => return Err(Error::file(Code::OsCall, "list", &self.dir, &error)),
        };
        for entry in entries {
            let entry = entry.map_err(|error| Error::file(Code::OsCall, "list", &self.dir, &error))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                continue;
            }
            if name.starts_with(STAGING) {
                listing.incomplete.push(name);
                continue;
            }
            if name == ARCHIVE {
                listing.archive = self.backups_in(&entry.path(), archived_backup)?;
                continue;
            }
            match self.read_slot(&entry.path()) {
                Ok(Some(slot)) => listing.slots.push(slot),
                Ok(None) => listing.unreadable.push((name, "no manifest.json".into())),
                Err(error) => listing.unreadable.push((name, error.message().to_string())),
            }
        }
        listing.slots.sort_by(|a, b| b.manifest.captured_at.cmp(&a.manifest.captured_at).then(a.name.cmp(&b.name)));
        listing.incomplete.sort();
        Ok(listing)
    }

    /// Deletes a slot, or a staging folder an interrupted capture left (saves §6). The name must
    /// be one the hold lists: a sanitised slot name, or `.incoming-<op_id>`, so no name can
    /// reach outside the slots folder.
    pub fn delete(&self, name: &str) -> Result<()> {
        let staging = name.strip_prefix(STAGING).is_some_and(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
        if !staging && sanitize(name).as_deref() != Some(name) {
            return Err(name_invalid(name));
        }
        let path = self.dir.join(name);
        if !staging && self.read_slot(&path)?.is_none() {
            return Err(no_such_slot(name));
        }
        if staging && !exists(&path)? {
            return Err(no_such_slot(name));
        }
        fs::remove_dir_all(&path).map_err(|error| Error::file(Code::OsCall, "delete", &path, &error))
    }

    /// Prunes after-stop slots to the newest `keep`, chosen by their manifests' trigger and
    /// capture time, never by name. Returns what was removed and what couldn't be.
    pub fn prune_after_stop(&self, keep: usize) -> Result<(Vec<String>, Vec<String>)> {
        let listing = self.list()?;
        let (mut removed, mut problems) = (Vec::new(), Vec::new());
        for slot in listing.slots.iter().filter(|slot| slot.manifest.trigger == Trigger::AfterStop).skip(keep) {
            let path = self.dir.join(&slot.name);
            match fs::remove_dir_all(&path) {
                Ok(()) => removed.push(slot.name.clone()),
                Err(error) => problems.push(format!("can't prune {}: {error}", path.display())),
            }
        }
        Ok((removed, problems))
    }

    /// A slot, by its folder: None when the folder or its manifest doesn't exist.
    pub fn read_slot(&self, folder: &Path) -> Result<Option<Slot>> {
        let path = folder.join(MANIFEST);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(Error::file(Code::OsCall, "read", &path, &error)),
        };
        let manifest: Manifest = serde_json::from_slice(&bytes)
            .map_err(|error| Error::new(Code::OsCall, format!("{} isn't a slot's manifest: {error}", path.display())).with("path", path.display()))?;
        if manifest.format != MANIFEST_FORMAT {
            return Err(Error::new(Code::OsCall, format!("{} is manifest format {}, which this Overwatch doesn't read", path.display(), manifest.format)));
        }
        let name = folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(Some(Slot { name, manifest }))
    }

    // ---- private ----

    fn staging(&self, op_id: &str) -> PathBuf {
        self.dir.join(format!("{STAGING}{op_id}"))
    }

    fn incoming(&self, op_id: &str) -> PathBuf {
        self.saved.join(format!("{INCOMING_WORLD}{op_id}"))
    }

    /// The world's file and its companions, at a path.
    fn world_unit(&self, db: &Path) -> [PathBuf; 3] {
        let [wal, shm] = assay::companions(db);
        [db.to_path_buf(), wal, shm]
    }

    /// The slot's path, refused when the name isn't safe or a slot is already there.
    fn free_slot(&self, name: &str) -> Result<PathBuf> {
        if sanitize(name).as_deref() != Some(name) {
            return Err(name_invalid(name));
        }
        let target = self.dir.join(name);
        if exists(&target)? {
            return Err(Error::new(Code::SlotExists, format!("A slot named {name:?} already exists; slots are never overwritten")).with("name", name));
        }
        Ok(target)
    }

    /// Copies the world and its `-wal` (if one is there) into a new staging folder. The `-shm`
    /// isn't copied: it's only an index into the `-wal`, which SQLite rebuilds.
    fn copy_into(&self, staging: &Path, occupied: &impl Fn() -> Result<bool>) -> Result<()> {
        fs::create_dir_all(&self.dir).map_err(|error| Error::file(Code::DataFolder, "create", &self.dir, &error))?;
        fs::create_dir(staging).map_err(|error| Error::file(Code::DataFolder, "create", staging, &error))?;
        let before = assay::WorldFiles::read(&self.world)?;
        let copy = staging.join(world_name(&self.world));
        fs::copy(&self.world, &copy).map_err(|error| Error::file(Code::OsCall, "copy the world to", &copy, &error))?;
        let ([wal, _], [wal_copy, _]) = (assay::companions(&self.world), assay::companions(&copy));
        if exists(&wal)? {
            fs::copy(&wal, &wal_copy).map_err(|error| Error::file(Code::OsCall, "copy the world's -wal to", &wal_copy, &error))?;
        }
        if assay::WorldFiles::read(&self.world)? != before || occupied()? {
            return Err(in_use());
        }
        Ok(())
    }

    /// Checks the staged world, writes the manifest last, and renames the folder to its name.
    fn seal(&self, staging: &Path, target: &Path, trigger: Trigger, op_id: &str, verified_stop: Option<bool>) -> Result<Slot> {
        let db = staging.join(world_name(&self.world));
        let (check, check_detail) = match assay::check(&db) {
            Assay::Sound => (SlotCheck::Sound, Vec::new()),
            Assay::Failed(found) => (SlotCheck::Failed, found),
            Assay::Unreadable(why) => (SlotCheck::Unreadable, vec![why]),
            Assay::WorldInUse => (SlotCheck::Unreadable, vec!["the staged world was in use".into()]),
        };
        let mut files = Vec::new();
        for entry in fs::read_dir(staging).map_err(|error| Error::file(Code::OsCall, "list", staging, &error))? {
            let entry = entry.map_err(|error| Error::file(Code::OsCall, "list", staging, &error))?;
            files.push(entry.file_name().to_string_lossy().into_owned());
        }
        files.sort();
        let manifest = Manifest {
            format: MANIFEST_FORMAT,
            game: GAME.into(),
            server_build: self.server_build(),
            captured_at: Ticks::now().to_string(),
            trigger,
            op_id: op_id.into(),
            verified_stop,
            files,
            check,
            check_detail,
        };
        let bytes = serde_json::to_vec_pretty(&manifest).map_err(|error| Error::new(Code::OsCall, format!("Can't encode the slot's manifest: {error}")))?;
        let path = staging.join(MANIFEST);
        fs::write(&path, bytes).map_err(|error| Error::file(Code::OsCall, "write", &path, &error))?;
        fs::rename(staging, target).map_err(|error| Error::file(Code::OsCall, "name the slot", target, &error))?;
        let name = target.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(Slot { name, manifest })
    }

    /// The backups in a folder that `recognize` knows by name (Conan's in `Saved`, or the
    /// archive's copies), newest first by the time Conan wrote them, which a copy keeps.
    fn backups_in(&self, folder: &Path, recognize: fn(&str) -> Option<bool>) -> Result<Vec<ConanBackup>> {
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(Error::file(Code::OsCall, "list", folder, &error)),
        };
        let mut backups = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| Error::file(Code::OsCall, "list", folder, &error))?;
            let file = entry.file_name().to_string_lossy().into_owned();
            let Some(upgrade) = recognize(&file) else { continue };
            let meta = entry.metadata().map_err(|error| Error::file(Code::OsCall, "read", &entry.path(), &error))?;
            let modified = meta.modified().map_err(|error| Error::file(Code::OsCall, "read the write time of", &entry.path(), &error))?;
            backups.push(ConanBackup { file, upgrade, modified: Ticks::from(modified), size: meta.len() });
        }
        backups.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.file.cmp(&b.file)));
        Ok(backups)
    }
}

/// Whether a world saved under `saved_under` may be from another server build than `installed`:
/// either differs, or either isn't known (saves §4.2). The one rule the mount's check and the
/// listing's per-row warning both read.
pub fn other_build(saved_under: Option<&str>, installed: Option<&str>) -> bool {
    saved_under.is_none() || installed.is_none() || saved_under != installed
}

/// A slot name made safe as one path segment: the PZ app's rule (`sanitize_slot_name`, tag
/// `pz-frozen`). Characters Windows forbids become `_`; surrounding dots and spaces go; an
/// empty result is no name. A staging folder's leading dot can never survive it.
pub fn sanitize(name: &str) -> Option<String> {
    let cleaned: String = name.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}


/// Whether a file name in `Saved` is one of Conan's backups: Some(true) for the upgrade
/// snapshot, Some(false) for a rolling backup, None otherwise. A name with a path in it never is.
fn conan_backup(file: &str) -> Option<bool> {
    if file.contains(['/', '\\']) || !file.ends_with(DB) {
        return None;
    }
    let stem = &file[..file.len() - DB.len()];
    if let Some(number) = stem.strip_prefix(ROLLING_PREFIX) {
        return (!number.is_empty() && number.chars().all(|c| c.is_ascii_digit())).then_some(false);
    }
    stem.strip_prefix(UPGRADE_PREFIX).filter(|rest| !rest.is_empty()).map(|_| true)
}

/// Whether a file name in the archive is an archived copy: Some(true) for the upgrade snapshot's,
/// Some(false) for a rolling backup's, None otherwise, a staging copy or a path included.
fn archived_backup(file: &str) -> Option<bool> {
    if file.contains(['/', '\\']) || !file.ends_with(DB) || file.starts_with('.') {
        return None;
    }
    if file.starts_with(ARCHIVED_ROLLING) {
        return Some(false);
    }
    file.starts_with(ARCHIVED_UPGRADE).then_some(true)
}

fn world_name(world: &Path) -> std::ffi::OsString {
    world.file_name().map(std::ffi::OsStr::to_os_string).unwrap_or_default()
}

fn exists(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(Error::file(Code::OsCall, "check", path, &error)),
    }
}

fn remove_file(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(Error::file(Code::OsCall, "remove", path, &error)),
    }
}

fn no_world(world: &Path) -> Error {
    Error::new(Code::NoWorld, "No world files found to capture").with("path", world.display())
}

fn in_use() -> Error {
    Error::new(Code::WorldInUse, "A server from the install may have the world open, or it changed while it was copied")
}

fn path_invalid(path: &str, why: &str) -> Error {
    Error::new(Code::WorldPathInvalid, format!("{path:?} can't be mounted: {why}")).with("path", path)
}

fn no_such_slot(name: &str) -> Error {
    Error::new(Code::NoSuchSlot, format!("There's no slot or backup {name:?}")).with("name", name)
}

fn name_invalid(name: &str) -> Error {
    Error::new(Code::SlotNameInvalid, format!("{name:?} isn't a slot name: one folder name, without \\ / : * ? \" < > | or surrounding dots")).with("name", name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    /// A scratch install with a world.
    /// The assay's scratch install, with Steam's record of the server build added.
    struct Bench {
        _scratch: assay::tests::Bench,
        install: Install,
        hold: Hold,
    }

    impl Bench {
        fn new(name: &str) -> Bench {
            let scratch = assay::tests::Bench::new(&format!("hold-{name}"));
            let install = scratch.install.clone();
            let manifest = install.server_manifest();
            fs::create_dir_all(manifest.parent().expect("steamapps")).expect("steamapps");
            fs::write(&manifest, "\"AppState\"\n{\n\t\"appid\"\t\t\"443030\"\n\t\"buildid\"\t\t\"25792439\"\n}\n").expect("manifest");
            let hold = Hold::of(&install);
            Bench { _scratch: scratch, install, hold }
        }

        /// A WAL-mode world with `rows` rows, closed cleanly.
        fn world(&self, rows: i64) {
            let connection = Connection::open(self.install.world()).expect("world");
            connection.pragma_update(None, "journal_mode", "wal").expect("wal");
            connection.execute_batch("CREATE TABLE IF NOT EXISTS actor_position (id INTEGER PRIMARY KEY);").expect("table");
            for id in 0..rows {
                connection.execute("INSERT INTO actor_position VALUES (?1)", [id]).expect("row");
            }
            connection.close().expect("close");
        }

        fn rows(path: &Path) -> i64 {
            Connection::open(path).expect("open").query_row("SELECT count(*) FROM actor_position", [], |row| row.get(0)).expect("count")
        }
    }

    fn vacant() -> Result<bool> {
        Ok(false)
    }

    #[test]
    fn names_are_sanitised_and_staging_names_can_never_be_slot_names() {
        assert_eq!(sanitize("Pre-raid 2026").as_deref(), Some("Pre-raid 2026"));
        assert_eq!(sanitize(r"a/b\c").as_deref(), Some("a_b_c"));
        assert_eq!(sanitize(".incoming-op-1").as_deref(), Some("incoming-op-1"));
        for empty in ["..", "   ", "", "."] {
            assert_eq!(sanitize(empty), None, "{empty:?}");
        }
    }

    #[test]
    fn the_server_build_is_read_from_steam_s_manifest() {
        // The manifest's reading is `papers`'; the hold only asks it.
        let bench = Bench::new("build");
        assert_eq!(bench.hold.server_build().as_deref(), Some("25792439"));
    }

    #[test]
    fn conan_s_backups_are_recognised_by_name_and_nothing_else_is() {
        assert_eq!(conan_backup("game_0_backup_1.db"), Some(false));
        assert_eq!(conan_backup("game_0_backup_22.db"), Some(false));
        assert_eq!(conan_backup("game_0_upgrade_tags_%d30_1.db"), Some(true));
        for not in ["game_0.db", "game_0_backup_.db", "game_0_backup_x.db", r"..\game_0_backup_1.db", "game_0_backup_1.db-wal"] {
            assert_eq!(conan_backup(not), None, "{not}");
        }
    }

    #[test]
    fn a_capture_copies_the_world_leaves_it_in_place_and_never_overwrites_a_slot() {
        let bench = Bench::new("capture");
        bench.world(3);
        let slot = bench.hold.capture("dev world", Trigger::Manual, "capture-1", None, vacant).expect("capture");
        assert_eq!((slot.manifest.check, slot.manifest.trigger, slot.manifest.server_build.as_deref()), (SlotCheck::Sound, Trigger::Manual, Some("25792439")));
        assert_eq!(Bench::rows(&bench.hold.dir().join("dev world").join("game_0.db")), 3);
        assert_eq!(Bench::rows(&bench.install.world()), 3, "the world stays where it is");
        let again = bench.hold.capture("dev world", Trigger::Manual, "capture-2", None, vacant).expect_err("exists");
        assert_eq!(again.code(), Code::SlotExists);
        assert!(bench.hold.list().expect("list").incomplete.is_empty(), "a refused capture stages nothing");
    }

    #[test]
    fn a_capture_folds_the_world_s_wal_into_the_slot() {
        let bench = Bench::new("capture-wal");
        let writer = Connection::open(bench.install.world()).expect("world");
        writer.pragma_update(None, "journal_mode", "wal").expect("wal");
        writer.pragma_update(None, "wal_autocheckpoint", 0).expect("no checkpoint");
        writer.execute_batch("CREATE TABLE actor_position (id INTEGER PRIMARY KEY); INSERT INTO actor_position VALUES (1);").expect("rows");
        let slot = bench.hold.capture("as left", Trigger::Manual, "capture-1", None, vacant).expect("capture");
        assert_eq!(slot.manifest.files, vec!["game_0.db".to_string()], "one self-contained db");
        assert_eq!(Bench::rows(&bench.hold.dir().join("as left").join("game_0.db")), 1);
        drop(writer);
    }

    #[test]
    fn a_capture_with_no_world_or_a_server_present_makes_nothing() {
        let bench = Bench::new("capture-refused");
        assert_eq!(bench.hold.capture("x", Trigger::Manual, "capture-1", None, vacant).expect_err("no world").code(), Code::NoWorld);
        bench.world(1);
        assert_eq!(bench.hold.capture("x", Trigger::Manual, "capture-2", None, || Ok(true)).expect_err("occupied").code(), Code::WorldInUse);
        let started = std::cell::Cell::new(0);
        let starts_during_the_copy = || {
            started.set(started.get() + 1);
            Ok(started.get() > 1)
        };
        assert_eq!(bench.hold.capture("x", Trigger::Manual, "capture-3", None, starts_during_the_copy).expect_err("started").code(), Code::WorldInUse);
        let listing = bench.hold.list().expect("list");
        assert!(listing.slots.is_empty() && listing.incomplete.is_empty(), "{listing:?}");
    }

    #[test]
    fn a_damaged_world_is_captured_and_marked_never_dropped() {
        let bench = Bench::new("capture-damaged");
        fs::write(bench.install.world(), vec![0x5A_u8; 8192]).expect("plant");
        let slot = bench.hold.capture("evidence", Trigger::Manual, "capture-1", None, vacant).expect("capture");
        assert_eq!(slot.manifest.check, SlotCheck::Failed);
        assert!(!slot.manifest.check_detail.is_empty());
    }

    #[test]
    fn automatic_names_made_in_one_second_never_collide() {
        let bench = Bench::new("free-name");
        bench.world(1);
        let at = Ticks::now();
        let first = bench.hold.free_name(Trigger::BeforeMount, at).expect("name");
        bench.hold.capture(&first, Trigger::BeforeMount, "mount-1", None, vacant).expect("capture");
        let second = bench.hold.free_name(Trigger::BeforeMount, at).expect("name");
        assert_eq!(second, format!("{first} 2"));
    }

    #[test]
    fn a_stow_moves_the_world_unit_and_an_empty_place_stows_nothing() {
        let bench = Bench::new("stow");
        bench.world(2);
        let [wal, shm] = assay::companions(&bench.install.world());
        fs::write(&shm, b"stale").expect("a stale -shm");
        let slot = bench.hold.stow("before-mount x", Trigger::BeforeMount, "mount-1", Some(true)).expect("stow").expect("a slot");
        assert!(!bench.hold.world_present().expect("check"), "no world file left behind");
        assert!(!wal.exists() && !shm.exists());
        assert_eq!(Bench::rows(&bench.hold.dir().join(&slot.name).join("game_0.db")), 2);
        assert_eq!(bench.hold.stow("before-mount y", Trigger::BeforeMount, "mount-2", None).expect("nothing"), None);
    }

    #[test]
    fn an_interrupted_stow_is_completed_by_the_same_operation() {
        let bench = Bench::new("stow-resume");
        bench.world(2);
        // As an interruption leaves it: the staging folder holds the world, the -wal still in place.
        let staging = bench.hold.dir().join(".incoming-mount-1");
        fs::create_dir_all(&staging).expect("staging");
        fs::rename(bench.install.world(), staging.join("game_0.db")).expect("moved");
        let [wal, _] = assay::companions(&bench.install.world());
        fs::write(&wal, b"").expect("left behind");
        assert_eq!(bench.hold.list().expect("list").incomplete, vec![".incoming-mount-1".to_string()], "listed as incomplete, never a slot");
        let slot = bench.hold.stow("before-mount x", Trigger::BeforeMount, "mount-1", None).expect("resume").expect("slot");
        assert!(!bench.hold.world_present().expect("check"));
        assert_eq!(slot.manifest.op_id, "mount-1");
        assert_eq!(bench.hold.stow("before-mount x", Trigger::BeforeMount, "mount-1", None).expect("sealed").map(|slot| slot.name), Some("before-mount x".into()), "done is done");
    }

    #[test]
    fn a_stowed_world_that_fails_its_check_is_kept_marked() {
        let bench = Bench::new("stow-damaged");
        fs::write(bench.install.world(), vec![0x5A_u8; 8192]).expect("plant");
        let slot = bench.hold.stow("before-wipe x", Trigger::BeforeWipe, "wipe-1", Some(false)).expect("stow").expect("slot");
        assert_eq!(slot.manifest.check, SlotCheck::Failed);
        assert!(bench.hold.dir().join("before-wipe x").join("game_0.db").exists(), "the only copy is kept");
    }

    #[test]
    fn a_mount_prepares_its_source_beside_the_world_and_places_it_only_into_an_empty_place() {
        let bench = Bench::new("mount");
        bench.world(5);
        bench.hold.capture("five", Trigger::Manual, "capture-1", None, vacant).expect("capture");
        let prepared = bench.hold.prepare(&Source::Slot("five".into()), "mount-1").expect("prepare");
        assert_eq!((prepared.check, prepared.server_build.as_deref(), prepared.upgrade), (Assay::Sound, Some("25792439"), false));
        assert!(bench.hold.prepared("mount-1").expect("check"));
        assert!(bench.hold.place("mount-1").is_err(), "never over a world");
        bench.hold.stow("before-mount x", Trigger::BeforeMount, "mount-1", None).expect("stow");
        bench.hold.place("mount-1").expect("place");
        assert_eq!(Bench::rows(&bench.install.world()), 5);
        assert!(!bench.hold.prepared("mount-1").expect("check"));
        assert_eq!(Bench::rows(&bench.hold.dir().join("five").join("game_0.db")), 5, "the source slot is untouched");
    }

    #[test]
    fn conan_s_backups_are_read_never_written_and_paths_are_refused() {
        let bench = Bench::new("conan-backup");
        bench.world(4);
        fs::copy(bench.install.world(), bench.install.saved().join("game_0_backup_1.db")).expect("rolling");
        let before = fs::read(bench.install.saved().join("game_0_backup_1.db")).expect("read");
        let prepared = bench.hold.prepare(&Source::ConanBackup("game_0_backup_1.db".into()), "mount-1").expect("prepare");
        assert_eq!((prepared.check, prepared.server_build), (Assay::Sound, None));
        assert_eq!(fs::read(bench.install.saved().join("game_0_backup_1.db")).expect("read"), before, "Conan's file stays as it was");
        for crafted in [r"..\game_0_backup_1.db", "game_0.db", "modlist.txt"] {
            assert_eq!(bench.hold.prepare(&Source::ConanBackup(crafted.into()), "mount-2").expect_err("refused").code(), Code::NoSuchSlot, "{crafted}");
        }
        for crafted in [r"..\install\ConanSandbox\Saved", "..", r"a\..\.."] {
            assert_eq!(bench.hold.prepare(&Source::Slot(crafted.into()), "mount-4").expect_err("refused").code(), Code::SlotNameInvalid, "{crafted}");
        }
        assert_eq!(bench.hold.prepare(&Source::Slot("nope".into()), "mount-3").expect_err("refused").code(), Code::NoSuchSlot);
        bench.hold.unprepare("mount-1").expect("unprepare");
        assert!(!bench.hold.prepared("mount-1").expect("check"));
    }

    #[test]
    fn a_world_named_by_path_is_only_read_and_a_path_that_isn_t_one_is_refused() {
        let bench = Bench::new("path");
        bench.world(3);
        let elsewhere = bench.install.root().parent().expect("scratch").join("elsewhere");
        fs::create_dir_all(&elsewhere).expect("elsewhere");
        let source = elsewhere.join("live.db");
        fs::copy(bench.install.world(), &source).expect("plant");
        let before = fs::read(&source).expect("read");
        let path = source.display().to_string();
        let prepared = bench.hold.prepare(&Source::Path(path.clone()), "mount-1").expect("prepare");
        assert_eq!((prepared.check, prepared.server_build, prepared.upgrade), (Assay::Sound, None, false), "no build is known");
        assert_eq!(fs::read(&source).expect("read"), before, "the source stays as it was");
        assert_eq!(Source::Path(path).describe(), format!("the world at {}", source.display()));
        fs::write(elsewhere.join("modlist.txt"), b"x").expect("plant");
        let own = bench.install.world().display().to_string();
        let modlist = elsewhere.join("modlist.txt").display().to_string();
        let missing = elsewhere.join("gone.db").display().to_string();
        for crafted in [own.as_str(), modlist.as_str(), missing.as_str(), "live.db", r"..\elsewhere\live.db"] {
            assert_eq!(bench.hold.prepare(&Source::Path(crafted.into()), "mount-2").expect_err("refused").code(), Code::WorldPathInvalid, "{crafted}");
        }
        bench.hold.unprepare("mount-1").expect("unprepare");
    }

    #[test]
    fn the_listing_sorts_slots_and_keeps_staging_and_unreadable_folders_apart() {
        let bench = Bench::new("list");
        bench.world(1);
        bench.hold.capture("first", Trigger::Manual, "capture-1", None, vacant).expect("capture");
        bench.hold.capture("second", Trigger::AfterStop, "capture-2", Some(true), vacant).expect("capture");
        fs::create_dir_all(bench.hold.dir().join(".incoming-capture-9")).expect("staging");
        fs::create_dir_all(bench.hold.dir().join("stray")).expect("stray");
        fs::write(bench.install.saved().join("game_0_backup_1.db"), b"x").expect("rolling");
        let listing = bench.hold.list().expect("list");
        assert_eq!(listing.slots.iter().map(|slot| slot.name.as_str()).collect::<Vec<_>>(), ["second", "first"]);
        assert_eq!(listing.incomplete, [".incoming-capture-9"]);
        assert_eq!(listing.unreadable.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["stray"]);
        assert_eq!(listing.conan_backups.iter().map(|backup| backup.file.as_str()).collect::<Vec<_>>(), ["game_0_backup_1.db"]);
    }

    #[test]
    fn delete_takes_only_listed_names_and_reaches_nothing_outside() {
        let bench = Bench::new("delete");
        bench.world(1);
        bench.hold.capture("keep me", Trigger::Manual, "capture-1", None, vacant).expect("capture");
        fs::create_dir_all(bench.hold.dir().join(".incoming-capture-9")).expect("staging");
        for crafted in [r"..\ConanSandbox", "..", "a/b", ".incoming-..", "stray"] {
            assert!(bench.hold.delete(crafted).is_err(), "{crafted}");
        }
        assert!(bench.install.world().exists());
        bench.hold.delete(".incoming-capture-9").expect("staging deleted");
        bench.hold.delete("keep me").expect("slot deleted");
        assert!(bench.hold.list().expect("list").slots.is_empty());
    }

    #[test]
    fn pruning_keeps_the_newest_after_stop_slots_and_never_touches_others() {
        let bench = Bench::new("prune");
        bench.world(1);
        for n in 0..4 {
            bench.hold.capture(&format!("auto {n}"), Trigger::AfterStop, &format!("capture-{n}"), Some(true), vacant).expect("capture");
        }
        bench.hold.capture("auto-looking manual", Trigger::Manual, "capture-9", None, vacant).expect("capture");
        let (removed, problems) = bench.hold.prune_after_stop(2).expect("prune");
        assert!(problems.is_empty());
        assert_eq!(removed.len(), 2);
        let names: Vec<String> = bench.hold.list().expect("list").slots.into_iter().map(|slot| slot.name).collect();
        assert!(names.contains(&"auto-looking manual".to_string()) && names.contains(&"auto 3".to_string()) && !names.contains(&"auto 0".to_string()), "{names:?}");
    }

    /// Plants one of Conan's backups, written `minutes_ago`.
    fn plant_backup(bench: &Bench, file: &str, bytes: &[u8], minutes_ago: u64) {
        let path = bench.install.saved().join(file);
        fs::write(&path, bytes).expect("plant");
        let written = std::time::SystemTime::now() - std::time::Duration::from_secs(60 * minutes_ago);
        fs::File::options().write(true).open(&path).expect("open").set_modified(written).expect("set the write time");
    }

    #[test]
    fn the_archive_copies_each_backup_once_by_its_write_time_and_leaves_conan_s_files() {
        let bench = Bench::new("archive");
        plant_backup(&bench, "game_0_backup_1.db", b"one", 5);
        plant_backup(&bench, "game_0_backup_2.db", b"two!", 10);
        plant_backup(&bench, "game_0_upgrade_tags_%d30_1.db", b"upgrade", 600);
        let first = bench.hold.archive(50).expect("archive");
        assert_eq!(first.copied.len(), 3, "{first:?}");
        assert!(first.copied.iter().any(|name| name.starts_with("game_0_upgrade_tags ")));
        assert!(bench.install.saved().join("game_0_backup_1.db").exists(), "Conan's own files stay");
        let again = bench.hold.archive(50).expect("archive");
        assert_eq!(again, Archived::default(), "nothing twice");
        // Conan shifts its backups at a boot: the same file under another number isn't copied again.
        fs::rename(bench.install.saved().join("game_0_backup_2.db"), bench.install.saved().join("game_0_backup_3.db")).expect("shift");
        assert_eq!(bench.hold.archive(50).expect("archive").copied, Vec::<String>::new());
        let listing = bench.hold.list().expect("list");
        assert_eq!(listing.archive.len(), 3);
        assert!(listing.unreadable.is_empty(), "the archive isn't listed as a stray folder: {listing:?}");
        assert!(listing.archive[0].modified > listing.archive[1].modified, "newest first, by Conan's write time");
    }

    #[test]
    fn the_archive_keeps_the_newest_and_zero_turns_it_off() {
        let bench = Bench::new("archive-keep");
        assert_eq!(bench.hold.archive(0).expect("off"), Archived::default());
        assert!(!bench.hold.dir().join(ARCHIVE).exists(), "off makes nothing");
        for n in 1..=4_u64 {
            plant_backup(&bench, &format!("game_0_backup_{n}.db"), format!("{n}").as_bytes(), n * 5);
        }
        let archived = bench.hold.archive(2).expect("archive");
        assert_eq!((archived.copied.len(), archived.pruned.len()), (4, 2));
        let left: Vec<String> = bench.hold.list().expect("list").archive.into_iter().map(|copy| copy.file).collect();
        assert_eq!(left.len(), 2);
        assert!(archived.pruned.iter().all(|pruned| !left.contains(pruned)));
        assert_eq!(bench.hold.archive(0).expect("off"), Archived::default(), "off leaves what's there");
        assert_eq!(bench.hold.list().expect("list").archive.len(), 2);
    }

    #[test]
    fn a_copy_cut_short_is_never_listed_and_is_removed_by_the_next_pass() {
        let bench = Bench::new("archive-staged");
        plant_backup(&bench, "game_0_backup_1.db", b"one", 5);
        let folder = bench.hold.dir().join(ARCHIVE);
        fs::create_dir_all(&folder).expect("archive");
        fs::write(folder.join(".incoming-game_0_backup 2026-11-18T00-00-00Z.db"), b"tor").expect("cut short");
        assert!(bench.hold.list().expect("list").archive.is_empty());
        let archived = bench.hold.archive(50).expect("archive");
        assert_eq!((archived.copied.len(), archived.problems.len()), (1, 0));
        assert_eq!(fs::read_dir(&folder).expect("list").count(), 1, "the staging copy is gone");
    }

    #[test]
    fn an_archived_copy_is_a_mount_source_and_crafted_names_are_refused() {
        let bench = Bench::new("archive-mount");
        bench.world(3);
        fs::copy(bench.install.world(), bench.install.saved().join("game_0_backup_1.db")).expect("rolling");
        bench.hold.archive(50).expect("archive");
        let file = bench.hold.list().expect("list").archive[0].file.clone();
        let prepared = bench.hold.prepare(&Source::Archived(file), "mount-1").expect("prepare");
        assert_eq!((prepared.check, prepared.server_build, prepared.upgrade), (Assay::Sound, None, false));
        for crafted in [r"..\..\ConanSandbox\Saved\game_0.db", ".incoming-x.db", "manifest.json", "game_0_backup_1.db"] {
            assert_eq!(bench.hold.prepare(&Source::Archived(crafted.into()), "mount-2").expect_err("refused").code(), Code::NoSuchSlot, "{crafted}");
        }
    }

    #[test]
    fn a_wipe_may_delete_rolling_backups_but_never_the_upgrade_snapshot() {
        let bench = Bench::new("rolling");
        for file in ["game_0_backup_1.db", "game_0_backup_2.db", "game_0_upgrade_tags_%d30_1.db"] {
            fs::write(bench.install.saved().join(file), b"x").expect("plant");
        }
        let done = bench.hold.delete_rolling_backups().expect("delete");
        assert_eq!(done.len(), 2);
        assert!(done.iter().all(|(_, outcome)| outcome.is_ok()));
        assert!(bench.install.saved().join("game_0_upgrade_tags_%d30_1.db").exists());
    }
}
