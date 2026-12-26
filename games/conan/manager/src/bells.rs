//! The bells: one restart countdown and its warnings (`conan-automation.md` §1 and the amendment
//! of 2026-12-25, the frozen app's flow). A countdown is armed with a length; each warning is
//! rung once as the countdown passes its time, and one already passed when the countdown arms is
//! never rung. A second reason joins the countdown and neither resets nor extends it. Time here is
//! the countdown the user set (`CLAUDE.md` §2): it decides when to ask for the restart, never
//! whether a process is well.
//!
//! Written for any game (the amendment's last item): nothing from this crate, so it moves to
//! `core/` as a file. Seconds are the caller's monotonic count; messages are the caller's words.

/// One warning: how long before the restart it's said, and what. `{t}` in the message becomes
/// the time left in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    pub at_seconds: u32,
    pub message: String,
}

/// The most warnings kept, and the latest one may come before the restart: a day.
pub const WARNINGS_MOST: usize = 20;
pub const WARNING_LATEST_SECONDS: u32 = 86_400;
/// The longest message, in characters.
pub const MESSAGE_MOST: usize = 200;

/// The countdown's length: the largest warning, 0 with none.
pub fn lead(warnings: &[Warning]) -> u32 {
    warnings.iter().map(|warning| warning.at_seconds).max().unwrap_or(0)
}

/// What's wrong with a warning list, if anything: the reason, in words.
pub fn fault(warnings: &[Warning]) -> Option<String> {
    if warnings.len() > WARNINGS_MOST {
        return Some(format!("at most {WARNINGS_MOST} warnings"));
    }
    for (index, warning) in warnings.iter().enumerate() {
        if warning.at_seconds == 0 || warning.at_seconds > WARNING_LATEST_SECONDS {
            return Some(format!("a warning comes between 1 second and 24 hours before the restart, not {} seconds", warning.at_seconds));
        }
        if warning.message.trim().is_empty() {
            return Some("a warning needs words".into());
        }
        if warning.message.chars().count() > MESSAGE_MOST || warning.message.chars().any(char::is_control) {
            return Some(format!("a warning is one line of at most {MESSAGE_MOST} characters"));
        }
        if warnings[..index].iter().any(|earlier| earlier.at_seconds == warning.at_seconds) {
            return Some(format!("two warnings at {} seconds", warning.at_seconds));
        }
    }
    None
}

/// `{t}` as the frozen app said it: "5 minutes", "1 minute", "30 seconds".
pub fn spoken(message: &str, at_seconds: u32) -> String {
    let left = if at_seconds >= 60 {
        let minutes = (at_seconds + 30) / 60;
        format!("{minutes} minute{}", if minutes == 1 { "" } else { "s" })
    } else {
        format!("{at_seconds} second{}", if at_seconds == 1 { "" } else { "s" })
    };
    message.replace("{t}", &left)
}

/// A countdown under way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Countdown<Reason> {
    ends_at: u64,
    rung: Vec<u32>,
    reasons: Vec<Reason>,
}

impl<Reason: PartialEq> Countdown<Reason> {
    /// Armed at `now` for `in_seconds`; the warnings already passed are marked rung, so a late or
    /// short countdown doesn't say them all at once.
    pub fn arm(now: u64, in_seconds: u64, warnings: &[Warning], reason: Reason) -> Countdown<Reason> {
        let rung = warnings.iter().map(|warning| warning.at_seconds).filter(|at| u64::from(*at) > in_seconds).collect();
        Countdown { ends_at: now.saturating_add(in_seconds), rung, reasons: vec![reason] }
    }

    /// Seconds left at `now`.
    pub fn left(&self, now: u64) -> u64 {
        self.ends_at.saturating_sub(now)
    }

    pub fn done(&self, now: u64) -> bool {
        now >= self.ends_at
    }

    /// The warnings to say at `now`, each once, in order, with `{t}` spoken.
    pub fn ring(&mut self, now: u64, warnings: &[Warning]) -> Vec<String> {
        let left = self.left(now);
        let mut due: Vec<&Warning> = warnings.iter().filter(|warning| u64::from(warning.at_seconds) >= left && !self.rung.contains(&warning.at_seconds)).collect();
        due.sort_by_key(|warning| std::cmp::Reverse(warning.at_seconds));
        self.rung.extend(due.iter().map(|warning| warning.at_seconds));
        due.into_iter().map(|warning| spoken(&warning.message, warning.at_seconds)).collect()
    }

    /// Another reason for the same restart: added once, the end unchanged.
    pub fn join(&mut self, reason: Reason) {
        if !self.reasons.contains(&reason) {
            self.reasons.push(reason);
        }
    }

    pub fn reasons(&self) -> &[Reason] {
        &self.reasons
    }

    /// Ends the countdown now: the rest is skipped (nobody is on to warn).
    pub fn end_now(&mut self, now: u64) {
        self.ends_at = self.ends_at.min(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frozen() -> Vec<Warning> {
        [300, 120, 60, 30, 10].into_iter().map(|at_seconds| Warning { at_seconds, message: "Server restarting in {t}.".into() }).collect()
    }

    #[test]
    fn each_warning_is_rung_once_as_the_countdown_passes_it() {
        let warnings = frozen();
        assert_eq!(lead(&warnings), 300);
        let mut countdown = Countdown::arm(1000, 300, &warnings, "slot");
        assert_eq!(countdown.ring(1000, &warnings), ["Server restarting in 5 minutes."]);
        assert!(countdown.ring(1100, &warnings).is_empty());
        assert_eq!(countdown.ring(1180, &warnings), ["Server restarting in 2 minutes."]);
        assert_eq!(countdown.ring(1275, &warnings), ["Server restarting in 1 minute.", "Server restarting in 30 seconds."], "a look that came late says both, in order");
        assert!(!countdown.done(1299));
        assert_eq!(countdown.ring(1295, &warnings), ["Server restarting in 10 seconds."]);
        assert!(countdown.done(1300));
        assert_eq!(countdown.left(1400), 0);
    }

    #[test]
    fn a_short_countdown_skips_the_warnings_already_passed_and_a_reason_joins_without_extending() {
        let warnings = frozen();
        let mut countdown = Countdown::arm(0, 90, &warnings, "update");
        assert_eq!(countdown.ring(0, &warnings), Vec::<String>::new(), "none is due yet: 2 and 5 minutes are past");
        assert_eq!(countdown.ring(30, &warnings), ["Server restarting in 1 minute."]);
        countdown.join("slot");
        countdown.join("update");
        assert_eq!(countdown.reasons(), ["update", "slot"]);
        assert_eq!(countdown.left(30), 60);
        countdown.end_now(31);
        assert!(countdown.done(31));
    }

    #[test]
    fn a_warning_list_is_checked_before_it_s_kept() {
        assert_eq!(fault(&frozen()), None);
        assert_eq!(fault(&[]), None, "no warnings: the restart arms just before its time");
        let bad = |at_seconds, message: &str| vec![Warning { at_seconds, message: message.into() }];
        assert!(fault(&bad(0, "x")).is_some());
        assert!(fault(&bad(86_401, "x")).is_some());
        assert!(fault(&bad(60, "  ")).is_some());
        assert!(fault(&bad(60, "two\nlines")).is_some());
        assert!(fault(&[bad(60, "a"), bad(60, "b")].concat()).is_some());
        assert_eq!(spoken("Hide! {t}", 1), "Hide! 1 second");
        assert_eq!(spoken("{t} left", 90), "2 minutes left");
    }
}
