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
use crate::install::{CONTROL_WINDOW_CLASS, Install};
use crate::journal::Journal;
use crate::ledger::{self, Ledger, Origin, Read as LedgerRead, RecordedRun};
use crate::memoir::Memoir;
use crate::os::endpoint::{self, Protocol};
use crate::os::process::Process;
use crate::os::window;
use crate::protocol::{
    AdoptLedgerParams, AdoptParams, Adopted, Can, Discarded, ExitFacts, LedgerAdopted, LedgerFacts, LedgerStatus,
    OrphanFacts, Permission, ServerFacts, State, code,
};
use crate::quarters::{Orphan, Quarters};
use crate::reckoning::{self, Change, Exit, Reckoning, Sighting, Unknown, Verdict, World};
use crate::run_log::{self, Said, Tail};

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
    tail: Option<Tail>,
}

struct Watchkeeper {
    install: Install,
    quarters: Quarters,
    memoir: Memoir,
    journal: Journal,
    ledger: LedgerRead,
    bulletin: Bulletin,
    watched: Option<Watched>,
    /// The latest verdict and the sightings it rests on, which Adopt checks against.
    verdict: Verdict,
    sightings: Vec<Sighting>,
    said: Option<Said>,
    wal: bool,
    last_exit: Option<ExitFacts>,
    orphans: Vec<Orphan>,
    journal_failure: Option<String>,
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
            verdict: Verdict::Unknown(Unknown::Reconciling),
            sightings: Vec::new(),
            said: None,
            wal: false,
            last_exit: None,
            orphans: Vec::new(),
            journal_failure: None,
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
        let reckoning = match self.look() {
            Ok(reckoning) => reckoning,
            Err(error) => {
                self.memoir.note(format!("overwatch: a fact couldn't be read: {error}"));
                Reckoning { verdict: Verdict::Unknown(Unknown::FactsUnreadable), exit: None, change: Change::None }
            }
        };
        self.apply(&reckoning);
        self.verdict = reckoning.verdict;
        self.publish();
    }

    /// One look at the world. A watched run is sampled alone; otherwise the census is taken.
    fn look(&mut self) -> Result<Reckoning> {
        if let Some(mut watched) = self.watched.take() {
            if !watched.process.has_exited()? {
                watched.sighting = sight(&watched.process, watched.sighting.clone())?;
                self.said = watched.tail.as_mut().and_then(|tail| advance(&self.memoir, tail));
                self.sightings = vec![watched.sighting.clone()];
                let world = World { sightings: self.sightings.clone(), blind: Vec::new(), said: self.said, wal: false };
                self.watched = Some(watched);
                return Ok(reckoning::reckon(&self.ledger, &world));
            }
            // It exited while watched: the exit code is ours to read (§2.6).
            let code = watched.process.exit_code()?;
            let said = watched.tail.as_mut().and_then(|tail| advance(&self.memoir, tail));
            let stop = matches!(&self.ledger, LedgerRead::Fine(ledger) if ledger.stop.is_some());
            let exit = reckoning::classify_exit(&watched.run, stop, said, Some(self.wal_present()?), Some(code));
            self.end_run(&watched.run, exit, "run_exited");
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
        let mut tail = recorded.as_ref().and_then(|run| self.find_tail(run));
        self.said = tail.as_mut().and_then(|tail| advance(&self.memoir, tail));
        self.wal = self.wal_present()?;
        let world = World { sightings: self.sightings.clone(), blind, said: self.said, wal: self.wal };
        let reckoning = reckoning::reckon(&self.ledger, &world);
        if let Some(run) = recorded
            && let Some((sighting, resident)) = residents.into_iter().find(|(sighting, _)| reckoning::matches(&run, sighting))
        {
            self.memoir.note(format!("overwatch: watching run {} by its handle", run.pid));
            self.watched = Some(Watched { run, process: resident.handle, sighting, tail });
        }
        Ok(reckoning)
    }

    fn find_tail(&self, run: &RecordedRun) -> Option<Tail> {
        let stamp = run.log_open_stamp.as_ref()?;
        match run_log::find_by_stamp(&self.install, stamp) {
            Ok(Some(path)) => Some(Tail::new(path, run.log_offset.unwrap_or(0))),
            Ok(None) => None,
            Err(error) => {
                self.memoir.note(format!("overwatch: can't look for run {}'s log: {error}", run.pid));
                None
            }
        }
    }

    /// `game_0.db-wal` or `-shm` beside the world. A check that can't be made is an error,
    /// never a "no" (`CLAUDE.md` §4).
    fn wal_present(&self) -> Result<bool> {
        let world = self.install.world();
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

    fn apply(&mut self, reckoning: &Reckoning) {
        match reckoning.change {
            Change::None => {}
            Change::ClearRun => {
                let run = match &self.ledger {
                    LedgerRead::Fine(Ledger { run: Some(run), .. }) => run.clone(),
                    _ => return,
                };
                if let Some(exit) = reckoning.exit {
                    self.end_run(&run, exit, "run_exited_unwatched");
                }
            }
            Change::AcknowledgeStop => {
                let LedgerRead::Fine(ledger) = &self.ledger else { return };
                let mut next = ledger.clone();
                if let Some(stop) = &mut next.stop {
                    stop.acknowledged = true;
                    let op_id = stop.op_id.clone();
                    self.keep(next);
                    self.record("stop_acknowledged", json!({"op_id": op_id, "fact": "control window gone"}));
                }
            }
        }
    }

    /// Classifies the end of the recorded run and forgets it.
    fn end_run(&mut self, run: &RecordedRun, exit: Exit, event: &str) {
        let facts = ExitFacts {
            class: exit.class,
            reason: exit.reason.map(str::to_string),
            pid: run.pid,
            created: Ticks(run.created).to_string(),
            exit_code: exit.exit_code,
            recoverable: exit.recoverable,
            observed: Ticks::now().to_string(),
        };
        self.memoir.note(format!("overwatch: run {} ended: {:?} ({})", run.pid, exit.class, exit.reason.unwrap_or("clean")));
        self.record(event, json!(&facts));
        self.last_exit = Some(facts);
        if let LedgerRead::Fine(ledger) = &self.ledger {
            self.keep(Ledger { run: None, stop: None, ..ledger.clone() });
        }
    }

    /// Writes the ledger and adopts it as the current one. A failed write is loud, and the
    /// change is kept in memory so the same decision isn't remade each tick; the next start
    /// reckons from the world again, which repeats nothing harmful.
    fn keep(&mut self, next: Ledger) {
        if let Err(error) = ledger::write(self.quarters.dir(), &next) {
            self.memoir.note(format!("overwatch: {error}"));
            self.journal_failure.get_or_insert_with(|| error.to_string());
        }
        self.ledger = LedgerRead::Fine(next);
    }

    fn record(&mut self, event: &str, facts: serde_json::Value) {
        if let Err(error) = self.journal.record(event, facts) {
            self.memoir.note(format!("overwatch: {error}"));
            self.journal_failure.get_or_insert_with(|| error.to_string());
        }
    }

    fn refresh_orphans(&mut self) {
        let (orphans, problems) = self.quarters.orphans();
        for problem in problems {
            self.memoir.note(format!("overwatch: looking for moved installs: {problem}"));
        }
        self.orphans = orphans;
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
        let failures: Vec<String> = self.memoir.failure().into_iter().chain(self.journal_failure.clone()).collect();
        let unclean_world = self.wal && self.verdict == Verdict::Stopped;
        let last_exit = self.last_exit.clone();
        self.bulletin.revise(|snapshot| {
            snapshot.state = state;
            snapshot.reason = reason.map(str::to_string);
            snapshot.since = since;
            snapshot.server = server;
            snapshot.last_exit = last_exit;
            snapshot.unclean_world = unclean_world;
            snapshot.ledger = ledger;
            snapshot.orphans = orphans;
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
            return Err(code::NO_ORPHANS);
        }
        Ok(())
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
            let log = self.find_tail(run).map(|tail| tail.path().display().to_string());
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
            stub_pid: stub.map(|stub| stub.pid),
            stub_created: stub.map(|stub| stub.created),
            log_open_stamp: log.as_ref().map(|(_, stamp)| stamp.clone()),
            log_offset: offset,
            origin: Origin::Adopted,
        };
        let next = Ledger { run: Some(run), ..current };
        // Write before act: the record is the act here. If it can't be written, nothing changed.
        ledger::write(self.quarters.dir(), &next).map_err(|error| error.wire().clone())?;
        self.ledger = LedgerRead::Fine(next);
        let log_path = log.as_ref().map(|(path, _)| path.display().to_string());
        self.memoir.note(format!("overwatch: adopted run {} (log {})", sighting.pid, log_path.as_deref().unwrap_or("not found")));
        self.record("adopted", json!({
            "pid": sighting.pid,
            "created": created,
            "image": sighting.image,
            "stub_pid": stub.map(|stub| stub.pid),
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
        let no_such = || refusal(code::NO_SUCH_ORPHAN).with("id", &params.id);
        let orphan = self.orphans.iter().find(|orphan| orphan.id == params.id).cloned().ok_or_else(no_such)?;
        let dir = self.quarters.sibling(&orphan.id).ok_or_else(no_such)?;
        let old = match ledger::read(&dir, &orphan.install) {
            LedgerRead::Fine(old) => old,
            other => {
                return Err(refusal(code::ORPHAN_LEDGER_UNREADABLE).with("id", &orphan.id).with("found", format!("{other:?}")));
            }
        };
        let LedgerRead::Fine(current) = &self.ledger else { return Err(refusal(code::LEDGER_IN_USE)) };
        let next = Ledger { run: old.run, stop: old.stop, ..current.clone() };
        ledger::write(self.quarters.dir(), &next).map_err(|error| error.wire().clone())?;
        self.ledger = LedgerRead::Fine(next);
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

fn advance(memoir: &Memoir, tail: &mut Tail) -> Option<Said> {
    match tail.advance() {
        Ok(said) => Some(said),
        Err(error) => {
            memoir.note(format!("overwatch: can't read {}: {error}", tail.path().display()));
            None
        }
    }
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
