//! The overwatch: the one owner of the install's state. At start it reckons the state from
//! the ledger and the world (`conan-recovery.md` §3); from then on it keeps the state true. It
//! watches the run it knows (its process handle, control window, ports and log) and re-takes
//! the census while it knows of none. It carries out the commands that change the record
//! (Adopt, Discard, Adopt-ledger), publishes every change as a snapshot, and journals every
//! decision with its reason.
//!
//! It runs on its own thread, the watchkeeper, because every observation is a blocking
//! Windows call. Its one clock is how often it looks (`TICK`). No transition is triggered by
//! time: each comes from a process fact, a window, a port or a log line (`CLAUDE.md` §2).

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::thread::JoinHandle;
use std::time::Duration;

use mosaic_core::conduit::Error as WireError;
use serde_json::json;
use tokio::sync::oneshot;

use crate::bulletin::Bulletin;
use crate::calendar::Ticks;
use crate::census::{self, Resident, Role};
use crate::error::{Code, Error, Result};
use crate::identity::{self, CreationTime, ProcessIdentity, Recheck};
use crate::inquest::{self, Inquiry, LastSeen};
use crate::install::{CONTROL_WINDOW_CLASS, Install};
use crate::journal::Journal;
use crate::ledger::{self, ExitRecord, Ledger, Origin, Read as LedgerRead, RecordedRun};
use crate::memoir::Memoir;
use crate::os::endpoint::{self, Protocol};
use crate::os::process::Process;
use crate::os::window;
use crate::protocol::{
    AdoptLedgerParams, AdoptParams, Adopted, Can, Discarded, ExitFacts, LedgerAdopted, LedgerFacts, LedgerStatus,
    OrphanFacts, Permission, ServerFacts, State, code,
};
use crate::quarters::{Orphan, Quarters};
use crate::reckoning::{self, Change, Exit, ExitClass, Reckoning, Sighting, Unknown, Verdict, World};
use crate::run_log::{self, Heard, Said, Tail};

/// How often the watchkeeper looks when nothing asks it to.
pub const TICK: Duration = Duration::from_secs(1);
/// Orders waiting for the watchkeeper; one more is refused, never queued without bound.
const ORDER_QUEUE: usize = 16;

/// A command for the watchkeeper, with where its answer goes.
enum Order {
    Adopt(AdoptParams, Reply<Adopted>),
    DiscardLedger(Reply<Discarded>),
    AdoptLedger(AdoptLedgerParams, Reply<LedgerAdopted>),
    /// Wakes it to see the stop flag.
    Wake,
}

type Reply<T> = oneshot::Sender<std::result::Result<T, WireError>>;

/// How the switchboard hands commands to the watchkeeper.
#[derive(Clone)]
pub struct Orders {
    sender: SyncSender<Order>,
}

impl Orders {
    /// Orders that reach no overwatch: every command is refused as `overwatch_unavailable`.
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

    async fn ask<T>(&self, order: impl FnOnce(Reply<T>) -> Order) -> std::result::Result<T, WireError> {
        let (reply, answer) = oneshot::channel();
        self.sender.try_send(order(reply)).map_err(|error| {
            let why = match error {
                TrySendError::Full(_) => "its order queue is full",
                TrySendError::Disconnected(_) => "it has stopped",
            };
            WireError::new(code::OVERWATCH_UNAVAILABLE, format!("The manager can't take the order: {why}"))
        })?;
        answer.await.map_err(|_| {
            WireError::new(code::OVERWATCH_UNAVAILABLE, "The manager stopped before answering")
        })?
    }
}

