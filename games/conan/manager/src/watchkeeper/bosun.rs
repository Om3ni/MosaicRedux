//! The bosun: the Scheduled actions box run on the watch, with every window closed
//! (`conan-automation.md` §0, §1, §2, §3 and the amendment of 2026-12-25). Each look it asks the
//! watch bill whether a restart time has come, keeps the one countdown and rings its warnings by
//! RCON broadcast, ends it early when nobody is on, starts the update check on its timer, and at
//! zero asks for the restart by the one restart path (`Watchkeeper::restart`). Every decision is
//! journaled with its reason (§6).
//!
//! The rules are `watch_bill` and `bells`, which know no game; what's Conan's (the broadcast, the
//! player count, the restart path, the check) stays here and reaches them as plain numbers.

use std::collections::VecDeque;

use mosaic_core::conduit::Error as WireError;
use serde_json::json;

use super::Watchkeeper;
use super::quartermaster::Waiting;
use crate::bells::{self, Countdown};
use crate::calendar::Ticks;
use crate::ledger::Read as LedgerRead;
use crate::protocol::{CountdownAborted, CountdownFacts, CountdownReason, LocalMinute, ScheduleFacts, ScheduleSet, SetScheduleParams, code};
use crate::reckoning::Verdict;
use crate::standing_orders::{self, Schedule};
use crate::watch_bill::{Bill, Call, Due, Look, Readiness, Wall};

/// The least a countdown is given: a slot with no warnings arms this close (the frozen app's
/// `max(lead, 2 s)`).
const FLOOR_SECONDS: i64 = 2;
/// What Abort says to everyone (the frozen app's words).
const ABORTED: &str = "Restart aborted — carry on!";

/// Why a countdown runs; several join one countdown.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Reason {
    Slot(Due),
    Update(Waiting),
}

/// The bosun's memory between looks.
#[derive(Default)]
pub(super) struct Bosun {
    bill: Bill,
    countdown: Option<Running>,
    /// Lines due to everyone and not yet sent: RCON was busy with another line.
    unsaid: VecDeque<String>,
    /// When the timer last asked for an update check, on the UTC count; None while not Running,
    /// so each run's first eligible look sets the baseline (the frozen app's rule: the start's own
    /// check has just run).
    checked_at: Option<u64>,
    /// The last finished check already weighed for a restart, by its time.
    weighed: Option<Ticks>,
    /// The update an Abort set aside: not armed again until a check finds something else (§1).
    set_aside: Option<Waiting>,
    notice: Option<String>,
    problem: Option<String>,
}

struct Running {
    countdown: Countdown<Reason>,
    /// The warnings it was armed with: a schedule edited mid-countdown applies to the next one.
    warnings: Vec<bells::Warning>,
    armed_at: Ticks,
}

/// The local wall clock as the watch bill reads it.
fn wall(at: Ticks) -> crate::error::Result<Wall> {
    let seconds = at.local()?.seconds();
    // invariant: rem_euclid(86_400) is in 0..86_400.
    Ok(Wall { day: seconds.div_euclid(86_400), second: seconds.rem_euclid(86_400) as u32 })
}

fn local_minute(due: Due) -> LocalMinute {
    let (year, month, day) = crate::calendar::civil_from_days(due.day);
    LocalMinute { date: format!("{year:04}-{month:02}-{day:02}"), time: format!("{:02}:{:02}", due.minute / 60, due.minute % 60), weekday: Wall { day: due.day, second: 0 }.weekday() }
}

fn said(due: Due) -> String {
    let at = local_minute(due);
    format!("{} {}", at.date, at.time)
}

impl Watchkeeper {
    pub(super) fn schedule(&self) -> std::result::Result<Schedule, WireError> {
        standing_orders::read(&self.quarters).map(|orders| orders.schedule).map_err(|error| error.wire().clone())
    }

