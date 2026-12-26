//! The watchkeeper: the one owner of the install's state. At start it reckons the state from
//! the ledger and the world (`conan-recovery.md` §3); from then on it keeps the state true. It
//! watches the run it knows (its process handle, control window, ports and log) and re-takes
//! the census while it knows of none. It carries out the commands that change the record or
//! the server (Adopt, Discard, Adopt-ledger, Start, Stop, Scuttle, Restart) and answers the start
//! preflight and `op_status`. It publishes every change as a snapshot, and journals every
//! decision with its reason.
//!
//! It runs on its own thread, because every observation is a blocking
//! Windows call. Its one clock is how often it looks (`TICK`). No transition is triggered by
//! time: each comes from a process fact, a window, a port or a log line (`CLAUDE.md` §2). A
//! stop has no timeout: it ends when the process does (lifecycle §4.3).

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::thread::JoinHandle;
use std::time::Duration;

use mosaic_core::conduit::{Error as WireError, code as conduit_code};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use crate::assay;
use crate::bulletin::Bulletin;
use crate::calendar::Ticks;
use crate::census::{self, Resident, Role};
use crate::error::{Code, Error, Result};
use crate::identity::{self, CreationTime, ProcessIdentity, Recheck};
use crate::inquest::{self, Inquiry, LastSeen};
use crate::install::{CONTROL_WINDOW_CLASS, Install};
use crate::journal::Journal;
use crate::ledger::{
    self, ExitRecord, Footprint, Ledger, Operation, OperationKind, Origin, Read as LedgerRead, RecordedRun, RestartRecord,
    RestartStage, RestoreOffer, SpawnedStub, StartStage, StopRecord, StowageKind,
};
use crate::memoir::Memoir;
use crate::muster;
use crate::os::endpoint::{self, Protocol};
use crate::os::process::{self, Opened, Peaks, Process};
use crate::os::spawn;
use crate::os::terminate::{self, Termination};
use crate::os::window::{self, Closing};
use crate::protocol::{
    Activity, AdoptLedgerParams, AdoptParams, Adopted, AssayFacts, AssayResult, Can, Discarded, Event, ExitFacts,
    LedgerAdopted, LedgerFacts, LedgerStatus, OpDone, OpKind, OpOutcome, OpProgress, OpResult, OpStatus,
    OpStatusParams, OrphanFacts, Permission, Preflight, RestartFacts, RestartRequested, ScuttleParams, ServerFacts, StartFacts,
    StartRequested, Started, State, StopFacts, StopRequested, StowageFacts, code,
};
use crate::protocol::{AddWorkshopModParams, ModListEditDiscarded, ModListResolved, ModListSet, ResolveModListParams, SetModListParams, UpdateCheckRequested, WorkshopModAdded};
use crate::protocol::{Capability, CapabilityFacts, CapabilityStatus, CaptureParams, Captured, Passwords, DeleteSlotParams, MountParams, Mounted, RestoreDismissed, SlotDeleted, Slots, WipeParams, Wiped};
use crate::pulse::{Pulse, Reading};
use crate::quarters::{Orphan, Quarters};
use crate::reckoning::{self, Acknowledgement, Change, Exit, ExitClass, Reckoning, Sighting, Unknown, Verdict, World};
use crate::relief::{self, AfterStop, Step};
use crate::reveille;
use crate::run_log::{self, Heard, Said, Tail};
use crate::standing_orders::Ports;
use crate::vitals;

mod lookout;
mod outfitting;
mod purser;
mod provisioning;
mod quartermaster;
mod bosun;
mod refitting;
mod signalman;
mod stowing;

/// How often the watchkeeper looks when nothing asks it to.
pub const TICK: Duration = Duration::from_secs(1);
/// Orders waiting for the watchkeeper; one more is refused, never queued without bound.
const ORDER_QUEUE: usize = 16;
/// The exit code a scuttled server is ended with. Nothing reads it as a fact: a scuttled run's
/// class comes from the ledger's record of the scuttle, never from this code.
const SCUTTLED_EXIT_CODE: u32 = 1;

/// A command for the watchkeeper, with where its answer goes.
enum Order {
    Adopt(AdoptParams, Reply<Adopted>),
    DiscardLedger(Reply<Discarded>),
    AdoptLedger(AdoptLedgerParams, Reply<LedgerAdopted>),
    Start(Reply<StartRequested>),
    Stop(Reply<StopRequested>),
    Scuttle(ScuttleParams, Reply<StopRequested>),
    Passwords(Reply<Passwords>),
    DismissRestore(Reply<RestoreDismissed>),
    Preflight(Reply<Preflight>),
    Restart(Reply<RestartRequested>),
    OpStatus(OpStatusParams, Reply<OpStatus>),
    Slots(Reply<Slots>),
    Capture(CaptureParams, Reply<Captured>),
    DeleteSlot(DeleteSlotParams, Reply<SlotDeleted>),
    Mount(MountParams, Reply<Mounted>),
    Wipe(WipeParams, Reply<Wiped>),
    SetModList(SetModListParams, Reply<ModListSet>),
    DiscardModListEdit(Reply<ModListEditDiscarded>),
    ResolveModList(ResolveModListParams, Reply<ModListResolved>),
    CheckUpdates(Reply<UpdateCheckRequested>),
    Schedule(Reply<crate::standing_orders::Schedule>),
    SetSchedule(crate::protocol::SetScheduleParams, Reply<crate::protocol::ScheduleSet>),
    AbortCountdown(Reply<crate::protocol::CountdownAborted>),
    AddWorkshopMod(AddWorkshopModParams, Reply<WorkshopModAdded>),
    ModPicture(crate::protocol::ModPictureParams, Reply<crate::protocol::ModPicture>),
    ModLines(crate::protocol::ModLinesParams, Reply<crate::protocol::ModLinesPage>),
    SetSteamKey(crate::protocol::SetSteamKeyParams, Reply<crate::protocol::SteamKeyKept>),
    ForgetSteamKey(Reply<crate::protocol::SteamKeyKept>),
    SteamKey(Reply<Option<String>>),
    Update(Reply<crate::protocol::UpdateRequested>),
    Provision(Reply<crate::protocol::UpdateRequested>),
    RconCommand(crate::protocol::RconCommandParams, Reply<crate::protocol::RconReply>),
    Broadcast(crate::protocol::BroadcastParams, Reply<crate::protocol::RconReply>),
    RconHistory(Reply<crate::protocol::RconHistory>),
    SetRcon(crate::protocol::SetRconParams, Reply<crate::protocol::RconSet>),
    SetSettings(crate::protocol::SetSettingsParams, Reply<crate::protocol::SettingsSet>),
    ResolveSetting(crate::protocol::ResolveSettingParams, Reply<crate::protocol::SettingResolved>),
    SetLaunch(crate::protocol::SetLaunchParams, Reply<crate::protocol::LaunchSet>),
    SettingsSheet(crate::protocol::SettingsSheetParams, Reply<crate::protocol::SettingsSheet>),
    RawFile(crate::protocol::RawFileParams, Reply<crate::protocol::RawFile>),
    SaveRawFile(crate::protocol::SaveRawFileParams, Reply<crate::protocol::SettingsSet>),
    LogPath(crate::protocol::LogSource, Reply<(PathBuf, bool)>),
    Saved(Reply<PathBuf>),
    Bearings(Reply<Vec<crate::bearings::Bearing>>),
    /// Wakes it to see the stop flag, or to hear what the signalman has said.
    Wake,
}

type Reply<T> = oneshot::Sender<std::result::Result<T, WireError>>;

/// How the switchboard hands commands to the watchkeeper.
#[derive(Clone)]
pub struct Orders {
    sender: SyncSender<Order>,
}

impl Orders {
    /// Orders that reach no watchkeeper: every command is refused as `watchkeeper_unavailable`.
    /// For a switchboard running on its own, answering status only, as its tests run it.
    pub fn unheard() -> Orders {
        Orders { sender: sync_channel(1).0 }
    }

    pub async fn adopt(&self, params: AdoptParams) -> std::result::Result<Adopted, WireError> {
        self.ask(|reply| Order::Adopt(params, reply)).await
    }

    pub async fn discard_ledger(&self) -> std::result::Result<Discarded, WireError> {
        self.ask(Order::DiscardLedger).await
    }

    pub async fn adopt_ledger(&self, params: AdoptLedgerParams) -> std::result::Result<LedgerAdopted, WireError> {
        self.ask(|reply| Order::AdoptLedger(params, reply)).await
    }

    pub async fn start(&self) -> std::result::Result<StartRequested, WireError> {
        self.ask(Order::Start).await
    }

    pub async fn stop(&self) -> std::result::Result<StopRequested, WireError> {
        self.ask(Order::Stop).await
    }

    pub async fn scuttle(&self, params: ScuttleParams) -> std::result::Result<StopRequested, WireError> {
        self.ask(|reply| Order::Scuttle(params, reply)).await
    }

    pub async fn dismiss_restore(&self) -> std::result::Result<RestoreDismissed, WireError> {
        self.ask(Order::DismissRestore).await
    }

    pub async fn passwords(&self) -> std::result::Result<Passwords, WireError> {
        self.ask(Order::Passwords).await
    }

    pub async fn preflight(&self) -> std::result::Result<Preflight, WireError> {
        self.ask(Order::Preflight).await
    }

    pub async fn restart(&self) -> std::result::Result<RestartRequested, WireError> {
        self.ask(Order::Restart).await
    }

    pub async fn op_status(&self, params: OpStatusParams) -> std::result::Result<OpStatus, WireError> {
        self.ask(|reply| Order::OpStatus(params, reply)).await
    }

    pub async fn slots(&self) -> std::result::Result<Slots, WireError> {
        self.ask(Order::Slots).await
    }

    pub async fn capture(&self, params: CaptureParams) -> std::result::Result<Captured, WireError> {
        self.ask(|reply| Order::Capture(params, reply)).await
    }

    pub async fn delete_slot(&self, params: DeleteSlotParams) -> std::result::Result<SlotDeleted, WireError> {
        self.ask(|reply| Order::DeleteSlot(params, reply)).await
    }

    pub async fn mount(&self, params: MountParams) -> std::result::Result<Mounted, WireError> {
        self.ask(|reply| Order::Mount(params, reply)).await
    }

    pub async fn wipe(&self, params: WipeParams) -> std::result::Result<Wiped, WireError> {
        self.ask(|reply| Order::Wipe(params, reply)).await
    }

    pub async fn set_mod_list(&self, params: SetModListParams) -> std::result::Result<ModListSet, WireError> {
        self.ask(|reply| Order::SetModList(params, reply)).await
    }

    pub async fn discard_mod_list_edit(&self) -> std::result::Result<ModListEditDiscarded, WireError> {
        self.ask(Order::DiscardModListEdit).await
    }

    pub async fn resolve_mod_list(&self, params: ResolveModListParams) -> std::result::Result<ModListResolved, WireError> {
        self.ask(|reply| Order::ResolveModList(params, reply)).await
    }

    pub async fn check_updates(&self) -> std::result::Result<UpdateCheckRequested, WireError> {
        self.ask(Order::CheckUpdates).await
    }

    pub async fn schedule(&self) -> std::result::Result<crate::standing_orders::Schedule, WireError> {
        self.ask(Order::Schedule).await
    }

    pub async fn set_schedule(&self, params: crate::protocol::SetScheduleParams) -> std::result::Result<crate::protocol::ScheduleSet, WireError> {
        self.ask(|reply| Order::SetSchedule(params, reply)).await
    }

    pub async fn abort_countdown(&self) -> std::result::Result<crate::protocol::CountdownAborted, WireError> {
        self.ask(Order::AbortCountdown).await
    }

    pub async fn add_workshop_mod(&self, params: AddWorkshopModParams) -> std::result::Result<WorkshopModAdded, WireError> {
        self.ask(|reply| Order::AddWorkshopMod(params, reply)).await
    }

    pub async fn mod_picture(&self, params: crate::protocol::ModPictureParams) -> std::result::Result<crate::protocol::ModPicture, WireError> {
        self.ask(|reply| Order::ModPicture(params, reply)).await
    }

    pub async fn mod_lines(&self, params: crate::protocol::ModLinesParams) -> std::result::Result<crate::protocol::ModLinesPage, WireError> {
        self.ask(|reply| Order::ModLines(params, reply)).await
    }

    pub async fn set_steam_key(&self, params: crate::protocol::SetSteamKeyParams) -> std::result::Result<crate::protocol::SteamKeyKept, WireError> {
        self.ask(|reply| Order::SetSteamKey(params, reply)).await
    }

    pub async fn forget_steam_key(&self) -> std::result::Result<crate::protocol::SteamKeyKept, WireError> {
        self.ask(Order::ForgetSteamKey).await
    }

    pub async fn update(&self) -> std::result::Result<crate::protocol::UpdateRequested, WireError> {
        self.ask(Order::Update).await
    }

    pub async fn provision(&self) -> std::result::Result<crate::protocol::UpdateRequested, WireError> {
        self.ask(Order::Provision).await
    }

    pub async fn rcon_command(&self, params: crate::protocol::RconCommandParams) -> std::result::Result<crate::protocol::RconReply, WireError> {
        self.ask(|reply| Order::RconCommand(params, reply)).await
    }

    pub async fn broadcast(&self, params: crate::protocol::BroadcastParams) -> std::result::Result<crate::protocol::RconReply, WireError> {
        self.ask(|reply| Order::Broadcast(params, reply)).await
    }

    pub async fn rcon_history(&self) -> std::result::Result<crate::protocol::RconHistory, WireError> {
        self.ask(Order::RconHistory).await
    }

    pub async fn set_rcon(&self, params: crate::protocol::SetRconParams) -> std::result::Result<crate::protocol::RconSet, WireError> {
        self.ask(|reply| Order::SetRcon(params, reply)).await
    }

    pub async fn set_settings(&self, params: crate::protocol::SetSettingsParams) -> std::result::Result<crate::protocol::SettingsSet, WireError> {
        self.ask(|reply| Order::SetSettings(params, reply)).await
    }

    pub async fn resolve_setting(&self, params: crate::protocol::ResolveSettingParams) -> std::result::Result<crate::protocol::SettingResolved, WireError> {
        self.ask(|reply| Order::ResolveSetting(params, reply)).await
    }

    pub async fn settings_sheet(&self, params: crate::protocol::SettingsSheetParams) -> std::result::Result<crate::protocol::SettingsSheet, WireError> {
        self.ask(|reply| Order::SettingsSheet(params, reply)).await
    }

    pub async fn raw_file(&self, params: crate::protocol::RawFileParams) -> std::result::Result<crate::protocol::RawFile, WireError> {
        self.ask(|reply| Order::RawFile(params, reply)).await
    }

    pub async fn save_raw_file(&self, params: crate::protocol::SaveRawFileParams) -> std::result::Result<crate::protocol::SettingsSet, WireError> {
        self.ask(|reply| Order::SaveRawFile(params, reply)).await
    }

    pub async fn set_launch(&self, params: crate::protocol::SetLaunchParams) -> std::result::Result<crate::protocol::LaunchSet, WireError> {
        self.ask(|reply| Order::SetLaunch(params, reply)).await
    }

    /// Which file a log source is now, and whether what writes it runs.
    pub async fn log_path(&self, source: crate::protocol::LogSource) -> std::result::Result<(PathBuf, bool), WireError> {
        self.ask(|reply| Order::LogPath(source, reply)).await
    }

    /// The server's `ConanSandbox\Saved` folder, for what a mod keeps there (`scuttlebutt`).
    pub async fn saved(&self) -> std::result::Result<PathBuf, WireError> {
        self.ask(Order::Saved).await
    }

