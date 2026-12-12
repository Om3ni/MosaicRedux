//! The articles: every setting the window names, with its label, its description, its tab and group,
//! where it lives and what it may hold (`docs/design/conan-settings-screen.md`, decisions of
//! 2026-12-01). The 64 of the original app's Settings screen are carried over word for word from its
//! list (`src-tauri/src/games/conan.rs` at `pz-frozen`), which the user established while building it
//! and which stands as evidence (`conan-config.md`, amendment of 2026-12-01): labels, descriptions,
//! groups, ranges and list names. Home's RCON three are here too, with no tab: Home shows them.
//!
//! Every other key of `ServerSettings.ini`'s `[ServerSettings]` is a setting too, under the Other tab,
//! named by its key split into words, with no description and no range (§5 as written); its type is
//! taken from the value the file holds (R2: a decimal point makes it a float; `True`/`False` a
//! switch; anything else is compared by its bytes).
//!
//! The original's two weekly schedules (PvP combat hours, raiding hours) are drawn as grids (A7.2c),
//! each of their 21 keys its own setting, saved as any other is: a day's Active switch, and its
//! Start and End times, written as a 24-hour clock packed as HH×100+MM (`1600` is 16:00;
//! `conan-settings-screen.md`, amendment of 2026-12-11).
//!
//! Every other key of the four files is a setting too, for the raw view (A7.2b): `ini:` and its file,
//! section and name (`ini:Engine.ini[Core.System]Paths#3`, with the line's place when its section
//! repeats it), typed the same way. One key, one name: a key the catalogue or the Other tab names is
//! only ever named so (`canonical`).

use serde::{Deserialize, Serialize};

use crate::charter::{self, Key};

/// A setting, as the wire and the waybill name it: an article's id (`server_name`); for a key of the
/// Other tab, `other:` and its key name (`other:ElderThingSpawnRate`); for any other key of the four
/// files, `ini:` and its file, section and name (`ini:Engine.ini[URL]Port`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub struct Setting(pub String);

impl Setting {
    pub fn named(id: &str) -> Setting {
        Setting(id.to_string())
    }

    pub fn is(&self, id: &str) -> bool {
        self.0 == id
    }
}

impl std::fmt::Display for Setting {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// The original's eight tabs, in its order. Other is the rest of `[ServerSettings]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum Tab {
    General,
    Administration,
    Combat,
    Pvp,
    Progression,
    Survival,
    Crafting,
    Building,
    Other,
}

impl Tab {
    pub const ALL: [Tab; 9] = [Tab::General, Tab::Administration, Tab::Combat, Tab::Pvp, Tab::Progression, Tab::Survival, Tab::Crafting, Tab::Building, Tab::Other];
}

/// What a setting may hold, and how two of its values compare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One line, compared by its bytes.
    Text,
    /// One line, never put in a snapshot, a journal or a log (`CLAUDE.md` §8).
    Secret,
    /// `True` or `False`, compared without case, written in that casing.
    Switch,
    /// A TCP or UDP port, 1–65535.
    Port,
    /// A whole number in the original's range.
    Whole { min: i64, max: i64 },
    /// A float32 setting, compared by R2's classes A and B (`conan-config.md`, 2026-11-19 opening, item 5).
    Decimal,
    /// One of a list, by its number, each with the original's label word for word (Region's carry their
    /// number, the others don't); a number the list doesn't name is shown as itself.
    Choice(&'static [(&'static str, &'static str)]),
    /// A key of the Other tab that is neither a switch nor seen with a decimal point: any one line,
    /// compared by its bytes.
    Raw,
    /// A time of day, 00:00 to 23:59, written as HH×100+MM; shown and typed as `HH:MM`.
    Clock,
}

/// Where a setting is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Ini(Key<'static>),
    /// Mosaic's own `settings.json`, passed as `-MaxPlayers=` (A7 opening of 2026-11-22, item 4).
    MaxPlayers,
}

#[derive(Debug, Clone, Copy)]
pub struct Article {
    pub id: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    /// None: shown on Home only.
    pub tab: Option<Tab>,
    pub group: &'static str,
    pub kind: Kind,
    pub place: Place,
}

/// A setting found: a catalogued article, or a key of the Other tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub setting: Setting,
    pub label: String,
    pub help: Option<&'static str>,
    pub tab: Option<Tab>,
    pub group: Option<&'static str>,
    pub kind: Kind,
    pub place: OwnedPlace,
    /// Where it sits in one of the two hours grids, if it does.
    pub cell: Option<Cell>,
}

/// One of the original's two weekly schedules (A7.2c): a day's Active switch is
/// `<active><Day>`, its times `<time><Day>Start` and `<time><Day>End`.
#[derive(Debug, PartialEq, Eq)]
pub struct Hours {
    pub id: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    /// The article the grid is drawn under: its Restrict switch.
    pub after: &'static str,
    time: &'static str,
    active: &'static str,
}

/// The original's two, word for word (`src-tauri/src/games/conan.rs` at `pz-frozen`).
pub const HOURS: [Hours; 2] = [
    Hours {
        id: "pvp_hours",
        label: "PvP combat hours",
        help: "Per-day window when PvP combat is allowed. Applies when ‘Restrict PvP to set hours’ is on. Times are the server's local 24-hour clock.",
        after: "restrict_pvp_time",
        time: "PVPTime",
        active: "PVPEnabled",
    },
    Hours {
        id: "raid_hours",
        label: "Raiding (building damage) hours",
        help: "Per-day window when player structures can be damaged. Applies when ‘Restrict raid hours’ is on.",
        after: "restrict_raid_time",
        time: "PVPBuildingDamageTime",
        active: "PVPBuildingDamageEnabled",
    },
];

/// The days as the keys name them, Monday first, as the original's grid.
pub const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/// Which column of a grid a cell is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum HoursColumn {
    Active,
    Start,
    End,
}

