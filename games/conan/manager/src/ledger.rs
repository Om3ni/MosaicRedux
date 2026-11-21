//! The ledger: the Overwatch's one durable record for an install (`conan-recovery.md` §1).
//! What Mosaic set out to do and how far it had proven itself; never evidence of what
//! happened, which only the world shows. One small `ledger.json`, rewritten whole and
//! by whole-file replacement (`os::file::replace`). An unreadable ledger is never treated as an empty one
//! (`CLAUDE.md` §4).
//!
//! Slice 2.3 keeps `run` and `last_exit`; slice 3.1 writes `stop`; slice 4.1, `footprint`;
//! slice 4.2, `operation` for a Start, and the stop's `log_mark`; slice 4.3, `restart`; step A2,
//! `stowage` for a mount or a wipe, and `last_exit.snapshot`. The
//! other fields of §1.2 (`countdown`, …) arrive with the slices that write them; a field this
//! Overwatch doesn't know makes the ledger unreadable, never silently dropped.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::calendar::Ticks;
use crate::error::{Code, Error, Result};
use crate::os::file;
use crate::reckoning::ExitClass;
use crate::standing_orders::Ports;

/// The format this Overwatch writes and the newest it reads. Format 2 added `last_exit`;
/// format 3 added `stop.reposted`, `stop.forced` and `last_exit.op_id` (`conan-recovery.md`,
/// amendment of 2026-10-26, item 5). Format 4 records confirmed WM_CLOSE delivery.
/// Format 5 separates force intent from confirmed termination. Format 6 adds `footprint`
/// (`conan-recovery.md`, amendment of 2026-11-01). Format 7 adds `operation`, for a Start
/// (amendment of 2026-11-08). Format 8 adds `stop.log_mark` (amendment of 2026-11-08, later).
/// Format 9 adds `restart` (amendment of 2026-11-08, slice 4.3 opening). Format 10 adds
/// `stowage` and `last_exit.snapshot` (amendment of 2026-11-18, step A2 opening). Format 11 adds
/// `stop.scuttle` and `last_exit.restore_offer` (`conan-lifecycle.md`, amendment of 2026-11-18,
/// Scuttle).
pub const FORMAT: u32 = 14;
/// Every format this Overwatch reads: its own, and the ten before it.
const READS: [u32; 14] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, FORMAT];
const FILE: &str = "ledger.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ledger {
    pub format: u32,
    /// The install's final path.
    pub install: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<RecordedRun>,
    /// Boxed, as `last_exit` is, so a fine ledger is no larger to pass around than a
    /// failed read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<Box<StopRecord>>,
    /// How the last run this install's Overwatch knew of ended (`conan-lifecycle.md`,
    /// amendment of 2026-10-25: how a run ended is not a state). Written in the same write
    /// that forgets the run, so it survives an Overwatch restart or upgrade.
    /// Boxed so a fine ledger is no larger to pass around than a failed read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_exit: Option<Box<ExitRecord>>,
    /// What the last run the Overwatch watched to its exit needed of the machine, for the
    /// start preflight's memory check. An unwatched exit leaves it as it was. Boxed, as
    /// `last_exit` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footprint: Option<Box<Footprint>>,
    /// The one operation under way besides a stop (`conan-recovery.md` §1.2, §4): written
    /// before its first side effect, at each stage proven, and removed when it completes or is
    /// abandoned. Slice 4.2 writes the first kind, Start (§4.1). Boxed, as `last_exit` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<Box<Operation>>,
    /// A restart under way: an ordinary stop, then an ordinary start, each in its own record
    /// with its own `op_id` (`conan-recovery.md` §4.3, amendment of 2026-11-08, slice 4.3
    /// opening). Written with its stop's record, before `WM_CLOSE`. Boxed, as `last_exit` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restart: Option<Box<RestartRecord>>,
    /// A mount or a wipe under way, or halted with the world's place empty
    /// (`conan-recovery.md` §4.5). Its own field beside `operation`, which a Start owns; the
    /// watchkeeper never lets the two coexist. Boxed, as `last_exit` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stowage: Option<Box<Stowage>>,
    /// A Workshop mod being downloaded while the server is stopped, to be added to the mod list
    /// once it's there (`conan-mods.md`, A4.3 opening, item 1; format 13). Never beside a start
    /// or a mount. Boxed, as `last_exit` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetch: Option<Box<Fetch>>,
}

