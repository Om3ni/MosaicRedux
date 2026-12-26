//! The signalman: the Overwatch's one RCON client (`docs/design/conan-rcon.md`, decision 1). A
//! thread of its own holds the connection, so a command never blocks a look; the watchkeeper
//! decides what may be sent, hears what came of it, journals it (decision 30) and keeps the
//! history (decision 4). Nothing here touches the server's lifecycle: a lost or refused RCON
//! changes no state and stops nothing (`CLAUDE.md` §9).

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel};

use mosaic_core::conduit::Error as WireError;
use serde_json::json;

use super::{Order, Reply, Watchkeeper};
use crate::calendar::Ticks;
use crate::protocol::{
    BroadcastParams, Capability, CapabilityFacts, CapabilityStatus, RconCommandParams, RconEntry, RconFacts, RconHistory, RconOutcome, RconReply,
    RconSet, RconStanding, SetRconParams, code,
};
use crate::rcon::{self, Fault, Line, Reach, Switch, Target};
use crate::reckoning::Verdict;

/// Lines kept in the history (decision 4).
const HISTORY: usize = 200;
/// The most of an answer journaled and kept (decision 4).
const MOST_REPLY: usize = 16 * 1024;
/// Wrong passwords in a row that stop all tries (decision 7, the user's three).
const MOST_REFUSALS: u32 = 3;
/// The most of the history sent in one reply, so it fits a conduit message (64 KiB,
/// `mosaic_core::conduit::MAX_MESSAGE_BYTES`) with room for its framing (`TODO.md`, the 64 KiB line).
const MOST_HISTORY_BYTES: usize = 48 * 1024;
/// The longest broadcast: one line a player can read.
const MOST_BROADCAST: usize = 500;

/// What the signalman's thread is asked.
enum Request {
    /// Connect, if not connected for this target.
    Open(Target),
    Send { target: Target, command: String, by: &'static str, reply: Reply<RconReply> },
    /// The server isn't Running: let the connection go.
    Close,
}

/// What the thread says back.
enum Heard {
    Opened,
    Failed(Fault),
    Sent { command: String, by: &'static str, outcome: std::result::Result<String, Fault> },
}

/// The watchkeeper's side of RCON.
pub(super) struct Signalman {
    ask: Sender<Request>,
    heard: Receiver<Heard>,
    standing: RconStanding,
    problem: Option<String>,
    /// Wrong passwords answered in a row, and the password they were for.
    refusals: (u32, Option<String>),
    /// Whether the thread holds, or is opening, a connection for the run that's Running.
    open_for_run: bool,
    /// A line sent and not yet heard back: one at a time (finding 7).
    in_flight: bool,
    /// The server's own `help`, read once a run (the user, 2026-11-23), and whether it's been asked.
    sheet: Vec<crate::protocol::RconSheetEntry>,
    sheet_asked: bool,
    history: VecDeque<RconEntry>,
}

impl Signalman {
    /// Starts the thread. `wake` lets it wake the watchkeeper when it has something to say.
    pub(super) fn start(wake: SyncSender<Order>, seeded: Vec<RconEntry>) -> std::io::Result<Signalman> {
        let (ask, requests) = channel::<Request>();
        let (tell, heard) = channel::<Heard>();
        std::thread::Builder::new().name("signalman".into()).spawn(move || work(&requests, &tell, &wake))?;
        let mut history: VecDeque<RconEntry> = seeded.into_iter().collect();
        while history.len() > HISTORY {
            history.pop_front();
        }
        Ok(Signalman { ask, heard, standing: RconStanding::Waiting, problem: None, refusals: (0, None), open_for_run: false, in_flight: false, sheet: Vec::new(), sheet_asked: false, history })
    }
}

/// A journaled `rcon_command` read back as a history entry; None for one that doesn't read as one.
pub(super) fn entry_of(entry: serde_json::Map<String, serde_json::Value>) -> Option<RconEntry> {
    serde_json::from_value::<RconEntry>(serde_json::Value::Object(entry)).ok().filter(|entry| entry.by != SHEET)
}

/// Who sent the `help` the cheat sheet is read from: journaled as every line is, kept out of the
/// console's history.
const SHEET: &str = "sheet";

/// A message as `broadcast` sends it: trimmed, one line of 1 to `MOST_BROADCAST` bytes.
fn broadcast_line(message: &str) -> Option<&str> {
    let message = message.trim();
    (!message.is_empty() && !message.contains(['\r', '\n']) && message.len() <= MOST_BROADCAST).then_some(message)
}

/// The thread: one connection, one request at a time.
fn work(requests: &Receiver<Request>, tell: &Sender<Heard>, wake: &SyncSender<Order>) {
    let mut line: Option<Line> = None;
    let say = |heard: Heard| {
        let _ = tell.send(heard);
        let _ = wake.try_send(Order::Wake);
    };
    while let Ok(request) = requests.recv() {
        match request {
            Request::Close => line = None,
            Request::Open(target) => match connected(&mut line, &target) {
                Ok(_) => say(Heard::Opened),
                Err(fault) => say(Heard::Failed(fault)),
            },
            Request::Send { target, command, by, reply } => {
                let target_password = target.password.clone();
                let outcome = match connected(&mut line, &target) {
                    Err(fault) => Err(fault),
                    Ok(open) => {
                        let sent = open.send(&command);
                        // A connection whose answer didn't come is never used again: a late answer
                        // would be taken for the next command's (finding 7).
                        if sent.is_err() {
                            line = None;
                        }
                        sent
                    }
                };
                // Heard before answered: by the time the client sends its next line, the watchkeeper
                // hears how this one went first (`hear_signalman`).
                let answer = outcome.clone().map(|reply| {
                    let (reply, cut) = masked(&reply, &[&target_password]);
                    RconReply { reply, cut }
                }).map_err(|fault| wire(&fault));
                say(Heard::Sent { command, by, outcome });
                let _ = reply.send(answer);
            }
        }
    }
}

/// The connection for `target`, opened if there's none for it.
fn connected<'a>(line: &'a mut Option<Line>, target: &Target) -> std::result::Result<&'a mut Line, Fault> {
    if !line.as_ref().is_some_and(|open| open.is_for(target)) {
        *line = None;
        *line = Some(Line::open(target)?);
    }
    line.as_mut().ok_or_else(|| Fault::Unreachable("no connection".into()))
}

