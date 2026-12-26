//! The watch bill: when a scheduled restart is due (`conan-automation.md` §2 and the amendment of
//! 2026-12-25, the frozen app's flow). Restart times are a wall clock's, server-local, each with
//! its weekdays; this says which time is next, which were passed between two looks (fired if
//! recent, reported missed if not), and which a minimum uptime skips. It only says *when to ask*
//! for a restart (`CLAUDE.md` §2): it never judges a process.
//!
//! Written for any game (the amendment's last item): no Conan knowledge and nothing from this
//! crate, so it moves to `core/` as a file when a second Overwatch needs it. The caller reads its
//! wall clock and gives it here as plain numbers.

/// A wall-clock moment, local: whole days since 1970-01-01 on the local calendar, and the second
/// of that day. Around a daylight-saving change the wall clock skips or repeats an hour; this is
/// the wall clock, not elapsed time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Wall {
    pub day: i64,
    pub second: u32,
}

impl Wall {
    /// 0 for Sunday to 6 for Saturday (1970-01-01 was a Thursday).
    pub fn weekday(self) -> u8 {
        // invariant: rem_euclid(7) is in 0..7.
        (self.day + 4).rem_euclid(7) as u8
    }

    fn at(self) -> i64 {
        self.day * 86_400 + i64::from(self.second)
    }
}

/// A restart time: the minute of the day, 0 to 1439, on the weekdays its mask names (bit 0
/// Sunday to bit 6 Saturday), as the frozen app keeps them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub minute: u16,
    pub days: u8,
}

/// The minutes in a day; a slot's minute is below it.
pub const DAY_MINUTES: u16 = 1440;
/// Every weekday's bit.
pub const EVERY_DAY: u8 = 0b111_1111;

/// One occurrence of a slot: its day and minute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Due {
    pub day: i64,
    pub minute: u16,
}

impl Due {
    fn wall(self) -> Wall {
        Wall { day: self.day, second: u32::from(self.minute) * 60 }
    }

    /// Seconds from `now` to this occurrence on the wall clock; negative once it's passed.
    pub fn from(self, now: Wall) -> i64 {
        self.wall().at() - now.at()
    }
}

/// A slot passed between two looks counts as on time up to this late (the frozen app's
/// `MISSED_FIRE_WINDOW_MS`, `conan-automation.md` §2); later, it's reported missed.
pub const LATE_MOST_SECONDS: i64 = 15 * 60;
/// How many handled occurrences are remembered: enough for the repeated hour of a fall-back
/// change and a day of slots, and bounded.
const REMEMBERED: usize = 32;

/// The occurrences of `slots` on `day`, in order.
fn on_day(slots: &[Slot], day: i64) -> impl Iterator<Item = Due> + '_ {
    let weekday = Wall { day, second: 0 }.weekday();
    let mut minutes: Vec<u16> = slots.iter().filter(|slot| slot.minute < DAY_MINUTES && slot.days & (1 << weekday) != 0).map(|slot| slot.minute).collect();
    minutes.sort_unstable();
    minutes.dedup();
    minutes.into_iter().map(move |minute| Due { day, minute })
}

/// The first occurrence after `now`, looking a week and a day ahead; None with no slots.
pub fn next(slots: &[Slot], now: Wall) -> Option<Due> {
    (now.day..=now.day + 8).flat_map(|day| on_day(slots, day)).find(|due| due.from(now) > 0)
}

/// The occurrences in `(prev, now]` on the wall clock, in order. A time inside an hour that
/// spring-forward skipped lies in the gap a look jumps over, so it's found by the first look
/// after it, as §2 asks. A fall-back hour is seen twice; the caller fires each once.
fn crossed(slots: &[Slot], prev: Wall, now: Wall) -> Vec<Due> {
    if now <= prev {
        return Vec::new();
    }
    (prev.day..=now.day).flat_map(|day| on_day(slots, day).collect::<Vec<_>>()).filter(|due| due.from(prev) > 0 && due.from(now) <= 0).collect()
}

/// Whether the schedule may arm now, as the caller sees its server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readiness {
    /// Running, nothing else under way, schedule on.
    Ready,
    /// Not running, or the schedule is off: a slot passing now doesn't apply, so it isn't missed.
    Idle,
    /// Running but busy (a stop, an update, another countdown): a slot passing now is caught by
    /// the first look after, late or missed.
    Busy,
}

/// What a look decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    Nothing,
    /// Start the countdown: the slot is `in_seconds` away (at least the floor the caller gives).
    Arm { due: Due, in_seconds: i64 },
    /// A slot passed while the caller couldn't act, recently enough to restart now.
    Late { due: Due, late_seconds: i64 },
    /// A slot passed too long ago: reported, never fired.
    Missed { due: Due, late_seconds: i64 },
    /// A slot skipped because the server would have been up less than the minimum at it.
    Skipped { due: Due, up_seconds: u64 },
}

