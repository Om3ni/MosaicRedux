//! Refitting: a start's update stage, driven look by look (`conan-automation.md`, A4.2c's
//! contract; `conan-recovery.md` §4.6). Checking (the quartermaster's survey) → snapshotting
//! (only when something was found) → updating (the install's own SteamCMD, created suspended and
//! recorded before it runs, detached so it outlives the Overwatch) → verifying (the manifests,
//! never the exit code) → the spawn. Each stage is on record before its side effect. A start
//! this Overwatch didn't drive (it was lost meanwhile) is never carried on to a spawn: a SteamCMD
//! still running is watched to its end and its work verified, then Start is offered (D6).

use mosaic_core::conduit::Error as WireError;
use serde_json::json;

use super::{Watchkeeper, ledger_fine};
use crate::calendar::Ticks;
use crate::hold::{Hold, Trigger};
use crate::identity::{ProcessIdentity, Recheck};
use crate::ledger::{AfterStopSnapshot, Ledger, Operation, RefitRecord, SpawnedStub, StartStage};
use crate::os::process::Process;
use crate::os::spawn;
use crate::protocol::{OpDone, OpKind, OpOutcome, code};
use crate::refit::{self, Decision, Plan};

/// The start whose update stage this Overwatch drives, and when it asked for the check.
pub(super) struct Refitting {
    op_id: String,
    asked: Ticks,
    /// The SteamCMD it launched, watched by its handle until it exits.
    steamcmd: Option<Process>,
}

/// A start in its update stage.
fn pre_spawn(stage: StartStage) -> bool {
    matches!(stage, StartStage::Checking | StartStage::Snapshotting | StartStage::Updating | StartStage::Verifying)
}

impl Watchkeeper {
    /// Begins the update stage of the start `op_id`, just recorded as `checking`.
    pub(super) fn begin_refit(&mut self, op_id: &str) -> std::result::Result<(), WireError> {
        self.refitting = Some(Refitting { op_id: op_id.to_string(), asked: Ticks::now(), steamcmd: None });
        self.check_updates()?;
        Ok(())
    }

    /// At each look: the start's update stage moved on as far as its facts allow.
    pub(super) fn advance_refit(&mut self) {
        let Ok(ledger) = ledger_fine(&self.ledger) else { return };
        let ledger = ledger.clone();
        let Some(operation) = ledger.operation.as_deref().filter(|operation| pre_spawn(operation.stage)).cloned() else {
            self.refitting = None;
            return;
        };
        let ours = self.refitting.as_ref().is_some_and(|refitting| refitting.op_id == operation.op_id);
        let outcome = if ours { self.drive(ledger, operation) } else { self.refit_lost(ledger, operation) };
        if let Err(error) = outcome {
            self.memoir.note(format!("watchkeeper: the update stage couldn't be recorded: {error}"));
            self.ledger_failure = Some(error.to_string());
        }
    }

