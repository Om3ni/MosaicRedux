//! Reckoning: fixing the install's state from what the ledger says and what the world shows,
//! the way a navigator fixes a position from known facts (`conan-recovery.md` §3, tables
//! 1–3). Pure: every fact arrives as an argument, so each row of the contract is tested
//! without a server. The ledger is intent, never evidence: where it and the world disagree,
//! the world wins and the disagreement is the result.

use crate::census::Role;
use crate::ledger::{Origin, Read as LedgerRead, RecordedRun, StopRecord};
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
    /// `game_0.db-wal` or `-shm` exists. It marks an unclean exit only while no server runs:
    /// a running server holds them open (`docs/evidence/conan-run-identity.md` finding 7).
    pub wal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Unknown(Unknown),
    Stopped,
    /// A server (or a lone stub) runs from the install that the manager didn't start or
    /// can't verify. Reported, never touched without a decision (lifecycle §7).
    Foreign(Sighting),
    Starting,
    Running,
    Stopping,
}

/// Why the state can't be said. Each is a reason code the snapshot carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unknown {
    /// The manager hasn't observed yet, or is still reading the run's log back.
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
    /// D4: a stop is recorded but its window is still there. Re-posting belongs to the stop
    /// (slice 3.1); until then the state is not claimed.
    StopDeliveryUnconfirmed,
    /// A fact the state rests on (the process list, a window, a port, the run's log)
    /// couldn't be read.
    FactsUnreadable,
    /// The world changed what the ledger must say, and the ledger can't be written. The
    /// manager doesn't claim a state its own record doesn't hold (§1.3, record after proof).
    LedgerUnwritable,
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
            Unknown::StopDeliveryUnconfirmed => "stop_delivery_unconfirmed",
            Unknown::FactsUnreadable => "facts_unreadable",
            Unknown::LedgerUnwritable => "ledger_unwritable",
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
    /// Mosaic's own recorded stop completed cleanly. Verified only once `integrity_check` on
    /// a copy passes, which the stop (slice 3.1) runs; until then, unverified.
    StoppedByMosaic,
    /// It stopped, but a fact contradicts or is missing (`reason` says which).
    StoppedUnverified,
    /// It exited without the clean sequence.
    Crashed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exit {
    pub class: ExitClass,
    pub reason: Option<&'static str>,
    /// Watched exits only (§2.6): after a manager restart the code is gone.
    pub exit_code: Option<u32>,
    /// Crash recovery may apply: only to a run Mosaic spawned (table 3).
    pub recoverable: bool,
    /// The facts the class was drawn from, for the record (`conan-recovery.md` §4.10).
    pub stop_requested: bool,
    /// `Log file closed` after the binding; None when the run's log wasn't found.
    pub log_closed: Option<bool>,
    /// `-wal`/`-shm` beside the world; None when another server holds it open.
    pub world_files_left: Option<bool>,
}

/// What the reckoning asks of the ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    None,
    /// The recorded run is gone and classified; forget it and its stop.
    ClearRun,
    /// A recorded stop's window has gone: the stop was delivered.
    AcknowledgeStop,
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
    let Some(run) = &ledger.run else {
        return Reckoning::just(unrecorded(world));
    };
    let matched = world.sightings.iter().find(|seen| matches(run, seen));
    if let Some(seen) = matched {
        return living(run, ledger.stop.as_ref(), seen, world.said);
    }
    if world.blind.contains(&run.pid) {
        return Reckoning::just(Verdict::Unknown(Unknown::ProcessInaccessible));
    }
    // The recorded run exited while nobody watched: classify it from its log and files,
    // then reckon the world without it (a different server is Foreign, never adopted). While
    // another server runs it has the world open, so whether this run left a -wal can't be
    // known.
    let another_runs = world.sightings.iter().any(|seen| seen.role == Role::Server);
    let wal = (!another_runs).then_some(world.wal);
    let exit = classify_exit(run, ledger.stop.is_some(), world.said, wal, None);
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

/// Table 2: a matched, living run. Identity is not readiness.
fn living(run: &RecordedRun, stop: Option<&StopRecord>, seen: &Sighting, said: Option<Said>) -> Reckoning {
    match (stop, seen.control_window) {
        (Some(_), true) => Reckoning::just(Verdict::Unknown(Unknown::StopDeliveryUnconfirmed)),
        (Some(stop), false) => Reckoning {
            verdict: Verdict::Stopping,
            exit: None,
            change: if stop.acknowledged { Change::None } else { Change::AcknowledgeStop },
        },
        (None, false) => Reckoning::just(Verdict::Unknown(Unknown::AliveNoControlWindow)),
        (None, true) => {
            let ready = said.is_some_and(|said| owns(seen, said.game_port) && owns(seen, said.query_port));
            Reckoning::just(match (ready, run.origin, said) {
                (true, ..) => Verdict::Running,
                (false, Origin::Spawned, _) => Verdict::Starting,
                (false, Origin::Adopted, None) => Verdict::Unknown(Unknown::LogMissing),
                (false, Origin::Adopted, Some(_)) => Verdict::Unknown(Unknown::AliveNotReady),
            })
        }
    }
}

fn owns(seen: &Sighting, port: Option<u16>) -> bool {
    port.is_some_and(|port| seen.udp_ports.contains(&port))
}