impl HoursColumn {
    const ALL: [HoursColumn; 3] = [HoursColumn::Active, HoursColumn::Start, HoursColumn::End];

    fn word(self) -> &'static str {
        match self {
            HoursColumn::Active => "active",
            HoursColumn::Start => "start",
            HoursColumn::End => "end",
        }
    }
}

/// One cell of an hours grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub grid: &'static Hours,
    pub day: &'static str,
    pub column: HoursColumn,
}

impl Cell {
    /// The key it is in `[ServerSettings]`.
    pub fn key(&self) -> String {
        match self.column {
            HoursColumn::Active => format!("{}{}", self.grid.active, self.day),
            HoursColumn::Start => format!("{}{}Start", self.grid.time, self.day),
            HoursColumn::End => format!("{}{}End", self.grid.time, self.day),
        }
    }

    /// Its setting: `pvp_hours.monday.start`.
    fn id(&self) -> String {
        format!("{}.{}.{}", self.grid.id, self.day.to_ascii_lowercase(), self.column.word())
    }

    fn found(self) -> Found {
        Found {
            setting: Setting(self.id()),
            label: format!("{} · {} {}", self.grid.label, self.day, self.column.word()),
            help: Some(self.grid.help),
            tab: Some(Tab::Pvp),
            group: Some("Time restrictions"),
            kind: if self.column == HoursColumn::Active { Kind::Switch } else { Kind::Clock },
            place: OwnedPlace::Ini { file: SETTINGS, section: SECTION.to_string(), name: self.key(), at: 0 },
            cell: Some(self),
        }
    }
}

/// Every cell of `grid`, day by day, Active, Start, End.
fn cells(grid: &'static Hours) -> impl Iterator<Item = Cell> {
    DAYS.iter().flat_map(move |day| HoursColumn::ALL.iter().map(move |column| Cell { grid, day, column: *column }))
}

/// The cell that keeps `[ServerSettings]`'s key `name`, if any.
fn cell_for_key(name: &str) -> Option<Cell> {
    HOURS.iter().flat_map(cells).find(|cell| cell.key().eq_ignore_ascii_case(name))
}

/// A place that may name a key the catalogue doesn't, which isn't static.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnedPlace {
    /// `at`: which line of `name` in its section, from 0 (`charter::Key`).
    Ini { file: &'static str, section: String, name: String, at: usize },
    MaxPlayers,
}

impl Found {
    /// The value as it will be written, or why it can't be. Max players may be empty (the server's
    /// default); RCON's password never is (`conan-rcon.md`, decision 2).
    pub fn checked(&self, value: &str) -> std::result::Result<String, String> {
        if self.place == OwnedPlace::MaxPlayers && value.trim().is_empty() {
            return Ok(String::new());
        }
        if self.setting.is(RCON_PASSWORD) && (value.trim().is_empty() || value.trim().contains(' ')) {
            return Err("an RCON password is 1 to 256 characters, with no spaces".into());
        }
        self.kind.checked(value)
    }

    /// Whether the raw view may take this key out of its file: any but RCON's password, which RCON
    /// needs while it's on (`conan-rcon.md`, decision 2).
    pub fn removable(&self) -> std::result::Result<(), String> {
        if self.setting.is(RCON_PASSWORD) || self.place == OwnedPlace::MaxPlayers {
            return Err("this key can be changed, never taken out".into());
        }
        Ok(())
    }

    /// Whether a search for `find` (lower case) names this setting: its label or key, as the original searched.
    pub fn matches(&self, find: &str) -> bool {
        self.label.to_lowercase().contains(find) || self.key_name().to_lowercase().contains(find)
    }

    /// The key as the file names it, or the launch argument.
    pub fn key_name(&self) -> String {
        match &self.place {
            OwnedPlace::Ini { name, .. } => name.clone(),
            OwnedPlace::MaxPlayers => "-MaxPlayers".into(),
        }
    }

    /// Where it's kept, by file name.
    pub fn file_name(&self) -> &'static str {
        match &self.place {
            OwnedPlace::Ini { file, .. } => file,
            OwnedPlace::MaxPlayers => "settings.json",
        }
    }
}

impl OwnedPlace {
    pub fn key(&self) -> Option<Key<'_>> {
        match self {
            OwnedPlace::Ini { file, section, name, at } => Some(Key { file, section, name, at: *at }),
            OwnedPlace::MaxPlayers => None,
        }
    }
}

const SETTINGS: &str = "ServerSettings.ini";
const SECTION: &str = "[ServerSettings]";
const OTHER: &str = "other:";
const RAW: &str = "ini:";

const fn ini(name: &'static str) -> Place {
    Place::Ini(charter::key(SETTINGS, SECTION, name))
}

pub const SERVER_NAME: &str = "server_name";
pub const JOIN_PASSWORD: &str = "join_password";
pub const ADMIN_PASSWORD: &str = "admin_password";
pub const REGION: &str = "region";
pub const PVP: &str = "pvp";
pub const MAX_PLAYERS: &str = "max_players";
pub const RCON_ENABLED: &str = "rcon_enabled";
pub const RCON_PORT: &str = "rcon_port";
pub const RCON_PASSWORD: &str = "rcon_password";

/// Home's Essentials and Network & RCON, as the snapshot carries them (A7.1).
pub const HOME: [&str; 9] = [SERVER_NAME, JOIN_PASSWORD, MAX_PLAYERS, ADMIN_PASSWORD, REGION, PVP, RCON_ENABLED, RCON_PORT, RCON_PASSWORD];

// The original's lists. Region's was verified in-game by the user; the others are the original's.
const REGION_LIST: &[(&str, &str)] = &[("0", "0 — Europe"), ("1", "1 — North America"), ("2", "2 — Asia"), ("3", "3 — Australia"), ("4", "4 — South America"), ("5", "5 — Japan")];
const NUDITY: &[(&str, &str)] = &[("0", "None"), ("1", "Partial"), ("2", "Full")];
const VOICE: &[(&str, &str)] = &[("0", "Disabled"), ("1", "Proximity"), ("2", "Global")];
const SHOW_PLAYERS: &[(&str, &str)] = &[("0", "Hidden"), ("1", "Clan only"), ("2", "Everyone")];

