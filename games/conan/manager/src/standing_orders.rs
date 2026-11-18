//! The standing orders: Mosaic's own settings for one install, in `settings.json` in its
//! quarters (`conan-config.md` §1 item 2, amendment of 2026-11-01). Never in the game's
//! folders. So far they hold the instance's ports, which 4.2 passes at spawn as `-Port=` and
//! `-QueryPort=` (`conan-lifecycle.md`, amendment of 2026-11-01, item 1).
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StandingOrders {
    pub ports: Ports,
}

/// The instance's UDP ports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ports {
    pub game: u16,
    pub query: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    format: u32,
    ports: Ports,
}

impl Default for StandingOrders {
    fn default() -> StandingOrders {
        StandingOrders { ports: Ports { game: GAME_PORT, query: QUERY_PORT } }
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
    Ok(StandingOrders { ports: file.ports })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_file_means_the_ports_a_server_binds_unasked() {
        let (root, quarters) = Quarters::scratch("orders-none");
        assert_eq!(read(&quarters).expect("read"), StandingOrders { ports: Ports { game: 7777, query: 27015 } });
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_file_names_the_ports() {
        let (root, quarters) = Quarters::scratch("orders-ports");
        fs::write(quarters.path(FILE), r#"{"format": 1, "ports": {"game": 7787, "query": 27025}}"#).expect("plant");
        assert_eq!(read(&quarters).expect("read").ports, Ports { game: 7787, query: 27025 });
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
        ] {
            fs::write(quarters.path(FILE), planted).expect("plant");
            assert_eq!(read(&quarters).expect_err(planted).code(), Code::SettingsUnreadable, "{planted}");
        }
        fs::remove_file(quarters.path(FILE)).expect("clear");
        fs::create_dir(quarters.path(FILE)).expect("a folder where the file should be");
        assert_eq!(read(&quarters).expect_err("a folder").code(), Code::SettingsUnreadable);
        fs::remove_dir_all(root).expect("clean up");
    }
}
