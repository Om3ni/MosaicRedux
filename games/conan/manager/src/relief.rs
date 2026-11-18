//! The relief: a restart, one run standing down and the next standing up, as a watch is
//! relieved (`conan-lifecycle.md` §5; `conan-recovery.md` §4.3 and its amendment of 2026-11-08,
//! slice 4.3 opening). A restart is an ordinary stop, verified, then an ordinary start, each
//! with its own record and `op_id`; the relief decides only whether the start follows, and how
//! the restart ends. Pure: the watchkeeper reads the facts, makes the writes and says the outcome.
//!
//! - No verified stop, no start: the restart halts, and the server stays stopped.
//! - A manual restart whose Overwatch was lost before its start began is never continued (D6,
//!   extended). Every restart is manual until slice 10.1.
//! - A start already begun is seen to its end as any start is (D5), and the restart ends with it.

use mosaic_core::conduit::Error as WireError;

use crate::census::Role;
use crate::ledger::{ExitRecord, RestartRecord, RestartStage};
use crate::protocol::{ExitFacts, OpDone, OpKind, OpOutcome, OpResult, Restarted, code};
use crate::reckoning::{ExitClass, Verdict};

/// What a restart does at a look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Nothing yet: its stop or its start is under way, or the install hasn't emptied.
    Wait,
    /// Begin its start. Its start's own guard and preflight still judge the install.
    Start,
    /// Its Overwatch was lost before its start began: it ends, and no start follows.
    Interrupt,
}

/// The restart's next step. `ours`: this Overwatch process recorded it, so it has watched its
/// stop throughout. `verdict` is the install's state at the latest look.
pub fn next(restart: &RestartRecord, verdict: &Verdict, ours: bool) -> Step {
    match (restart.stage, ours) {
        (RestartStage::Stopping | RestartStage::Stopped, false) => Step::Interrupt,
        (RestartStage::Stopping, true) | (RestartStage::Starting, _) => Step::Wait,
        (RestartStage::Stopped, true) => match verdict {
            Verdict::Stopped => Step::Start,
            // The old run's stub, exiting: it goes in the same 0.5 s sample as its server in
            // every observed stop (`conan-official-launcher-shutdown.md`). A process fact is
            // waited for, never a time.
            Verdict::Foreign(seen) if seen.role == Role::Stub => Step::Wait,
            Verdict::Unknown(_) => Step::Wait,
            // Something else holds the install: the start's own guard refuses it, and says why.
            _ => Step::Start,
        },
    }
}

/// How a restart's stop left it.
#[derive(Debug, Clone, PartialEq)]
pub enum AfterStop {
    /// Verified: the restart, recorded `stopped` in the same write as the stop's outcome. Its
    /// start follows.
    StartFollows(RestartRecord),
    /// Not verified: the restart has ended, and the server stays stopped.
    Halted(OpDone),
}

/// The restart's stop has ended its run, as `stopped` says.
pub fn after_stop(restart: &RestartRecord, stopped: &ExitFacts) -> AfterStop {
    if stopped.class == ExitClass::StoppedByMosaic {
        return AfterStop::StartFollows(RestartRecord { stage: RestartStage::Stopped, ..restart.clone() });
    }
    let why = stopped.reason.as_deref().map(|reason| format!(", {reason}")).unwrap_or_default();
    let mut error = WireError::new(
        code::RESTART_HALTED,
        format!("The restart's stop wasn't verified ({}{why}), so the server wasn't started again", stopped.class.as_str()),
    )
    .with("stop", &restart.stop)
    .with("class", stopped.class.as_str());
    if let Some(reason) = &stopped.reason {
        error = error.with("reason", reason);
    }
    AfterStop::Halted(ended(restart, OpOutcome::Err(error)))
}

/// A start has ended with `start`. If it was the restart's, the restart ends with it, and the
/// record the caller writes no longer holds it: the restart to keep, and the restart's outcome.
/// `last_exit` is the ledger's, which holds how the restart's stop ended its run.
pub fn after_start(
    restart: Option<&RestartRecord>,
    start: &OpDone,
    last_exit: Option<&ExitRecord>,
) -> (Option<RestartRecord>, Option<OpDone>) {
    let Some(restart) = restart.filter(|restart| restart.start.as_deref() == Some(start.op_id.as_str())) else {
        return (restart.cloned(), None);
    };
    let outcome = match &start.outcome {
        OpOutcome::Ok(OpResult::Started(started)) => match last_exit.filter(|exit| exit.op_id.as_deref() == Some(restart.stop.as_str())) {
            Some(stopped) => OpOutcome::Ok(OpResult::Restarted(Restarted { stopped: ExitFacts::from(stopped), started: started.clone() })),
            // Its stop's outcome is gone from the record: success can't be shown without it.
            None => OpOutcome::Err(
                WireError::new(code::RESTART_START_FAILED, "The restart's server is ready, but how its stop ended is no longer on record")
                    .with("start", &start.op_id)
                    .with("stop", &restart.stop),
            ),
        },
        OpOutcome::Ok(_) => OpOutcome::Err(WireError::new(code::RESTART_START_FAILED, "The restart's start ended with another operation's result").with("start", &start.op_id)),
        OpOutcome::Err(error) => OpOutcome::Err(start_failure(Some(&start.op_id), error)),
    };
    (None, Some(ended(restart, outcome)))
}

