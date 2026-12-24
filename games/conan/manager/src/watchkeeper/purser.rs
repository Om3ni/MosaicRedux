//! The purser: the settings, kept as the server's own files hold them (`conan-config.md`, the A7
//! openings of 2026-11-19 and 2026-11-22; `conan-settings-screen.md`). Every setting is an article
//! (`articles`): Home's, the Settings screen's, or a key of the Other tab. An edit is written at once
//! while the server's files may be written, and otherwise put on the waybill with its base and settled
//! at the next stop: written, dropped, or put to the user as a conflict that asks. The raw view
//! (A7.2b) saves the same way: its text is collated into those per-key edits first (`collation`). The
//! launch settings (ports, max players) are Mosaic's own and written whenever asked: they take
//! effect at the next start.

use std::collections::HashMap;

use mosaic_core::conduit::Error as WireError;
use serde_json::json;

use super::Watchkeeper;
use crate::articles::{self, Found, Kind, Setting, Tab};
use crate::calendar::Ticks;
use crate::charter::{self, Key};
use crate::collation;
use crate::protocol::{
    Choice, Control, GridCell, EditApplies, EssentialsFacts, LaunchSet, PendingSetting, RawFile, RawFileParams, ResolveSettingParams, SaveRawFileParams, SetLaunchParams, SetSettingsParams,
    SettingConflict, SettingFacts, SettingKeep, SettingResolved, SettingsSet, SettingsSheet, SettingsSheetParams, SheetRow, TabCount, code,
};
use crate::standing_orders::{self, Ports};
use crate::waybill::{self, Edit, Settling, Waybill};

type Answer<T> = std::result::Result<T, WireError>;

/// The most rows one sheet carries for a search, so a reply stays well inside the conduit's limit.
const MOST_FOUND: usize = 80;

/// The largest ini the raw view shows: a save carries it twice (shown and edited) inside the
/// conduit's 64 KiB. The install's largest, `ServerSettings.ini`, is 8.3 KB.
const RAW_MOST: usize = 24 * 1024;

/// One of the four inis, by the name a request gives; never a path (`conan-config.md`, the amendment
/// of 2026-11-18, item 5).
fn raw_named(file: &str) -> Answer<&'static str> {
    charter::FILES.iter().copied().find(|known| *known == file).ok_or_else(|| WireError::new(code::RAW_FILE_REFUSED, format!("{file} isn't one of the four inis the raw view shows")))
}

fn too_large(file: &str) -> WireError {
    WireError::new(code::RAW_FILE_REFUSED, format!("{file} is over {} KB: too large for the raw view", RAW_MOST / 1024))
}

/// A value as the snapshot or the sheet may show it: never a secret's (`CLAUDE.md` §8); a time as
/// `HH:MM`, never its packed number.
fn shown(kind: Kind, value: Option<String>) -> Option<String> {
    match kind {
        Kind::Secret => None,
        Kind::Clock => value.map(|value| articles::clock_shown(&value)),
        _ => value,
    }
}

/// The inis, each read once for one answer: its text, or why it can't be read.
struct Texts<'w> {
    watch: &'w Watchkeeper,
    read: HashMap<&'static str, std::result::Result<String, String>>,
}

impl<'w> Texts<'w> {
    fn new(watch: &'w Watchkeeper) -> Self {
        Texts { watch, read: HashMap::new() }
    }

    fn of(&mut self, file: &'static str) -> std::result::Result<&str, String> {
        let install = &self.watch.install;
        self.read.entry(file).or_insert_with(|| crate::charter::file_text(install, file).map_err(|error| error.message().to_string())).as_deref().map_err(String::clone)
    }

    fn find(&mut self, setting: &Setting) -> Option<Found> {
        articles::find(setting, |file| self.of(file).ok().map(str::to_string))
    }

    /// What `found`'s place holds now.
    fn value(&mut self, found: &Found, max_players: Option<u32>) -> std::result::Result<Option<String>, String> {
        match found.place.key() {
            None => Ok(max_players.map(|players| players.to_string())),
            Some(key) => Ok(charter::value(self.of(found.file_name())?, key)),
        }
    }
}

