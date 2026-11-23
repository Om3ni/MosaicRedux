//! RCON: where it is, what a command is, and one connection to it (`docs/design/conan-rcon.md`;
//! evidence `docs/evidence/conan-rcon-2026-11-22.md`). The one answer to "where is RCON?" is
//! `Target::resolve` (`CLAUDE.md` §6.2). RCON is never part of a stop or a save (`CLAUDE.md` §9):
//! nothing here is asked by the lifecycle.
//!
//! The wire is Valve's Source RCON over TCP (finding 1). Conan answers each command with one packet
//! whose id is the id of the request before it (finding 7), so answers are never matched by id: a
//! connection carries one command at a time, and one whose answer didn't come is dropped, so a late
//! answer is never taken for the next command's.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use crate::charter;
use crate::error::{Code, Error, Result};
use crate::install::Install;

const AUTH: i32 = 3;
const EXEC: i32 = 2;
/// The id the server answers a refused password with (finding 3).
const REFUSED: i32 = -1;
/// The largest packet read: `help`'s answer was 1,676 bytes.
const MOST_PACKET: usize = 1024 * 1024;
/// The longest command or password sent; the protocol refuses longer ones before they get here.
pub const MOST_BODY: usize = 4000;
/// How long a connection or an answer is waited for. A bound on a network wait, never a lifecycle
/// decision (`CLAUDE.md` §2): every answer seen came in under half a second (finding 8).
const CONNECT_WAIT: Duration = Duration::from_secs(5);
const ANSWER_WAIT: Duration = Duration::from_secs(30);

/// Where RCON is and how to get in, from `Game.ini` `[RconPlugin]`.
#[derive(Clone, PartialEq, Eq)]
pub struct Target {
    pub port: u16,
    pub password: String,
}

impl std::fmt::Debug for Target {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Target").field("port", &self.port).field("password", &"<masked>").finish()
    }
}

/// RCON as the server's settings have it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Switch {
    /// There's no `Game.ini` yet: the server writes it at its first boot. What RCON is then is
    /// the server's default (*verify*; both installs' files say off, `conan-essentials-2026-11-19.md`
    /// row 10). A fact of its own, never read as off or on.
    Unset,
    Off { port: Option<u16> },
    On(Target),
}

impl Target {
    /// Reads `Game.ini`. A file or a value that can't be read is an error, never "off"
    /// (`CLAUDE.md` §4); RCON on without a password or a port is an error too.
    pub fn resolve(install: &Install) -> Result<Switch> {
        let file = charter::path(install, charter::RCON_ENABLED);
        match file.try_exists() {
            Ok(true) => {}
            Ok(false) => return Ok(Switch::Unset),
            Err(error) => return Err(Error::file(Code::SettingsUnreadable, "look for", &file, &error)),
        }
        let enabled = charter::read(install, charter::RCON_ENABLED)?;
        let port = charter::read(install, charter::RCON_PORT)?;
        let password = charter::read(install, charter::RCON_PASSWORD)?;
        decide(enabled.as_deref(), port.as_deref(), password)
    }
}

fn decide(enabled: Option<&str>, port: Option<&str>, password: Option<String>) -> Result<Switch> {
    let bad = |message: String| Err(Error::new(Code::SettingsUnreadable, message));
    let port = match port {
        None => None,
        Some(text) => match text.parse::<u16>() {
            Ok(port) if port != 0 => Some(port),
            _ => return bad(format!("Game.ini's RconPort is {text:?}, not a port")),
        },
    };
    let on = match enabled {
        None => false,
        Some(text) if text.eq_ignore_ascii_case("true") => true,
        Some(text) if text.eq_ignore_ascii_case("false") => false,
        Some(text) => return bad(format!("Game.ini's RconEnabled is {text:?}, neither True nor False")),
    };
    if !on {
        return Ok(Switch::Off { port });
    }
    let Some(port) = port else { return bad("RCON is on in Game.ini, but RconPort isn't set".into()) };
    let Some(password) = password else { return bad("RCON is on in Game.ini, but RconPassword is empty".into()) };
    Ok(Switch::On(Target { port, password }))
}

/// What a command does to the server, by its first word (finding 12; the user, 2026-11-22).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// Ends or restarts the server outside the Overwatch's verified stop: refused (decision 3).
    EndsServer,
    /// Acts on the live world, which can't be snapshotted first: sent only once confirmed.
    LiveWorld,
    Plain,
}