/// A Workshop mod's download, as recorded: written before SteamCMD runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fetch {
    pub op_id: String,
    pub requested_at: String,
    /// The Workshop item, and the content Steam named for it when it was confirmed.
    pub id: String,
    pub content: String,
    /// Its name on the Workshop, for what's said about it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// SteamCMD, its identity on record before it ran, detached as for an update.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steamcmd: Option<SpawnedStub>,
}

/// A mount or a wipe, as recorded: written before each stage's side effect (§1.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stowage {
    pub op_id: String,
    pub kind: StowageKind,
    pub requested_at: String,
    pub stage: StowageStage,
    /// The slot the world is moved into, named before it moves.
    pub slot: String,
    /// A mount's source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<crate::hold::Source>,
    /// A wipe's option: also delete Conan's rolling backups (saves §5.4).
    #[serde(default)]
    pub delete_rolling_backups: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum StowageKind {
    Mount,
    Wipe,
}

/// How far a mount or a wipe has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum StowageStage {
    /// The source is being copied beside the world and checked, and the world checked; nothing
    /// has moved. Interrupted: the copy is removed and the operation forgotten.
    Checking,
    /// The world is being moved into its slot. Interrupted: the move is completed, which is
    /// always safe (D7, part 1).
    Stowing,
    /// A mount's: the world is in its slot and its place is empty; the source goes in. Also how
    /// a mount halts (D7, part 2; saves amendment of 2026-11-18, item 2): Start is denied, and
    /// only a new mount, of the same source or the slot, fills the place. Never resumed alone.
    Placing,
}

impl StowageStage {
    pub fn as_str(self) -> &'static str {
        match self {
            StowageStage::Checking => "checking",
            StowageStage::Stowing => "stowing",
            StowageStage::Placing => "placing",
        }
    }
}

/// Where a clean exit's after-stop snapshot stands (saves amendment of 2026-11-18, item 5).
/// Written `pending` in the same write as the exit, so it's taken once, even across an
/// Overwatch restart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum AfterStopSnapshot {
    Pending,
    /// The slot it made.
    Taken(String),
    /// Why it couldn't be made; it never blocked the server (item 3).
    Failed(String),
}

/// A restart, as recorded: how far it has got, and the stop and start it's made of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RestartRecord {
    pub op_id: String,
    pub requested_at: String,
    pub stage: RestartStage,
    /// Its stop's `op_id`.
    pub stop: String,
    /// Its start's `op_id`, from `starting` on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
}

/// How far a restart has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum RestartStage {
    /// Its stop is under way: the `stop` record is its.
    Stopping,
    /// Its stop ended verified, in the same write as this stage; its start hasn't begun.
    Stopped,
    /// Its start is under way: the start `operation` is its.
    Starting,
}

impl RestartStage {
    pub fn as_str(self) -> &'static str {
        match self {
            RestartStage::Stopping => "stopping",
            RestartStage::Stopped => "stopped",
            RestartStage::Starting => "starting",
        }
    }
}

/// An operation in progress, as recorded (§1.2). `requested_by` and `authorizes` arrive with
/// the slices that need them: no client name reaches a command yet, and a plain Start
/// authorizes only itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    pub op_id: String,
    pub kind: OperationKind,
    pub requested_at: String,
    pub stage: StartStage,
    /// What the server is asked to bind (`reveille::arguments`), so what it did bind can be
    /// checked against it.
    pub ports: Ports,
    /// The stub, from `spawned` on: its identity, written before it was resumed (§4.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stub: Option<SpawnedStub>,
    /// The update stage before the spawn (`conan-automation.md`, A4.2c's contract; format 12):
    /// what the check decided, the snapshot it took, and the SteamCMD it ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refit: Option<Box<RefitRecord>>,
}