impl Watchkeeper {
    /// Whether a setting may be saved now (written or queued): the ledger and the waybill read.
    pub(super) fn may_set_settings(&self) -> std::result::Result<(), &'static str> {
        if self.unbuilt() {
            return Err(code::NOT_INSTALLED);
        }
        super::ledger_fine(&self.ledger)?;
        waybill::read(&self.quarters).map(|_| ()).map_err(|_| code::SETTINGS_UNREADABLE)
    }

    /// Saves the changes asked for: each written now while the server's files may be written,
    /// otherwise queued with its base (`conan-config.md` §3); max players, Mosaic's own, written now.
    /// Every value is checked first, so a refused change leaves every other as it was.
    pub(super) fn set_settings(&mut self, params: SetSettingsParams) -> Answer<SettingsSet> {
        self.may_set_settings().map_err(super::refusal)?;
        let mut texts = Texts::new(self);
        let mut checked: Vec<(Found, Option<String>)> = Vec::new();
        for change in &params.changes {
            let invalid = |why: String| WireError::new(code::SETTING_INVALID, format!("{}: {why}", change.setting)).with("setting", change.setting.to_string());
            let found = texts.find(&change.setting).ok_or_else(|| invalid("no such setting".into()))?;
            let value = found.checked(&change.value).map_err(invalid)?;
            if checked.iter().any(|(already, _)| already.setting == found.setting) {
                return Err(WireError::new(code::SETTING_INVALID, "A setting is named twice in one save"));
            }
            checked.push((found, Some(value)));
        }
        drop(texts);
        self.save_checked(checked)
    }

    /// Saves edits already checked, each written now while the server's files may be written,
    /// otherwise queued with its base (§3). A None value takes the key out (the raw view's).
    fn save_checked(&mut self, checked: Vec<(Found, Option<String>)>) -> Answer<SettingsSet> {
        let mut bill = waybill::read(&self.quarters).map_err(|error| error.wire().clone())?;
        let now = self.may_write_server_files().is_ok();
        let mut set = SettingsSet { written: Vec::new(), queued: Vec::new() };
        for (found, value) in checked {
            let Some(key) = found.place.key() else {
                // Max players: Mosaic's own, used at the next start.
                let orders = standing_orders::read(&self.quarters).map_err(|error| error.wire().clone())?;
                let max_players = value.as_deref().filter(|value| !value.is_empty()).and_then(|value| value.parse().ok());
                standing_orders::write(&self.quarters, &standing_orders::StandingOrders { max_players, ..orders }).map_err(|error| WireError::new(code::SETTING_INVALID, error.message().to_string()))?;
                self.record("launch_settings_written", json!({"max_players": max_players}));
                set.written.push(found.setting);
                continue;
            };
            let held = charter::read_held(&self.install, key).map_err(|error| error.wire().clone())?;
            if now {
                let already = match &value {
                    Some(value) => found.kind.same(held.as_deref(), Some(value)),
                    None => held.is_none(),
                };
                if !already {
                    charter::put(&self.install, key, value.as_deref()).map_err(|error| error.wire().clone())?;
                    self.setting_written(&found.setting, "asked for while stopped");
                }
                bill.edits.retain(|edit| edit.setting != found.setting);
                set.written.push(found.setting);
                continue;
            }
            // A setting already queued keeps the base it was first queued with.
            let file = held.filter(|held| !held.is_empty());
            let base = bill.edits.iter().find(|edit| edit.setting == found.setting).map_or(file, |edit| edit.base.clone());
            bill.edits.retain(|edit| edit.setting != found.setting);
            // Asked back to what the file held when first queued: nothing left to do. A key taken
            // out is always queued: an empty base can't tell an empty key from an absent one.
            if value.as_ref().is_some_and(|value| found.kind.same(base.as_deref(), Some(value))) {
                self.record("setting_edit_dropped", json!({"setting": found.setting, "why": "set back to the file's value"}));
                continue;
            }
            self.record("setting_queued", json!({"setting": found.setting}));
            bill.edits.push(Edit { setting: found.setting.clone(), base, value, queued_at: Ticks::now().to_string(), conflict: None });
            set.queued.push(found.setting);
        }
        waybill::write(&self.quarters, &bill).map_err(|error| error.wire().clone())?;
        Ok(set)
    }

    fn setting_written(&mut self, setting: &Setting, why: &str) {
        self.record("setting_written", json!({"setting": setting, "why": why}));
        // A changed RCON password is a fresh start for its refusals (`conan-rcon.md`, decision 7).
        if setting.is(articles::RCON_PASSWORD) {
            self.signalman_password_changed();
        }
    }

    /// At each look while the server's files may be written: every queued edit settled by what the
    /// file holds (`waybill::settling`). One whose file can't be read, or whose key is gone, stays
    /// queued, said.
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
            let Some(found) = Texts::new(self).find(&edit.setting) else {
                problem = Some(format!("{} is queued, but its file can't be read or no longer holds it", edit.setting));
                kept.push(edit);
                continue;
            };
            let Some(key) = found.place.key() else {
                kept.push(edit);
                continue;
            };
            let file = match charter::read_held(&self.install, key) {
                Ok(file) => file,
                Err(error) => {
                    problem = Some(error.to_string());
                    kept.push(edit);
                    continue;
                }
            };
            match waybill::settling(&edit, found.kind, file.as_deref()) {
                Settling::Write => match charter::put(&self.install, key, edit.value.as_deref()) {
                    Ok(()) => self.setting_written(&edit.setting, "queued, at the stop"),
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
        if params.keep == SettingKeep::Yours {
            self.may_write_server_files().map_err(super::refusal)?;
            let found = Texts::new(self).find(&params.setting).ok_or_else(|| WireError::new(code::SETTING_INVALID, format!("{}: its file can't be read or no longer holds it", params.setting)))?;
            let key = found.place.key().ok_or_else(|| WireError::new(code::SETTING_INVALID, "Max players is never queued"))?;
            charter::put(&self.install, key, bill.edits[at].value.as_deref()).map_err(|error| error.wire().clone())?;
            self.setting_written(&params.setting, "kept over the file's, by the user");
        } else {
            self.record("setting_edit_dropped", json!({"setting": params.setting}));
        }
        bill.edits.remove(at);
        waybill::write(&self.quarters, &bill).map_err(|error| error.wire().clone())?;
        Ok(SettingResolved { setting: params.setting, kept: params.keep })
    }

    /// The ports: Mosaic's own, written whatever the server is doing, used at the next start (A7
    /// opening of 2026-11-22, item 5). Max players is a setting (`set_settings`).
    pub(super) fn set_launch(&mut self, params: SetLaunchParams) -> Answer<LaunchSet> {
        let orders = standing_orders::read(&self.quarters).map_err(|error| error.wire().clone())?;
        let wanted = standing_orders::StandingOrders { ports: Ports { game: params.game_port, query: params.query_port }, ..orders };
        standing_orders::write(&self.quarters, &wanted).map_err(|error| WireError::new(code::SETTING_INVALID, error.message().to_string()))?;
        self.record("launch_settings_written", json!({"ports": wanted.ports}));
        Ok(LaunchSet { game_port: wanted.ports.game, query_port: wanted.ports.query })
    }

    /// Whether a save now is written or waits; what's queued; and why either can't be read.
    fn settings_state(&self) -> (EditApplies, Waybill, Option<String>, Option<u32>) {
        let applies = if self.may_write_server_files().is_ok() { EditApplies::Now } else { EditApplies::AtNextStop };
        let (bill, mut problem) = match waybill::read(&self.quarters) {
            Ok(bill) => (bill, self.settings_problem.clone()),
            Err(error) => (Waybill::default(), Some(error.to_string())),
        };
        let max_players = match standing_orders::read(&self.quarters) {
            Ok(orders) => orders.max_players,
            Err(error) => {
                problem.get_or_insert_with(|| error.message().to_string());
                None
            }
        };
        (applies, bill, problem, max_players)
    }

    /// One setting's facts, the one shape Home and the Settings screen show.
    fn facts(texts: &mut Texts<'_>, found: &Found, bill: &Waybill, max_players: Option<u32>) -> SettingFacts {
        let queued = bill.edits.iter().find(|edit| edit.setting == found.setting);
        let (value, set, problem) = match texts.value(found, max_players) {
            Ok(value) => (value.clone(), value.is_some(), None),
            Err(why) => (None, false, Some(why)),
        };
        let kind = found.kind;
        SettingFacts {
            setting: found.setting.clone(),
            value: shown(kind, value),
            set,
            pending: queued.map(|edit| PendingSetting { value: shown(kind, edit.value.clone()), removal: edit.value.is_none(), queued_at: edit.queued_at.clone() }),
            conflict: queued
                .and_then(|edit| edit.conflict.clone().map(|file| (file, edit)))
                .map(|(file, edit)| SettingConflict { file: shown(kind, file), yours: shown(kind, edit.value.clone()), removal: edit.value.is_none() }),
            problem,
        }
    }

    /// One setting as both screens draw it: the catalogue's words and kind, then its facts.
    fn row(texts: &mut Texts<'_>, found: &Found, bill: &Waybill, max_players: Option<u32>) -> SheetRow {
        SheetRow {
            label: found.label.clone(),
            help: found.help.map(str::to_string),
            tab: found.tab.unwrap_or(Tab::Other),
            group: found.group.map(str::to_string),
            key: found.key_name(),
            file: found.file_name().to_string(),
            control: control(found.kind),
            facts: Self::facts(texts, found, bill, max_players),
            cell: found.cell.map(|cell| GridCell {
                grid: cell.grid.id.to_string(),
                grid_label: cell.grid.label.to_string(),
                grid_help: cell.grid.help.to_string(),
                day: cell.day.to_string(),
                column: cell.column,
            }),
        }
    }

    /// Home's Essentials and Network & RCON for the snapshot: the same rows as the Settings
    /// screen's, so Home keeps no copy of a label, a list or a value of its own.
    pub(super) fn essentials_facts(&self) -> EssentialsFacts {
        let (applies, bill, problem, max_players) = self.settings_state();
        let mut texts = Texts::new(self);
        let mut rows = Vec::new();
        for id in articles::HOME {
            if let Some(found) = texts.find(&Setting::named(id)) {
                rows.push(Self::row(&mut texts, &found, &bill, max_players));
            }
        }
        let second_join_password = matches!(charter::read(&self.install, crate::charter::SECOND_JOIN_PASSWORD), Ok(Some(_)));
        EssentialsFacts { rows, applies, problem, second_join_password }
    }

    /// The Settings screen: one tab's settings, or those any tab holds whose label, key or
    /// description holds `find`; with each tab's count.
    pub(super) fn settings_sheet(&self, params: SettingsSheetParams) -> SettingsSheet {
        let (applies, bill, mut problem, max_players) = self.settings_state();
        let mut texts = Texts::new(self);
        let server_settings = match texts.of("ServerSettings.ini") {
            Ok(text) => text.to_string(),
            Err(why) => {
                problem.get_or_insert(why);
                String::new()
            }
        };
        let tabs: Vec<(Tab, Vec<Found>)> = Tab::ALL.iter().map(|&tab| (tab, articles::of_tab(tab, &server_settings))).collect();
        let waiting = Self::conflict_tabs(&mut texts, &bill);
        let conflicts_in = |tab: Option<Tab>| u32::try_from(waiting.iter().filter(|held| **held == tab).count()).unwrap_or(u32::MAX);
        let counts = tabs.iter().map(|(tab, found)| TabCount { tab: *tab, count: u32::try_from(articles::count(found)).unwrap_or(u32::MAX), conflicts: conflicts_in(Some(*tab)) }).collect();
        let raw_conflicts = conflicts_in(None);
        let wanted = params.find.as_deref().map(str::trim).filter(|find| !find.is_empty()).map(str::to_lowercase);
        let chosen: Vec<&Found> = match &wanted {
            None => tabs.iter().filter(|(tab, _)| *tab == params.tab).flat_map(|(_, found)| found).collect(),
            Some(find) => tabs.iter().flat_map(|(_, found)| found).filter(|found| found.matches(find)).collect(),
        };
        let more = chosen.len() > MOST_FOUND;
        let rows = chosen.into_iter().take(MOST_FOUND).map(|found| Self::row(&mut texts, found, &bill, max_players)).collect();
        SettingsSheet { rows, counts, applies, problem, more, raw_conflicts }
    }

    /// The tab of each queued edit holding a conflict; None for a key no tab holds (the raw view's).
    fn conflict_tabs(texts: &mut Texts<'_>, bill: &Waybill) -> Vec<Option<Tab>> {
        bill.edits.iter().filter(|edit| edit.conflict.is_some()).map(|edit| texts.find(&edit.setting).and_then(|found| found.tab)).collect()
    }

    /// How many queued edits hold a conflict, for the snapshot. An unreadable waybill counts none:
    /// its problem is reported on the settings facts.
    pub(super) fn setting_conflicts(&self) -> u32 {
        let (_, bill, _, _) = self.settings_state();
        u32::try_from(bill.edits.iter().filter(|edit| edit.conflict.is_some()).count()).unwrap_or(u32::MAX)
    }

    /// The raw view: one ini as text, its passwords masked, with the edits queued for its keys.
    pub(super) fn raw_file(&self, params: RawFileParams) -> Answer<RawFile> {
        let file = params.file.as_deref().map_or(Ok(charter::FILES[0]), raw_named)?;
        let text = charter::file_text(&self.install, file).map_err(|error| error.wire().clone())?;
        if text.len() > RAW_MOST {
            return Err(too_large(file));
        }
        let (applies, bill, problem, max_players) = self.settings_state();
        let mut texts = Texts::new(self);
        let mut queued = Vec::new();
        for edit in &bill.edits {
            if let Some(found) = texts.find(&edit.setting)
                && found.file_name() == file
            {
                queued.push(Self::row(&mut texts, &found, &bill, max_players));
            }
        }
        let path = charter::file_path(&self.install, file).display().to_string();
        Ok(RawFile { file: file.to_string(), files: charter::FILES.iter().map(|file| (*file).to_string()).collect(), path, text: collation::masked(&text), mask: collation::MASK.to_string(), queued, applies, problem })
    }

    /// The raw view's save: the shown text and the edited one collated into per-key edits
    /// (`collation`), each checked as a field's is, then saved as `set_settings` saves. An edited
    /// key whose line in the file isn't what was shown is refused: read the file again.
    pub(super) fn save_raw_file(&mut self, params: SaveRawFileParams) -> Answer<SettingsSet> {
        self.may_set_settings().map_err(super::refusal)?;
        let file = raw_named(&params.file)?;
        if params.sent.len() > RAW_MOST || params.text.len() > RAW_MOST {
            return Err(too_large(file));
        }
        let edits = collation::collate(&params.sent, &params.text).map_err(|refusal| match refusal.line {
            Some(line) => WireError::new(code::RAW_LINE_REFUSED, format!("Line {line}: {}", refusal.why)).with("line", line),
            None => WireError::new(code::RAW_LINE_REFUSED, refusal.why),
        })?;
        let current = charter::file_text(&self.install, file).map_err(|error| error.wire().clone())?;
        let shown_now = collation::masked(&current);
        let mut checked: Vec<(Found, Option<String>)> = Vec::new();
        for edit in &edits {
            let key = Key { file, section: &edit.section, name: &edit.name, at: edit.at };
            if charter::held(&shown_now, key) != edit.sent {
                return Err(WireError::new(code::RAW_FILE_CHANGED, format!("{} {} changed in {file} since it was shown: read the file again", edit.section, edit.name)));
            }
            let found = articles::canonical(file, &edit.section, &edit.name, edit.at, charter::held(&current, key).as_deref());
            let invalid = |why: String| WireError::new(code::SETTING_INVALID, format!("Line {}: {}: {why}", edit.line, edit.name)).with("line", edit.line);
            let value = match &edit.value {
                Some(value) => Some(found.checked(value).map_err(invalid)?),
                None => {
                    found.removable().map_err(invalid)?;
                    None
                }
            };
            checked.push((found, value));
        }
        self.record("raw_file_saved", json!({"file": file, "edits": checked.len()}));
        self.save_checked(checked)
    }
}

/// How the window draws a setting's kind.
fn control(kind: Kind) -> Control {
    match kind {
        Kind::Text => Control::Text,
        Kind::Secret => Control::Secret,
        Kind::Switch => Control::Switch,
        Kind::Port => Control::Whole { min: 1, max: 65535 },
        Kind::Whole { min, max } => Control::Whole { min, max },
        Kind::Decimal => Control::Decimal,
        Kind::Choice(list) => Control::Choice { options: list.iter().map(|(value, label)| Choice { value: (*value).to_string(), label: (*label).to_string() }).collect() },
        Kind::Raw => Control::Text,
        Kind::Clock => Control::Clock,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_never_shown() {
        assert_eq!(shown(Kind::Secret, Some("x".into())), None);
        assert_eq!(shown(Kind::Text, Some("x".into())), Some("x".into()));
    }

    #[test]
    fn a_list_s_choices_carry_their_number_and_name() {
        let Control::Choice { options } = control(articles::find(&Setting::named("region"), |_| None).expect("region").kind) else { panic!("a list") };
        assert_eq!(options[1], Choice { value: "1".into(), label: "1 — North America".into() });
    }
}
