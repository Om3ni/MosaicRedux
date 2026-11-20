//! The quartermaster: the update check (`conan-automation.md`, A4.2 opening and the amendment of
//! 2026-11-20). It asks the install's own SteamCMD, fetched from Valve the first time and run
//! only when it's Valve's, for the latest build of the branch the install is kept on, and
//! compares it with the build Steam's manifest says is installed. The check runs on its own
//! thread, so the watch never waits on Steam; the watch reads what it says at each look. One
//! SteamCMD at a time: a check asked for while one runs joins it. It never downloads an update.

use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

use mosaic_core::conduit::Error as WireError;
use serde_json::json;

use super::Watchkeeper;
use crate::calendar::Ticks;
use crate::protocol::UpdateCheckRequested;
use crate::steamcmd::{self, Checking};

/// What the check's thread tells the watch.
enum Word {
    Fetched(steamcmd::Fetched),
    Step(Checking),
    Done(std::result::Result<String, String>),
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

/// A finished check: when, and the latest build or why it failed.
pub(super) struct Checked {
    pub at: Ticks,
    pub latest: std::result::Result<String, String>,
}

impl Watchkeeper {
    /// Starts a check, or joins the one running (amendment of 2026-11-20, item 3).
    pub(super) fn check_updates(&mut self) -> std::result::Result<UpdateCheckRequested, WireError> {
        if self.quartermaster.running.is_some() {
            return Ok(UpdateCheckRequested { joined: true });
        }
        let branch = crate::standing_orders::read(&self.quarters).map_err(|error| error.wire().clone())?.branch;
        let (tell, words) = channel();
        let quarters = self.quarters.clone();
        std::thread::Builder::new()
            .name("update-check".into())
            .spawn(move || check(&quarters, branch, &tell))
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
                Err(TryRecvError::Disconnected) => Word::Done(Err("the update check stopped without an answer".into())),
            };
            match word {
                Word::Fetched(fetched) => self.record("steamcmd_fetched", json!({"bytes": fetched.zip_bytes, "sha1": fetched.zip_sha1})),
                Word::Step(Checking::Try(number, given)) => {
                    running.try_number = u32::try_from(number).ok();
                    self.record("update_check_try", json!({"try": number, "seconds": given.as_secs()}));
                }
                Word::Step(Checking::Unanswered(number)) => self.record("update_check_unanswered", json!({"try": number})),
                Word::Done(latest) => {
                    self.quartermaster.running = None;
                    let installed = crate::papers::server(&self.install).ok().flatten().map(|build| build.build);
                    match &latest {
                        Ok(build) => self.record("update_check_done", json!({"installed": installed, "latest": build, "found": installed.as_deref() != Some(build.as_str())})),
                        Err(problem) => self.record("update_check_failed", json!({"problem": problem})),
                    }
                    self.quartermaster.last = Some(Checked { at: Ticks::now(), latest });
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
}

/// The check itself, on its own thread: SteamCMD ready (fetched if it isn't there), then its
/// app info read in up to three tries, then the branch's latest build.
fn check(quarters: &crate::quarters::Quarters, branch: crate::standing_orders::Branch, tell: &Sender<Word>) {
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
    let _ = tell.send(Word::Done(latest.map_err(|error| error.message().to_string())));
}
