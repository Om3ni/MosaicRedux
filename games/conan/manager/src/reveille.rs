//! The reveille: what a server is told when it's woken (`conan-lifecycle.md` §3 step 2 and its
//! amendment of 2026-11-08), and whether it did as it was told. The one place that decides
//! the stub's command line.

use crate::run_log::Said;
use crate::standing_orders::Ports;

/// The stub's arguments: the instance's ports (the user's decision of 2026-11-08, the form the old
/// Mosaic booted with: `docs/evidence/conan-ports-2026-11-01.md` §2), then `-MaxPlayers=` when the
/// install's settings name it (`conan-config.md`, A7 openings of 2026-11-19 and 2026-11-22: as
/// Funcom's launcher passes it, `conan-essentials-2026-11-19.md` row 6). No `-log`: the vendor
/// never passes it, and both programs are GUI programs (`CLAUDE.md` §9). No map yet: the server's
/// own default applies (the Map dropdown is deferred).
pub fn arguments(ports: Ports, max_players: Option<u32>) -> Vec<String> {
    let mut arguments = vec![format!("-Port={}", ports.game), format!("-QueryPort={}", ports.query)];
    if let Some(players) = max_players {
        arguments.push(format!("-MaxPlayers={players}"));
    }
    arguments
}

/// Whether the ports the run's log announced are the ones it was asked to bind. *Verify*
/// (lifecycle amendment of 2026-11-01, item 1): until a boot with other ports is observed, a
/// server that ignores the switches is a possibility this reports, never assumes away.
pub fn as_asked(asked: Ports, said: Option<Said>) -> bool {
    said.is_some_and(|said| said.game_port == Some(asked.game) && said.query_port == Some(asked.query))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASKED: Ports = Ports { game: 7787, query: 27025 };

    fn said(game: Option<u16>, query: Option<u16>) -> Option<Said> {
        Some(Said { game_port: game, query_port: query, ..Said::default() })
    }

    #[test]
    fn the_stub_is_told_its_ports_and_max_players_only_when_set() {
        assert_eq!(arguments(ASKED, None), ["-Port=7787", "-QueryPort=27025"]);
        assert_eq!(arguments(ASKED, Some(40)), ["-Port=7787", "-QueryPort=27025", "-MaxPlayers=40"]);
    }

    #[test]
    fn ports_are_as_asked_only_when_both_were_announced_as_asked() {
        assert!(as_asked(ASKED, said(Some(7787), Some(27025))));
        assert!(!as_asked(ASKED, said(Some(7777), Some(27025))), "the default game port instead");
        assert!(!as_asked(ASKED, said(Some(7787), Some(27015))), "the default query port instead");
        assert!(!as_asked(ASKED, said(Some(7787), None)), "not yet announced is not as asked");
        assert!(!as_asked(ASKED, None), "no log: nothing was announced");
    }
}
