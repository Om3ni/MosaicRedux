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
use crate::ledger::{AfterStopSnapshot, Ledger, Operation, OperationKind, RefitRecord, SpawnedStub, StartStage};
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
    /// It waited for a SteamCMD already running from the install before launching its own: said
    /// once in the journal.
    waited: bool,
}

/// A start in its update stage.
fn pre_spawn(stage: StartStage) -> bool {
    matches!(stage, StartStage::Checking | StartStage::Snapshotting | StartStage::Updating | StartStage::Verifying)
}

impl Watchkeeper {
    /// Begins the update stage of the start `op_id`, just recorded as `checking`.
    pub(super) fn begin_refit(&mut self, op_id: &str) -> std::result::Result<(), WireError> {
        self.refitting = Some(Refitting { op_id: op_id.to_string(), asked: Ticks::now(), steamcmd: None, waited: false });
        match self.check_updates() {
            // A SteamCMD still running from the install: the check begins once it's done
            // (`drive`, the Checking stage).
            Err(error) if error.code == code::STEAMCMD_BUSY => {
                self.wait_for_steamcmd(op_id);
                Ok(())
            }
            other => other.map(|_| ()),
        }
    }

    /// Said once per start: it waits for a SteamCMD already running from the install.
    fn wait_for_steamcmd(&mut self, op_id: &str) {
        if let Some(refitting) = self.refitting.as_mut().filter(|refitting| !refitting.waited) {
            refitting.waited = true;
            self.record("steamcmd_waited", json!({"op_id": op_id, "why": "a SteamCMD is already running from this install"}));
        }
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
                    // A check that couldn't begin for a busy SteamCMD begins once it's done.
                    if !self.check_running() && self.last_check().is_none_or(|checked| checked.at.0 < asked.0) {
                        match self.check_updates() {
                            Ok(_) => {}
                            Err(error) if error.code == code::STEAMCMD_BUSY => return Ok(()),
                            Err(error) => return self.refit_failed(ledger, &operation, error),
                        }
                        return Ok(());
                    }
                    let Some(checked) = self.last_check().filter(|checked| checked.at.0 >= asked.0 && !self.check_running()) else { return Ok(()) };
                    let survey = checked.survey.clone();
                    let installed = crate::papers::server(&self.install).ok().flatten();
                    // The list's Workshop lines, and the mods added while they couldn't be
                    // downloaded: those are downloaded here too, and their lines added before the spawn.
                    let lines = super::quartermaster::workshop_wanted(&self.install, &self.quarters).unwrap_or_default();
                    let items = crate::papers::workshop(&self.install).unwrap_or_default();
                    // A laid install has no server yet: the whole server is the plan.
                    let fresh = self.unbuilt();
                    match refit::decide(installed.as_ref(), &lines, &items, &survey, fresh) {
                        Decision::CheckFailed(why) => {
                            // An update alone has nothing to go ahead with: it fails, said why.
                            if operation.kind == OperationKind::Update {
                                let error = WireError::new(code::UPDATE_CHECK_FAILED, format!("Nothing was updated: {why}")).with("op_id", &operation.op_id);
                                return self.refit_failed(ledger, &operation, error);
                            }
                            self.record("update_skipped", json!({"op_id": operation.op_id, "why": why}));
                            return self.refit_spawn(ledger, operation);
                        }
                        Decision::Nothing => return self.refit_spawn(ledger, operation),
                        Decision::Run(plan) => {
                            for warning in &plan.warnings {
                                self.record("update_warning", json!({"op_id": operation.op_id, "warning": warning}));
                            }
                            // Nothing to snapshot before a first download: there's no world.
                            operation.stage = if plan.found && !fresh { StartStage::Snapshotting } else { StartStage::Updating };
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
                        // One SteamCMD per install: one still running from it, such as a check's
                        // or one carrying an earlier download on after updating itself, finishes
                        // first (`docs/evidence/conan-steamcmd-relaunch-2026-12-23.md`).
                        if self.steamcmd_running() {
                            self.wait_for_steamcmd(&operation.op_id);
                            return Ok(());
                        }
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
                    // The one launched has exited; SteamCMD is done only once nothing runs from
                    // its folder (it may have carried on in another process).
                    if !exited || self.steamcmd_running() {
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
                            self.launch(&operation.op_id);
                            self.add_waiting_mods(&plan);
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
            && (alive(identity) || self.steamcmd_running())
        {
            return Ok(());
        }
        let verified = refit.plan.as_ref().filter(|_| refit.steamcmd.is_some()).map(|plan| self.verify_refit(plan));
        // An update alone, lost meanwhile: it ends with what the manifests say, nothing to resume.
        if operation.kind == OperationKind::Update {
            return match verified {
                Some(Ok(())) => {
                    self.launch(&operation.op_id);
                    self.refit_spawn(ledger, operation)
                }
                Some(Err(wrong)) => {
                    let error = WireError::new(code::UPDATE_FAILED, format!("The update didn't do what was asked: {}", wrong.join("; "))).with("op_id", &operation.op_id);
                    self.refit_failed(ledger, &operation, error)
                }
                None => {
                    let error = WireError::new(code::START_INTERRUPTED, "The update was interrupted before SteamCMD ran; nothing was downloaded").with("op_id", &operation.op_id);
                    self.refit_failed(ledger, &operation, error)
                }
            };
        }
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

    /// The update stage is over: the start's spawn, as it always was; or, for an update alone,
    /// its end, with what it did.
    fn refit_spawn(&mut self, ledger: Ledger, operation: Operation) -> crate::error::Result<()> {
        self.refitting = None;
        if operation.kind == OperationKind::Update {
            let refit = operation.refit.as_deref().cloned().unwrap_or_default();
            let updated = crate::protocol::Updated {
                server: refit.plan.as_ref().and_then(|plan| plan.server.clone()),
                workshop: refit.plan.as_ref().map_or(0, |plan| plan.workshop.len() as u32),
                snapshot: match refit.snapshot {
                    Some(AfterStopSnapshot::Taken(slot)) => Some(slot),
                    _ => None,
                },
            };
            let done = OpDone { op_id: operation.op_id.clone(), kind: OpKind::Update, outcome: OpOutcome::Ok(crate::protocol::OpResult::Updated(updated.clone())) };
            return self.end_update(ledger, done, json!({"op_id": operation.op_id, "server": updated.server, "workshop": updated.workshop}));
        }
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
        let facts = json!({"op_id": operation.op_id, "code": error.code, "message": error.message});
        if operation.kind == OperationKind::Update {
            let done = OpDone { op_id: operation.op_id.clone(), kind: OpKind::Update, outcome: OpOutcome::Err(error) };
            return self.end_update(ledger, done, facts);
        }
        let done = OpDone { op_id: operation.op_id.clone(), kind: OpKind::Start, outcome: OpOutcome::Err(error.clone()) };
        self.end_start(ledger, done, "update_failed", facts)
    }

    /// An update alone ends: its record goes, its outcome is said.
    fn end_update(&mut self, ledger: Ledger, done: OpDone, facts: serde_json::Value) -> crate::error::Result<()> {
        self.keep(Ledger { operation: None, ..ledger })?;
        self.record(if matches!(done.outcome, OpOutcome::Ok(_)) { "update_done" } else { "update_failed" }, facts);
        self.finish(done);
        Ok(())
    }

    /// The Update button: the update stage alone, while nothing runs from the install.
    pub(super) fn update(&mut self) -> std::result::Result<crate::protocol::UpdateRequested, WireError> {
        if let crate::ledger::Read::Fine(ledger) = &self.ledger
            && let Some(operation) = ledger.operation.as_deref().filter(|operation| operation.kind == OperationKind::Update)
        {
            return Ok(crate::protocol::UpdateRequested { op_id: operation.op_id.clone(), joined: true });
        }
        self.may_update().map_err(super::refusal)?;
        self.begin_update("update_requested")
    }

    /// A laid install's server downloaded into it (`build-plan.md`, amendment of 2026-12-24,
    /// decided points 1 to 4): the update operation, with the whole server as its plan and no
    /// snapshot, since there's no world yet. A failed or interrupted one leaves the folder as it is,
    /// and asking again resumes it.
    pub(super) fn provision(&mut self) -> std::result::Result<crate::protocol::UpdateRequested, WireError> {
        if let crate::ledger::Read::Fine(ledger) = &self.ledger
            && let Some(operation) = ledger.operation.as_deref().filter(|operation| operation.kind == OperationKind::Update)
        {
            return Ok(crate::protocol::UpdateRequested { op_id: operation.op_id.clone(), joined: true });
        }
        self.may_provision().map_err(super::refusal)?;
        self.begin_update("provision_requested")
    }

    /// The update operation on record, then its check begun.
    fn begin_update(&mut self, event: &str) -> std::result::Result<crate::protocol::UpdateRequested, WireError> {
        let current = ledger_fine(&self.ledger).map_err(super::refusal)?.clone();
        let ports = crate::standing_orders::read(&self.quarters).map_err(|error| error.wire().clone())?.ports;
        let op_id = super::new_op_id("update");
        let operation = Operation {
            op_id: op_id.clone(),
            kind: OperationKind::Update,
            requested_at: Ticks::now().to_string(),
            stage: StartStage::Checking,
            ports,
            stub: None,
            refit: Some(Box::default()),
        };
        self.keep(Ledger { operation: Some(Box::new(operation)), ..current }).map_err(|error| error.wire().clone())?;
        self.record(event, json!({"op_id": op_id}));
        self.begin_refit(&op_id)?;
        Ok(crate::protocol::UpdateRequested { op_id, joined: false })
    }

    /// Whether the Update button may run now: an install Steam's manifest records, and nothing
    /// running from it or under way (as for a start).
    pub(super) fn may_update(&self) -> std::result::Result<(), &'static str> {
        if self.unbuilt() {
            return Err(code::NOT_INSTALLED);
        }
        if !matches!(crate::papers::server(&self.install), Ok(Some(_))) {
            return Err(code::NOT_STEAM_INSTALL);
        }
        // A check already running is joined by the update's own check stage, never doubled.
        if self.update_on_record() {
            return Err(code::STEAMCMD_BUSY);
        }
        self.may_start()
    }

    /// SteamCMD for the plan, created suspended outside any job, with its identity read.
    pub(super) fn launch_steamcmd(&self, plan: &Plan) -> crate::error::Result<(SpawnedStub, spawn::Suspended)> {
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

    /// The Workshop mods asked for while the server ran, now downloaded by this start's update:
    /// their lines are added before the spawn, and they stop waiting. One that isn't there stays
    /// waiting, said in the journal.
    fn add_waiting_mods(&mut self, plan: &Plan) {
        let Ok(waiting) = crate::docket::workshop_adds(&self.quarters) else { return };
        let mut still = Vec::new();
        for id in waiting {
            let pak = plan.workshop.contains(&id).then(|| crate::papers::content_pak(&self.install, &id)).and_then(Result::ok).flatten();
            match pak.map(|pak| (self.append_mod_line(&pak), pak)) {
                Some((Ok(()), pak)) => self.record("workshop_mod_added", json!({"id": id, "path": pak.display().to_string()})),
                Some((Err(error), _)) => {
                    self.record("workshop_mod_failed", json!({"id": id, "code": error.code, "message": error.message}));
                    still.push(id);
                }
                None => still.push(id),
            }
        }
        if let Err(error) = crate::docket::keep_workshop_adds(&self.quarters, &still) {
            self.memoir.note(format!("watchkeeper: the waiting Workshop mods couldn't be updated: {error}"));
        }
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
impl Watchkeeper {
    /// Whether this install's SteamCMD still runs, in any of its processes
    /// (`steamcmd::running`). A scan that fails counts as running, said in the memoir: unknown is
    /// never idle.
    pub(super) fn steamcmd_running(&mut self) -> bool {
        match crate::steamcmd::running(&self.quarters) {
            Ok(running) => running,
            Err(error) => {
                self.memoir.note(format!("watchkeeper: whether SteamCMD runs couldn't be read, so it's taken as running: {error}"));
                true
            }
        }
    }
}

pub(super) fn alive(identity: &SpawnedStub) -> bool {
    let identity = ProcessIdentity { pid: identity.pid, image: identity.image.clone().into(), created: crate::identity::CreationTime::from_filetime(identity.created) };
    matches!(crate::identity::recheck(&identity), Ok(Recheck::Same | Recheck::Inaccessible) | Err(_))
}