/// What one look is given. `now` is the wall clock and `tick` a monotonic second of the caller's,
/// so a slot passed between two looks is late by no more than the time that really passed: a
/// spring-forward jump makes the wall clock leap an hour in a minute. `lead` is the countdown's
/// length in seconds (the largest warning) and `floor` the least a countdown is given; `up` is how
/// long the server process has existed, in seconds; `least_up` the minimum uptime, 0 for never
/// skipping.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    pub now: Wall,
    pub tick: u64,
    pub readiness: Readiness,
    pub lead: i64,
    pub floor: i64,
    pub up: u64,
    pub least_up: u64,
}

/// The bill's memory between looks: the last look's wall clock, and the occurrences already
/// handled (armed, fired, skipped, missed or aborted), so none is acted on twice.
#[derive(Debug, Default, Clone)]
pub struct Bill {
    /// The last look's wall clock and monotonic second.
    last: Option<(Wall, u64)>,
    handled: Vec<Due>,
}

impl Bill {
    fn handle(&mut self, due: Due) {
        self.handled.push(due);
        if self.handled.len() > REMEMBERED {
            self.handled.remove(0);
        }
    }

    fn handled(&self, due: Due) -> bool {
        self.handled.contains(&due)
    }

    /// The first occurrence after `now` that this bill will still act on: one armed, skipped or
    /// aborted already isn't the next restart.
    pub fn upcoming(&self, slots: &[Slot], now: Wall) -> Option<Due> {
        (now.day..=now.day + 8).flat_map(|day| on_day(slots, day)).find(|due| due.from(now) > 0 && !self.handled(*due))
    }

    /// A countdown for `due` ended without its restart for a reason that isn't the user's (the
    /// server stopped): the slot may arm again if it's still ahead.
    pub fn release(&mut self, due: Due) {
        self.handled.retain(|handled| *handled != due);
    }