    /// Where every part of the install is, for the Setup box (`bearings`).
    pub async fn bearings(&self) -> std::result::Result<Vec<crate::bearings::Bearing>, WireError> {
        self.ask(Order::Bearings).await
    }

    /// The kept Steam Web API key, if one is, for a search made off the watch. Never sent to a
    /// client.
    pub async fn steam_key(&self) -> std::result::Result<Option<String>, WireError> {
        self.ask(Order::SteamKey).await
    }

    async fn ask<T>(&self, order: impl FnOnce(Reply<T>) -> Order) -> std::result::Result<T, WireError> {
        let (reply, answer) = oneshot::channel();
        self.sender.try_send(order(reply)).map_err(|error| {
            let why = match error {
                TrySendError::Full(_) => "its order queue is full",
                TrySendError::Disconnected(_) => "it has stopped",
            };
            WireError::new(code::WATCHKEEPER_UNAVAILABLE, format!("The Overwatch can't take the order: {why}"))
        })?;
        answer.await.map_err(|_| {
            WireError::new(code::WATCHKEEPER_UNAVAILABLE, "The Overwatch stopped before answering")
        })?
    }
}

/// The running watchkeeper: its orders, and how to stop it.
pub struct Watch {
    orders: Orders,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Watch {
    /// Reads (or, in a fresh data folder, starts) the ledger, then reckons and keeps watch on
    /// its own thread, publishing to `bulletin`.
    pub fn start(install: Install, quarters: Quarters, memoir: Memoir, bulletin: Bulletin) -> Result<Watch> {
        let mut journal = Journal::open(&quarters)?;
        let named = install.root().display().to_string();
        let mut read = ledger::read(quarters.dir(), &named);
        if quarters.fresh() && read == LedgerRead::Missing {
            let first = Ledger::new(named.clone());
            ledger::write(quarters.dir(), &first)?;
            read = LedgerRead::Fine(first);
            let created = journal.record("ledger_created", json!({"install": named}));
            if let Err(error) = created {
                memoir.note(format!("watchkeeper: {error}"));
            }
        }
        let (sender, receiver) = sync_channel(ORDER_QUEUE);
        let stop = Arc::new(AtomicBool::new(false));
        // The RCON history from before this Overwatch (decision 4): read once, at its start.
        let seeded = journal.latest("rcon_command", 200).map(|entries| entries.into_iter().filter_map(signalman::entry_of).collect());
        let (seeded, seed_problem) = match seeded {
            Ok(seeded) => (seeded, None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        };
        let signalman = signalman::Signalman::start(sender.clone(), seeded)
            .map_err(|error| Error::new(Code::OsCall, format!("Can't start the RCON client: {error}")).with_os_error(&error))?;
        let mut keeper = Watchkeeper::new(install, quarters, memoir, journal, read, bulletin, signalman);
        if let Some(problem) = seed_problem {
            keeper.memoir.note(format!("watchkeeper: the RCON history couldn't be read back from the journal: {problem}"));
            keeper.journal_failure.get_or_insert(problem);
        }
        let flag = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("watchkeeper".into())
            .spawn(move || keeper.keep_watch(receiver, flag))
            .map_err(|error| Error::new(Code::OsCall, format!("Can't start the watchkeeper: {error}")).with_os_error(&error))?;
        Ok(Watch { orders: Orders { sender }, stop, thread: Some(thread) })
    }

    pub fn orders(&self) -> Orders {
        self.orders.clone()
    }

    /// Stops watching and waits for the watchkeeper to finish its current look.
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = self.orders.sender.try_send(Order::Wake);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The recorded run, matched and alive. Holding its handle keeps its PID from being reused.
struct Watched {
    run: RecordedRun,
    process: Process,
    sighting: Sighting,
}

/// An unclean world's check, and the files it was made of. None: they couldn't be read, or
/// the check was cut short by a server, so it's made again at the next look.
struct Unclean {
    files: Option<assay::WorldFiles>,
    facts: AssayFacts,
}

struct Watchkeeper {
    install: Install,
    quarters: Quarters,
    /// Whether the install's server is in place, as last looked at: false only for a folder laid
    /// on the slipway whose first download hasn't verified yet. The stub alone doesn't say: SteamCMD
    /// writes it long before the download is whole. None until looked at, or while the mark can't be
    /// read; then nothing is claimed about it.
    built: Option<bool>,
    memoir: Memoir,
    journal: Journal,
    ledger: LedgerRead,
    bulletin: Bulletin,
    watched: Option<Watched>,
    /// The recorded run's log, as far as it has been read.
    tail: Option<Tail>,
    /// The latest verdict and the sightings it rests on, which Adopt checks against.
    verdict: Verdict,
    sightings: Vec<Sighting>,
    said: Option<Said>,
    wal: bool,
    /// The world an unclean exit left, as last checked.
    unclean: Option<Unclean>,
    orphans: Vec<Orphan>,
    /// What the last look for moved installs couldn't check: while any, `orphans` may be short.
    orphan_problems: Vec<String>,
    journal_failure: Option<String>,
    /// A crash record that couldn't be written.
    inquest_failure: Option<String>,
    /// A change the ledger must record but can't yet; cleared when a write lands.
    ledger_failure: Option<String>,
    /// The fact that couldn't be read at the last look, noted once while it lasts.
    unread: Option<String>,
    /// The state last journaled, so only changes are, and when it began.
    journaled: Option<(State, Option<&'static str>)>,
    since: Ticks,
    /// The watched run's progress, look by look.
    pulse: Pulse,
    /// The stop this Overwatch process posted, by `op_id`, including a post whose ledger
    /// confirmation still needs to be retried.
    stop_posted: Option<String>,
    /// TerminateProcess returned success; a failed proof write is retried before looking.
    force_accepted: Option<(String, String)>,
    /// The stub this Overwatch process spawned, held until its server is identified, so its exit
    /// code is known if it dies first.
    stub: Option<Process>,
    /// The restart this Overwatch process recorded, by `op_id`: only its start ever follows its
    /// stop (`relief::next`; D6, extended).
    relieving: Option<String>,
    /// How a restart ended, decided, while the write that removes its record is retried.
    relief_ending: Option<OpDone>,
    /// Finished operations' outcomes, announced once the snapshot that holds them is published.
    done: Vec<OpDone>,
    /// Why an interrupted mount or wipe can't be picked up yet, noted once while it lasts.
    stowage_problem: Option<String>,
    /// What the last pass of the archive of Conan's backups couldn't do; cleared by a clean one.
    archive_problem: Option<String>,
    /// What the watch sees of a running server, between looks (`lookout`).
    lookout: lookout::Lookout,
    /// What each Local line's pak says it carries (`outfitting`).
    ladings: outfitting::Ladings,
    /// Why the queued mod-list edit couldn't be settled at the last try; cleared by one that
    /// could (`outfitting`).
    docket_problem: Option<String>,
    /// The update check under way, and the last one's outcome (`quartermaster`).
    quartermaster: quartermaster::Quartermaster,
    /// The one RCON client (`signalman`).
    signalman: signalman::Signalman,
    /// Why the queued setting edits couldn't be settled at the last try (`purser`).
    settings_problem: Option<String>,
    /// The start whose update stage this Overwatch drives (`refitting`); None for one it found
    /// on record after being lost, which is never carried on to a spawn.
    refitting: Option<refitting::Refitting>,
    /// What the last Workshop download couldn't do, until the next succeeds (`provisioning`).
    fetch_problem: Option<String>,
    /// The schedule as it runs: the watch bill, the countdown and its warnings (`bosun`).
    bosun: bosun::Bosun,
}

impl Watchkeeper {
    fn new(install: Install, quarters: Quarters, memoir: Memoir, journal: Journal, ledger: LedgerRead, bulletin: Bulletin, signalman: signalman::Signalman) -> Watchkeeper {
        let mut keeper = Watchkeeper {
            install,
            quarters,
            memoir,
            journal,
            ledger,
            bulletin,
            watched: None,
            tail: None,
            verdict: Verdict::Unknown(Unknown::Reconciling),
            sightings: Vec::new(),
            said: None,
            wal: false,
            unclean: None,
            orphans: Vec::new(),
            orphan_problems: Vec::new(),
            journal_failure: None,
            built: None,
            inquest_failure: None,
            ledger_failure: None,
            unread: None,
            journaled: None,
            since: Ticks::now(),
            pulse: Pulse::default(),
            stop_posted: None,
            force_accepted: None,
            stub: None,
            relieving: None,
            relief_ending: None,
            done: Vec::new(),
            stowage_problem: None,
            archive_problem: None,
            lookout: lookout::Lookout::default(),
            ladings: outfitting::Ladings::default(),
            docket_problem: None,
            quartermaster: quartermaster::Quartermaster::default(),
            signalman,
            settings_problem: None,
            refitting: None,
            fetch_problem: None,
            bosun: bosun::Bosun::default(),
        };
        keeper.refresh_orphans();
        keeper
    }

    fn keep_watch(mut self, orders: Receiver<Order>, stop: Arc<AtomicBool>) {
        self.memoir.note(format!("watchkeeper: reckoning {}", self.install.root().display()));
        self.observe(Look::Tick);
        // The check at the Overwatch's start (`conan-automation.md`, amendment of 2026-10-25), for
        // an install SteamCMD made: one without Steam's manifest has nothing to compare.
        if matches!(crate::papers::server(&self.install), Ok(Some(_)))
            && let Err(refused) = self.check_updates()
        {
            self.memoir.note(format!("watchkeeper: the update check at start couldn't begin: {}", refused.message));
        }
        while !stop.load(Ordering::SeqCst) {
            let look = match orders.recv_timeout(TICK) {
                Ok(order) => {
                    self.obey(order);
                    Look::AfterOrder
                }
                Err(RecvTimeoutError::Timeout) => Look::Tick,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            if !stop.load(Ordering::SeqCst) {
                self.observe(look);
            }
        }
        self.memoir.note("watchkeeper: stopped watching");
    }

    // ---- observing -------------------------------------------------------------------

    fn observe(&mut self, kind: Look) {
        if kind == Look::Tick {
            self.pulse.begin_tick();
        }
        if let Err(error) = self.confirm_posted() {
            self.verdict = self.unwritable(error).verdict;
            self.publish();
            return;
        }
        if let Err(error) = self.confirm_force() {
            self.verdict = self.unwritable(error).verdict;
            self.publish();
            return;
        }
        if let Err(error) = self.relieve() {
            self.verdict = self.unwritable(error).verdict;
            self.publish();
            return;
        }
        let mut reckoning = match self.look(kind) {
            Ok(reckoning) => {
                if self.unread.take().is_some() {
                    self.memoir.note("watchkeeper: every fact reads again");
                }
                reckoning
            }
            Err(error) => {
                let text = error.to_string();
                if self.unread.as_deref() != Some(text.as_str()) {
                    self.memoir.note(format!("watchkeeper: a fact couldn't be read: {text}"));
                }
                self.unread = Some(text);
                Reckoning::just(Verdict::Unknown(Unknown::FactsUnreadable))
            }
        };
        if let Err(error) = self.apply(&reckoning) {
            reckoning = self.unwritable(error);
        }
        self.verdict = reckoning.verdict;
        // With nothing running: an interrupted mount or wipe is picked up, then a clean exit's
        // snapshot taken, before anything new (a restart's start) can begin at the next look.
        self.resume_stowage();
        self.settle_snapshot();
        // Then the mod-list edit and the settings queued for this stop, once the files may be written.
        self.settle_docket();
        self.settle_waybill();
        self.hear_check();
        self.advance_refit();
        self.settle_fetch();
        self.fetch_waiting();
        self.hear_signalman();
        self.keep_schedule();
        self.publish();
        if kind == Look::Tick
            && let Some(progress) = self.progress()
        {
            self.bulletin.announce(Event::OpProgress(progress));
        }
        for done in std::mem::take(&mut self.done) {
            self.bulletin.announce(Event::OpDone(Box::new(done)));
        }
    }

    /// One look at the world. A watched run is sampled alone; otherwise the census is taken.
    /// A fact that can't be read is an error, never a "no": the record stays as it is, and a
    /// later look tries again.
    fn look(&mut self, kind: Look) -> Result<Reckoning> {
        if let Some(watched) = &mut self.watched {
            if !watched.process.has_exited()? {
                watched.sighting = sight(&watched.process, watched.sighting.clone())?;
                self.sightings = vec![watched.sighting.clone()];
                let run = watched.run.clone();
                if kind == Look::Tick {
                    let vitals = vitals::sample(&watched.process);
                    let cpu = vitals.cpu?;
                    self.pulse.feel(Reading { cpu: cpu.kernel + cpu.user, io: vitals.io? });
                }
                let run = self.bound(run)?;
                if let Some(watched) = &mut self.watched {
                    watched.run = run.clone();
                }
                if !self.hear(&run)? {
                    return Ok(reading_back());
                }
                let world = World { sightings: self.sightings.clone(), said: self.said, ..self.world_of_run() };
                return Ok(reckoning::reckon(&self.ledger, &world));
            }
            // It exited while watched: the exit code is ours to read (§2.6). The handle is
            // held until the exit is recorded, so a fact that can't be read yet is read on a
            // later look, and the code is never lost.
            let code = watched.process.exit_code()?;
            let seen = LastSeen::take(&watched.sighting, &watched.process);
            // Only for the preflight's memory warning: peaks that can't be read leave the
            // last footprint standing, and never hold the exit back.
            let peaks = match watched.process.peaks() {
                Ok(peaks) => Some(peaks),
                Err(error) => {
                    self.memoir.note(format!("watchkeeper: run {}'s memory peaks can't be read: {error}", watched.run.pid));
                    None
                }
            };
            let run = watched.run.clone();
            if !self.hear(&run)? {
                return Ok(reading_back());
            }
            let stop = match &self.ledger {
                LedgerRead::Fine(ledger) => ledger.stop.clone(),
                _ => None,
            };
            // A server from the install may have started since this one exited: it would
            // hold the world, and the files then say nothing about this run.
            let wal = if census::world_occupied(&self.install)? { None } else { Some(assay::wal_present(&self.install)?) };
            let exit = reckoning::classify_exit(&run, stop.as_deref(), self.said, wal, Some(code));
            if let Err(error) = self.end_run(&run, exit, "run_exited", Some(seen), peaks) {
                return Ok(self.unwritable(error));
            }
            self.watched = None;
        }
        let census = census::take(&self.install)?;
        let occupied = census.world_occupied();
        let suspects: Vec<String> = census
            .suspects()
            .map(|seen| format!("{} {} ({})", seen.pid, seen.image_name.to_string_lossy(), seen.reason))
            .collect();
        let blind: Vec<u32> = census.suspects().map(|blind| blind.pid).collect();
        let mut residents = Vec::new();
        for resident in census.residents.into_iter().filter(|resident| resident.role != Role::Other) {
            let sighting = sight(&resident.handle, first_sighting(&resident))?;
            residents.push((sighting, resident));
        }
        self.sightings = residents.iter().map(|(sighting, _)| sighting.clone()).collect();
        let recorded = match &self.ledger {
            LedgerRead::Fine(ledger) => ledger.run.clone(),
            _ => None,
        };
        match recorded {
            Some(run) => {
                let run = &self.bound(run)?;
                if occupied && !self.sightings.iter().any(|seen| reckoning::matches(run, seen)) {
                    let servers: Vec<u32> = self.sightings.iter().filter(|seen| seen.role == Role::Server).map(|seen| seen.pid).collect();
                    self.memoir.note(format!(
                        "watchkeeper: world in use at run {}'s unwatched exit: resident server PIDs {servers:?}, uninspectable named processes {suspects:?}",
                        run.pid
                    ));
                }
                // Held from its first sighting, so its exit code is ours even if its log
                // can't be read yet.
                if let Some((sighting, resident)) = residents.into_iter().find(|(sighting, _)| reckoning::matches(run, sighting)) {
                    self.memoir.note(format!("watchkeeper: watching run {} by its handle", run.pid));
                    self.watched = Some(Watched { run: run.clone(), process: resident.handle, sighting });
                    self.pulse = Pulse::default();
                }
                if !self.hear(run)? {
                    return Ok(reading_back());
                }
            }
            None => {
                self.said = None;
                self.resume_recorded_stub()?;
            }
        }
        self.wal = assay::wal_present(&self.install)?;
        if self.wal && !occupied {
            self.unclean_world();
        } else {
            self.unclean = None;
        }
        let wal = (!occupied).then_some(self.wal);
        let world = World { sightings: self.sightings.clone(), blind, said: self.said, wal, ..self.world_of_run() };
        Ok(reckoning::reckon(&self.ledger, &world))
    }

    /// What the world holds about the recorded run beyond the census: whether it has stalled,
    /// and whether this Overwatch posted its stop.
    fn world_of_run(&self) -> World {
        let posted_here = match (&self.ledger, &self.stop_posted) {
            (LedgerRead::Fine(Ledger { stop: Some(stop), .. }), Some(posted)) => stop.op_id == *posted,
            _ => false,
        };
        World { stalled: self.watched.is_some() && self.pulse.stalled(), stop_posted_here: posted_here, ..World::default() }
    }

    /// A run Mosaic spawned is identified within a look of its creation, often before its log
    /// has opened: its binding (`conan-recovery.md` §2.1) is made at the first look that finds
    /// the log, from the log's start. A write that fails is tried again at the next look.
    fn bound(&mut self, run: RecordedRun) -> Result<RecordedRun> {
        if run.log_open_stamp.is_some() || run.origin != Origin::Spawned {
            return Ok(run);
        }
        let Some((path, stamp)) = run_log::find_by_creation(&self.install, Ticks(run.created))? else { return Ok(run) };
        let LedgerRead::Fine(ledger) = &self.ledger else { return Ok(run) };
        if ledger.run.as_ref() != Some(&run) {
            return Ok(run);
        }
        let next = Ledger { run: Some(RecordedRun { log_open_stamp: Some(stamp.clone()), log_offset: Some(0), ..run.clone() }), ..ledger.clone() };
        match self.keep(next) {
            Ok(()) => {
                self.record("log_bound", json!({"pid": run.pid, "log": path.display().to_string(), "log_open_stamp": stamp}));
                Ok(RecordedRun { log_open_stamp: Some(stamp), log_offset: Some(0), ..run })
            }
            Err(error) => {
                self.ledger_failure = Some(error.to_string());
                Ok(run)
            }
        }
    }

    /// A start recorded as `spawned` may not have been resumed before its Overwatch stopped. Its
    /// stub, proven the recorded one by this look's census, has its first thread resumed; a
    /// thread that already runs is left as it is, so this is safe to repeat
    /// (`conan-recovery.md` §4.1 and its amendment of 2026-11-08). Then `identifying` is
    /// recorded; a write that fails is tried again at the next look.
    fn resume_recorded_stub(&mut self) -> Result<()> {
        let LedgerRead::Fine(ledger) = &self.ledger else { return Ok(()) };
        let Some(operation) = ledger.operation.as_deref().filter(|operation| operation.stage == StartStage::Spawned) else {
            return Ok(());
        };
        let Some(stub) = operation.stub.clone() else { return Ok(()) };
        let (ledger, operation) = (ledger.clone(), operation.clone());
        // A stub that has gone is the reckoning's to judge: the start failed.
        if !self.sightings.iter().any(|seen| is_stub(&stub, seen)) {
            return Ok(());
        }
        let found = spawn::resume_recorded(stub.pid, stub.thread)?;
        self.memoir.note(format!("watchkeeper: start {}: recorded stub {} resumed on recovery: {found:?}", operation.op_id, stub.pid));
        self.record("stub_resumed", json!({"op_id": operation.op_id, "pid": stub.pid, "found": format!("{found:?}")}));
        let next = Ledger { operation: Some(Box::new(Operation { stage: StartStage::Identifying, ..operation })), ..ledger };
        if let Err(error) = self.keep(next) {
            self.ledger_failure = Some(error.to_string());
        }
        Ok(())
    }

    /// Reads the recorded run's log on, into `said` (None: no file carries its stamp). False
    /// while a long log is still being read back, when nothing may be concluded from it.
    fn hear(&mut self, run: &RecordedRun) -> Result<bool> {
        let Some(tail) = tail_of(&mut self.tail, &self.install, run)? else {
            self.said = None;
            return Ok(true);
        };
        match tail.advance(&self.install)? {
            Heard::Said(said) => self.said = Some(said),
            Heard::Behind => return Ok(false),
            Heard::NoLog => {
                self.said = None;
                self.tail = None;
            }
        }
        Ok(true)
    }

    /// How long the recorded run's log is as its stop is recorded: the stop's `log_mark`. A
    /// stop never waits on the log. With no log bound, or one that can't be read now, it has
    /// no mark, and only its window's going will acknowledge it; a failed read is said here.
    fn log_mark(&mut self, run: Option<&RecordedRun>) -> Option<u64> {
        let run = run?;
        let read = match tail_of(&mut self.tail, &self.install, run) {
            Ok(Some(tail)) => tail.extent(&self.install),
            Ok(None) => Ok(None),
            Err(error) => Err(error),
        };
        read.unwrap_or_else(|error| {
            self.memoir.note(format!("watchkeeper: run {}'s log can't be read as its stop is recorded; only its window's going will acknowledge the stop: {error}", run.pid));
            None
        })
    }

    fn apply(&mut self, reckoning: &Reckoning) -> Result<()> {
        match &reckoning.change {
            Change::None => {}
            Change::ClearRun => {
                let run = match &self.ledger {
                    LedgerRead::Fine(Ledger { run: Some(run), .. }) => run.clone(),
                    _ => return Ok(()),
                };
                if let Some(exit) = reckoning.exit {
                    self.end_run(&run, exit, "run_exited_unwatched", None, None)?;
                }
            }
            Change::AcknowledgeStop(how) => {
                let LedgerRead::Fine(ledger) = &self.ledger else { return Ok(()) };
                let mut next = ledger.clone();
                if let Some(stop) = &mut next.stop {
                    stop.acknowledged = true;
                    let op_id = stop.op_id.clone();
                    self.keep(next)?;
                    self.record("stop_acknowledged", json!({"op_id": op_id, "fact": how.fact()}));
                }
            }
            Change::WithdrawStop => self.withdraw_stop()?,
            Change::ConfirmDelivery => self.confirm_delivery()?,
            Change::Identify(server) => self.identify(server)?,
            Change::StubGone => self.stub_gone()?,
            Change::CompleteStart => self.complete_start()?,
            Change::AbandonStart => self.abandon_start()?,
        }
        Ok(())
    }

    /// The start's server, found as its stub's child, becomes the recorded run
    /// (`conan-recovery.md` §4.1, `identifying` → `starting`), bound to its log when the log
    /// has opened, and is watched by its own handle from now on, as any run is.
    fn identify(&mut self, server: &Sighting) -> Result<()> {
        let LedgerRead::Fine(ledger) = &self.ledger else { return Ok(()) };
        let ledger = ledger.clone();
        let Some(operation) = ledger.operation.clone() else { return Ok(()) };
        let Some(stub) = operation.stub.clone() else { return Ok(()) };
        let log = run_log::find_by_creation(&self.install, Ticks(server.created))?;
        let run = RecordedRun {
            pid: server.pid,
            created: server.created,
            image: server.image.clone(),
            stub_pid: Some(stub.pid),
            stub_created: Some(stub.created),
            log_open_stamp: log.as_ref().map(|(_, stamp)| stamp.clone()),
            // The run's whole log is its own: it opened the file.
            log_offset: log.as_ref().map(|_| 0),
            origin: Origin::Spawned,
        };
        let op_id = operation.op_id.clone();
        let starting = Operation { stage: StartStage::Starting, ..*operation };
        self.keep(Ledger { run: Some(run.clone()), operation: Some(Box::new(starting)), ..ledger })?;
        self.stub = None;
        // Its handle, opened now and proven the same process by its creation time (this look's
        // census proved its path). Should it not open, the next look's census finds the run as
        // it finds any recorded one, or reckons it gone.
        if let Ok(Opened::Open(handle)) = process::open(server.pid)
            && handle.times().is_ok_and(|times| times.created == server.created)
        {
            self.watched = Some(Watched { run, process: handle, sighting: server.clone() });
            self.pulse = Pulse::default();
        }
        let log = log.map(|(path, _)| path.display().to_string());
        self.memoir.note(format!("watchkeeper: start {op_id}: server {} identified as stub {}'s child", server.pid, stub.pid));
        self.record("server_identified", json!({
            "op_id": op_id,
            "pid": server.pid,
            "created": Ticks(server.created).to_string(),
            "stub_pid": stub.pid,
            "log": log,
        }));
        Ok(())
    }

    /// The start's stub has gone, and no server of its was identified: the start failed
    /// (§4.1). Its exit code is known only to the Overwatch process that spawned it.
    fn stub_gone(&mut self) -> Result<()> {
        let LedgerRead::Fine(ledger) = &self.ledger else { return Ok(()) };
        let ledger = ledger.clone();
        let Some(operation) = ledger.operation.clone() else { return Ok(()) };
        let stub_pid = operation.stub.as_ref().map(|stub| stub.pid);
        let exit_code = match &self.stub {
            Some(process) if Some(process.pid()) == stub_pid => match process.exit_code() {
                Ok(code) => Some(code),
                Err(error) => {
                    self.memoir.note(format!("watchkeeper: start {}: its stub's exit code can't be read: {error}", operation.op_id));
                    None
                }
            },
            _ => None,
        };
        let message = match exit_code {
            Some(code) => format!("The server's stub exited (code {code}) before its server was identified"),
            None => "The server's stub exited before its server was identified".to_string(),
        };
        let mut error = WireError::new(code::START_FAILED, message)
            .with("op_id", &operation.op_id)
            .with("stage", operation.stage.as_str());
        if let Some(pid) = stub_pid {
            error = error.with("stub_pid", pid);
        }
        if let Some(code) = exit_code {
            error = error.with("exit_code", code);
        }
        let done = OpDone { op_id: operation.op_id.clone(), kind: OpKind::Start, outcome: OpOutcome::Err(error) };
        let facts = json!({"op_id": operation.op_id, "stage": operation.stage, "stub_pid": stub_pid, "stub_exit_code": exit_code});
        self.end_start(ledger, done, "start_failed", facts)?;
        self.stub = None;
        Ok(())
    }

    /// A start has ended with `done`: its record goes, and a restart whose start it was ends with
    /// it, in the same write. Then each is said, the start first: `event` with its facts, then
    /// its outcome, then the restart's.
    fn end_start(&mut self, ledger: Ledger, done: OpDone, event: &str, facts: Value) -> Result<()> {
        let (restart, ended) = relief::after_start(ledger.restart.as_deref(), &done, ledger.last_exit.as_deref());
        self.keep(Ledger { operation: None, restart: restart.map(Box::new), ..ledger })?;
        self.record(event, facts);
        let how = match &done.outcome {
            OpOutcome::Ok(_) => "the server is ready".to_string(),
            OpOutcome::Err(error) => format!("{}: {}", error.code, error.message),
        };
        self.memoir.note(format!("watchkeeper: start {} ended: {how}", done.op_id));
        self.finish(done);
        if let Some(ended) = ended {
            self.restart_ended(ended);
        }
        Ok(())
    }

    /// The start's server is ready (lifecycle §3 step 4): the start is done. Whether it bound
    /// the ports it was asked for is part of the result, reported, never corrected.
    fn complete_start(&mut self) -> Result<()> {
        let LedgerRead::Fine(ledger) = &self.ledger else { return Ok(()) };
        let ledger = ledger.clone();
        let (Some(operation), Some(run)) = (ledger.operation.clone(), ledger.run.clone()) else { return Ok(()) };
        let said = self.said;
        let started = Started {
            pid: run.pid,
            created: Ticks(run.created).to_string(),
            game_port: said.and_then(|said| said.game_port),
            query_port: said.and_then(|said| said.query_port),
            ports_as_asked: reveille::as_asked(operation.ports, said),
        };
        let facts = json!({
            "op_id": operation.op_id,
            "pid": run.pid,
            "asked": operation.ports,
            "game_port": started.game_port,
            "query_port": started.query_port,
            "ports_as_asked": started.ports_as_asked,
        });
        let done = OpDone { op_id: operation.op_id.clone(), kind: OpKind::Start, outcome: OpOutcome::Ok(OpResult::Started(started)) };
        self.end_start(ledger, done, "start_done", facts)
    }

    /// A start recorded as `spawning` with no stub on record: the Overwatch stopped between that
    /// record and `CreateProcess`'s answer. It's abandoned, never retried (§4.1); a stub it
    /// may have left is reckoned as found, Foreign, for the user to end.
    fn abandon_start(&mut self) -> Result<()> {
        let LedgerRead::Fine(ledger) = &self.ledger else { return Ok(()) };
        let ledger = ledger.clone();
        let Some(operation) = ledger.operation.clone() else { return Ok(()) };
        let why = "the Overwatch stopped while the stub was being created, and a start is never retried from there";
        let error = WireError::new(code::START_INTERRUPTED, format!("The start was interrupted: {why}")).with("op_id", &operation.op_id);
        let done = OpDone { op_id: operation.op_id.clone(), kind: OpKind::Start, outcome: OpOutcome::Err(error) };
        self.end_start(ledger, done, "start_interrupted", json!({"op_id": operation.op_id, "stage": operation.stage, "why": why}))
    }

    /// A stop or a force took the place of a start still under way: one operation at a time
    /// (`conan-recovery.md` §4). The start's `op_done` says so.
    fn start_abandoned(&mut self, start: &Operation, by: &str) {
        let error = WireError::new(code::START_ABANDONED, format!("The start gave way to {by} before its server was ready"))
            .with("op_id", &start.op_id)
            .with("by", by);
        self.record("start_abandoned", json!({"op_id": start.op_id, "stage": start.stage, "by": by}));
        self.finish(OpDone { op_id: start.op_id.clone(), kind: OpKind::Start, outcome: OpOutcome::Err(error) });
    }

    /// A prepared stop whose post was never confirmed cannot be delivered by recovery.
    /// With the window still present, withdraw it and end its op with a typed error.
    /// Withdrawn first, then said: a failed ledger write is retried on the next look.
    fn withdraw_stop(&mut self) -> Result<()> {
        let LedgerRead::Fine(ledger) = &self.ledger else { return Ok(()) };
        let Some(stop) = &ledger.stop else { return Ok(()) };
        let (op_id, pid) = (stop.op_id.clone(), ledger.run.as_ref().map(|run| run.pid));
        self.keep(Ledger { stop: None, ..ledger.clone() })?;
        let why = "delivery was not confirmed and the control window is still present";
        let error = WireError::new(code::STOP_NOT_DELIVERED, format!("The stop reached nothing, so it was withdrawn ({why}); ask again to stop the server"))
            .with("op_id", &op_id);
        self.memoir.note(format!("watchkeeper: stop {op_id} withdrawn: {why}"));
        self.record("stop_not_delivered", json!({"op_id": op_id, "pid": pid, "code": code::STOP_NOT_DELIVERED, "why": why}));
        self.finish(OpDone { op_id, kind: OpKind::Stop, outcome: OpOutcome::Err(error) });
        Ok(())
    }

    /// A prepared stop whose post was never confirmed, delivered all the same: the run's log
    /// shows its exit requested at or after the stop's mark (`conan-recovery.md`, amendment of
    /// 2026-11-08, delivery by the log). Recorded posted and acknowledged in one write, then
    /// said; a write that fails leaves the record prepared, and the next look reckons it again.
    fn confirm_delivery(&mut self) -> Result<()> {
        let LedgerRead::Fine(ledger) = &self.ledger else { return Ok(()) };
        let Some(stop) = &ledger.stop else { return Ok(()) };
        let (op_id, log_mark) = (stop.op_id.clone(), stop.log_mark);
        let delivered = StopRecord { posted: true, acknowledged: true, ..(**stop).clone() };
        self.keep(Ledger { stop: Some(Box::new(delivered)), ..ledger.clone() })?;
        let fact = Acknowledgement::ExitRequested.fact();
        self.memoir.note(format!("watchkeeper: stop {op_id}: its post was never confirmed, but the run's log shows its exit requested after its mark: delivered"));
        self.record("stop_delivery_confirmed", json!({"op_id": op_id, "log_mark": log_mark, "fact": fact}));
        self.record("stop_acknowledged", json!({"op_id": op_id, "fact": fact}));
        Ok(())
    }

    /// A successful `WM_CLOSE` is a process fact. Persist it after the post; if the disk
    /// rejects that write, keep the in-memory fact and retry before the next observation.
    /// An Overwatch lost before confirmation leaves a prepared record that recovery will never
    /// post automatically or mistake for a verified stop.
    fn confirm_posted(&mut self) -> Result<()> {
        let (Some(posted), LedgerRead::Fine(ledger)) = (&self.stop_posted, &self.ledger) else { return Ok(()) };
        let Some(stop) = &ledger.stop else { return Ok(()) };
        if stop.op_id != *posted || stop.posted || stop.forced.is_some() {
            return Ok(());
        }
        self.keep(Ledger { stop: Some(Box::new(StopRecord { posted: true, ..(**stop).clone() })), ..ledger.clone() })
    }

    /// Persist the OS result before a look may classify this run's exit.
    fn confirm_force(&mut self) -> Result<()> {
        let (Some((accepted, at)), LedgerRead::Fine(ledger)) = (&self.force_accepted, &self.ledger) else { return Ok(()) };
        let Some(stop) = &ledger.stop else { return Ok(()) };
        if stop.op_id != *accepted || stop.forced.is_some() {
            return Ok(());
        }
        if !stop.force_pending { return Ok(()) }
        self.keep(Ledger {
            stop: Some(Box::new(StopRecord { force_pending: false, forced: Some(at.clone()), ..(**stop).clone() })),
            ..ledger.clone()
        })
    }

    /// Classifies the end of the recorded run and forgets it, recording how it ended in the
    /// same write. A clean stop of Mosaic's is assayed first, and stays verified only if the
    /// world passes. Then a dead run's crash record, then the ledger, then the journal, so
    /// neither the journal nor the snapshot ever holds what the ledger doesn't. The stop's
    /// `op_done` is announced once the snapshot holding the same outcome is published. A
    /// watched run's memory peaks become the install's footprint in the same write. A restart
    /// moves on in that write too: its stop verified, it's recorded `stopped`, and its start
    /// follows (`relieve`); otherwise it ends there, as does one whose start this run was.
    fn end_run(&mut self, run: &RecordedRun, exit: Exit, event: &str, last_seen: Option<LastSeen>, peaks: Option<Peaks>) -> Result<()> {
        let (stop, start, restart) = match &self.ledger {
            LedgerRead::Fine(ledger) => (ledger.stop.clone(), ledger.operation.clone(), ledger.restart.clone()),
            _ => (None, None, None),
        };
        let op_id = stop.map(|stop| stop.op_id);
        let exit = match (exit.class, &op_id) {
            (ExitClass::StoppedByMosaic, Some(op_id)) => self.assay(exit, op_id),
            _ => exit,
        };
        let crash_record = if exit.died() { self.hold_inquest(run, &exit, last_seen) } else { None };
        let record = ExitRecord {
            class: exit.class,
            reason: exit.reason.map(str::to_string),
            pid: run.pid,
            created: run.created,
            exit_code: exit.exit_code,
            recoverable: exit.recoverable,
            observed: Ticks::now().0,
            op_id: op_id.clone(),
            crash_record,
            snapshot: Watchkeeper::snapshot_due(exit.class),
            restore_offer: (exit.reason == Some(reckoning::SCUTTLED)).then_some(RestoreOffer::Open),
        };
        let facts = ExitFacts::from(&record);
        let footprint = peaks.map(|peaks| Box::new(Footprint {
            pid: run.pid,
            created: run.created,
            peak_working_set: peaks.working_set,
            peak_commit: peaks.commit,
            observed: record.observed,
        }));
        let why = exit.reason.map(|reason| format!(" ({reason})")).unwrap_or_default();
        // The run ended before it was ready: its start failed (lifecycle §3 step 4).
        let start_failed = start.as_ref().map(|start| {
            let mut error = WireError::new(code::START_FAILED, format!("The server exited before it was ready ({}{why})", exit.class.as_str()))
                .with("op_id", &start.op_id)
                .with("stage", start.stage.as_str())
                .with("pid", run.pid)
                .with("class", exit.class.as_str());
            if let Some(reason) = exit.reason {
                error = error.with("reason", reason);
            }
            if let Some(code) = exit.exit_code {
                error = error.with("exit_code", code);
            }
            OpDone { op_id: start.op_id.clone(), kind: OpKind::Start, outcome: OpOutcome::Err(error) }
        });
        let (restart, restart_ended) = match restart.as_deref() {
            Some(restart) if restart.stage == RestartStage::Stopping && op_id.as_deref() == Some(restart.stop.as_str()) => {
                match relief::after_stop(restart, &facts) {
                    AfterStop::StartFollows(stopped) => (Some(Box::new(stopped)), None),
                    AfterStop::Halted(halted) => (None, Some(halted)),
                }
            }
            other => match &start_failed {
                Some(failed) => {
                    let (kept, ended) = relief::after_start(other, failed, None);
                    (kept.map(Box::new), ended)
                }
                None => (other.cloned().map(Box::new), None),
            },
        };
        let follows = restart.as_ref().filter(|restart| restart.stage == RestartStage::Stopped).map(|restart| (restart.op_id.clone(), restart.stop.clone()));
        let mut snapshot_due = None;
        if let LedgerRead::Fine(ledger) = &self.ledger {
            let footprint = footprint.or_else(|| ledger.footprint.clone());
            snapshot_due = record.snapshot.is_some().then(|| record.clone());
            let next = Ledger { run: None, stop: None, operation: None, restart, last_exit: Some(Box::new(record)), footprint, ..ledger.clone() };
            self.keep(next)?;
        }
        self.memoir.note(format!("watchkeeper: run {} ended: {:?}{why}", run.pid, exit.class));
        self.record(event, json!(&facts));
        // A clean exit's snapshot, before its stop's outcome is said (its pending mark is on
        // record already, so an Overwatch lost now takes it at its next look).
        let facts = match snapshot_due {
            Some(record) => ExitFacts::from(&self.snapshot_exit(record)),
            None => facts,
        };
        // Conan's backups, kept before the next boot thins them, whatever the exit was.
        self.archive_conan_backups("after the run ended");
        self.stop_posted = None;
        self.force_accepted = None;
        self.pulse = Pulse::default();
        if let (Some(start), Some(failed)) = (start, start_failed) {
            self.record("start_failed", json!({"op_id": start.op_id, "stage": start.stage, "pid": run.pid, "class": exit.class, "exit_code": exit.exit_code}));
            self.finish(failed);
        }
        if let Some(op_id) = op_id {
            self.finish(OpDone { op_id, kind: OpKind::Stop, outcome: OpOutcome::Ok(OpResult::Stopped(facts)) });
        }
        if let Some((op_id, stop)) = follows {
            self.memoir.note(format!("watchkeeper: restart {op_id}: its stop {stop} is verified; its start follows once nothing runs from the install"));
            self.record("restart_stopped", json!({"op_id": op_id, "stop": stop}));
        }
        if let Some(ended) = restart_ended {
            self.restart_ended(ended);
        }
        Ok(())
    }

    /// An operation has ended: its outcome is journaled whole, so `op_status` can answer for it
    /// later (`conan-recovery.md`, amendment of 2026-11-08, slice 4.3 opening, item 5), and it's
    /// announced once the snapshot that holds it is published.
    fn finish(&mut self, done: OpDone) {
        self.record("op_done", json!(&done));
        self.done.push(done);
    }

    /// Says how a restart ended, once its record is gone.
    fn restart_ended(&mut self, done: OpDone) {
        let how = match &done.outcome {
            OpOutcome::Ok(_) => "the server is ready again".to_string(),
            OpOutcome::Err(error) => format!("{}: {}", error.code, error.message),
        };
        self.memoir.note(format!("watchkeeper: restart {} ended: {how}", done.op_id));
        if self.relieving.as_deref() == Some(done.op_id.as_str()) {
            self.relieving = None;
        }
        self.finish(done);
    }

    /// The last of the clean-exit checks (lifecycle §4.5). Its findings are journaled; a copy
    /// that can't be tidied away is said, and changes nothing about the result. A server
    /// from the install running before or after the copy makes it `world_in_use`, as do the
    /// `-wal`/`-shm` such a server holds open (`docs/evidence/conan-run-identity.md` finding 7).
    fn assay(&mut self, exit: Exit, op_id: &str) -> Exit {
        let install = &self.install;
        let assayed = assay::world(install, &self.quarters, op_id, || census::world_occupied(install));
        for problem in &assayed.problems {
            self.memoir.note(format!("watchkeeper: {problem}"));
        }
        let facts = AssayFacts::from(&assayed.assay);
        self.record("world_assayed", json!({"op_id": op_id, "result": facts.result, "detail": facts.detail}));
        reckoning::verify(exit, &assayed.assay)
    }

    /// The world an unclean exit left, checked on a copy with its `-wal` (lifecycle §3 and
    /// its amendment of 2026-11-01, item 3). Checked again only when the world's files have
    /// changed since, so a world left standing is copied once, not at every look. Called only
    /// while no server from the install runs; the check asks again around its copy.
    fn unclean_world(&mut self) -> AssayFacts {
        let files = assay::WorldFiles::read(&self.install.world());
        if let (Ok(files), Some(last)) = (&files, &self.unclean)
            && last.files.as_ref() == Some(files)
        {
            return last.facts.clone();
        }
        let install = &self.install;
        let name = format!("unclean-{}", Ticks::now().0);
        let assayed = assay::world_as_left(install, &self.quarters, &name, || census::world_occupied(install));
        for problem in &assayed.problems {
            self.memoir.note(format!("watchkeeper: {problem}"));
        }
        let facts = AssayFacts::from(&assayed.assay);
        if self.unclean.as_ref().map(|last| &last.facts) != Some(&facts) {
            self.record("unclean_world_assayed", json!({"result": facts.result, "detail": facts.detail}));
        }
        // Files that couldn't be read are in the result already (the copy reads them too).
        let files = files.ok().filter(|_| facts.result != AssayResult::WorldInUse);
        self.unclean = Some(Unclean { files, facts: facts.clone() });
        facts
    }

    /// Writes the crash record (`conan-recovery.md` §4.10). One that can't be written is
    /// reported, never a reason to leave the exit unclassified: the server is gone either way.
    fn hold_inquest(&mut self, run: &RecordedRun, exit: &Exit, last_seen: Option<LastSeen>) -> Option<String> {
        let tail = self.tail.as_ref().filter(|tail| run.log_open_stamp.as_deref() == Some(tail.stamp()));
        // Read before the write that forgets them.
        let under_way = match &self.ledger {
            LedgerRead::Fine(ledger) => json!({
                "stop": ledger.stop.as_deref().map(StopFacts::from),
                "start": ledger.operation.as_deref().map(StartFacts::from),
                "restart": ledger.restart.as_deref().map(RestartFacts::from),
            }),
            _ => Value::Null,
        };
        match inquest::record(&self.quarters, Inquiry { run, exit, tail, last_seen, under_way }) {
            Ok(recorded) => {
                for problem in recorded.problems {
                    self.memoir.note(format!("watchkeeper: pruning crash records: {problem}"));
                }
                for pruned in recorded.pruned {
                    self.record("crash_record_pruned", json!({"record": pruned.display().to_string()}));
                }
                Some(recorded.path.display().to_string())
            }
            Err(error) => {
                self.memoir.note(format!("watchkeeper: can't write run {}'s crash record: {error}", run.pid));
                self.inquest_failure.get_or_insert_with(|| error.to_string());
                None
            }
        }
    }

    /// A reported replacement failure can move or remove the target. Re-read it before
    /// another decision; missing or unreadable is Unknown, never the previous memory.
    fn keep(&mut self, next: Ledger) -> Result<()> {
        if let Err(error) = ledger::write(self.quarters.dir(), &next) {
            self.ledger = ledger::read(self.quarters.dir(), &self.install.root().display().to_string());
            return Err(error);
        }
        self.ledger = LedgerRead::Fine(next);
        if self.ledger_failure.take().is_some() {
            self.memoir.note("watchkeeper: the ledger is written again");
        }
        Ok(())
    }

    /// A change the world asked of the ledger couldn't be written. Memory still matches the
    /// disk, so the next look reckons again and retries the write; until one lands, the
    /// state isn't claimed and the failure is in the snapshot.
    fn unwritable(&mut self, error: Error) -> Reckoning {
        let text = error.to_string();
        if self.ledger_failure.as_deref() != Some(text.as_str()) {
            self.memoir.note(format!("watchkeeper: {text}"));
        }
        self.ledger_failure = Some(text);
        Reckoning::just(Verdict::Unknown(Unknown::LedgerUnwritable))
    }

    fn record(&mut self, event: &str, facts: serde_json::Value) {
        if let Err(error) = self.journal.record(event, facts) {
            self.memoir.note(format!("watchkeeper: {error}"));
            self.journal_failure.get_or_insert_with(|| error.to_string());
        }
    }

    fn refresh_orphans(&mut self) {
        let (orphans, problems) = self.quarters.orphans();
        for problem in &problems {
            self.memoir.note(format!("watchkeeper: looking for moved installs: {problem}"));
        }
        self.orphans = orphans;
        self.orphan_problems = problems;
    }

    /// Looks whether the install still waits on the slipway: its mark, which only a verified first
    /// download removes (`launch`).
    fn sound_the_keel(&mut self) {
        match crate::slipway::laid(&self.quarters) {
            Ok(laid) => self.built = Some(!laid),
            Err(error) => {
                if self.built.is_some() {
                    self.memoir.note(format!("watchkeeper: whether the server is installed can't be read: {error}"));
                }
                self.built = None;
            }
        }
    }

    /// A laid install's first download has verified: the slipway's mark goes, and the install is an
    /// ordinary one from here on. A mark that can't be removed keeps it Not installed, said why.
    fn launch(&mut self, op_id: &str) {
        if !self.unbuilt() {
            return;
        }
        match crate::slipway::launched(&self.quarters) {
            Ok(()) => {
                self.built = Some(true);
                self.record("server_installed", json!({"op_id": op_id, "install": self.install.root().display().to_string()}));
            }
            Err(error) => self.memoir.note(format!("watchkeeper: the server is downloaded, but the slipway's mark couldn't be removed: {error}")),
        }
    }

    /// The install is known to be waiting for its server.
    fn unbuilt(&self) -> bool {
        self.built == Some(false)
    }

    fn publish(&mut self) {
        self.sound_the_keel();
        let (state, reason) = match &self.verdict {
            Verdict::Unknown(why) => (State::Unknown, Some(why.code())),
            // A laid folder, nothing running from it and nothing under way: the server isn't
            // downloaded yet (amendment of 2026-12-24).
            Verdict::Stopped if self.unbuilt() && matches!(&self.ledger, LedgerRead::Fine(ledger) if ledger.operation.is_none() && ledger.fetch.is_none()) => (State::NotInstalled, None),
            // A Workshop mod downloading for the list while the server is stopped.
            Verdict::Stopped if matches!(&self.ledger, LedgerRead::Fine(ledger) if ledger.fetch.is_some()) => (State::Updating, None),
            Verdict::Stopped => (State::Stopped, None),
            Verdict::Foreign(_) => (State::Foreign, None),
            Verdict::Starting if self.updating() => (State::Updating, None),
            Verdict::Starting => (State::Starting, None),
            Verdict::Running => (State::Running, None),
            Verdict::Stopping => (State::Stopping, None),
            outside @ Verdict::StoppingOutsideMosaic => (State::Stopping, Some(outside.activity())),
            Verdict::Stalled(was) => (State::Stalled, Some(was.activity())),
        };
        if self.journaled != Some((state, reason)) {
            let pid = self.server_facts().map(|server| server.pid);
            self.memoir.note(format!("watchkeeper: state {state:?}{}", reason.map(|why| format!(" ({why})")).unwrap_or_default()));
            self.record("state", json!({"state": state, "reason": reason, "pid": pid}));
            self.journaled = Some((state, reason));
            self.since = Ticks::now();
        }
        let since = self.since.to_string();
        let server = self.server_facts();
        let can = self.can();
        let ledger = ledger_facts(&self.ledger);
        let orphans = self.orphans.iter().map(|orphan| OrphanFacts {
            id: orphan.id.clone(),
            install: orphan.install.clone(),
            last_written: orphan.last_written.clone(),
        });
        let orphans: Vec<OrphanFacts> = orphans.collect();
        let orphan_problems = self.orphan_problems.clone();
        let failures = self.memoir.failure().into_iter().chain(self.journal_failure.clone());
        let failures = failures.chain(self.inquest_failure.clone()).chain(self.ledger_failure.clone()).chain(self.stowage_problem.clone()).chain(self.archive_problem.clone());
        let failures: Vec<String> = failures.collect();
        let unclean_world = match &self.unclean {
            Some(unclean) if self.wal && self.verdict == Verdict::Stopped => Some(unclean.facts.clone()),
            _ => None,
        };
        let (last_exit, stop, start, restart, stowage) = match &self.ledger {
            LedgerRead::Fine(ledger) => {
                let stop = ledger.run.as_ref().and(ledger.stop.as_deref()).map(StopFacts::from);
                let start = ledger.operation.as_deref().map(StartFacts::from);
                let restart = ledger.restart.as_deref().map(RestartFacts::from);
                let stowage = ledger.stowage.as_deref().map(StowageFacts::from);
                (ledger.last_exit.as_deref().map(ExitFacts::from), stop, start, restart, stowage)
            }
            _ => (None, None, None, None, None),
        };
        let activity = self.activity();
        // Leftover-cleanup problems count against the records too: with History off Home, the
        // Records capability is where they show (`ui-spec.md`, amendment of 2026-11-19, later).
        let troubles: Vec<String> = failures.iter().chain(&orphan_problems).cloned().collect();
        let rcon = self.rcon_facts();
        let essentials = self.essentials_facts();
        let setting_conflicts = self.setting_conflicts();
        let mut capabilities = self.capabilities(&troubles);
        capabilities.extend(self.rcon_capability(&rcon));
        let report = self.report_facts();
        let metrics = self.metrics_facts();
        self.refresh_ladings();
        let lines = self.mod_lines_read();
        let mod_list = self.mod_list_facts(&lines);
        let reach = self.reach_facts(&lines);
        let build = self.build_facts();
        let stall = self.stall_facts();
        let schedule = self.schedule_facts();
        self.bulletin.revise(|snapshot| {
            snapshot.state = state;
            snapshot.reason = reason.map(str::to_string);
            snapshot.since = since;
            snapshot.server = server;
            snapshot.stop = stop;
            snapshot.start = start;
            snapshot.restart = restart;
            snapshot.activity = activity;
            snapshot.last_exit = last_exit;
            snapshot.stowage = stowage;
            snapshot.unclean_world = unclean_world;
            snapshot.ledger = ledger;
            snapshot.orphans = orphans;
            snapshot.orphan_problems = orphan_problems;
            snapshot.record_failures = failures;
            snapshot.can = can;
            snapshot.capabilities = capabilities;
            snapshot.report = report;
            snapshot.metrics = metrics;
            snapshot.reach = reach;
            snapshot.mod_list = mod_list;
            snapshot.build = build;
            snapshot.stall = stall;
            snapshot.rcon = rcon;
            snapshot.essentials = essentials;
            snapshot.setting_conflicts = setting_conflicts;
            snapshot.schedule = schedule;
        });
    }

    /// The capabilities the status strip shows (`ui-spec.md`, amendment of 2026-11-19, item 4):
    /// the process watch, unavailable while the facts can't be read and degraded while the state
    /// is otherwise Unknown; the records, unavailable while the ledger can't be read and degraded
    /// while a record can't be kept.
    fn capabilities(&self, failures: &[String]) -> Vec<CapabilityFacts> {
        let process = match &self.verdict {
            Verdict::Unknown(Unknown::FactsUnreadable) => (CapabilityStatus::Unavailable, self.unread.clone()),
            Verdict::Unknown(why) => (CapabilityStatus::Degraded, Some(why.code().to_string())),
            _ => (CapabilityStatus::Ok, None),
        };
        let records = match (&self.ledger, failures.first()) {
            (LedgerRead::Fine(_), None) => (CapabilityStatus::Ok, None),
            (LedgerRead::Fine(_), Some(first)) => (CapabilityStatus::Degraded, Some(first.clone())),
            (other, _) => (CapabilityStatus::Unavailable, ledger_facts(other).detail),
        };
        vec![
            CapabilityFacts { name: Capability::Process, status: process.0, detail: process.1 },
            CapabilityFacts { name: Capability::Records, status: records.0, detail: records.1 },
        ]
    }

    /// What moved in the watched run since the look before.
    fn activity(&self) -> Option<Activity> {
        self.watched.as_ref().and(self.pulse.activity()).map(|moved| Activity { cpu: moved.cpu, io: moved.io })
    }

    /// The operation under way, as `op_progress` tells it: a stop only while its run is
    /// watched alive; a start at every stage.
    fn progress(&self) -> Option<OpProgress> {
        let LedgerRead::Fine(ledger) = &self.ledger else { return None };
        if let (Some(_), Some(stop)) = (&ledger.run, &ledger.stop) {
            self.watched.as_ref()?;
            return Some(OpProgress {
                op_id: stop.op_id.clone(),
                kind: OpKind::Stop,
                activity: self.activity(),
                acknowledged: stop.acknowledged,
                stage: None,
            });
        }
        let start = ledger.operation.as_deref()?;
        let kind = if start.kind == OperationKind::Update { OpKind::Update } else { OpKind::Start };
        Some(OpProgress { op_id: start.op_id.clone(), kind, activity: self.activity(), acknowledged: false, stage: Some(start.stage) })
    }

    /// The process the state is about when no run is watched by its handle: the recorded run
    /// as this look's census saw it (a start's server, in the look that identified it), or a
    /// start's stub while its server isn't identified yet.
    fn sighted(&self) -> Option<(&Sighting, Origin)> {
        let LedgerRead::Fine(ledger) = &self.ledger else { return None };
        if let Some(run) = &ledger.run {
            return self.sightings.iter().find(|seen| reckoning::matches(run, seen)).map(|seen| (seen, run.origin));
        }
        let stub = ledger.operation.as_ref()?.stub.as_ref()?;
        self.sightings.iter().find(|seen| is_stub(stub, seen)).map(|seen| (seen, Origin::Spawned))
    }

    fn server_facts(&self) -> Option<ServerFacts> {
        let (sighting, origin, said) = match (&self.verdict, &self.watched) {
            (Verdict::Foreign(sighting), _) => (sighting, None, None),
            (_, Some(watched)) => (&watched.sighting, Some(watched.run.origin), self.said),
            _ => {
                let (seen, origin) = self.sighted()?;
                (seen, Some(origin), self.said)
            }
        };
        Some(ServerFacts {
            pid: sighting.pid,
            created: Ticks(sighting.created).to_string(),
            image: sighting.image.clone(),
            role: sighting.role,
            origin,
            started_by_stub: sighting.started_by_stub,
            control_window: sighting.control_window,
            game_port: said.and_then(|said| said.game_port),
            query_port: said.and_then(|said| said.query_port),
            cpu_used: sighting.cpu_used,
        })
    }

    // ---- guards: one rule each, used for the `can` flags and to enforce the command ------

    fn can(&self) -> Can {
        let permission = |guard: std::result::Result<(), &'static str>| match guard {
            Ok(()) => Permission::allowed(),
            Err(reason) => Permission::denied(reason),
        };
        Can {
            adopt: permission(self.may_adopt().map(|_| ())),
            discard_ledger: permission(self.may_discard()),
            adopt_ledger: permission(self.may_adopt_ledger()),
            start: permission(self.may_start()),
            stop: permission(self.may_ask_stop()),
            scuttle: permission(self.may_scuttle().map(|_| ())),
            dismiss_restore: permission(self.may_dismiss_restore()),
            restart: permission(self.may_restart().map(|_| ())),
            capture: permission(self.may_touch_world(None)),
            mount: permission(self.may_touch_world(Some(StowageKind::Mount))),
            wipe: permission(self.may_touch_world(Some(StowageKind::Wipe))),
            update: permission(self.may_update()),
            provision: permission(self.may_provision()),
            rcon_command: permission(self.may_rcon_command()),
            broadcast: permission(self.may_rcon_command()),
            set_rcon: permission(self.may_set_rcon()),
            set_settings: permission(self.may_set_settings()),
            abort_countdown: permission(self.may_abort_countdown()),
        }
    }

    /// Whether a Stop does something now: it begins a stop (`may_stop`), or makes a restart give
    /// way (amendment of 2026-11-08, slice 4.3 opening, item 3): during the restart's stop it joins
    /// that stop, and between its stop and its start it ends the restart. A plain stop under way
    /// is only joined, so it shows `stopping`.
    fn may_ask_stop(&self) -> std::result::Result<(), &'static str> {
        let ledger = ledger_fine(&self.ledger)?;
        let gives_way = ledger.restart.as_ref().is_some_and(|restart| matches!(restart.stage, RestartStage::Stopping | RestartStage::Stopped));
        if gives_way && !ledger.stop.as_ref().is_some_and(|stop| stop.force_pending) {
            return Ok(());
        }
        self.may_stop().map(|_| ())
    }

    /// The PID of the managed run a restart would stop: as for a stop, and with a log its stop
    /// can be verified by, or the restart could only ever halt with the server stopped
    /// (`conan-recovery.md`, amendment of 2026-11-08, slice 4.3 opening, items 2 and 7). One
    /// under way is joined by a repeat; the flag says `restarting`.
    fn may_restart(&self) -> std::result::Result<u32, &'static str> {
        if ledger_fine(&self.ledger)?.restart.is_some() {
            return Err(code::RESTARTING);
        }
        let pid = self.may_stop()?;
        if *self.verdict.beneath() == Verdict::Unknown(Unknown::LogMissing) {
            return Err(Unknown::LogMissing.code());
        }
        Ok(pid)
    }

    /// The PID of the managed run a stop would close: alive, with its control window, and no
    /// stop already under way, Mosaic's or anyone's. A stalled run may still be stopped; that's
    /// the gentler choice. One already stopping outside Mosaic has nothing of Mosaic's to join,
    /// and a second request would add nothing to the one it took: refused, with that reason.
    fn may_stop(&self) -> std::result::Result<u32, &'static str> {
        let ledger = ledger_fine(&self.ledger)?;
        if let Some(stop) = &ledger.stop {
            return Err(if stop.force_pending { code::FORCE_OUTCOME_UNCONFIRMED } else { code::STOPPING });
        }
        // A start whose server isn't identified yet has nothing to close.
        if ledger.operation.is_some() && self.watched.is_none() {
            return Err(code::STARTING);
        }
        match self.verdict.beneath() {
            Verdict::Running | Verdict::Starting | Verdict::Unknown(Unknown::AliveNotReady | Unknown::LogMissing) => {}
            Verdict::Unknown(Unknown::AliveNoControlWindow) => return Err(code::NO_CONTROL_WINDOW),
            Verdict::Stopped => return Err(code::NOT_RUNNING),
            Verdict::Foreign(_) => return Err(code::NOT_MANAGED),
            Verdict::Stopping => return Err(code::STOPPING),
            other => return Err(other.activity()),
        }
        let watched = self.watched.as_ref().ok_or(code::NOT_RUNNING)?;
        if !watched.sighting.control_window {
            return Err(code::NO_CONTROL_WINDOW);
        }
        Ok(watched.run.pid)
    }

    /// The managed run a scuttle would end: any live run Mosaic manages, a stop already under way,
    /// a hung or windowless run included (`conan-lifecycle.md`, amendments of 2026-11-18, Scuttle,
    /// item 2, and of 2026-11-21, item 1). Never a Foreign server, and never while a scuttle's own
    /// outcome is unconfirmed or accepted.
    fn may_scuttle(&self) -> std::result::Result<&Watched, &'static str> {
        if let Some(stop) = &ledger_fine(&self.ledger)?.stop {
            if stop.force_pending {
                return Err(code::FORCE_OUTCOME_UNCONFIRMED);
            }
            if stop.forced.is_some() {
                return Err(code::STOPPING);
            }
        }
        match &self.verdict {
            Verdict::Stopped => return Err(code::NOT_RUNNING),
            Verdict::Foreign(_) => return Err(code::NOT_MANAGED),
            Verdict::Unknown(why) if self.watched.is_none() => return Err(why.code()),
            _ => {}
        }
        self.watched.as_ref().ok_or(code::NOT_RUNNING)
    }