pub fn reach(command: &str) -> Reach {
    let mut words = command.split_whitespace().map(str::to_ascii_lowercase);
    match (words.next().as_deref(), words.next().as_deref()) {
        (Some("shutdown" | "restart"), _) => Reach::EndsServer,
        (Some("sql" | "exec" | "con" | "setserversetting" | "buildingdestroy"), _) => Reach::LiveWorld,
        (Some("buildingquery"), Some("destroy")) => Reach::LiveWorld,
        _ => Reach::Plain,
    }
}

/// One command as the server's own `help` lists it (`docs/evidence/conan-rcon-2026-11-22.md`
/// finding 11): its name, then its usage line, or for a mod's command the description its mod
/// gives. Mods add commands (Tot!Admin's `totscript`, `totpop`), so the cheat sheet is the
/// server's answer, never a list kept here (the user, 2026-11-23).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub command: String,
    /// What the command line is filled with: the usage without its `Usage: `, or the name.
    pub fill: String,
    /// The line `help` gives under it.
    pub about: String,
    pub reach: Reach,
}

/// The commands `help` lists, in its order; one that ends the server is left out (decision 3).
pub fn listed(help: &str) -> Vec<Listed> {
    let mut found: Vec<Listed> = Vec::new();
    for line in help.lines() {
        if let Some(about) = line.strip_prefix("\t\t") {
            if let Some(last) = found.last_mut()
                && last.about.is_empty()
            {
                last.about = about.trim().to_string();
                if let Some(usage) = about.trim().strip_prefix("Usage: ") {
                    last.fill = usage.trim().trim_end_matches('.').to_string();
                }
            }
        } else if let Some(name) = line.strip_prefix('\t') {
            let command = name.trim().to_string();
            if !command.is_empty() {
                found.push(Listed { fill: command.clone(), about: String::new(), reach: reach(&command), command });
            }
        }
    }
    found.retain(|listed| listed.reach != Reach::EndsServer);
    found
}

/// Why a command didn't get an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// Nothing answered on the port.
    Unreachable(String),
    /// The server refused the password (finding 3).
    Refused,
    /// The connection failed or went quiet after the command was sent: it may have run.
    Lost(String),
}

/// One authenticated connection.
pub struct Line {
    stream: TcpStream,
    target: Target,
    next_id: i32,
}

impl Line {
    /// Connects to the server on this machine and authenticates.
    pub fn open(target: &Target) -> std::result::Result<Line, Fault> {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, target.port));
        let stream = TcpStream::connect_timeout(&address, CONNECT_WAIT).map_err(|error| Fault::Unreachable(error.to_string()))?;
        stream.set_read_timeout(Some(ANSWER_WAIT)).map_err(|error| Fault::Unreachable(error.to_string()))?;
        stream.set_write_timeout(Some(ANSWER_WAIT)).map_err(|error| Fault::Unreachable(error.to_string()))?;
        let mut line = Line { stream, target: target.clone(), next_id: 1 };
        let (id, _) = line.exchange(AUTH, &target.password).map_err(|fault| match fault {
            Fault::Lost(why) => Fault::Unreachable(why),
            other => other,
        })?;
        if id == REFUSED {
            return Err(Fault::Refused);
        }
        Ok(line)
    }

    /// Whether this connection was opened for `target`.
    pub fn is_for(&self, target: &Target) -> bool {
        &self.target == target
    }

    /// Sends one command and returns its answer.
    pub fn send(&mut self, command: &str) -> std::result::Result<String, Fault> {
        self.exchange(EXEC, command).map(|(_, body)| body)
    }

    fn exchange(&mut self, kind: i32, body: &str) -> std::result::Result<(i32, String), Fault> {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let lost = |error: std::io::Error| Fault::Lost(error.to_string());
        let sent = packet(id, kind, body).ok_or_else(|| Fault::Lost(format!("a line of {} bytes is longer than the {MOST_BODY} sent", body.len())))?;
        self.stream.write_all(&sent).map_err(lost)?;
        let mut size = [0u8; 4];
        self.stream.read_exact(&mut size).map_err(lost)?;
        let size = usize::try_from(i32::from_le_bytes(size)).map_err(|_| Fault::Lost("the server sent a negative packet size".into()))?;
        if !(10..=MOST_PACKET).contains(&size) {
            return Err(Fault::Lost(format!("the server sent a packet of {size} bytes")));
        }
        let mut rest = vec![0u8; size];
        self.stream.read_exact(&mut rest).map_err(lost)?;
        Ok(unpack(&rest))
    }
}