    /// One look (`Look` says what each fact is).
    pub fn look(&mut self, slots: &[Slot], look: Look) -> Call {
        let Look { now, tick, readiness, lead, floor, up, least_up } = look;
        let (prev, prev_tick) = self.last.unwrap_or((now, tick));
        match readiness {
            Readiness::Idle => {
                self.last = Some((now, tick));
                return Call::Nothing;
            }
            Readiness::Busy => return Call::Nothing,
            Readiness::Ready => self.last = Some((now, tick)),
        }
        let short = |seconds_away: i64| least_up > 0 && up.saturating_add(seconds_away.max(0) as u64) < least_up;
        if let Some(due) = crossed(slots, prev, now).into_iter().find(|due| !self.handled(*due)) {
            self.handle(due);
            let passed = i64::try_from(tick.saturating_sub(prev_tick)).unwrap_or(i64::MAX);
            let late_seconds = (-due.from(now)).min(passed);
            return if short(0) {
                Call::Skipped { due, up_seconds: up }
            } else if late_seconds <= LATE_MOST_SECONDS {
                Call::Late { due, late_seconds }
            } else {
                Call::Missed { due, late_seconds }
            };
        }
        let Some(due) = next(slots, now).filter(|due| !self.handled(*due)) else { return Call::Nothing };
        let away = due.from(now);
        if away > lead.max(floor) {
            return Call::Nothing;
        }
        self.handle(due);
        if short(away) {
            return Call::Skipped { due, up_seconds: up.saturating_add(away.max(0) as u64) };
        }
        Call::Arm { due, in_seconds: away.max(floor) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-21 was a Monday: 20444 days after 1970-01-01.
    const MONDAY: i64 = 20_444;
    const WEEKDAYS: u8 = 0b011_1110;
    const WEEKEND: u8 = 0b100_0001;

    fn at(day: i64, hour: u32, minute: u32) -> Wall {
        Wall { day, second: hour * 3600 + minute * 60 }
    }

    /// A monotonic second that keeps pace with the wall clock, for a day with no change.
    fn tick(wall: Wall) -> u64 {
        wall.at() as u64
    }

    fn slot(hour: u16, minute: u16, days: u8) -> Slot {
        Slot { minute: hour * 60 + minute, days }
    }

    #[test]
    fn the_next_time_honours_each_slot_s_weekdays() {
        assert_eq!(Wall { day: MONDAY, second: 0 }.weekday(), 1);
        let slots = [slot(4, 0, WEEKDAYS), slot(6, 0, WEEKEND)];
        assert_eq!(next(&slots, at(MONDAY, 3, 0)), Some(Due { day: MONDAY, minute: 240 }));
        assert_eq!(next(&slots, at(MONDAY, 4, 0)), Some(Due { day: MONDAY + 1, minute: 240 }), "a time isn't next at its own minute");
        assert_eq!(next(&slots, at(MONDAY + 4, 5, 0)), Some(Due { day: MONDAY + 5, minute: 360 }), "Friday after 04:00: Saturday's");
        assert_eq!(next(&[], at(MONDAY, 0, 0)), None);
        assert_eq!(next(&[slot(4, 0, 0)], at(MONDAY, 0, 0)), None, "a slot with no weekday never comes");
    }

    #[test]
    fn a_slot_arms_within_the_lead_once_and_not_while_stopped() {
        let slots = [slot(4, 0, EVERY_DAY)];
        let mut bill = Bill::default();
        assert_eq!(bill.look(&slots, Look { now: at(MONDAY, 3, 50), tick: tick(at(MONDAY, 3, 50)), readiness: Readiness::Ready, lead: 300, floor: 2, up: 10_000, least_up: 0 }), Call::Nothing);
        let due = Due { day: MONDAY, minute: 240 };
        assert_eq!(bill.look(&slots, Look { now: at(MONDAY, 3, 55), tick: tick(at(MONDAY, 3, 55)), readiness: Readiness::Ready, lead: 300, floor: 2, up: 10_000, least_up: 0 }), Call::Arm { due, in_seconds: 300 });
        assert_eq!(bill.look(&slots, Look { now: at(MONDAY, 3, 56), tick: tick(at(MONDAY, 3, 56)), readiness: Readiness::Ready, lead: 300, floor: 2, up: 10_000, least_up: 0 }), Call::Nothing, "armed once");
        assert_eq!(bill.look(&slots, Look { now: at(MONDAY, 4, 1), tick: tick(at(MONDAY, 4, 1)), readiness: Readiness::Ready, lead: 300, floor: 2, up: 10_000, least_up: 0 }), Call::Nothing, "and not fired again as passed");
        let mut stopped = Bill::default();
        assert_eq!(stopped.look(&slots, Look { now: at(MONDAY, 4, 29), tick: tick(at(MONDAY, 4, 29)), readiness: Readiness::Idle, lead: 300, floor: 2, up: 0, least_up: 0 }), Call::Nothing);
        assert_eq!(stopped.look(&slots, Look { now: at(MONDAY, 4, 30), tick: tick(at(MONDAY, 4, 30)), readiness: Readiness::Ready, lead: 300, floor: 2, up: 10, least_up: 0 }), Call::Nothing, "a slot passed while stopped isn't missed");
    }

    #[test]
    fn a_slot_passed_while_busy_or_asleep_fires_if_recent_and_is_reported_if_not() {
        let slots = [slot(4, 0, EVERY_DAY)];
        let due = Due { day: MONDAY, minute: 240 };
        let mut bill = Bill::default();
        bill.look(&slots, Look { now: at(MONDAY, 3, 0), tick: tick(at(MONDAY, 3, 0)), readiness: Readiness::Ready, lead: 300, floor: 2, up: 10_000, least_up: 0 });
        assert_eq!(bill.look(&slots, Look { now: at(MONDAY, 3, 57), tick: tick(at(MONDAY, 3, 57)), readiness: Readiness::Busy, lead: 300, floor: 2, up: 10_000, least_up: 0 }), Call::Nothing);
        assert_eq!(bill.look(&slots, Look { now: at(MONDAY, 4, 10), tick: tick(at(MONDAY, 4, 10)), readiness: Readiness::Ready, lead: 300, floor: 2, up: 10_000, least_up: 0 }), Call::Late { due, late_seconds: 600 });
        let mut asleep = Bill::default();
        asleep.look(&slots, Look { now: at(MONDAY, 3, 0), tick: tick(at(MONDAY, 3, 0)), readiness: Readiness::Ready, lead: 300, floor: 2, up: 10_000, least_up: 0 });
        assert_eq!(asleep.look(&slots, Look { now: at(MONDAY, 5, 0), tick: tick(at(MONDAY, 5, 0)), readiness: Readiness::Ready, lead: 300, floor: 2, up: 10_000, least_up: 0 }), Call::Missed { due, late_seconds: 3600 });
    }

    #[test]
    fn the_minimum_uptime_skips_a_slot_the_server_would_reach_too_soon() {
        let slots = [slot(4, 0, EVERY_DAY)];
        let due = Due { day: MONDAY, minute: 240 };
        let mut bill = Bill::default();
        assert_eq!(bill.look(&slots, Look { now: at(MONDAY, 3, 55), tick: tick(at(MONDAY, 3, 55)), readiness: Readiness::Ready, lead: 300, floor: 2, up: 1200, least_up: 7200 }), Call::Skipped { due, up_seconds: 1500 });
        assert_eq!(bill.look(&slots, Look { now: at(MONDAY, 3, 56), tick: tick(at(MONDAY, 3, 56)), readiness: Readiness::Ready, lead: 300, floor: 2, up: 1260, least_up: 7200 }), Call::Nothing, "skipped once");
        let mut never = Bill::default();
        assert!(matches!(never.look(&slots, Look { now: at(MONDAY, 3, 55), tick: tick(at(MONDAY, 3, 55)), readiness: Readiness::Ready, lead: 300, floor: 2, up: 60, least_up: 0 }), Call::Arm { .. }), "0 never skips");
    }

    #[test]
    fn a_released_slot_arms_again_and_a_short_lead_gets_the_floor() {
        let slots = [slot(4, 0, EVERY_DAY)];
        let due = Due { day: MONDAY, minute: 240 };
        let mut bill = Bill::default();
        assert_eq!(bill.look(&slots, Look { now: at(MONDAY, 3, 59), tick: tick(at(MONDAY, 3, 59)), readiness: Readiness::Ready, lead: 0, floor: 2, up: 10_000, least_up: 0 }), Call::Nothing, "no warnings: arms only at the floor");
        let close = Wall { day: MONDAY, second: 4 * 3600 - 1 };
        assert_eq!(bill.look(&slots, Look { now: close, tick: tick(close), readiness: Readiness::Ready, lead: 0, floor: 2, up: 10_000, least_up: 0 }), Call::Arm { due, in_seconds: 2 });
        assert_eq!(bill.upcoming(&slots, close), Some(Due { day: MONDAY + 1, minute: 240 }), "an armed slot isn't the next one");
        bill.release(due);
        assert_eq!(bill.upcoming(&slots, close), Some(due));
        assert!(matches!(bill.look(&slots, Look { now: close, tick: tick(close), readiness: Readiness::Ready, lead: 0, floor: 2, up: 10_000, least_up: 0 }), Call::Arm { .. }), "released, so it arms again");
    }

    #[test]
    fn a_skipped_hour_fires_its_slot_after_the_jump_and_a_repeated_hour_fires_it_once() {
        let slots = [slot(2, 30, EVERY_DAY)];
        let due = Due { day: MONDAY, minute: 150 };
        // Spring forward: 01:59 is followed by 03:00; 02:30 never shows on the clock.
        let mut spring = Bill::default();
        spring.look(&slots, Look { now: at(MONDAY, 1, 59), tick: 1000, readiness: Readiness::Ready, lead: 0, floor: 2, up: 10_000, least_up: 0 });
        assert_eq!(spring.look(&slots, Look { now: at(MONDAY, 3, 0), tick: 1060, readiness: Readiness::Ready, lead: 0, floor: 2, up: 10_000, least_up: 0 }), Call::Late { due, late_seconds: 60 }, "a minute really passed");
        // Fall back: 01:59 is followed by 01:00 again.
        let early = [slot(1, 30, EVERY_DAY)];
        let once = Due { day: MONDAY, minute: 90 };
        let mut fall = Bill::default();
        fall.look(&early, Look { now: at(MONDAY, 1, 29), tick: tick(at(MONDAY, 1, 29)), readiness: Readiness::Ready, lead: 0, floor: 2, up: 10_000, least_up: 0 });
        let first = Wall { day: MONDAY, second: 90 * 60 - 1 };
        assert_eq!(fall.look(&early, Look { now: first, tick: tick(first), readiness: Readiness::Ready, lead: 0, floor: 2, up: 10_000, least_up: 0 }), Call::Arm { due: once, in_seconds: 2 });
        assert_eq!(fall.look(&early, Look { now: at(MONDAY, 1, 59), tick: tick(at(MONDAY, 1, 59)), readiness: Readiness::Ready, lead: 0, floor: 2, up: 10_000, least_up: 0 }), Call::Nothing);
        assert_eq!(fall.look(&early, Look { now: at(MONDAY, 1, 0), tick: tick(at(MONDAY, 1, 0)), readiness: Readiness::Ready, lead: 0, floor: 2, up: 10_000, least_up: 0 }), Call::Nothing, "the clock went back");
        assert_eq!(fall.look(&early, Look { now: first, tick: tick(first), readiness: Readiness::Ready, lead: 0, floor: 2, up: 10_000, least_up: 0 }), Call::Nothing, "the repeated 01:30 isn't fired twice");
        assert_eq!(fall.look(&early, Look { now: at(MONDAY, 1, 45), tick: tick(at(MONDAY, 1, 45)), readiness: Readiness::Ready, lead: 0, floor: 2, up: 10_000, least_up: 0 }), Call::Nothing);
    }
}