/// Table 3 (an exit nobody watched: `exit_code` None), or automation §4.1 with its D11
/// amendment (a watched exit): a non-zero exit code is a crash, whatever the log and the
/// world say. `wal` is None when it can't be known (another server has the world open). A
/// clean log alone is then not the full clean sequence, and the stop stays unverified.
pub fn classify_exit(run: &RecordedRun, stop_requested: bool, said: Option<Said>, wal: Option<bool>, exit_code: Option<u32>) -> Exit {
    let exit = |class, reason| Exit {
        class,
        reason,
        exit_code,
        recoverable: run.origin == Origin::Spawned,
        stop_requested,
        log_closed: said.map(|said| said.closed),
        world_files_left: wal,
    };
    if exit_code.is_some_and(|code| code != 0) {
        return exit(ExitClass::Crashed, Some("exit_code_nonzero"));
    }
    let Some(said) = said else {
        return exit(ExitClass::StoppedUnverified, Some("log_missing"));
    };
    match (said.closed, wal) {
        (false, _) => exit(ExitClass::Crashed, None),
        (true, None) => exit(ExitClass::StoppedUnverified, Some("world_in_use")),
        (true, Some(true)) => exit(ExitClass::StoppedUnverified, Some("wal_left_behind")),
        (true, Some(false)) if stop_requested => exit(ExitClass::StoppedByMosaic, Some("integrity_not_checked")),
        (true, Some(false)) => exit(ExitClass::StoppedOutsideMosaic, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::Ledger;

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
        LedgerRead::Fine(Ledger { run, stop, ..Ledger::new(r"C:\Conan".into()) })
    }

    fn stop(acknowledged: bool) -> StopRecord {
        StopRecord { op_id: "op-1".into(), requested_at: "2026-10-25T00:00:00Z".into(), acknowledged }
    }

    const READY: Said = Said { game_port: Some(7777), query_port: Some(27015), closed: false };
    const CLOSED: Said = Said { game_port: Some(7777), query_port: Some(27015), closed: true };

    fn world(sightings: Vec<Sighting>, said: Option<Said>) -> World {
        World { sightings, said, ..World::default() }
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
        assert_eq!((stopping.verdict, stopping.change), (Verdict::Stopping, Change::AcknowledgeStop));
        let acknowledged = reckon(&ledger(Some(recorded(7, Origin::Adopted)), Some(stop(true))), &world(vec![windowless], Some(READY)));
        assert_eq!((acknowledged.verdict, acknowledged.change), (Verdict::Stopping, Change::None));
        let undelivered = reckon(&ledger(Some(recorded(7, Origin::Adopted)), Some(stop(false))), &world(vec![server(7)], Some(READY)));
        assert_eq!(undelivered.verdict, Verdict::Unknown(Unknown::StopDeliveryUnconfirmed));
    }

    #[test]
    fn table_3_and_watched_exits() {
        let adopted = recorded(7, Origin::Adopted);
        let spawned = recorded(7, Origin::Spawned);
        let class = |run: &RecordedRun, stop, said, wal, code| {
            let exit = classify_exit(run, stop, said, wal, code);
            (exit.class, exit.reason)
        };
        let (clean, dirty) = (Some(false), Some(true));
        assert_eq!(class(&adopted, false, Some(CLOSED), clean, None), (ExitClass::StoppedOutsideMosaic, None));
        assert_eq!(class(&adopted, false, Some(CLOSED), dirty, None), (ExitClass::StoppedUnverified, Some("wal_left_behind")));
        assert_eq!(class(&adopted, false, Some(CLOSED), None, None), (ExitClass::StoppedUnverified, Some("world_in_use")));
        assert_eq!(class(&adopted, false, Some(READY), clean, None), (ExitClass::Crashed, None));
        assert_eq!(class(&adopted, false, None, clean, None), (ExitClass::StoppedUnverified, Some("log_missing")));
        assert_eq!(class(&adopted, true, Some(CLOSED), clean, None), (ExitClass::StoppedByMosaic, Some("integrity_not_checked")));
        // Watched: a non-zero code is a crash even after a clean log, a dirty world or no log.
        let crashed = (ExitClass::Crashed, Some("exit_code_nonzero"));
        assert_eq!(class(&adopted, false, Some(CLOSED), clean, Some(1)), crashed);
        assert_eq!(class(&adopted, true, Some(CLOSED), clean, Some(0xC000_0005)), crashed);
        assert_eq!(class(&adopted, false, Some(CLOSED), dirty, Some(1)), crashed);
        assert_eq!(class(&adopted, false, None, clean, Some(1)), crashed);
        assert_eq!(class(&adopted, false, Some(CLOSED), clean, Some(0)), (ExitClass::StoppedOutsideMosaic, None));
        assert_eq!(class(&adopted, false, Some(READY), clean, Some(0)), (ExitClass::Crashed, None), "code 0, but no close");
        // Only a run Mosaic spawned may be recovered after a crash.
        assert!(!classify_exit(&adopted, false, Some(READY), clean, None).recoverable);
        assert!(classify_exit(&spawned, false, Some(READY), clean, None).recoverable);
    }

    #[test]
    fn a_wal_held_open_by_a_newer_run_is_not_counted_against_the_old_one() {
        let adopted = ledger(Some(recorded(7, Origin::Adopted)), None);
        let mut newer = server(9);
        newer.created += 50;
        let busy = World { sightings: vec![newer.clone()], said: Some(CLOSED), wal: true, ..World::default() };
        let reckoned = reckon(&adopted, &busy);
        assert_eq!(reckoned.verdict, Verdict::Foreign(newer));
        let exit = reckoned.exit.map(|exit| (exit.class, exit.reason));
        assert_eq!(exit, Some((ExitClass::StoppedUnverified, Some("world_in_use"))));
    }
}