/// One packet: size, id, type, body, two NULs (finding 1); None for a body over `MOST_BODY`.
pub fn packet(id: i32, kind: i32, body: &str) -> Option<Vec<u8>> {
    let body = body.as_bytes();
    if body.len() > MOST_BODY {
        return None;
    }
    let size = i32::try_from(10 + body.len()).ok()?;
    let mut out = Vec::with_capacity(body.len() + 14);
    out.extend(size.to_le_bytes());
    out.extend(id.to_le_bytes());
    out.extend(kind.to_le_bytes());
    out.extend(body);
    out.extend([0, 0]);
    Some(out)
}

/// A packet's id and body, from what follows its size.
fn unpack(rest: &[u8]) -> (i32, String) {
    let id = i32::from_le_bytes([rest[0], rest[1], rest[2], rest[3]]);
    let body = &rest[8..rest.len() - 2];
    (id, String::from_utf8_lossy(body).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packet_is_size_id_type_body_and_two_nuls() {
        let bytes = packet(7, AUTH, "pw").expect("short");
        assert_eq!(packet(1, EXEC, &"x".repeat(MOST_BODY + 1)), None, "never cut short: refused");
        assert_eq!(bytes, [12, 0, 0, 0, 7, 0, 0, 0, 3, 0, 0, 0, b'p', b'w', 0, 0]);
        assert_eq!(unpack(&bytes[4..]), (7, "pw".to_string()));
    }

    #[test]
    fn the_switch_is_read_strictly() {
        assert_eq!(decide(Some("False"), Some("25575"), None).expect("off"), Switch::Off { port: Some(25575) });
        assert_eq!(decide(None, None, None).expect("absent is off"), Switch::Off { port: None });
        assert_eq!(decide(Some("True"), Some("25575"), Some("pw".into())).expect("on"), Switch::On(Target { port: 25575, password: "pw".into() }));
        for (enabled, port, password) in [
            (Some("yes"), Some("25575"), Some("pw")),
            (Some("True"), Some("25575"), None),
            (Some("True"), None, Some("pw")),
            (Some("True"), Some("0"), Some("pw")),
            (Some("False"), Some("port"), None),
        ] {
            assert!(decide(enabled, port, password.map(str::to_string)).is_err(), "{enabled:?} {port:?} {password:?}");
        }
    }

    #[test]
    fn a_target_never_prints_its_password() {
        let shown = format!("{:?}", Target { port: 1, password: "secret".into() });
        assert!(!shown.contains("secret"), "{shown}");
    }

    #[test]
    fn the_sheet_is_what_help_lists_without_what_ends_the_server() {
        let help = "Commands:\n\tKickPlayer\n\t\tUsage: kickplayer (index|name) <identification> <message>\n\tShutdown\n\t\tUsage: shutdown\n\ttotscript\n\t\tCall a Tot!Admin script.\n\tsql\n\t\tUsage: sql <query>.\n\trestart\n\t\tUsage: restart\n";
        let sheet = listed(help);
        let names: Vec<&str> = sheet.iter().map(|listed| listed.command.as_str()).collect();
        assert_eq!(names, ["KickPlayer", "totscript", "sql"]);
        assert_eq!(sheet[0].fill, "kickplayer (index|name) <identification> <message>");
        assert_eq!((sheet[1].fill.as_str(), sheet[1].about.as_str()), ("totscript", "Call a Tot!Admin script."), "a mod's command, filled by its name");
        assert_eq!((sheet[2].fill.as_str(), sheet[2].reach), ("sql <query>", Reach::LiveWorld));
        assert_eq!(listed(""), Vec::new());
    }

    #[test]
    fn what_a_command_reaches_is_read_from_its_first_words() {
        assert_eq!(reach("Shutdown"), Reach::EndsServer);
        assert_eq!(reach("  restart now"), Reach::EndsServer);
        assert_eq!(reach("sql select 1"), Reach::LiveWorld);
        assert_eq!(reach("SetServerSetting PVPEnabled True"), Reach::LiveWorld);
        assert_eq!(reach("buildingquery destroy 5"), Reach::LiveWorld);
        assert_eq!(reach("buildingquery list 5"), Reach::Plain);
        assert_eq!(reach("broadcast restart soon"), Reach::Plain, "a word later in the line doesn't count");
        assert_eq!(reach("ListPlayers"), Reach::Plain);
    }
}
