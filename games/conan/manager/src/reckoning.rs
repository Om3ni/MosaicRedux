//! Reckoning: fixing the install's state from what the ledger says and what the world shows,
//! the way a navigator fixes a position from known facts (`conan-recovery.md` §3, tables
//! 1–3). Pure: every fact arrives as an argument, so each row of the contract is tested
//! without a server. The ledger is intent, never evidence: where it and the world disagree,
//! the world wins and the disagreement is the result.

use crate::assay::Assay;
use crate::census::Role;
use crate::ledger::{Operation, OperationKind, Origin, Read as LedgerRead, RecordedRun, StartStage, StopRecord};
use crate::run_log::Said;

/// A process the census found running from the install, with its facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sighting {
    pub pid: u32,
    pub created: u64,
    pub image: String,
    pub role: Role,
    pub parent: u32,
    pub started_by_stub: bool,
    pub control_window: bool,
    /// The UDP ports it owns now.
    pub udp_ports: Vec<u16>,
    /// It has used CPU time since it was created; a suspended stub hasn't (§4.1).
    pub cpu_used: bool,
}

/// What the world shows.
#[derive(Debug, Clone, Default)]
pub struct World {
    /// The server and stub processes running from the install.
    pub sightings: Vec<Sighting>,
    /// PIDs of processes named like the server's programs that this user can't inspect.
    pub blind: Vec<u32>,
    /// What the recorded run's log said after its binding; None when it has no binding or
    /// the bound file can't be found.
    pub said: Option<Said>,
    /// `game_0.db-wal` or `-shm` exists. None while the world may be open
    /// (`Census::world_occupied`): a running server holds them open
    /// (`docs/evidence/conan-run-identity.md` finding 7), so they say nothing about a run
    /// that has ended.
    pub wal: Option<bool>,
    /// The recorded run's counters have stood still for `pulse::FLAT_LOOKS` looks.
    pub stalled: bool,
    /// This Overwatch process posted the recorded stop, even if its confirmation couldn't
    /// yet be written to the ledger.
    pub stop_posted_here: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Unknown(Unknown),
    Stopped,
    /// A server (or a lone stub) runs from the install that the Overwatch didn't start or
    /// can't verify. Reported, never touched without a decision (lifecycle §7).
    Foreign(Sighting),
    Starting,
    Running,
    /// A stop of Mosaic's is under way.
    Stopping,
    /// The recorded run is shutting down and Mosaic didn't ask: its own log shows its exit
    /// requested, and no stop of Mosaic's is on record (`conan-recovery.md`, amendment of
    /// 2026-11-08, an exit requested outside Mosaic). Its state is Stopping; there's no stop
    /// to join.
    StoppingOutsideMosaic,
    /// The recorded run is alive and its counters stand still; what it was doing is inside
    /// (`conan-lifecycle.md`, amendment of 2026-10-26, item 3). Reported, never acted on.
    Stalled(Box<Verdict>),
}

impl Verdict {
    /// What a run was doing, as a Stalled state's reason gives it.
    pub fn activity(&self) -> &'static str {
        match self {
            Verdict::Unknown(why) => why.code(),
            Verdict::Stopped => "stopped",
            Verdict::Foreign(_) => "foreign",
            Verdict::Starting => "starting",
            Verdict::Running => "running",
            Verdict::Stopping => "stopping",
            Verdict::StoppingOutsideMosaic => "stopping_outside_mosaic",
            Verdict::Stalled(was) => was.activity(),
        }
    }

    /// The verdict a Stalled one stands for, or this one.
    pub fn beneath(&self) -> &Verdict {
        match self {
            Verdict::Stalled(was) => was.beneath(),
            other => other,
        }
    }
}

/// Why the state can't be said. Each is a reason code the snapshot carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unknown {
    /// The Overwatch hasn't observed yet, or is still reading the run's log back.
    Reconciling,
    LedgerMissing,
    LedgerUnreadable,
    LedgerNewer,
    /// A process named like the server's that this user can't inspect.
    ProcessInaccessible,
    /// More than one server from one install, which Conan itself refuses.
    SeveralServers,
    /// D3: alive, no control window, and Mosaic asked for no stop.
    AliveNoControlWindow,
    /// An adopted run that isn't shown ready (its ports aren't both owned).
    AliveNotReady,
    /// An adopted run whose log can't be found, so readiness can't be read.
    LogMissing,
    /// A fact the state rests on (the process list, a window, a port, the run's log)
    /// couldn't be read.
    FactsUnreadable,
    /// The world changed what the ledger must say, and the ledger can't be written. The
    /// Overwatch doesn't claim a state its own record doesn't hold (§1.3, record after proof).
    LedgerUnwritable,
    /// A stop intent remains, but this Overwatch cannot prove `WM_CLOSE` was posted.
    StopDeliveryUnconfirmed,
    /// A force intent remains, but this Overwatch cannot prove Windows accepted it.
    ForceOutcomeUnconfirmed,
}

impl Unknown {
    pub fn code(self) -> &'static str {
        match self {
            Unknown::Reconciling => "reconciling",
            Unknown::LedgerMissing => "ledger_missing",
            Unknown::LedgerUnreadable => "ledger_unreadable",
            Unknown::LedgerNewer => "ledger_newer",
            Unknown::ProcessInaccessible => "process_inaccessible",
            Unknown::SeveralServers => "several_servers",
            Unknown::AliveNoControlWindow => "alive_no_control_window",
            Unknown::AliveNotReady => "alive_not_ready",
            Unknown::LogMissing => "log_missing",
            Unknown::FactsUnreadable => "facts_unreadable",
            Unknown::LedgerUnwritable => "ledger_unwritable",
            Unknown::StopDeliveryUnconfirmed => "stop_delivery_unconfirmed",
            Unknown::ForceOutcomeUnconfirmed => "force_outcome_unconfirmed",
        }
    }
}

/// How a run's exit is classified (table 3, and automation §4.1 when the exit was watched).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum ExitClass {
    /// The full clean sequence, and Mosaic didn't ask: someone closed it on purpose.
    StoppedOutsideMosaic,
    /// Mosaic's own recorded stop completed with the whole clean sequence, `integrity_check`
    /// on a copy included: the stop is verified. `classify_exit` proposes it and `verify`
    /// keeps it only when the assay passes.
    StoppedByMosaic,
    /// It stopped, but a fact contradicts or is missing (`reason` says which). A stop Mosaic
    /// requested that died on the way out is here too, never Crashed (lifecycle amendment of
    /// 2026-10-26, item 1), and so is one whose exit the run's log shows requested outside
    /// Mosaic (`conan-recovery.md`, amendment of 2026-11-08, an exit requested outside Mosaic).
    StoppedUnverified,
    /// It exited without the clean sequence, and nobody asked it to stop: neither Mosaic's
    /// record nor the run's log says anyone did.
    Crashed,
}

