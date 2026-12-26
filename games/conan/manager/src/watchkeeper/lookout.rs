//! The lookout: what the watch sees of a running server for the Server and Metrics panels, and
//! how long it has been Stalled
//! (`conan-dev-workflow.md`, A5 decisions of 2026-11-19; evidence
//! `docs/evidence/conan-server-stats-2026-11-19.md`). The server's own reports come from its log;
//! memory and CPU from the Overwatch's own look at the process; who is on from the server query.
//! How often each is looked at is a looking clock only (`CLAUDE.md` §2): nothing here triggers a
//! transition. Player names are shown, never journaled or logged (`CLAUDE.md` §8).

use std::time::{Duration, Instant};

use mosaic_core::conduit::Error as WireError;
use serde_json::json;

use super::Watchkeeper;
use crate::calendar::Ticks;
use crate::protocol::{BuildFacts, IoFacts, MetricsFacts, ModsFacts, Passwords, PlayerFacts, PortFacts, ReachFacts, ReportFacts, StallFacts, StatusFacts};
use crate::reckoning::Verdict;

/// How often the server is asked who is on, and the machine's addresses and the mod list re-read.
const ASK_EVERY: Duration = Duration::from_secs(15);
const TICKS_PER_SECOND: u64 = 10_000_000;

/// The lookout's memory between looks.
#[derive(Default)]
pub(super) struct Lookout {
    /// The last CPU time read (100 ns units) and when, for the next look's percentage.
    cpu: Option<(u64, Ticks)>,
    cpu_core_percent: Option<f64>,
    /// The machine's last CPU times, for the next look's load.
    machine: Option<crate::os::load::SystemTimes>,
    machine_load_percent: Option<f64>,
    /// The last answer to the server query, and when it was asked: for the run it was asked of.
    roll: Option<(u32, Ticks, std::result::Result<Vec<PlayerFacts>, String>)>,
    /// The machine's addresses and the mod list, and when they were read.
    reach: Option<(Ticks, ReachFacts)>,
    /// The stall under way: when it began, on the monotonic clock and for display, and whether
    /// its question has been journaled.
    stall: Option<Stall>,
}

struct Stall {
    began: Instant,
    since: Ticks,
    asked: bool,
}

impl Watchkeeper {
    /// How many players the server query last answered for the watched run, if it answered at or
    /// after `since`: an older answer, a failed one or another run's says nothing.
    pub(super) fn players_since(&self, since: Ticks) -> Option<usize> {
        let pid = self.watched.as_ref()?.run.pid;
        match &self.lookout.roll {
            Some((asked_of, at, Ok(aboard))) if *asked_of == pid && at.0 >= since.0 => Some(aboard.len()),
            _ => None,
        }
    }

    /// The stall question (`conan-lifecycle.md`, amendment of 2026-11-21, item 4): the managed run
    /// Stalled without a break for the install's `stall_ask_minutes` makes the window ask whether
    /// to scuttle. A settings file that can't be read asks at once, and says why: never the
    /// default. Asking is journaled once per stall; nothing here acts.
    pub(super) fn stall_facts(&mut self) -> Option<StallFacts> {
        if !matches!(self.verdict, Verdict::Stalled(_)) || self.watched.is_none() {
            self.lookout.stall = None;
            return None;
        }
        let stall = self.lookout.stall.get_or_insert_with(|| Stall { began: Instant::now(), since: Ticks::now(), asked: false });
        let (ask_after_minutes, problem) = match crate::standing_orders::read(&self.quarters) {
            Ok(orders) => (Some(orders.stall_ask_minutes), None),
            Err(error) => (None, Some(error.message().to_string())),
        };
        let ask = asks(stall.began.elapsed(), ask_after_minutes);
        let facts = StallFacts { since: stall.since.to_string(), ask_after_minutes, problem, ask };
        let first_ask = ask && !stall.asked;
        stall.asked |= ask;
        if first_ask {
            let pid = self.watched.as_ref().map(|watched| watched.run.pid);
            self.record("stall_question", json!({"pid": pid, "since": facts.since, "after_minutes": ask_after_minutes, "problem": facts.problem}));
        }
        Some(facts)
    }

    /// The managed run's report, as its log has it.
    pub(super) fn report_facts(&self) -> Option<ReportFacts> {
        let tail = self.tail.as_ref()?;
        let startup = tail.startup()?;
        Some(ReportFacts {
            name: startup.name.clone(),
            map: startup.map.clone(),
            max_players: startup.max_players,
            status: tail.status().map(|status| StatusFacts {
                at: status.at.clone(),
                uptime_seconds: status.uptime_seconds,
                players: status.players,
                fps_min: status.fps_min,
                fps_avg: status.fps_avg,
                fps_max: status.fps_max,
            }),
        })
    }

