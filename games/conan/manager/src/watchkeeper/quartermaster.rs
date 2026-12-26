//! The quartermaster: the update check (`conan-automation.md`, A4.2 opening and the amendment of
//! 2026-11-20). It asks the install's own SteamCMD, fetched from Valve the first time and run
//! only when it's Valve's, for the latest build of the branch the install is kept on, and
//! compares it with the build Steam's manifest says is installed; and asks Steam's Workshop for
//! the current content of every Workshop line in `modlist.txt` (A4.2c's contract, item 3). The
//! same check serves a start's update stage (`refitting`). The check runs on its own
//! thread, so the watch never waits on Steam; the watch reads what it says at each look. One
//! SteamCMD at a time: a check asked for while one runs joins it. It never downloads an update.

use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

use mosaic_core::conduit::Error as WireError;
use serde_json::json;

use super::Watchkeeper;
use crate::calendar::Ticks;
use crate::protocol::UpdateCheckRequested;
use crate::refit::Survey;
use crate::steamcmd::{self, Checking};

/// What the check's thread tells the watch.
enum Word {
    Fetched(steamcmd::Fetched),
    Step(Checking),
    Done(Survey),
}

/// The check under way, if any, and the last one's outcome.
#[derive(Default)]
pub(super) struct Quartermaster {
    running: Option<Running>,
    last: Option<Checked>,
}

struct Running {
    words: Receiver<Word>,
    /// The try under way (from 1), once one has begun.
    try_number: Option<u32>,
}

/// An update a check found waiting: the build and the Workshop contents it would bring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Waiting {
    pub server: Option<String>,
    pub expected: Vec<(String, String)>,
}

/// A finished check: when, and what it found.
pub(super) struct Checked {
    pub at: Ticks,
    pub survey: Survey,
}

impl Watchkeeper {
    /// Starts a check, or joins the one running (amendment of 2026-11-20, item 3).
    pub(super) fn check_updates(&mut self) -> std::result::Result<UpdateCheckRequested, WireError> {
        if self.quartermaster.running.is_some() {
            return Ok(UpdateCheckRequested { joined: true });
        }
        // One SteamCMD at a time (amendment of 2026-11-20, item 3): a start's update on record,
        // its SteamCMD perhaps still running from before an Overwatch restart, comes first.
        if self.update_on_record() || self.steamcmd_running() {
            return Err(WireError::new(crate::protocol::code::STEAMCMD_BUSY, "SteamCMD is updating this install; check again once it's done"));
        }
        let branch = crate::standing_orders::read(&self.quarters).map_err(|error| error.wire().clone())?.branch;
        let (tell, words) = channel();
        let quarters = self.quarters.clone();
        // The Workshop lines as the file holds them now; a list that can't be read fails the
        // Workshop half, never reads as no mods.
        // Then the items the Local lines' paks name, for their pictures only (step A4.4 opening,
        // item 3): `refit::decide` plans downloads for the Workshop lines alone.
        let packed = self.packed_workshop_ids();
        let lines = workshop_wanted(&self.install, &self.quarters).map(|mut ids| {
            for id in packed {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            ids
        });
        std::thread::Builder::new()
            .name("update-check".into())
            .spawn(move || {
                let server_latest = server_latest(&quarters, branch, &tell);
                let workshop = lines.and_then(|ids| crate::workshop::published(&ids).map_err(|error| error.message().to_string()));
                let _ = tell.send(Word::Done(Survey { server_latest, workshop }));
            })
            .map_err(|error| WireError::new(crate::protocol::code::WATCHKEEPER_UNAVAILABLE, format!("The update check couldn't start: {error}")))?;
        self.quartermaster.running = Some(Running { words, try_number: None });
        self.record("update_check_started", json!({"branch": branch.steam_name()}));
        Ok(UpdateCheckRequested { joined: false })
    }

    /// At each look: what the check's thread has said since, journaled, and its end taken.
    pub(super) fn hear_check(&mut self) {
        loop {
            let Some(running) = &mut self.quartermaster.running else { return };
            let word = match running.words.try_recv() {
                Ok(word) => word,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    let lost = "the update check stopped without an answer".to_string();
                    Word::Done(Survey { server_latest: Err(lost.clone()), workshop: Err(lost) })
                }
            };
            match word {
                Word::Fetched(fetched) => self.record("steamcmd_fetched", json!({"bytes": fetched.zip_bytes, "sha1": fetched.zip_sha1})),
                Word::Step(Checking::Try(number, given)) => {
                    running.try_number = u32::try_from(number).ok();
                    self.record("update_check_try", json!({"try": number, "seconds": given.as_secs()}));
                }
                Word::Step(Checking::Unanswered(number)) => self.record("update_check_unanswered", json!({"try": number})),
                Word::Done(survey) => {
                    self.quartermaster.running = None;
                    let installed = crate::papers::server(&self.install).ok().flatten().map(|build| build.build);
                    match (&survey.server_latest, &survey.workshop) {
                        (Ok(build), Ok(items)) => self.record(
                            "update_check_done",
                            json!({"installed": installed, "latest": build, "found": installed.as_deref() != Some(build.as_str()), "workshop_items": items.len()}),
                        ),
                        (server, workshop) => self.record("update_check_failed", json!({"server": server.as_ref().err(), "workshop": workshop.as_ref().err()})),
                    }
                    self.quartermaster.last = Some(Checked { at: Ticks::now(), survey });
                    return;
                }
            }
        }
    }