/// A start's update stage, as recorded: each field written before the side effect it names.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefitRecord {
    /// What the check decided to download; None until it has, or when there was nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<crate::refit::Plan>,
    /// The before-update slot, once taken; or why it couldn't be, which skips the update.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<AfterStopSnapshot>,
    /// SteamCMD, created suspended, its identity on record before it ran (`conan-recovery.md`
    /// §4.6). It's spawned detached, so it outlives an Overwatch lost while it downloads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steamcmd: Option<SpawnedStub>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationKind {
    Start,
    /// The update stage alone, with no spawn after it (`conan-automation.md`, amendment of
    /// 2026-11-21; format 14): the Update button, while the server is stopped.
    Update,
}

/// How far a Start has proven itself (`conan-recovery.md` §4.1). `preflight` has no stage of
/// its own on record: it changes nothing, and is re-run whenever a start is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum StartStage {
    /// The update check runs (`conan-automation.md`, A4.2c's contract): it changes nothing.
    Checking,
    /// The before-update slot is being taken (saves §3).
    Snapshotting,
    /// SteamCMD downloads (the state Updating), recorded before it runs.
    Updating,
    /// SteamCMD has exited; the manifests are read.
    Verifying,
    /// Recorded before `CreateProcess`; the stub may or may not exist. Never retried.
    Spawning,
    /// The stub exists, suspended, and its identity is on record; next, it's resumed.
    Spawned,
    /// The stub runs; its server is looked for among its children.
    Identifying,
    /// The server is identified and recorded as `run`; it's watched until it's ready.
    Starting,
}

impl StartStage {
    pub fn as_str(self) -> &'static str {
        match self {
            StartStage::Checking => "checking",
            StartStage::Snapshotting => "snapshotting",
            StartStage::Updating => "updating",
            StartStage::Verifying => "verifying",
            StartStage::Spawning => "spawning",
            StartStage::Spawned => "spawned",
            StartStage::Identifying => "identifying",
            StartStage::Starting => "starting",
        }
    }
}

/// The stub a Start created: its identity, and its first thread, by which a stub recorded but
/// never resumed is resumed on recovery (`os::spawn::resume_recorded`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpawnedStub {
    pub pid: u32,
    /// Creation time, as FILETIME ticks.
    pub created: u64,
    /// The program's final path.
    pub image: String,
    pub thread: u32,
}

/// A watched run's memory peaks, read through its handle at its exit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Footprint {
    pub pid: u32,
    /// The run's creation time, as FILETIME ticks.
    pub created: u64,
    /// Its largest working set, in bytes.
    pub peak_working_set: u64,
    /// Its largest private commit, in bytes.
    pub peak_commit: u64,
    /// When the Overwatch read them, as FILETIME ticks.
    pub observed: u64,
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
    /// Only for an exit the Overwatch watched (it held the process handle).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<u32>,
    pub recoverable: bool,
    /// When the Overwatch classified it, as FILETIME ticks.
    pub observed: u64,
    /// The stop the run ended under, when Mosaic had asked for one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op_id: Option<String>,
    /// A crash's record folder (`inquest`), when one was written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crash_record: Option<String>,
    /// For a clean exit: its after-stop snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<AfterStopSnapshot>,
    /// For a scuttled run: the offer to restore a world from before it, open until a restore, a
    /// start or the user's Dismiss closes it (`conan-lifecycle.md`, amendment of 2026-11-18,
    /// Scuttle, item 4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore_offer: Option<RestoreOffer>,
}

/// Where a scuttle's restore offer stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum RestoreOffer {
    Open,
    /// A mount completed: the source it put in place.
    Restored(String),
    /// The server was started without a restore.
    Started,
    /// The user dismissed it.
    Dismissed,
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

