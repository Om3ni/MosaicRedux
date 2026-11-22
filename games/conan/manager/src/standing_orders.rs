//! The standing orders: Mosaic's own settings for one install, in `settings.json` in its
//! quarters (`conan-config.md` §1 item 2, amendment of 2026-11-01). Never in the game's
//! folders. They hold the instance's ports, which 4.2 passes at spawn as `-Port=` and
//! `-QueryPort=` (`conan-lifecycle.md`, amendment of 2026-11-01, item 1), and how many copies of
//! Conan's own backups the hold's archive keeps (`conan-saves.md` and `conan-config.md`,
//! amendments of 2026-11-18), the Steam branch the server is kept on (`conan-automation.md`,
//! A4.2 opening, item 1), and how long a stall lasts before the window asks whether to scuttle
//! (`conan-lifecycle.md`, amendment of 2026-11-21, item 4).
//!
//! No file means the defaults. A file that exists but can't be read, or doesn't hold exactly
//! this shape, is an error and never the defaults (`CLAUDE.md` §4).

use std::fs;
use std::io::ErrorKind;

use serde::{Deserialize, Serialize};

use crate::error::{Code, Error, Result};
use crate::quarters::Quarters;

const FILE: &str = "settings.json";
/// The format this Overwatch reads.
const FORMAT: u32 = 1;
/// What a server binds with no switch and no ini key (`docs/evidence/conan-ports-2026-11-01.md` §2).
const GAME_PORT: u16 = 7777;
const QUERY_PORT: u16 = 27015;
/// Archived copies of Conan's backups kept when the file doesn't say (the user, 2026-11-18).
const ARCHIVE_KEEP: u32 = 50;
/// Minutes Stalled without a break before the window asks whether to scuttle (the user, 2026-11-21).
const STALL_ASK_MINUTES: u32 = 15;
/// Max players as the original app's field takes it; no range is observed in the game
/// (`conan-config.md`, A7 opening of 2026-11-22, item 4).
pub const MAX_PLAYERS: std::ops::RangeInclusive<u32> = 1..=200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StandingOrders {
    pub ports: Ports,
    /// How many archived copies of Conan's backups to keep; 0: no archive.
    pub archive_keep: u32,
    pub branch: Branch,
    /// Minutes Stalled without a break before the window asks whether to scuttle; at least 1.
    /// It only decides when to ask (`CLAUDE.md` §2).
    pub stall_ask_minutes: u32,
    /// Passed as `-MaxPlayers=` when set; None: the server's own default, and nothing passed.
    pub max_players: Option<u32>,
}

/// The server app's Steam branch (`docs/evidence/conan-branches-2026-11-19.md` §1): Enhanced is
/// the default branch, `public`; Legacy is `conan-exiles-legacy`. No other name is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "games/conan/bindings/")]
pub enum Branch {
    #[default]
    #[serde(rename = "public")]
    Enhanced,
    #[serde(rename = "conan-exiles-legacy")]
    Legacy,
}

impl Branch {
    /// Its name as Steam knows it, for `-beta`.
    pub fn steam_name(self) -> &'static str {
        match self {
            Branch::Enhanced => "public",
            Branch::Legacy => "conan-exiles-legacy",
        }
    }
}

/// The instance's UDP ports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ports {
    pub game: u16,
    pub query: u16,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct File {
    format: u32,
    ports: Ports,
    #[serde(default = "archive_keep")]
    archive_keep: u32,
    #[serde(default)]
    branch: Branch,
    #[serde(default = "stall_ask_minutes")]
    stall_ask_minutes: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max_players: Option<u32>,
}

fn archive_keep() -> u32 {
    ARCHIVE_KEEP
}

fn stall_ask_minutes() -> u32 {
    STALL_ASK_MINUTES
}

impl Default for StandingOrders {
    fn default() -> StandingOrders {
        StandingOrders { ports: Ports { game: GAME_PORT, query: QUERY_PORT }, archive_keep: ARCHIVE_KEEP, branch: Branch::Enhanced, stall_ask_minutes: STALL_ASK_MINUTES, max_players: None }
    }
}

