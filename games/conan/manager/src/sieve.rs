//! The sieve: the Logs screen's filtered views of the server's own log, as Funcom's launcher
//! shows its log split into Errors, Players, Chat and Mods (the user's screenshots, 2026-12-23).
//! Each view keeps the lines the evidence names (`docs/evidence/conan-log-views-2026-12-23.md`),
//! from the start of the run's log, so a view holds the whole run, not its last 160 KB.
//!
//! A view is read in pieces like the console (`logbook`), and each piece fits one conduit message:
//! the file is read on in small steps until enough lines are kept, a megabyte has been looked at,
//! or the file ends. The window asks again while there's more.

use std::path::Path;

use crate::error::Result;
use crate::logbook::{self, Piece, Place, Reach};

/// A view of the server log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// Lines logged at the `Error` or `Fatal` verbosity (§5).
    Errors,
    /// Players joining and leaving (§1).
    Players,
    /// The game's own chat window (§2). ToT Chat isn't in the log (§3): `scuttlebutt` reads it.
    Chat,
    /// Mods being mounted and checked: `LogModManager`, `LogModController`, and the mounted paks (§5).
    Mods,
}

/// The file is read this much at a step, from the start.
const STEP: Reach = Reach { back: u64::MAX, piece: 16 * 1024 };
/// Steps stop once this much is kept: with one more step, a piece stays under 20 KB, which fits a
/// conduit message even with every byte escaped.
const ENOUGH: usize = 4 * 1024;
/// Steps stop once this much of the file has been looked at, so one ask stays short.
const LOOK: u64 = 1024 * 1024;

/// The next piece of `view` from `path` after `from`; None when there's no such file (yet).
pub fn read(path: &Path, from: Option<&Place>, view: View) -> Result<Option<Piece>> {
    let Some(first) = logbook::read_with(path, from, STEP)? else { return Ok(None) };
    let mut start = from.map_or(0, |place| place.offset);
    if first.restarted {
        start = 0;
    }
    let mut kept = keep(&first.text, view);
    let mut piece = Piece { text: String::new(), ..first };
    while piece.more && kept.len() <= ENOUGH && piece.place.offset.saturating_sub(start) < LOOK {
        let Some(next) = logbook::read_with(path, Some(&piece.place), STEP)? else { break };
        if next.restarted {
            // The file was made anew between two steps: start this piece over from the new one.
            kept = keep(&next.text, view);
            start = 0;
            piece = Piece { text: String::new(), restarted: true, ..next };
            continue;
        }
        kept.push_str(&keep(&next.text, view));
        piece = Piece { text: String::new(), restarted: piece.restarted, ..next };
    }
    piece.text = kept;
    Ok(Some(piece))
}

/// The lines of `text` that `view` keeps, each with its newline.
fn keep(text: &str, view: View) -> String {
    text.split_inclusive('\n').filter(|line| keeps(view, line)).collect()
}

/// Whether `view` keeps `line`.
pub fn keeps(view: View, line: &str) -> bool {
    let said = unstamped(line);
    match view {
        View::Errors => {
            let Some((category, rest)) = said.split_once(": ") else { return false };
            is_category(category) && (rest.starts_with("Error:") || rest.starts_with("Fatal:"))
        }
        View::Players => said.starts_with("LogNet: Join succeeded: ") || said.starts_with("LogNet: Player disconnected: "),
        View::Chat => said.starts_with("ChatWindow: "),
        View::Mods => {
            said.starts_with("LogModManager: ") || said.starts_with("LogModController: ") || said.starts_with("LogPakFile: Display: Mounted ")
        }
    }
}

/// A line without the server's `[time][frame]` stamp; a line without one, whole.
fn unstamped(line: &str) -> &str {
    let Some(after_time) = line.strip_prefix('[').and_then(|rest| rest.split_once("][")).map(|(_, rest)| rest) else { return line };
    after_time.split_once(']').map_or(line, |(_, said)| said)
}