#[rustfmt::skip]
const fn a(id: &'static str, label: &'static str, help: &'static str, tab: Tab, group: &'static str, kind: Kind, place: Place) -> Article {
    Article { id, label, help, tab: Some(tab), group, kind, place }
}

use Kind::{Decimal, Switch, Whole};
use Tab::{Administration, Building, Combat, Crafting, General, Progression, Pvp, Survival};

/// The original's 64, in its order, less its two schedules (`HOURS`, drawn as grids),
/// then Home's RCON three.
#[rustfmt::skip]
pub const ARTICLES: &[Article] = &[
    // ---- General ----
    a(SERVER_NAME, "Server name", "Shown in the in-game server browser.", General, "Identity", Kind::Text, Place::Ini(charter::SERVER_NAME)),
    a(JOIN_PASSWORD, "Join password", "Leave blank for an open server.", General, "Identity", Kind::Secret, Place::Ini(charter::JOIN_PASSWORD)),
    a(MAX_PLAYERS, "Max players", "Slot count, 1 to 200: applied as a launch argument (-MaxPlayers) at the next start.", General, "Identity", Whole { min: 1, max: 200 }, Place::MaxPlayers),
    a(REGION, "Region", "Funcom region code. The browser can show a stale region for a while after a change: check it after a full restart.", General, "Identity", Kind::Choice(REGION_LIST), Place::Ini(charter::REGION)),
    a("day_cycle", "Day cycle speed", "Day/night cycle speed scale (1.0 = normal).", General, "World", Decimal, ini("DayCycleSpeedScale")),
    a("max_nudity", "Maximum nudity", "Caps the nudity level allowed on the server.", General, "World", Kind::Choice(NUDITY), ini("MaxNudity")),
    a("containers_ignore_ownership", "Containers ignore ownership", "Any player can access any container (co-op friendly).", General, "World", Switch, ini("ContainersIgnoreOwnership")),
    a("disable_landclaim_notifications", "Disable landclaim notifications", "Suppress warnings when entering another player's claim.", General, "World", Switch, ini("DisableLandclaimNotifications")),
    a("healthbar_distance", "Healthbar visibility distance", "How far away enemy/NPC health bars remain visible.", General, "World", Whole { min: 0, max: 50000 }, ini("HealthbarVisibilityDistance")),
    // ---- Administration ----
    a(ADMIN_PASSWORD, "Admin password", "Grants admin rights in-game (Make Me Admin).", Administration, "Access", Kind::Secret, Place::Ini(charter::ADMIN_PASSWORD)),
    a("allow_family_share", "Allow Steam Family Sharing", "Whether family-shared copies of Conan may join.", Administration, "Access", Switch, ini("AllowFamilySharedAccount")),
    a("server_transfer", "Allow server transfer", "Lets players transfer characters to/from other servers.", Administration, "Access", Switch, ini("ServerTransferEnabled")),
    a("enable_login_queue", "Enable login queue", "Queue players when full instead of rejecting them.", Administration, "Connection & moderation", Switch, ini("EnableLoginQueue")),
    a("max_allowed_ping", "Max allowed ping", "Kick players above this ping. 0 disables the check.", Administration, "Connection & moderation", Whole { min: 0, max: 500 }, ini("MaxAllowedPing")),
    a("kick_afk_time", "Kick AFK after (sec)", "Idle time before an away player is kicked. 0 disables.", Administration, "Connection & moderation", Whole { min: 0, max: 86400 }, ini("KickAFKTime")),
    a("show_online_players", "Show online players", "Who can see the online-players list in-game.", Administration, "Connection & moderation", Kind::Choice(SHOW_PLAYERS), ini("ShowOnlinePlayers")),
    a("voice_chat", "Voice chat", "Voice chat mode for the server.", Administration, "Connection & moderation", Kind::Choice(VOICE), ini("serverVoiceChat")),
    a("battleye", "BattlEye anti-cheat", "Must be OFF for modded servers — mods won't load with it on.", Administration, "Anti-cheat", Switch, ini("IsBattlEyeEnabled")),
    a("vac", "VAC", "Enables Valve Anti-Cheat.", Administration, "Anti-cheat", Switch, ini("IsVACEnabled")),
    // ---- Combat ----
    a("player_damage", "Player damage dealt", "Scales damage players deal.", Combat, "Damage multipliers", Decimal, ini("PlayerDamageMultiplier")),
    a("player_damage_taken", "Player damage taken", "Scales damage players receive.", Combat, "Damage multipliers", Decimal, ini("PlayerDamageTakenMultiplier")),
    a("npc_damage", "NPC damage dealt", "Scales damage NPCs deal.", Combat, "Damage multipliers", Decimal, ini("NPCDamageMultiplier")),
    a("npc_damage_taken", "NPC damage taken", "Scales damage NPCs receive.", Combat, "Damage multipliers", Decimal, ini("NPCDamageTakenMultiplier")),
    a("friendly_fire", "Friendly fire damage", "Damage dealt to clan/ally members.", Combat, "Damage multipliers", Decimal, ini("FriendlyFireDamageMultiplier")),
    a("player_knockback", "Player knockback", "Scales knockback applied to players.", Combat, "Combat feel", Decimal, ini("PlayerKnockbackMultiplier")),
    a("target_lock", "Enable target lock", "Allows soft-locking onto a target in combat.", Combat, "Combat feel", Switch, ini("EnableTargetLock")),
    a("fatalities", "Enable fatalities", "Enables finishing-move animations.", Combat, "Combat feel", Switch, ini("EnableFatalities")),
    // ---- PVP ----
    a(PVP, "PvP enabled", "Allow players to damage each other.", Pvp, "Core", Switch, Place::Ini(charter::PVP)),
    a("can_damage_structures", "Can damage player structures", "Whether player buildings can be damaged (raiding).", Pvp, "Core", Switch, ini("CanDamagePlayerOwnedStructures")),
    a("dynamic_building_damage", "Dynamic building damage", "Require explosives/tools to damage buildings.", Pvp, "Core", Switch, ini("DynamicBuildingDamage")),
    a("restrict_pvp_time", "Restrict PvP to set hours", "Limit PvP combat to the weekly schedule below.", Pvp, "Time restrictions", Switch, ini("RestrictPVPTime")),
    a("restrict_raid_time", "Restrict raid hours", "Limit building damage to the weekly schedule below.", Pvp, "Time restrictions", Switch, ini("RestrictPVPBuildingDamageTime")),
    a("disable_build_during_pvp", "Block building during PvP hours", "Disable placing new structures while the timed PvP window is active.", Pvp, "Time restrictions", Switch, ini("DisableBuildingDuringTimeRestrictedPVP")),
    a("avatars_disabled", "Disable god avatars", "Turn off summoning of religion avatars.", Pvp, "Avatars", Switch, ini("AvatarsDisabled")),
    a("avatar_lifetime", "Avatar lifetime (sec)", "How long a summoned avatar persists.", Pvp, "Avatars", Whole { min: 0, max: 3600 }, ini("AvatarLifetime")),
    // ---- Progression ----
    a("xp_rate", "XP rate (overall)", "Master XP dial — scales every XP source.", Progression, "Experience rates", Decimal, ini("PlayerXPRateMultiplier")),
    a("xp_kill", "Combat XP", "XP from defeating enemies.", Progression, "Experience rates", Decimal, ini("PlayerXPKillMultiplier")),
    a("xp_harvest", "Harvesting XP", "XP from gathering resources.", Progression, "Experience rates", Decimal, ini("PlayerXPHarvestMultiplier")),
    a("xp_craft", "Crafting XP", "XP from crafting items.", Progression, "Experience rates", Decimal, ini("PlayerXPCraftMultiplier")),
    a("xp_time", "Time XP (idle)", "Passive XP earned over time.", Progression, "Experience rates", Decimal, ini("PlayerXPTimeMultiplier")),
    // ---- Survival ----
    a("move_speed", "Movement speed", "Scales player movement speed.", Survival, "Movement & stamina", Decimal, ini("PlayerMovementSpeedScale")),
    a("stamina_cost", "Stamina cost", "Scales stamina consumed by actions.", Survival, "Movement & stamina", Decimal, ini("PlayerStaminaCostMultiplier")),
    a("health_regen", "Health regen speed", "Scales passive health regeneration.", Survival, "Movement & stamina", Decimal, ini("PlayerHealthRegenSpeedScale")),
    a("encumbrance", "Encumbrance", "Scales how much weight players can carry.", Survival, "Movement & stamina", Decimal, ini("PlayerEncumbranceMultiplier")),
    a("corruption_gain", "Corruption gain", "How quickly players accumulate corruption.", Survival, "Corruption & death", Decimal, ini("PlayerCorruptionGainMultiplier")),
    a("corpse_lifetime", "Player corpse lifetime (sec)", "How long a player's loot bag persists after death.", Survival, "Corruption & death", Whole { min: 0, max: 86400 }, ini("PlayerCorpseLifeTime")),
    a("offline_body_hours", "Offline body lifetime (hrs)", "How long an offline player's body stays in the world.", Survival, "Corruption & death", Whole { min: 0, max: 336 }, ini("OfflinePlayersUnconsciousBodiesHours")),
    // ---- Crafting ----
    a("crafting_cost", "Crafting cost", "Resource cost to craft items.", Crafting, "Costs & speed", Decimal, ini("CraftingCostMultiplier")),
    a("fuel_burn", "Fuel burn time", "How long fuel lasts in furnaces/fires.", Crafting, "Costs & speed", Decimal, ini("FuelBurnTimeMultiplier")),
    a("item_conversion", "Item conversion speed", "Speed of cooking/tanning/etc. conversions.", Crafting, "Costs & speed", Decimal, ini("ItemConvertionMultiplier")),
    a("thrall_conversion", "Thrall conversion speed", "Time on the Wheel of Pain. Lower = faster.", Crafting, "Thralls & animals", Decimal, ini("ThrallConversionMultiplier")),
    a("animal_pen_time", "Animal pen time", "Time to raise pets in the animal pen.", Crafting, "Thralls & animals", Decimal, ini("AnimalPenCraftingTimeMultiplier")),
    a("feed_box_range", "Feed box range", "Range of the animal-pen feed box.", Crafting, "Thralls & animals", Decimal, ini("FeedBoxRangeMultiplier")),
    // ---- Building ----
    a("harvest", "Harvest amount", "Resources gathered per harvest swing.", Building, "Harvesting & structures", Decimal, ini("HarvestAmountMultiplier")),
    a("structure_health", "Structure health", "Hit points of building pieces.", Building, "Harvesting & structures", Decimal, ini("StructureHealthMultiplier")),
    a("building_damage", "Structure damage taken", "Damage dealt to building pieces.", Building, "Harvesting & structures", Decimal, ini("BuildingDamageMultiplier")),
    a("stability_loss", "Stability loss", "How quickly unsupported structures lose stability.", Building, "Harvesting & structures", Decimal, ini("StabilityLossMultiplier")),
    a("land_claim_radius", "Land claim radius", "Size of the land-claim bubble around structures.", Building, "Harvesting & structures", Decimal, ini("LandClaimRadiusMultiplier")),
    a("building_pickup", "Allow building pickup", "Lets owners pick up recently placed pieces.", Building, "Placement & decay", Switch, ini("BuildingPickupEnabled")),
    a("build_anywhere", "Allow building anywhere", "Removes no-build restrictions on POIs (admin/creative).", Building, "Placement & decay", Switch, ini("AllowBuildingAnywhere")),
    a("disable_abandonment", "Disable abandonment", "Turns off the system that demolishes inactive bases.", Building, "Placement & decay", Switch, ini("DisableBuildingAbandonment")),
    a("craft_from_storage_radius", "Craft-from-storage radius", "Range crafting can pull materials from nearby storage.", Building, "Placement & decay", Whole { min: 0, max: 100000 }, ini("CraftFromStorageRadius")),
    // ---- Home's Network & RCON ----
    Article { id: RCON_ENABLED, label: "Enable RCON", help: "Used by the RCON tab, broadcasts and restart warnings.", tab: None, group: "", kind: Switch, place: Place::Ini(charter::RCON_ENABLED) },
    Article { id: RCON_PORT, label: "RCON port", help: "", tab: None, group: "", kind: Kind::Port, place: Place::Ini(charter::RCON_PORT) },
    Article { id: RCON_PASSWORD, label: "RCON password", help: "Needed to connect; written to Game.ini.", tab: None, group: "", kind: Kind::Secret, place: Place::Ini(charter::RCON_PASSWORD) },
];