    /// The managed run's live readings: its memory and CPU at this look, and who is on, asked
    /// every `ASK_EVERY` while it's Running and its query port is known.
    pub(super) fn metrics_facts(&mut self) -> Option<MetricsFacts> {
        let Some(watched) = &self.watched else {
            self.lookout = Lookout { reach: self.lookout.reach.take(), ..Lookout::default() };
            return None;
        };
        let pid = watched.run.pid;
        let memory = watched.process.memory().ok();
        let now = Ticks::now();
        if let Ok(times) = watched.process.times() {
            let used = times.kernel + times.user;
            if let Some((before, at)) = self.lookout.cpu {
                let wall = now.0.saturating_sub(at.0);
                // A look within half a second of the last says too little to measure.
                if wall >= TICKS_PER_SECOND / 2 {
                    self.lookout.cpu_core_percent = Some(used.saturating_sub(before) as f64 * 100.0 / wall as f64);
                    self.lookout.cpu = Some((used, now));
                }
            } else {
                self.lookout.cpu = Some((used, now));
            }
        }
        let query_port = self.said.and_then(|said| said.query_port);
        let due = self.lookout.roll.as_ref().is_none_or(|(asked_of, at, _)| *asked_of != pid || now.0.saturating_sub(at.0) >= ASK_EVERY.as_secs() * TICKS_PER_SECOND);
        if matches!(self.verdict.beneath(), Verdict::Running)
            && let (Some(port), true) = (query_port, due)
        {
            let answer = crate::roll_call::ask(port)
                .map(|aboard| aboard.into_iter().map(|player| PlayerFacts { name: player.name, seconds: f64::from(player.seconds) }).collect())
                .map_err(|error| error.message().to_string());
            self.lookout.roll = Some((pid, now, answer));
        }
        let roll = self.lookout.roll.as_ref().filter(|(asked_of, _, _)| *asked_of == pid);
        if let Ok(times) = crate::os::load::system_times() {
            match self.lookout.machine {
                Some(before) => {
                    if let Some(busy) = crate::os::load::busy_percent(before, times) {
                        self.lookout.machine_load_percent = Some(busy);
                        self.lookout.machine = Some(times);
                    }
                }
                None => self.lookout.machine = Some(times),
            }
        }
        let io = watched.process.io().ok().map(|io| IoFacts {
            read_ops: io.read_ops,
            read_bytes: io.read_bytes,
            write_ops: io.write_ops,
            write_bytes: io.write_bytes,
            other_ops: io.other_ops,
            other_bytes: io.other_bytes,
        });
        Some(MetricsFacts {
            io,
            machine_load_percent: self.lookout.machine_load_percent,
            working_set: memory.map(|memory| memory.working_set),
            peak_working_set: memory.map(|memory| memory.peaks.working_set),
            cpu_core_percent: self.lookout.cpu_core_percent,
            players: roll.and_then(|(_, _, answer)| answer.as_ref().ok().cloned()),
            players_problem: roll.and_then(|(_, _, answer)| answer.as_ref().err().cloned()),
            players_at: roll.map(|(_, at, _)| at.to_string()),
        })
    }

    /// How players reach the server and the mods it runs. The addresses are re-read every
    /// `ASK_EVERY`; the mods are the snapshot's own mod list (`outfitting`), summed up.
    pub(super) fn reach_facts(&mut self, mod_list: &super::outfitting::ModLines) -> ReachFacts {
        let now = Ticks::now();
        let fresh = self.lookout.reach.as_ref().is_some_and(|(at, _)| now.0.saturating_sub(at.0) < ASK_EVERY.as_secs() * TICKS_PER_SECOND);
        if !fresh {
            let (local_addresses, local_problem) = match crate::os::adapters::local_ipv4() {
                Ok(found) => (found.iter().map(ToString::to_string).collect(), None),
                Err(error) => (Vec::new(), Some(error.message().to_string())),
            };
            self.lookout.reach = Some((now, ReachFacts { local_addresses, local_problem, ..ReachFacts::unread() }));
        }
        let Some((_, kept)) = &self.lookout.reach else { return ReachFacts::unread() };
        let mut reach = kept.clone();
        let set = crate::standing_orders::read(&self.quarters).ok().map(|orders| PortFacts { game: orders.ports.game, query: orders.ports.query });
        let (announced_game, announced_query) = self.said.map_or((None, None), |said| (said.game_port, said.query_port));
        reach.game_port = announced_game.or(set.map(|ports| ports.game));
        reach.ports_differ = set.is_some_and(|ports| announced_game.is_some_and(|game| game != ports.game) || announced_query.is_some_and(|query| query != ports.query));
        reach.settings_ports = set;
        let counted = |length: usize| u32::try_from(length).unwrap_or(u32::MAX);
        let mounted = self.tail.as_ref().filter(|_| self.watched.is_some()).map(|tail| counted(tail.mounted().len()));
        reach.mods = match &mod_list.file {
            Ok((_, lines)) => ModsFacts {
                listed: Some(counted(lines.len())),
                mounted,
                not_mounted: counted(lines.iter().filter(|line| line.mounted == Some(false)).count()),
                problem: None,
            },
            Err(error) => ModsFacts { listed: None, mounted, not_mounted: 0, problem: Some(error.message.clone()) },
        };
        reach
    }