    /// Whether a start may begin: the install is Stopped, its ledger reads, and nothing is under
    /// way. The preflight, which the start runs next, may still refuse it.
    fn may_start(&self) -> std::result::Result<(), &'static str> {
        self.may_start_for(None)
    }

    /// As `may_start`, for the start of the restart `relieving`, which doesn't stand in its own
    /// start's way. Any other restart on record does, until its start exists (`restarting`).
    fn may_start_for(&self, relieving: Option<&str>) -> std::result::Result<(), &'static str> {
        if self.unbuilt() {
            return Err(code::NOT_INSTALLED);
        }
        self.idle_for(relieving)
    }

    /// Whether the Overwatch may download a laid install's server now: the install is waiting for
    /// it, and nothing runs from it or is under way, as for a start.
    pub(super) fn may_provision(&self) -> std::result::Result<(), &'static str> {
        if !self.unbuilt() {
            return Err(code::INSTALLED);
        }
        self.idle_for(None)
    }

    /// Nothing runs from the install and nothing is under way, save the restart `relieving`.
    fn idle_for(&self, relieving: Option<&str>) -> std::result::Result<(), &'static str> {
        let ledger = ledger_fine(&self.ledger)?;
        if ledger.restart.as_ref().is_some_and(|restart| Some(restart.op_id.as_str()) != relieving) {
            return Err(code::RESTARTING);
        }
        if let Some(operation) = &ledger.operation {
            return Err(if operation.kind == OperationKind::Update { code::UPDATING } else { code::STARTING });
        }
        if ledger.stop.is_some() {
            return Err(code::STOPPING);
        }
        // A Workshop mod downloading for the list: the start waits for SteamCMD to finish.
        if ledger.fetch.is_some() {
            return Err(code::STEAMCMD_BUSY);
        }
        self.stowage_blocks_start()?;
        match self.verdict.beneath() {
            Verdict::Stopped => Ok(()),
            Verdict::Foreign(_) => Err(code::INSTALL_IN_USE),
            Verdict::Starting | Verdict::Running | Verdict::Stalled(_) => Err(code::ALREADY_RUNNING),
            Verdict::Stopping => Err(code::STOPPING),
            outside @ Verdict::StoppingOutsideMosaic => Err(outside.activity()),
            Verdict::Unknown(why) => Err(why.code()),
        }
    }

    /// The Foreign server Adopt would take.
    fn may_adopt(&self) -> std::result::Result<&Sighting, &'static str> {
        ledger_fine(&self.ledger)?;
        match &self.verdict {
            Verdict::Foreign(sighting) if sighting.role == Role::Server => Ok(sighting),
            Verdict::Foreign(_) => Err(code::NOT_A_SERVER),
            _ => Err(code::NOT_FOREIGN),
        }
    }

    fn may_discard(&self) -> std::result::Result<(), &'static str> {
        match ledger_fine(&self.ledger) {
            Ok(_) => Err(code::LEDGER_READABLE),
            Err(_) => Ok(()),
        }
    }

    /// A ledger naming a run, or a restart under way (whose stop's outcome its start's result
    /// reads), isn't replaced by a moved install's.
    fn may_adopt_ledger(&self) -> std::result::Result<(), &'static str> {
        let ledger = ledger_fine(&self.ledger)?;
        if ledger.run.is_some() || ledger.restart.is_some() {
            return Err(code::LEDGER_IN_USE);
        }
        if self.orphans.is_empty() {
            return Err(self.no_orphan_found());
        }
        Ok(())
    }

    /// Why no moved install's folder is offered: none exists, or the look was incomplete.
    fn no_orphan_found(&self) -> &'static str {
        if self.orphan_problems.is_empty() { code::NO_ORPHANS } else { code::ORPHAN_SCAN_INCOMPLETE }
    }

    // ---- commands --------------------------------------------------------------------

    /// Carries out one order and answers it. A client that left before its answer can't
    /// be told; the journal still records what was done.
    fn obey(&mut self, order: Order) {
        match order {
            Order::Adopt(params, reply) => {
                let _ = reply.send(self.adopt(params));
            }
            Order::DiscardLedger(reply) => {
                let _ = reply.send(self.discard_ledger());
            }
            Order::AdoptLedger(params, reply) => {
                let _ = reply.send(self.adopt_ledger(params));
            }
            Order::Start(reply) => {
                let _ = reply.send(self.start());
            }
            Order::Stop(reply) => {
                let _ = reply.send(self.stop());
            }
            Order::Scuttle(params, reply) => {
                let _ = reply.send(self.scuttle(params));
            }
            Order::DismissRestore(reply) => {
                let _ = reply.send(self.dismiss_restore());
            }
            Order::Passwords(reply) => {
                let _ = reply.send(self.passwords());
            }
            Order::Preflight(reply) => {
                let _ = reply.send(self.preflight());
            }
            Order::Restart(reply) => {
                let _ = reply.send(self.restart());
            }
            Order::OpStatus(params, reply) => {
                let _ = reply.send(self.op_status(params));
            }
            Order::Slots(reply) => {
                let _ = reply.send(self.slots());
            }
            Order::Capture(params, reply) => {
                let _ = reply.send(self.capture(params));
            }
            Order::DeleteSlot(params, reply) => {
                let _ = reply.send(self.delete_slot(params));
            }
            Order::Mount(params, reply) => {
                let _ = reply.send(self.mount(params));
            }
            Order::SetModList(params, reply) => {
                let _ = reply.send(self.set_mod_list(params));
            }
            Order::DiscardModListEdit(reply) => {
                let _ = reply.send(self.discard_mod_list_edit());
            }
            Order::ResolveModList(params, reply) => {
                let _ = reply.send(self.resolve_mod_list(params));
            }
            Order::Schedule(reply) => {
                let _ = reply.send(self.schedule());
            }
            Order::SetSchedule(params, reply) => {
                let _ = reply.send(self.set_schedule(params));
            }
            Order::AbortCountdown(reply) => {
                let _ = reply.send(self.abort_countdown());
            }
            Order::CheckUpdates(reply) => {
                let _ = reply.send(self.check_updates());
            }
            Order::AddWorkshopMod(params, reply) => {
                let _ = reply.send(self.add_workshop_mod(params));
            }
            Order::ModPicture(params, reply) => {
                let _ = reply.send(self.mod_picture(params));
            }
            Order::ModLines(params, reply) => {
                let _ = reply.send(self.mod_lines(&params));
            }
            Order::SetSteamKey(params, reply) => {
                // The key itself is never journaled: only that one was kept.
                let kept = crate::steam_key::keep(&self.quarters, &params.key).map_err(|error| error.wire().clone());
                if kept.is_ok() {
                    self.record("steam_key_kept", json!({}));
                }
                let _ = reply.send(kept.map(|()| crate::protocol::SteamKeyKept { kept: true }));
            }
            Order::Update(reply) => {
                let _ = reply.send(self.update());
            }
            Order::Provision(reply) => {
                let _ = reply.send(self.provision());
            }
            Order::SteamKey(reply) => {
                let key = crate::steam_key::read(&self.quarters).map_err(|error| error.wire().clone());
                let _ = reply.send(key);
            }
            Order::ForgetSteamKey(reply) => {
                let forgot = crate::steam_key::forget(&self.quarters).map_err(|error| error.wire().clone());
                if forgot.is_ok() {
                    self.record("steam_key_forgotten", json!({}));
                }
                let _ = reply.send(forgot.map(|kept| crate::protocol::SteamKeyKept { kept }));
            }
            Order::Wipe(params, reply) => {
                let _ = reply.send(self.wipe(params));
            }
            Order::RconCommand(params, reply) => self.rcon_command(params, reply),
            Order::Broadcast(params, reply) => self.broadcast(params, reply),
            Order::RconHistory(reply) => {
                let _ = reply.send(Ok(self.rcon_history()));
            }
            Order::SetRcon(params, reply) => {
                let _ = reply.send(self.set_rcon(params));
            }
            Order::SetSettings(params, reply) => {
                let _ = reply.send(self.set_settings(params));
            }
            Order::ResolveSetting(params, reply) => {
                let _ = reply.send(self.resolve_setting(params));
            }
            Order::SettingsSheet(params, reply) => {
                let _ = reply.send(Ok(self.settings_sheet(params)));
            }
            Order::RawFile(params, reply) => {
                let _ = reply.send(self.raw_file(params));
            }
            Order::SaveRawFile(params, reply) => {
                let _ = reply.send(self.save_raw_file(params));
            }
            Order::SetLaunch(params, reply) => {
                let _ = reply.send(self.set_launch(params));
            }
            Order::LogPath(source, reply) => {
                let _ = reply.send(Ok(self.log_path(source)));
            }
            Order::Saved(reply) => {
                let _ = reply.send(Ok(self.install.saved()));
            }
            Order::Bearings(reply) => {
                let _ = reply.send(Ok(crate::bearings::chart(&self.install, &self.quarters)));
            }
            Order::Wake => {}
        }
    }

    /// Lifecycle §3 and `conan-recovery.md` §4.1: the preflight, then the stub, created
    /// suspended and recorded before it has run, then resumed. Nothing waits here: the
    /// watchkeeper identifies the server and sees it to Ready, look by look. A start already
    /// under way is joined (§5).
    fn start(&mut self) -> std::result::Result<StartRequested, WireError> {
        if let LedgerRead::Fine(Ledger { operation: Some(operation), .. }) = &self.ledger
            && operation.kind == OperationKind::Start
        {
            return Ok(StartRequested { op_id: operation.op_id.clone(), joined: true, warnings: Vec::new() });
        }
        // A clean exit's snapshot first: the start waited for it in the order queue.
        self.settle_snapshot();
        self.may_start().map_err(refusal)?;
        self.begin_start(None)
    }

    /// The start itself, once its guard has passed: the preflight, then the stub, created
    /// suspended and recorded before it has run, then resumed (§4.1). `restart`: the restart whose
    /// start this is, recorded `starting` in the same write as the start's `spawning`, and in
    /// each of the start's writes after. A failure is the result, with the record rolled back as
    /// it was before the start.
    fn begin_start(&mut self, restart: Option<&RestartRecord>) -> std::result::Result<StartRequested, WireError> {
        // A mod-list edit queued for this stop goes in before the server boots and reads it.
        self.settle_docket();
        self.settle_waybill();
        let preflight = self.preflight()?;
        let restart_id = restart.map(|restart| restart.op_id.clone());
        if let Some((first, rest)) = preflight.refusals.split_first() {
            let codes: Vec<&str> = preflight.refusals.iter().map(|refused| refused.code.as_str()).collect();
            self.record("start_refused", json!({"refusals": codes, "restart": restart_id}));
            return Err(refused_by(first, rest));
        }
        // Conan's backups, kept before this boot thins them; never a reason to refuse the start.
        self.archive_conan_backups("before a start");
        let Some(ports) = preflight.ports.as_ref().map(|ports| Ports { game: ports.game, query: ports.query }) else {
            // A clear preflight read the ports: settings that can't be read refuse it.
            return Err(WireError::new(conduit_code::INTERNAL, "The preflight was clear but named no ports"));
        };
        let current = ledger_fine(&self.ledger).map_err(refusal)?.clone();
        let op_id = new_op_id("start");
        // An install Steam's manifest records gets its update stage first (`conan-automation.md`,
        // A4.2c's contract); one it doesn't record has nothing to compare, and is spawned now.
        let refits = matches!(crate::papers::server(&self.install), Ok(Some(_)));
        let operation = Operation {
            op_id: op_id.clone(),
            kind: OperationKind::Start,
            requested_at: Ticks::now().to_string(),
            stage: if refits { StartStage::Checking } else { StartStage::Spawning },
            ports,
            stub: None,
            refit: refits.then(Box::default),
        };
        // Every write of the start carries its restart's record as `starting`.
        let starting = restart.map(|restart| Box::new(RestartRecord { stage: RestartStage::Starting, start: Some(op_id.clone()), ..restart.clone() }));
        let base = Ledger { restart: starting.or_else(|| current.restart.clone()), ..current.clone() };
        // Read before anything is recorded: settings that can't be read refuse the start.
        let max_players = crate::standing_orders::read(&self.quarters).map_err(|error| error.wire().clone())?.max_players;
        // Write before act (§1.3): a start that can't be recorded never begins.
        self.keep(Ledger { operation: Some(Box::new(operation.clone())), ..base.clone() }).map_err(|error| error.wire().clone())?;
        let arguments = reveille::arguments(ports, max_players);
        let warnings: Vec<&str> = preflight.warnings.iter().map(|warning| warning.code.as_str()).collect();
        self.record("start_requested", json!({"op_id": op_id, "ports": ports, "arguments": arguments, "warnings": warnings, "restart": restart_id}));
        if refits {
            self.begin_refit(&op_id)?;
            return Ok(StartRequested { op_id, joined: false, warnings: preflight.warnings });
        }
        self.spawn_start(current, base, operation, preflight.warnings)
    }

    /// The spawn of a start already on record (`conan-recovery.md` §4.1): the stub, created
    /// suspended and recorded before it runs, then resumed. `current`: the ledger to roll back to
    /// if the stub never runs; `base`: the ledger the start's writes build on.
    fn spawn_start(&mut self, current: Ledger, base: Ledger, mut operation: Operation, warnings: Vec<WireError>) -> std::result::Result<StartRequested, WireError> {
        let op_id = operation.op_id.clone();
        if operation.stage != StartStage::Spawning {
            operation.stage = StartStage::Spawning;
            self.keep(Ledger { operation: Some(Box::new(operation.clone())), ..base.clone() }).map_err(|error| error.wire().clone())?;
        }
        // The install's max players as it stands at the spawn, since a start may wait on its update
        // stage first; settings that can't be read refuse the start (`CLAUDE.md` §4).
        let max_players = match crate::standing_orders::read(&self.quarters) {
            Ok(orders) => orders.max_players,
            Err(error) => return Err(self.unstart(&current, &op_id, StartStage::Spawning, error.wire().clone())),
        };
        let arguments = reveille::arguments(operation.ports, max_players);
        let suspended = match spawn::suspended(&self.install.stub(), &arguments, self.install.root()) {
            Ok(suspended) => suspended,
            Err(error) => return Err(self.unstart(&current, &op_id, StartStage::Spawning, error.wire().clone())),
        };
        let stub = match self.stub_record(&suspended) {
            Ok(stub) => stub,
            Err(error) => return Err(self.abandon_spawn(suspended, &current, &op_id, error.wire().clone())),
        };
        match suspended.in_job() {
            Ok(false) => {}
            Ok(true) => return Err(self.abandon_spawn(suspended, &current, &op_id, spawn::job_holds_children().wire().clone())),
            Err(error) => return Err(self.abandon_spawn(suspended, &current, &op_id, error.wire().clone())),
        }
        operation.stage = StartStage::Spawned;
        operation.stub = Some(stub.clone());
        // On record before it runs (§4.1): a stub that can't be recorded never runs.
        if let Err(error) = self.keep(Ledger { operation: Some(Box::new(operation.clone())), ..base.clone() }) {
            return Err(self.abandon_spawn(suspended, &current, &op_id, error.wire().clone()));
        }
        self.record("stub_spawned", json!({"op_id": op_id, "pid": stub.pid, "created": Ticks(stub.created).to_string(), "thread": stub.thread}));
        if let Err(error) = suspended.resume() {
            return Err(self.abandon_spawn(suspended, &current, &op_id, error.wire().clone()));
        }
        self.memoir.note(format!("watchkeeper: start {op_id}: stub {} resumed with {}", stub.pid, arguments.join(" ")));
        self.record("stub_resumed", json!({"op_id": op_id, "pid": stub.pid}));
        // The server is starting without a restore: a scuttle's offer is over.
        self.close_restore_offer(RestoreOffer::Started);
        self.stub = Some(suspended.into_process());
        operation.stage = StartStage::Identifying;
        if let Err(error) = self.keep(Ledger { operation: Some(Box::new(operation)), ..base }) {
            // The stub runs already. `spawned` is recovered as `identifying` is, by an
            // idempotent resume and then identification, so the next look carries on.
            self.memoir.note(format!("watchkeeper: start {op_id}: the stub runs, but its stage isn't recorded yet: {error}"));
            self.ledger_failure = Some(error.to_string());
        }
        Ok(StartRequested { op_id, joined: false, warnings })
    }

    /// The stub's identity as the census sees it: its creation time, and its final path, as the
    /// install names it (`census::classify`).
    fn stub_record(&self, suspended: &spawn::Suspended) -> Result<SpawnedStub> {
        let process = suspended.process();
        Ok(SpawnedStub {
            pid: process.pid(),
            created: process.times()?.created,
            image: self.install.stub().display().to_string(),
            thread: suspended.thread_id(),
        })
    }

    /// Undoes a start whose stub exists but must never run: it's ended before it ever has,
    /// then the record is rolled back. What couldn't be undone is said in the error: a stub
    /// that couldn't be ended stays suspended, and is reported as a stub with no CPU time
    /// (`conan-recovery.md` §4.1).
    fn abandon_spawn(&mut self, suspended: spawn::Suspended, current: &Ledger, op_id: &str, error: WireError) -> WireError {
        let pid = suspended.process().pid();
        let error = match suspended.abandon() {
            Ok(()) => error,
            Err(left) => {
                self.memoir.note(format!("watchkeeper: start {op_id}: stub {pid} couldn't be ended and stays suspended: {left}"));
                error.with("stub_left_suspended", pid)
            }
        };
        self.unstart(current, op_id, StartStage::Spawned, error)
    }

    /// A start that ended before its stub ran: the record is rolled back, so it never claims a
    /// start that didn't happen, and the failure is the result.
    fn unstart(&mut self, current: &Ledger, op_id: &str, stage: StartStage, error: WireError) -> WireError {
        let error = match self.keep(current.clone()) {
            Ok(()) => error,
            Err(rollback) => {
                self.memoir.note(format!("watchkeeper: start {op_id} failed; its rollback was reported failed: {rollback}"));
                if self.ledger == LedgerRead::Fine(current.clone()) {
                    error
                } else {
                    error.with("rollback_unconfirmed", rollback.message()).with("op_id", op_id)
                }
            }
        };
        self.memoir.note(format!("watchkeeper: start {op_id} failed at {}: {}", stage.as_str(), error.message));
        self.record("start_failed", json!({"op_id": op_id, "stage": stage, "code": error.code}));
        error
    }

    /// Lifecycle §4.1: the stop is recorded, then `WM_CLOSE` is posted to the run's control
    /// window. Nothing waits here; the watchkeeper sees it through, look by look, to the exit.
    /// A stop already under way is joined (`conan-recovery.md` §5): its `op_id` is returned
    /// and nothing is sent twice. A restart gives way to it (amendment of 2026-11-08, slice 4.3
    /// opening, item 3): during its stop, that stop is joined and no start will follow; between
    /// its stop and its start, its stop has ended, and is joined all the same.
    fn stop(&mut self) -> std::result::Result<StopRequested, WireError> {
        let joined = match &self.ledger {
            LedgerRead::Fine(Ledger { run: Some(_), stop: Some(stop), .. }) => {
                if stop.force_pending {
                    return Err(refusal(code::FORCE_OUTCOME_UNCONFIRMED));
                }
                Some(stop.op_id.clone())
            }
            LedgerRead::Fine(Ledger { restart: Some(restart), .. }) if restart.stage == RestartStage::Stopped => Some(restart.stop.clone()),
            _ => None,
        };
        if let Some(op_id) = joined {
            self.give_way(&op_id);
            return Ok(StopRequested { op_id, joined: true });
        }
        let pid = self.may_stop().map_err(refusal)?;
        let op_id = self.deliver_stop(pid, new_op_id("stop"), None)?;
        Ok(StopRequested { op_id, joined: false })
    }

    /// A restart on record gives way to `by`, the stop a Stop has just joined: no start will
    /// follow it. Its ending is said once its record is gone; a write that fails is retried at the
    /// next look, before anything else of the restart happens (`relieve`), and an Overwatch lost
    /// meanwhile never continues it (D6, extended), so the joined stop stands either way.
    fn give_way(&mut self, by: &str) {
        let Some(restart) = ledger_fine(&self.ledger).ok().and_then(|ledger| ledger.restart.as_deref().cloned()) else { return };
        if let Err(error) = self.end_restart(relief::abandoned(&restart, by)) {
            self.memoir.note(format!("watchkeeper: restart {} gave way to {by}, but its record can't be removed yet: {error}", restart.op_id));
            self.ledger_failure = Some(error.to_string());
        }
    }

    /// Lifecycle §4.1: the stop is recorded, then `WM_CLOSE` is posted to the run's control
    /// window. Nothing waits here; the watchkeeper sees it through, look by look, to the exit.
    /// Returns the stop's `op_id`. `restart`: the restart this stop begins, recorded in the same
    /// write. A start under way gives way to the stop, and so does a restart whose start it was.
    fn deliver_stop(&mut self, pid: u32, op_id: String, restart: Option<RestartRecord>) -> std::result::Result<String, WireError> {
        let current = ledger_fine(&self.ledger).map_err(refusal)?.clone();
        let log_mark = self.log_mark(current.run.as_ref());
        let record = StopRecord { log_mark, ..StopRecord::new(op_id.clone(), Ticks::now().to_string()) };
        // A stop takes the place of a start still under way: one operation at a time (§4).
        let abandoned = current.operation.as_deref().cloned();
        let replaced = current.restart.as_deref().cloned();
        // Write before act: if the stop can't be recorded, nothing is posted (§1.3).
        let next = Ledger { stop: Some(Box::new(record)), operation: None, restart: restart.map(Box::new), ..current.clone() };
        self.keep(next).map_err(|error| error.wire().clone())?;
        let refused = match window::close(pid, CONTROL_WINDOW_CLASS) {
            Ok(Closing::Posted) => {
                self.stop_posted = Some(op_id.clone());
                self.memoir.note(format!("watchkeeper: stop {op_id}: WM_CLOSE posted to run {pid}'s control window"));
                self.record("stop_requested", json!({"op_id": op_id, "pid": pid, "fact": "WM_CLOSE posted to the control window", "log_mark": log_mark}));
                if let Err(error) = self.confirm_posted() {
                    // WM_CLOSE already reached the process. The ledger write is retried at
                    // each look; reporting a failed stop here would contradict that fact.
                    self.memoir.note(format!("watchkeeper: stop {op_id} posted but not yet confirmed in the ledger: {error}"));
                    self.ledger_failure = Some(error.to_string());
                }
                if let Some(start) = abandoned {
                    self.start_abandoned(&start, &op_id);
                }
                if let Some(replaced) = replaced {
                    self.restart_ended(relief::abandoned(&replaced, &op_id));
                }
                return Ok(op_id);
            }
            Ok(Closing::NoWindow) => refusal(code::NO_CONTROL_WINDOW),
            Err(error) => error.wire().clone(),
        };
        // Nothing was delivered, so the record goes: it never claims a stop that wasn't sent.
        let refused = match self.keep(current.clone()) {
            Ok(()) => {
                self.record("stop_not_delivered", json!({"op_id": op_id, "pid": pid, "code": refused.code}));
                refused
            }
            Err(error) => {
                self.memoir.note(format!("watchkeeper: stop {op_id} wasn't delivered; rollback was reported failed: {error}"));
                if self.ledger == LedgerRead::Fine(current) {
                    refused
                } else {
                    self.record("stop_rollback_unconfirmed", json!({"op_id": op_id, "pid": pid, "code": refused.code}));
                    refused.with("rollback_unconfirmed", error.message()).with("op_id", &op_id)
                }
            }
        };
        Err(refused)
    }

    /// Scuttle (`conan-lifecycle.md`, amendments of 2026-11-18 and 2026-11-21): the user's kill of
    /// a managed live run, so it saves nothing more, by TerminateProcess on the exact process. The
    /// intent is written before the OS call and confirmed only after Windows accepts it
    /// (amendment of 2026-11-01); a scuttle that ends nothing restores the preceding record when
    /// the disk allows. Its exit says `scuttled` and offers a restore.
    fn scuttle(&mut self, params: ScuttleParams) -> std::result::Result<StopRequested, WireError> {
        let watched = self.may_scuttle().map_err(refusal)?;
        let (pid, created, image) = (watched.run.pid, watched.run.created, PathBuf::from(&watched.run.image));
        if pid != params.pid || Ticks(created).to_string() != params.created {
            return Err(WireError::new(code::FORCE_TARGET_CHANGED, "That isn't the managed server running now; look again")
                .with("pid", pid)
                .with("created", Ticks(created)));
        }
        let current = ledger_fine(&self.ledger).map_err(refusal)?.clone();
        let requested_at = Ticks::now().to_string();
        let (record, joined) = match &current.stop {
            Some(stop) => (StopRecord { force_pending: true, scuttle: true, ..(**stop).clone() }, true),
            None => (StopRecord { force_pending: true, scuttle: true, ..StopRecord::new(new_op_id("stop"), requested_at) }, false),
        };
        let op_id = record.op_id.clone();
        // A scuttle takes the place of a start still under way, as a stop does, and of a restart.
        let abandoned = current.operation.as_deref().cloned();
        let replaced = current.restart.as_deref().cloned();
        if let Err(error) = self.keep(Ledger { stop: Some(Box::new(record)), operation: None, restart: None, ..current.clone() }) {
            // A reported replace failure may still have left the intent on disk. No OS
            // call has been made, so try to remove that record while its origin is known.
            if matches!(&self.ledger, LedgerRead::Fine(ledger) if ledger.stop.as_ref().is_some_and(|stop| stop.op_id == op_id && stop.force_pending))
                && let Err(rollback) = self.keep(current.clone()) {
                    return Err(if self.ledger == LedgerRead::Fine(current) {
                        error.wire().clone()
                    } else {
                        error.wire().clone().with("rollback_unconfirmed", rollback.message())
                    });
            }
            return Err(error.wire().clone());
        }
        let identity = ProcessIdentity { pid, image, created: CreationTime::from_filetime(created) };
        let refused = match terminate::terminate(&identity, SCUTTLED_EXIT_CODE) {
            Ok(Termination::Ended) => {
                self.force_accepted = Some((op_id.clone(), Ticks::now().to_string()));
                self.memoir.note(format!("watchkeeper: stop {op_id}: run {pid} ended by scuttle"));
                self.record("scuttle_requested", json!({"op_id": op_id, "pid": pid, "joined": joined, "fact": "TerminateProcess"}));
                if let Err(error) = self.confirm_force() {
                    // Windows already accepted the request. Preserve that fact in memory
                    // and retry the proof write before the next exit observation.
                    self.memoir.note(format!("watchkeeper: scuttle {op_id} accepted but not yet confirmed in the ledger: {error}"));
                    self.ledger_failure = Some(error.to_string());
                }
                if let Some(start) = abandoned {
                    self.start_abandoned(&start, &op_id);
                }
                if let Some(replaced) = replaced {
                    self.restart_ended(relief::abandoned(&replaced, &op_id));
                }
                return Ok(StopRequested { op_id, joined });
            }
            Ok(Termination::Exited) => refusal(code::NOT_RUNNING),
            Ok(Termination::Replaced) => WireError::new(code::FORCE_TARGET_CHANGED, "The managed server's PID belongs to another process now"),
            Ok(Termination::Denied) => {
                Error::new(Code::OsCall, "Windows won't let this user end the server").with("pid", pid).wire().clone()
            }
            Err(error) => error.wire().clone(),
        };
        let refused = match self.keep(current.clone()) {
            Ok(()) => refused,
            Err(error) => {
                self.memoir.note(format!("watchkeeper: scuttle {op_id} ended nothing; rollback was reported failed: {error}"));
                if self.ledger == LedgerRead::Fine(current) {
                    refused
                } else {
                    refused.with("rollback_unconfirmed", error.message())
                }
            }
        };
        self.record("scuttle_not_delivered", json!({"op_id": op_id, "pid": pid, "code": refused.code}));
        Err(refused)
    }

    /// Lifecycle §5 and `conan-recovery.md` §4.3: a restart is an ordinary stop, recorded with
    /// the restart's own record, then, once that stop is verified, an ordinary start (`relieve`).
    /// Refused before anything is touched when it couldn't finish: a run whose stop couldn't be
    /// verified, or settings or a mod list its start would refuse (amendment of 2026-11-08,
    /// slice 4.3 opening, item 2). A restart already under way is joined (§5).
    fn restart(&mut self) -> std::result::Result<RestartRequested, WireError> {
        if let LedgerRead::Fine(Ledger { restart: Some(restart), .. }) = &self.ledger {
            return Ok(RestartRequested { op_id: restart.op_id.clone(), joined: true });
        }
        let pid = self.may_restart().map_err(refusal)?;
        let refusals = muster::before_stop(&self.install, &self.quarters);
        if let Some((first, rest)) = refusals.split_first() {
            let codes: Vec<&str> = refusals.iter().map(|refused| refused.code.as_str()).collect();
            self.record("restart_refused", json!({"refusals": codes}));
            return Err(refused_by(first, rest));
        }
        let (op_id, stop) = (new_op_id("restart"), new_op_id("stop"));
        let record = RestartRecord { op_id: op_id.clone(), requested_at: Ticks::now().to_string(), stage: RestartStage::Stopping, stop: stop.clone(), start: None };
        self.deliver_stop(pid, stop.clone(), Some(record))?;
        self.relieving = Some(op_id.clone());
        self.memoir.note(format!("watchkeeper: restart {op_id}: its stop {stop} is posted; its start follows only a verified stop"));
        self.record("restart_requested", json!({"op_id": op_id, "stop": stop, "pid": pid}));
        Ok(RestartRequested { op_id, joined: false })
    }

    /// Moves a restart on (`relief::next`): its start, once its stop is verified and nothing runs
    /// from the install; its end, when an Overwatch that didn't record it finds it before its start
    /// began (D6, extended). Runs before each look, on the state the last one reckoned. An ending
    /// already decided whose record couldn't be removed is written first, and nothing else of the
    /// restart happens until it is. A ledger write that fails is the result.
    fn relieve(&mut self) -> Result<()> {
        let LedgerRead::Fine(ledger) = &self.ledger else { return Ok(()) };
        let restart = ledger.restart.as_deref().cloned();
        if let Some(ending) = self.relief_ending.take() {
            if restart.as_ref().is_some_and(|restart| restart.op_id == ending.op_id) {
                return self.end_restart(ending);
            }
            // A write reported failed may still have replaced the file (`conan-recovery.md`,
            // amendment of 2026-11-01, item 1): its record is gone, so its ending is said.
            self.restart_ended(ending);
            return Ok(());
        }
        let Some(restart) = restart else { return Ok(()) };
        let ours = self.relieving.as_deref() == Some(restart.op_id.as_str());
        match relief::next(&restart, &self.verdict, ours) {
            Step::Wait => Ok(()),
            Step::Interrupt => {
                self.memoir.note(format!(
                    "watchkeeper: restart {} found {} by an Overwatch that didn't record it: Start not resumed automatically",
                    restart.op_id,
                    restart.stage.as_str()
                ));
                self.end_restart(relief::interrupted(&restart))
            }
            Step::Start => {
                let begun = self.may_start_for(Some(&restart.op_id)).map_err(refusal).and_then(|()| self.begin_start(Some(&restart)));
                match begun {
                    Ok(started) => {
                        self.memoir.note(format!("watchkeeper: restart {}: its start {} has begun", restart.op_id, started.op_id));
                        Ok(())
                    }
                    // Never tried again: the restart ends with why, and the server stays stopped.
                    Err(error) => {
                        self.relieving = None;
                        self.end_restart(relief::start_refused(&restart, &error))
                    }
                }
            }
        }
    }

    /// Removes a restart's record, then says how it ended. A write that fails keeps the ending
    /// in memory, and `relieve` writes it again before anything else of the restart happens.
    fn end_restart(&mut self, ending: OpDone) -> Result<()> {
        let LedgerRead::Fine(ledger) = &self.ledger else {
            self.relief_ending = Some(ending);
            return Ok(());
        };
        if let Err(error) = self.keep(Ledger { restart: None, ..ledger.clone() }) {
            self.relief_ending = Some(ending);
            return Err(error);
        }
        self.restart_ended(ending);
        Ok(())
    }

    /// Where an operation stands (`conan-recovery.md` §5, amendment of 2026-11-08, slice 4.3
    /// opening, item 5): under way, from the ledger; ended, from its `op_done` in the journal.
    /// With the ledger unreadable, an operation under way can't be ruled out, so an `op_id` the
    /// journal doesn't hold isn't called unknown.
    fn op_status(&mut self, params: OpStatusParams) -> std::result::Result<OpStatus, WireError> {
        let id = params.op_id;
        let status = |kind| OpStatus { op_id: id.clone(), kind, stop: None, start: None, restart: None, outcome: None };
        if let LedgerRead::Fine(ledger) = &self.ledger {
            if let Some(restart) = ledger.restart.as_deref().filter(|restart| restart.op_id == id) {
                return Ok(OpStatus { restart: Some(RestartFacts::from(restart)), ..status(OpKind::Restart) });
            }
            if let (Some(_), Some(stop)) = (&ledger.run, ledger.stop.as_deref())
                && stop.op_id == id
            {
                return Ok(OpStatus { stop: Some(StopFacts::from(stop)), ..status(OpKind::Stop) });
            }
            if let Some(start) = ledger.operation.as_deref().filter(|start| start.op_id == id) {
                return Ok(OpStatus { start: Some(StartFacts::from(start)), ..status(OpKind::Start) });
            }
        }
        if let Some(mut entry) = self.journal.newest("op_done", "op_id", &id).map_err(|error| error.wire().clone())? {
            entry.remove("at");
            entry.remove("event");
            let done: OpDone = serde_json::from_value(Value::Object(entry)).map_err(|error| {
                WireError::new(conduit_code::INTERNAL, format!("The journal's outcome for {id} can't be read: {error}")).with("op_id", &id)
            })?;
            return Ok(OpStatus { outcome: Some(done.outcome), ..status(done.kind) });
        }
        ledger_fine(&self.ledger).map_err(refusal)?;
        Err(WireError::new(code::OP_UNKNOWN, format!("No operation {id} is under way, and the journal holds no outcome for it")).with("op_id", &id))
    }

    /// The start preflight (lifecycle §3, amendment of 2026-11-01): read every fact, judge
    /// them, journal the outcome. Changes nothing of the server's or the world's. Facts that
    /// can't be read fail it: what they'd have said isn't known.
    fn preflight(&mut self) -> std::result::Result<Preflight, WireError> {
        let wire = |error: Error| error.wire().clone();
        let unclean_world = if assay::wal_present(&self.install).map_err(wire)? && !census::world_occupied(&self.install).map_err(wire)? {
            Some(self.unclean_world())
        } else {
            None
        };
        let footprint = ledger_fine(&self.ledger).map(|ledger| ledger.footprint.as_deref().cloned()).map_err(refusal);
        let facts = muster::gather(&self.install, &self.quarters, unclean_world, footprint).map_err(wire)?;
        let preflight = muster::judge(facts);
        let codes = |found: &[WireError]| found.iter().map(|error| error.code.clone()).collect::<Vec<String>>();
        self.record("preflight", json!({"clear": preflight.clear, "refusals": codes(&preflight.refusals), "warnings": codes(&preflight.warnings)}));
        Ok(preflight)
    }

    fn adopt(&mut self, params: AdoptParams) -> std::result::Result<Adopted, WireError> {
        // A repeat of an Adopt already done answers the same, and does nothing twice (§5).
        if let LedgerRead::Fine(Ledger { run: Some(run), .. }) = &self.ledger
            && run.origin == Origin::Adopted
            && run.pid == params.pid
            && Ticks(run.created).to_string() == params.created
        {
            let log = match &run.log_open_stamp {
                Some(stamp) => run_log::find_by_stamp(&self.install, stamp).map_err(|error| error.wire().clone())?,
                None => None,
            };
            let log = log.map(|path| path.display().to_string());
            return Ok(Adopted { pid: run.pid, created: params.created, log });
        }
        let current = ledger_fine(&self.ledger).map_err(refusal)?.clone();
        let sighting = self.may_adopt().map_err(refusal)?.clone();
        let created = Ticks(sighting.created).to_string();
        if sighting.pid != params.pid || created != params.created {
            return Err(target_changed(&sighting));
        }
        // The census is up to a tick old: prove the identity again now.
        let identity = ProcessIdentity {
            pid: sighting.pid,
            image: PathBuf::from(&sighting.image),
            created: CreationTime::from_filetime(sighting.created),
        };
        match identity::recheck(&identity) {
            Ok(Recheck::Same) => {}
            Ok(_) => return Err(target_changed(&sighting)),
            Err(error) => return Err(error.wire().clone()),
        }
        let stub = self.sightings.iter().find(|stub| stub.role == Role::Stub && sighting.started_by_stub && stub.pid == sighting.parent);
        let stub = stub.map(|stub| (stub.pid, stub.created));
        let log = run_log::find_by_creation(&self.install, Ticks(sighting.created)).map_err(|error| error.wire().clone())?;
        let offset = match &log {
            Some((path, _)) => Some(fs::metadata(path).map(|meta| meta.len()).map_err(|error| {
                Error::new(Code::OsCall, format!("Can't read the run's log {}: {error}", path.display()))
                    .with_os_error(&error)
                    .wire()
                    .clone()
            })?),
            None => None,
        };
        let run = RecordedRun {
            pid: sighting.pid,
            created: sighting.created,
            image: sighting.image.clone(),
            stub_pid: stub.map(|(pid, _)| pid),
            stub_created: stub.map(|(_, created)| created),
            log_open_stamp: log.as_ref().map(|(_, stamp)| stamp.clone()),
            log_offset: offset,
            origin: Origin::Adopted,
        };
        let next = Ledger { run: Some(run), ..current };
        // Write before act: the record is the act here. If it can't be written, nothing changed.
        self.keep(next).map_err(|error| error.wire().clone())?;
        let log_path = log.as_ref().map(|(path, _)| path.display().to_string());
        self.memoir.note(format!("watchkeeper: adopted run {} (log {})", sighting.pid, log_path.as_deref().unwrap_or("not found")));
        self.record("adopted", json!({
            "pid": sighting.pid,
            "created": created,
            "image": sighting.image,
            "stub_pid": stub.map(|(pid, _)| pid),
            "log": log_path,
            "log_open_stamp": log.as_ref().map(|(_, stamp)| stamp),
            "log_offset": offset,
        }));
        Ok(Adopted { pid: sighting.pid, created, log: log_path })
    }

    fn discard_ledger(&mut self) -> std::result::Result<Discarded, WireError> {
        self.may_discard().map_err(refusal)?;
        let was = ledger_facts(&self.ledger).detail;
        let named = self.install.root().display().to_string();
        let aside = ledger::discard(self.quarters.dir(), &named).map_err(|error| error.wire().clone())?;
        self.ledger = LedgerRead::Fine(Ledger::new(named));
        let set_aside = aside.map(|path| path.display().to_string());
        self.memoir.note(format!("watchkeeper: ledger discarded (kept as {})", set_aside.as_deref().unwrap_or("nothing to keep")));
        self.record("ledger_discarded", json!({"set_aside": set_aside, "was": was}));
        Ok(Discarded { set_aside })
    }

    fn adopt_ledger(&mut self, params: AdoptLedgerParams) -> std::result::Result<LedgerAdopted, WireError> {
        self.refresh_orphans();
        self.may_adopt_ledger().map_err(refusal)?;
        // An id the scan didn't find may be in a folder it couldn't check.
        let missing = if self.orphan_problems.is_empty() { code::NO_SUCH_ORPHAN } else { code::ORPHAN_SCAN_INCOMPLETE };
        let no_such = || refusal(missing).with("id", &params.id);
        let orphan = self.orphans.iter().find(|orphan| orphan.id == params.id).cloned().ok_or_else(no_such)?;
        let dir = self.quarters.sibling(&orphan.id).ok_or_else(no_such)?;
        let old = match ledger::read(&dir, &orphan.install) {
            LedgerRead::Fine(old) => old,
            other => {
                return Err(refusal(code::ORPHAN_LEDGER_UNREADABLE).with("id", &orphan.id).with("found", format!("{other:?}")));
            }
        };
        let LedgerRead::Fine(current) = &self.ledger else { return Err(refusal(code::LEDGER_IN_USE)) };
        // The moved install's history comes with it; of two recorded exits, the later stands.
        let last_exit = [current.last_exit.clone(), old.last_exit].into_iter().flatten().max_by_key(|exit| exit.observed);
        let footprint = [current.footprint.clone(), old.footprint].into_iter().flatten().max_by_key(|footprint| footprint.observed);
        let next = Ledger { run: old.run, stop: old.stop, last_exit, footprint, ..current.clone() };
        self.keep(next).map_err(|error| error.wire().clone())?;
        let retired_as = match self.quarters.retire(&dir) {
            Ok(path) => Some(path.display().to_string()),
            Err(error) => {
                self.memoir.note(format!("watchkeeper: adopted {}'s ledger but couldn't set its folder aside: {error}", orphan.id));
                None
            }
        };
        self.record("ledger_adopted", json!({"id": orphan.id, "was_for": orphan.install, "retired_as": retired_as}));
        self.refresh_orphans();
        Ok(LedgerAdopted { id: orphan.id, retired_as })
    }
}