/// `[ServerSettings]` keys that aren't game settings: Funcom's launcher's own (named
/// `DedicatedServerLauncher…`) and the four the server keeps for itself. Raw view only (decision 8).
pub fn not_a_field(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("dedicatedserverlauncher")
        || ["configversion", "blueprintconfigversion", "cachedlandclaimradiusmultiplier", "cachedbuildingreplicationdistance"].contains(&lower.as_str())
        // The second join password: never written (A7 opening of 2026-11-22, item 6).
        || lower == "serverpassword"
}

fn found(article: &Article) -> Found {
    let place = match article.place {
        Place::Ini(key) => OwnedPlace::Ini { file: key.file, section: key.section.to_string(), name: key.name.to_string(), at: 0 },
        Place::MaxPlayers => OwnedPlace::MaxPlayers,
    };
    Found { setting: Setting::named(article.id), label: article.label.into(), help: (!article.help.is_empty()).then_some(article.help), tab: article.tab, group: (!article.group.is_empty()).then_some(article.group), kind: article.kind, place, cell: None }
}

/// Whether the catalogue names `ServerSettings.ini`'s key `name`: an article's, or a grid's cell.
fn catalogued(name: &str) -> bool {
    ARTICLES.iter().any(|article| matches!(article.place, Place::Ini(key) if key.file == SETTINGS && key.name.eq_ignore_ascii_case(name))) || cell_for_key(name).is_some()
}