    /// Kept whole, in any state: the schedule is Mosaic's own file, never the server's. Saving
    /// it arms nothing (amendment of 2026-12-25, item B).
    pub(super) fn set_schedule(&mut self, params: SetScheduleParams) -> std::result::Result<ScheduleSet, WireError> {
        if let Some(why) = params.schedule.fault() {
            return Err(WireError::new(code::SCHEDULE_INVALID, format!("The schedule can't run: {why}")).with("why", why));
        }
        let orders = standing_orders::read(&self.quarters).map_err(|error| error.wire().clone())?;
        standing_orders::write(&self.quarters, &standing_orders::StandingOrders { schedule: params.schedule.clone(), ..orders }).map_err(|error| error.wire().clone())?;
        self.record("schedule_set", json!({"restarts": params.schedule.restarts, "slots": params.schedule.slots.len(), "warnings": params.schedule.warnings.len(), "check": params.schedule.check, "check_minutes": params.schedule.check_minutes, "restart_on_update": params.schedule.restart_on_update, "least_up_minutes": params.schedule.least_up_minutes}));
        Ok(ScheduleSet { schedule: params.schedule })
    }

    pub(super) fn may_abort_countdown(&self) -> std::result::Result<(), &'static str> {
        if self.bosun.countdown.is_some() { Ok(()) } else { Err(code::NO_COUNTDOWN) }
    }

    /// Abort (§1): the countdown ends, everyone is told, its slot doesn't arm again and an update
    /// it was for waits for the next stop of any kind.
    pub(super) fn abort_countdown(&mut self) -> std::result::Result<CountdownAborted, WireError> {
        let Some(running) = self.bosun.countdown.take() else {
            return Err(WireError::new(code::NO_COUNTDOWN, "No restart countdown is under way"));
        };
        for reason in running.countdown.reasons() {
            if let Reason::Update(waiting) = reason {
                self.bosun.set_aside = Some(waiting.clone());
            }
        }
        self.bosun.unsaid.clear();
        self.bosun.unsaid.push_back(ABORTED.into());
        let reasons = self.reasons_said(running.countdown.reasons());
        self.record("countdown_aborted", json!({"by": "user", "reasons": reasons, "seconds_left": running.countdown.left(Ticks::now().whole_seconds())}));
        self.bosun.notice = Some("The restart countdown was aborted".into());
        Ok(CountdownAborted { announced: self.rcon_switched_on() })
    }

    /// One look's work for the schedule. Reads its settings every look: a file that can't be read
    /// arms nothing and says why, and a countdown under way keeps the warnings it was armed with.
    pub(super) fn keep_schedule(&mut self) {
        let now = Ticks::now();
        let tick = now.whole_seconds();
        let schedule = match standing_orders::read(&self.quarters).map(|orders| orders.schedule).and_then(|schedule| wall(now).map(|wall| (schedule, wall))) {
            Ok(read) => {
                if self.bosun.problem.take().is_some() {
                    self.memoir.note("bosun: the schedule reads again");
                }
                Some(read)
            }
            Err(error) => {
                let why = error.message().to_string();
                if self.bosun.problem.as_deref() != Some(why.as_str()) {
                    self.memoir.note(format!("bosun: the schedule can't be read, so nothing is armed: {why}"));
                }
                self.bosun.problem = Some(why);
                None
            }
        };
        let running = matches!(self.verdict.beneath(), Verdict::Running) && self.watched.is_some();
        if !running {
            // What an Abort set aside applies at this stop, or the next start (§1).
            self.bosun.set_aside = None;
        }
        self.tend_countdown(running, now);
        if let Some((schedule, wall)) = schedule {
            self.watch_the_bill(&schedule, wall, tick, running);
            self.time_the_check(&schedule, tick, running);
            self.weigh_the_check(&schedule, tick, running);
        }
        self.say_one_line();
    }

    /// The countdown under way: cancelled if the server stopped or another restart overtook it,
    /// its warnings rung, ended early with nobody on, and at zero the restart asked for.
    fn tend_countdown(&mut self, running: bool, now: Ticks) {
        let tick = now.whole_seconds();
        let Some(mut held) = self.bosun.countdown.take() else { return };
        let reasons = self.reasons_said(held.countdown.reasons());
        if !running {
            // The slot isn't spent: it arms again if the server is back before it.
            for reason in held.countdown.reasons() {
                if let Reason::Slot(due) = reason {
                    self.bosun.bill.release(*due);
                }
            }
            self.bosun.unsaid.clear();
            self.record("countdown_cancelled", json!({"why": "the server stopped", "reasons": reasons}));
            self.bosun.notice = Some("The restart countdown was cancelled: the server stopped".into());
            return;
        }
        if matches!(&self.ledger, LedgerRead::Fine(ledger) if ledger.restart.is_some()) {
            self.bosun.unsaid.clear();
            self.record("countdown_overtaken", json!({"why": "a restart is already under way", "reasons": reasons}));
            return;
        }
        let lines = held.countdown.ring(tick, &held.warnings);
        self.bosun.unsaid.extend(lines);
        if !held.countdown.done(tick) && self.players_since(held.armed_at) == Some(0) {
            let left = held.countdown.left(tick);
            held.countdown.end_now(tick);
            self.record("countdown_ended_early", json!({"why": "no players on", "seconds_left_were": left, "reasons": reasons}));
        }
        if !held.countdown.done(tick) {
            self.bosun.countdown = Some(held);
            return;
        }
        // The restart stops the server: lines not yet said would reach nobody.
        for line in self.bosun.unsaid.drain(..).collect::<Vec<_>>() {
            self.record("restart_warning_unsent", json!({"why": "the countdown ended first", "message": line}));
        }
        match self.restart() {
            Ok(requested) => {
                self.record("countdown_fired", json!({"op_id": requested.op_id, "joined": requested.joined, "reasons": reasons}));
                self.bosun.notice = None;
            }
            Err(refused) => {
                self.record("countdown_refused", json!({"code": refused.code, "message": refused.message, "reasons": reasons}));
                self.bosun.notice = Some(format!("The restart was refused: {}", refused.message));
            }
        }
    }

    /// The watch bill's look, and what it decided.
    fn watch_the_bill(&mut self, schedule: &Schedule, now: Wall, tick: u64, running: bool) {
        let readiness = if !schedule.restarts || !running {
            Readiness::Idle
        } else if self.may_restart().is_err() {
            Readiness::Busy
        } else {
            Readiness::Ready
        };
        let up = self.watched.as_ref().map_or(0, |watched| tick.saturating_sub(Ticks(watched.run.created).whole_seconds()));
        let lead = i64::from(bells::lead(&schedule.bell_warnings()));
        let look = Look { now, tick, readiness, lead, floor: FLOOR_SECONDS, up, least_up: u64::from(schedule.least_up_minutes) * 60 };
        match self.bosun.bill.look(&schedule.bill_slots(), look) {
            Call::Nothing => {}
            Call::Arm { due, in_seconds } => self.arm(schedule, Reason::Slot(due), in_seconds.unsigned_abs(), tick),
            Call::Late { due, late_seconds } => {
                // Through the one path (§1): warned at the full lead, never a restart without warning.
                self.record("schedule_late", json!({"slot": said(due), "late_seconds": late_seconds}));
                self.arm(schedule, Reason::Slot(due), lead.max(FLOOR_SECONDS).unsigned_abs(), tick);
            }
            Call::Missed { due, late_seconds } => {
                self.record("schedule_missed", json!({"slot": said(due), "late_seconds": late_seconds}));
                self.bosun.notice = Some(format!("Missed the {} restart: nothing could act until {} min after it", local_minute(due).time, late_seconds / 60));
            }
            Call::Skipped { due, up_seconds } => {
                self.record("schedule_skipped", json!({"slot": said(due), "up_seconds": up_seconds, "least_up_minutes": schedule.least_up_minutes}));
                self.bosun.notice = Some(format!("Skipped {}: the server will have been up {} min (minimum {} min)", local_minute(due).time, up_seconds / 60, schedule.least_up_minutes));
            }
        }
    }

    /// Arms the countdown, or joins the one under way: its end neither reset nor extended (§1).
    fn arm(&mut self, schedule: &Schedule, reason: Reason, in_seconds: u64, tick: u64) {
        let said_reason = self.reasons_said(std::slice::from_ref(&reason));
        if let Some(held) = &mut self.bosun.countdown {
            held.countdown.join(reason);
            let left = held.countdown.left(tick);
            self.record("countdown_joined", json!({"reasons": said_reason, "seconds_left": left}));
            return;
        }
        let warnings = schedule.bell_warnings();
        let countdown = Countdown::arm(tick, in_seconds, &warnings, reason);
        let warned = self.rcon_switched_on();
        self.record("countdown_armed", json!({"reasons": said_reason, "seconds": in_seconds, "warned": warned}));
        self.bosun.notice = None;
        self.bosun.countdown = Some(Running { countdown, warnings, armed_at: Ticks::now() });
    }

    /// The update check on its timer, only while Running (§3); it downloads nothing.
    fn time_the_check(&mut self, schedule: &Schedule, tick: u64, running: bool) {
        if !schedule.check || !running {
            self.bosun.checked_at = None;
            return;
        }
        let Some(at) = self.bosun.checked_at else {
            self.bosun.checked_at = Some(tick);
            return;
        };
        if tick.saturating_sub(at) < u64::from(schedule.check_minutes) * 60 || self.check_running() {
            return;
        }
        self.bosun.checked_at = Some(tick);
        if let Err(refused) = self.check_updates() {
            // Skipped and tried again next interval (§3).
            self.record("update_check_timer_skipped", json!({"code": refused.code, "message": refused.message}));
        }
    }

    /// A finished check, weighed once: an update found while Running, with restart on change,
    /// arms the countdown at the lead, unless an Abort set exactly that update aside.
    fn weigh_the_check(&mut self, schedule: &Schedule, tick: u64, running: bool) {
        let Some(at) = self.last_check().map(|checked| checked.at) else { return };
        if self.bosun.weighed == Some(at) {
            return;
        }
        self.bosun.weighed = Some(at);
        if !running || !schedule.check || !schedule.restart_on_update {
            return;
        }
        let Some(waiting) = self.last_check().and_then(|checked| self.update_waiting(&checked.survey)) else { return };
        if self.bosun.set_aside.as_ref() == Some(&waiting) {
            self.record("update_set_aside", json!({"why": "an Abort set this update aside until the next stop", "server": waiting.server}));
            return;
        }
        if self.may_restart().is_err() {
            return;
        }
        let lead = i64::from(bells::lead(&schedule.bell_warnings()));
        self.arm(schedule, Reason::Update(waiting), lead.max(FLOOR_SECONDS).unsigned_abs(), tick);
    }

    /// Sends the oldest line due, when RCON can take it: a busy RCON keeps it for the next look,
    /// RCON off or refusing drops it, said in the journal.
    fn say_one_line(&mut self) {
        let Some(line) = self.bosun.unsaid.front().cloned() else { return };
        match self.broadcast_for_schedule(&line) {
            Ok(()) => {
                self.bosun.unsaid.pop_front();
            }
            Err(code::RCON_BUSY) => {}
            Err(why) => {
                self.bosun.unsaid.pop_front();
                self.record("restart_warning_unsent", json!({"why": why, "message": line}));
            }
        }
    }

    pub(super) fn schedule_facts(&self) -> ScheduleFacts {
        let now = Ticks::now();
        let next = standing_orders::read(&self.quarters)
            .ok()
            .filter(|orders| orders.schedule.restarts)
            .and_then(|orders| wall(now).ok().and_then(|wall| self.bosun.bill.upcoming(&orders.schedule.bill_slots(), wall)))
            .map(local_minute);
        let countdown = self.bosun.countdown.as_ref().map(|held| {
            let left = held.countdown.left(now.whole_seconds());
            CountdownFacts {
                seconds_left: left,
                ends_at: now.after_seconds(left).to_string(),
                reasons: held
                    .countdown
                    .reasons()
                    .iter()
                    .map(|reason| match reason {
                        Reason::Slot(due) => CountdownReason::Scheduled { at: local_minute(*due) },
                        Reason::Update(_) => CountdownReason::Update,
                    })
                    .collect(),
                warned: self.rcon_switched_on(),
            }
        });
        ScheduleFacts { next, countdown, notice: self.bosun.notice.clone(), problem: self.bosun.problem.clone() }
    }

    fn reasons_said(&self, reasons: &[Reason]) -> Vec<String> {
        reasons
            .iter()
            .map(|reason| match reason {
                Reason::Slot(due) => format!("scheduled {}", said(*due)),
                Reason::Update(waiting) => match &waiting.server {
                    Some(build) => format!("update: server build {build}"),
                    None => format!("update: {} Workshop item(s)", waiting.expected.len()),
                },
            })
            .collect()
    }
}
