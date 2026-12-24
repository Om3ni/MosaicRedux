//! The watchkeeper's half of the hold: when the world may be touched, and the records that
//! make a mount or a wipe survive an interruption (`conan-saves.md`, `conan-recovery.md`
//! §4.4–4.5, and their amendments of 2026-11-18). The file work is `hold`'s; the rules and
//! the ledger are here, on the watchkeeper's thread, so one owner answers "is it safe to
//! touch the world?" (`CLAUDE.md` §6.2).
//!
//! A Start asked for while any of this runs waits in the order queue and begins when it ends:
//! queued, never refused (saves amendment of 2026-11-18, item 4).

use mosaic_core::conduit::{Error as WireError, code as conduit_code};
use serde_json::json;

use super::{Watchkeeper, ledger_fine, new_op_id, refusal};
use crate::assay::{self, Assay};
use crate::calendar::Ticks;
use crate::census;
use crate::error::Code;
use crate::hold::{Hold, KEEP_AFTER_STOP, Source, Trigger};
use crate::ledger::{AfterStopSnapshot, ExitRecord, Ledger, Read as LedgerRead, RestoreOffer, Stowage, StowageKind, StowageStage};
use crate::protocol::{
    AssayFacts, CaptureParams, Captured, ConanBackupFacts, DeleteSlotParams, MountParams, Mounted, NotASlot, RestoreDismissed, SlotDeleted, SlotFacts, Slots,
    WipeParams, Wiped, code,
};
use crate::reckoning::{ExitClass, Verdict};

type Answer<T> = std::result::Result<T, WireError>;

impl Watchkeeper {
    // ---- guards ----------------------------------------------------------------------