/// The catalogued article that keeps this key, if any.
fn article_at(file: &str, section: &str, name: &str) -> Option<&'static Article> {
    ARTICLES.iter().find(|article| matches!(article.place, Place::Ini(key) if key.file == file && key.section.eq_ignore_ascii_case(section) && key.name.eq_ignore_ascii_case(name)))
}

/// A key's kind from the value its file holds (R2): `True`/`False` a switch, a decimal point a float,
/// anything else compared by its bytes. A password, wherever it is, is a secret (`CLAUDE.md` §8).
fn kind_held(name: &str, held: Option<&str>) -> Kind {
    let held = held.unwrap_or_default();
    if is_secret(name) {
        Kind::Secret
    } else if held.eq_ignore_ascii_case("true") || held.eq_ignore_ascii_case("false") {
        Kind::Switch
    } else if held.contains('.') && held.parse::<f32>().is_ok() {
        Kind::Decimal
    } else {
        Kind::Raw
    }
}

/// The keys whose values are secrets in any file: `CLAUDE.md` §8's passwords.
pub fn is_secret(name: &str) -> bool {
    ["serverpassword", "adminpassword", "rconpassword"].contains(&name.to_ascii_lowercase().as_str())
}

/// A key of the Other tab, typed by the value its file holds (R2). A key the file doesn't hold yet
/// (one a raw edit adds) is compared by its bytes.
fn other(name: &str, held: Option<&str>) -> Found {
    Found {
        setting: Setting(format!("{OTHER}{name}")),
        label: words(name),
        help: None,
        tab: Some(Tab::Other),
        group: None,
        kind: kind_held(name, held),
        place: OwnedPlace::Ini { file: SETTINGS, section: SECTION.to_string(), name: name.to_string(), at: 0 },
        cell: None,
    }
}

/// A key no field shows, for the raw view: named by its file, section and name, labelled as the file
/// writes it.
fn raw(file: &'static str, section: &str, name: &str, at: usize, held: Option<&str>) -> Found {
    let place = if at == 0 { String::new() } else { format!("#{at}") };
    Found {
        setting: Setting(format!("{RAW}{file}{section}{name}{place}")),
        label: format!("{section} {name}"),
        help: None,
        tab: None,
        group: None,
        kind: kind_held(name, held),
        place: OwnedPlace::Ini { file, section: section.to_string(), name: name.to_string(), at },
        cell: None,
    }
}

/// The one setting that names a key of the four files: its article, a key of the Other tab, or
/// otherwise a raw key. `held` is what the file holds there now, if anything.
pub fn canonical(file: &'static str, section: &str, name: &str, at: usize, held: Option<&str>) -> Found {
    if at == 0 {
        if let Some(article) = article_at(file, section, name) {
            return found(article);
        }
        if file == SETTINGS && section.eq_ignore_ascii_case(SECTION) {
            if let Some(cell) = cell_for_key(name) {
                return cell.found();
            }
            if !not_a_field(name) {
                return other(name, held);
            }
        }
    }
    raw(file, section, name, at, held)
}