impl ExitClass {
    pub fn as_str(self) -> &'static str {
        match self {
            ExitClass::StoppedOutsideMosaic => "stopped_outside_mosaic",
            ExitClass::StoppedByMosaic => "stopped_by_mosaic",
            ExitClass::StoppedUnverified => "stopped_unverified",
            ExitClass::Crashed => "crashed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exit {
    pub class: ExitClass,
    pub reason: Option<&'static str>,
    /// Watched exits only (§2.6): after an Overwatch restart the code is gone.
    pub exit_code: Option<u32>,
    /// Crash recovery may apply: only to a Crashed run Mosaic spawned (table 3; lifecycle
    /// amendment of 2026-10-26, item 2).
    pub recoverable: bool,
    /// The facts the class was drawn from, for the record (`conan-recovery.md` §4.10).
    /// `stop_requested`: a stop of Mosaic's was on record.
    pub stop_requested: bool,
    pub forced: bool,
    /// `Engine exit requested` after the binding, whoever asked; None when the run's log
    /// wasn't found.
    pub exit_requested: Option<bool>,
    /// `Log file closed` after the binding; None when the run's log wasn't found.
    pub log_closed: Option<bool>,
    /// `-wal`/`-shm` beside the world; None when the world may be open.
    pub world_files_left: Option<bool>,
}

impl Exit {
    /// The run died rather than finished: a crash, or a requested stop it didn't live
    /// through. Mosaic writes a crash record for these (`conan-recovery.md` §4.10 and its
    /// amendment of 2026-10-26, item 1). A force isn't one: the user ended it.
    pub fn died(&self) -> bool {
        self.class == ExitClass::Crashed || matches!(self.reason, Some(EXIT_UNCLEAN | EXIT_CODE_NONZERO))
    }
}

const EXIT_UNCLEAN: &str = "exit_unclean";
const EXIT_CODE_NONZERO: &str = "exit_code_nonzero";

/// The exit codes a clean exit has been seen with: 0, and 777003, which every clean stop of
/// build CL 2203659 ended with after `Log file closed` (`docs/evidence/conan-exit-code-777003-2026-12-22.md`;
/// `conan-lifecycle.md`, amendment of 2026-12-22). Either still needs the rest of the clean
/// sequence; any other code is never clean.
const CLEAN_EXIT_CODES: [u32; 2] = [0, 777_003];

/// What the reckoning asks of the ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    None,
    /// The recorded run is gone and classified; forget it and its stop.
    ClearRun,
    /// The server was seen taking a recorded, posted stop.
    AcknowledgeStop(Acknowledgement),
    /// A stop was prepared but its post was never confirmed, and the run's log doesn't show it
    /// delivered; with the window still there, withdraw it. Recovery never posts a stop by
    /// itself (2026-10-29 amendment).
    WithdrawStop,
    /// A stop was prepared but its post was never confirmed, and the run's log shows its exit
    /// requested at or after the stop's `log_mark`: it was delivered and taken. Record it posted
    /// and acknowledged (`conan-recovery.md`, amendment of 2026-11-08, delivery by the log).
    ConfirmDelivery,
    /// The start's server has appeared as its recorded stub's child: record it as the run
    /// (`conan-recovery.md` §4.1, `identifying`).
    Identify(Box<Sighting>),
    /// The start's stub has gone and no server of its was identified: the start failed.
    StubGone,
    /// The start's server is ready: the start is done.
    CompleteStart,
    /// A start recorded as `spawning`, with no stub on record: the Overwatch stopped between that
    /// record and `CreateProcess`'s answer. Abandoned, never retried (§4.1).
    AbandonStart,
}

/// What showed that the server took a stop. Lifecycle §4.2: either fact counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acknowledgement {
    /// The control window has gone: the process-level fact.
    WindowGone,
    /// `Engine exit requested` in the run's log, at or after the stop's `log_mark`. A server
    /// Mosaic started kept its window for 65 s after this line
    /// (`docs/evidence/conan-start-2026-11-08.md`, finding 6).
    ExitRequested,
}