/// Reads the install's standing orders.
pub fn read(quarters: &Quarters) -> Result<StandingOrders> {
    let path = quarters.path(FILE);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(StandingOrders::default()),
        Err(error) => return Err(Error::file(Code::SettingsUnreadable, "read", &path, &error)),
    };
    let invalid = |why: String| Error::new(Code::SettingsUnreadable, format!("{} {why}", path.display())).with("path", path.display());
    let file: File = serde_json::from_slice(&bytes).map_err(|error| invalid(format!("isn't valid: {error}")))?;
    if file.format != FORMAT {
        return Err(invalid(format!("is format {}; this Overwatch reads format {FORMAT}", file.format)).with("format", file.format));
    }
    let Ports { game, query } = file.ports;
    if game == 0 || query == 0 {
        return Err(invalid("names port 0, which no server can be asked to bind".into()));
    }
    if game == query {
        return Err(invalid(format!("names port {game} as both the game and the query port")).with("port", game));
    }
    if file.stall_ask_minutes == 0 {
        return Err(invalid("asks after a stall of 0 minutes; at least 1".into()));
    }
    if let Some(players) = file.max_players
        && !MAX_PLAYERS.contains(&players)
    {
        return Err(invalid(format!("names {players} max players; 1 to 200")));
    }
    Ok(StandingOrders { ports: file.ports, archive_keep: file.archive_keep, branch: file.branch, stall_ask_minutes: file.stall_ask_minutes, max_players: file.max_players })
}