/// A stop Mosaic requested for `run` (§1.2), written before `WM_CLOSE` is posted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StopRecord {
    pub op_id: String,
    pub requested_at: String,
    /// The server was seen taking the stop: its control window gone, or `Engine exit requested`
    /// in the run's log at or after `log_mark` (lifecycle §4.2).
    pub acknowledged: bool,
    /// How long the run's log was when the stop was recorded, before `WM_CLOSE` was posted: an
    /// exit request beginning there or later was written after it. None when the run has no
    /// log bound, its log couldn't be read then, or the record predates format 8; only the
    /// window's going acknowledges such a stop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_mark: Option<u64>,
    /// Legacy format-3 evidence of a re-post. Read so an old ledger is never discarded;
    /// recovery no longer posts on its own (2026-10-29 amendment).
    #[serde(default)]
    pub reposted: bool,
    /// The stop was delivered: `WM_CLOSE` returned Posted, or, for a prepared request recovery
    /// found, the run's log shows its exit requested at or after `log_mark` (the journal's
    /// `stop_delivery_confirmed` says which; `conan-recovery.md`, amendment of 2026-11-08,
    /// delivery by the log). False for a prepared request or an older ledger whose delivery
    /// cannot be proven; recovery never infers success from the record's mere presence.
    #[serde(default)]
    pub posted: bool,
    /// Durable intent, written before calling TerminateProcess. This does not prove that
    /// Windows accepted the request and is never replayed during recovery.
    #[serde(default)]
    pub force_pending: bool,
    /// Windows accepted TerminateProcess for the exact process. Written only afterward.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forced: Option<String>,
    /// The force is a scuttle: the user's emergency kill of a running server, written with its
    /// intent (`conan-lifecycle.md`, amendment of 2026-11-18, Scuttle, item 3).
    #[serde(default)]
    pub scuttle: bool,
}

impl StopRecord {
    pub fn new(op_id: String, requested_at: String) -> StopRecord {
        StopRecord { op_id, requested_at, acknowledged: false, log_mark: None, reposted: false, posted: false, force_pending: false, forced: None, scuttle: false }
    }
}

/// What reading the ledger found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    Fine(Ledger),
    /// The quarters exist but hold no ledger: history was lost, not absent (§1.4).
    Missing,
    /// It exists but can't be read or parsed, or names another install.
    Unreadable(String),
    /// A newer Overwatch wrote it, in a format this one doesn't know.
    Newer(u32),
}