/// The restart's start was refused or failed before it was recorded, or as it was: `error` says
/// why. The server stays stopped.
pub fn start_refused(restart: &RestartRecord, error: &WireError) -> OpDone {
    ended(restart, OpOutcome::Err(start_failure(None, error)))
}

/// A stop or a force (`by`) took the restart's place (amendment of 2026-11-08, slice 4.3
/// opening, item 3).
pub fn abandoned(restart: &RestartRecord, by: &str) -> OpDone {
    let error = WireError::new(code::RESTART_ABANDONED, format!("The restart gave way to {by}; nothing will start the server again"))
        .with("by", by)
        .with("stage", restart.stage.as_str());
    ended(restart, OpOutcome::Err(error))
}

/// Found at reconciliation before its start began (D6, extended).
pub fn interrupted(restart: &RestartRecord) -> OpDone {
    let error = WireError::new(
        code::RESTART_INTERRUPTED,
        "The Overwatch was lost before the restart's start began; Start not resumed automatically. Start the server to finish it",
    )
    .with("stage", restart.stage.as_str())
    .with("stop", &restart.stop);
    ended(restart, OpOutcome::Err(error))
}

fn start_failure(start: Option<&str>, error: &WireError) -> WireError {
    let mut failure = WireError::new(
        code::RESTART_START_FAILED,
        format!("The restart's stop was verified, but its start didn't bring the server up: {}", error.message),
    )
    .with("code", &error.code);
    if let Some(start) = start {
        failure = failure.with("start", start);
    }
    failure
}