    fn drive(&mut self, ledger: Ledger, mut operation: Operation) -> crate::error::Result<()> {
        let mut refit = operation.refit.clone().map(|refit| *refit).unwrap_or_default();
        loop {
            match operation.stage {
                StartStage::Checking => {
                    let asked = self.refitting.as_ref().map_or(Ticks(0), |refitting| refitting.asked);
                    let Some(checked) = self.last_check().filter(|checked| checked.at.0 >= asked.0 && !self.check_running()) else { return Ok(()) };
                    let survey = checked.survey.clone();
                    let installed = crate::papers::server(&self.install).ok().flatten();
                    let lines = super::quartermaster::workshop_lines(&self.install).unwrap_or_default();
                    let items = crate::papers::workshop(&self.install).unwrap_or_default();
                    match refit::decide(installed.as_ref(), &lines, &items, &survey) {
                        Decision::CheckFailed(why) => {
                            self.record("update_skipped", json!({"op_id": operation.op_id, "why": why}));
                            return self.refit_spawn(ledger, operation);
                        }
                        Decision::Nothing => return self.refit_spawn(ledger, operation),
                        Decision::Run(plan) => {
                            for warning in &plan.warnings {
                                self.record("update_warning", json!({"op_id": operation.op_id, "warning": warning}));
                            }
                            operation.stage = if plan.found { StartStage::Snapshotting } else { StartStage::Updating };
                            refit.plan = Some(plan);
                            self.keep_refit(&ledger, &mut operation, &refit)?;
                        }
                    }
                }
                StartStage::Snapshotting => {
                    let slot = Hold::of(&self.install).free_name(Trigger::BeforeUpdate, Ticks::now())?;
                    let install = self.install.clone();
                    let taken = Hold::of(&install).capture(&slot, Trigger::BeforeUpdate, &operation.op_id, None, || crate::census::world_occupied(&install));
                    match taken {
                        Ok(slot) => {
                            self.record("before_update_snapshot", json!({"op_id": operation.op_id, "slot": slot.name}));
                            refit.snapshot = Some(AfterStopSnapshot::Taken(slot.name));
                            operation.stage = StartStage::Updating;
                            self.keep_refit(&ledger, &mut operation, &refit)?;
                        }
                        Err(error) => {
                            // No snapshot, no update (`CLAUDE.md` §4); the server starts on the
                            // installed build (amendment of 2026-11-18, item 5).
                            self.record("update_skipped", json!({"op_id": operation.op_id, "why": format!("the before-update snapshot failed: {error}")}));
                            return self.refit_spawn(ledger, operation);
                        }
                    }
                }
                StartStage::Updating => {
                    let Some(plan) = refit.plan.clone() else { return self.refit_spawn(ledger, operation) };
                    if refit.steamcmd.is_none() {
                        match self.launch_steamcmd(&plan) {
                            Ok((identity, process)) => {
                                refit.steamcmd = Some(identity.clone());
                                // On record before it runs (§4.6).
                                if let Err(error) = self.keep_refit(&ledger, &mut operation, &refit) {
                                    let _ = process.abandon();
                                    return Err(error);
                                }
                                if let Err(error) = process.resume() {
                                    return self.refit_failed(ledger, &operation, error.wire().clone());
                                }
                                self.record("steamcmd_started", json!({"op_id": operation.op_id, "pid": identity.pid, "server": plan.server, "workshop": plan.workshop.len()}));
                                if let Some(refitting) = &mut self.refitting {
                                    refitting.steamcmd = Some(process.into_process());
                                }
                            }
                            Err(error) => return self.refit_failed(ledger, &operation, error.wire().clone()),
                        }
                    }
                    let exited = match self.refitting.as_ref().and_then(|refitting| refitting.steamcmd.as_ref()) {
                        Some(process) => process.has_exited().unwrap_or(false),
                        None => refit.steamcmd.as_ref().is_some_and(|identity| !alive(identity)),
                    };
                    if !exited {
                        return Ok(());
                    }
                    operation.stage = StartStage::Verifying;
                    self.keep_refit(&ledger, &mut operation, &refit)?;
                }
                StartStage::Verifying => {
                    let Some(plan) = refit.plan.clone() else { return self.refit_spawn(ledger, operation) };
                    match self.verify_refit(&plan) {
                        Ok(()) => {
                            self.record("update_verified", json!({"op_id": operation.op_id, "server": plan.server, "workshop": plan.workshop.len()}));
                            return self.refit_spawn(ledger, operation);
                        }
                        Err(wrong) => {
                            let error = WireError::new(code::UPDATE_FAILED, format!("The update didn't do what was asked: {}", wrong.join("; ")))
                                .with("op_id", &operation.op_id);
                            return self.refit_failed(ledger, &operation, error);
                        }
                    }
                }
                _ => return Ok(()),
            }
        }
    }

    /// A start's update stage this Overwatch didn't drive: it was lost meanwhile. A SteamCMD
    /// still running is watched; once it's gone, its work is verified and journaled, and the
    /// start is ended, interrupted, with Start offered (D6: a manual start isn't resumed).
    fn refit_lost(&mut self, ledger: Ledger, operation: Operation) -> crate::error::Result<()> {
        let refit = operation.refit.as_deref().cloned().unwrap_or_default();
        if operation.stage == StartStage::Updating
            && let Some(identity) = &refit.steamcmd
            && alive(identity)
        {
            return Ok(());
        }
        let verified = refit.plan.as_ref().filter(|_| refit.steamcmd.is_some()).map(|plan| self.verify_refit(plan));
        let why = match &verified {
            Some(Ok(())) => "the Overwatch was lost during the start's update; the update verified, and Start is offered",
            Some(Err(_)) => "the Overwatch was lost during the start's update; the update didn't verify, and Start checks again",
            None => "the Overwatch was lost during the start's update stage, and a start is never resumed from there",
        };
        let error = WireError::new(code::START_INTERRUPTED, format!("The start was interrupted: {why}")).with("op_id", &operation.op_id);
        let done = OpDone { op_id: operation.op_id.clone(), kind: OpKind::Start, outcome: OpOutcome::Err(error) };
        let wrong = verified.and_then(Result::err);
        self.end_start(ledger, done, "start_interrupted", json!({"op_id": operation.op_id, "stage": operation.stage, "why": why, "unverified": wrong}))
    }

