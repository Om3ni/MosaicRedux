//! The reveille: what a server is told when it's woken (`conan-lifecycle.md` §3 step 2 and its
//! amendment of 2026-11-08), and whether it did as it was told. The one place that decides
//! the stub's command line.

use crate::run_log::Said;
use crate::standing_orders::Ports;

/// The stub's arguments: the instance's ports, and nothing else (the user's decision of
/// 2026-11-08, the form the old Mosaic booted with: `docs/evidence/conan-ports-2026-11-01.md`
/// §2). No `-log`: the vendor never passes it, and both programs are GUI programs
/// (`CLAUDE.md` §9). No map and no `-MaxPlayers`: the server's own settings apply, as they did
/// under the old Mosaic.
pub fn arguments(ports: Ports) -> Vec<String> {
    vec![format!("-Port={}", ports.game), format!("-QueryPort={}", ports.query)]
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
    fn the_stub_is_told_its_ports_and_nothing_else() {
        assert_eq!(arguments(ASKED), ["-Port=7787", "-QueryPort=27025"]);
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
