//! The pulse: whether a watched run is still making progress, read from its CPU time and its
//! I/O counters, look after look (`conan-lifecycle.md` §2 and §4.3; amendment of
//! 2026-10-26, item 3). A run whose counters stand still across `FLAT_LOOKS` looks is
//! Stalled. That's a reported state: it makes force available, and never acts by itself
//! (`CLAUDE.md` §2). CPU is counted as well as I/O because a healthy shutdown spends minutes
//! at one busy core with zero disk I/O (`docs/evidence/conan-official-launcher-shutdown.md`).
//!
//! Pure: the watchkeeper feeds it one reading per tick look. A look made at once after a
//! command isn't fed, so readings are at least a tick apart and a burst of commands can't
//! make a busy run look still.

use crate::os::process::Io;

/// Consecutive looks with no progress at all before a run is Stalled (user decision,
/// 2026-10-26). *Verify* on the real server: that a running server, idle with no players,
/// still moves its CPU or I/O every look, so it's never shown Stalled while healthy. Its
/// shutdowns always did (`docs/evidence/conan-official-launcher-shutdown.md`); an idle
/// running server hasn't been sampled.
pub const FLAT_LOOKS: u32 = 3;

/// One look at a run's counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    /// Kernel plus user CPU time, in 100 ns units.
    pub cpu: u64,
    pub io: Io,
}

/// What moved between the last two readings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Activity {
    pub cpu: bool,
    pub io: bool,
}

#[derive(Debug, Default)]
pub struct Pulse {
    last: Option<Reading>,
    activity: Option<Activity>,
    /// Looks in a row whose reading equalled the one before.
    flat: u32,
}

impl Pulse {
    /// A tick's activity is unknown until that tick reads both counters. If the read fails,
    /// the preceding interval must not be reported again as current progress.
    pub fn begin_tick(&mut self) {
        self.activity = None;
    }

    pub fn feel(&mut self, reading: Reading) {
        if let Some(last) = self.last {
            let activity = Activity { cpu: reading.cpu != last.cpu, io: reading.io != last.io };
            self.flat = if activity.cpu || activity.io { 0 } else { self.flat + 1 };
            self.activity = Some(activity);
        }
        self.last = Some(reading);
    }

    /// What moved in the last interval; None until two readings have been taken.
    pub fn activity(&self) -> Option<Activity> {
        self.activity
    }

    pub fn stalled(&self) -> bool {
        self.flat >= FLAT_LOOKS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(cpu: u64, written: u64) -> Reading {
        Reading { cpu, io: Io { write_bytes: written, ..Io::default() } }
    }

    #[test]
    fn a_first_reading_says_nothing_about_progress() {
        let mut pulse = Pulse::default();
        pulse.feel(reading(1, 1));
        assert_eq!((pulse.activity(), pulse.stalled()), (None, false));
    }

    #[test]
    fn cpu_alone_is_progress_as_a_silent_teardown_shows() {
        let mut pulse = Pulse::default();
        for cpu in 0..20 {
            pulse.feel(reading(cpu, 7));
        }
        assert_eq!(pulse.activity(), Some(Activity { cpu: true, io: false }));
        assert!(!pulse.stalled());
    }

    #[test]
    fn io_alone_is_progress() {
        let mut pulse = Pulse::default();
        for written in 0..20 {
            pulse.feel(reading(5, written));
        }
        assert_eq!(pulse.activity(), Some(Activity { cpu: false, io: true }));
        assert!(!pulse.stalled());
    }

    #[test]
    fn three_flat_looks_are_stalled_and_one_moving_look_ends_it() {
        let mut pulse = Pulse::default();
        pulse.feel(reading(5, 5));
        for flat in 1..=FLAT_LOOKS {
            assert!(!pulse.stalled(), "not yet, after {} flat looks", flat - 1);
            pulse.feel(reading(5, 5));
        }
        assert!(pulse.stalled());
        assert_eq!(pulse.activity(), Some(Activity { cpu: false, io: false }));
        pulse.feel(reading(6, 5));
        assert!(!pulse.stalled());
    }

    #[test]
    fn an_unreadable_tick_does_not_repeat_the_last_activity() {
        let mut pulse = Pulse::default();
        pulse.feel(reading(5, 5));
        pulse.begin_tick();
        pulse.feel(reading(6, 5));
        assert_eq!(pulse.activity(), Some(Activity { cpu: true, io: false }));

        pulse.begin_tick();
        assert_eq!(pulse.activity(), None, "no reading arrived for this tick");
        pulse.feel(reading(6, 5));
        assert_eq!(pulse.activity(), Some(Activity { cpu: false, io: false }));
    }
}