/// Where a raw key's name says it is: its file (one of the four), section, name and line.
fn raw_place(id: &str) -> Option<(&'static str, &str, &str, usize)> {
    let open = id.find('[')?;
    let file = charter::FILES.iter().find(|file| **file == &id[..open])?;
    let close = open + id[open..].find(']')?;
    let (section, rest) = (&id[open..=close], &id[close + 1..]);
    let (name, at) = match rest.rsplit_once('#') {
        Some((name, at)) if !at.is_empty() && at.bytes().all(|byte| byte.is_ascii_digit()) => (name, at.parse().ok()?),
        _ => (rest, 0),
    };
    (!name.is_empty()).then_some((file, section, name, at))
}

/// `setting`, with `text_of` giving a file's text (None: it can't be read), which a key of the Other
/// tab or a raw key needs. None: no such setting, a key that isn't a field named `other:`, or a key
/// named other than its one name (`canonical`).
pub fn find(setting: &Setting, mut text_of: impl FnMut(&'static str) -> Option<String>) -> Option<Found> {
    if let Some(name) = setting.0.strip_prefix(OTHER) {
        if name.is_empty() || not_a_field(name) || catalogued(name) {
            return None;
        }
        let text = text_of(SETTINGS)?;
        let entries = charter::entries(&text, SECTION);
        return Some(match entries.into_iter().find(|(key, _)| key.eq_ignore_ascii_case(name)) {
            Some((name, held)) => other(name, Some(held)),
            None => other(name, None),
        });
    }
    if let Some(id) = setting.0.strip_prefix(RAW) {
        let (file, section, name, at) = raw_place(id)?;
        let text = text_of(file)?;
        let held = charter::held(&text, charter::Key { file, section, name, at });
        let found = canonical(file, section, name, at, held.as_deref());
        return (found.setting == *setting).then_some(found);
    }
    if let Some(cell) = HOURS.iter().flat_map(cells).find(|cell| cell.id() == setting.0) {
        return Some(cell.found());
    }
    ARTICLES.iter().find(|article| article.id == setting.0).map(found)
}

/// Every setting of `tab`, in order: the catalogue's, or for Other every `[ServerSettings]` key of
/// `server_settings` that isn't catalogued and is a field.
pub fn of_tab(tab: Tab, server_settings: &str) -> Vec<Found> {
    if tab == Tab::Other {
        return charter::entries(server_settings, SECTION).into_iter().filter(|(name, _)| !not_a_field(name) && !catalogued(name)).map(|(name, held)| other(name, Some(held))).collect();
    }
    let mut out = Vec::new();
    for article in ARTICLES.iter().filter(|article| article.tab == Some(tab)) {
        out.push(found(article));
        // A grid under its Restrict switch, as the original draws it.
        for grid in HOURS.iter().filter(|grid| grid.after == article.id) {
            out.extend(cells(grid).map(Cell::found));
        }
    }
    out
}

/// How many settings `found` holds as the tabs count them: each grid once, as the original's.
pub fn count(found: &[Found]) -> usize {
    let grids = HOURS.iter().filter(|grid| found.iter().any(|found| found.cell.is_some_and(|cell| cell.grid.id == grid.id))).count();
    found.iter().filter(|found| found.cell.is_none()).count() + grids
}

/// A key name in words, as §5 shows the keys it has no label for: `ElderThingSpawnRate` →
/// "Elder Thing Spawn Rate", `NPCRespawnMultiplier` → "NPC Respawn Multiplier".
pub fn words(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::new();
    for (at, &letter) in chars.iter().enumerate() {
        if at > 0 && letter.is_ascii_uppercase() {
            let before = chars[at - 1];
            let after_lower = chars.get(at + 1).is_some_and(char::is_ascii_lowercase);
            if before.is_ascii_lowercase() || before.is_ascii_digit() || (before.is_ascii_uppercase() && after_lower) {
                out.push(' ');
            }
        }
        if letter == '_' {
            out.push(' ');
        } else {
            out.push(letter);
        }
    }
    out
}

impl Kind {
    /// The value as it will be written, or why it can't be.
    pub fn checked(self, value: &str) -> std::result::Result<String, String> {
        let value = value.trim();
        let longest = if self == Kind::Raw { 4096 } else { 256 };
        if value.contains(['\r', '\n']) || value.len() > longest {
            return Err(format!("a value is one line of at most {longest} characters"));
        }
        match self {
            Kind::Switch if value.eq_ignore_ascii_case("true") => Ok("True".into()),
            Kind::Switch if value.eq_ignore_ascii_case("false") => Ok("False".into()),
            Kind::Switch => Err("a switch is True or False".into()),
            Kind::Port => match value.parse::<u16>() {
                Ok(port) if port != 0 => Ok(port.to_string()),
                _ => Err("a port is 1 to 65535".into()),
            },
            Kind::Whole { min, max } => match value.parse::<i64>() {
                Ok(number) if (min..=max).contains(&number) => Ok(number.to_string()),
                _ => Err(format!("a whole number from {min} to {max}")),
            },
            Kind::Decimal => match value.parse::<f32>() {
                Ok(number) if number.is_finite() => Ok(value.to_string()),
                _ => Err("a number, such as 1 or 0.5".into()),
            },
            Kind::Choice(list) => match list.iter().find(|(number, _)| *number == value) {
                Some((number, _)) => Ok((*number).to_string()),
                None => Err(format!("one of {}", list.iter().map(|(number, name)| format!("{number} ({name})")).collect::<Vec<_>>().join(", "))),
            },
            Kind::Clock => clock(value).map(|packed| packed.to_string()).ok_or_else(|| "a time from 00:00 to 23:59".into()),
            Kind::Text | Kind::Secret | Kind::Raw => Ok(value.to_string()),
        }
    }

    /// Whether two values are the same setting (`conan-config.md` §4 and R2): switches without case,
    /// whole numbers and choices as numbers, floats by R2's classes, the rest by their bytes. None
    /// and empty are both "nothing set".
    pub fn same(self, a: Option<&str>, b: Option<&str>) -> bool {
        let (a, b) = (a.unwrap_or_default(), b.unwrap_or_default());
        match self {
            Kind::Switch => a.eq_ignore_ascii_case(b),
            Kind::Port | Kind::Whole { .. } | Kind::Choice(_) | Kind::Clock => a.parse::<i64>().ok().zip(b.parse::<i64>().ok()).map_or(a == b, |(a, b)| a == b),
            Kind::Decimal => floats_same(a, b),
            Kind::Text | Kind::Secret | Kind::Raw => a == b,
        }
    }
}

/// A time typed as `HH:MM`, or written as HH×100+MM, as the server's packed number; None when it
/// isn't a time of day.
fn clock(value: &str) -> Option<u32> {
    let (hours, minutes) = match value.split_once(':') {
        Some((hours, minutes)) if minutes.len() == 2 => (hours.parse::<u32>().ok()?, minutes.parse::<u32>().ok()?),
        Some(_) => return None,
        None => {
            let packed = value.parse::<u32>().ok()?;
            (packed / 100, packed % 100)
        }
    };
    (hours < 24 && minutes < 60).then_some(hours * 100 + minutes)
}

/// A packed time as `HH:MM`, for the window; a value that isn't one, as it is.
pub fn clock_shown(value: &str) -> String {
    match clock(value.trim()) {
        Some(packed) if !value.contains(':') => format!("{:02}:{:02}", packed / 100, packed % 100),
        _ => value.to_string(),
    }
}

/// R2: two float32 values are one setting when they're equal (class A, the same float printed two
/// ways) or one unit in the last place apart (class B, `0.5` and `0.50000006`). Anything that isn't
/// two finite numbers compares by its bytes. What it could hide: a deliberate 1-ULP edit, which no
/// field can produce at the precision it shows.
fn floats_same(a: &str, b: &str) -> bool {
    match (a.trim().parse::<f32>(), b.trim().parse::<f32>()) {
        (Ok(x), Ok(y)) if x.is_finite() && y.is_finite() => x == y || (x.is_sign_negative() == y.is_sign_negative() && x.to_bits().abs_diff(y.to_bits()) <= 1),
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = ";METADATA=(Diff=true, UseCommands=true)\r\n[ServerSettings]\r\nAdminPassword=x\r\nPVPEnabled=False\r\nElderThingSpawnRate=1\r\nNPCRespawnMultiplier=0.5\r\nCanDamagePlayerOwnedStructures=True\r\nIsFriendlyFireEnabled=true\r\nDedicatedServerLauncherModEnabled=True\r\nConfigVersion=13\r\nServerPassword=\r\n";

    #[test]
    fn the_original_s_sixty_four_are_all_here_once() {
        let tabbed: Vec<_> = ARTICLES.iter().filter(|article| article.tab.is_some()).collect();
        assert_eq!(tabbed.len(), 62, "the original's 64 less its two schedules (A7.2c)");
        let counts: Vec<usize> = Tab::ALL[..8].iter().map(|tab| ARTICLES.iter().filter(|article| article.tab == Some(*tab)).count()).collect();
        assert_eq!(counts, vec![9, 10, 8, 8, 5, 7, 6, 9], "the original's tab counts, PVP less its two schedules");
        let shown: Vec<usize> = Tab::ALL[..8].iter().map(|tab| count(&of_tab(*tab, ""))).collect();
        assert_eq!(shown, vec![9, 10, 8, 10, 5, 7, 6, 9], "the original's counts, each schedule once");
        for (at, article) in ARTICLES.iter().enumerate() {
            assert!(ARTICLES[at + 1..].iter().all(|other| other.id != article.id), "{} twice", article.id);
            if let Place::Ini(key) = article.place {
                assert!(ARTICLES[at + 1..].iter().all(|other| other.place != Place::Ini(key)), "{} kept twice", key.name);
            }
        }
        for id in HOME {
            assert!(ARTICLES.iter().any(|article| article.id == id), "{id}");
        }
    }

    #[test]
    fn other_holds_the_rest_of_server_settings_typed_by_their_values() {
        let rest = of_tab(Tab::Other, FILE);
        let names: Vec<_> = rest.iter().map(|found| found.setting.0.as_str()).collect();
        assert_eq!(names, vec!["other:ElderThingSpawnRate", "other:NPCRespawnMultiplier", "other:IsFriendlyFireEnabled"], "catalogued keys, the launcher's, the server's own and the second join password are left out");
        assert_eq!(rest[0].kind, Kind::Raw, "a whole number may be a float written without a decimal: compared by its bytes");
        assert_eq!(rest[1].kind, Kind::Decimal);
        assert_eq!(rest[2].kind, Kind::Switch);
        assert_eq!(rest[1].label, "NPC Respawn Multiplier");
        let text = |_: &'static str| Some(FILE.to_string());
        assert_eq!(find(&Setting::named("other:elderthingspawnrate"), text).map(|found| found.setting), Some(Setting::named("other:ElderThingSpawnRate")), "named as the file names it");
        assert_eq!(find(&Setting::named("other:PVPEnabled"), text), None, "a catalogued key goes by its article");
        assert_eq!(find(&Setting::named("other:ConfigVersion"), text), None, "not a field");
        assert_eq!(find(&Setting::named("other:Missing"), text).map(|found| found.kind), Some(Kind::Raw), "a key a raw edit adds: compared by its bytes");
        assert_eq!(find(&Setting::named("other:ElderThingSpawnRate"), |_| None), None, "a file that can't be read names nothing");
        assert_eq!(find(&Setting::named("nonsense"), text), None);
    }

    #[test]
    fn every_key_of_the_four_files_has_one_name() {
        const ENGINE: &str = "[OnlineSubsystem]\r\nServerName=x\r\n[Core.System]\r\nPaths=a\r\nPaths=b\r\n";
        let text = |file: &'static str| Some(if file == SETTINGS { FILE.to_string() } else { ENGINE.to_string() });
        assert_eq!(canonical("Engine.ini", "[OnlineSubsystem]", "servername", 0, Some("x")).setting, Setting::named(SERVER_NAME), "a catalogued key is its article");
        assert_eq!(canonical(SETTINGS, "[ServerSettings]", "ElderThingSpawnRate", 0, Some("1")).setting, Setting::named("other:ElderThingSpawnRate"));
        assert_eq!(canonical(SETTINGS, "[ServerSettings]", "ConfigVersion", 0, Some("3")).setting, Setting::named("ini:ServerSettings.ini[ServerSettings]ConfigVersion"), "not a field: raw");
        let second = canonical("Engine.ini", "[Core.System]", "Paths", 1, Some("b"));
        assert_eq!(second.setting, Setting::named("ini:Engine.ini[Core.System]Paths#1"));
        assert_eq!(find(&second.setting, text), Some(second.clone()), "found again by its name");
        assert_eq!(find(&Setting::named("ini:Engine.ini[OnlineSubsystem]ServerName"), text), None, "a key the catalogue names isn't named raw");
        assert_eq!(find(&Setting::named("ini:Other.ini[A]B"), text), None, "only the four files");
        assert_eq!(canonical(SETTINGS, "[ServerSettings]", "ServerPassword", 0, Some("x")).kind, Kind::Secret, "a password anywhere is a secret");
    }

    #[test]
    fn the_hours_grids_are_drawn_under_their_switches_a_key_a_cell() {
        let pvp: Vec<String> = of_tab(Tab::Pvp, "").into_iter().map(|found| found.setting.0).collect();
        let at = pvp.iter().position(|id| id == "restrict_pvp_time").expect("switch");
        assert_eq!(&pvp[at + 1..at + 4], ["pvp_hours.monday.active", "pvp_hours.monday.start", "pvp_hours.monday.end"]);
        assert_eq!(pvp[at + 22], "restrict_raid_time");
        let cell = find(&Setting::named("raid_hours.sunday.end"), |_| None).expect("cell");
        assert_eq!((cell.key_name(), cell.kind), ("PVPBuildingDamageTimeSundayEnd".to_string(), Kind::Clock));
        assert_eq!(canonical(SETTINGS, SECTION, "PVPEnabledFriday", 0, Some("False")).setting, Setting::named("pvp_hours.friday.active"), "the raw view names a cell by it");
        assert!(of_tab(Tab::Other, "[ServerSettings]\r\nPVPTimeMondayStart=0\r\n").is_empty(), "never on Other");
        assert_eq!(find(&Setting::named("other:PVPTimeMondayStart"), |_| Some(String::new())), None);
    }

    #[test]
    fn a_time_is_hh_mm_written_packed() {
        assert_eq!(Kind::Clock.checked("16:00"), Ok("1600".into()));
        assert_eq!(Kind::Clock.checked("00:30"), Ok("30".into()));
        assert_eq!(Kind::Clock.checked("2300"), Ok("2300".into()), "the raw view's packed number");
        for refused in ["24:00", "12:60", "2400", "1275", "12:5", "noon", "-100"] {
            assert!(Kind::Clock.checked(refused).is_err(), "{refused}");
        }
        assert_eq!((clock_shown("0"), clock_shown("1600"), clock_shown("2500")), ("00:00".to_string(), "16:00".to_string(), "2500".to_string()), "a value that isn't a time is shown as it is");
        assert!(Kind::Clock.same(Some("0930"), Some("930")));
    }

    #[test]
    fn values_are_checked_by_their_kind() {
        assert_eq!(Kind::Switch.checked("true"), Ok("True".into()));
        assert!(Kind::Switch.checked("yes").is_err());
        assert_eq!(Kind::Choice(REGION_LIST).checked(" 5 "), Ok("5".into()));
        assert!(Kind::Choice(REGION_LIST).checked("6").is_err());
        assert_eq!(Kind::Port.checked("25575"), Ok("25575".into()));
        assert!(Kind::Port.checked("0").is_err() && Kind::Port.checked("70000").is_err());
        assert_eq!(Kind::Whole { min: 0, max: 500 }.checked("500"), Ok("500".into()));
        assert!(Kind::Whole { min: 0, max: 500 }.checked("501").is_err() && Kind::Whole { min: 0, max: 500 }.checked("1.5").is_err());
        assert_eq!(Kind::Decimal.checked("0.5"), Ok("0.5".into()));
        assert!(Kind::Decimal.checked("fast").is_err() && Kind::Decimal.checked("inf").is_err());
        assert!(Kind::Text.checked("a\nb").is_err());
    }

    #[test]
    fn floats_compare_by_r2_s_classes() {
        assert!(Kind::Decimal.same(Some("0.5"), Some("0.50000006")), "class B");
        assert!(Kind::Decimal.same(Some("1"), Some("0.99999994")), "class B, written without a decimal");
        assert!(Kind::Decimal.same(Some("0.1"), Some("0.100000001")), "class A");
        assert!(!Kind::Decimal.same(Some("0.5"), Some("0.5000001")), "two ULPs is an edit");
        assert!(!Kind::Decimal.same(Some("0.5"), Some("0.6")));
        assert!(!Kind::Raw.same(Some("1"), Some("1.0")), "a key never seen as a float compares by its bytes");
        assert!(Kind::Choice(NUDITY).same(Some("02"), Some("2")));
    }

    #[test]
    fn key_names_read_as_words() {
        assert_eq!(words("ElderThingSpawnRate"), "Elder Thing Spawn Rate");
        assert_eq!(words("NPCRespawnMultiplier"), "NPC Respawn Multiplier");
        assert_eq!(words("PlayerXPRateMultiplier"), "Player XP Rate Multiplier");
        assert_eq!(words("serverVoiceChat"), "server Voice Chat");
    }
}
