//! What this Overwatch says over the conduit: its snapshot, its events and the methods it
//! answers (`docs/design/gui-plumbing.md` §2–3). The envelope around them is
//! `mosaic_core::conduit`. Every type here is exported to TypeScript under
//! `games/conan/bindings/`.

use mosaic_core::conduit::{Error, OverwatchMessage, Method, NoParams, Role, code as conduit_code};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::assay::Assay;
use crate::calendar::Ticks;
use crate::census;
use crate::hold::{ConanBackup, Manifest, Slot};
use crate::ledger::{AfterStopSnapshot, ExitRecord, RestoreOffer, Operation, Origin, RestartRecord, RestartStage, StartStage, StopRecord, Stowage, StowageKind, StowageStage};
use crate::watchkeeper::Orders;
use crate::reckoning::ExitClass;
use crate::standing_orders::Branch;

/// The methods an observer may call. Everything else, including a method that doesn't
/// exist, is refused to an observer, so a future command is never open to one by default.
pub const QUERIES: &[&str] = &["snapshot", "op_status"];

/// This build's version, as the welcome and the snapshot report it.
pub const OVERWATCH_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Every method this Overwatch answers, with its params and result. `answer` routes each
/// request through its entry here, so the router can't drift from the generated
/// TypeScript, where a client types `call` by indexing this table.
#[derive(Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Methods {
    pub snapshot: Method<NoParams, Snapshot>,
    /// Manage the Foreign server the snapshot shows (lifecycle §7). Records it; touches
    /// nothing of the server's.
    pub adopt: Method<AdoptParams, Adopted>,
    /// Set an unreadable ledger aside and start a fresh one (`conan-recovery.md` §1.4).
    pub discard_ledger: Method<NoParams, Discarded>,
    /// Take over the records of this install's old data folder, left behind when the
    /// install was moved (D1).
    pub adopt_ledger: Method<AdoptLedgerParams, LedgerAdopted>,
    /// Start the server (lifecycle §3, `conan-recovery.md` §4.1): the preflight, then the
    /// stub, created suspended and recorded before it runs, then resumed. Answers at once
    /// with the start's `op_id` and the warnings it goes ahead despite; its stages arrive as
    /// `op_progress`, and its outcome as `op_done`. Refused, with the preflight's first
    /// refusal, when anything would refuse it. A start already under way is joined.
    pub start: Method<NoParams, StartRequested>,
    /// Stop the managed server the vendor's way, `WM_CLOSE` to its control window
    /// (lifecycle §4). Answers at once with the stop's `op_id`; its progress arrives as
    /// `op_progress`, and its outcome as `op_done` (and in `last_exit` when a run ended). A
    /// stop already under way is joined, not repeated.
    pub stop: Method<NoParams, StopRequested>,
    /// Scuttle: end the managed server named by its PID and creation time at once, so it saves
    /// nothing more, whatever it's doing: running, hung, windowless, a stop under way included.
    /// The one kill (`conan-lifecycle.md`, amendments of 2026-11-18 and 2026-11-21). Ends Stopped
    /// (unverified), reason `scuttled`, with a restore offered. What the server wrote before it
    /// stays.
    pub scuttle: Method<ScuttleParams, StopRequested>,
    /// Close the restore offer a scuttle left open, without restoring.
    pub dismiss_restore: Method<NoParams, RestoreDismissed>,
    /// The join and admin passwords, read from the server's settings when asked. Operator only.
    pub passwords: Method<NoParams, Passwords>,
    /// This machine's public address, asked of one outside service (`beacon`) only when this is
    /// called.
    pub public_address: Method<NoParams, PublicAddress>,
    /// The start preflight: what would refuse a Start now, and what it would go ahead
    /// despite (`conan-lifecycle.md` §3, amendment of 2026-11-01). Changes nothing; may copy
    /// the world into the Overwatch's own folder to check it.
    pub preflight: Method<NoParams, Preflight>,
    /// Restart the managed server: an ordinary stop, verified, then an ordinary start
    /// (lifecycle §5, `conan-recovery.md` §4.3 and its amendment of 2026-11-08, slice 4.3
    /// opening). Answers at once with the restart's `op_id`; its stop and its start each send
    /// their own `op_progress` and `op_done`, with the `op_id`s the snapshot's `restart` names,
    /// and the restart's `op_done` comes last. Refused before anything is touched when the stop
    /// couldn't be verified, or the start would be refused for a reason a stop can't change. A
    /// restart already under way is joined.
    pub restart: Method<NoParams, RestartRequested>,
    /// Where an operation stands: under way, with its record, or ended, with the outcome its
    /// `op_done` carried, for a client that missed it (`conan-recovery.md` §5). `op_unknown`
    /// for an `op_id` the journal doesn't hold. Open to observers.
    pub op_status: Method<OpStatusParams, OpStatus>,
    /// The hold: every slot, newest first, the staging folders an interruption left, folders
    /// that aren't slots, and Conan's own backups (saves §6). Reads only.
    pub slots: Method<NoParams, Slots>,
    /// Copy the world into a new slot, by name; the world stays in place (saves §3). Only while
    /// nothing runs from the install.
    pub capture: Method<CaptureParams, Captured>,
    /// Delete a slot, or a staging folder an interrupted capture left. Never the slot or
    /// staging folder of a mount or wipe on record.
    pub delete_slot: Method<DeleteSlotParams, SlotDeleted>,
    /// Put a slot or one of Conan's backups in place as the world (saves §4 and its amendments):
    /// the source and the world are checked first, then the world is moved into a new slot,
    /// then the source goes in. Each check that fails refuses unless its `accept_` flag says
    /// otherwise. Only while nothing runs from the install.
    pub mount: Method<MountParams, Mounted>,
    /// Move the world into a new slot, so the next start makes a fresh one (saves §5 and its
    /// amendments). Only while nothing runs from the install.
    pub wipe: Method<WipeParams, Wiped>,
    /// Replace the mod list with the one given, made from `base` (`conan-mods.md`, A4.1's
    /// contract). Written at once while nothing runs from the install and the file still holds
    /// the base; queued otherwise, to apply at the next stop, replacing any edit queued before.
    pub set_mod_list: Method<SetModListParams, ModListSet>,
    /// Drop the queued mod-list edit, conflict and all; the file is left as it is.
    pub discard_mod_list_edit: Method<NoParams, ModListEditDiscarded>,
    /// Settle a conflict between the queued mod list and the file: keep yours (written, or
    /// queued again on the file as it is now) or the file's (the queued edit is dropped).
    pub resolve_mod_list: Method<ResolveModListParams, ModListResolved>,
    /// Ask Steam, through the install's own SteamCMD, for the latest build of the install's
    /// branch (`conan-automation.md`, A4.2 opening). Answers at once; the outcome arrives in the
    /// snapshot's `build`. A check already running is joined. Downloads nothing but SteamCMD
    /// itself, the first time.
    pub check_updates: Method<NoParams, UpdateCheckRequested>,
    /// Add a Workshop mod by its link or id (`conan-mods.md`, A4.3 opening): confirmed with
    /// Steam first; downloaded now by the install's own SteamCMD while the server is stopped, or
    /// in the next start's update stage while it runs; its line written once it's there.
    pub add_workshop_mod: Method<AddWorkshopModParams, WorkshopModAdded>,
    /// A Local line's picture, its mod's `preview.png` in the Dev Kit, as a data URL: only for a
    /// line on the list or queued, and only that one file (user, 2026-11-20).
    pub mod_picture: Method<ModPictureParams, ModPicture>,
    /// One page of a mod list's lines, each described as the Mods screen shows it: the file's,
    /// the queued edit's or a conflict's (amendment of 2026-12-23). Pages are bounded in bytes,
    /// so a list of any length crosses the conduit's message limit in parts.
    pub mod_lines: Method<ModLinesParams, ModLinesPage>,
    /// Keep the user's own Steam Web API key, for searching the Workshop (`conan-mods.md`,
    /// amendment of 2026-11-20). A secret: never echoed back, logged or put in a snapshot.
    pub set_steam_key: Method<SetSteamKeyParams, SteamKeyKept>,
    /// Forget the Steam Web API key.
    pub forget_steam_key: Method<NoParams, SteamKeyKept>,
    /// One page of the Workshop for some text, most popular first, through the user's own Steam
    /// Web API key (`conan-mods.md`, amendment of 2026-11-20). Asked off the watch.
    pub search_workshop: Method<SearchWorkshopParams, WorkshopPage>,
    /// Update the server and the Workshop mods without starting it (`conan-automation.md`,
    /// amendment of 2026-11-21): the start's update stage alone. Answers at once with its
    /// `op_id`; its stages arrive as `op_progress`, its outcome as `op_done`.
    pub update: Method<NoParams, UpdateRequested>,
    /// Download the server into a laid install (`slipway`; `build-plan.md`, amendment of
    /// 2026-12-24): the update operation with the whole server as its plan, on the branch chosen
    /// when it was laid. Answers at once; its stages and outcome arrive as for `update`. Asked
    /// again after a failure, it resumes.
    pub provision: Method<NoParams, UpdateRequested>,
    /// Send one line to the server's RCON (`conan-rcon.md`): refused for a command that ends or
    /// restarts the server, and for one that acts on the live world until `confirmed`. Answers
    /// with the server's reply. Sent by the Overwatch, the one RCON client.
    pub rcon_command: Method<RconCommandParams, RconReply>,
    /// Say a message to everyone on the server, through RCON's `broadcast`.
    pub broadcast: Method<BroadcastParams, RconReply>,
    /// The last RCON lines sent and what answered them, newest last (decision 4).
    pub rcon_history: Method<NoParams, RconHistory>,
    /// Turn RCON on or off and set its password, in `Game.ini`: only while the server's files may
    /// be written (decision 2).
    pub set_rcon: Method<SetRconParams, RconSet>,
    /// Save settings, any the Settings screen or Home shows (`conan-config.md`, A7 openings): each
    /// written now while the server's files may be written, otherwise queued with its base for the
    /// next stop. Max players, Mosaic's own, is written now.
    pub set_settings: Method<SetSettingsParams, SettingsSet>,
    /// End a queued setting edit: keep yours (written, only while the files may be written) or the
    /// file's (the edit dropped). The answer to a conflict.
    pub resolve_setting: Method<ResolveSettingParams, SettingResolved>,
    /// The ports, Mosaic's own: written now, used from the next start.
    pub set_launch: Method<SetLaunchParams, LaunchSet>,
    /// The Settings screen (`conan-settings-screen.md`): one tab's settings, or a search across them,
    /// each with its label, description, control and facts; and every tab's count. Read when asked.
    pub settings_sheet: Method<SettingsSheetParams, SettingsSheet>,
    /// One of the four inis as text, for the raw view (`conan-config.md`, the amendment of
    /// 2026-11-18): passwords masked, with the edits queued for its keys.
    pub raw_file: Method<RawFileParams, RawFile>,
    /// Save the raw view: the text shown and the text as edited, compared key by key into the
    /// edits a field makes, each written now or queued as `set_settings` does. Anything that isn't
    /// a key's value, a key added or a key taken out is refused, naming the line.
    pub save_raw_file: Method<SaveRawFileParams, SettingsSet>,
    /// The next piece of a log for the Logs screen (`logbook`): the server's own, a filtered view
    /// of it (`sieve`), or SteamCMD's. Read off the watch. Only the files the Overwatch names.
    pub read_log: Method<ReadLogParams, LogPiece>,
    /// What's been said in ToT Chat, which the server never logs (`scuttlebutt`): read from ToT's
    /// own file, off the watch.
    pub tot_chat: Method<NoParams, TotChat>,
    /// The Scheduled actions box as the Overwatch keeps it (`conan-automation.md`, amendment of
    /// 2026-12-25): restart times, warnings, the update-check timer and the least uptime.
    pub schedule: Method<NoParams, crate::standing_orders::Schedule>,
    /// Save the Scheduled actions box whole: checked, then written now in any state (Mosaic's own
    /// file), and run from the next look. An edit never arms a restart by itself (item B).
    pub set_schedule: Method<SetScheduleParams, ScheduleSet>,
    /// End the restart countdown under way: "Restart aborted — carry on!" is broadcast, its slot
    /// doesn't arm again, and an update it was for waits for the next stop (§1).
    pub abort_countdown: Method<NoParams, CountdownAborted>,
    /// Where every part of the install is, and whether it's there, for Home's Setup box
    /// (`bearings`). Read off the watch.
    pub bearings: Method<NoParams, Bearings>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum LogSource {
    /// The run's `ConanSandbox.log`, or the last run's while none runs.
    Server,
    /// The same log's errors, from its start (`sieve`).
    Errors,
    /// The same log's joins and leaves, from its start.
    Players,
    /// The same log's game chat, from its start. ToT Chat is `tot_chat`.
    Chat,
    /// The same log's mod mounting and checks, from its start.
    Mods,
    /// The Overwatch's own journal, every decision it made, a readable line each.
    Journal,
    /// The install's SteamCMD's `logs\console_log.txt`.
    Steamcmd,
}