/// The facts of a process from the install, read now.
fn sight(process: &Process, mut sighting: Sighting) -> Result<Sighting> {
    sighting.control_window = window::top_level_of(sighting.pid)?.iter().any(|window| window.class == CONTROL_WINDOW_CLASS);
    let mut ports: Vec<u16> = endpoint::owned_by(sighting.pid)?
        .into_iter()
        .filter(|endpoint| endpoint.protocol == Protocol::Udp)
        .map(|endpoint| endpoint.port)
        .collect();
    ports.dedup();
    sighting.udp_ports = ports;
    let times = process.times()?;
    sighting.cpu_used = times.kernel + times.user > 0;
    Ok(sighting)
}

fn first_sighting(resident: &Resident<Process>) -> Sighting {
    Sighting {
        pid: resident.identity.pid,
        created: resident.identity.created.filetime(),
        image: resident.identity.image.display().to_string(),
        role: resident.role,
        parent: resident.parent,
        started_by_stub: resident.started_by_stub,
        control_window: false,
        udp_ports: Vec::new(),
        cpu_used: false,
    }
}

/// The verdict while a long log is still being read back: the Overwatch hasn't finished looking.
fn reading_back() -> Reckoning {
    Reckoning::just(Verdict::Unknown(Unknown::Reconciling))
}