/// A log category: one word of letters, digits and underscores.
fn is_category(word: &str) -> bool {
    !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logbook::tests::scratch;

    // The evidence's lines (§1, §2, §5), names and ids masked.
    const JOIN: &str = "[2026.12.23-11.04.23:539][179]LogNet: Join succeeded: Someone#36280\n";
    const LEAVE: &str = "[2026.12.23-11.12.41:041][103]LogNet: Player disconnected: Someone#36280\n";
    const LOGIN: &str = "[2026.12.23-11.04.19:399][ 59]LogNet: Login request: userId: STEAM:0 platform: Fls\n";
    const CHAT: &str = "[2026.12.23-11.11.07:499][295]ChatWindow: Character Someone (uid 176, player 0) said: asdffsda\n";
    const ERROR: &str = "[2026.12.23-11.10.30:924][196]SpawnTable: Error: Data: USpawnTableLibrary::SpawnNPCFromWeightedTable - could not find weighted table with id: Aesir_Crafters\n";
    const WARNING: &str = "[2026.12.23-10.43.47:980][173]LogDataTable: Warning: UDataTable::FindRow : 'AIDataTable' requested row 'WarTestShortLeash' not in DataTable\n";
    const LOAD_ERRORS: &str = "[2026.12.23-10.55.05:160][  0]LoadErrors: While trying to load package None, a dependent package None (2BFF6F996A7324AD) was not available.\n";
    const MOUNTED: &str = "[2026.12.23-10.42.20:100][  0]LogPakFile: Display: Mounted Pak file 'C:/x/3775395478/Mod.pak', mount point: '../../../'\n";
    const MANAGER: &str = "[2026.12.23-10.42.37:290][  0]LogModManager: AddActiveModControllerClass: /Game/Mods/RoleplayRedux/Dice/RP_MC_Dice.RP_MC_Dice_C\n";
    const CONTROLLER_ERROR: &str = "[2026.12.23-10.42.37:300][  0]LogModController: Error: something failed\n";
    const STATS: &str = "[2026.12.23-10.44.14:801][955]LogServerStats: Status report. Uptime=60 Players=0\n";

    #[test]
    fn each_view_keeps_the_lines_the_evidence_names() {
        let all = [JOIN, LEAVE, LOGIN, CHAT, ERROR, WARNING, LOAD_ERRORS, MOUNTED, MANAGER, CONTROLLER_ERROR, STATS];
        let kept = |view| all.iter().filter(|line| keeps(view, line)).copied().collect::<Vec<_>>();
        assert_eq!(kept(View::Players), [JOIN, LEAVE], "joins and leaves, not the login request before a join");
        assert_eq!(kept(View::Chat), [CHAT]);
        assert_eq!(kept(View::Errors), [ERROR, CONTROLLER_ERROR], "the Error verbosity; not a warning, not the LoadErrors category");
        assert_eq!(kept(View::Mods), [MOUNTED, MANAGER, CONTROLLER_ERROR]);
    }

    #[test]
    fn text_that_only_looks_like_a_match_is_not_kept() {
        assert!(!keeps(View::Chat, "[2026.12.23-11.11.07:499][295]LogNet: ChatWindow: Character x said: y\n"), "ChatWindow is the category, not text inside a line");
        assert!(!keeps(View::Errors, "[2026.12.23-11.11.07:499][295]ChatWindow: Character x (uid 1, player 0) said: Error: oops\n"), "a player typing Error: isn't an error");
        assert!(keeps(View::Players, "LogNet: Join succeeded: Someone#1\n"), "a line without a stamp is read whole");
    }

    #[test]
    fn a_view_reads_the_whole_log_from_its_start_in_pieces_that_fit_a_message() {
        let path = scratch("sieve-whole");
        let mut text = String::new();
        text.push_str(JOIN);
        for round in 0..3000 {
            text.push_str(STATS);
            if round % 3 == 0 {
                text.push_str(ERROR);
            }
        }
        text.push_str(LEAVE);
        std::fs::write(&path, &text).expect("write");

        let players = read(&path, None, View::Players).expect("read").expect("piece");
        let mut shown = players.text.clone();
        let mut place = players.place;
        let mut more = players.more;
        while more {
            let next = read(&path, Some(&place), View::Players).expect("read").expect("piece");
            shown.push_str(&next.text);
            (place, more) = (next.place, next.more);
        }
        assert_eq!(shown, format!("{JOIN}{LEAVE}"), "the first line of the file is in the view, a megabyte back or not");

        let mut errors = 0;
        let mut from: Option<Place> = None;
        loop {
            let piece = read(&path, from.as_ref(), View::Errors).expect("read").expect("piece");
            assert!(piece.text.len() < 20 * 1024, "{}", piece.text.len());
            errors += piece.text.lines().count();
            if !piece.more {
                break;
            }
            from = Some(piece.place);
        }
        assert_eq!(errors, 1000);
        std::fs::remove_dir_all(path.parent().expect("dir")).expect("clean up");
    }

    #[test]
    fn no_file_is_no_piece() {
        let path = scratch("sieve-none");
        assert_eq!(read(&path, None, View::Chat).expect("read"), None);
        std::fs::remove_dir_all(path.parent().expect("dir")).expect("clean up");
    }
}
