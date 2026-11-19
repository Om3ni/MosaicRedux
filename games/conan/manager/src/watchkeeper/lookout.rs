//! The lookout: what the watch sees of a running server for the Server and Metrics panels
//! (`conan-dev-workflow.md`, A5 decisions of 2026-11-19; evidence
//! `docs/evidence/conan-server-stats-2026-11-19.md`). The server's own reports come from its log;
//! memory and CPU from the Overwatch's own look at the process; who is on from the server query.
//! How often each is looked at is a looking clock only (`CLAUDE.md` §2): nothing here triggers a
//! transition. Player names are shown, never journaled or logged (`CLAUDE.md` §8).

use std::time::Duration;

use mosaic_core::conduit::Error as WireError;

use super::Watchkeeper;
use crate::calendar::Ticks;
use crate::protocol::{MetricsFacts, ModsFacts, Passwords, PlayerFacts, PortFacts, ReachFacts, ReportFacts, StatusFacts};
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
    /// The last answer to the server query, and when it was asked: for the run it was asked of.
    roll: Option<(u32, Ticks, std::result::Result<Vec<PlayerFacts>, String>)>,
    /// The machine's addresses and the mod list, and when they were read.
    reach: Option<(Ticks, ReachFacts)>,
}

impl Watchkeeper {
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
        Some(MetricsFacts {
            working_set: memory.map(|memory| memory.working_set),
            peak_working_set: memory.map(|memory| memory.peaks.working_set),
            cpu_core_percent: self.lookout.cpu_core_percent,
            players: roll.and_then(|(_, _, answer)| answer.as_ref().ok().cloned()),
            players_problem: roll.and_then(|(_, _, answer)| answer.as_ref().err().cloned()),
            players_at: roll.map(|(_, at, _)| at.to_string()),
        })
    }

    /// How players reach the server and the mods it runs. The addresses and the mod list are
    /// re-read every `ASK_EVERY`; the mounted mods come from the run's log at every look.
    pub(super) fn reach_facts(&mut self) -> ReachFacts {
        let now = Ticks::now();
        let fresh = self.lookout.reach.as_ref().is_some_and(|(at, _)| now.0.saturating_sub(at.0) < ASK_EVERY.as_secs() * TICKS_PER_SECOND);
        if !fresh {
            let (local_addresses, local_problem) = match crate::os::adapters::local_ipv4() {
                Ok(found) => (found.iter().map(ToString::to_string).collect(), None),
                Err(error) => (Vec::new(), Some(error.message().to_string())),
            };
            let (listed, problem) = match crate::modlist::read(&self.install) {
                Ok(Some(entries)) => (Some(entries.iter().map(|entry| entry.path.display().to_string()).collect::<Vec<_>>()), None),
                Ok(None) => (Some(Vec::new()), None),
                Err(error) => (None, Some(error.message().to_string())),
            };
            let mods = ModsFacts { listed: listed.as_ref().map(|paths| paths.len() as u32), mounted: None, not_mounted: listed.unwrap_or_default(), problem };
            self.lookout.reach = Some((now, ReachFacts { local_addresses, local_problem, game_port: None, settings_ports: None, ports_differ: false, mods }));
        }
        let Some((_, kept)) = &self.lookout.reach else { return ReachFacts::unread() };
        let mut reach = kept.clone();
        let set = crate::standing_orders::read(&self.quarters).ok().map(|orders| PortFacts { game: orders.ports.game, query: orders.ports.query });
        let (announced_game, announced_query) = self.said.map_or((None, None), |said| (said.game_port, said.query_port));
        reach.game_port = announced_game.or(set.map(|ports| ports.game));
        reach.ports_differ = set.is_some_and(|ports| announced_game.is_some_and(|game| game != ports.game) || announced_query.is_some_and(|query| query != ports.query));
        reach.settings_ports = set;
        // `not_mounted` holds the listed paths until a running run's mounts are known.
        let listed = std::mem::take(&mut reach.mods.not_mounted);
        let mounted = self.tail.as_ref().filter(|_| self.watched.is_some()).map(|tail| tail.mounted().to_vec());
        if let Some(mounted) = &mounted
            && matches!(self.verdict.beneath(), Verdict::Running)
        {
            let loaded: Vec<String> = mounted.iter().map(|path| path.to_lowercase()).collect();
            reach.mods.not_mounted = listed.into_iter().filter(|path| !loaded.contains(&path.to_lowercase())).collect();
        }
        reach.mods.mounted = mounted;
        reach
    }

    /// The join and admin passwords, read from the server's settings when asked.
    pub(super) fn passwords(&mut self) -> std::result::Result<Passwords, WireError> {
        let read = |key| crate::charter::read(&self.install, key).map_err(|error| error.wire().clone());
        Ok(Passwords { join: read(crate::charter::JOIN_PASSWORD)?, admin: read(crate::charter::ADMIN_PASSWORD)? })
    }

}