    fn keep_refit(&mut self, ledger: &Ledger, operation: &mut Operation, refit: &RefitRecord) -> crate::error::Result<()> {
        operation.refit = Some(Box::new(refit.clone()));
        self.keep(Ledger { operation: Some(Box::new(operation.clone())), ..ledger.clone() })?;
        self.record("start_stage", json!({"op_id": operation.op_id, "stage": operation.stage}));
        Ok(())
    }

    /// The update stage is over: the start's spawn, as it always was.
    fn refit_spawn(&mut self, ledger: Ledger, operation: Operation) -> crate::error::Result<()> {
        self.refitting = None;
        let current = Ledger { operation: None, ..ledger.clone() };
        if let Err(error) = self.spawn_start(current, ledger, operation.clone(), Vec::new()) {
            // The spawn rolled the record back; the start's outcome is said here, since the
            // caller who asked for it was answered long ago.
            let now = ledger_fine(&self.ledger).map_err(|why| crate::error::Error::new(crate::error::Code::DataFolder, why.to_string()))?.clone();
            let done = OpDone { op_id: operation.op_id.clone(), kind: OpKind::Start, outcome: OpOutcome::Err(error.clone()) };
            return self.end_start(now, done, "start_failed", json!({"op_id": operation.op_id, "code": error.code, "message": error.message}));
        }
        Ok(())
    }

    fn refit_failed(&mut self, ledger: Ledger, operation: &Operation, error: WireError) -> crate::error::Result<()> {
        self.refitting = None;
        let done = OpDone { op_id: operation.op_id.clone(), kind: OpKind::Start, outcome: OpOutcome::Err(error.clone()) };
        self.end_start(ledger, done, "update_failed", json!({"op_id": operation.op_id, "code": error.code, "message": error.message}))
    }

    /// SteamCMD for the plan, created suspended outside any job, with its identity read.
    fn launch_steamcmd(&self, plan: &Plan) -> crate::error::Result<(SpawnedStub, spawn::Suspended)> {
        let program = crate::steamcmd::ready(&self.quarters)?;
        let branch = crate::standing_orders::read(&self.quarters)?.branch;
        let arguments = crate::steamcmd::download_arguments(self.install.root(), branch, plan)?;
        let folder = program.parent().map(std::path::Path::to_path_buf).unwrap_or_else(|| self.quarters.dir().to_path_buf());
        let suspended = spawn::suspended(&program, &arguments, &folder)?;
        match suspended.in_job() {
            Ok(false) => {}
            Ok(true) => {
                let _ = suspended.abandon();
                return Err(spawn::job_holds_children());
            }
            Err(error) => {
                let _ = suspended.abandon();
                return Err(error);
            }
        }
        let process = suspended.process();
        let identity = SpawnedStub { pid: process.pid(), created: process.times()?.created, image: program.display().to_string(), thread: suspended.thread_id() };
        Ok((identity, suspended))
    }

    fn verify_refit(&self, plan: &Plan) -> std::result::Result<(), Vec<String>> {
        let server = crate::papers::server(&self.install).map_err(|error| vec![error.message().to_string()])?;
        let items = crate::papers::workshop(&self.install).map_err(|error| vec![error.message().to_string()])?;
        refit::verify(plan, server.as_ref(), &items)
    }

    /// Whether a start's update is on record with its SteamCMD launched: no other SteamCMD may
    /// run for the install until that start's update stage is over.
    pub(super) fn update_on_record(&self) -> bool {
        matches!(&self.ledger, crate::ledger::Read::Fine(ledger) if ledger.operation.as_deref().is_some_and(|operation| {
            operation.stage == StartStage::Updating && operation.refit.as_deref().is_some_and(|refit| refit.steamcmd.is_some())
        }))
    }

    /// Whether the start's update stage is downloading now: the state Updating.
    pub(super) fn updating(&self) -> bool {
        matches!(&self.ledger, crate::ledger::Read::Fine(ledger) if ledger.operation.as_deref().is_some_and(|operation| operation.stage == StartStage::Updating))
    }
}

/// Whether the recorded SteamCMD is still the same running process (`CLAUDE.md` §2: identity,
/// never the image name). One Windows won't let this user check is taken as running: a second
/// SteamCMD is never started beside a first (§4.6).
fn alive(identity: &SpawnedStub) -> bool {
    let identity = ProcessIdentity { pid: identity.pid, image: identity.image.clone().into(), created: crate::identity::CreationTime::from_filetime(identity.created) };
    matches!(crate::identity::recheck(&identity), Ok(Recheck::Same | Recheck::Inaccessible) | Err(_))
}