    /// Whether the world may be touched now: the ledger reads, nothing of Mosaic's is under way,
    /// and no server runs from the install. The one answer every capture, mount and wipe asks
    /// (`CLAUDE.md` §6.2). A halted mount stands in the way of everything but a mount.
    pub(super) fn may_touch_world(&self, kind: Option<StowageKind>) -> std::result::Result<(), &'static str> {
        if self.unbuilt() {
            return Err(code::NOT_INSTALLED);
        }
        let ledger = ledger_fine(&self.ledger)?;
        if let Some(stowage) = &ledger.stowage {
            let fills_it = kind == Some(StowageKind::Mount) && stowage.kind == StowageKind::Mount && stowage.stage == StowageStage::Placing;
            if !fills_it {
                return Err(interrupted(stowage));
            }
        }
        if ledger.restart.is_some() {
            return Err(code::RESTARTING);
        }
        if ledger.fetch.is_some() {
            return Err(code::STEAMCMD_BUSY);
        }
        if let Some(operation) = &ledger.operation {
            return Err(if operation.kind == crate::ledger::OperationKind::Update { code::UPDATING } else { code::STARTING });
        }
        if ledger.stop.is_some() {
            return Err(code::STOPPING);
        }
        match self.verdict.beneath() {
            // A run still on record hasn't had its exit classified: it isn't over yet.
            Verdict::Stopped if ledger.run.is_some() => Err(code::ALREADY_RUNNING),
            Verdict::Stopped => Ok(()),
            Verdict::Foreign(_) => Err(code::INSTALL_IN_USE),
            Verdict::Starting | Verdict::Running | Verdict::Stalled(_) => Err(code::ALREADY_RUNNING),
            Verdict::Stopping => Err(code::STOPPING),
            outside @ Verdict::StoppingOutsideMosaic => Err(outside.activity()),
            Verdict::Unknown(why) => Err(why.code()),
        }
    }

    /// A mount or wipe on record keeps every start out (`mount_interrupted`,
    /// `wipe_interrupted`): a start would make a fresh world over a place the user hasn't filled.
    pub(super) fn stowage_blocks_start(&self) -> std::result::Result<(), &'static str> {
        match &ledger_fine(&self.ledger)?.stowage {
            Some(stowage) => Err(interrupted(stowage)),
            None => Ok(()),
        }
    }

    // ---- the after-stop snapshot -----------------------------------------------------

    /// Whether an exit's world gets the after-stop snapshot: a stop Mosaic verified, or a clean
    /// exit from outside Mosaic (saves §3.4; amendment of 2026-11-18, item 5).
    pub(super) fn snapshot_due(class: ExitClass) -> Option<AfterStopSnapshot> {
        matches!(class, ExitClass::StoppedByMosaic | ExitClass::StoppedOutsideMosaic).then_some(AfterStopSnapshot::Pending)
    }

    /// A clean exit's snapshot (saves amendment of 2026-11-18, items 3 and 5), taken the moment
    /// its exit is recorded, so the stop's outcome, the snapshot and the ledger all say how it
    /// went. It never blocks the server: a failure is recorded with the exit, journaled and
    /// shown. Returns the exit as recorded with it.
    pub(super) fn snapshot_exit(&mut self, exit: ExitRecord) -> ExitRecord {
        let stowage = matches!(&self.ledger, LedgerRead::Fine(ledger) if ledger.stowage.is_some());
        let outcome = if stowage {
            // Only a server started outside Mosaic can run while a mount is halted: the world it
            // left isn't one this exit's name should be given to after a mount fills the place.
            AfterStopSnapshot::Failed("a mount or wipe is on record, so the world may not be the one this exit left".into())
        } else {
            self.take_after_stop(&exit)
        };
        let exit = ExitRecord { snapshot: Some(outcome), ..exit };
        if let LedgerRead::Fine(ledger) = &self.ledger
            && ledger.last_exit.as_deref().is_some_and(|recorded| recorded.pid == exit.pid && recorded.created == exit.created)
        {
            let next = Ledger { last_exit: Some(Box::new(exit.clone())), ..ledger.clone() };
            if let Err(error) = self.keep(next) {
                // The ledger still says pending; the next look takes it again, and the slot's
                // name, from the exit, makes it find the one already made.
                let _ = self.unwritable(error);
            }
        }
        exit
    }

    /// A clean exit's snapshot still pending: the Overwatch was lost before it was recorded, or
    /// its record couldn't be written. Taken once nothing runs and nothing else is under way.
    pub(super) fn settle_snapshot(&mut self) {
        let LedgerRead::Fine(ledger) = &self.ledger else { return };
        let Some(exit) = ledger.last_exit.as_deref().filter(|exit| exit.snapshot == Some(AfterStopSnapshot::Pending)).cloned() else { return };
        if ledger.stowage.is_none() && self.may_touch_world(None).is_err() {
            return;
        }
        self.snapshot_exit(exit);
    }

    /// Copies the world into the exit's after-stop slot, journals it and prunes the oldest. The
    /// slot is named by the exit's moment, so one made before an interruption is found, never
    /// made twice.
    fn take_after_stop(&mut self, exit: &ExitRecord) -> AfterStopSnapshot {
        let name = Hold::automatic_name(Trigger::AfterStop, Ticks(exit.observed));
        let op_id = exit.op_id.clone().unwrap_or_else(|| new_op_id("snapshot"));
        let install = &self.install;
        let hold = Hold::of(install);
        let outcome = match hold.capture(&name, Trigger::AfterStop, &op_id, Some(true), || census::world_occupied(install)) {
            Ok(slot) => AfterStopSnapshot::Taken(slot.name),
            Err(error) if error.code() == Code::SlotExists => AfterStopSnapshot::Taken(name),
            Err(error) => AfterStopSnapshot::Failed(error.to_string()),
        };
        match &outcome {
            AfterStopSnapshot::Taken(slot) => {
                self.record("after_stop_snapshot", json!({"op_id": op_id, "slot": slot}));
                match hold.prune_after_stop(KEEP_AFTER_STOP) {
                    Ok((removed, problems)) => {
                        if !removed.is_empty() {
                            self.record("after_stop_snapshots_pruned", json!({"removed": removed, "keep": KEEP_AFTER_STOP}));
                        }
                        for problem in problems {
                            self.memoir.note(format!("watchkeeper: {problem}"));
                        }
                    }
                    Err(error) => self.memoir.note(format!("watchkeeper: pruning after-stop snapshots: {error}")),
                }
            }
            AfterStopSnapshot::Failed(why) => {
                self.memoir.note(format!("watchkeeper: the after-stop snapshot couldn't be taken: {why}"));
                self.record("after_stop_snapshot_failed", json!({"op_id": op_id, "problem": why}));
            }
            AfterStopSnapshot::Pending => {}
        }
        outcome
    }

    // ---- the restore offer after a scuttle ---------------------------------------------

    /// Whether the user may dismiss a scuttle's restore offer: one is open.
    pub(super) fn may_dismiss_restore(&self) -> std::result::Result<(), &'static str> {
        let ledger = ledger_fine(&self.ledger)?;
        match ledger.last_exit.as_deref().and_then(|exit| exit.restore_offer.as_ref()) {
            Some(RestoreOffer::Open) => Ok(()),
            _ => Err(code::NO_RESTORE_OFFER),
        }
    }

    pub(super) fn dismiss_restore(&mut self) -> Answer<RestoreDismissed> {
        self.may_dismiss_restore().map_err(refusal)?;
        self.close_restore_offer(RestoreOffer::Dismissed);
        Ok(RestoreDismissed {})
    }

    /// Closes an open restore offer, saying how (`conan-lifecycle.md`, amendment of 2026-11-18,
    /// Scuttle, item 4). Nothing when none is open. A write that fails leaves it open, which is
    /// the safe side: it's offered again, never lost.
    pub(super) fn close_restore_offer(&mut self, how: RestoreOffer) {
        let LedgerRead::Fine(ledger) = &self.ledger else { return };
        let Some(exit) = ledger.last_exit.as_deref().filter(|exit| exit.restore_offer == Some(RestoreOffer::Open)).cloned() else { return };
        let closed = ExitRecord { restore_offer: Some(how.clone()), ..exit.clone() };
        let next = Ledger { last_exit: Some(Box::new(closed)), ..ledger.clone() };
        match self.keep(next) {
            Ok(()) => self.record("restore_offer_closed", json!({"pid": exit.pid, "how": how})),
            Err(error) => self.memoir.note(format!("watchkeeper: the restore offer couldn't be closed: {error}")),
        }
    }

    // ---- the archive of Conan's backups ------------------------------------------------

    /// Copies Conan's backups into the hold's archive before the next boot can thin them (saves
    /// amendment of 2026-11-18, later still): at every stop, once the run has ended, and before
    /// every start. Never in the way: whatever fails is said, journaled and shown in the
    /// snapshot until a pass goes cleanly, and the stop or start carries on.
    pub(super) fn archive_conan_backups(&mut self, when: &str) {
        let problems = match self.archive_pass(when) {
            Ok(problems) => problems,
            Err(error) => vec![error.to_string()],
        };
        if problems.is_empty() {
            self.archive_problem = None;
            return;
        }
        for problem in &problems {
            self.memoir.note(format!("watchkeeper: archiving Conan's backups ({when}): {problem}"));
        }
        self.record("conan_backups_archive_failed", json!({"when": when, "problems": problems}));
        self.archive_problem = Some(format!("archiving Conan's backups ({when}): {}", problems.join("; ")));
    }

    fn archive_pass(&mut self, when: &str) -> crate::error::Result<Vec<String>> {
        let keep = crate::standing_orders::read(&self.quarters)?.archive_keep;
        if census::world_occupied(&self.install)? {
            return Ok(vec!["a server from the install is running, so its backups aren't read now".into()]);
        }
        let archived = Hold::of(&self.install).archive(keep)?;
        if !archived.copied.is_empty() || !archived.pruned.is_empty() {
            self.record("conan_backups_archived", json!({"when": when, "copied": archived.copied, "pruned": archived.pruned, "keep": keep}));
        }
        Ok(archived.problems)
    }

    // ---- interrupted mounts and wipes --------------------------------------------------

    /// A mount or wipe the last Overwatch didn't finish, picked up as `conan-recovery.md` D7
    /// says: an unfinished check is undone; an unfinished move is completed, which is always
    /// safe; a mount whose world has moved halts, and only a person fills its place. Only while
    /// nothing runs from the install. A failure is noted once and tried again at the next look.
    pub(super) fn resume_stowage(&mut self) {
        let LedgerRead::Fine(ledger) = &self.ledger else { return };
        let Some(stowage) = ledger.stowage.as_deref().cloned() else { return };
        if stowage.stage == StowageStage::Placing || !matches!(self.verdict.beneath(), Verdict::Stopped) {
            return;
        }
        let hold = Hold::of(&self.install);
        let resumed = match stowage.stage {
            StowageStage::Checking => self.undo_check(&hold, &stowage),
            StowageStage::Stowing => self.finish_stow(&hold, &stowage),
            StowageStage::Placing => Ok(()),
        };
        match resumed {
            Ok(()) => self.stowage_problem = None,
            Err(error) => {
                let text = format!("{} {} can't be picked up yet: {error}", stowage.kind_str(), stowage.op_id);
                if self.stowage_problem.as_deref() != Some(text.as_str()) {
                    self.memoir.note(format!("watchkeeper: {text}"));
                }
                self.stowage_problem = Some(text);
            }
        }
    }

    fn undo_check(&mut self, hold: &Hold, stowage: &Stowage) -> crate::error::Result<()> {
        hold.unprepare(&stowage.op_id)?;
        let ledger = ledger_fine(&self.ledger).map_err(|why| crate::error::Error::new(Code::DataFolder, why))?.clone();
        // With the world's place empty, the mount halts rather than ends: no start may make a
        // fresh world where the user meant to put one, until a mount fills the place.
        let halted = stowage.kind == StowageKind::Mount && !hold.world_present()?;
        let next = if halted { Some(Box::new(Stowage { stage: StowageStage::Placing, ..stowage.clone() })) } else { None };
        self.keep(Ledger { stowage: next, ..ledger })?;
        self.record("stowage_check_undone", json!({"op_id": stowage.op_id, "kind": stowage.kind, "halted": halted}));
        Ok(())
    }

    fn finish_stow(&mut self, hold: &Hold, stowage: &Stowage) -> crate::error::Result<()> {
        let trigger = match stowage.kind {
            StowageKind::Mount => Trigger::BeforeMount,
            StowageKind::Wipe => Trigger::BeforeWipe,
        };
        if census::world_occupied(&self.install)? {
            return Err(crate::error::Error::new(Code::WorldInUse, "a server from the install may have the world open"));
        }
        let slot = hold.stow(&stowage.slot, trigger, &stowage.op_id, self.last_stop_verified())?;
        let ledger = ledger_fine(&self.ledger).map_err(|why| crate::error::Error::new(Code::DataFolder, why))?.clone();
        let next = match stowage.kind {
            StowageKind::Mount => Some(Box::new(Stowage { stage: StowageStage::Placing, ..stowage.clone() })),
            StowageKind::Wipe => None,
        };
        self.keep(Ledger { stowage: next, ..ledger })?;
        self.record("stowage_move_completed", json!({"op_id": stowage.op_id, "kind": stowage.kind, "slot": slot.map(|slot| slot.name)}));
        Ok(())
    }

    /// Whether the last run's exit was verified clean (a stop Mosaic verified, or a clean exit
    /// from outside Mosaic), for a slot's manifest (saves §2). None when no exit is on record.
    fn last_stop_verified(&self) -> Option<bool> {
        let LedgerRead::Fine(ledger) = &self.ledger else { return None };
        ledger.last_exit.as_deref().map(|exit| Watchkeeper::snapshot_due(exit.class).is_some())
    }

    // ---- the orders ----------------------------------------------------------------------

    pub(super) fn slots(&mut self) -> Answer<Slots> {
        let hold = Hold::of(&self.install);
        let listing = hold.list().map_err(|error| error.wire().clone())?;
        let installed = hold.server_build();
        Ok(Slots {
            folder: hold.dir().display().to_string(),
            slots: listing.slots.iter().map(|slot| SlotFacts::of(slot, installed.as_deref())).collect(),
            incomplete: listing.incomplete,
            not_slots: listing.unreadable.into_iter().map(|(name, problem)| NotASlot { name, problem }).collect(),
            conan_backups: listing.conan_backups.iter().map(ConanBackupFacts::from).collect(),
            archive: listing.archive.iter().map(ConanBackupFacts::from).collect(),
            server_build: installed,
        })
    }

    pub(super) fn capture(&mut self, params: CaptureParams) -> Answer<Captured> {
        self.settle_snapshot();
        self.may_touch_world(None).map_err(refusal)?;
        let op_id = new_op_id("capture");
        let verified_stop = self.last_stop_verified();
        let install = &self.install;
        let slot = Hold::of(install)
            .capture(&params.name, Trigger::Manual, &op_id, verified_stop, || census::world_occupied(install))
            .map_err(|error| error.wire().clone())?;
        self.record("slot_captured", json!({"op_id": op_id, "slot": slot.name, "check": slot.manifest.check}));
        let installed = Hold::of(&self.install).server_build();
        Ok(Captured { slot: SlotFacts::of(&slot, installed.as_deref()) })
    }

    pub(super) fn delete_slot(&mut self, params: DeleteSlotParams) -> Answer<SlotDeleted> {
        let ledger = ledger_fine(&self.ledger).map_err(refusal)?;
        if let Some(stowage) = &ledger.stowage
            && (params.name == stowage.slot || params.name == format!(".incoming-{}", stowage.op_id))
        {
            return Err(WireError::new(code::SLOT_IN_USE, format!("{:?} belongs to the {} on record", params.name, stowage.kind_str()))
                .with("name", &params.name)
                .with("op_id", &stowage.op_id));
        }
        Hold::of(&self.install).delete(&params.name).map_err(|error| error.wire().clone())?;
        self.record("slot_deleted", json!({"slot": params.name}));
        Ok(SlotDeleted { name: params.name })
    }

    /// A mount (saves §4; amendments of 2026-10-25 and 2026-11-18): the source is copied beside
    /// the world and checked, its build compared, and the world checked, all before anything
    /// moves; each check that fails refuses unless accepted. Then the world moves into its
    /// slot, and the source goes into its place. Each stage is on record before its side
    /// effect. A refusal before the move leaves the record as it was.
    pub(super) fn mount(&mut self, params: MountParams) -> Answer<Mounted> {
        let source = match (params.slot.clone(), params.conan_backup.clone(), params.archived.clone(), params.path.clone()) {
            (Some(slot), None, None, None) => Source::Slot(slot),
            (None, Some(file), None, None) => Source::ConanBackup(file),
            (None, None, Some(file), None) => Source::Archived(file),
            (None, None, None, Some(path)) => Source::Path(path),
            _ => return Err(WireError::new(conduit_code::INVALID_PARAMS, "Name exactly one source: slot, conan_backup, archived or path")),
        };
        self.settle_snapshot();
        self.may_touch_world(Some(StowageKind::Mount)).map_err(refusal)?;
        let current = ledger_fine(&self.ledger).map_err(refusal)?.clone();
        let prior = current.stowage.clone();
        let op_id = new_op_id("mount");
        let record = Stowage {
            op_id: op_id.clone(),
            kind: StowageKind::Mount,
            requested_at: Ticks::now().to_string(),
            stage: StowageStage::Checking,
            slot: Hold::of(&self.install).free_name(Trigger::BeforeMount, Ticks::now()).map_err(|error| error.wire().clone())?,
            source: Some(source.clone()),
            delete_rolling_backups: false,
        };
        self.keep(Ledger { stowage: Some(Box::new(record.clone())), ..current.clone() }).map_err(|error| error.wire().clone())?;
        let hold = Hold::of(&self.install);
        let checked = self.mount_checks(&hold, &source, &params, &op_id);
        let source_check = match checked {
            Ok(check) => check,
            Err(refused) => {
                let undone = hold.unprepare(&op_id).err();
                let restored = self.keep(Ledger { stowage: prior, ..current }).err();
                self.record("mount_refused", json!({"op_id": op_id, "source": source.describe(), "code": refused.code}));
                if let Some(problem) = undone.map(|error| error.to_string()).or(restored.map(|error| error.to_string())) {
                    // The next look picks the record up again (`resume_stowage`).
                    self.memoir.note(format!("watchkeeper: mount {op_id} refused, and tidying after it failed: {problem}"));
                }
                return Err(refused);
            }
        };
        let stowing = Stowage { stage: StowageStage::Stowing, ..record.clone() };
        self.keep(Ledger { stowage: Some(Box::new(stowing)), ..current.clone() }).map_err(|error| error.wire().clone())?;
        let before = hold.stow(&record.slot, Trigger::BeforeMount, &op_id, self.last_stop_verified()).map_err(|error| error.wire().clone())?;
        let placing = Stowage { stage: StowageStage::Placing, ..record.clone() };
        self.keep(Ledger { stowage: Some(Box::new(placing.clone())), ..current.clone() }).map_err(|error| error.wire().clone())?;
        let damaged = before.as_ref().is_some_and(|slot| slot.manifest.check != crate::hold::SlotCheck::Sound);
        if damaged && !params.accept_damaged_world {
            self.record("mount_halted", json!({"op_id": op_id, "slot": record.slot, "why": "the moved world failed its check"}));
            return Err(interrupted_error(&placing).with("why", "the world failed its check after it moved; it's kept in its slot"));
        }
        if let Err(error) = hold.place(&op_id) {
            self.record("mount_halted", json!({"op_id": op_id, "slot": record.slot, "why": error.to_string()}));
            return Err(interrupted_error(&placing).with("why", error.message()));
        }
        self.keep(Ledger { stowage: None, ..current }).map_err(|error| error.wire().clone())?;
        self.record("mount_done", json!({"op_id": op_id, "source": source.describe(), "before": before.as_ref().map(|slot| &slot.name)}));
        self.close_restore_offer(RestoreOffer::Restored(source.describe()));
        // The halted mount this one replaced may have left its own copy beside the world.
        if let Some(halted) = prior.filter(|halted| halted.op_id != op_id)
            && let Err(error) = hold.unprepare(&halted.op_id)
        {
            self.memoir.note(format!("watchkeeper: mount {}'s prepared copy couldn't be removed: {error}", halted.op_id));
        }
        self.unclean = None;
        let installed = hold.server_build();
        Ok(Mounted { op_id, source: source.describe(), source_check, before: before.as_ref().map(|slot| SlotFacts::of(slot, installed.as_deref())) })
    }

    /// The checks made before a mount moves anything: the source copied beside the world and
    /// checked; its build; the world itself.
    fn mount_checks(&mut self, hold: &Hold, source: &Source, params: &MountParams, op_id: &str) -> Answer<AssayFacts> {
        if let Source::Path(path) = source
            && census::file_in_use(std::path::Path::new(path)).map_err(|error| error.wire().clone())?
        {
            let in_use = crate::error::Error::new(crate::error::Code::SourceInUse, format!("{} belongs to an install a Conan server is running from; stop it first", source.describe()));
            return Err(in_use.with("path", path.as_str()).wire().clone());
        }
        let prepared = hold.prepare(source, op_id).map_err(|error| error.wire().clone())?;
        let source_check = AssayFacts::from(&prepared.check);
        match &prepared.check {
            Assay::Sound => {}
            _ if params.accept_damaged_source => {}
            Assay::Failed(found) => {
                return Err(WireError::new(code::SOURCE_DAMAGED, format!("{} failed its check", source.describe())).with("detail", found.join("; ")));
            }
            other => {
                return Err(WireError::new(code::SOURCE_UNASSAYABLE, format!("{} couldn't be checked", source.describe()))
                    .with("detail", format!("{other:?}")));
            }
        }
        let installed = hold.server_build();
        let other_build = match source {
            Source::Slot(_) => crate::hold::other_build(prepared.server_build.as_deref(), installed.as_deref()),
            Source::ConanBackup(_) | Source::Archived(_) => prepared.upgrade,
            // A file from outside the hold carries no build (decision 6).
            Source::Path(_) => true,
        };
        if other_build && !params.accept_other_build {
            return Err(WireError::new(code::OTHER_BUILD, format!("{} may be from another server build", source.describe()))
                .with("source_build", prepared.server_build.as_deref().unwrap_or("unknown"))
                .with("installed_build", installed.as_deref().unwrap_or("unknown")));
        }
        self.world_check(hold, op_id, params.accept_damaged_world)?;
        Ok(source_check)
    }

    /// The world's check before it's moved: as left, with its `-wal`, as the next boot would
    /// read it. None needed when there's no world.
    fn world_check(&mut self, hold: &Hold, op_id: &str, accept_damaged_world: bool) -> Answer<()> {
        if !hold.world_present().map_err(|error| error.wire().clone())? {
            return Ok(());
        }
        let install = &self.install;
        let assayed = assay::world_as_left(install, &self.quarters, op_id, || census::world_occupied(install));
        for problem in &assayed.problems {
            self.memoir.note(format!("watchkeeper: {problem}"));
        }
        match assayed.assay {
            Assay::Sound => Ok(()),
            Assay::WorldInUse => Err(crate::error::Error::new(Code::WorldInUse, "A server from the install may have the world open").wire().clone()),
            _ if accept_damaged_world => Ok(()),
            Assay::Failed(found) => Err(WireError::new(code::WORLD_DAMAGED, "The world failed its check; accept_damaged_world goes ahead and keeps it in its slot")
                .with("detail", found.join("; "))),
            Assay::Unreadable(why) => Err(WireError::new(code::WORLD_UNASSAYABLE, "The world couldn't be checked; accept_damaged_world goes ahead and keeps it in its slot")
                .with("detail", why)),
        }
    }

    /// A wipe (saves §5; amendments of 2026-10-25 and 2026-11-18): the world is checked, then
    /// moved into its slot, so the next start makes a fresh one. Conan's rolling backups go
    /// after, if asked, each journaled; that part is never resumed.
    pub(super) fn wipe(&mut self, params: WipeParams) -> Answer<Wiped> {
        self.settle_snapshot();
        self.may_touch_world(Some(StowageKind::Wipe)).map_err(refusal)?;
        let current = ledger_fine(&self.ledger).map_err(refusal)?.clone();
        let op_id = new_op_id("wipe");
        let record = Stowage {
            op_id: op_id.clone(),
            kind: StowageKind::Wipe,
            requested_at: Ticks::now().to_string(),
            stage: StowageStage::Checking,
            slot: Hold::of(&self.install).free_name(Trigger::BeforeWipe, Ticks::now()).map_err(|error| error.wire().clone())?,
            source: None,
            delete_rolling_backups: params.delete_rolling_backups,
        };
        let hold = Hold::of(&self.install);
        self.keep(Ledger { stowage: Some(Box::new(record.clone())), ..current.clone() }).map_err(|error| error.wire().clone())?;
        if let Err(refused) = self.world_check(&hold, &op_id, params.accept_damaged_world) {
            let restored = self.keep(Ledger { stowage: None, ..current }).err();
            self.record("wipe_refused", json!({"op_id": op_id, "code": refused.code}));
            if let Some(problem) = restored {
                self.memoir.note(format!("watchkeeper: wipe {op_id} refused, and its record couldn't be removed: {problem}"));
            }
            return Err(refused);
        }
        let stowing = Stowage { stage: StowageStage::Stowing, ..record.clone() };
        self.keep(Ledger { stowage: Some(Box::new(stowing)), ..current.clone() }).map_err(|error| error.wire().clone())?;
        let before = hold.stow(&record.slot, Trigger::BeforeWipe, &op_id, self.last_stop_verified()).map_err(|error| error.wire().clone())?;
        self.keep(Ledger { stowage: None, ..current }).map_err(|error| error.wire().clone())?;
        self.record("wipe_done", json!({"op_id": op_id, "before": before.as_ref().map(|slot| &slot.name)}));
        self.unclean = None;
        let (mut deleted, mut problems) = (Vec::new(), Vec::new());
        if params.delete_rolling_backups {
            match hold.delete_rolling_backups() {
                Ok(done) => {
                    for (file, outcome) in done {
                        match outcome {
                            Ok(()) => {
                                self.record("rolling_backup_deleted", json!({"op_id": op_id, "file": file}));
                                deleted.push(file);
                            }
                            Err(problem) => problems.push(problem),
                        }
                    }
                }
                Err(error) => problems.push(error.to_string()),
            }
        }
        let installed = hold.server_build();
        Ok(Wiped { op_id, before: before.as_ref().map(|slot| SlotFacts::of(slot, installed.as_deref())), rolling_backups_deleted: deleted, problems })
    }
}

impl Stowage {
    fn kind_str(&self) -> &'static str {
        match self.kind {
            StowageKind::Mount => "mount",
            StowageKind::Wipe => "wipe",
        }
    }
}

fn interrupted(stowage: &Stowage) -> &'static str {
    match stowage.kind {
        StowageKind::Mount => code::MOUNT_INTERRUPTED,
        StowageKind::Wipe => code::WIPE_INTERRUPTED,
    }
}

/// A halted mount, as the error that says how to finish it.
fn interrupted_error(stowage: &Stowage) -> WireError {
    let mut error = WireError::new(code::MOUNT_INTERRUPTED, "The world is in its slot and its place is empty; mount the same source again, or the slot, to fill it")
        .with("op_id", &stowage.op_id)
        .with("slot", &stowage.slot);
    if let Some(source) = &stowage.source {
        error = error.with("source", source.describe());
    }
    error
}