    /// The build installed, as Steam's manifest says, and the branch Mosaic keeps it on. Read at
    /// every look: one small file, and an update may land between looks.
    pub(super) fn build_facts(&self) -> BuildFacts {
        let (installed, problem) = match crate::papers::server(&self.install) {
            Ok(build) => (build, None),
            Err(error) => (None, Some(error.message().to_string())),
        };
        let branch = crate::standing_orders::read(&self.quarters).ok().map(|orders| orders.branch);
        let installed_branch = installed.as_ref().and_then(|build| build.branch.clone());
        let branch_differs = matches!((&installed_branch, branch), (Some(from), Some(kept)) if from != kept.steam_name());
        let last = self.last_check();
        let latest = last.and_then(|checked| checked.survey.server_latest.as_ref().ok().cloned());
        let update_found = last.is_some_and(|checked| self.update_waiting(&checked.survey).is_some());
        let installed = installed.map(|build| build.build);
        BuildFacts {
            installed,
            installed_branch,
            branch,
            branch_differs,
            problem,
            latest,
            checked_at: last.map(|checked| checked.at.to_string()),
            check_problem: last.and_then(|checked| match (&checked.survey.server_latest, &checked.survey.workshop) {
                (Err(why), _) => Some(why.clone()),
                (_, Err(why)) => Some(format!("Workshop: {why}")),
                _ => None,
            }),
            checking_try: self.checking_try(),
            update_found,
        }
    }

    /// Which file the Logs screen reads for a source (`logbook`), and whether what writes it runs:
    /// the watched run's bound log, or `ConanSandbox.log` (the last run's) while none runs; and
    /// the install's SteamCMD's own console log.
    pub(super) fn log_path(&self, source: crate::protocol::LogSource) -> (std::path::PathBuf, bool) {
        match source {
            crate::protocol::LogSource::Server
            | crate::protocol::LogSource::Errors
            | crate::protocol::LogSource::Players
            | crate::protocol::LogSource::Chat
            | crate::protocol::LogSource::Mods => match (&self.tail, &self.watched) {
                (Some(tail), Some(_)) => (tail.path().to_path_buf(), true),
                _ => (self.install.logs().join("ConanSandbox.log"), false),
            },
            crate::protocol::LogSource::Journal => (self.quarters.path(&format!("{}.{}", crate::journal::STEM, crate::journal::EXT)), true),
            crate::protocol::LogSource::Steamcmd => {
                let program = crate::steamcmd::program(&self.quarters);
                let folder = program.parent().map_or_else(|| self.quarters.path("steamcmd"), std::path::Path::to_path_buf);
                let fetching = matches!(&self.ledger, crate::ledger::Read::Fine(ledger) if ledger.fetch.is_some());
                (folder.join("logs").join("console_log.txt"), self.check_running() || fetching || self.updating())
            }
        }
    }

    /// The join, admin and RCON passwords, read from the server's settings when asked.
    pub(super) fn passwords(&mut self) -> std::result::Result<Passwords, WireError> {
        let read = |key| crate::charter::read(&self.install, key).map_err(|error| error.wire().clone());
        Ok(Passwords { join: read(crate::charter::JOIN_PASSWORD)?, admin: read(crate::charter::ADMIN_PASSWORD)?, rcon: read(crate::charter::RCON_PASSWORD)? })
    }

}


/// Whether a stall held this long brings the question: at the install's minutes, or at once when
/// they can't be read (`None`).
fn asks(stalled_for: Duration, after_minutes: Option<u32>) -> bool {
    after_minutes.is_none_or(|minutes| stalled_for >= Duration::from_secs(u64::from(minutes) * 60))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stall_asks_at_its_minutes_and_at_once_when_they_cant_be_read() {
        let minute = Duration::from_secs(60);
        assert!(!asks(Duration::ZERO, Some(15)));
        assert!(!asks(minute * 15 - Duration::from_secs(1), Some(15)), "never before its minutes");
        assert!(asks(minute * 15, Some(15)));
        assert!(asks(minute, Some(1)));
        assert!(asks(Duration::ZERO, None), "unreadable settings ask at once");
    }
}