    /// The try under way, when a check runs.
    pub(super) fn checking_try(&self) -> Option<u32> {
        self.quartermaster.running.as_ref().map(|running| running.try_number.unwrap_or(0))
    }

    pub(super) fn last_check(&self) -> Option<&Checked> {
        self.quartermaster.last.as_ref()
    }

    /// What a check found that a start's update stage would download, as that stage finds it: a
    /// newer build, or a Workshop line whose content differs or is missing (`refit::decide`). The
    /// build and the contents wanted name it, so the schedule can tell a new find from one an
    /// Abort already set aside (`conan-automation.md` §1). None: nothing, or the check failed.
    pub(super) fn update_waiting(&self, survey: &Survey) -> Option<Waiting> {
        let installed = crate::papers::server(&self.install).ok().flatten();
        let lines = workshop_wanted(&self.install, &self.quarters).unwrap_or_default();
        let items = crate::papers::workshop(&self.install).unwrap_or_default();
        match crate::refit::decide(installed.as_ref(), &lines, &items, survey, self.unbuilt()) {
            crate::refit::Decision::Run(plan) if plan.found => Some(Waiting { server: plan.server, expected: plan.expected }),
            _ => None,
        }
    }

    /// Whether a check runs now.
    pub(super) fn check_running(&self) -> bool {
        self.quartermaster.running.is_some()
    }
}

/// The Workshop items a start downloads: `modlist.txt`'s lines, then the mods added while they
/// couldn't be downloaded (`docket::workshop_adds`), each once. The update check asks Steam about
/// exactly these, so a waiting mod is never reported as one Steam doesn't have.
pub(super) fn workshop_wanted(install: &crate::install::Install, quarters: &crate::quarters::Quarters) -> std::result::Result<Vec<String>, String> {
    let lines = workshop_lines(install)?;
    let waiting = crate::docket::workshop_adds(quarters).map_err(|error| error.message().to_string())?;
    Ok(with_waiting(lines, waiting))
}

fn with_waiting(mut ids: Vec<String>, waiting: Vec<String>) -> Vec<String> {
    for id in waiting {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

/// The Workshop ids of `modlist.txt`'s lines, in order.
pub(super) fn workshop_lines(install: &crate::install::Install) -> std::result::Result<Vec<String>, String> {
    let listing = crate::modlist::listing(install).map_err(|error| error.message().to_string())?;
    let ids = listing.entries.iter().filter_map(|entry| match crate::modlist::kind(&entry.path) {
        crate::modlist::Kind::Workshop(id) => Some(id),
        crate::modlist::Kind::Local => None,
    });
    Ok(ids.collect())
}

/// The server half, on the check's thread: SteamCMD ready (fetched if it isn't there), then its
/// app info read in up to three tries, then the branch's latest build.
fn server_latest(quarters: &crate::quarters::Quarters, branch: crate::standing_orders::Branch, tell: &Sender<Word>) -> std::result::Result<String, String> {
    let program = match steamcmd::ready(quarters) {
        Ok(program) => Ok(program),
        Err(error) if error.code() == crate::error::Code::SteamcmdMissing => steamcmd::fetch(quarters).map(|fetched| {
            let program = fetched.program.clone();
            let _ = tell.send(Word::Fetched(fetched));
            program
        }),
        Err(error) => Err(error),
    };
    let (steps, heard) = channel();
    let latest = program.and_then(|program| {
        let relay = tell.clone();
        let forward = std::thread::spawn(move || {
            for step in heard {
                let _ = relay.send(Word::Step(step));
            }
        });
        let output = steamcmd::app_info(&program, &steps);
        drop(steps);
        let _ = forward.join();
        output.and_then(|output| steamcmd::latest_build(&output, branch))
    });
    latest.map_err(|error| error.message().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mod_added_while_it_couldn_t_download_is_asked_about_after_the_list_once() {
        let ids = |list: &[&str]| list.iter().map(|id| (*id).to_string()).collect::<Vec<_>>();
        // 2026-12-23: 29 waiting mods were left out of the check, so the start warned "Steam has
        // no Workshop item" for each and downloaded none of them.
        assert_eq!(with_waiting(ids(&["1", "2"]), ids(&["3", "2", "4"])), ids(&["1", "2", "3", "4"]));
        assert_eq!(with_waiting(ids(&[]), ids(&["3"])), ids(&["3"]));
    }
}