fn wire(fault: &Fault) -> WireError {
    match fault {
        Fault::Unreachable(why) => WireError::new(code::RCON_UNREACHABLE, format!("Nothing answered on RCON's port: {why}")),
        Fault::Refused => WireError::new(code::RCON_REFUSED, "The server refused the RCON password"),
        Fault::Lost(why) => WireError::new(code::RCON_LOST, format!("The RCON connection failed after the line was sent, so it may have run: {why}")),
    }
}

fn outcome_of(fault: &Fault) -> RconOutcome {
    match fault {
        Fault::Unreachable(_) => RconOutcome::Unreachable,
        Fault::Refused => RconOutcome::Refused,
        Fault::Lost(_) => RconOutcome::Lost,
    }
}

/// `text` with every secret in `secrets` masked, at most `MOST_REPLY` bytes; whether it was cut.
fn masked(text: &str, secrets: &[&str]) -> (String, bool) {
    let mut shown = text.to_string();
    for secret in secrets.iter().filter(|secret| !secret.is_empty()) {
        shown = shown.replace(secret, "<masked>");
    }
    if shown.len() <= MOST_REPLY {
        return (shown, false);
    }
    let mut end = MOST_REPLY;
    while !shown.is_char_boundary(end) {
        end -= 1;
    }
    shown.truncate(end);
    (shown, true)
}

/// The newest lines that fit `budget` bytes (decision 4), oldest first, and how many older ones
/// were left out.
fn newest_that_fit(history: &VecDeque<RconEntry>, budget: usize) -> RconHistory {
    let mut entries = Vec::new();
    let mut size = 0;
    for entry in history.iter().rev() {
        // Each line's own text, and room for its fields and framing.
        size += entry.reply.len() + entry.command.len() + 128;
        if size > budget {
            break;
        }
        entries.push(entry.clone());
    }
    // invariant: the history holds at most HISTORY (200) lines, so the count fits.
    let older = (history.len() - entries.len()) as u32;
    entries.reverse();
    RconHistory { entries, older }
}

