//! The purser: Home's settings, kept as the server's own files hold them (`conan-config.md`, the
//! A7 openings of 2026-11-19 and 2026-11-22). An edit is written at once while the server's files
//! may be written, and otherwise put on the waybill with its base and settled at the next stop:
//! written, dropped, or put to the user as a conflict that asks. The launch settings (ports, max
//! players) are Mosaic's own and written whenever asked: they take effect at the next start.

use mosaic_core::conduit::Error as WireError;
use serde_json::json;

use super::Watchkeeper;
use crate::calendar::Ticks;
use crate::protocol::{
    EditApplies, EssentialsFacts, LaunchSet, PendingSetting, ResolveSettingParams, SetLaunchParams, SetSettingsParams, SettingConflict, SettingFacts,
    SettingKeep, SettingResolved, SettingsSet, code,
};
use crate::standing_orders::{self, Ports};
use crate::waybill::{self, Edit, Kind, Setting, Settling, Waybill};

type Answer<T> = std::result::Result<T, WireError>;

/// A value as the snapshot may show it: never a secret's (`CLAUDE.md` §8).
fn shown(setting: Setting, value: Option<String>) -> Option<String> {
    if setting.kind() == Kind::Secret { None } else { value }
}

impl Watchkeeper {
    /// Whether a setting may be saved now (written or queued): the ledger and the waybill read.
    pub(super) fn may_set_settings(&self) -> std::result::Result<(), &'static str> {
        super::ledger_fine(&self.ledger)?;
        waybill::read(&self.quarters).map(|_| ()).map_err(|_| code::SETTINGS_UNREADABLE)
    }

    /// Saves the changes asked for: each written now while the server's files may be written,
    /// otherwise queued with its base (`conan-config.md` §3). Every value is checked first, so a
    /// refused change leaves every other as it was.
    pub(super) fn set_settings(&mut self, params: SetSettingsParams) -> Answer<SettingsSet> {
        self.may_set_settings().map_err(super::refusal)?;
        let mut checked = Vec::new();
        for change in &params.changes {
            let value = change.setting.checked(&change.value).map_err(|why| WireError::new(code::SETTING_INVALID, format!("{:?}: {why}", change.setting)).with("setting", format!("{:?}", change.setting)))?;
            if checked.iter().any(|(setting, _)| *setting == change.setting) {
                return Err(WireError::new(code::SETTING_INVALID, "A setting is named twice in one save"));
            }
            checked.push((change.setting, value));
        }
        let mut bill = waybill::read(&self.quarters).map_err(|error| error.wire().clone())?;
        let now = self.may_write_server_files().is_ok();
        let mut set = SettingsSet { written: Vec::new(), queued: Vec::new() };
        for (setting, value) in checked {
            let file = crate::charter::read(&self.install, setting.key()).map_err(|error| error.wire().clone())?;
            if now {
                if !setting.same(file.as_deref(), Some(&value)) {
                    crate::charter::write(&self.install, setting.key(), &value).map_err(|error| error.wire().clone())?;
                    self.setting_written(setting, "asked for while stopped");
                }
                bill.edits.retain(|edit| edit.setting != setting);
                set.written.push(setting);
                continue;
            }
            // A setting already queued keeps the base it was first queued with.
            let base = bill.edits.iter().find(|edit| edit.setting == setting).map_or(file.clone(), |edit| edit.base.clone());
            bill.edits.retain(|edit| edit.setting != setting);
            // Asked back to what the file held when first queued: nothing left to do.
            if setting.same(base.as_deref(), Some(&value)) {
                self.record("setting_edit_dropped", json!({"setting": setting, "why": "set back to the file's value"}));
                continue;
            }
            bill.edits.push(Edit { setting, base, value, queued_at: Ticks::now().to_string(), conflict: None });
            self.record("setting_queued", json!({"setting": setting}));
            set.queued.push(setting);
        }
        waybill::write(&self.quarters, &bill).map_err(|error| error.wire().clone())?;
        Ok(set)
    }

    fn setting_written(&mut self, setting: Setting, why: &str) {
        self.record("setting_written", json!({"setting": setting, "why": why}));
        // A changed RCON password is a fresh start for its refusals (`conan-rcon.md`, decision 7).
        if setting == Setting::RconPassword {
            self.signalman_password_changed();
        }
    }

    /// At each look while the server's files may be written: every queued edit settled by what the
    /// file holds (`waybill::settling`). One whose file can't be read stays queued, said.
    pub(super) fn settle_waybill(&mut self) {
        if self.may_write_server_files().is_err() {
            return;
        }
        let Ok(mut bill) = waybill::read(&self.quarters) else { return };
        if bill.edits.iter().all(|edit| edit.conflict.is_some()) {
            return;
        }
        let mut kept = Vec::new();
        let mut problem = None;
        for edit in std::mem::take(&mut bill.edits) {
            if edit.conflict.is_some() {
                kept.push(edit);
                continue;
            }
            let file = match crate::charter::read(&self.install, edit.setting.key()) {
                Ok(file) => file,
                Err(error) => {
                    problem = Some(error.to_string());
                    kept.push(edit);
                    continue;
                }
            };
            match waybill::settling(&edit, file.as_deref()) {
                Settling::Write => match crate::charter::write(&self.install, edit.setting.key(), &edit.value) {
                    Ok(()) => self.setting_written(edit.setting, "queued, at the stop"),
                    Err(error) => {
                        problem = Some(error.to_string());
                        kept.push(edit);
                    }
                },
                Settling::Already => self.record("setting_already_there", json!({"setting": edit.setting})),
                Settling::Conflict(held) => {
                    self.record("setting_conflict", json!({"setting": edit.setting}));
                    kept.push(Edit { conflict: Some(held), ..edit });
                }
            }
        }
        bill.edits = kept;
        if let Err(error) = waybill::write(&self.quarters, &bill) {
            problem = Some(error.to_string());
        }
        if let Some(why) = &problem
            && self.settings_problem.as_ref() != Some(why)
        {
            self.memoir.note(format!("watchkeeper: a queued setting couldn't be settled: {why}"));
        }
        self.settings_problem = problem;
    }

    /// A conflict, or a queued edit, ended by the user: theirs written (while the files may be
    /// written) or the file's kept.
    pub(super) fn resolve_setting(&mut self, params: ResolveSettingParams) -> Answer<SettingResolved> {
        let mut bill = waybill::read(&self.quarters).map_err(|error| error.wire().clone())?;
        let Some(at) = bill.edits.iter().position(|edit| edit.setting == params.setting) else {
            return Err(WireError::new(code::NO_SETTING_EDIT, "Nothing is queued for that setting"));
        };
        let edit = bill.edits.remove(at);
        match params.keep {
            SettingKeep::File => self.record("setting_edit_dropped", json!({"setting": edit.setting})),
            SettingKeep::Yours => {
                self.may_write_server_files().map_err(super::refusal)?;
                crate::charter::write(&self.install, edit.setting.key(), &edit.value).map_err(|error| error.wire().clone())?;
                self.setting_written(edit.setting, "kept over the file's, by the user");
            }
        }
        waybill::write(&self.quarters, &bill).map_err(|error| error.wire().clone())?;
        Ok(SettingResolved { setting: params.setting, kept: params.keep })
    }

    /// The ports and max players: Mosaic's own, written whatever the server is doing, used at the
    /// next start (A7 opening of 2026-11-22, items 4 and 5).
    pub(super) fn set_launch(&mut self, params: SetLaunchParams) -> Answer<LaunchSet> {
        let orders = standing_orders::read(&self.quarters).map_err(|error| error.wire().clone())?;
        let wanted = standing_orders::StandingOrders { ports: Ports { game: params.game_port, query: params.query_port }, max_players: params.max_players, ..orders };
        standing_orders::write(&self.quarters, &wanted).map_err(|error| WireError::new(code::SETTING_INVALID, error.message().to_string()))?;
        self.record("launch_settings_written", json!({"ports": wanted.ports, "max_players": wanted.max_players}));
        Ok(LaunchSet { game_port: wanted.ports.game, query_port: wanted.ports.query, max_players: wanted.max_players })
    }

    /// Home's Essentials for the snapshot: each setting as its file holds it, a secret only as set
    /// or not, with what's queued for it and any conflict.
    pub(super) fn essentials_facts(&self) -> EssentialsFacts {
        let applies = if self.may_write_server_files().is_ok() { EditApplies::Now } else { EditApplies::AtNextStop };
        let (bill, mut problem) = match waybill::read(&self.quarters) {
            Ok(bill) => (bill, self.settings_problem.clone()),
            Err(error) => (Waybill::default(), Some(error.to_string())),
        };
        let fields = Setting::ALL
            .iter()
            .map(|&setting| {
                let read = crate::charter::read(&self.install, setting.key());
                let queued = bill.edits.iter().find(|edit| edit.setting == setting);
                let (value, set, field_problem) = match read {
                    Ok(value) => (value.clone(), value.is_some(), None),
                    Err(error) => (None, false, Some(error.message().to_string())),
                };
                SettingFacts {
                    setting,
                    value: shown(setting, value),
                    set,
                    pending: queued.map(|edit| PendingSetting { value: shown(setting, Some(edit.value.clone())), queued_at: edit.queued_at.clone() }),
                    conflict: queued.and_then(|edit| edit.conflict.clone()).map(|file| SettingConflict { file: shown(setting, file), yours: shown(setting, queued.map(|edit| edit.value.clone())) }),
                    problem: field_problem,
                }
            })
            .collect();
        let max_players = match standing_orders::read(&self.quarters) {
            Ok(orders) => orders.max_players,
            Err(error) => {
                problem.get_or_insert_with(|| error.message().to_string());
                None
            }
        };
        let second_join_password = matches!(crate::charter::read(&self.install, crate::charter::SECOND_JOIN_PASSWORD), Ok(Some(_)));
        EssentialsFacts { fields, max_players, applies, problem, second_join_password }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_never_shown() {
        assert_eq!(shown(Setting::AdminPassword, Some("x".into())), None);
        assert_eq!(shown(Setting::ServerName, Some("x".into())), Some("x".into()));
    }
}