/// The running overwatch: its orders, and how to stop it.
pub struct Overwatch {
    orders: Orders,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Overwatch {
    /// Reads (or, in a fresh data folder, starts) the ledger, then reckons and keeps watch on
    /// its own thread, publishing to `bulletin`.
    pub fn start(install: Install, quarters: Quarters, memoir: Memoir, bulletin: Bulletin) -> Result<Overwatch> {
        let mut journal = Journal::open(&quarters)?;
        let named = install.root().display().to_string();
        let mut read = ledger::read(quarters.dir(), &named);
        if quarters.fresh() && read == LedgerRead::Missing {
            let first = Ledger::new(named.clone());
            ledger::write(quarters.dir(), &first)?;
            read = LedgerRead::Fine(first);
            let created = journal.record("ledger_created", json!({"install": named}));
            if let Err(error) = created {
                memoir.note(format!("overwatch: {error}"));
            }
        }
        let (sender, receiver) = sync_channel(ORDER_QUEUE);
        let stop = Arc::new(AtomicBool::new(false));
        let keeper = Watchkeeper::new(install, quarters, memoir, journal, read, bulletin);
        let flag = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("watchkeeper".into())
            .spawn(move || keeper.keep_watch(receiver, flag))
            .map_err(|error| Error::new(Code::OsCall, format!("Can't start the overwatch: {error}")).with_os_error(&error))?;
        Ok(Overwatch { orders: Orders { sender }, stop, thread: Some(thread) })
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

struct Watchkeeper {
    install: Install,
    quarters: Quarters,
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
}

impl Watchkeeper {
    fn new(install: Install, quarters: Quarters, memoir: Memoir, journal: Journal, ledger: LedgerRead, bulletin: Bulletin) -> Watchkeeper {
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
            orphans: Vec::new(),
            orphan_problems: Vec::new(),
            journal_failure: None,
            inquest_failure: None,
            ledger_failure: None,
            unread: None,
            journaled: None,
            since: Ticks::now(),
        };
        keeper.refresh_orphans();
        keeper
    }

    fn keep_watch(mut self, orders: Receiver<Order>, stop: Arc<AtomicBool>) {
        self.memoir.note(format!("overwatch: reckoning {}", self.install.root().display()));
        self.observe();
        while !stop.load(Ordering::SeqCst) {
            match orders.recv_timeout(TICK) {
                Ok(order) => self.obey(order),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if !stop.load(Ordering::SeqCst) {
                self.observe();
            }
        }
        self.memoir.note("overwatch: stopped watching");
    }

    // ---- observing -------------------------------------------------------------------

    fn observe(&mut self) {
        let mut reckoning = match self.look() {
            Ok(reckoning) => {
                if self.unread.take().is_some() {
                    self.memoir.note("overwatch: every fact reads again");
                }
                reckoning
            }
            Err(error) => {
                let text = error.to_string();
                if self.unread.as_deref() != Some(text.as_str()) {
                    self.memoir.note(format!("overwatch: a fact couldn't be read: {text}"));
                }
                self.unread = Some(text);
                Reckoning::just(Verdict::Unknown(Unknown::FactsUnreadable))
            }
        };
        if let Err(error) = self.apply(&reckoning) {
            reckoning = self.unwritable(error);
        }
        self.verdict = reckoning.verdict;
        self.publish();
    }

    /// One look at the world. A watched run is sampled alone; otherwise the census is taken.
    /// A fact that can't be read is an error, never a "no": the record stays as it is, and a
    /// later look tries again.
    fn look(&mut self) -> Result<Reckoning> {
        if let Some(watched) = &mut self.watched {
            if !watched.process.has_exited()? {
                watched.sighting = sight(&watched.process, watched.sighting.clone())?;
                self.sightings = vec![watched.sighting.clone()];
                let run = watched.run.clone();
                if !self.hear(&run)? {
                    return Ok(reading_back());
                }
                let world = World { sightings: self.sightings.clone(), blind: Vec::new(), said: self.said, wal: false };
                return Ok(reckoning::reckon(&self.ledger, &world));
            }
            // It exited while watched: the exit code is ours to read (§2.6). The handle is
            // held until the exit is recorded, so a fact that can't be read yet is read on a
            // later look, and the code is never lost.
            let code = watched.process.exit_code()?;
            let seen = LastSeen::take(&watched.sighting, &watched.process);
            let run = watched.run.clone();
            if !self.hear(&run)? {
                return Ok(reading_back());
            }
            let stop = matches!(&self.ledger, LedgerRead::Fine(ledger) if ledger.stop.is_some());
            let exit = reckoning::classify_exit(&run, stop, self.said, Some(wal_present(&self.install)?), Some(code));
            if let Err(error) = self.end_run(&run, exit, "run_exited", Some(seen)) {
                return Ok(self.unwritable(error));
            }
            self.watched = None;
        }
        let census = census::take(&self.install)?;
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
        match &recorded {
            Some(run) => {
                // Held from its first sighting, so its exit code is ours even if its log
                // can't be read yet.
                if let Some((sighting, resident)) = residents.into_iter().find(|(sighting, _)| reckoning::matches(run, sighting)) {
                    self.memoir.note(format!("overwatch: watching run {} by its handle", run.pid));
                    self.watched = Some(Watched { run: run.clone(), process: resident.handle, sighting });
                }
                if !self.hear(run)? {
                    return Ok(reading_back());
                }
            }
            None => self.said = None,
        }
        self.wal = wal_present(&self.install)?;
        let world = World { sightings: self.sightings.clone(), blind, said: self.said, wal: self.wal };
        Ok(reckoning::reckon(&self.ledger, &world))
    }

    /// Reads the recorded run's log on, into `said` (None: no file carries its stamp). False
    /// while a long log is still being read back, when nothing may be concluded from it.
    fn hear(&mut self, run: &RecordedRun) -> Result<bool> {
        let Some(stamp) = &run.log_open_stamp else {
            self.said = None;
            return Ok(true);
        };
        if self.tail.as_ref().is_none_or(|tail| tail.stamp() != stamp) {
            self.tail = Tail::find(&self.install, stamp, run.log_offset.unwrap_or(0))?;
        }
        let Some(tail) = &mut self.tail else {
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

    fn apply(&mut self, reckoning: &Reckoning) -> Result<()> {
        match reckoning.change {
            Change::None => {}
            Change::ClearRun => {
                let run = match &self.ledger {
                    LedgerRead::Fine(Ledger { run: Some(run), .. }) => run.clone(),
                    _ => return Ok(()),
                };
                if let Some(exit) = reckoning.exit {
                    self.end_run(&run, exit, "run_exited_unwatched", None)?;
                }
            }
            Change::AcknowledgeStop => {
                let LedgerRead::Fine(ledger) = &self.ledger else { return Ok(()) };
                let mut next = ledger.clone();
                if let Some(stop) = &mut next.stop {
                    stop.acknowledged = true;
                    let op_id = stop.op_id.clone();
                    self.keep(next)?;
                    self.record("stop_acknowledged", json!({"op_id": op_id, "fact": "control window gone"}));
                }
            }
        }
        Ok(())
    }

    /// Classifies the end of the recorded run and forgets it, recording how it ended in the
    /// same write: a crash's record first, then the ledger, then the journal, so neither the
    /// journal nor the snapshot ever holds what the ledger doesn't.
    fn end_run(&mut self, run: &RecordedRun, exit: Exit, event: &str, last_seen: Option<LastSeen>) -> Result<()> {
        let crash_record = if exit.class == ExitClass::Crashed { self.hold_inquest(run, &exit, last_seen) } else { None };
        let record = ExitRecord {
            class: exit.class,
            reason: exit.reason.map(str::to_string),
            pid: run.pid,
            created: run.created,
            exit_code: exit.exit_code,
            recoverable: exit.recoverable,
            observed: Ticks::now().0,
            crash_record,
        };
        let facts = ExitFacts::from(&record);
        if let LedgerRead::Fine(ledger) = &self.ledger {
            self.keep(Ledger { run: None, stop: None, last_exit: Some(Box::new(record)), ..ledger.clone() })?;
        }
        let why = exit.reason.map(|reason| format!(" ({reason})")).unwrap_or_default();
        self.memoir.note(format!("overwatch: run {} ended: {:?}{why}", run.pid, exit.class));
        self.record(event, json!(&facts));
        Ok(())
    }

    /// Writes the crash record (`conan-recovery.md` §4.10). One that can't be written is
    /// reported, never a reason to leave the exit unclassified: the server is gone either way.
    fn hold_inquest(&mut self, run: &RecordedRun, exit: &Exit, last_seen: Option<LastSeen>) -> Option<String> {
        let tail = self.tail.as_ref().filter(|tail| run.log_open_stamp.as_deref() == Some(tail.stamp()));
        match inquest::record(&self.quarters, Inquiry { run, exit, tail, last_seen }) {
            Ok(recorded) => {
                for problem in recorded.problems {
                    self.memoir.note(format!("overwatch: pruning crash records: {problem}"));
                }
                for pruned in recorded.pruned {
                    self.record("crash_record_pruned", json!({"record": pruned.display().to_string()}));
                }
                Some(recorded.path.display().to_string())
            }
            Err(error) => {
                self.memoir.note(format!("overwatch: can't write run {}'s crash record: {error}", run.pid));
                self.inquest_failure.get_or_insert_with(|| error.to_string());
                None
            }
        }
    }

    /// Writes the ledger, then holds it as the current one: memory never runs ahead of the
    /// disk (`conan-recovery.md` §1.3). A failed write changes neither and is the caller's.
    fn keep(&mut self, next: Ledger) -> Result<()> {
        ledger::write(self.quarters.dir(), &next)?;
        self.ledger = LedgerRead::Fine(next);
        if self.ledger_failure.take().is_some() {
            self.memoir.note("overwatch: the ledger is written again");
        }
        Ok(())
    }

    /// A change the world asked of the ledger couldn't be written. Memory still matches the
    /// disk, so the next look reckons again and retries the write; until one lands, the
    /// state isn't claimed and the failure is in the snapshot.
    fn unwritable(&mut self, error: Error) -> Reckoning {
        let text = error.to_string();
        if self.ledger_failure.as_deref() != Some(text.as_str()) {
            self.memoir.note(format!("overwatch: {text}"));
        }
        self.ledger_failure = Some(text);
        Reckoning::just(Verdict::Unknown(Unknown::LedgerUnwritable))
    }

    fn record(&mut self, event: &str, facts: serde_json::Value) {
        if let Err(error) = self.journal.record(event, facts) {
            self.memoir.note(format!("overwatch: {error}"));
            self.journal_failure.get_or_insert_with(|| error.to_string());
        }
    }

    fn refresh_orphans(&mut self) {
        let (orphans, problems) = self.quarters.orphans();
        for problem in &problems {
            self.memoir.note(format!("overwatch: looking for moved installs: {problem}"));
        }
        self.orphans = orphans;
        self.orphan_problems = problems;
    }

    fn publish(&mut self) {
        let (state, reason) = match &self.verdict {
            Verdict::Unknown(why) => (State::Unknown, Some(why.code())),
            Verdict::Stopped => (State::Stopped, None),
            Verdict::Foreign(_) => (State::Foreign, None),
            Verdict::Starting => (State::Starting, None),
            Verdict::Running => (State::Running, None),
            Verdict::Stopping => (State::Stopping, None),
        };
        if self.journaled != Some((state, reason)) {
            let pid = self.server_facts().map(|server| server.pid);
            self.memoir.note(format!("overwatch: state {state:?}{}", reason.map(|why| format!(" ({why})")).unwrap_or_default()));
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
        let failures = failures.chain(self.inquest_failure.clone()).chain(self.ledger_failure.clone());
        let failures: Vec<String> = failures.collect();
        let unclean_world = self.wal && self.verdict == Verdict::Stopped;
        let last_exit = match &self.ledger {
            LedgerRead::Fine(ledger) => ledger.last_exit.as_deref().map(ExitFacts::from),
            _ => None,
        };
        self.bulletin.revise(|snapshot| {
            snapshot.state = state;
            snapshot.reason = reason.map(str::to_string);
            snapshot.since = since;
            snapshot.server = server;
            snapshot.last_exit = last_exit;
            snapshot.unclean_world = unclean_world;
            snapshot.ledger = ledger;
            snapshot.orphans = orphans;
            snapshot.orphan_problems = orphan_problems;
            snapshot.record_failures = failures;
            snapshot.can = can;
        });
    }

    fn server_facts(&self) -> Option<ServerFacts> {
        let (sighting, origin, said) = match (&self.verdict, &self.watched) {
            (Verdict::Foreign(sighting), _) => (sighting, None, None),
            (_, Some(watched)) => (&watched.sighting, Some(watched.run.origin), self.said),
            _ => return None,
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

    fn may_adopt_ledger(&self) -> std::result::Result<(), &'static str> {
        if ledger_fine(&self.ledger)?.run.is_some() {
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
            Order::Wake => {}
        }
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
        self.memoir.note(format!("overwatch: adopted run {} (log {})", sighting.pid, log_path.as_deref().unwrap_or("not found")));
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
        self.memoir.note(format!("overwatch: ledger discarded (kept as {})", set_aside.as_deref().unwrap_or("nothing to keep")));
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
        let next = Ledger { run: old.run, stop: old.stop, last_exit, ..current.clone() };
        self.keep(next).map_err(|error| error.wire().clone())?;
        let retired_as = match self.quarters.retire(&dir) {
            Ok(path) => Some(path.display().to_string()),
            Err(error) => {
                self.memoir.note(format!("overwatch: adopted {}'s ledger but couldn't set its folder aside: {error}", orphan.id));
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

/// The verdict while a long log is still being read back: the manager hasn't finished looking.
fn reading_back() -> Reckoning {
    Reckoning::just(Verdict::Unknown(Unknown::Reconciling))
}

/// `game_0.db-wal` or `-shm` beside the world. A check that can't be made is an error,
/// never a "no" (`CLAUDE.md` §4).
fn wal_present(install: &Install) -> Result<bool> {
    let world = install.world();
    for suffix in ["-wal", "-shm"] {
        let mut name = world.as_os_str().to_owned();
        name.push(suffix);
        match fs::metadata(PathBuf::from(&name)) {
            Ok(_) => return Ok(true),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                return Err(Error::new(Code::OsCall, format!("Can't check {}: {error}", PathBuf::from(name).display()))
                    .with_os_error(&error));
            }
        }
    }
    Ok(false)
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
            (LedgerStatus::Newer, Some(format!("written in format {format}; this manager reads up to {}", ledger::FORMAT)))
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
        _ => "The manager's ledger can't be read, so it won't change it",
    };
    WireError::new(reason, message)
}

fn target_changed(now: &Sighting) -> WireError {
    WireError::new(code::ADOPT_TARGET_CHANGED, "That isn't the server running now; look again before adopting")
        .with("pid", now.pid)
        .with("created", Ticks(now.created))
}