impl Acknowledgement {
    /// The fact, as the journal records it.
    pub fn fact(self) -> &'static str {
        match self {
            Acknowledgement::WindowGone => "control window gone",
            Acknowledgement::ExitRequested => "Engine exit requested in the run's log",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reckoning {
    pub verdict: Verdict,
    /// The recorded run's exit, when this reckoning found it gone.
    pub exit: Option<Exit>,
    pub change: Change,
}

impl Reckoning {
    /// A verdict that asks nothing of the ledger.
    pub fn just(verdict: Verdict) -> Reckoning {
        Reckoning { verdict, exit: None, change: Change::None }
    }
}

/// Table 1, with tables 2 and 3 where they apply.
pub fn reckon(ledger: &LedgerRead, world: &World) -> Reckoning {
    let ledger = match ledger {
        LedgerRead::Fine(ledger) => ledger,
        LedgerRead::Missing => return Reckoning::just(Verdict::Unknown(Unknown::LedgerMissing)),
        LedgerRead::Unreadable(_) => return Reckoning::just(Verdict::Unknown(Unknown::LedgerUnreadable)),
        LedgerRead::Newer(_) => return Reckoning::just(Verdict::Unknown(Unknown::LedgerNewer)),
    };
    let start = ledger.operation.as_deref().filter(|operation| operation.kind == OperationKind::Start);
    let Some(run) = &ledger.run else {
        return match start {
            Some(start) => awaiting_server(start, world),
            None => Reckoning::just(unrecorded(world)),
        };
    };
    let matched = world.sightings.iter().find(|seen| matches(run, seen));
    if let Some(seen) = matched {
        let mut reckoning = living(run, ledger.stop.as_deref(), start.is_some(), seen, world);
        if world.stalled {
            reckoning.verdict = Verdict::Stalled(Box::new(reckoning.verdict));
        }
        return reckoning;
    }
    if world.blind.contains(&run.pid) {
        return Reckoning::just(Verdict::Unknown(Unknown::ProcessInaccessible));
    }
    // The recorded run exited while nobody watched: classify it from its log and files,
    // then reckon the world without it (a different server is Foreign, never adopted).
    let exit = classify_exit(run, ledger.stop.as_deref(), world.said, world.wal, None);
    Reckoning { verdict: unrecorded(world), exit: Some(exit), change: Change::ClearRun }
}

/// Whether a sighting is the recorded run: PID, creation time and image (`CLAUDE.md` §2).
pub fn matches(run: &RecordedRun, seen: &Sighting) -> bool {
    seen.role == Role::Server && seen.pid == run.pid && seen.created == run.created && seen.image == run.image
}

/// No run on record (or the recorded one is gone).
fn unrecorded(world: &World) -> Verdict {
    let servers: Vec<&Sighting> = world.sightings.iter().filter(|seen| seen.role == Role::Server).collect();
    if servers.len() > 1 {
        return Verdict::Unknown(Unknown::SeveralServers);
    }
    if let Some(server) = servers.first() {
        return Verdict::Foreign((*server).clone());
    }
    // A stub with no server: a suspended spawn no record names, or one that hasn't started
    // its server yet. Foreign, with its facts (§4.1).
    if let Some(stub) = world.sightings.iter().find(|seen| seen.role == Role::Stub) {
        return Verdict::Foreign(stub.clone());
    }
    if !world.blind.is_empty() {
        return Verdict::Unknown(Unknown::ProcessInaccessible);
    }
    Verdict::Stopped
}

/// A start under way whose server isn't on record yet (`conan-recovery.md` §4.1): the recorded
/// stub, and the server it starts, are the start's own, never Foreign.
fn awaiting_server(start: &Operation, world: &World) -> Reckoning {
    // The update stage before the spawn (`conan-automation.md`, A4.2c's contract): no server
    // of the start's yet. Starting while the install is otherwise quiet; any server or stub from
    // it is reckoned as found, and the spawn's own preflight refuses it.
    if matches!(start.stage, StartStage::Checking | StartStage::Snapshotting | StartStage::Updating | StartStage::Verifying) {
        let found = unrecorded(world);
        return Reckoning::just(if found == Verdict::Stopped { Verdict::Starting } else { found });
    }
    let Some(stub) = &start.stub else {
        return Reckoning { verdict: unrecorded(world), exit: None, change: Change::AbandonStart };
    };
    let stub_alive = world.sightings.iter().any(|seen| {
        seen.role == Role::Stub && seen.pid == stub.pid && seen.created == stub.created && seen.image == stub.image
    });
    let servers: Vec<&Sighting> = world.sightings.iter().filter(|seen| seen.role == Role::Server).collect();
    // The stub's own child: its parent is the stub, and it was created after it (the census's
    // `started_by_stub`, which a parent PID alone can't prove).
    let ours: Vec<&Sighting> = servers
        .iter()
        .copied()
        .filter(|seen| seen.started_by_stub && seen.parent == stub.pid && seen.created >= stub.created)
        .collect();
    match (stub_alive, ours.as_slice()) {
        (true, [server]) if servers.len() == 1 => {
            Reckoning { verdict: Verdict::Starting, exit: None, change: Change::Identify(Box::new((*server).clone())) }
        }
        (true, []) if servers.is_empty() => Reckoning::just(Verdict::Starting),
        // Another server from the install beside the start's own, or more than one of its: the
        // facts don't say which is which.
        (true, _) => Reckoning::just(Verdict::Unknown(Unknown::SeveralServers)),
        // The stub has gone and no server of its was identified. A server whose stub has gone
        // can't be proven the start's own: it's reckoned as found, Foreign.
        (false, _) => Reckoning { verdict: unrecorded(world), exit: None, change: Change::StubGone },
    }
}

/// Table 2: a matched, living run. Identity is not readiness. `starting`: the run's own start
/// is still under way (§4.1, `starting`).
fn living(run: &RecordedRun, stop: Option<&StopRecord>, starting: bool, seen: &Sighting, world: &World) -> Reckoning {
    match (stop, seen.control_window) {
        // An unconfirmed force may have been refused or accepted before the Overwatch died.
        // Do not withdraw its evidence, repeat the call, or claim the run is stopping.
        (Some(stop), _) if stop.force_pending => Reckoning::just(Verdict::Unknown(Unknown::ForceOutcomeUnconfirmed)),
        // Windows accepted the force or scuttle: the run is ending, window or none, until its
        // handle says it has. Never withdrawn, so its exit keeps the reason it was ended for
        // (live scuttle of 2026-11-18: a look in the moment before the exit).
        (Some(stop), _) if stop.forced.is_some() => Reckoning::just(Verdict::Stopping),
        // A confirmed post remains under way across Overwatch restarts. A prepared request
        // without confirmation is never posted by recovery. The run's log showing its exit
        // requested after the stop's mark proves it delivered, window or none; otherwise, if
        // the window still stands it is withdrawn, and if the window went away its delivery
        // remains unknown.
        (Some(stop), _) if !(world.stop_posted_here || stop.posted) && exit_requested_since(stop, world.said) => {
            Reckoning { verdict: Verdict::Stopping, exit: None, change: Change::ConfirmDelivery }
        }
        (Some(stop), true) if world.stop_posted_here || stop.posted => Reckoning {
            verdict: Verdict::Stopping,
            exit: None,
            change: if !stop.acknowledged && exit_requested_since(stop, world.said) {
                Change::AcknowledgeStop(Acknowledgement::ExitRequested)
            } else {
                Change::None
            },
        },
        (Some(_), true) => Reckoning { change: Change::WithdrawStop, ..living(run, None, starting, seen, world) },
        (Some(stop), false) if world.stop_posted_here || stop.posted => Reckoning {
            verdict: Verdict::Stopping,
            exit: None,
            change: if stop.acknowledged { Change::None } else { Change::AcknowledgeStop(Acknowledgement::WindowGone) },
        },
        (Some(_), false) => Reckoning::just(Verdict::Unknown(Unknown::StopDeliveryUnconfirmed)),
        // Its own log shows its exit requested, and Mosaic asked for no stop: someone else
        // asked, and it's shutting down, window or none (`conan-recovery.md`, amendment of
        // 2026-11-08, an exit requested outside Mosaic). D3 is for a run whose log says nothing
        // of the kind. A start whose server is ready is done all the same.
        (None, _) if exit_requested(world.said) => Reckoning {
            verdict: Verdict::StoppingOutsideMosaic,
            exit: None,
            change: if starting && is_ready(seen, world.said) { Change::CompleteStart } else { Change::None },
        },
        // A run its own start is booting has no window for its first seconds (boot evidence,
        // finding 4): Starting. D3 is for a run Mosaic hasn't just spawned.
        (None, false) if starting => Reckoning::just(Verdict::Starting),
        (None, false) => Reckoning::just(Verdict::Unknown(Unknown::AliveNoControlWindow)),
        (None, true) => {
            let said = world.said;
            let ready = is_ready(seen, said);
            if ready && starting {
                return Reckoning { verdict: Verdict::Running, exit: None, change: Change::CompleteStart };
            }
            Reckoning::just(match (ready, run.origin, said) {
                (true, ..) => Verdict::Running,
                (false, Origin::Spawned, _) => Verdict::Starting,
                (false, Origin::Adopted, None) => Verdict::Unknown(Unknown::LogMissing),
                (false, Origin::Adopted, Some(_)) => Verdict::Unknown(Unknown::AliveNotReady),
            })
        }
    }
}

/// The run's log says its exit was requested at or after where the log stood when `stop` was
/// recorded, so after the stop was asked for (lifecycle §4.2, amendment of 2026-11-08, later).
/// It acknowledges a posted stop, and proves a prepared one delivered (`conan-recovery.md`,
/// amendment of 2026-11-08, delivery by the log). A stop with no mark has only its window to
/// go by.
fn exit_requested_since(stop: &StopRecord, said: Option<Said>) -> bool {
    matches!((stop.log_mark, said.and_then(|said| said.exit_requested)), (Some(mark), Some(at)) if at >= mark)
}

/// The run's log says its exit was requested after its binding, whoever asked.
fn exit_requested(said: Option<Said>) -> bool {
    said.is_some_and(|said| said.exit_requested.is_some())
}

/// Ready: the run owns the game and query ports its log announced (`CLAUDE.md` §2).
fn is_ready(seen: &Sighting, said: Option<Said>) -> bool {
    said.is_some_and(|said| owns(seen, said.game_port) && owns(seen, said.query_port))
}

fn owns(seen: &Sighting, port: Option<u16>) -> bool {
    port.is_some_and(|port| seen.udp_ports.contains(&port))
}

/// Table 3 (an exit nobody watched: `exit_code` None), or automation §4.1 with its D11
/// amendment (a watched exit), with the recorded stop deciding first (`conan-recovery.md`,
/// amendment of 2026-10-26, item 1):
/// - a confirmed force ends unverified, `forced`; pending force is unconfirmed
/// - a prepared stop is unconfirmed, unless the run's log shows its exit requested after the
///   stop's mark: then it was delivered, and is classed as a posted one
/// - a recorded stop is never Crashed: a code not in `CLEAN_EXIT_CODES` or no `Log file closed` is unverified
/// - nor is an exit the run's log shows requested outside Mosaic: it died while stopping, as
///   someone had asked, and isn't restarted (`conan-recovery.md`, amendment of 2026-11-08, an
///   exit requested outside Mosaic)
/// - with no stop and no exit requested, a code not in `CLEAN_EXIT_CODES` is a crash, whatever the log
///   and the world say.
///
/// `wal` is None when it can't be known (the world may be open, `Census::world_occupied`). A
/// clean log alone is then not the full clean sequence, and the stop stays unverified. A
/// clean stop comes back `StoppedByMosaic` only as a proposal: `verify` keeps it when the
/// assay passes.
/// The reason a scuttled run's exit carries (`conan-lifecycle.md`, amendment of 2026-11-18,
/// Scuttle, item 3).
pub const SCUTTLED: &str = "scuttled";

pub fn classify_exit(run: &RecordedRun, stop: Option<&StopRecord>, said: Option<Said>, wal: Option<bool>, exit_code: Option<u32>) -> Exit {
    let forced = stop.is_some_and(|stop| stop.forced.is_some());
    let exit = |class, reason| Exit {
        class,
        reason,
        exit_code,
        recoverable: class == ExitClass::Crashed && run.origin == Origin::Spawned,
        stop_requested: stop.is_some(),
        forced,
        exit_requested: said.map(|said| said.exit_requested.is_some()),
        log_closed: said.map(|said| said.closed),
        world_files_left: wal,
    };
    // Someone asked it to stop: Mosaic, by its record, or anyone, by the run's log.
    let asked = stop.is_some() || exit_requested(said);
    let died = if asked { ExitClass::StoppedUnverified } else { ExitClass::Crashed };
    if forced {
        let scuttled = stop.is_some_and(|stop| stop.scuttle);
        return exit(ExitClass::StoppedUnverified, Some(if scuttled { SCUTTLED } else { "forced" }));
    }
    if stop.is_some_and(|stop| stop.force_pending) {
        return exit(ExitClass::StoppedUnverified, Some("force_outcome_unconfirmed"));
    }
    if stop.is_some_and(|stop| !stop.posted && !exit_requested_since(stop, said)) {
        return exit(ExitClass::StoppedUnverified, Some("stop_delivery_unconfirmed"));
    }
    if exit_code.is_some_and(|code| !CLEAN_EXIT_CODES.contains(&code)) {
        return exit(died, Some(EXIT_CODE_NONZERO));
    }
    let Some(said) = said else {
        return exit(ExitClass::StoppedUnverified, Some("log_missing"));
    };
    match (said.closed, wal) {
        (false, _) if asked => exit(died, Some(EXIT_UNCLEAN)),
        (false, _) => exit(died, None),
        (true, None) => exit(ExitClass::StoppedUnverified, Some("world_in_use")),
        (true, Some(true)) => exit(ExitClass::StoppedUnverified, Some("wal_left_behind")),
        (true, Some(false)) if stop.is_some() => exit(ExitClass::StoppedByMosaic, None),
        (true, Some(false)) => exit(ExitClass::StoppedOutsideMosaic, None),
    }
}

/// The last check of a clean stop: `integrity_check` on a copy of the world (lifecycle
/// §4.5). A `StoppedByMosaic` proposal stands only on a sound assay; anything else leaves the
/// stop unverified with the assay's reason. Other classes pass through untouched.
pub fn verify(exit: Exit, assay: &Assay) -> Exit {
    match (exit.class, assay.refusal()) {
        (ExitClass::StoppedByMosaic, Some(reason)) => Exit { class: ExitClass::StoppedUnverified, reason: Some(reason), ..exit },
        _ => exit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::{Ledger, SpawnedStub, StartStage};
    use crate::standing_orders::Ports;

    const IMAGE: &str = r"C:\Conan\ConanSandbox\Binaries\Win64\ConanSandboxServer-Win64-Shipping.exe";

    fn server(pid: u32) -> Sighting {
        Sighting {
            pid,
            created: 1_000 + u64::from(pid),
            image: IMAGE.into(),
            role: Role::Server,
            parent: 1,
            started_by_stub: true,
            control_window: true,
            udp_ports: vec![7777, 7778, 14001, 27015],
            cpu_used: true,
        }
    }

    fn stub(pid: u32) -> Sighting {
        Sighting { role: Role::Stub, image: r"C:\Conan\ConanSandboxServer.exe".into(), control_window: false, udp_ports: vec![], cpu_used: false, ..server(pid) }
    }

    fn recorded(pid: u32, origin: Origin) -> RecordedRun {
        RecordedRun {
            pid,
            created: 1_000 + u64::from(pid),
            image: IMAGE.into(),
            stub_pid: None,
            stub_created: None,
            log_open_stamp: Some("10/25/26 19:27:36".into()),
            log_offset: Some(0),
            origin,
        }
    }

    fn ledger(run: Option<RecordedRun>, stop: Option<StopRecord>) -> LedgerRead {
        LedgerRead::Fine(Ledger { run, stop: stop.map(Box::new), ..Ledger::new(r"C:\Conan".into()) })
    }

    fn stop(acknowledged: bool) -> StopRecord {
        StopRecord { acknowledged, posted: true, ..StopRecord::new("op-1".into(), "2026-10-25T00:00:00Z".into()) }
    }

    fn forced() -> StopRecord {
        StopRecord { forced: Some("2026-10-25T00:01:00Z".into()), ..stop(false) }
    }

    const READY: Said = Said { game_port: Some(7777), query_port: Some(27015), closed: false, exit_requested: None };
    const CLOSED: Said = Said { game_port: Some(7777), query_port: Some(27015), closed: true, exit_requested: None };

    fn world(sightings: Vec<Sighting>, said: Option<Said>) -> World {
        // No -wal/-shm beside the world, as a look with no server running finds it.
        World { sightings, said, wal: Some(false), ..World::default() }
    }

    #[test]
    fn an_unreadable_ledger_leaves_the_state_unknown_whatever_runs() {
        let busy = world(vec![server(7)], Some(READY));
        assert_eq!(reckon(&LedgerRead::Missing, &busy).verdict, Verdict::Unknown(Unknown::LedgerMissing));
        assert_eq!(reckon(&LedgerRead::Unreadable("torn".into()), &busy).verdict, Verdict::Unknown(Unknown::LedgerUnreadable));
        assert_eq!(reckon(&LedgerRead::Newer(2), &busy).verdict, Verdict::Unknown(Unknown::LedgerNewer));
    }

    #[test]
    fn table_1_without_a_record() {
        assert_eq!(reckon(&ledger(None, None), &World::default()).verdict, Verdict::Stopped);
        assert_eq!(reckon(&ledger(None, None), &world(vec![server(7), stub(6)], None)).verdict, Verdict::Foreign(server(7)));
        // A lone stub with no CPU time: a suspended spawn no record names (§4.1, proof 6).
        assert_eq!(reckon(&ledger(None, None), &world(vec![stub(6)], None)).verdict, Verdict::Foreign(stub(6)));
        let hidden = World { blind: vec![9], ..World::default() };
        assert_eq!(reckon(&ledger(None, None), &hidden).verdict, Verdict::Unknown(Unknown::ProcessInaccessible));
        assert_eq!(reckon(&ledger(None, None), &world(vec![server(7), server(8)], None)).verdict, Verdict::Unknown(Unknown::SeveralServers));
    }

    #[test]
    fn table_1_with_a_record() {
        let adopted = ledger(Some(recorded(7, Origin::Adopted)), None);
        // Matched: table 2.
        assert_eq!(reckon(&adopted, &world(vec![server(7)], Some(READY))).verdict, Verdict::Running);
        // The PID is held by a process this user can't inspect.
        let hidden = World { blind: vec![7], ..World::default() };
        assert_eq!(reckon(&adopted, &hidden).verdict, Verdict::Unknown(Unknown::ProcessInaccessible));
        // Gone, no server: classified, then Stopped, and the run is forgotten.
        let gone = reckon(&adopted, &world(vec![], Some(CLOSED)));
        assert_eq!((gone.verdict, gone.change), (Verdict::Stopped, Change::ClearRun));
        assert_eq!(gone.exit.map(|exit| exit.class), Some(ExitClass::StoppedOutsideMosaic));
        // Gone, and a different server from the folder: Foreign, never adopted (CLAUDE.md §3).
        let mut reused = server(7);
        reused.created += 1;
        let replaced = reckon(&adopted, &world(vec![reused.clone()], Some(READY)));
        assert_eq!((replaced.verdict, replaced.change), (Verdict::Foreign(reused), Change::ClearRun));
        assert_eq!(replaced.exit.map(|exit| exit.class), Some(ExitClass::Crashed));
    }

    #[test]
    fn table_2_identity_is_not_readiness() {
        let adopted = ledger(Some(recorded(7, Origin::Adopted)), None);
        let spawned = ledger(Some(recorded(7, Origin::Spawned)), None);
        let mut booting = server(7);
        booting.udp_ports = vec![7777];
        assert_eq!(reckon(&spawned, &world(vec![booting.clone()], Some(READY))).verdict, Verdict::Starting);
        assert_eq!(reckon(&adopted, &world(vec![booting.clone()], Some(READY))).verdict, Verdict::Unknown(Unknown::AliveNotReady));
        assert_eq!(reckon(&adopted, &world(vec![server(7)], None)).verdict, Verdict::Unknown(Unknown::LogMissing));
        assert_eq!(reckon(&spawned, &world(vec![booting], None)).verdict, Verdict::Starting, "early boot: no log yet");

        let mut windowless = server(7);
        windowless.control_window = false;
        assert_eq!(reckon(&adopted, &world(vec![windowless.clone()], Some(READY))).verdict, Verdict::Unknown(Unknown::AliveNoControlWindow));
        let stopping = reckon(&ledger(Some(recorded(7, Origin::Adopted)), Some(stop(false))), &world(vec![windowless.clone()], Some(READY)));
        assert_eq!((stopping.verdict, stopping.change), (Verdict::Stopping, Change::AcknowledgeStop(Acknowledgement::WindowGone)));
        let acknowledged = reckon(&ledger(Some(recorded(7, Origin::Adopted)), Some(stop(true))), &world(vec![windowless], Some(READY)));
        assert_eq!((acknowledged.verdict, acknowledged.change), (Verdict::Stopping, Change::None));
    }

    fn start(stage: StartStage, stub: Option<u32>) -> Operation {
        Operation {
            op_id: "start-1".into(),
            kind: OperationKind::Start,
            requested_at: "2026-11-08T00:00:00Z".into(),
            stage,
            ports: Ports { game: 7777, query: 27015 },
            stub: stub.map(|pid| SpawnedStub { pid, created: 1_000 + u64::from(pid), image: r"C:\Conan\ConanSandboxServer.exe".into(), thread: 42 }),
            refit: None,
        }
    }

    fn starting(run: Option<RecordedRun>, operation: Operation) -> LedgerRead {
        LedgerRead::Fine(Ledger { run, operation: Some(Box::new(operation)), ..Ledger::new(r"C:\Conan".into()) })
    }

    /// The stub's child: created after it, with the stub as its parent.
    fn child_of(stub: u32, pid: u32) -> Sighting {
        Sighting { parent: stub, ..server(pid) }
    }

    #[test]
    fn a_start_s_own_stub_and_server_are_never_foreign() {
        let record = starting(None, start(StartStage::Identifying, Some(6)));
        assert_eq!(reckon(&record, &world(vec![stub(6)], None)), Reckoning::just(Verdict::Starting), "its server not yet");
        let found = reckon(&record, &world(vec![stub(6), child_of(6, 7)], None));
        assert_eq!((found.verdict, found.change), (Verdict::Starting, Change::Identify(Box::new(child_of(6, 7)))));
        // A server that isn't the stub's child: the facts don't say which is the start's.
        let stranger = child_of(99, 8);
        assert_eq!(reckon(&record, &world(vec![stub(6), stranger], None)).verdict, Verdict::Unknown(Unknown::SeveralServers));
        let both = world(vec![stub(6), child_of(6, 7), child_of(99, 8)], None);
        assert_eq!(reckon(&record, &both).verdict, Verdict::Unknown(Unknown::SeveralServers));
        // The stub has gone and no server of its was identified: the start failed.
        let gone = reckon(&record, &world(vec![], None));
        assert_eq!((gone.verdict, gone.change), (Verdict::Stopped, Change::StubGone));
        // Another process now has the stub's PID: it isn't the stub.
        let mut reused = stub(6);
        reused.created += 1;
        let replaced = reckon(&record, &world(vec![reused.clone()], None));
        assert_eq!((replaced.verdict, replaced.change), (Verdict::Foreign(reused), Change::StubGone));
        // The stub's server whose stub has gone can't be proven the start's own.
        let orphan = reckon(&record, &world(vec![child_of(6, 7)], None));
        assert_eq!((orphan.verdict, orphan.change), (Verdict::Foreign(child_of(6, 7)), Change::StubGone));
    }

    #[test]
    fn a_spawn_interrupted_before_its_stub_was_recorded_is_abandoned_never_retried() {
        let record = starting(None, start(StartStage::Spawning, None));
        // Whatever exists is reckoned as found: a suspended stub no record names is Foreign (proof 6).
        let found = reckon(&record, &world(vec![stub(6)], None));
        assert_eq!((found.verdict, found.change), (Verdict::Foreign(stub(6)), Change::AbandonStart));
        assert_eq!(reckon(&record, &World::default()).change, Change::AbandonStart);
    }

    #[test]
    fn a_start_in_its_update_stage_is_starting_and_never_abandoned_for_lack_of_a_stub() {
        for stage in [StartStage::Checking, StartStage::Snapshotting, StartStage::Updating, StartStage::Verifying] {
            let record = starting(None, start(stage, None));
            let quiet = reckon(&record, &World::default());
            assert_eq!((quiet.verdict, quiet.change), (Verdict::Starting, Change::None), "{stage:?}");
            // A server from the install meanwhile is reckoned as found; the spawn's preflight refuses.
            let found = reckon(&record, &world(vec![stub(6)], None));
            assert_eq!((found.verdict, found.change), (Verdict::Foreign(stub(6)), Change::None), "{stage:?}");
        }
    }

    #[test]
    fn a_start_s_run_is_starting_without_its_window_and_done_when_ready() {
        let record = starting(Some(recorded(7, Origin::Spawned)), start(StartStage::Starting, Some(6)));
        let early = Sighting { control_window: false, udp_ports: vec![], ..server(7) };
        assert_eq!(reckon(&record, &world(vec![early], None)), Reckoning::just(Verdict::Starting), "no window for its first seconds");
        let booting = Sighting { udp_ports: vec![7777], ..server(7) };
        assert_eq!(reckon(&record, &world(vec![booting], Some(READY))), Reckoning::just(Verdict::Starting));
        let ready = reckon(&record, &world(vec![server(7)], Some(READY)));
        assert_eq!((ready.verdict, ready.change), (Verdict::Running, Change::CompleteStart));
        let still = World { stalled: true, ..world(vec![server(7)], Some(READY)) };
        let stalled = reckon(&record, &still);
        assert_eq!((stalled.verdict, stalled.change), (Verdict::Stalled(Box::new(Verdict::Running)), Change::CompleteStart));
        // With no start on record, a windowless run is D3, as before.
        let windowless = Sighting { control_window: false, ..server(7) };
        let d3 = reckon(&ledger(Some(recorded(7, Origin::Spawned)), None), &world(vec![windowless], None));
        assert_eq!(d3.verdict, Verdict::Unknown(Unknown::AliveNoControlWindow));
        // A start's run that dies is classified as any run is: a spawned crash may be recovered.
        let died = reckon(&record, &world(vec![], Some(Said { closed: false, ..READY })));
        assert_eq!((died.verdict, died.change.clone()), (Verdict::Stopped, Change::ClearRun));
        assert_eq!(died.exit.map(|exit| (exit.class, exit.recoverable)), Some((ExitClass::Crashed, true)));
    }

    #[test]
    fn a_prepared_stop_is_withdrawn_while_a_confirmed_post_remains_under_way() {
        let run = Some(recorded(7, Origin::Adopted));
        let present = world(vec![server(7)], Some(READY));
        let prepared = StopRecord::new("op-1".into(), "2026-10-25T00:00:00Z".into());
        let lost = reckon(&ledger(run.clone(), Some(prepared.clone())), &present);
        assert_eq!((lost.verdict, lost.change), (Verdict::Running, Change::WithdrawStop));
        let still = World { stalled: true, ..present.clone() };
        let hung = reckon(&ledger(run.clone(), Some(prepared.clone())), &still);
        assert_eq!((hung.verdict, hung.change), (Verdict::Stalled(Box::new(Verdict::Running)), Change::WithdrawStop));
        // A successful post is durable, so another Overwatch still watches it.
        let under_way = reckon(&ledger(run.clone(), Some(stop(false))), &present);
        assert_eq!((under_way.verdict, under_way.change), (Verdict::Stopping, Change::None));
        // This Overwatch also knows a post succeeded while its confirmation write is retried.
        let ours = World { stop_posted_here: true, ..present };
        let posted = reckon(&ledger(run.clone(), Some(prepared.clone())), &ours);
        assert_eq!((posted.verdict, posted.change), (Verdict::Stopping, Change::None));

        let mut windowless = server(7);
        windowless.control_window = false;
        let uncertain = reckon(&ledger(run.clone(), Some(prepared.clone())), &world(vec![windowless], Some(READY)));
        assert_eq!(uncertain.verdict, Verdict::Unknown(Unknown::StopDeliveryUnconfirmed));
        let exited = classify_exit(run.as_ref().expect("run"), Some(&prepared), Some(CLOSED), Some(false), None);
        assert_eq!((exited.class, exited.reason), (ExitClass::StoppedUnverified, Some("stop_delivery_unconfirmed")));
    }

    #[test]
    fn a_posted_stop_is_acknowledged_by_an_exit_request_after_its_mark_while_the_window_stays() {
        let run = Some(recorded(7, Origin::Spawned));
        let marked = StopRecord { log_mark: Some(500), ..stop(false) };
        let asked = |at| world(vec![server(7)], Some(Said { exit_requested: at, ..READY }));
        let taken = reckon(&ledger(run.clone(), Some(marked.clone())), &asked(Some(500)));
        assert_eq!((taken.verdict, taken.change), (Verdict::Stopping, Change::AcknowledgeStop(Acknowledgement::ExitRequested)));
        let still = World { stalled: true, ..asked(Some(640)) };
        let stalled = reckon(&ledger(run.clone(), Some(marked.clone())), &still);
        assert_eq!(stalled.change, Change::AcknowledgeStop(Acknowledgement::ExitRequested), "recorded while Stalled too");
        // Acknowledged once: neither fact asks for it again, the window's going included.
        let held = StopRecord { acknowledged: true, ..marked.clone() };
        assert_eq!(reckon(&ledger(run.clone(), Some(held.clone())), &asked(Some(900))).change, Change::None);
        let gone = World { sightings: vec![Sighting { control_window: false, ..server(7) }], ..asked(Some(900)) };
        assert_eq!(reckon(&ledger(run.clone(), Some(held)), &gone).change, Change::None);
        // A request before the mark came before the stop was asked for: not this stop's.
        assert_eq!(reckon(&ledger(run.clone(), Some(marked.clone())), &asked(Some(499))).change, Change::None);
        assert_eq!(reckon(&ledger(run.clone(), Some(marked.clone())), &asked(None)).change, Change::None);
        let unread = world(vec![server(7)], None);
        assert_eq!(reckon(&ledger(run.clone(), Some(marked)), &unread).change, Change::None, "no log heard");
        // No mark (a format-7 record, or no log when it was recorded): only the window counts.
        assert_eq!(reckon(&ledger(run, Some(stop(false))), &asked(Some(900))).change, Change::None);
    }

    #[test]
    fn a_prepared_stop_is_delivered_when_the_log_shows_its_exit_requested_after_its_mark() {
        let spawned = recorded(7, Origin::Spawned);
        let run = Some(spawned.clone());
        let prepared = StopRecord { log_mark: Some(500), ..StopRecord::new("op-1".into(), "2026-10-25T00:00:00Z".into()) };
        let asked = |at, control_window| {
            world(vec![Sighting { control_window, ..server(7) }], Some(Said { exit_requested: at, ..READY }))
        };
        let delivered = Reckoning { verdict: Verdict::Stopping, exit: None, change: Change::ConfirmDelivery };
        // Its window still there (the lingering one of 2026-11-08), or already gone.
        assert_eq!(reckon(&ledger(run.clone(), Some(prepared.clone())), &asked(Some(500), true)), delivered);
        assert_eq!(reckon(&ledger(run.clone(), Some(prepared.clone())), &asked(Some(900), false)), delivered);
        let still = World { stalled: true, ..asked(Some(900), true) };
        let stalled = reckon(&ledger(run.clone(), Some(prepared.clone())), &still);
        assert_eq!((stalled.verdict, stalled.change), (Verdict::Stalled(Box::new(Verdict::Stopping)), Change::ConfirmDelivery));
        // Nothing in the log after the mark: the 2026-10-29 rule stands.
        for nothing in [world(vec![server(7)], None), asked(None, true), asked(Some(499), true)] {
            assert_eq!(reckon(&ledger(run.clone(), Some(prepared.clone())), &nothing).change, Change::WithdrawStop);
        }
        let gone = reckon(&ledger(run.clone(), Some(prepared.clone())), &asked(Some(499), false));
        assert_eq!(gone.verdict, Verdict::Unknown(Unknown::StopDeliveryUnconfirmed));
        // A prepared stop with no mark has no log to prove it by.
        let unmarked = StopRecord { log_mark: None, ..prepared.clone() };
        assert_eq!(reckon(&ledger(run.clone(), Some(unmarked)), &asked(Some(900), true)).change, Change::WithdrawStop);
        // A pending force is still never resolved by anything but its own record.
        let pending = StopRecord { force_pending: true, ..prepared.clone() };
        assert_eq!(reckon(&ledger(run.clone(), Some(pending)), &asked(Some(900), true)).verdict, Verdict::Unknown(Unknown::ForceOutcomeUnconfirmed));

        // Exited while no Overwatch ran: classed as a posted stop is, from its log and files.
        let ended = |said| {
            let exit = classify_exit(&spawned, Some(&prepared), Some(said), Some(false), None);
            (exit.class, exit.reason)
        };
        assert_eq!(ended(Said { exit_requested: Some(900), ..CLOSED }), (ExitClass::StoppedByMosaic, None));
        assert_eq!(ended(Said { exit_requested: Some(900), ..READY }), (ExitClass::StoppedUnverified, Some("exit_unclean")));
        assert_eq!(ended(Said { exit_requested: Some(499), ..CLOSED }), (ExitClass::StoppedUnverified, Some("stop_delivery_unconfirmed")));
        assert_eq!(ended(CLOSED), (ExitClass::StoppedUnverified, Some("stop_delivery_unconfirmed")));
    }

    #[test]
    fn an_exit_requested_outside_mosaic_is_stopping_window_or_none_and_never_a_crash() {
        let adopted = ledger(Some(recorded(7, Origin::Adopted)), None);
        let asked = Said { exit_requested: Some(900), ..READY };
        let outside = Reckoning::just(Verdict::StoppingOutsideMosaic);
        // Its window still there (the lingering one of 2026-11-08), or gone: no longer D3.
        assert_eq!(reckon(&adopted, &world(vec![server(7)], Some(asked))), outside);
        let windowless = Sighting { control_window: false, ..server(7) };
        assert_eq!(reckon(&adopted, &world(vec![windowless.clone()], Some(asked))), outside);
        let still = World { stalled: true, ..world(vec![windowless], Some(asked)) };
        let stalled = reckon(&adopted, &still).verdict;
        assert_eq!((stalled.activity(), stalled.beneath()), ("stopping_outside_mosaic", &Verdict::StoppingOutsideMosaic));
        // A start's server: done if it's ready, and stopping either way.
        let record = starting(Some(recorded(7, Origin::Spawned)), start(StartStage::Starting, Some(6)));
        let ready = reckon(&record, &world(vec![server(7)], Some(asked)));
        assert_eq!((ready.verdict, ready.change), (Verdict::StoppingOutsideMosaic, Change::CompleteStart));
        let booting = Sighting { udp_ports: vec![7777], ..server(7) };
        assert_eq!(reckon(&record, &world(vec![booting], Some(asked))), outside);
        // A stop of Mosaic's on record decides first.
        let ours = reckon(&ledger(Some(recorded(7, Origin::Adopted)), Some(stop(false))), &world(vec![server(7)], Some(asked)));
        assert_eq!(ours.verdict, Verdict::Stopping);

        // Its exit: clean is Stopped outside Mosaic. Dying on the way out is unverified, never
        // a crash, so never recovered, and a crash record is due.
        let spawned = recorded(7, Origin::Spawned);
        let class = |said, wal, code| {
            let exit = classify_exit(&spawned, None, Some(said), wal, code);
            (exit.class, exit.reason, exit.recoverable, exit.died(), exit.exit_requested)
        };
        let closed = Said { exit_requested: Some(900), ..CLOSED };
        let unverified = ExitClass::StoppedUnverified;
        assert_eq!(class(closed, Some(false), Some(0)), (ExitClass::StoppedOutsideMosaic, None, false, false, Some(true)));
        assert_eq!(class(asked, Some(true), None), (unverified, Some("exit_unclean"), false, true, Some(true)));
        assert_eq!(class(asked, Some(true), Some(0)), (unverified, Some("exit_unclean"), false, true, Some(true)));
        assert_eq!(class(closed, Some(false), Some(3)), (unverified, Some("exit_code_nonzero"), false, true, Some(true)));
        // With nothing in the log asking, it's a crash, as before.
        assert_eq!(class(READY, Some(true), None), (ExitClass::Crashed, None, true, true, Some(false)));
    }

    #[test]
    fn pending_force_is_never_repeated_withdrawn_or_attributed_as_confirmed() {
        let run = recorded(7, Origin::Spawned);
        let pending = StopRecord {
            force_pending: true,
            ..StopRecord::new("force-1".into(), "2026-10-25T00:00:00Z".into())
        };
        for control_window in [true, false] {
            let mut seen = server(7);
            seen.control_window = control_window;
            let living = reckon(&ledger(Some(run.clone()), Some(pending.clone())), &world(vec![seen], Some(READY)));
            assert_eq!(living.verdict, Verdict::Unknown(Unknown::ForceOutcomeUnconfirmed));
            assert_eq!(living.change, Change::None);
        }
        let exit = classify_exit(&run, Some(&pending), Some(CLOSED), Some(false), Some(1));
        assert_eq!((exit.class, exit.reason, exit.forced, exit.recoverable),
            (ExitClass::StoppedUnverified, Some("force_outcome_unconfirmed"), false, false));
    }

    #[test]
    fn a_confirmed_force_or_scuttle_is_stopping_until_the_run_exits_and_is_never_withdrawn() {
        let run = recorded(7, Origin::Spawned);
        for scuttle in [false, true] {
            let confirmed = StopRecord { forced: Some("2026-11-18T23:31:59Z".into()), scuttle, ..StopRecord::new("stop-1".into(), "2026-11-18T23:31:58Z".into()) };
            for control_window in [true, false] {
                let mut seen = server(7);
                seen.control_window = control_window;
                let living = reckon(&ledger(Some(run.clone()), Some(confirmed.clone())), &world(vec![seen], Some(READY)));
                assert_eq!((living.verdict, living.change), (Verdict::Stopping, Change::None), "scuttle {scuttle}, window {control_window}");
            }
        }
    }

    #[test]
    fn stalled_reports_what_the_run_was_doing_and_asks_nothing_more() {
        let run = Some(recorded(7, Origin::Adopted));
        let still = World { stalled: true, ..world(vec![server(7)], Some(READY)) };
        let running = reckon(&ledger(run.clone(), None), &still);
        assert_eq!(running.verdict, Verdict::Stalled(Box::new(Verdict::Running)));
        assert_eq!((running.verdict.activity(), running.verdict.beneath()), ("running", &Verdict::Running));
        let mut windowless = server(7);
        windowless.control_window = false;
        let stopping = reckon(&ledger(run.clone(), Some(stop(false))), &World { sightings: vec![windowless.clone()], ..still.clone() });
        assert_eq!(stopping.verdict, Verdict::Stalled(Box::new(Verdict::Stopping)));
        assert_eq!(stopping.change, Change::AcknowledgeStop(Acknowledgement::WindowGone), "the window's going is still recorded");
        let hung = reckon(&ledger(run, None), &World { sightings: vec![windowless], ..still });
        assert_eq!(hung.verdict.activity(), "alive_no_control_window");
        // A run that has exited isn't Stalled, whatever the last readings said.
        let gone = reckon(&ledger(Some(recorded(7, Origin::Adopted)), None), &World { stalled: true, ..world(vec![], Some(CLOSED)) });
        assert_eq!(gone.verdict, Verdict::Stopped);
    }

    #[test]
    fn table_3_and_watched_exits_without_a_recorded_stop() {
        let adopted = recorded(7, Origin::Adopted);
        let class = |said, wal, code| {
            let exit = classify_exit(&adopted, None, said, wal, code);
            (exit.class, exit.reason)
        };
        let (clean, dirty) = (Some(false), Some(true));
        assert_eq!(class(Some(CLOSED), clean, None), (ExitClass::StoppedOutsideMosaic, None));
        assert_eq!(class(Some(CLOSED), dirty, None), (ExitClass::StoppedUnverified, Some("wal_left_behind")));
        assert_eq!(class(Some(CLOSED), None, None), (ExitClass::StoppedUnverified, Some("world_in_use")));
        assert_eq!(class(Some(READY), clean, None), (ExitClass::Crashed, None));
        assert_eq!(class(None, clean, None), (ExitClass::StoppedUnverified, Some("log_missing")));
        // Watched: a non-zero code is a crash even after a clean log, a dirty world or no log.
        let crashed = (ExitClass::Crashed, Some("exit_code_nonzero"));
        assert_eq!(class(Some(CLOSED), clean, Some(1)), crashed);
        assert_eq!(class(Some(CLOSED), dirty, Some(1)), crashed);
        assert_eq!(class(None, clean, Some(1)), crashed);
        assert_eq!(class(Some(CLOSED), clean, Some(0)), (ExitClass::StoppedOutsideMosaic, None));
        assert_eq!(class(Some(CLOSED), clean, Some(777_003)), (ExitClass::StoppedOutsideMosaic, None));
        assert_eq!(class(Some(READY), clean, Some(777_003)), (ExitClass::Crashed, None), "777003, but no close");
        assert_eq!(class(Some(READY), clean, Some(0)), (ExitClass::Crashed, None), "code 0, but no close");
    }

    #[test]
    fn a_recorded_stop_is_never_crashed_and_a_force_is_always_unverified() {
        let adopted = recorded(7, Origin::Adopted);
        let class = |stop: &StopRecord, said, wal, code| {
            let exit = classify_exit(&adopted, Some(stop), said, wal, code);
            (exit.class, exit.reason, exit.died())
        };
        let (clean, dirty) = (Some(false), Some(true));
        let asked = stop(true);
        // The clean sequence: proposed verified, pending the assay.
        assert_eq!(class(&asked, Some(CLOSED), clean, None), (ExitClass::StoppedByMosaic, None, false));
        assert_eq!(class(&asked, Some(CLOSED), clean, Some(0)), (ExitClass::StoppedByMosaic, None, false));
        // 777003 is the code a clean stop has ended with since 2026-12-12: clean with the rest of
        // the sequence, and nothing without it.
        assert_eq!(class(&asked, Some(CLOSED), clean, Some(777_003)), (ExitClass::StoppedByMosaic, None, false));
        assert_eq!(class(&asked, Some(CLOSED), dirty, Some(777_003)), (ExitClass::StoppedUnverified, Some("wal_left_behind"), false));
        assert_eq!(class(&asked, Some(READY), clean, Some(777_003)), (ExitClass::StoppedUnverified, Some("exit_unclean"), true));
        assert_eq!(class(&asked, Some(CLOSED), clean, Some(777_004)), (ExitClass::StoppedUnverified, Some("exit_code_nonzero"), true), "no other code");
        // It died on the way out: unverified, and a crash record is due.
        let unverified = ExitClass::StoppedUnverified;
        assert_eq!(class(&asked, Some(READY), clean, None), (unverified, Some("exit_unclean"), true));
        assert_eq!(class(&asked, Some(CLOSED), clean, Some(0xC000_0005)), (unverified, Some("exit_code_nonzero"), true));
        assert_eq!(class(&asked, None, clean, Some(1)), (unverified, Some("exit_code_nonzero"), true));
        // The rest of table 3 is as without a stop.
        assert_eq!(class(&asked, Some(CLOSED), dirty, None), (unverified, Some("wal_left_behind"), false));
        assert_eq!(class(&asked, Some(CLOSED), None, None), (unverified, Some("world_in_use"), false));
        assert_eq!(class(&asked, None, clean, None), (unverified, Some("log_missing"), false));
        // A force ends unverified whatever the log, the world or the code say, and no crash
        // record is due: the user ended it.
        for (said, wal, code) in [(Some(CLOSED), clean, Some(0)), (Some(READY), dirty, Some(1)), (None, None, None)] {
            assert_eq!(class(&forced(), said, wal, code), (unverified, Some("forced"), false));
            let scuttled = StopRecord { scuttle: true, ..forced() };
            assert_eq!(class(&scuttled, said, wal, code), (unverified, Some(SCUTTLED), false));
        }
    }

    #[test]
    fn only_a_crashed_run_mosaic_spawned_may_be_recovered() {
        let (adopted, spawned) = (recorded(7, Origin::Adopted), recorded(7, Origin::Spawned));
        let clean = Some(false);
        assert!(!classify_exit(&adopted, None, Some(READY), clean, None).recoverable);
        assert!(classify_exit(&spawned, None, Some(READY), clean, None).recoverable);
        assert!(!classify_exit(&spawned, None, Some(CLOSED), clean, None).recoverable, "a clean stop outside Mosaic");
        assert!(!classify_exit(&spawned, Some(&stop(true)), Some(READY), clean, None).recoverable, "died during a stop");
        assert!(!classify_exit(&spawned, Some(&forced()), Some(READY), clean, None).recoverable);
    }

    #[test]
    fn verify_keeps_a_clean_stop_only_on_a_sound_assay() {
        let proposed = classify_exit(&recorded(7, Origin::Adopted), Some(&stop(true)), Some(CLOSED), Some(false), Some(0));
        assert_eq!(verify(proposed, &Assay::Sound), proposed);
        for (assay, reason) in [
            (Assay::Failed(vec!["*** in database main ***".into()]), "integrity_failed"),
            (Assay::Unreadable("disk".into()), "integrity_unreadable"),
            (Assay::WorldInUse, "world_in_use"),
        ] {
            let verified = verify(proposed, &assay);
            assert_eq!((verified.class, verified.reason), (ExitClass::StoppedUnverified, Some(reason)));
        }
        // Nothing else is touched by the assay.
        let outside = classify_exit(&recorded(7, Origin::Adopted), None, Some(CLOSED), Some(false), None);
        assert_eq!(verify(outside, &Assay::WorldInUse), outside);
    }

    #[test]
    fn a_wal_held_open_by_a_newer_run_is_not_counted_against_the_old_one() {
        let adopted = ledger(Some(recorded(7, Origin::Adopted)), None);
        let mut newer = server(9);
        newer.created += 50;
        let busy = World { sightings: vec![newer.clone()], said: Some(CLOSED), wal: None, ..World::default() };
        let reckoned = reckon(&adopted, &busy);
        assert_eq!(reckoned.verdict, Verdict::Foreign(newer));
        let exit = reckoned.exit.map(|exit| (exit.class, exit.reason));
        assert_eq!(exit, Some((ExitClass::StoppedUnverified, Some("world_in_use"))));
    }
}