/// Writes the standing orders whole. Only Mosaic's own file: the game's are never written here
/// (`CLAUDE.md` §12). Checked first by the rules `read` checks, so what's written always reads.
pub fn write(quarters: &Quarters, orders: &StandingOrders) -> Result<()> {
    let bad = |why: &str| Err(Error::new(Code::SettingsUnreadable, why.to_string()));
    if orders.ports.game == 0 || orders.ports.query == 0 {
        return bad("a port is 1 to 65535");
    }
    if orders.ports.game == orders.ports.query {
        return bad("the game and query ports must differ");
    }
    if orders.max_players.is_some_and(|players| !MAX_PLAYERS.contains(&players)) {
        return bad("max players is 1 to 200");
    }
    let file = File { format: FORMAT, ports: orders.ports, archive_keep: orders.archive_keep, branch: orders.branch, stall_ask_minutes: orders.stall_ask_minutes, max_players: orders.max_players };
    let bytes = serde_json::to_vec_pretty(&file).map_err(|error| Error::new(Code::SettingsUnreadable, format!("The settings can't be encoded: {error}")))?;
    crate::os::file::replace(&quarters.path(FILE), &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_file_means_the_ports_a_server_binds_unasked() {
        let (root, quarters) = Quarters::scratch("orders-none");
        assert_eq!(read(&quarters).expect("read"), StandingOrders { ports: Ports { game: 7777, query: 27015 }, archive_keep: 50, branch: Branch::Enhanced, stall_ask_minutes: 15, max_players: None });
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_file_names_the_ports() {
        let (root, quarters) = Quarters::scratch("orders-ports");
        fs::write(quarters.path(FILE), r#"{"format": 1, "ports": {"game": 7787, "query": 27025}}"#).expect("plant");
        assert_eq!(read(&quarters).expect("read").ports, Ports { game: 7787, query: 27025 });
        assert_eq!(read(&quarters).expect("read").archive_keep, 50, "absent means 50");
        fs::write(quarters.path(FILE), r#"{"format": 1, "ports": {"game": 7787, "query": 27025}, "archive_keep": 0}"#).expect("plant");
        assert_eq!(read(&quarters).expect("read").archive_keep, 0, "0 turns the archive off");
        assert_eq!(read(&quarters).expect("read").branch, Branch::Enhanced, "absent means Enhanced");
        fs::write(quarters.path(FILE), r#"{"format": 1, "ports": {"game": 7787, "query": 27025}, "branch": "conan-exiles-legacy"}"#).expect("plant");
        assert_eq!(read(&quarters).expect("read").branch, Branch::Legacy);
        assert_eq!(Branch::Legacy.steam_name(), "conan-exiles-legacy");
        assert_eq!(read(&quarters).expect("read").stall_ask_minutes, 15, "absent means 15");
        fs::write(quarters.path(FILE), r#"{"format": 1, "ports": {"game": 7787, "query": 27025}, "stall_ask_minutes": 1}"#).expect("plant");
        assert_eq!(read(&quarters).expect("read").stall_ask_minutes, 1);
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_file_that_isnt_exactly_right_is_an_error_never_the_defaults() {
        let (root, quarters) = Quarters::scratch("orders-bad");
        for planted in [
            "",
            "{",
            r#"{"ports": {"game": 7787, "query": 27025}}"#,
            r#"{"format": 2, "ports": {"game": 7787, "query": 27025}}"#,
            r#"{"format": 1, "ports": {"game": 7787}}"#,
            r#"{"format": 1, "ports": {"game": 7787, "query": 27025}, "rcon": 25575}"#,
            r#"{"format": 1, "ports": {"game": 70000, "query": 27025}}"#,
            r#"{"format": 1, "ports": {"game": 0, "query": 27025}}"#,
            r#"{"format": 1, "ports": {"game": 7777, "query": 7777}}"#,
            r#"{"format": 1, "ports": {"game": 7787, "query": 27025}, "archive_keep": -1}"#,
            r#"{"format": 1, "ports": {"game": 7787, "query": 27025}, "archive_keep": "50"}"#,
            r#"{"format": 1, "ports": {"game": 7787, "query": 27025}, "archive_keep": 2.5}"#,
            r#"{"format": 1, "ports": {"game": 7787, "query": 27025}, "branch": "beta"}"#,
            r#"{"format": 1, "ports": {"game": 7787, "query": 27025}, "branch": "Enhanced"}"#,
            r#"{"format": 1, "ports": {"game": 7787, "query": 27025}, "stall_ask_minutes": 0}"#,
            r#"{"format": 1, "ports": {"game": 7787, "query": 27025}, "max_players": 0}"#,
            r#"{"format": 1, "ports": {"game": 7787, "query": 27025}, "max_players": 201}"#,
            r#"{"format": 1, "ports": {"game": 7787, "query": 27025}, "stall_ask_minutes": "15"}"#,
        ] {
            fs::write(quarters.path(FILE), planted).expect("plant");
            assert_eq!(read(&quarters).expect_err(planted).code(), Code::SettingsUnreadable, "{planted}");
        }
        fs::remove_file(quarters.path(FILE)).expect("clear");
        fs::create_dir(quarters.path(FILE)).expect("a folder where the file should be");
        assert_eq!(read(&quarters).expect_err("a folder").code(), Code::SettingsUnreadable);
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn what_is_written_reads_back_and_what_read_refuses_is_never_written() {
        let (root, quarters) = Quarters::scratch("orders-write");
        let orders = StandingOrders { ports: Ports { game: 7787, query: 27025 }, max_players: Some(40), ..StandingOrders::default() };
        write(&quarters, &orders).expect("write");
        assert_eq!(read(&quarters).expect("read"), orders);
        for wrong in [
            StandingOrders { ports: Ports { game: 7787, query: 7787 }, ..orders },
            StandingOrders { ports: Ports { game: 0, query: 1 }, ..orders },
            StandingOrders { max_players: Some(0), ..orders },
            StandingOrders { max_players: Some(201), ..orders },
        ] {
            assert!(write(&quarters, &wrong).is_err(), "{wrong:?}");
        }
        assert_eq!(read(&quarters).expect("read"), orders, "a refused write leaves the file as it was");
        fs::remove_dir_all(root).expect("clean up");
    }
}