impl Ledger {
    pub fn new(install: String) -> Ledger {
        Ledger { format: FORMAT, install, run: None, stop: None, last_exit: None, footprint: None, operation: None, restart: None, stowage: None, fetch: None }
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
        Some(format) => return Read::Unreadable(format!("{FILE} is format {format}, which no Overwatch writes")),
        None => return Read::Unreadable(format!("{FILE} has no format number")),
    }
    match serde_json::from_value::<Ledger>(value) {
        // An older format is a subset of this one, so it's held (and written back) as this one.
        Ok(mut ledger) if ledger.install == install => {
            if ledger.format < 5 && let Some(stop) = &mut ledger.stop {
                // Older writers stored `forced` before the OS call. A failed call plus a
                // failed rollback could leave it set, so it cannot count as confirmation.
                stop.force_pending = stop.forced.take().is_some();
            }
            ledger.format = FORMAT;
            Read::Fine(ledger)
        }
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
        .map_err(|error| error.recode(Code::DataFolder, "Can't write the Overwatch's ledger"))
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
    use crate::quarters::Quarters;

    const INSTALL: &str = r"C:\Conan";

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
        let (root, quarters) = Quarters::scratch("ledger-round-trip");
        assert_eq!(read(quarters.dir(), INSTALL), Read::Missing);
        let ledger = Ledger { run: Some(run()), ..Ledger::new(INSTALL.into()) };
        write(quarters.dir(), &ledger).expect("write");
        assert_eq!(read(quarters.dir(), INSTALL), Read::Fine(ledger));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_staged_ledger_does_not_make_a_missing_target_readable() {
        let (root, quarters) = Quarters::scratch("ledger-stranded-stage");
        let staged = quarters.path("ledger.json.new");
        fs::write(&staged, serde_json::to_vec(&Ledger::new(INSTALL.into())).expect("json")).expect("stage");
        assert_eq!(read(quarters.dir(), INSTALL), Read::Missing, "a failed replace must not silently promote unconfirmed intent");
        assert!(staged.exists(), "leave the bytes for inspection");
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_torn_garbage_unknown_or_foreign_ledger_is_unreadable_never_empty() {
        let (root, quarters) = Quarters::scratch("ledger-torn");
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
        fs::write(quarters.path(FILE), r#"{"format":15,"install":"C:\\Conan"}"#).expect("plant");
        assert_eq!(read(quarters.dir(), INSTALL), Read::Newer(15));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_format_1_ledger_reads_as_one_with_no_exit_and_is_written_back_as_the_current_format() {
        let (root, quarters) = Quarters::scratch("ledger-format-1");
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
            op_id: None,
            crash_record: None,
            snapshot: None,
            restore_offer: None,
        };
        let next = Ledger { run: None, last_exit: Some(Box::new(exit)), ..ledger };
        write(quarters.dir(), &next).expect("write");
        let written: Value = serde_json::from_slice(&fs::read(quarters.path(FILE)).expect("read")).expect("json");
        assert_eq!(written["format"], FORMAT);
        assert_eq!(read(quarters.dir(), INSTALL), Read::Fine(next));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_format_6_ledger_has_no_operation_and_a_start_s_record_reads_back() {
        let (root, quarters) = Quarters::scratch("ledger-operation");
        fs::write(quarters.path(FILE), serde_json::json!({"format": 6, "install": INSTALL}).to_string()).expect("plant");
        let Read::Fine(ledger) = read(quarters.dir(), INSTALL) else { panic!("a format-6 ledger reads") };
        assert_eq!((ledger.format, ledger.operation.as_ref()), (FORMAT, None));
        let operation = Operation {
            op_id: "start-1".into(),
            kind: OperationKind::Start,
            requested_at: "2026-11-08T00:00:00.0000000Z".into(),
            stage: StartStage::Spawned,
            ports: Ports { game: 7787, query: 27025 },
            stub: Some(SpawnedStub { pid: 7364, created: 134_000_000_000_000_000, image: r"C:\Conan\ConanSandboxServer.exe".into(), thread: 9 }),
            refit: None,
        };
        let next = Ledger { operation: Some(Box::new(operation)), ..ledger };
        write(quarters.dir(), &next).expect("write");
        let text = fs::read_to_string(quarters.path(FILE)).expect("read");
        assert!(text.contains(r#""stage": "spawned""#) && text.contains(r#""kind": "start""#), "{text}");
        assert_eq!(read(quarters.dir(), INSTALL), Read::Fine(next));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_format_7_stop_has_no_log_mark_and_a_mark_reads_back() {
        let (root, quarters) = Quarters::scratch("ledger-log-mark");
        let run = serde_json::to_value(run()).expect("run");
        let stop = serde_json::json!({"op_id": "stop-1", "requested_at": "2026-11-08T00:00:00.0000000Z", "acknowledged": false, "posted": true});
        let planted = serde_json::json!({"format": 7, "install": INSTALL, "run": run, "stop": stop});
        fs::write(quarters.path(FILE), planted.to_string()).expect("plant");
        let Read::Fine(ledger) = read(quarters.dir(), INSTALL) else { panic!("a format-7 ledger reads") };
        let stop = ledger.stop.clone().expect("stop");
        assert_eq!((ledger.format, stop.log_mark, stop.posted), (FORMAT, None, true));
        let next = Ledger { stop: Some(Box::new(StopRecord { log_mark: Some(18_446), ..*stop })), ..ledger };
        write(quarters.dir(), &next).expect("write");
        assert!(fs::read_to_string(quarters.path(FILE)).expect("read").contains(r#""log_mark": 18446"#));
        assert_eq!(read(quarters.dir(), INSTALL), Read::Fine(next));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_format_8_ledger_has_no_restart_and_a_restart_s_record_reads_back() {
        let (root, quarters) = Quarters::scratch("ledger-restart");
        fs::write(quarters.path(FILE), serde_json::json!({"format": 8, "install": INSTALL}).to_string()).expect("plant");
        let Read::Fine(ledger) = read(quarters.dir(), INSTALL) else { panic!("a format-8 ledger reads") };
        assert_eq!((ledger.format, ledger.restart.as_ref()), (FORMAT, None));
        let restart = RestartRecord {
            op_id: "restart-1".into(),
            requested_at: "2026-11-08T00:00:00.0000000Z".into(),
            stage: RestartStage::Starting,
            stop: "stop-1".into(),
            start: Some("start-1".into()),
        };
        let next = Ledger { restart: Some(Box::new(restart)), ..ledger };
        write(quarters.dir(), &next).expect("write");
        let text = fs::read_to_string(quarters.path(FILE)).expect("read");
        assert!(text.contains(r#""stage": "starting""#) && text.contains(r#""start": "start-1""#), "{text}");
        assert_eq!(read(quarters.dir(), INSTALL), Read::Fine(next));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_format_9_ledger_has_no_stowage_and_a_halted_mount_and_a_pending_snapshot_read_back() {
        let (root, quarters) = Quarters::scratch("ledger-stowage");
        fs::write(quarters.path(FILE), serde_json::json!({"format": 9, "install": INSTALL}).to_string()).expect("plant");
        let Read::Fine(ledger) = read(quarters.dir(), INSTALL) else { panic!("a format-9 ledger reads") };
        assert_eq!((ledger.format, ledger.stowage.as_ref()), (FORMAT, None));
        let stowage = Stowage {
            op_id: "mount-1".into(),
            kind: StowageKind::Mount,
            requested_at: "2026-11-18T00:00:00.0000000Z".into(),
            stage: StowageStage::Placing,
            slot: "before-mount 2026-11-18T00-00-00Z".into(),
            source: Some(crate::hold::Source::ConanBackup("game_0_backup_1.db".into())),
            delete_rolling_backups: false,
        };
        let exit = ExitRecord {
            class: ExitClass::StoppedByMosaic,
            reason: None,
            pid: 7364,
            created: 134_000_000_000_000_000,
            exit_code: Some(0),
            recoverable: false,
            observed: 134_000_000_100_000_000,
            op_id: Some("stop-1".into()),
            crash_record: None,
            snapshot: Some(AfterStopSnapshot::Pending),
            restore_offer: Some(RestoreOffer::Open),
        };
        let next = Ledger { stowage: Some(Box::new(stowage)), last_exit: Some(Box::new(exit)), ..ledger };
        write(quarters.dir(), &next).expect("write");
        let text = fs::read_to_string(quarters.path(FILE)).expect("read");
        assert!(text.contains(r#""stage": "placing""#) && text.contains(r#""snapshot": "pending""#), "{text}");
        assert_eq!(read(quarters.dir(), INSTALL), Read::Fine(next));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_format_5_ledger_has_no_footprint_and_a_footprint_reads_back() {
        let (root, quarters) = Quarters::scratch("ledger-footprint");
        fs::write(quarters.path(FILE), serde_json::json!({"format": 5, "install": INSTALL}).to_string()).expect("plant");
        let Read::Fine(ledger) = read(quarters.dir(), INSTALL) else { panic!("a format-5 ledger reads") };
        assert_eq!((ledger.format, ledger.footprint.as_ref()), (FORMAT, None));
        let footprint = Footprint { pid: 7364, created: 134_000_000_000_000_000, peak_working_set: 9_000_000_000, peak_commit: 11_000_000_000, observed: 134_000_000_100_000_000 };
        let next = Ledger { footprint: Some(Box::new(footprint)), ..ledger };
        write(quarters.dir(), &next).expect("write");
        assert_eq!(read(quarters.dir(), INSTALL), Read::Fine(next));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_format_2_stop_reads_as_never_posted_or_forced() {
        let (root, quarters) = Quarters::scratch("ledger-format-2");
        let run = serde_json::to_value(run()).expect("run");
        let stop = serde_json::json!({"op_id": "stop-1", "requested_at": "2026-10-25T00:00:00.0000000Z", "acknowledged": true});
        let planted = serde_json::json!({"format": 2, "install": INSTALL, "run": run, "stop": stop});
        fs::write(quarters.path(FILE), planted.to_string()).expect("plant");
        let Read::Fine(ledger) = read(quarters.dir(), INSTALL) else { panic!("a format-2 ledger reads") };
        let expected = StopRecord { acknowledged: true, ..StopRecord::new("stop-1".into(), "2026-10-25T00:00:00.0000000Z".into()) };
        assert_eq!((ledger.format, ledger.stop), (FORMAT, Some(Box::new(expected))));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_format_3_stop_has_no_confirmed_post_on_recovery() {
        let (root, quarters) = Quarters::scratch("ledger-format-3-stop");
        let mut legacy = serde_json::to_value(Ledger {
            stop: Some(Box::new(StopRecord { reposted: true, ..StopRecord::new("stop-1".into(), "2026-10-26T00:00:00Z".into()) })),
            ..Ledger::new(INSTALL.into())
        })
        .expect("legacy ledger");
        legacy["format"] = serde_json::json!(3);
        legacy["stop"].as_object_mut().expect("stop").remove("posted");
        fs::write(quarters.path(FILE), legacy.to_string()).expect("plant");
        let Read::Fine(ledger) = read(quarters.dir(), INSTALL) else { panic!("format 3 reads") };
        assert_eq!(ledger.format, FORMAT);
        assert!(!ledger.stop.expect("stop").posted, "a legacy re-post proves no successful delivery");
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn older_force_records_are_pending_because_the_old_writer_recorded_before_the_os_call() {
        let (root, quarters) = Quarters::scratch("ledger-legacy-force");
        for format in [3, 4] {
            let mut legacy = serde_json::to_value(Ledger {
                stop: Some(Box::new(StopRecord { forced: Some("2026-10-26T00:01:00Z".into()), ..StopRecord::new("force-1".into(), "2026-10-26T00:00:00Z".into()) })),
                ..Ledger::new(INSTALL.into())
            })
            .expect("legacy ledger");
            legacy["format"] = serde_json::json!(format);
            legacy["stop"].as_object_mut().expect("stop").remove("force_pending");
            fs::write(quarters.path(FILE), legacy.to_string()).expect("plant");
            let Read::Fine(ledger) = read(quarters.dir(), INSTALL) else { panic!("legacy force reads") };
            let stop = ledger.stop.expect("stop");
            assert!(stop.force_pending);
            assert_eq!(stop.forced, None, "legacy intent is not proof of Windows accepting it");
        }
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn discard_sets_the_old_ledger_aside_and_starts_fresh() {
        let (root, quarters) = Quarters::scratch("ledger-discard");
        fs::write(quarters.path(FILE), "torn{").expect("plant");
        let aside = discard(quarters.dir(), INSTALL).expect("discard").expect("set aside");
        assert_eq!(fs::read_to_string(&aside).expect("kept"), "torn{", "never deleted");
        assert_eq!(read(quarters.dir(), INSTALL), Read::Fine(Ledger::new(INSTALL.into())));
        fs::remove_dir_all(root).expect("clean up");
    }
}