/// A line the console may send: something, on one line, not over the length sent.
fn valid_line(command: &str) -> std::result::Result<&str, WireError> {
    let command = command.trim();
    if command.is_empty() || command.contains(['\r', '\n']) || command.len() > rcon::MOST_BODY {
        return Err(WireError::new(code::RCON_LINE_INVALID, format!("An RCON line is one line of 1 to {} characters", rcon::MOST_BODY)));
    }
    Ok(command)
}

impl Watchkeeper {
    /// Where RCON is, if it may be talked to now: on, readable, the server Running, not locked out.
    fn may_rcon(&self) -> std::result::Result<Target, &'static str> {
        let target = match Target::resolve(&self.install) {
            Ok(Switch::On(target)) => target,
            Ok(Switch::Off { .. } | Switch::Unset) => return Err(code::RCON_OFF),
            Err(_) => return Err(crate::error::Code::SettingsUnreadable.as_str()),
        };
        if !matches!(self.verdict.beneath(), Verdict::Running) || self.watched.is_none() {
            return Err(code::RCON_NOT_RUNNING);
        }
        if self.locked_out(&target) {
            return Err(code::RCON_LOCKED_OUT);
        }
        if self.signalman.in_flight {
            return Err(code::RCON_BUSY);
        }
        Ok(target)
    }

    fn locked_out(&self, target: &Target) -> bool {
        let (refusals, password) = &self.signalman.refusals;
        *refusals >= MOST_REFUSALS && password.as_deref() == Some(target.password.as_str())
    }

    pub(super) fn may_rcon_command(&self) -> std::result::Result<(), &'static str> {
        self.may_rcon().map(|_| ())
    }

    pub(super) fn may_set_rcon(&self) -> std::result::Result<(), &'static str> {
        self.may_set_settings()?;
        if matches!(Target::resolve(&self.install), Ok(Switch::Unset)) {
            return Err(code::RCON_NO_GAME_INI);
        }
        Ok(())
    }

    pub(super) fn rcon_command(&mut self, params: RconCommandParams, reply: Reply<RconReply>) {
        self.hear_signalman();
        let target = match self.may_rcon() {
            Ok(target) => target,
            Err(why) => return drop(reply.send(Err(super::refusal(why)))),
        };
        let command = match valid_line(&params.command) {
            Ok(command) => command.to_string(),
            Err(error) => return drop(reply.send(Err(error))),
        };
        match rcon::reach(&command) {
            Reach::EndsServer => {
                let error = WireError::new(code::RCON_ENDS_SERVER, "That ends or restarts the server outside Mosaic's verified stop. Use Stop or Restart, which wait for the save and check it");
                self.record("rcon_refused_line", json!({"command": masked(&command, &[&target.password]).0, "why": code::RCON_ENDS_SERVER}));
                return drop(reply.send(Err(error)));
            }
            Reach::LiveWorld if !params.confirmed => {
                return drop(reply.send(Err(WireError::new(code::RCON_CONFIRM_LIVE_WORLD, "That acts on the live world, and no snapshot can be taken first. Send it again to confirm"))));
            }
            Reach::LiveWorld | Reach::Plain => {}
        }
        self.send_line(target, command, "console", reply);
    }

    pub(super) fn broadcast(&mut self, params: BroadcastParams, reply: Reply<RconReply>) {
        self.hear_signalman();
        let target = match self.may_rcon() {
            Ok(target) => target,
            Err(why) => return drop(reply.send(Err(super::refusal(why)))),
        };
        let Some(message) = broadcast_line(&params.message) else {
            return drop(reply.send(Err(WireError::new(code::RCON_LINE_INVALID, format!("A broadcast is one line of 1 to {MOST_BROADCAST} characters")))));
        };
        self.send_line(target, format!("broadcast {message}"), "broadcast", reply);
    }

    /// One of the schedule's lines to everyone (`bosun`): sent if RCON may be talked to now, its
    /// outcome journaled with the others' as `by` "schedule". `RCON_BUSY` means try again.
    pub(super) fn broadcast_for_schedule(&mut self, message: &str) -> std::result::Result<(), &'static str> {
        self.hear_signalman();
        let target = self.may_rcon()?;
        let message = broadcast_line(message).ok_or(code::RCON_LINE_INVALID)?;
        let (reply, _) = tokio::sync::oneshot::channel();
        self.send_line(target, format!("broadcast {message}"), "schedule", reply);
        Ok(())
    }

    /// Whether RCON is switched on in `Game.ini`, so the schedule's warnings can reach players.
    pub(super) fn rcon_switched_on(&self) -> bool {
        matches!(Target::resolve(&self.install), Ok(Switch::On(_)))
    }

    fn send_line(&mut self, target: Target, command: String, by: &'static str, reply: Reply<RconReply>) {
        self.signalman.in_flight = true;
        if let Err(lost) = self.signalman.ask.send(Request::Send { target, command, by, reply }) {
            self.signalman.in_flight = false;
            if let Request::Send { reply, .. } = lost.0 {
                let _ = reply.send(Err(WireError::new(code::WATCHKEEPER_UNAVAILABLE, "The RCON client has stopped")));
            }
        }
    }

    pub(super) fn rcon_history(&self) -> RconHistory {
        newest_that_fit(&self.signalman.history, MOST_HISTORY_BYTES)
    }

    /// The switch and the password, as Home's Network & RCON saves them: ordinary `Game.ini`
    /// settings (`conan-config.md` §3 item 4), written while the server's files may be and queued
    /// for the next stop otherwise (A7 opening of 2026-11-22, item 3). RCON on always with a
    /// password: the file's, one queued, or the one given.
    pub(super) fn set_rcon(&mut self, params: SetRconParams) -> std::result::Result<RconSet, WireError> {
        self.may_set_rcon().map_err(super::refusal)?;
        let password = params.password.as_deref().map(str::trim).map(str::to_string);
        let set = crate::charter::read(&self.install, crate::charter::RCON_PASSWORD).map_err(|error| error.wire().clone())?.is_some();
        let queued = crate::waybill::read(&self.quarters).map_err(|error| error.wire().clone())?.edits.iter().any(|edit| edit.setting.is(crate::articles::RCON_PASSWORD));
        if params.enabled && password.is_none() && !set && !queued {
            return Err(WireError::new(code::RCON_NEEDS_PASSWORD, "Turning RCON on needs a password"));
        }
        let mut changes = vec![crate::protocol::SettingChange { setting: crate::articles::Setting::named(crate::articles::RCON_ENABLED), value: if params.enabled { "True" } else { "False" }.into() }];
        if let Some(password) = &password {
            changes.push(crate::protocol::SettingChange { setting: crate::articles::Setting::named(crate::articles::RCON_PASSWORD), value: password.clone() });
        }
        let saved = self.set_settings(crate::protocol::SetSettingsParams { changes })?;
        Ok(RconSet { enabled: params.enabled, password_changed: password.is_some(), queued: !saved.queued.is_empty() })
    }

    /// The RCON password in `Game.ini` changed: a fresh start for its refusals (decision 7).
    pub(super) fn signalman_password_changed(&mut self) {
        self.signalman.refusals = (0, None);
    }

    /// At each look: what the thread has said, journaled and kept; and the connection kept in
    /// step with the server, opened once it's Running and let go when it isn't.
    pub(super) fn hear_signalman(&mut self) {
        while let Ok(heard) = self.signalman.heard.try_recv() {
            let target = Target::resolve(&self.install).ok().and_then(|switch| match switch {
                Switch::On(target) => Some(target),
                Switch::Off { .. } | Switch::Unset => None,
            });
            let password = target.as_ref().map(|target| target.password.clone()).unwrap_or_default();
            match heard {
                Heard::Opened => self.rcon_answered(),
                Heard::Failed(fault) => self.rcon_failed(&fault, &password),
                Heard::Sent { command, by, outcome } => {
                    self.signalman.in_flight = false;
                    if by == SHEET
                        && let Ok(help) = &outcome
                    {
                        self.signalman.sheet = rcon::listed(help)
                            .into_iter()
                            .map(|listed| crate::protocol::RconSheetEntry { live_world: listed.reach == Reach::LiveWorld, command: listed.command, fill: listed.fill, about: listed.about })
                            .collect();
                    }
                    let (shown_command, _) = masked(&command, &[&password]);
                    let (outcome, text) = match &outcome {
                        Ok(answer) => (RconOutcome::Answered, answer.clone()),
                        Err(fault) => (outcome_of(fault), wire(fault).message),
                    };
                    let (reply, cut) = masked(&text, &[&password]);
                    self.record("rcon_command", json!({"command": shown_command, "by": by, "outcome": outcome, "reply": reply, "cut": cut}));
                    if by != SHEET {
                        self.signalman.history.push_back(RconEntry { at: Ticks::now().to_string(), command: shown_command, outcome, reply, cut, by: by.to_string() });
                        while self.signalman.history.len() > HISTORY {
                            self.signalman.history.pop_front();
                        }
                    }
                    match outcome {
                        RconOutcome::Answered => self.rcon_answered(),
                        RconOutcome::Refused => self.rcon_failed(&Fault::Refused, &password),
                        RconOutcome::Unreachable | RconOutcome::Lost => {
                            self.signalman.standing = if outcome == RconOutcome::Lost { RconStanding::Lost } else { RconStanding::Unreachable };
                            self.signalman.problem = Some(text);
                        }
                    }
                }
            }
        }
        self.keep_signal_in_step();
    }

    fn rcon_answered(&mut self) {
        if self.signalman.standing != RconStanding::Ready {
            self.record("rcon_connected", json!({}));
        }
        self.signalman.standing = RconStanding::Ready;
        self.signalman.problem = None;
        self.signalman.refusals = (0, None);
    }

    fn rcon_failed(&mut self, fault: &Fault, password: &str) {
        match fault {
            Fault::Refused => {
                let (count, for_password) = &self.signalman.refusals;
                let count = if for_password.as_deref() == Some(password) { count + 1 } else { 1 };
                self.signalman.refusals = (count, Some(password.to_string()));
                self.record("rcon_refused", json!({"refusals": count}));
                if count >= MOST_REFUSALS {
                    self.record("rcon_locked_out", json!({"refusals": count}));
                }
                self.signalman.standing = if count >= MOST_REFUSALS { RconStanding::LockedOut } else { RconStanding::Refused };
                self.signalman.problem = Some(wire(fault).message);
            }
            Fault::Unreachable(why) | Fault::Lost(why) => {
                if self.signalman.problem.as_deref() != Some(why.as_str()) {
                    self.record("rcon_unreachable", json!({"why": why}));
                }
                self.signalman.standing = RconStanding::Unreachable;
                self.signalman.problem = Some(wire(fault).message);
            }
        }
    }

    /// Opens the connection once per Running run, and lets it go when the server isn't Running.
    fn keep_signal_in_step(&mut self) {
        let running = matches!(self.verdict.beneath(), Verdict::Running) && self.watched.is_some();
        if !running {
            if self.signalman.open_for_run {
                self.signalman.open_for_run = false;
                self.signalman.sheet_asked = false;
                let _ = self.signalman.ask.send(Request::Close);
            }
            return;
        }
        // Once connected, the server's own `help` for the cheat sheet, once a run.
        if self.signalman.standing == RconStanding::Ready
            && !self.signalman.sheet_asked
            && !self.signalman.in_flight
            && let Ok(target) = self.may_rcon()
        {
            self.signalman.sheet_asked = true;
            let (reply, _) = tokio::sync::oneshot::channel();
            self.send_line(target, "help".into(), SHEET, reply);
        }
        if self.signalman.open_for_run {
            return;
        }
        if let Ok(Switch::On(target)) = Target::resolve(&self.install)
            && !self.locked_out(&target)
        {
            self.signalman.open_for_run = true;
            self.signalman.standing = RconStanding::Connecting;
            let _ = self.signalman.ask.send(Request::Open(target));
        }
    }

    /// RCON for the snapshot: never its password.
    pub(super) fn rcon_facts(&self) -> RconFacts {
        let refusals = self.signalman.refusals.0;
        let (enabled, port, password_set) = match Target::resolve(&self.install) {
            Ok(Switch::On(target)) => (Some(true), Some(target.port), true),
            Ok(Switch::Off { port }) => (Some(false), port, matches!(crate::charter::read(&self.install, crate::charter::RCON_PASSWORD), Ok(Some(_)))),
            Ok(Switch::Unset) => {
                let problem = Some("There's no Game.ini yet: the server writes it at its first start, and RCON can be set after that".to_string());
                return RconFacts { enabled: Some(false), port: None, password_set: false, standing: RconStanding::Off, problem, refusals, sheet: Vec::new() };
            }
            Err(error) => return RconFacts { enabled: None, port: None, password_set: false, standing: RconStanding::Unreadable, problem: Some(error.message().to_string()), refusals, sheet: Vec::new() },
        };
        let running = matches!(self.verdict.beneath(), Verdict::Running) && self.watched.is_some();
        let standing = match (enabled, running) {
            (Some(false), _) => RconStanding::Off,
            (_, false) => RconStanding::Waiting,
            _ => self.signalman.standing,
        };
        let problem = matches!(standing, RconStanding::Refused | RconStanding::LockedOut | RconStanding::Unreachable | RconStanding::Lost).then(|| self.signalman.problem.clone()).flatten();
        RconFacts { enabled, port, password_set, standing, problem, refusals, sheet: self.signalman.sheet.clone() }
    }

    /// The status strip's RCON, listed only while `Game.ini` turns it on.
    pub(super) fn rcon_capability(&self, facts: &RconFacts) -> Option<CapabilityFacts> {
        let status = match facts.standing {
            RconStanding::Off => return None,
            RconStanding::Ready => CapabilityStatus::Ok,
            RconStanding::Waiting | RconStanding::Connecting | RconStanding::Refused | RconStanding::Unreachable | RconStanding::Lost => CapabilityStatus::Degraded,
            RconStanding::LockedOut | RconStanding::Unreadable => CapabilityStatus::Unavailable,
        };
        Some(CapabilityFacts { name: Capability::Rcon, status, detail: facts.problem.clone() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_masked_and_long_answers_cut_on_a_character() {
        assert_eq!(masked("auth hunter2 ok", &["hunter2", ""]), ("auth <masked> ok".to_string(), false));
        let long = "é".repeat(MOST_REPLY);
        let (shown, cut) = masked(&long, &[]);
        assert!(cut && shown.len() <= MOST_REPLY && shown.chars().all(|c| c == 'é'));
    }

    #[test]
    fn the_history_sent_is_the_newest_that_fit_one_message() {
        let entry = |n: usize, reply: usize| RconEntry { at: n.to_string(), command: format!("c{n}"), outcome: RconOutcome::Answered, reply: "x".repeat(reply), cut: false, by: "console".into() };
        let history: VecDeque<RconEntry> = (0..HISTORY).map(|n| entry(n, MOST_REPLY)).collect();
        let sent = newest_that_fit(&history, MOST_HISTORY_BYTES);
        assert!(!sent.entries.is_empty() && sent.entries.len() < 4, "{}", sent.entries.len());
        assert_eq!(sent.entries.last().map(|entry| entry.command.as_str()), Some("c199"), "the newest, last");
        assert_eq!(sent.older as usize + sent.entries.len(), HISTORY);
        assert!(serde_json::to_vec(&sent).expect("json").len() < mosaic_core::conduit::MAX_MESSAGE_BYTES, "it fits one message");
        let small: VecDeque<RconEntry> = (0..3).map(|n| entry(n, 10)).collect();
        assert_eq!((newest_that_fit(&small, MOST_HISTORY_BYTES).entries.len(), newest_that_fit(&small, MOST_HISTORY_BYTES).older), (3, 0));
    }

    #[test]
    fn a_line_is_one_line_of_bounded_length() {
        assert_eq!(valid_line("  ListPlayers ").expect("valid"), "ListPlayers");
        for bad in ["", "   ", "a\nb", "a\rb"] {
            assert!(valid_line(bad).is_err(), "{bad:?}");
        }
        assert!(valid_line(&"x".repeat(rcon::MOST_BODY + 1)).is_err());
    }
}