/// The recorded run's log reader, found by the run's stamp when it isn't the one held. None
/// when the run has no log bound or no file carries its stamp.
fn tail_of<'a>(tail: &'a mut Option<Tail>, install: &Install, run: &RecordedRun) -> Result<Option<&'a mut Tail>> {
    let Some(stamp) = &run.log_open_stamp else { return Ok(None) };
    if tail.as_ref().is_none_or(|tail| tail.stamp() != stamp) {
        *tail = Tail::find(install, stamp, run.log_offset.unwrap_or(0))?;
    }
    Ok(tail.as_mut())
}

/// Why the watchkeeper is looking. Only tick looks feed the pulse: they are at least a tick
/// apart, so a burst of commands can't make a busy run look still.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    Tick,
    AfterOrder,
}

/// A long operation's id: its kind and the moment it was asked for, to 100 ns.
fn new_op_id(kind: &str) -> String {
    format!("{kind}-{}", Ticks::now().0)
}

/// Whether a sighting is the recorded stub: PID, creation time and path (`CLAUDE.md` §2).
fn is_stub(stub: &SpawnedStub, seen: &Sighting) -> bool {
    seen.role == Role::Stub && seen.pid == stub.pid && seen.created == stub.created && seen.image == stub.image
}

/// A start's refusal: the preflight's first, as the typed error it is, naming any others so a
/// client knows to look at the whole preflight.
fn refused_by(first: &WireError, rest: &[WireError]) -> WireError {
    if rest.is_empty() {
        return first.clone();
    }
    let others: Vec<&str> = rest.iter().map(|refused| refused.code.as_str()).collect();
    let mut refused = first.clone().with("also", others.join(","));
    refused.message = format!("{} (and {} more: {})", first.message, rest.len(), others.join(", "));
    refused
}

