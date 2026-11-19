//! The server's situation reports: what it says about itself in its own log
//! (`docs/evidence/conan-server-stats-2026-11-19.md`). Once per boot, a startup report with its
//! name, map and max players; every 60 s of uptime, a status report with its players, frame rate,
//! memory and CPU. Pure: the run's log (`run_log::Tail`) hands each line in; nothing here reads a
//! file or asks the server.

/// `LogServerStats: Startup report. StartupTime=25 Name=Vivarium-Dev Map=ConanSandbox
/// QueryPort=27025 Type=2 Region=1 MaxPlayers=40` (finding 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Startup {
    pub name: String,
    pub map: String,
    pub max_players: u32,
}

/// `LogServerStats: Status report. Uptime=60 Mem=a:b:c:d CPU=x:y Players=0 FPS=min:avg:max …`
/// (findings 2 and 3, and §4's live check of what `Mem` and `CPU` hold).
#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    /// When the server wrote it, ISO 8601 UTC, from the line's own stamp.
    pub at: String,
    pub uptime_seconds: u64,
    pub players: u32,
    pub fps_min: f64,
    pub fps_avg: f64,
    pub fps_max: f64,
}

const STARTUP: &str = "LogServerStats: Startup report.";
const STATUS: &str = "LogServerStats: Status report.";

/// The startup report a line carries, if it's one whole.
pub fn startup(line: &str) -> Option<Startup> {
    let (_, rest) = line.split_once(STARTUP)?;
    // `Name=` is the server's name, which may hold spaces: it runs to ` Map=`.
    let name = rest.split_once(" Name=")?.1.split_once(" Map=")?.0.to_string();
    Some(Startup { name, map: word(rest, "Map=")?.to_string(), max_players: word(rest, "MaxPlayers=")?.parse().ok()? })
}

/// The status report a line carries, if it's one whole.
pub fn status(line: &str) -> Option<Status> {
    let (stamp, rest) = line.split_once(STATUS)?;
    let mut fps = word(rest, "FPS=")?.split(':').map(str::parse::<f64>);
    let (fps_min, fps_avg, fps_max) = (fps.next()?.ok()?, fps.next()?.ok()?, fps.next()?.ok()?);
    Some(Status {
        at: stamp_iso(stamp)?,
        uptime_seconds: word(rest, "Uptime=")?.parse().ok()?,
        players: word(rest, "Players=")?.parse().ok()?,
        fps_min,
        fps_avg,
        fps_max,
    })
}

/// The value after `key` up to the next space.
fn word<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let at = text.find(&format!(" {key}")).map(|at| at + 1).or_else(|| text.starts_with(key).then_some(0))?;
    text[at + key.len()..].split_whitespace().next()
}

/// `[2026.11.19-01.27.34:387][773]` → `2026-11-19T01:27:34.387Z`. The log's stamps are UTC
/// (`docs/evidence/conan-run-identity.md`).
fn stamp_iso(stamp: &str) -> Option<String> {
    let inner = stamp.trim().strip_prefix('[')?.split(']').next()?;
    let (date, time) = inner.split_once('-')?;
    let (clock, millis) = time.split_once(':')?;
    let date = date.replace('.', "-");
    let clock = clock.replace('.', ":");
    (date.len() == 10 && clock.len() == 8 && millis.len() == 3).then(|| format!("{date}T{clock}.{millis}Z"))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Lines from the DSL test install's run of 2026-11-19 (evidence §4).
    const STARTUP_LINE: &str = "[2026.11.19-01.26.34:212][  0]LogServerStats: Startup report. StartupTime=37 Name=Vivarium-Dev Map=ConanSandbox QueryPort=27025 Type=2 Region=1 MaxPlayers=40";
    const STATUS_LINE: &str = "[2026.11.19-01.27.34:387][773]LogServerStats: Status report. Uptime=60 Mem=7814090752:34258337792:10845802496:10851323904 CPU=1.091227:17.459629 Players=0 FPS=26.10:91.52:5850.13 NPC_AILOD=0:0:0:12394 B_AILOD=0:0:0:32 P_AILOD=0:0:0:337";

    #[test]
    fn the_startup_report_names_the_server_its_map_and_its_max_players() {
        assert_eq!(startup(STARTUP_LINE), Some(Startup { name: "Vivarium-Dev".into(), map: "ConanSandbox".into(), max_players: 40 }));
        let spaced = STARTUP_LINE.replace("Name=Vivarium-Dev", "Name=The Exiled Lands PvE");
        assert_eq!(startup(&spaced).map(|report| report.name), Some("The Exiled Lands PvE".into()));
    }

    #[test]
    fn the_status_report_gives_players_and_frame_rate_with_its_own_time() {
        let report = status(STATUS_LINE).expect("a status report");
        assert_eq!((report.at.as_str(), report.uptime_seconds, report.players), ("2026-11-19T01:27:34.387Z", 60, 0));
        assert_eq!((report.fps_min, report.fps_avg, report.fps_max), (26.10, 91.52, 5850.13));
    }

    #[test]
    fn a_line_cut_short_or_another_line_is_no_report() {
        assert_eq!(startup(&STARTUP_LINE[..STARTUP_LINE.len() - 14]), None);
        assert_eq!(status(&STATUS_LINE[..90]), None);
        assert_eq!(status("[2026.11.19-01.27.34:387][773]LogNet: Join succeeded: someone"), None);
        assert_eq!(status(&STATUS_LINE.replace("Players=0", "Players=x")), None);
    }
}