/// What ToT Chat holds (`scuttlebutt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum TotChat {
    /// No ToT Chat cache on this install: ToT isn't loaded, or hasn't written yet.
    Absent,
    /// The cache folder written last.
    Read { folder: String, channels: Vec<TotChannel> },
    /// A file is there but couldn't be read, and why: never shown as no chat.
    Unreadable { file: String, why: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct TotChannel {
    /// ToT's channel number, as its file names it.
    pub channel: String,
    /// When ToT last wrote it. ToT keeps no time for a message.
    pub written_at: String,
    /// The newest messages, oldest first.
    pub messages: Vec<TotMessage>,
    /// Older messages in the file, not sent.
    pub earlier: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct TotMessage {
    /// Who said it; null for ToT's own notices ("<name> joined the server").
    pub from: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct LogPlace {
    pub file: String,
    pub offset: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ReadLogParams {
    pub source: LogSource,
    /// Where the last piece ended; null for a first read, which starts 160 KB from the end.
    pub from: Option<LogPlace>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct LogPiece {
    /// The file read.
    pub path: String,
    pub text: String,
    /// Where to read on from; null while the file doesn't exist.
    pub place: Option<LogPlace>,
    /// The file is another than the one read before, or shrank: what was shown is cleared.
    pub restarted: bool,
    /// More is there already: ask again at once.
    pub more: bool,
    /// The program writing it is running.
    pub live: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SetSettingsParams {
    pub changes: Vec<SettingChange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SettingChange {
    pub setting: crate::articles::Setting,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SettingsSet {
    pub written: Vec<crate::articles::Setting>,
    /// Queued for the next stop: the server runs and owns its files.
    pub queued: Vec<crate::articles::Setting>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum SettingKeep {
    Yours,
    File,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ResolveSettingParams {
    pub setting: crate::articles::Setting,
    pub keep: SettingKeep,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SettingResolved {
    pub setting: crate::articles::Setting,
    pub kept: SettingKeep,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SetLaunchParams {
    pub game_port: u16,
    pub query_port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct LaunchSet {
    pub game_port: u16,
    pub query_port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SettingsSheetParams {
    pub tab: crate::articles::Tab,
    /// Words to find in every tab's labels and keys; null or blank: the tab's settings.
    pub find: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SettingsSheet {
    pub rows: Vec<SheetRow>,
    /// How many settings each tab holds, in the tabs' order.
    pub counts: Vec<TabCount>,
    /// Whether a save now is written or queued for the next stop.
    pub applies: EditApplies,
    /// Why the files, the queued edits or Mosaic's own settings can't be read, in words.
    pub problem: Option<String>,
    /// A search found more than it carries.
    pub more: bool,
    /// Conflicts waiting on keys no tab holds: the Raw files view's.
    pub raw_conflicts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct TabCount {
    pub tab: crate::articles::Tab,
    pub count: u32,
    /// How many of its settings hold a conflict waiting for the user.
    pub conflicts: u32,
}

/// One setting on the Settings screen: what it is, then what it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SheetRow {
    pub label: String,
    pub help: Option<String>,
    pub tab: crate::articles::Tab,
    pub group: Option<String>,
    /// The key as its file names it (`PlayerXPRateMultiplier`), or `-MaxPlayers`.
    pub key: String,
    /// Where it's kept: an ini's name, or Mosaic's `settings.json`.
    pub file: String,
    pub control: Control,
    pub facts: SettingFacts,
    /// Its place in one of the two hours grids (A7.2c); the window draws a grid's cells as its table.
    pub cell: Option<GridCell>,
}

/// A setting that is one cell of an hours grid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct GridCell {
    /// `pvp_hours` or `raid_hours`.
    pub grid: String,
    /// The grid's label and description, the original's.
    pub grid_label: String,
    pub grid_help: String,
    /// As the keys name it: `Monday`.
    pub day: String,
    pub column: crate::articles::HoursColumn,
}

/// How the window draws a setting: what it may hold is the Overwatch's to check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum Control {
    Text,
    Secret,
    Switch,
    Whole { min: i64, max: i64 },
    Decimal,
    Choice { options: Vec<Choice> },
    /// A time of day: its value is shown and typed as `HH:MM`.
    Clock,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Choice {
    pub value: String,
    /// The original's label: "1 — North America", "Full".
    pub label: String,
}

/// Home's Essentials, as the server's files hold them: never a secret's value (`CLAUDE.md` §8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct EssentialsFacts {
    /// Home's settings as the Settings screen draws them (`articles::HOME`): Home holds no copy
    /// of a label, a list or a value of its own.
    pub rows: Vec<SheetRow>,
    /// Whether a save now is written or queued for the next stop.
    pub applies: EditApplies,
    /// Why the queued edits or the settings can't be read or settled, in words.
    pub problem: Option<String>,
    /// `ServerSettings.ini`'s own `ServerPassword` holds a value too: which one the server uses
    /// isn't known (A7 opening of 2026-11-22, item 6).
    pub second_join_password: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SettingFacts {
    pub setting: crate::articles::Setting,
    /// As the file holds it; null for a secret, or when it's absent or empty.
    pub value: Option<String>,
    /// The file holds a value (for a secret, all that's shown).
    pub set: bool,
    pub pending: Option<PendingSetting>,
    pub conflict: Option<SettingConflict>,
    /// Why its file can't be read.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct PendingSetting {
    /// The value queued; null for a secret, or when it takes the key out.
    pub value: Option<String>,
    /// The edit takes the key out of its file (the raw view).
    pub removal: bool,
    pub queued_at: String,
}

/// The file held something else at the stop: the server, in-game, changed it since. Asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SettingConflict {
    /// What the file holds; null for a secret, or when it holds nothing.
    pub file: Option<String>,
    pub yours: Option<String>,
    /// Yours takes the key out.
    pub removal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct RawFileParams {
    /// One of the four: `ServerSettings.ini`, `Engine.ini`, `Game.ini`, `Input.ini`; null: the first.
    pub file: Option<String>,
}

/// One ini as the raw view shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct RawFile {
    pub file: String,
    /// The four the raw view shows, in order.
    pub files: Vec<String>,
    /// Where it is, for the user to find it.
    pub path: String,
    /// The file's text, every set password's value replaced by `mask`.
    pub text: String,
    pub mask: String,
    /// The edits queued for this file's keys, each as the Settings screen draws it.
    pub queued: Vec<SheetRow>,
    /// Whether a save now is written or queued for the next stop.
    pub applies: EditApplies,
    /// Why the queued edits can't be read or settled, in words.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SaveRawFileParams {
    pub file: String,
    /// The text `raw_file` gave, as shown.
    pub sent: String,
    /// The text as edited.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct RconCommandParams {
    pub command: String,
    /// The user was told the command acts on the live world, with no snapshot first, and said go.
    pub confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct BroadcastParams {
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct RconReply {
    /// What the server answered, as it answered it, at most 16 KiB, with secrets masked.
    pub reply: String,
    /// The answer was longer, and was cut: the conduit carries at most 64 KiB a message.
    pub cut: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct RconHistory {
    /// The newest lines that fit one conduit message, oldest first.
    pub entries: Vec<RconEntry>,
    /// Older lines kept but not sent, as they wouldn't fit.
    pub older: u32,
}

/// One RCON line and what came of it. Secrets are masked in both (`CLAUDE.md` §8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct RconEntry {
    pub at: String,
    pub command: String,
    pub outcome: RconOutcome,
    /// The server's answer, or why there was none; at most 16 KiB.
    pub reply: String,
    /// The answer was longer, and was cut.
    pub cut: bool,
    /// `console` or `broadcast`.
    pub by: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum RconOutcome {
    Answered,
    /// The server refused the password.
    Refused,
    /// Nothing answered on the port.
    Unreachable,
    /// The connection failed or went quiet after the line was sent: it may have run.
    Lost,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SetRconParams {
    pub enabled: bool,
    /// A new password; null keeps the one set.
    pub password: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct RconSet {
    pub enabled: bool,
    pub password_changed: bool,
    /// Queued for the next stop rather than written: the server runs.
    pub queued: bool,
}

/// RCON as the snapshot shows it: never its password (`CLAUDE.md` §8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct RconFacts {
    /// Whether `Game.ini` turns RCON on; null when its settings can't be read (`problem`).
    pub enabled: Option<bool>,
    pub port: Option<u16>,
    pub password_set: bool,
    pub standing: RconStanding,
    /// Why it isn't ready, in words.
    pub problem: Option<String>,
    /// Wrong passwords answered in a row; three stop all tries until the password changes.
    pub refusals: u32,
    /// The commands the server's own `help` listed at this run's connect, without those that end
    /// the server (`conan-rcon.md`, amendment of 2026-11-23); empty until it has.
    pub sheet: Vec<RconSheetEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct RconSheetEntry {
    pub command: String,
    /// What the command line is filled with: its usage, ready to edit.
    pub fill: String,
    /// What `help` says under it.
    pub about: String,
    /// It acts on the live world, and is sent only once confirmed.
    pub live_world: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum RconStanding {
    /// `Game.ini` turns RCON off.
    Off,
    /// On, and the server isn't Running: nothing to talk to.
    Waiting,
    /// On and Running: the Overwatch is connecting.
    Connecting,
    /// Connected and authenticated.
    Ready,
    /// The last try was refused its password.
    Refused,
    /// Three wrong passwords in a row: no more tries until the password changes.
    LockedOut,
    /// Nothing answered on the port.
    Unreachable,
    /// The connection was lost; the next line connects again.
    Lost,
    /// `Game.ini`'s RCON keys can't be read.
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct UpdateRequested {
    pub op_id: String,
    /// An update already under way was joined.
    pub joined: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SearchWorkshopParams {
    /// What to look for; empty for the most popular.
    pub text: String,
    /// From 1.
    pub page: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct WorkshopFound {
    pub id: String,
    pub title: Option<String>,
    pub picture: Option<String>,
    #[ts(type = "number | null")]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct WorkshopPage {
    #[ts(type = "number")]
    pub total: u64,
    pub per_page: u32,
    pub items: Vec<WorkshopFound>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SetScheduleParams {
    pub schedule: crate::standing_orders::Schedule,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ScheduleSet {
    pub schedule: crate::standing_orders::Schedule,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct CountdownAborted {
    /// Whether "Restart aborted — carry on!" can reach players: RCON is on.
    pub announced: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SetSteamKeyParams {
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SteamKeyKept {
    /// Whether a key is kept now.
    pub kept: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ModPictureParams {
    /// The line's path, as the snapshot gave it.
    pub line: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ModPicture {
    /// `data:image/png;base64,…`
    pub data_url: String,
}

pub const METHODS: Methods = Methods {
    snapshot: Method::NEW,
    adopt: Method::NEW,
    discard_ledger: Method::NEW,
    adopt_ledger: Method::NEW,
    start: Method::NEW,
    stop: Method::NEW,
    scuttle: Method::NEW,
    dismiss_restore: Method::NEW,
    passwords: Method::NEW,
    public_address: Method::NEW,
    preflight: Method::NEW,
    restart: Method::NEW,
    op_status: Method::NEW,
    slots: Method::NEW,
    capture: Method::NEW,
    delete_slot: Method::NEW,
    mount: Method::NEW,
    wipe: Method::NEW,
    set_mod_list: Method::NEW,
    discard_mod_list_edit: Method::NEW,
    resolve_mod_list: Method::NEW,
    check_updates: Method::NEW,
    add_workshop_mod: Method::NEW,
    mod_picture: Method::NEW,
    mod_lines: Method::NEW,
    set_steam_key: Method::NEW,
    forget_steam_key: Method::NEW,
    search_workshop: Method::NEW,
    update: Method::NEW,
    provision: Method::NEW,
    rcon_command: Method::NEW,
    broadcast: Method::NEW,
    rcon_history: Method::NEW,
    set_rcon: Method::NEW,
    set_settings: Method::NEW,
    resolve_setting: Method::NEW,
    set_launch: Method::NEW,
    settings_sheet: Method::NEW,
    raw_file: Method::NEW,
    save_raw_file: Method::NEW,
    read_log: Method::NEW,
    tot_chat: Method::NEW,
    schedule: Method::NEW,
    set_schedule: Method::NEW,
    abort_countdown: Method::NEW,
    bearings: Method::NEW,
};

/// The codes this Overwatch's methods and `can` flags add to the conduit's.
pub mod code {
    /// Adopt needs a Foreign server, and the snapshot shows none.
    pub const NOT_FOREIGN: &str = "not_foreign";
    /// The Foreign process is a stub without its server: not something to manage.
    pub const NOT_A_SERVER: &str = "not_a_server";
    /// The Foreign server named isn't the one running now (its PID or creation time differ).
    pub const ADOPT_TARGET_CHANGED: &str = "adopt_target_changed";
    /// Discard is for an unreadable ledger; this one reads fine.
    pub const LEDGER_READABLE: &str = "ledger_readable";
    /// Adopt-ledger would replace a ledger that names a run.
    pub const LEDGER_IN_USE: &str = "ledger_in_use";
    pub const NO_ORPHANS: &str = "no_orphans";
    pub const NO_SUCH_ORPHAN: &str = "no_such_orphan";
    /// No moved install's folder was found, but some data folders couldn't be checked
    /// (`orphan_problems`): "none" isn't known.
    pub const ORPHAN_SCAN_INCOMPLETE: &str = "orphan_scan_incomplete";
    pub const ORPHAN_LEDGER_UNREADABLE: &str = "orphan_ledger_unreadable";
    /// The watchkeeper, which holds the state, isn't taking orders: a defect or a shutdown.
    pub const WATCHKEEPER_UNAVAILABLE: &str = "watchkeeper_unavailable";
    /// No server runs from the install.
    pub const NOT_RUNNING: &str = "not_running";
    /// `modlist.txt` no longer holds the base the edit was made from: the window shows the file
    /// as it is now, and the edit is made again from it.
    pub const MODLIST_CHANGED: &str = "modlist_changed";
    /// A line of the wanted mod list is refused (params: `line`, `why`: `not_absolute`,
    /// `not_a_pak`, `twice`, `missing`, `unreadable`).
    pub const MODLIST_LINE_REFUSED: &str = "modlist_line_refused";
    /// The queued mod list and `modlist.txt` disagree, and the user hasn't chosen: no start
    /// until they do.
    pub const MODLIST_CONFLICT: &str = "modlist_conflict";
    /// There's no queued mod-list edit, or no conflict, to act on.
    pub const NO_MODLIST_EDIT: &str = "no_modlist_edit";
    /// The server running isn't one this Overwatch manages: Adopt it first.
    pub const NOT_MANAGED: &str = "not_managed";
    /// A stop is already under way (a repeated `stop` joins it instead).
    pub const STOPPING: &str = "stopping";
    /// The server has no control window to stop it through; a scuttle is the remaining decision.
    pub const NO_CONTROL_WINDOW: &str = "no_control_window";
    /// The server named for the scuttle isn't the one running now.
    pub const FORCE_TARGET_CHANGED: &str = "force_target_changed";
    /// A scuttle's intent exists (or an older Overwatch's force), but the OS result was not
    /// durably confirmed.
    pub const FORCE_OUTCOME_UNCONFIRMED: &str = "force_outcome_unconfirmed";
    /// A recorded stop reached nothing: its automatic re-post failed, or was spent with the
    /// control window still standing. The stop is withdrawn; asking again posts anew.
    pub const STOP_NOT_DELIVERED: &str = "stop_not_delivered";
    /// A server from the install is already managed and alive (Starting, Running, Stalled).
    pub const ALREADY_RUNNING: &str = "already_running";
    /// A start is under way: a repeated `start` joins it; a stop must wait until its server
    /// has been identified.
    pub const STARTING: &str = "starting";
    /// The start ended without a ready server: its stub or its server exited first. `op_done`
    /// carries it; `params` say at which stage, and with what exit.
    pub const START_FAILED: &str = "start_failed";
    /// A stop or a force was asked for while the start was under way, and took its place.
    pub const START_ABANDONED: &str = "start_abandoned";
    /// The Overwatch stopped while a start was recorded as `spawning`; it's never retried
    /// (`conan-recovery.md` §4.1).
    pub const START_INTERRUPTED: &str = "start_interrupted";
    /// A start's update didn't leave the install as asked (`conan-automation.md`, A4.2c's
    /// contract, item 4): what didn't match is in the message. The next Start checks again.
    pub const UPDATE_FAILED: &str = "update_failed";
    /// SteamCMD is already running for this install (a start's update): a check waits for it.
    pub const STEAMCMD_BUSY: &str = "steamcmd_busy";
    /// Steam doesn't have that Workshop item, or it isn't a Conan Exiles mod: nothing is added.
    pub const WORKSHOP_ITEM_MISSING: &str = "workshop_item_missing";
    /// No picture for that line: it isn't on the list, it isn't a Dev Kit cook, or its mod has no
    /// readable `preview.png`.
    pub const NO_PICTURE: &str = "no_picture";
    /// An update is under way; a start, a mount or another update waits for it.
    pub const UPDATING: &str = "updating";
    /// The install is laid and its server isn't downloaded yet: only `provision` is allowed.
    pub const NOT_INSTALLED: &str = "not_installed";
    /// The server is already in the install; `provision` is only for a laid one.
    pub const INSTALLED: &str = "installed";
    /// The install wasn't made by SteamCMD (no Steam manifest), so there's nothing to update
    /// against.
    pub const NOT_STEAM_INSTALL: &str = "not_steam_install";
    /// An update's check couldn't reach Steam, so nothing was updated.
    pub const UPDATE_CHECK_FAILED: &str = "update_check_failed";
    /// A restart is under way and its start doesn't exist yet: a Start waits for it. Once its
    /// start exists, a Start joins that.
    pub const RESTARTING: &str = "restarting";
    /// The restart's stop ended unverified, or was never delivered: no start follows, and the
    /// server stays stopped (lifecycle §5). `params` name the stop, and how its run ended.
    pub const RESTART_HALTED: &str = "restart_halted";
    /// The restart's start was refused or failed after its stop: the server is stopped.
    /// `params` name the start, if it began, and the code it ended with.
    pub const RESTART_START_FAILED: &str = "restart_start_failed";
    /// A stop or a force asked for during the restart took its place (`by`).
    pub const RESTART_ABANDONED: &str = "restart_abandoned";
    /// The Overwatch was lost before the restart's start began, and a manual restart is never
    /// continued by the next one (`conan-recovery.md` D6, amendment of 2026-11-08, slice 4.3
    /// opening). Start is offered instead.
    pub const RESTART_INTERRUPTED: &str = "restart_interrupted";
    /// No operation with that `op_id` is under way, and the journal holds no outcome for it.
    pub const OP_UNKNOWN: &str = "op_unknown";

    // The hold's. `slot_exists`, `slot_name_invalid`, `no_such_slot`, `no_world` and
    // `world_in_use` are the Overwatch's own error codes (`error::Code`).
    /// A mount stopped with the world moved into its slot and its place empty
    /// (`conan-recovery.md` D7, as amended 2026-11-18). Start is denied until a mount fills it:
    /// the same source again, or the slot the world went into. `params` name both.
    pub const MOUNT_INTERRUPTED: &str = "mount_interrupted";
    /// A wipe's move into its slot didn't finish; it's completed at the next look it can be.
    pub const WIPE_INTERRUPTED: &str = "wipe_interrupted";
    /// The mount's source failed its check; `accept_damaged_source` mounts it anyway.
    pub const SOURCE_DAMAGED: &str = "source_damaged";
    /// The mount's source couldn't be checked; `accept_damaged_source` mounts it anyway.
    pub const SOURCE_UNASSAYABLE: &str = "source_unassayable";
    /// The source was saved under another server build, or one that isn't known, or the
    /// installed build isn't known; `accept_other_build` mounts it anyway (saves §4.2).
    pub const OTHER_BUILD: &str = "other_build";
    // `world_path_invalid` and `source_in_use` are the Overwatch's own error codes (`error::Code`):
    // a path a mount can't read, and one in an install a server runs from.
    /// The slot, or staging folder, belongs to a mount or wipe on record.
    pub const SLOT_IN_USE: &str = "slot_in_use";
    /// No scuttle's restore offer is open.
    pub const NO_RESTORE_OFFER: &str = "no_restore_offer";
    // `world_damaged` and `world_unassayable` (the preflight's warnings, above) also refuse a
    // mount or a wipe whose world fails, or can't be given, its check, unless
    // `accept_damaged_world` says otherwise.

    // The preflight's refusals. `settings_unreadable` and `modlist_unreadable` are the
    // Overwatch's own error codes (`error::Code`).
    /// A process of any kind runs from the install folder.
    pub const INSTALL_IN_USE: &str = "install_in_use";
    /// A process named like the server's programs can't be inspected: it may run from here.
    pub const CENSUS_INCOMPLETE: &str = "census_incomplete";
    /// Another process holds the instance's game or query port.
    pub const PORT_IN_USE: &str = "port_in_use";
    pub const MOD_PATH_NOT_ABSOLUTE: &str = "mod_path_not_absolute";
    pub const MOD_MISSING: &str = "mod_missing";
    pub const MOD_UNREADABLE: &str = "mod_unreadable";
    // `spawn_failed` and `overwatch_in_job` refuse a start at its spawn; they're the Overwatch's
    // own error codes (`error::Code`).

    // The preflight's warnings.
    /// The last exit left `-wal`/`-shm` behind; the world's check on a copy passed.
    pub const LAST_EXIT_UNCLEAN: &str = "last_exit_unclean";
    /// The last exit was unclean, and the world failed its check on a copy.
    pub const WORLD_DAMAGED: &str = "world_damaged";
    /// The last exit was unclean, and the world couldn't be checked.
    pub const WORLD_UNASSAYABLE: &str = "world_unassayable";
    /// Less memory is free than the last run needed at its peak.
    pub const MEMORY_SHORT: &str = "memory_short";
    pub const MEMORY_UNREADABLE: &str = "memory_unreadable";
    /// `Game.ini` turns RCON off.
    pub const RCON_OFF: &str = "rcon_off";
    /// No restart countdown is under way.
    pub const NO_COUNTDOWN: &str = "no_countdown";
    /// The schedule asked for can't run (params: `why`).
    pub const SCHEDULE_INVALID: &str = "schedule_invalid";
    /// RCON talks only to a server that's Running.
    pub const RCON_NOT_RUNNING: &str = "rcon_not_running";
    /// The command ends or restarts the server: Stop or Restart does that, and verifies the save.
    pub const RCON_ENDS_SERVER: &str = "rcon_ends_server";
    /// The command acts on the live world, with no snapshot first: send it again confirmed.
    pub const RCON_CONFIRM_LIVE_WORLD: &str = "rcon_confirm_live_world";
    /// Three wrong passwords in a row: no more tries until the password changes.
    pub const RCON_LOCKED_OUT: &str = "rcon_locked_out";
    /// The server refused the RCON password.
    pub const RCON_REFUSED: &str = "rcon_refused";
    /// Nothing answered on RCON's port.
    pub const RCON_UNREACHABLE: &str = "rcon_unreachable";
    /// The connection failed or went quiet after the line was sent: it may have run.
    pub const RCON_LOST: &str = "rcon_lost";
    /// An empty line, one over the length sent, or one with a line break.
    pub const RCON_LINE_INVALID: &str = "rcon_line_invalid";
    /// RCON on needs a password.
    pub const RCON_NEEDS_PASSWORD: &str = "rcon_needs_password";
    /// The RCON line is busy with another; one at a time (finding 7).
    pub const RCON_BUSY: &str = "rcon_busy";
    /// The queued setting edits can't be read.
    pub const SETTINGS_UNREADABLE: &str = "settings_unreadable";
    /// A setting's value isn't one it takes.
    pub const SETTING_INVALID: &str = "setting_invalid";
    /// Nothing is queued for that setting.
    pub const NO_SETTING_EDIT: &str = "no_setting_edit";
    /// A setting queued for this stop and its file disagree: keep yours or the file's first.
    pub const SETTINGS_CONFLICT: &str = "settings_conflict";
    /// A raw save holds a change no key edit expresses; `line` names it (from 1) when it's there.
    pub const RAW_LINE_REFUSED: &str = "raw_line_refused";
    /// An edited key's line in the file isn't what was shown: read the file again.
    pub const RAW_FILE_CHANGED: &str = "raw_file_changed";
    /// Not one of the four inis, or one too large for the raw view.
    pub const RAW_FILE_REFUSED: &str = "raw_file_refused";
    /// There's no Game.ini yet: the server writes it at its first start.
    pub const RCON_NO_GAME_INI: &str = "rcon_no_game_ini";
    /// A start's warning: RCON's settings can't be read, so its port wasn't checked.
    pub const RCON_PORT_UNCHECKED: &str = "rcon_port_unchecked";
}

/// What the Overwatch sends without being asked. TypeScript calls it `OverwatchEvent` so it never
/// shadows the browser's own `Event`.
#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/", rename = "OverwatchEvent")]
pub enum Event {
    /// The whole status, after any change (`mosaic_core::conduit::client::SNAPSHOT_EVENT`).
    /// Boxed: it's several times the size of any other event.
    Snapshot(Box<Snapshot>),
    /// A long operation under way (`gui-plumbing.md` §2): sent at every look the watchkeeper
    /// takes on its own clock while it lasts, to the clients connected then.
    OpProgress(OpProgress),
    /// A long operation has ended (`gui-plumbing.md` §2). Sent once, to the clients connected
    /// then, and journaled whole, so `op_status` answers it later; a stop that ended a run
    /// leaves the same outcome in the snapshot's `last_exit`, with its `op_id`. Boxed: an
    /// outcome carries a whole exit's facts.
    OpDone(Box<OpDone>),
}

#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct OpProgress {
    pub op_id: String,
    pub kind: OpKind,
    /// What moved at this tick; null until two samples exist or this tick's sample failed.
    pub activity: Option<Activity>,
    /// A stop's: the server took the stop (its control window has gone, or its log says its
    /// exit was requested after the stop was asked for). Always false for a start.
    pub acknowledged: bool,
    /// A start's: how far it has proven itself. Null for a stop.
    pub stage: Option<StartStage>,
}

/// Read back from the journal by `op_status`, so it deserializes as it serializes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct OpDone {
    pub op_id: String,
    pub kind: OpKind,
    pub outcome: OpOutcome,
}

/// `{"ok": …}` with the operation's result, or `{"err": …}` with why it ended without one: the
/// shape of a response's result (`mosaic_core::conduit::Outcome`). A client reads the result
/// by `kind`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum OpOutcome {
    Ok(OpResult),
    Err(Error),
}

/// A finished operation's result: a stop's is how the run ended; a start's, the server it
/// started; a restart's, both. Each shape denies fields it doesn't have, so a result read back
/// from the journal is never taken for another kind's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(untagged)]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum OpResult {
    Stopped(ExitFacts),
    Started(Started),
    Restarted(Restarted),
    Updated(Updated),
}

/// An update's result (`conan-automation.md`, amendment of 2026-11-21): what it updated, verified
/// by the manifests, and the before-update slot when one was taken.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Updated {
    /// The server build it updated to; null when the installed one was the latest.
    pub server: Option<String>,
    /// How many Workshop mods it downloaded or validated.
    pub workshop: u32,
    /// The before-update slot; null when nothing new was found, so none was needed.
    pub snapshot: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum OpKind {
    Start,
    Update,
    Stop,
    Restart,
}

/// A restart's result: how its stop ended the old run (verified, or there'd be no start), and
/// the server its start brought up, ready.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Restarted {
    pub stopped: ExitFacts,
    pub started: Started,
}

/// Every message this Overwatch sends.
pub type Message = OverwatchMessage<Snapshot, Event>;

/// The whole status, sent in full on every change, with a revision that grows by one each
/// time (`gui-plumbing.md` §2, "Events"). Everything a GUI shows comes from here; it
/// computes nothing about the server itself (`CLAUDE.md` §6.4).
#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Snapshot {
    pub revision: u64,
    /// The install's final path.
    pub install: String,
    pub overwatch: OverwatchInfo,
    pub state: State,
    /// Why the state is Unknown; for Stopping, `stopping_outside_mosaic` when the server's own
    /// log shows its exit requested and Mosaic didn't ask; what a Stalled server was doing
    /// (`running`, `stopping`, `stopping_outside_mosaic`, `starting`, or an Unknown reason);
    /// null otherwise.
    pub reason: Option<String>,
    /// When the state (or its reason) last changed, ISO 8601 UTC: for display only.
    pub since: String,
    /// The process the state is about: the managed run, or the Foreign process.
    pub server: Option<ServerFacts>,
    /// The stop Mosaic asked for that's under way; null when none is.
    pub stop: Option<StopFacts>,
    /// The start Mosaic asked for that's under way; null when none is.
    pub start: Option<StartFacts>,
    /// The restart Mosaic asked for that's under way, naming the stop and the start it's made
    /// of (`stop` and `start` above, while each is under way); null when none is.
    pub restart: Option<RestartFacts>,
    /// What moved in the managed run's CPU time and I/O at the latest tick; null until
    /// two samples exist or that tick's sample failed.
    pub activity: Option<Activity>,
    /// How the last run this Overwatch knew of ended.
    pub last_exit: Option<ExitFacts>,
    /// A mount or a wipe on record: under way, or halted with the world's place empty
    /// (`mount_interrupted`). Null when none is.
    pub stowage: Option<StowageFacts>,
    /// With no server running, `game_0.db-wal` or `-shm` beside the world: the last exit was
    /// unclean (saves §7). What `integrity_check` found on a copy of the world with its
    /// `-wal`; a passing check doesn't prove the game state is complete. Null when the world
    /// is clean, or a server runs.
    pub unclean_world: Option<AssayFacts>,
    pub ledger: LedgerFacts,
    /// Data folders of moved installs that this one could take over (D1).
    pub orphans: Vec<OrphanFacts>,
    /// Data folders the look for moved installs couldn't check. While any are listed,
    /// `orphans` may be incomplete, and an empty list doesn't mean there are none.
    pub orphan_problems: Vec<String>,
    /// Records the Overwatch couldn't keep (its memoir or journal), or a ledger change it can't
    /// yet write: an incomplete history, said out loud.
    pub record_failures: Vec<String>,
    /// What the Overwatch can do for this install now, each as it stands, for the window's
    /// status strip (`ui-spec.md`, amendment of 2026-11-19, item 4).
    pub capabilities: Vec<CapabilityFacts>,
    /// What the managed run says about itself in its log (`sitrep`); null with no run bound to a
    /// log, or before its startup report.
    pub report: Option<ReportFacts>,
    /// The managed run's live readings; null with no run watched (`conan-dev-workflow.md`, A5
    /// decisions of 2026-11-19).
    pub metrics: Option<MetricsFacts>,
    /// How players reach the server and what it runs: never a secret (the passwords are a
    /// method of their own, `passwords`).
    pub reach: ReachFacts,
    /// The mod list, as `modlist.txt` holds it, with the edit queued for the next stop.
    pub mod_list: ModListFacts,
    /// The server build installed, and the branch the install is kept on.
    pub build: BuildFacts,
    /// The managed run held Stalled, and whether the window should ask about a scuttle; null
    /// while it isn't Stalled.
    pub stall: Option<StallFacts>,
    pub rcon: RconFacts,
    pub essentials: EssentialsFacts,
    /// Queued setting edits the server's own change met at the stop, each waiting for the user to
    /// keep one value: the window's rail calls the Settings screen to them.
    pub setting_conflicts: u32,
    pub schedule: ScheduleFacts,
    pub can: Can,
}

/// The schedule as it runs (`conan-automation.md`, amendment of 2026-12-25).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ScheduleFacts {
    /// The next scheduled restart, server-local, while scheduled restarts are on.
    pub next: Option<LocalMinute>,
    pub countdown: Option<CountdownFacts>,
    /// The last thing the schedule did that it says: a skip, a miss, a cancel, an abort or a
    /// refusal, in words. Until the next countdown arms.
    pub notice: Option<String>,
    /// The schedule can't be read, or the local time can't: nothing is armed while it lasts.
    pub problem: Option<String>,
}

/// A wall-clock minute, server-local.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct LocalMinute {
    /// `2026-12-26`.
    pub date: String,
    /// `04:00`, 24-hour.
    pub time: String,
    /// 0 for Sunday to 6 for Saturday.
    pub weekday: u8,
}

/// A restart countdown under way: one at a time, every reason joined to it (§1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct CountdownFacts {
    /// Seconds until the restart is asked for, as of this snapshot.
    pub seconds_left: u64,
    /// When it ends, ISO 8601 UTC: for display between snapshots.
    pub ends_at: String,
    pub reasons: Vec<CountdownReason>,
    /// RCON is on, so the warnings reach players; off, they aren't warned in-game, and the
    /// restart still saves by `WM_CLOSE`.
    pub warned: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CountdownReason {
    /// A scheduled restart time.
    Scheduled { at: LocalMinute },
    /// An update the check found.
    Update,
}

/// A stall of the managed run, and the question it brings (`conan-lifecycle.md`, amendment of
/// 2026-11-21, item 4). The clock decides only when to ask; the answer is the user's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct StallFacts {
    /// When this stall began, ISO 8601 UTC: for display only.
    pub since: String,
    /// The install's `stall_ask_minutes`; null when `settings.json` can't be read (`problem`),
    /// and then the question is asked at once.
    pub ask_after_minutes: Option<u32>,
    pub problem: Option<String>,
    /// Ask whether to scuttle: Stalled without a break for `ask_after_minutes`.
    pub ask: bool,
}

/// The server's own startup report, with its latest status report.
#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ReportFacts {
    pub name: String,
    pub map: String,
    /// What the server runs with, whatever any file says (evidence finding 5).
    pub max_players: u32,
    /// Null until the first, 60 s into the run.
    pub status: Option<StatusFacts>,
}

/// A status report, as the server wrote it every 60 s of its uptime.
#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct StatusFacts {
    /// When the server wrote it, ISO 8601 UTC.
    pub at: String,
    pub uptime_seconds: u64,
    pub players: u32,
    /// Frames per second over the minute: lowest, average, highest.
    pub fps_min: f64,
    pub fps_avg: f64,
    pub fps_max: f64,
}

/// The managed run's live readings, by the Overwatch's own look at the process, and who is on it
/// by the server query (`roll_call`).
#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct MetricsFacts {
    /// Its working set and peak, in bytes; null when they couldn't be read at this look.
    pub working_set: Option<u64>,
    pub peak_working_set: Option<u64>,
    /// Its CPU over the last look or so, as a percentage of one core (100 = a whole core); null
    /// until two looks exist.
    pub cpu_core_percent: Option<f64>,
    /// Who is connected, by the server query; null when it hasn't answered, with why in
    /// `players_problem`. Names are player data: shown, never kept.
    pub players: Option<Vec<PlayerFacts>>,
    pub players_problem: Option<String>,
    /// When the player list was asked for, ISO 8601 UTC.
    pub players_at: Option<String>,
    /// Its disk and other I/O since it started; null when they couldn't be read at this look.
    pub io: Option<IoFacts>,
    /// How busy the whole machine is, all cores together, as a percentage; null until two looks.
    pub machine_load_percent: Option<f64>,
}

/// A process's I/O since it started, as Windows counts it: reads and writes (files, and the
/// network for some calls) and everything else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct IoFacts {
    pub read_ops: u64,
    pub read_bytes: u64,
    pub write_ops: u64,
    pub write_bytes: u64,
    pub other_ops: u64,
    pub other_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct PlayerFacts {
    pub name: String,
    /// Seconds connected, as the server counts them.
    pub seconds: f64,
}

/// How players reach the server, and the mods it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ReachFacts {
    /// This machine's IPv4 addresses on its local network.
    pub local_addresses: Vec<String>,
    /// Why they couldn't be read, when they couldn't.
    pub local_problem: Option<String>,
    /// The game port players connect to: the one the run announced, else the install's setting.
    pub game_port: Option<u16>,
    /// The install's ports as its settings name them; null when they can't be read.
    pub settings_ports: Option<PortFacts>,
    /// The run announced a game or query port its install's settings don't name: a run started
    /// outside Mosaic on other ports (`docs/evidence/conan-server-stats-2026-11-19.md` §5).
    pub ports_differ: bool,
    pub mods: ModsFacts,
}

impl ReachFacts {
    /// Before anything has been read: no address, no port, no mod list.
    pub fn unread() -> ReachFacts {
        ReachFacts {
            local_addresses: Vec::new(),
            local_problem: None,
            game_port: None,
            settings_ports: None,
            ports_differ: false,
            mods: ModsFacts { listed: None, mounted: None, not_mounted: 0, problem: None },
        }
    }
}

/// The mods: what `modlist.txt` lists, and, once a run has booted, which it mounted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ModsFacts {
    /// How many lines the list holds; null when it can't be read (`problem` says why); 0 with no list.
    pub listed: Option<u32>,
    /// How many `.pak` files the current run mounted; null with no run, or before its mods
    /// mounted.
    pub mounted: Option<u32>,
    /// How many lines a run that's Running didn't mount: the mods that failed to load. Which
    /// ones, `mod_lines` says, line by line (`mounted`).
    pub not_mounted: u32,
    pub problem: Option<String>,
}

/// The server build (`conan-automation.md`, A4.2 opening, items 1 and 5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct BuildFacts {
    /// The build Steam's manifest says is installed; null with no manifest (an install SteamCMD
    /// didn't make) or one that can't be read (`problem` says why).
    pub installed: Option<String>,
    /// The branch that build came from, as Steam's manifest names it.
    pub installed_branch: Option<String>,
    /// The branch Mosaic keeps the install on; null when its settings can't be read.
    pub branch: Option<Branch>,
    /// The installed build came from another branch than the one Mosaic keeps it on: the next
    /// update moves it (A4.2).
    pub branch_differs: bool,
    pub problem: Option<String>,
    /// The branch's latest build, as the last check that answered read it.
    pub latest: Option<String>,
    /// When the last check ended, answered or not; null before the first.
    pub checked_at: Option<String>,
    /// Why the last check failed; null when it answered (or none has run).
    pub check_problem: Option<String>,
    /// A check runs now: its try, 1 to 3 (0 while SteamCMD is being fetched or readied).
    pub checking_try: Option<u32>,
    /// The last check's latest build isn't the one installed.
    pub update_found: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct AddWorkshopModParams {
    /// A Workshop item's link, or its id, as the person pasted or dropped it.
    pub link: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct WorkshopModAdded {
    pub id: String,
    /// Its name on the Workshop.
    pub title: Option<String>,
    /// SteamCMD is downloading it now; its line is written once it's there.
    pub downloading: bool,
    /// Its line is written now (it was already downloaded, and the server is stopped).
    pub written: bool,
    /// It waits for SteamCMD, already busy with this install while the server is stopped: it's
    /// downloaded as soon as SteamCMD is done. False when it waits for the next start instead, or
    /// doesn't wait.
    pub after_download: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct UpdateCheckRequested {
    /// True: a check was already running, and this joined it.
    pub joined: bool,
}

/// The mod list (`conan-mods.md`, A4.1's contract).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ModListFacts {
    /// How many lines `modlist.txt` holds; 0 with no file. The lines themselves are asked for
    /// with `mod_lines`, so the snapshot stays the same size however many mods there are
    /// (amendment of 2026-12-23).
    pub lines: u32,
    /// Changes whenever anything `mod_lines` would answer changes: the file's lines, the queued
    /// edit or its conflict, or any line's facts (a name read, a mount seen). A window asks for
    /// the lines again when it changes.
    pub revision: String,
    /// The file's base, for an edit made from these lines; null when it can't be read
    /// (`problem` says why), and then no edit is taken.
    pub base: Option<String>,
    pub problem: Option<String>,
    /// What an edit sent now does: `now` written at once, `at_next_stop` queued.
    pub applies: EditApplies,
    pub pending: Option<PendingModList>,
    /// Why the docket can't be read, when it can't: an edit may be waiting that isn't shown.
    pub pending_problem: Option<String>,
    /// A Workshop mod downloading now for the list (the state Updating), by id.
    pub downloading: Option<String>,
    /// How many Workshop mods wait for the next start, asked for while they couldn't be
    /// downloaded; they're downloaded and added then.
    pub waiting: u32,
    /// What the last Workshop download couldn't do.
    pub download_problem: Option<String>,
    /// A Steam Web API key is kept, so the Workshop can be searched. Never the key itself.
    pub steam_key: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum EditApplies {
    Now,
    AtNextStop,
}

/// One line of the mod list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ModLineFacts {
    pub path: String,
    /// For a Workshop line, its name on the Workshop once the update check has read it; for a
    /// Local line, the name its packed `modinfo.json` gives (A4.4); else its `.pak` file's stem.
    pub name: String,
    /// The picture on Steam's image host, once the check has read it: a Workshop line's item's,
    /// or for a Local line without a Dev Kit preview, the item its pak names. Null otherwise.
    pub picture: Option<String>,
    /// The last check found Steam has no such Workshop item any more (A4.3 opening, item 5).
    pub gone_from_workshop: bool,
    /// A Local line from a Dev Kit cook whose mod has a `preview.png`: its picture is asked for
    /// with `mod_picture` (user, 2026-11-20).
    pub local_picture: bool,
    /// The Workshop item its folder names; null for a Local line.
    pub workshop_id: Option<String>,
    /// For a Local line, the Workshop item its packed `modinfo.json` names (`mainClient`). Never
    /// updated or downloaded by Mosaic: the line stays local (A4.4 opening, item 4).
    pub packed_workshop_id: Option<String>,
    /// Why a Local line's packed `modinfo.json` can't be read, in words; its name is then its
    /// file's.
    pub packed_problem: Option<String>,
    /// A Local line whose pak names a Workshop item that's also on the same list as a Workshop
    /// line: the same mod twice. Reported; neither line is touched.
    pub twin: bool,
    /// Why its file can't be read: `not_absolute`, `missing` or `unreadable`; null when it can.
    pub problem: Option<String>,
    /// Whether the run that's Running mounted it; null with no such run, or before its mods
    /// mounted.
    pub mounted: Option<bool>,
}

/// The edit queued for the next stop. Its lines, and a conflict's, are asked for with
/// `mod_lines`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct PendingModList {
    /// How many lines are queued.
    pub lines: u32,
    pub queued_at: String,
    /// How many lines the file held when it turned out to hold something other than the edit's
    /// base: the user chooses (`resolve_mod_list`). Null while there's no conflict.
    pub conflict: Option<u32>,
}

/// Which list `mod_lines` reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum ModLineList {
    /// `modlist.txt` as it is.
    File,
    /// The edit queued for the next stop.
    Queued,
    /// The file's lines that a queued edit conflicts with.
    Conflict,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ModLinesParams {
    pub list: ModLineList,
    /// The first line wanted, counted from 0: 0, then each page's `next`.
    pub from: u32,
}

/// One page of a mod list's lines, as many as fit well inside one message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ModLinesPage {
    /// The snapshot's `mod_list.revision` these lines were read at. Pages read at different
    /// revisions don't belong together: start again from 0.
    pub revision: String,
    pub lines: Vec<ModLineFacts>,
    /// How many lines the list holds.
    pub total: u32,
    /// Where the next page starts; null on the last.
    pub next: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SetModListParams {
    /// The base of the file the edit was made from, as the snapshot gave it.
    pub base: String,
    /// Every line wanted, in order.
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ModListSet {
    /// True: written now. False: queued for the next stop.
    pub written: bool,
    /// Where the replaced file was kept, when one was written over.
    pub kept: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ModListEditDiscarded {
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum ModListKeep {
    Yours,
    File,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ResolveModListParams {
    pub keep: ModListKeep,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ModListResolved {
    /// True: yours was written now. False: yours is queued again, or the file's was kept.
    pub written: bool,
}

/// The join and admin passwords from the server's inis (`charter`), for the window to show
/// on request. Null: none is set. Secrets: never in a snapshot, never logged (`CLAUDE.md` §8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Passwords {
    pub join: Option<String>,
    pub admin: Option<String>,
    pub rcon: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct PublicAddress {
    pub address: String,
}

/// One of the Overwatch's capabilities, as it stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct CapabilityFacts {
    pub name: Capability,
    pub status: CapabilityStatus,
    /// Why it isn't fully there; null when it is.
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum Capability {
    /// Watching the install's processes: the state rests on read facts.
    Process,
    /// Keeping its records: the ledger, the journal and the memoir.
    Records,
    /// Talking to the server through RCON; listed only while `Game.ini` turns it on.
    Rcon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum CapabilityStatus {
    Ok,
    /// Working, with something wrong that the detail says.
    Degraded,
    /// Not working now.
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum State {
    /// The facts don't settle it; `reason` says which (`conan-lifecycle.md` §2). Never
    /// shown as Stopped.
    Unknown,
    /// No server runs from the install.
    Stopped,
    /// Mosaic's own run is alive and not yet ready, or its start is checking for updates.
    Starting,
    /// A start's update is downloading: the install's own SteamCMD runs against it, and the
    /// server is stopped by definition (`conan-lifecycle.md` §2; A4.2c's contract).
    Updating,
    /// Alive and ready: its control window, and its game and query ports owned.
    Running,
    /// A stop Mosaic asked for is under way, or, with `reason` `stopping_outside_mosaic`, the
    /// server's own log shows its exit requested by someone else: it's shutting down, and
    /// there's no stop of Mosaic's to join.
    Stopping,
    /// The managed run is alive and its CPU time and I/O stand still; `reason` says what it
    /// was doing. Reported, never acted on; held long enough, the window asks whether to scuttle
    /// (`stall`).
    Stalled,
    /// A server runs that this Overwatch didn't start or can't verify. Never touched without a
    /// decision (Adopt).
    Foreign,
    /// The install was laid for a new server and its server isn't downloaded yet (`slipway`):
    /// nothing can run from it until `provision` has put it there.
    NotInstalled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct OverwatchInfo {
    pub version: String,
    pub pid: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ServerFacts {
    pub pid: u32,
    /// Creation time, ISO 8601 UTC to 100 ns: with the PID, the process's identity. Adopt
    /// names the server by these two.
    pub created: String,
    pub image: String,
    pub role: census::Role,
    /// Null for a Foreign process.
    pub origin: Option<Origin>,
    pub started_by_stub: bool,
    pub control_window: bool,
    /// The ports its log announced (`run_log`); null until it has.
    pub game_port: Option<u16>,
    pub query_port: Option<u16>,
    /// It has used CPU time since it was created; a suspended stub hasn't.
    pub cpu_used: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct StopFacts {
    pub op_id: String,
    /// When it was asked for, ISO 8601 UTC.
    pub requested_at: String,
    /// The server took the stop: its control window has gone, or its log says its exit was
    /// requested after the stop was asked for.
    pub acknowledged: bool,
    /// When Windows accepted a force request; null while its outcome is unconfirmed.
    pub forced: Option<String>,
    /// The force is a scuttle, the user's emergency kill.
    pub scuttle: bool,
}

impl From<&StopRecord> for StopFacts {
    fn from(record: &StopRecord) -> StopFacts {
        StopFacts {
            op_id: record.op_id.clone(),
            requested_at: record.requested_at.clone(),
            acknowledged: record.acknowledged,
            forced: record.forced.clone(),
            scuttle: record.scuttle,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct StartFacts {
    pub op_id: String,
    /// When it was asked for, ISO 8601 UTC.
    pub requested_at: String,
    pub stage: StartStage,
    /// The ports the server was asked to bind.
    pub ports: PortFacts,
    /// The update stage alone (the Update button), with no start after it.
    pub update: bool,
}

impl From<&Operation> for StartFacts {
    fn from(operation: &Operation) -> StartFacts {
        StartFacts {
            update: operation.kind == crate::ledger::OperationKind::Update,
            op_id: operation.op_id.clone(),
            requested_at: operation.requested_at.clone(),
            stage: operation.stage,
            ports: PortFacts { game: operation.ports.game, query: operation.ports.query },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct RestartFacts {
    pub op_id: String,
    /// When it was asked for, ISO 8601 UTC.
    pub requested_at: String,
    pub stage: RestartStage,
    /// Its stop's `op_id`.
    pub stop: String,
    /// Its start's `op_id`, once its start has begun.
    pub start: Option<String>,
}

impl From<&RestartRecord> for RestartFacts {
    fn from(record: &RestartRecord) -> RestartFacts {
        RestartFacts {
            op_id: record.op_id.clone(),
            requested_at: record.requested_at.clone(),
            stage: record.stage,
            stop: record.stop.clone(),
            start: record.start.clone(),
        }
    }
}

/// A start's result: the server it started, ready.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Started {
    pub pid: u32,
    /// Creation time, ISO 8601 UTC to 100 ns: with the PID, the server's identity.
    pub created: String,
    /// The ports its log announced, which it owns.
    pub game_port: Option<u16>,
    pub query_port: Option<u16>,
    /// They're the ports it was asked to bind. False is reported, never corrected: *verify*
    /// until a boot with other ports has been observed (lifecycle amendment of 2026-11-01).
    pub ports_as_asked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Activity {
    pub cpu: bool,
    pub io: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ExitFacts {
    pub class: ExitClass,
    pub reason: Option<String>,
    pub pid: u32,
    pub created: String,
    /// Only for an exit the Overwatch watched (it held the process handle). An exit that
    /// happened while no Overwatch ran has none.
    pub exit_code: Option<u32>,
    /// Crash recovery may apply: only to a run Mosaic spawned.
    pub recoverable: bool,
    /// When the Overwatch classified it.
    pub observed: String,
    /// The stop the run ended under, when Mosaic had asked for one.
    pub op_id: Option<String>,
    /// The folder of the crash's record (`crash.json` and the run's last log lines), when
    /// the exit was a crash and the record could be written.
    pub crash_record: Option<String>,
    /// For a clean exit: its snapshot into the hold, pending until it's taken.
    pub snapshot: Option<AfterStopSnapshot>,
    /// For a scuttled run: the offer to restore a world from before it, and how it closed.
    pub restore_offer: Option<RestoreOffer>,
}

impl From<&ExitRecord> for ExitFacts {
    fn from(record: &ExitRecord) -> ExitFacts {
        ExitFacts {
            class: record.class,
            reason: record.reason.clone(),
            pid: record.pid,
            created: Ticks(record.created).to_string(),
            exit_code: record.exit_code,
            recoverable: record.recoverable,
            observed: Ticks(record.observed).to_string(),
            op_id: record.op_id.clone(),
            crash_record: record.crash_record.clone(),
            snapshot: record.snapshot.clone(),
            restore_offer: record.restore_offer.clone(),
        }
    }
}

/// What an integrity check on a copy of the world found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct AssayFacts {
    pub result: AssayResult,
    /// What the check listed when it failed, or why it couldn't be made; empty when sound.
    pub detail: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum AssayResult {
    /// `integrity_check` answered `ok`.
    Sound,
    /// The check ran and found the database damaged, or not a database.
    Failed,
    /// The copy or the check couldn't be made.
    Unreadable,
    /// A server from the install ran (or may have) around the copy, or the world changed
    /// while it was copied.
    WorldInUse,
}

impl AssayResult {
    pub fn as_str(self) -> &'static str {
        match self {
            AssayResult::Sound => "sound",
            AssayResult::Failed => "failed",
            AssayResult::Unreadable => "unreadable",
            AssayResult::WorldInUse => "world_in_use",
        }
    }
}

impl From<&Assay> for AssayFacts {
    fn from(assay: &Assay) -> AssayFacts {
        let (result, detail) = match assay {
            Assay::Sound => (AssayResult::Sound, Vec::new()),
            Assay::Failed(found) => (AssayResult::Failed, found.clone()),
            Assay::Unreadable(why) => (AssayResult::Unreadable, vec![why.clone()]),
            Assay::WorldInUse => (AssayResult::WorldInUse, Vec::new()),
        };
        AssayFacts { result, detail }
    }
}

/// The start preflight's report (`conan-lifecycle.md` §3, amendment of 2026-11-01).
#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Preflight {
    /// Nothing refuses: a Start would go ahead, with any warnings said.
    pub clear: bool,
    /// What would refuse a Start, each as the typed error the Start would give.
    pub refusals: Vec<Error>,
    /// What a Start would go ahead despite, each with its code and the facts behind it.
    pub warnings: Vec<Error>,
    /// The ports checked; null when the install's settings couldn't be read.
    pub ports: Option<PortFacts>,
    /// The world's check, when the last exit left it unclean and no server runs.
    pub unclean_world: Option<AssayFacts>,
    /// The mods `modlist.txt` names, in order; null when there's no list, or it can't be read.
    pub mods: Option<Vec<String>>,
    pub memory: MemoryFacts,
}

/// The instance's UDP ports, from its settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct PortFacts {
    pub game: u16,
    pub query: u16,
}

/// Memory free now, in bytes, and what the last watched run needed at its peaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct MemoryFacts {
    /// Null when the machine's memory couldn't be read (a warning says so).
    pub available_physical: Option<u64>,
    pub available_commit: Option<u64>,
    /// Null until a run has been watched to its exit, or while the ledger that records it
    /// can't be read (a refusal says so).
    pub last_run: Option<FootprintFacts>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct FootprintFacts {
    pub pid: u32,
    pub created: String,
    pub peak_working_set: u64,
    pub peak_commit: u64,
    /// When the peaks were read, at the run's exit.
    pub observed: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct LedgerFacts {
    pub status: LedgerStatus,
    /// What's wrong with it, when it isn't fine.
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum LedgerStatus {
    Fine,
    Missing,
    Unreadable,
    Newer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct OrphanFacts {
    pub id: String,
    /// The path it was kept for, which no longer exists.
    pub install: String,
    pub last_written: Option<String>,
}

/// Whether each action is allowed now, and if not, why. A GUI greys a control by reading
/// this, never by working out the rule itself (`CLAUDE.md` §6.4). The Overwatch enforces
/// every request regardless.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Can {
    pub adopt: Permission,
    pub discard_ledger: Permission,
    pub adopt_ledger: Permission,
    /// Only the state is checked here; the start's preflight may still refuse it.
    pub start: Permission,
    /// Allowed during a restart's stop, and between its stop and its start: a Stop then makes the
    /// restart give way, so no start follows.
    pub stop: Permission,
    pub scuttle: Permission,
    pub dismiss_restore: Permission,
    /// Only the state is checked here; the restart's check of its settings and mod list
    /// before its stop may still refuse it, as its start's preflight may after.
    pub restart: Permission,
    /// Only the state is checked here; a missing world refuses the capture itself.
    pub capture: Permission,
    /// Allowed while a mount is halted too: a mount is how its world's place is filled.
    pub mount: Permission,
    pub wipe: Permission,
    /// The Update button: only while nothing runs from the install, and only for an install
    /// Steam's manifest records.
    pub update: Permission,
    /// Download the server into a laid install: only while it waits for it, and nothing is
    /// under way.
    pub provision: Permission,
    /// An RCON line: RCON on, the server Running, not locked out. Each line's own refusals are
    /// the command's.
    pub rcon_command: Permission,
    pub broadcast: Permission,
    /// Changing the switch or the password: written while the server's files may be, queued
    /// otherwise.
    pub set_rcon: Permission,
    /// Saving Home's Essentials (written or queued) and the launch settings.
    pub set_settings: Permission,
    /// A restart countdown is under way to abort.
    pub abort_countdown: Permission,
}

/// A mount or a wipe on record, as the snapshot shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct StowageFacts {
    pub op_id: String,
    pub kind: StowageKind,
    pub requested_at: String,
    pub stage: StowageStage,
    /// The slot the world was, or is being, moved into.
    pub slot: String,
    /// A mount's source, as a person reads it.
    pub source: Option<String>,
}

impl From<&Stowage> for StowageFacts {
    fn from(record: &Stowage) -> StowageFacts {
        StowageFacts {
            op_id: record.op_id.clone(),
            kind: record.kind,
            requested_at: record.requested_at.clone(),
            stage: record.stage,
            slot: record.slot.clone(),
            source: record.source.as_ref().map(crate::hold::Source::describe),
        }
    }
}

/// A slot: its folder name and its manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SlotFacts {
    pub name: String,
    pub manifest: Manifest,
    /// Its world may be from another server build than the installed one, or a build isn't
    /// known: a mount asks for `accept_other_build` (saves §4.2). Reported, so no window works
    /// it out (`ui-spec.md` §0.1).
    pub other_build: bool,
}

impl SlotFacts {
    pub fn of(slot: &Slot, installed: Option<&str>) -> SlotFacts {
        let other_build = crate::hold::other_build(slot.manifest.server_build.as_deref(), installed);
        SlotFacts { name: slot.name.clone(), manifest: slot.manifest.clone(), other_build }
    }
}

/// One of Conan's own copies of the world, mountable, never written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ConanBackupFacts {
    pub file: String,
    /// The pre-upgrade snapshot, from the build before the last server update; otherwise one
    /// of the rolling backups.
    pub upgrade: bool,
    /// Its last write, ISO 8601 UTC.
    pub modified: String,
    pub size: u64,
    /// From another server build: Conan's pre-upgrade snapshot is, by what it is. A rolling
    /// backup is this install's own and isn't.
    pub other_build: bool,
}

impl From<&ConanBackup> for ConanBackupFacts {
    fn from(backup: &ConanBackup) -> ConanBackupFacts {
        ConanBackupFacts { file: backup.file.clone(), upgrade: backup.upgrade, modified: backup.modified.to_string(), size: backup.size, other_build: backup.upgrade }
    }
}

/// A folder in the hold that isn't a slot, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct NotASlot {
    pub name: String,
    pub problem: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Slots {
    /// The slots folder, `<install>\Mosaic-Backups`.
    pub folder: String,
    /// Newest first.
    pub slots: Vec<SlotFacts>,
    /// Staging folders an interrupted capture or stow left: never slots. Delete takes them.
    pub incomplete: Vec<String>,
    pub not_slots: Vec<NotASlot>,
    /// Newest first.
    pub conan_backups: Vec<ConanBackupFacts>,
    /// The hold's archived copies of Conan's backups, by archived name, newest first by the time
    /// Conan wrote them (saves amendment of 2026-11-18, later still).
    pub archive: Vec<ConanBackupFacts>,
    /// The installed server build, from Steam's manifest; null when it can't be read.
    pub server_build: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct CaptureParams {
    /// One folder name: no `\ / : * ? " < > |`, no surrounding dots or spaces.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Captured {
    pub slot: SlotFacts,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct DeleteSlotParams {
    /// A slot's name, or a staging folder's, as `slots` listed it.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct SlotDeleted {
    pub name: String,
}

/// Exactly one source: `slot`, `conan_backup` or `archived`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct MountParams {
    /// A slot's name, as `slots` listed it.
    #[serde(default)]
    pub slot: Option<String>,
    /// One of Conan's backups, by its file name, as `slots` listed it.
    #[serde(default)]
    pub conan_backup: Option<String>,
    /// An archived copy of one of Conan's backups, by its archived name, as `slots` listed it.
    #[serde(default)]
    pub archived: Option<String>,
    /// A world file anywhere on the machine, by its absolute path: a `.db` that isn't this
    /// install's world, in no install a server runs from. Only read; its build is unknown, so
    /// `accept_other_build` is needed (`build-plan.md`, amendment of 2026-12-24).
    #[serde(default)]
    pub path: Option<String>,
    /// Go ahead although the world being replaced fails, or can't be given, its check. It's
    /// kept in its slot, marked (saves amendment of 2026-11-18, item 2).
    #[serde(default)]
    pub accept_damaged_world: bool,
    /// Go ahead although the source fails, or can't be given, its check (saves §4.2).
    #[serde(default)]
    pub accept_damaged_source: bool,
    /// Go ahead although the source is from another server build, or either build is unknown.
    #[serde(default)]
    pub accept_other_build: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Mounted {
    pub op_id: String,
    /// The source, as a person reads it.
    pub source: String,
    pub source_check: AssayFacts,
    /// The slot the replaced world went into; null when its place was already empty.
    pub before: Option<SlotFacts>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct WipeParams {
    /// Also delete Conan's rolling backups, after the world is in its slot (saves §5.4). The
    /// upgrade snapshot is never deleted.
    #[serde(default)]
    pub delete_rolling_backups: bool,
    /// Go ahead although the world fails, or can't be given, its check. It's kept in its slot,
    /// marked.
    #[serde(default)]
    pub accept_damaged_world: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Wiped {
    pub op_id: String,
    /// The slot the world went into; null when no world files were found.
    pub before: Option<SlotFacts>,
    pub rolling_backups_deleted: Vec<String>,
    /// Rolling backups that couldn't be deleted, and why.
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Permission {
    pub allowed: bool,
    /// The refusal code when it isn't: the same code the request itself would get.
    pub reason: Option<String>,
}

impl Permission {
    pub fn allowed() -> Permission {
        Permission { allowed: true, reason: None }
    }

    pub fn denied(reason: &str) -> Permission {
        Permission { allowed: false, reason: Some(reason.into()) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct AdoptParams {
    /// The Foreign server's PID and creation time, as the snapshot showed them.
    pub pid: u32,
    pub created: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Adopted {
    pub pid: u32,
    pub created: String,
    /// The log the run was bound to; null when none could be found, so its exit won't be
    /// verifiable (`log_missing`).
    pub log: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct StartRequested {
    /// The start's id: its stages arrive as `op_progress` and its outcome as `op_done`, with
    /// this id.
    pub op_id: String,
    /// A start was already under way and this request joined it; nothing was started twice.
    pub joined: bool,
    /// What the preflight warned of and the start went ahead despite (an unclean last exit,
    /// too little memory). Empty for a joined start.
    pub warnings: Vec<Error>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct StopRequested {
    /// The stop's id: its outcome arrives as `op_done` with this id, and stays in
    /// `last_exit.op_id`.
    pub op_id: String,
    /// A stop was already under way and this request joined it; nothing was sent twice. A
    /// joined stop may have ended already, as a restart's has once its server has gone:
    /// `op_status` then has its outcome.
    pub joined: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct RestartRequested {
    /// The restart's id: its outcome arrives as `op_done` with this id, after its stop's and
    /// its start's.
    pub op_id: String,
    /// A restart was already under way and this request joined it; nothing was sent twice.
    pub joined: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct OpStatusParams {
    pub op_id: String,
}

/// Where an operation stands. Under way: `outcome` is null, and its record, as the snapshot
/// shows it, is the one of `stop`, `start` or `restart` that `kind` names. Ended: `outcome` is
/// what its `op_done` carried, and the records are null.
#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct OpStatus {
    pub op_id: String,
    pub kind: OpKind,
    pub stop: Option<StopFacts>,
    pub start: Option<StartFacts>,
    pub restart: Option<RestartFacts>,
    pub outcome: Option<OpOutcome>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct ScuttleParams {
    /// The managed server's PID and creation time, as the snapshot showed them.
    pub pid: u32,
    pub created: String,
}

/// A scuttle's restore offer, dismissed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct RestoreDismissed {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Discarded {
    /// Where the unreadable ledger was set aside; null when there was none.
    pub set_aside: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct AdoptLedgerParams {
    /// An orphan's id, as the snapshot listed it.
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct LedgerAdopted {
    pub id: String,
    /// Where the old folder was set aside, kept with its history; null if renaming it failed
    /// (it's then still listed, and adopting it again repeats nothing harmful).
    pub retired_as: Option<String>,
}

impl Snapshot {
    /// What this Overwatch process reports before it has reconciled with any server: revision 1,
    /// state Unknown.
    pub fn opening(install: String) -> Snapshot {
        Snapshot {
            revision: 1,
            install,
            overwatch: OverwatchInfo { version: OVERWATCH_VERSION.into(), pid: std::process::id() },
            state: State::Unknown,
            reason: Some(crate::reckoning::Unknown::Reconciling.code().into()),
            since: crate::calendar::Ticks::now().to_string(),
            server: None,
            stop: None,
            start: None,
            restart: None,
            activity: None,
            last_exit: None,
            stowage: None,
            unclean_world: None,
            ledger: LedgerFacts { status: LedgerStatus::Fine, detail: None },
            orphans: Vec::new(),
            orphan_problems: Vec::new(),
            record_failures: Vec::new(),
            capabilities: Vec::new(),
            report: None,
            metrics: None,
            reach: ReachFacts::unread(),
            stall: None,
            rcon: RconFacts { enabled: None, port: None, password_set: false, standing: RconStanding::Waiting, problem: None, refusals: 0, sheet: Vec::new() },
            essentials: EssentialsFacts { rows: Vec::new(), applies: EditApplies::AtNextStop, problem: None, second_join_password: false },
            setting_conflicts: 0,
            schedule: ScheduleFacts { next: None, countdown: None, notice: None, problem: None },
            mod_list: ModListFacts {
                lines: 0,
                revision: String::new(),
                base: None,
                problem: None,
                applies: EditApplies::AtNextStop,
                pending: None,
                pending_problem: None,
                downloading: None,
                waiting: 0,
                download_problem: None,
                steam_key: false,
            },
            build: BuildFacts {
                installed: None,
                installed_branch: None,
                branch: None,
                branch_differs: false,
                problem: None,
                latest: None,
                checked_at: None,
                check_problem: None,
                checking_try: None,
                update_found: false,
            },
            can: Can {
                adopt: Permission::denied(crate::reckoning::Unknown::Reconciling.code()),
                discard_ledger: Permission::denied(crate::reckoning::Unknown::Reconciling.code()),
                adopt_ledger: Permission::denied(crate::reckoning::Unknown::Reconciling.code()),
                start: Permission::denied(crate::reckoning::Unknown::Reconciling.code()),
                stop: Permission::denied(crate::reckoning::Unknown::Reconciling.code()),
                scuttle: Permission::denied(crate::reckoning::Unknown::Reconciling.code()),
                dismiss_restore: Permission::denied(crate::reckoning::Unknown::Reconciling.code()),
                restart: Permission::denied(crate::reckoning::Unknown::Reconciling.code()),
                capture: Permission::denied(crate::reckoning::Unknown::Reconciling.code()),
                mount: Permission::denied(crate::reckoning::Unknown::Reconciling.code()),
                wipe: Permission::denied(crate::reckoning::Unknown::Reconciling.code()),
                update: Permission::denied(crate::reckoning::Unknown::Reconciling.code()),
                provision: Permission::denied(crate::reckoning::Unknown::Reconciling.code()),
                rcon_command: Permission::denied(crate::reckoning::Unknown::Reconciling.code()),
                broadcast: Permission::denied(crate::reckoning::Unknown::Reconciling.code()),
                set_rcon: Permission::denied(crate::reckoning::Unknown::Reconciling.code()),
                set_settings: Permission::denied(crate::reckoning::Unknown::Reconciling.code()),
                abort_countdown: Permission::denied(crate::reckoning::Unknown::Reconciling.code()),
            },
        }
    }
}

/// Answers one request. Who may ask what is decided here; queries are answered from the
/// snapshot, and commands go to the watchkeeper, which holds the state and its guards.
pub async fn answer(role: Role, method: &str, params: Value, snapshot: &Snapshot, orders: &Orders) -> Result<Value, Error> {
    if role == Role::Observer && !QUERIES.contains(&method) {
        return Err(Error::new(conduit_code::OBSERVER_CANNOT_COMMAND, "An observer connection can only ask for status")
            .with("method", method));
    }
    match method {
        "snapshot" => METHODS.snapshot.answer(method, params, |NoParams {}| Ok(snapshot.clone())),
        "adopt" => {
            let params = METHODS.adopt.params(method, params)?;
            METHODS.adopt.result(method, orders.adopt(params).await?)
        }
        "discard_ledger" => {
            let NoParams {} = METHODS.discard_ledger.params(method, params)?;
            METHODS.discard_ledger.result(method, orders.discard_ledger().await?)
        }
        "adopt_ledger" => {
            let params = METHODS.adopt_ledger.params(method, params)?;
            METHODS.adopt_ledger.result(method, orders.adopt_ledger(params).await?)
        }
        "start" => {
            let NoParams {} = METHODS.start.params(method, params)?;
            METHODS.start.result(method, orders.start().await?)
        }
        "stop" => {
            let NoParams {} = METHODS.stop.params(method, params)?;
            METHODS.stop.result(method, orders.stop().await?)
        }
        "scuttle" => {
            let params = METHODS.scuttle.params(method, params)?;
            METHODS.scuttle.result(method, orders.scuttle(params).await?)
        }
        "dismiss_restore" => {
            let NoParams {} = METHODS.dismiss_restore.params(method, params)?;
            METHODS.dismiss_restore.result(method, orders.dismiss_restore().await?)
        }
        "passwords" => {
            let NoParams {} = METHODS.passwords.params(method, params)?;
            METHODS.passwords.result(method, orders.passwords().await?)
        }
        "update" => {
            let NoParams {} = METHODS.update.params(method, params)?;
            METHODS.update.result(method, orders.update().await?)
        }
        "provision" => {
            let NoParams {} = METHODS.provision.params(method, params)?;
            METHODS.provision.result(method, orders.provision().await?)
        }
        "rcon_command" => {
            let params = METHODS.rcon_command.params(method, params)?;
            METHODS.rcon_command.result(method, orders.rcon_command(params).await?)
        }
        "broadcast" => {
            let params = METHODS.broadcast.params(method, params)?;
            METHODS.broadcast.result(method, orders.broadcast(params).await?)
        }
        "rcon_history" => {
            let NoParams {} = METHODS.rcon_history.params(method, params)?;
            METHODS.rcon_history.result(method, orders.rcon_history().await?)
        }
        "set_rcon" => {
            let params = METHODS.set_rcon.params(method, params)?;
            METHODS.set_rcon.result(method, orders.set_rcon(params).await?)
        }
        "set_settings" => {
            let params = METHODS.set_settings.params(method, params)?;
            METHODS.set_settings.result(method, orders.set_settings(params).await?)
        }
        "resolve_setting" => {
            let params = METHODS.resolve_setting.params(method, params)?;
            METHODS.resolve_setting.result(method, orders.resolve_setting(params).await?)
        }
        "set_launch" => {
            let params = METHODS.set_launch.params(method, params)?;
            METHODS.set_launch.result(method, orders.set_launch(params).await?)
        }
        "settings_sheet" => {
            let params = METHODS.settings_sheet.params(method, params)?;
            METHODS.settings_sheet.result(method, orders.settings_sheet(params).await?)
        }
        "raw_file" => {
            let params = METHODS.raw_file.params(method, params)?;
            METHODS.raw_file.result(method, orders.raw_file(params).await?)
        }
        "save_raw_file" => {
            let params = METHODS.save_raw_file.params(method, params)?;
            METHODS.save_raw_file.result(method, orders.save_raw_file(params).await?)
        }
        "read_log" => {
            // The watchkeeper names the file; it's read here, off the watch.
            let params = METHODS.read_log.params(method, params)?;
            let (path, live) = orders.log_path(params.source).await?;
            let from = params.from.map(|place| crate::logbook::Place { file: place.file, offset: place.offset });
            let shown = path.display().to_string();
            let view = match params.source {
                LogSource::Server | LogSource::Steamcmd => None,
                LogSource::Errors => Some(crate::sieve::View::Errors),
                LogSource::Players => Some(crate::sieve::View::Players),
                LogSource::Chat => Some(crate::sieve::View::Chat),
                LogSource::Mods => Some(crate::sieve::View::Mods),
                LogSource::Journal => Some(crate::sieve::View::Journal),
            };
            let read = tokio::task::spawn_blocking(move || match view {
                Some(view) => crate::sieve::read(&path, from.as_ref(), view),
                None => crate::logbook::read(&path, from.as_ref()),
            })
                .await
                .map_err(|error| Error::new(conduit_code::INTERNAL, format!("The log couldn't be read: {error}")))?
                .map_err(|error| error.wire().clone())?;
            let piece = match read {
                Some(piece) => LogPiece { path: shown, text: piece.text, place: Some(LogPlace { file: piece.place.file, offset: piece.place.offset }), restarted: piece.restarted, more: piece.more, live },
                None => LogPiece { path: shown, text: String::new(), place: None, restarted: false, more: false, live },
            };
            METHODS.read_log.result(method, piece)
        }
        "tot_chat" => {
            METHODS.tot_chat.params(method, params)?;
            let saved = orders.saved().await?;
            let heard = tokio::task::spawn_blocking(move || crate::scuttlebutt::hear(&saved))
                .await
                .map_err(|error| Error::new(conduit_code::INTERNAL, format!("ToT Chat couldn't be read: {error}")))?;
            METHODS.tot_chat.result(method, tot_chat(heard))
        }
        "bearings" => {
            METHODS.bearings.params(method, params)?;
            let chart = orders.bearings().await?;
            let looked = tokio::task::spawn_blocking(move || crate::bearings::look(&chart))
                .await
                .map_err(|error| Error::new(conduit_code::INTERNAL, format!("the install's paths couldn't be looked at: {error}")))?;
            let places = looked
                .into_iter()
                .map(|(bearing, found)| {
                    let (found, problem) = match found {
                        crate::bearings::Found::Present => (Found::Present, None),
                        crate::bearings::Found::Absent => (Found::Absent, None),
                        crate::bearings::Found::Unreadable(why) => (Found::Unreadable, Some(why)),
                    };
                    BearingFacts { name: bearing.name.to_string(), path: bearing.path.display().to_string(), found, problem }
                })
                .collect();
            METHODS.bearings.result(method, Bearings { places })
        }
        "search_workshop" => {
            // Asked here, off the watchkeeper's thread: Steam may take seconds. The key, when one is
            // kept, comes from the watchkeeper and goes only to Steam; without one, Steam's own
            // Workshop page is read.
            let params = METHODS.search_workshop.params(method, params)?;
            let key = orders.steam_key().await?;
            let found = tokio::task::spawn_blocking(move || crate::workshop::search(key.as_deref(), &params.text, params.page))
                .await
                .map_err(|error| Error::new(conduit_code::INTERNAL, format!("The Workshop search couldn't be made: {error}")))?
                .map_err(|error| error.wire().clone())?;
            let items = found.items.into_iter().map(|item| WorkshopFound { id: item.id, title: item.title, picture: item.picture, size: item.size }).collect();
            METHODS.search_workshop.result(method, WorkshopPage { total: found.total, per_page: crate::workshop::PER_PAGE, items })
        }
        "set_steam_key" => {
            let params = METHODS.set_steam_key.params(method, params)?;
            METHODS.set_steam_key.result(method, orders.set_steam_key(params).await?)
        }
        "schedule" => {
            let NoParams {} = METHODS.schedule.params(method, params)?;
            METHODS.schedule.result(method, orders.schedule().await?)
        }
        "set_schedule" => {
            let params = METHODS.set_schedule.params(method, params)?;
            METHODS.set_schedule.result(method, orders.set_schedule(params).await?)
        }
        "abort_countdown" => {
            let NoParams {} = METHODS.abort_countdown.params(method, params)?;
            METHODS.abort_countdown.result(method, orders.abort_countdown().await?)
        }
        "forget_steam_key" => {
            let NoParams {} = METHODS.forget_steam_key.params(method, params)?;
            METHODS.forget_steam_key.result(method, orders.forget_steam_key().await?)
        }
        "mod_lines" => {
            let params = METHODS.mod_lines.params(method, params)?;
            METHODS.mod_lines.result(method, orders.mod_lines(params).await?)
        }
        "mod_picture" => {
            let params = METHODS.mod_picture.params(method, params)?;
            METHODS.mod_picture.result(method, orders.mod_picture(params).await?)
        }
        "add_workshop_mod" => {
            let params = METHODS.add_workshop_mod.params(method, params)?;
            METHODS.add_workshop_mod.result(method, orders.add_workshop_mod(params).await?)
        }
        "check_updates" => {
            let NoParams {} = METHODS.check_updates.params(method, params)?;
            METHODS.check_updates.result(method, orders.check_updates().await?)
        }
        "set_mod_list" => {
            let params = METHODS.set_mod_list.params(method, params)?;
            METHODS.set_mod_list.result(method, orders.set_mod_list(params).await?)
        }
        "discard_mod_list_edit" => {
            let NoParams {} = METHODS.discard_mod_list_edit.params(method, params)?;
            METHODS.discard_mod_list_edit.result(method, orders.discard_mod_list_edit().await?)
        }
        "resolve_mod_list" => {
            let params = METHODS.resolve_mod_list.params(method, params)?;
            METHODS.resolve_mod_list.result(method, orders.resolve_mod_list(params).await?)
        }
        "public_address" => {
            // Asked here, off the watchkeeper's thread: the outside service may take seconds, and
            // the watch never waits on it. It touches nothing of the install's.
            let NoParams {} = METHODS.public_address.params(method, params)?;
            let asked = tokio::task::spawn_blocking(crate::beacon::public_ipv4)
                .await
                .map_err(|error| Error::new(conduit_code::INTERNAL, format!("The public address couldn't be asked for: {error}")))?;
            let address = asked.map_err(|error| error.wire().clone())?;
            METHODS.public_address.result(method, PublicAddress { address: address.to_string() })
        }
        "preflight" => {
            let NoParams {} = METHODS.preflight.params(method, params)?;
            METHODS.preflight.result(method, orders.preflight().await?)
        }
        "restart" => {
            let NoParams {} = METHODS.restart.params(method, params)?;
            METHODS.restart.result(method, orders.restart().await?)
        }
        "op_status" => {
            let params = METHODS.op_status.params(method, params)?;
            METHODS.op_status.result(method, orders.op_status(params).await?)
        }
        "slots" => {
            let NoParams {} = METHODS.slots.params(method, params)?;
            METHODS.slots.result(method, orders.slots().await?)
        }
        "capture" => {
            let params = METHODS.capture.params(method, params)?;
            METHODS.capture.result(method, orders.capture(params).await?)
        }
        "delete_slot" => {
            let params = METHODS.delete_slot.params(method, params)?;
            METHODS.delete_slot.result(method, orders.delete_slot(params).await?)
        }
        "mount" => {
            let params = METHODS.mount.params(method, params)?;
            METHODS.mount.result(method, orders.mount(params).await?)
        }
        "wipe" => {
            let params = METHODS.wipe.params(method, params)?;
            METHODS.wipe.result(method, orders.wipe(params).await?)
        }
        _ => Err(Error::new(conduit_code::UNKNOWN_METHOD, format!("This Overwatch has no method {method:?}")).with("method", method)),
    }
}


/// ToT Chat as the window gets it.
/// Where every part of the install is (`bearings`), in the Setup box's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Bearings {
    pub places: Vec<BearingFacts>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct BearingFacts {
    /// What it is: Server, SteamCMD, Workshop, Settings, Mod list, World.
    pub name: String,
    pub path: String,
    pub found: Found,
    /// Why it couldn't be looked at, when `found` is unreadable.
    pub problem: Option<String>,
}

/// What is at a place. Unreadable is never absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
#[serde(rename_all = "snake_case")]
pub enum Found {
    Present,
    Absent,
    Unreadable,
}

fn tot_chat(heard: crate::scuttlebutt::Heard) -> TotChat {
    use crate::scuttlebutt::Heard;
    match heard {
        Heard::Absent => TotChat::Absent,
        Heard::Unreadable { file, why } => TotChat::Unreadable { file: file.display().to_string(), why },
        Heard::Read(chat) => TotChat::Read {
            folder: chat.folder.display().to_string(),
            channels: chat
                .channels
                .into_iter()
                .map(|channel| TotChannel {
                    channel: channel.channel.to_string(),
                    written_at: crate::calendar::Ticks::from(channel.written).to_string(),
                    messages: channel.messages.into_iter().map(|message| TotMessage { from: message.from, text: message.text }).collect(),
                    // invariant: the messages came from one file read whole, far fewer than u32::MAX.
                    earlier: u32::try_from(channel.earlier).unwrap_or(u32::MAX),
                })
                .collect(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mosaic_core::conduit::client::SNAPSHOT_EVENT;
    use serde_json::json;

    fn snapshot() -> Snapshot {
        // A fixed `since`, so two snapshots built a moment apart are equal.
        Snapshot { revision: 4, since: "2026-10-25T00:00:00.0000000Z".into(), ..Snapshot::opening(r"C:\Conan".into()) }
    }

    fn method_names() -> Vec<String> {
        let Value::Object(table) = serde_json::to_value(&METHODS).expect("method table") else {
            panic!("the method table is an object");
        };
        table.keys().cloned().collect()
    }

    /// Asks with orders nobody receives: every command fails with `watchkeeper_unavailable`.
    async fn ask(role: Role, method: &str, params: Value) -> Result<Value, Error> {
        answer(role, method, params, &snapshot(), &Orders::unheard()).await
    }

    #[test]
    fn the_snapshot_has_the_documented_shape() {
        let wire = serde_json::to_value(snapshot()).expect("json");
        assert_eq!(wire["revision"], json!(4));
        assert_eq!(wire["state"], json!("unknown"));
        assert_eq!(wire["reason"], json!("reconciling"));
        assert_eq!(wire["can"]["adopt"], json!({"allowed": false, "reason": "reconciling"}));
        assert_eq!(wire["ledger"], json!({"status": "fine", "detail": null}));
    }

    #[test]
    fn a_snapshot_event_has_the_envelope_s_shape_and_the_client_s_name() {
        let message: Message = OverwatchMessage::Event(Event::Snapshot(Box::new(snapshot())));
        let wire = serde_json::to_value(&message).expect("json");
        assert_eq!(wire["type"], json!("event"));
        assert_eq!(wire["event"], json!(SNAPSHOT_EVENT));
        assert_eq!(wire["data"], serde_json::to_value(snapshot()).expect("json"));
    }

    #[tokio::test]
    async fn every_method_in_the_table_is_routed_and_every_query_is_a_method() {
        let names = method_names();
        assert_eq!(names.len(), 46);
        for name in &names {
            let reply = ask(Role::Operator, name, Value::Null).await;
            assert!(!matches!(&reply, Err(error) if error.code == conduit_code::UNKNOWN_METHOD), "{name} is in the table but not routed");
        }
        for query in QUERIES {
            assert!(names.iter().any(|name| name == query), "{query} is a query but not a method");
        }
    }

    #[tokio::test]
    async fn anyone_may_ask_for_the_snapshot() {
        for role in [Role::Operator, Role::Observer] {
            assert_eq!(ask(role, "snapshot", Value::Null).await, Ok(serde_json::to_value(snapshot()).expect("json")));
            assert!(ask(role, "snapshot", json!({})).await.is_ok());
        }
    }

    #[tokio::test]
    async fn an_observer_cannot_command() {
        for method in ["adopt", "discard_ledger", "adopt_ledger", "start", "stop", "scuttle", "preflight", "restart", "no_such_method"] {
            let error = ask(Role::Observer, method, Value::Null).await.expect_err("refused");
            assert_eq!(error.code, conduit_code::OBSERVER_CANNOT_COMMAND, "{method}");
        }
    }

    #[tokio::test]
    async fn an_observer_may_ask_where_an_operation_stands() {
        // Past the observer check, to the watchkeeper, which these orders never reach.
        let error = ask(Role::Observer, "op_status", json!({"op_id": "stop-1"})).await.expect_err("unheard");
        assert_eq!(error.code, code::WATCHKEEPER_UNAVAILABLE);
        let error = ask(Role::Observer, "op_status", Value::Null).await.expect_err("params");
        assert_eq!(error.code, conduit_code::INVALID_PARAMS);
    }

    #[test]
    fn every_kind_of_outcome_reads_back_as_the_kind_it_was() {
        let stopped = ExitFacts {
            class: ExitClass::StoppedByMosaic,
            reason: None,
            pid: 7,
            created: "2026-11-08T00:00:00.0000000Z".into(),
            exit_code: Some(0),
            recoverable: false,
            observed: "2026-11-08T00:01:00.0000000Z".into(),
            op_id: Some("stop-1".into()),
            crash_record: None,
            snapshot: Some(AfterStopSnapshot::Taken("after-stop 2026-11-08T00-01-00Z".into())),
            restore_offer: None,
        };
        let started = Started { pid: 8, created: "2026-11-08T00:02:00.0000000Z".into(), game_port: Some(7777), query_port: None, ports_as_asked: false };
        let outcomes = [
            OpDone { op_id: "stop-1".into(), kind: OpKind::Stop, outcome: OpOutcome::Ok(OpResult::Stopped(stopped.clone())) },
            OpDone { op_id: "start-1".into(), kind: OpKind::Start, outcome: OpOutcome::Ok(OpResult::Started(started.clone())) },
            OpDone { op_id: "restart-1".into(), kind: OpKind::Restart, outcome: OpOutcome::Ok(OpResult::Restarted(Restarted { stopped, started })) },
            OpDone { op_id: "restart-2".into(), kind: OpKind::Restart, outcome: OpOutcome::Err(Error::new(code::RESTART_HALTED, "halted").with("stop", "stop-2")) },
        ];
        for done in outcomes {
            let written = serde_json::to_value(&done).expect("json");
            assert_eq!(serde_json::from_value::<OpDone>(written.clone()).expect("reads back"), done, "{written}");
        }
    }

    #[tokio::test]
    async fn unknown_methods_bad_params_and_an_absent_watchkeeper_are_typed_errors() {
        assert_eq!(ask(Role::Operator, "reboot", Value::Null).await.expect_err("unknown").code, conduit_code::UNKNOWN_METHOD);
        assert_eq!(ask(Role::Operator, "stop", json!({"now": true})).await.expect_err("params").code, conduit_code::INVALID_PARAMS);
        assert_eq!(ask(Role::Operator, "scuttle", json!({"pid": 7})).await.expect_err("params").code, conduit_code::INVALID_PARAMS);
        assert_eq!(ask(Role::Operator, "stop", Value::Null).await.expect_err("unheard").code, code::WATCHKEEPER_UNAVAILABLE);
        assert_eq!(ask(Role::Operator, "snapshot", json!({"x": 1})).await.expect_err("params").code, conduit_code::INVALID_PARAMS);
        assert_eq!(ask(Role::Operator, "adopt", json!({"pid": 7})).await.expect_err("params").code, conduit_code::INVALID_PARAMS);
        let error = ask(Role::Operator, "adopt", json!({"pid": 7, "created": "x"})).await.expect_err("unheard");
        assert_eq!(error.code, code::WATCHKEEPER_UNAVAILABLE);
    }
}