fn ledger_fine(ledger: &LedgerRead) -> std::result::Result<&Ledger, &'static str> {
    match ledger {
        LedgerRead::Fine(ledger) => Ok(ledger),
        LedgerRead::Missing => Err(Unknown::LedgerMissing.code()),
        LedgerRead::Unreadable(_) => Err(Unknown::LedgerUnreadable.code()),
        LedgerRead::Newer(_) => Err(Unknown::LedgerNewer.code()),
    }
}

fn ledger_facts(ledger: &LedgerRead) -> LedgerFacts {
    let (status, detail) = match ledger {
        LedgerRead::Fine(_) => (LedgerStatus::Fine, None),
        LedgerRead::Missing => (LedgerStatus::Missing, Some("the data folder exists but holds no ledger".into())),
        LedgerRead::Unreadable(detail) => (LedgerStatus::Unreadable, Some(detail.clone())),
        LedgerRead::Newer(format) => {
            (LedgerStatus::Newer, Some(format!("written in format {format}; this Overwatch reads up to {}", ledger::FORMAT)))
        }
    };
    LedgerFacts { status, detail }
}

fn refusal(reason: &'static str) -> WireError {
    let message = match reason {
        code::NOT_FOREIGN => "There's no Foreign server to adopt",
        code::NOT_A_SERVER => "The Foreign process is a stub without its server",
        code::LEDGER_READABLE => "The ledger reads fine; there's nothing to discard",
        code::LEDGER_IN_USE => "This install's ledger already names a run",
        code::NO_ORPHANS => "No moved install's data folder was found",
        code::NO_SUCH_ORPHAN => "No moved install's data folder has that id",
        code::ORPHAN_SCAN_INCOMPLETE => "Some data folders couldn't be checked, so a moved install's may be among them",
        code::ORPHAN_LEDGER_UNREADABLE => "The moved install's ledger can't be read",
        code::NOT_RUNNING => "No server is running from this install",
        code::NOT_MANAGED => "The server running isn't managed by Mosaic; adopt it first",
        code::STOPPING => "A stop is already under way",
        code::NO_CONTROL_WINDOW => "The server has no control window to stop it through; only a scuttle can end it",
        code::FORCE_OUTCOME_UNCONFIRMED => "The previous scuttle's outcome is uncertain; inspect the run before another stop",
        code::ALREADY_RUNNING => "A server Mosaic manages is already running from this install",
        code::STARTING => "A start is under way, and its server isn't identified yet",
        code::INSTALL_IN_USE => "A server Mosaic doesn't manage is running from this install",
        code::RESTARTING => "A restart is under way; its start follows its stop",
        code::STEAMCMD_BUSY => "SteamCMD is downloading for this install; that comes first",
        code::UPDATING => "An update is under way; it comes first",
        code::NOT_STEAM_INSTALL => "This install wasn't made by SteamCMD (it has no Steam manifest), so there's nothing to update it against",
        code::MOUNT_INTERRUPTED => "A mount stopped with the world in its slot and its place empty; mount the same source again, or the slot, to fill it",
        code::WIPE_INTERRUPTED => "A wipe's move of the world into its slot hasn't finished; it's completed at the next look it can be",
        // For a restart: it would stop the server and then leave it stopped.
        missing if missing == Unknown::LogMissing.code() => {
            "The server's log can't be found, so its readiness can't be read and a stop of it could never be verified"
        }
        ledger if [Unknown::LedgerMissing, Unknown::LedgerUnreadable, Unknown::LedgerNewer].iter().any(|why| why.code() == ledger) => {
            "The Overwatch's ledger can't be read, so it won't change it"
        }
        // Any other Unknown reason: the code says which fact is missing.
        _ => "The server's state isn't certain enough to act on",
    };
    WireError::new(reason, message)
}

fn target_changed(now: &Sighting) -> WireError {
    WireError::new(code::ADOPT_TARGET_CHANGED, "That isn't the server running now; look again before adopting")
        .with("pid", now.pid)
        .with("created", Ticks(now.created))
}