fn ended(restart: &RestartRecord, outcome: OpOutcome) -> OpDone {
    OpDone { op_id: restart.op_id.clone(), kind: OpKind::Restart, outcome }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Started;
    use crate::reckoning::{Sighting, Unknown};

    fn restart(stage: RestartStage) -> RestartRecord {
        RestartRecord {
            op_id: "restart-1".into(),
            requested_at: "2026-11-08T00:00:00.0000000Z".into(),
            stage,
            stop: "stop-1".into(),
            start: (stage == RestartStage::Starting).then(|| "start-1".to_string()),
        }
    }

    fn seen(role: Role) -> Sighting {
        Sighting { pid: 6, created: 1, image: "x".into(), role, parent: 0, started_by_stub: false, control_window: false, udp_ports: vec![], cpu_used: true }
    }

    fn exit(class: ExitClass, reason: Option<&str>) -> ExitFacts {
        ExitFacts {
            class,
            reason: reason.map(str::to_string),
            pid: 7,
            created: "2026-11-08T00:00:00.0000000Z".into(),
            exit_code: Some(0),
            recoverable: false,
            observed: "2026-11-08T00:01:00.0000000Z".into(),
            op_id: Some("stop-1".into()),
            crash_record: None,
            snapshot: None,
            restore_offer: None,
        }
    }

    fn started() -> Started {
        Started { pid: 9, created: "2026-11-08T00:02:00.0000000Z".into(), game_port: Some(7777), query_port: Some(27015), ports_as_asked: true }
    }

    fn error_of(done: &OpDone) -> &WireError {
        match &done.outcome {
            OpOutcome::Err(error) => error,
            OpOutcome::Ok(result) => panic!("expected an error, got {result:?}"),
        }
    }

    #[test]
    fn only_the_overwatch_that_recorded_a_restart_ever_starts_its_server() {
        for stage in [RestartStage::Stopping, RestartStage::Stopped] {
            // D6, extended: found by another Overwatch before its start began.
            assert_eq!(next(&restart(stage), &Verdict::Stopped, false), Step::Interrupt, "{stage:?}");
        }
        assert_eq!(next(&restart(RestartStage::Stopping), &Verdict::Stopping, true), Step::Wait, "its stop is under way");
        // A start already begun is seen through by whichever Overwatch finds it (D5).
        assert_eq!(next(&restart(RestartStage::Starting), &Verdict::Starting, false), Step::Wait);
        assert_eq!(next(&restart(RestartStage::Starting), &Verdict::Starting, true), Step::Wait);
    }

    #[test]
    fn a_verified_stop_s_start_follows_once_nothing_runs_from_the_install() {
        let stopped = restart(RestartStage::Stopped);
        assert_eq!(next(&stopped, &Verdict::Stopped, true), Step::Start);
        // The old stub, still exiting, and facts that don't settle it, are waited for.
        assert_eq!(next(&stopped, &Verdict::Foreign(seen(Role::Stub)), true), Step::Wait);
        assert_eq!(next(&stopped, &Verdict::Unknown(Unknown::FactsUnreadable), true), Step::Wait);
        // A server someone else started is left to the start's guard, which refuses it.
        assert_eq!(next(&stopped, &Verdict::Foreign(seen(Role::Server)), true), Step::Start);
    }

    #[test]
    fn no_verified_stop_no_start() {
        let stopping = restart(RestartStage::Stopping);
        let verified = after_stop(&stopping, &exit(ExitClass::StoppedByMosaic, None));
        assert_eq!(verified, AfterStop::StartFollows(RestartRecord { stage: RestartStage::Stopped, ..stopping.clone() }));
        for (class, reason) in [
            (ExitClass::StoppedUnverified, Some("wal_left_behind")),
            (ExitClass::StoppedUnverified, Some("exit_unclean")),
            (ExitClass::StoppedUnverified, Some("forced")),
        ] {
            let AfterStop::Halted(halted) = after_stop(&stopping, &exit(class, reason)) else { panic!("{reason:?} must halt") };
            assert_eq!((halted.op_id.as_str(), halted.kind), ("restart-1", OpKind::Restart));
            let error = error_of(&halted);
            assert_eq!(error.code, code::RESTART_HALTED);
            assert_eq!((error.params.get("class").map(String::as_str), error.params.get("reason").map(String::as_str)), (Some("stopped_unverified"), reason));
        }
    }

    #[test]
    fn a_restart_ends_with_its_own_start_and_carries_how_its_stop_ended() {
        let starting = restart(RestartStage::Starting);
        let stop_record = ExitRecord {
            class: ExitClass::StoppedByMosaic,
            reason: None,
            pid: 7,
            created: 134_000_000_000_000_000,
            exit_code: Some(0),
            recoverable: false,
            observed: 134_000_000_100_000_000,
            op_id: Some("stop-1".into()),
            crash_record: None,
            snapshot: None,
            restore_offer: None,
        };
        let ready = OpDone { op_id: "start-1".into(), kind: OpKind::Start, outcome: OpOutcome::Ok(OpResult::Started(started())) };
        let (kept, done) = after_start(Some(&starting), &ready, Some(&stop_record));
        assert_eq!(kept, None, "the restart's record goes with its start's");
        let done = done.expect("the restart ends");
        let OpOutcome::Ok(OpResult::Restarted(restarted)) = &done.outcome else { panic!("{done:?}") };
        assert_eq!((restarted.stopped.class, restarted.started.pid), (ExitClass::StoppedByMosaic, 9));

        // Success is never shown without the stop's outcome on record.
        let (_, done) = after_start(Some(&starting), &ready, None);
        assert_eq!(error_of(&done.expect("ends")).code, code::RESTART_START_FAILED);

        let failed = OpDone { op_id: "start-1".into(), kind: OpKind::Start, outcome: OpOutcome::Err(WireError::new(code::START_FAILED, "it died")) };
        let (_, done) = after_start(Some(&starting), &failed, Some(&stop_record));
        let error = error_of(done.as_ref().expect("ends")).clone();
        assert_eq!((error.code.as_str(), error.params.get("code").map(String::as_str), error.params.get("start").map(String::as_str)), (code::RESTART_START_FAILED, Some(code::START_FAILED), Some("start-1")));

        // Another start's end leaves the restart as it is.
        let other = OpDone { op_id: "start-9".into(), ..ready };
        assert_eq!(after_start(Some(&starting), &other, Some(&stop_record)), (Some(starting), None));
    }

    #[test]
    fn a_restart_that_gives_way_or_is_found_interrupted_says_so() {
        let stopping = restart(RestartStage::Stopping);
        let given = abandoned(&stopping, "stop-1");
        assert_eq!((error_of(&given).code.as_str(), error_of(&given).params.get("by").map(String::as_str)), (code::RESTART_ABANDONED, Some("stop-1")));
        let found = interrupted(&restart(RestartStage::Stopped));
        assert_eq!((error_of(&found).code.as_str(), error_of(&found).params.get("stage").map(String::as_str)), (code::RESTART_INTERRUPTED, Some("stopped")));
        let refused = start_refused(&restart(RestartStage::Stopped), &WireError::new(code::PORT_IN_USE, "held"));
        assert_eq!(error_of(&refused).params.get("code").map(String::as_str), Some(code::PORT_IN_USE));
        assert_eq!(error_of(&refused).params.get("start"), None, "no start was recorded");
    }
}
