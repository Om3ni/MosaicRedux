//! The muster: the start preflight (`conan-lifecycle.md` §3 and its amendment of 2026-11-01).
//! Before a server is started, every fact that would doom the start or put a world at risk is
//! read, and each becomes a refusal or a warning, never something worked around. It changes
//! nothing. `gather` reads the machine; `judge` is the rule, pure, so it's tested without one.
//!
//! The world's check is the watchkeeper's to make, since it keeps the latest result
//! (`Watchkeeper::unclean_world`); it arrives here as a fact.

use mosaic_core::conduit::Error as WireError;

use crate::calendar::Ticks;
use crate::docket::{self, Docket};
use crate::census::{self, Role};
use crate::error::Result;
use crate::install::Install;
use crate::ledger::Footprint;
use crate::modlist::{self, Unresolved};
use crate::os::endpoint::{self, Protocol};
use crate::os::memory::{self, Available};
use crate::os::process::{self, Opened};
use crate::protocol::{AssayFacts, AssayResult, FootprintFacts, MemoryFacts, PortFacts, Preflight, code};
use crate::quarters::Quarters;
use crate::standing_orders::{self, Ports};

/// A process that stands in a start's way: by what it holds, or where it runs from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Obstacle {
    pub pid: u32,
    /// Its program's path, or just its name when it can't be inspected.
    pub image: String,
}

/// A process holding one of the instance's ports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holder {
    pub port: u16,
    /// `game` or `query`.
    pub kind: &'static str,
    pub pid: u32,
    /// Its program's path; None when it can't be read (the System process, another user's).
    pub image: Option<String>,
}

/// A mod line, and whether it leads to a file the server could read.
#[derive(Debug)]
pub struct ModLine {
    pub line: usize,
    pub path: String,
    pub resolved: std::result::Result<(), Unresolved>,
}

/// Everything the muster reads.
#[derive(Debug)]
pub struct Facts {
    /// The instance's ports, from its standing orders.
    pub ports: Result<Ports>,
    pub holders: Vec<Holder>,
    /// RCON's port when `Game.ini` turns it on, so its TCP listener is looked for too
    /// (`conan-rcon.md`, decision 2; the server listens on it during boot, finding 2); Err when
    /// its keys can't be read, which warns and checks no RCON port.
    pub rcon: std::result::Result<Option<u16>, String>,
    /// Processes of any kind running from the install.
    pub residents: Vec<(Obstacle, Role)>,
    /// Uninspectable processes named like the server's programs.
    pub suspects: Vec<Obstacle>,
    /// The world's check, when the last exit left `-wal`/`-shm` behind and no server runs.
    pub unclean_world: Option<AssayFacts>,
    /// None: there's no `modlist.txt`.
    pub mods: Result<Option<Vec<ModLine>>>,
    /// The mod-list edit queued for the next stop (`docket`).
    pub docket: Result<Option<Docket>>,
    /// The setting edits queued for the next stop (`waybill`).
    pub waybill: Result<crate::waybill::Waybill>,
    pub available: Result<Available>,
    /// What the last run watched to its exit needed. Err: the ledger that says so can't be
    /// read, which refuses a start as it does every mutation (`conan-recovery.md` §1.4), and
    /// is never the same as no run having been watched.
    pub footprint: std::result::Result<Option<Footprint>, WireError>,
}

/// Reads every fact but the world's check, which the caller holds. A census or an endpoint
/// table that can't be read fails the whole muster: what it would have said isn't known.
pub fn gather(
    install: &Install,
    quarters: &Quarters,
    unclean_world: Option<AssayFacts>,
    footprint: std::result::Result<Option<Footprint>, WireError>,
) -> Result<Facts> {
    let census = census::take(install)?;
    let residents = census
        .residents
        .iter()
        .map(|resident| (Obstacle { pid: resident.identity.pid, image: resident.identity.image.display().to_string() }, resident.role))
        .collect();
    let suspects = census.suspects().map(|blind| Obstacle { pid: blind.pid, image: blind.image_name.to_string_lossy().into_owned() }).collect();
    let ports = standing_orders::read(quarters).map(|orders| orders.ports);
    let rcon = match crate::rcon::Target::resolve(install) {
        Ok(crate::rcon::Switch::On(target)) => Ok(Some(target.port)),
        Ok(crate::rcon::Switch::Off { .. } | crate::rcon::Switch::Unset) => Ok(None),
        Err(error) => Err(error.message().to_string()),
    };
    let holders = match &ports {
        Ok(ports) => holders(*ports, rcon.clone().ok().flatten())?,
        Err(_) => Vec::new(),
    };
    let mods = mod_lines(install);
    let docket = docket::read(quarters);
    let waybill = crate::waybill::read(quarters);
    Ok(Facts { ports, holders, rcon, residents, suspects, unclean_world, mods, docket, waybill, available: memory::available(), footprint })
}

/// What a restart checks before its stop is sent: the refusals its start would meet that no
/// stop can change, from the instance's settings and its mod list (`conan-recovery.md`,
/// amendment of 2026-11-08, slice 4.3 opening, item 2). A held port or a process in the folder
/// says nothing while the server itself runs; the start's own preflight judges those once it
/// has gone. Judged by the same rules as the preflight's.
pub fn before_stop(install: &Install, quarters: &Quarters) -> Vec<WireError> {
    let mut refusals = Vec::new();
    judge_settings(&standing_orders::read(quarters).map(|orders| orders.ports), &mut refusals);
    judge_mods(mod_lines(install), &mut refusals);
    judge_docket(&docket::read(quarters), &mut refusals);
    judge_waybill(&crate::waybill::read(quarters), &mut refusals);
    refusals
}

/// A queued mod-list edit in conflict with the file refuses a start until the user chooses
/// (`conan-mods.md`, A4.1's contract); a docket that can't be read refuses it too, as an edit
/// may be waiting that nobody can see (`CLAUDE.md` §4).
fn judge_docket(docket: &Result<Option<Docket>>, refusals: &mut Vec<WireError>) {
    match docket {
        Ok(Some(Docket { conflict: Some(_), .. })) => refusals.push(WireError::new(
            code::MODLIST_CONFLICT,
            "The mod list queued for this stop and modlist.txt disagree; keep yours or the file's before starting",
        )),
        Ok(_) => {}
        Err(error) => refusals.push(error.wire().clone()),
    }
}

/// A queued setting in conflict with its file refuses a start until the user chooses
/// (`conan-config.md` §3, conflicts always ask); queued edits that can't be read refuse it too.
fn judge_waybill(waybill: &Result<crate::waybill::Waybill>, refusals: &mut Vec<WireError>) {
    match waybill {
        Ok(bill) => {
            for edit in bill.edits.iter().filter(|edit| edit.conflict.is_some()) {
                refusals.push(
                    WireError::new(code::SETTINGS_CONFLICT, format!("{:?} was changed in the file since yours was queued; keep yours or the file's before starting", edit.setting))
                        .with("setting", format!("{:?}", edit.setting)),
                );
            }
        }
        Err(error) => refusals.push(error.wire().clone()),
    }
}

/// `modlist.txt`'s lines, each with whether it leads to a file the server could read.
fn mod_lines(install: &Install) -> Result<Option<Vec<ModLine>>> {
    modlist::read(install).map(|entries| {
        entries.map(|entries| {
            let lines = entries.into_iter().map(|entry| ModLine {
                line: entry.line,
                path: entry.path.display().to_string(),
                resolved: modlist::resolve(&entry.path),
            });
            lines.collect()
        })
    })
}

/// Settings that can't be read refuse a start; otherwise, the ports they name.
fn judge_settings(ports: &Result<Ports>, refusals: &mut Vec<WireError>) -> Option<PortFacts> {
    match ports {
        Ok(ports) => Some(PortFacts { game: ports.game, query: ports.query }),
        Err(error) => {
            refusals.push(error.wire().clone());
            None
        }
    }
}

/// Every mod line that doesn't lead to a readable file refuses a start, as a list that can't be
/// read does; otherwise, the mods in order.
fn judge_mods(mods: Result<Option<Vec<ModLine>>>, refusals: &mut Vec<WireError>) -> Option<Vec<String>> {
    match mods {
        Ok(None) => None,
        Ok(Some(lines)) => {
            for line in &lines {
                if let Err(unresolved) = &line.resolved {
                    refusals.push(unresolved_mod(line, unresolved));
                }
            }
            Some(lines.into_iter().map(|line| line.path).collect())
        }
        Err(error) => {
            refusals.push(error.wire().clone());
            None
        }
    }
}

/// Every process holding a UDP endpoint on the game or query port, or listening on RCON's TCP
/// port when it's on, at any address.
fn holders(ports: Ports, rcon: Option<u16>) -> Result<Vec<Holder>> {
    let mut found: Vec<Holder> = Vec::new();
    for (pid, held) in endpoint::every()? {
        let kind = match (held.protocol, held.port) {
            (Protocol::Udp, port) if port == ports.game => "game",
            (Protocol::Udp, port) if port == ports.query => "query",
            (Protocol::Tcp, port) if Some(port) == rcon => "rcon",
            _ => continue,
        };
        // One holder per process and port, though it may bind several addresses.
        if !found.iter().any(|holder| holder.pid == pid && holder.port == held.port) {
            found.push(Holder { port: held.port, kind, pid, image: image_of(pid) });
        }
    }
    Ok(found)
}

/// A process's program, for saying who holds a port. Not knowing it changes nothing: the port
/// is held either way.
fn image_of(pid: u32) -> Option<String> {
    match process::open(pid) {
        Ok(Opened::Open(process)) => process.image_path().ok().map(|path| path.display().to_string()),
        _ => None,
    }
}

/// The rule: what refuses a start, and what it would go ahead despite.
pub fn judge(facts: Facts) -> Preflight {
    let mut refusals = Vec::new();
    let mut warnings = Vec::new();

    for (obstacle, role) in &facts.residents {
        let what = match role {
            Role::Server => "the server",
            Role::Stub => "the server's stub",
            Role::Other => "a program",
        };
        refusals.push(
            WireError::new(code::INSTALL_IN_USE, format!("{} (PID {}) is running from the install: {what}", obstacle.image, obstacle.pid))
                .with("pid", obstacle.pid)
                .with("image", &obstacle.image),
        );
    }
    for suspect in &facts.suspects {
        let message = format!(
            "Process {} ({}) is named like the server's programs but can't be inspected, so it may be running from this install",
            suspect.pid, suspect.image
        );
        refusals.push(WireError::new(code::CENSUS_INCOMPLETE, message).with("pid", suspect.pid).with("image", &suspect.image));
    }

    let ports = judge_settings(&facts.ports, &mut refusals);
    for holder in &facts.holders {
        let who = holder.image.clone().unwrap_or_else(|| format!("PID {}", holder.pid));
        let protocol = if holder.kind == "rcon" { "TCP" } else { "UDP" };
        let message = format!("{protocol} port {}, the {} port, is held by {who}", holder.port, holder.kind);
        let mut refusal = WireError::new(code::PORT_IN_USE, message).with("port", holder.port).with("kind", holder.kind).with("pid", holder.pid);
        if let Some(image) = &holder.image {
            refusal = refusal.with("image", image);
        }
        refusals.push(refusal);
    }

    let mods = judge_mods(facts.mods, &mut refusals);
    judge_docket(&facts.docket, &mut refusals);
    judge_waybill(&facts.waybill, &mut refusals);

    if let Some(world) = &facts.unclean_world {
        warnings.push(unclean(world));
    }
    if let Err(why) = &facts.rcon {
        warnings.push(WireError::new(code::RCON_PORT_UNCHECKED, format!("RCON's settings can't be read, so its port isn't checked: {why}")));
    }

    let footprint = match facts.footprint {
        Ok(footprint) => footprint,
        Err(refused) => {
            refusals.push(refused);
            None
        }
    };
    let last_run = footprint.as_ref().map(|footprint| FootprintFacts {
        pid: footprint.pid,
        created: Ticks(footprint.created).to_string(),
        peak_working_set: footprint.peak_working_set,
        peak_commit: footprint.peak_commit,
        observed: Ticks(footprint.observed).to_string(),
    });
    let memory = match &facts.available {
        Ok(free) => {
            if let Some(footprint) = &footprint {
                warnings.extend(short(footprint, free));
            }
            MemoryFacts { available_physical: Some(free.physical), available_commit: Some(free.commit), last_run }
        }
        Err(error) => {
            warnings.push(WireError::new(code::MEMORY_UNREADABLE, format!("The machine's free memory can't be read: {error}")));
            MemoryFacts { available_physical: None, available_commit: None, last_run }
        }
    };

    Preflight { clear: refusals.is_empty(), refusals, warnings, ports, unclean_world: facts.unclean_world, mods, memory }
}

fn unresolved_mod(line: &ModLine, unresolved: &Unresolved) -> WireError {
    let (code, why) = match unresolved {
        Unresolved::NotAbsolute => (code::MOD_PATH_NOT_ABSOLUTE, "isn't an absolute path".to_string()),
        Unresolved::Missing => (code::MOD_MISSING, "names a mod that doesn't exist".to_string()),
        Unresolved::Unreadable(reason) => (code::MOD_UNREADABLE, format!("names a mod that can't be read ({reason})")),
    };
    WireError::new(code, format!("Line {} of modlist.txt {why}: {}", line.line, line.path)).with("line", line.line).with("path", &line.path)
}

/// The world an unclean exit left: said whatever the check found, never a refusal
/// (`conan-lifecycle.md`, amendment of 2026-11-01, item 3).
fn unclean(world: &AssayFacts) -> WireError {
    let detail = world.detail.join("; ");
    let (code, message) = match world.result {
        AssayResult::Sound => (
            code::LAST_EXIT_UNCLEAN,
            "The last exit was unclean: the world's -wal was left behind. Its integrity check on a copy passed, which doesn't prove the game state is complete".to_string(),
        ),
        AssayResult::Failed => {
            (code::WORLD_DAMAGED, format!("The last exit was unclean, and the world failed its integrity check on a copy: {detail}"))
        }
        AssayResult::Unreadable | AssayResult::WorldInUse => (
            code::WORLD_UNASSAYABLE,
            format!("The last exit was unclean, and the world couldn't be checked ({}): {detail}", world.result.as_str()),
        ),
    };
    WireError::new(code, message).with("result", world.result.as_str())
}

/// The last run's peaks against what's free now, physical memory and commit alike
/// (`conan-lifecycle.md`, amendment of 2026-11-01, item 2).
fn short(footprint: &Footprint, free: &Available) -> Vec<WireError> {
    let measures = [("physical", "physical memory", footprint.peak_working_set, free.physical), ("commit", "commit", footprint.peak_commit, free.commit)];
    let short = measures.into_iter().filter(|(_, _, needed, available)| needed > available);
    short
        .map(|(measure, said, needed, available)| {
            let message = format!(
                "The last run (PID {}) needed up to {} of {said}; {} is free now",
                footprint.pid,
                gibibytes(needed),
                gibibytes(available)
            );
            WireError::new(code::MEMORY_SHORT, message).with("measure", measure).with("needed", needed).with("available", available)
        })
        .collect()
}

fn gibibytes(bytes: u64) -> String {
    format!("{:.1} GiB", bytes as f64 / (1u64 << 30) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::{Code, Error};

    const GIB: u64 = 1 << 30;

    /// A clear muster: nothing running, default ports free, no mods, plenty of memory.
    fn clear() -> Facts {
        Facts {
            ports: Ok(Ports { game: 7777, query: 27015 }),
            holders: Vec::new(),
            rcon: Ok(None),
            residents: Vec::new(),
            suspects: Vec::new(),
            unclean_world: None,
            mods: Ok(None),
            docket: Ok(None),
            waybill: Ok(crate::waybill::Waybill::default()),
            available: Ok(Available { physical: 20 * GIB, commit: 40 * GIB }),
            footprint: Ok(Some(Footprint { pid: 21708, created: 134_000_000_000_000_000, peak_working_set: 9 * GIB, peak_commit: 11 * GIB, observed: 134_000_000_100_000_000 })),
        }
    }

    fn codes(errors: &[WireError]) -> Vec<&str> {
        errors.iter().map(|error| error.code.as_str()).collect()
    }

    #[test]
    fn a_mod_list_conflict_or_an_unreadable_docket_refuses_a_start_and_a_queued_edit_does_not() {
        let docket = |conflict: Option<Vec<std::path::PathBuf>>| Docket { base: "b".into(), paths: Vec::new(), queued_at: "t".into(), conflict };
        let preflight = judge(Facts { docket: Ok(Some(docket(None))), ..clear() });
        assert!(preflight.clear, "a queued edit is settled before the preflight, never a refusal");
        let preflight = judge(Facts { docket: Ok(Some(docket(Some(Vec::new())))), ..clear() });
        assert_eq!(codes(&preflight.refusals), vec![code::MODLIST_CONFLICT]);
        let preflight = judge(Facts { docket: Err(Error::new(Code::DataFolder, "unreadable")), ..clear() });
        assert_eq!(codes(&preflight.refusals), vec!["data_folder"]);
    }

    #[test]
    fn nothing_in_the_way_is_clear() {
        let preflight = judge(clear());
        assert!(preflight.clear);
        assert!(preflight.refusals.is_empty() && preflight.warnings.is_empty(), "{preflight:?}");
        assert_eq!(preflight.ports, Some(PortFacts { game: 7777, query: 27015 }));
        assert_eq!(preflight.mods, None);
        assert_eq!(preflight.memory.last_run.as_ref().map(|run| run.pid), Some(21708));
    }

    #[test]
    fn anything_running_from_the_install_refuses() {
        let mut facts = clear();
        let obstacle = |pid| Obstacle { pid, image: format!(r"C:\Conan\{pid}.exe") };
        facts.residents = vec![(obstacle(1), Role::Server), (obstacle(2), Role::Stub), (obstacle(3), Role::Other)];
        facts.suspects = vec![Obstacle { pid: 4, image: "ConanSandboxServer.exe".into() }];
        let preflight = judge(facts);
        assert!(!preflight.clear);
        assert_eq!(codes(&preflight.refusals), ["install_in_use", "install_in_use", "install_in_use", "census_incomplete"]);
        assert_eq!(preflight.refusals[3].params.get("pid").map(String::as_str), Some("4"));
    }

    #[test]
    fn a_held_port_refuses_and_says_who_holds_it() {
        let mut facts = clear();
        facts.holders = vec![
            Holder { port: 27015, kind: "query", pid: 9000, image: Some(r"C:\Other\server.exe".into()) },
            Holder { port: 7777, kind: "game", pid: 4, image: None },
        ];
        let preflight = judge(facts);
        assert_eq!(codes(&preflight.refusals), ["port_in_use", "port_in_use"]);
        assert_eq!(preflight.refusals[0].params.get("kind").map(String::as_str), Some("query"));
        assert!(preflight.refusals[1].message.contains("PID 4"), "{}", preflight.refusals[1].message);
        let mut rcon = clear();
        rcon.holders = vec![Holder { port: 25575, kind: "rcon", pid: 77, image: None }];
        let preflight = judge(rcon);
        assert!(preflight.refusals[0].message.starts_with("TCP port 25575, the rcon port"), "{}", preflight.refusals[0].message);
        let mut unread = clear();
        unread.rcon = Err("Game.ini can't be read".into());
        let preflight = judge(unread);
        assert_eq!((codes(&preflight.refusals).len(), codes(&preflight.warnings)), (0, vec!["rcon_port_unchecked"]), "unreadable RCON settings warn, never refuse");
    }

    #[test]
    fn unreadable_settings_refuse_and_name_no_ports() {
        let mut facts = clear();
        facts.ports = Err(Error::new(Code::SettingsUnreadable, "settings.json isn't valid"));
        let preflight = judge(facts);
        assert_eq!((codes(&preflight.refusals), preflight.ports), (vec!["settings_unreadable"], None));
    }

    #[test]
    fn every_mod_line_must_resolve() {
        let mut facts = clear();
        let line = |line, path: &str, resolved| ModLine { line, path: path.into(), resolved };
        facts.mods = Ok(Some(vec![
            line(1, r"C:\Mods\Fine.pak", Ok(())),
            line(2, "Relative.pak", Err(Unresolved::NotAbsolute)),
            line(3, r"C:\Mods\Gone.pak", Err(Unresolved::Missing)),
            line(5, r"C:\Mods\Locked.pak", Err(Unresolved::Unreadable("denied".into()))),
        ]));
        let preflight = judge(facts);
        assert_eq!(codes(&preflight.refusals), ["mod_path_not_absolute", "mod_missing", "mod_unreadable"]);
        assert_eq!(preflight.refusals[1].params.get("line").map(String::as_str), Some("3"));
        assert_eq!(preflight.mods.map(|mods| mods.len()), Some(4));
        let mut unreadable = clear();
        unreadable.mods = Err(Error::new(Code::ModlistUnreadable, "can't read modlist.txt"));
        assert_eq!(codes(&judge(unreadable).refusals), ["modlist_unreadable"]);
    }

    #[test]
    fn an_unclean_world_only_ever_warns() {
        for (result, expected) in [
            (AssayResult::Sound, "last_exit_unclean"),
            (AssayResult::Failed, "world_damaged"),
            (AssayResult::Unreadable, "world_unassayable"),
            (AssayResult::WorldInUse, "world_unassayable"),
        ] {
            let mut facts = clear();
            facts.unclean_world = Some(AssayFacts { result, detail: vec!["page 3".into()] });
            let preflight = judge(facts);
            assert!(preflight.clear, "{expected}");
            assert_eq!(codes(&preflight.warnings), [expected]);
        }
    }

    #[test]
    fn memory_short_of_the_last_run_s_peaks_warns_for_each_measure() {
        let mut facts = clear();
        facts.available = Ok(Available { physical: 18 * GIB, commit: 10 * GIB });
        let preflight = judge(facts);
        assert!(preflight.clear);
        assert_eq!(codes(&preflight.warnings), ["memory_short"]);
        assert_eq!(preflight.warnings[0].params.get("measure").map(String::as_str), Some("commit"));
        let mut both = clear();
        both.available = Ok(Available { physical: GIB, commit: GIB });
        assert_eq!(codes(&judge(both).warnings), ["memory_short", "memory_short"]);
    }

    #[test]
    fn a_ledger_that_cant_be_read_refuses_rather_than_reading_as_no_run_watched() {
        let mut facts = clear();
        facts.footprint = Err(WireError::new("ledger_unreadable", "The Overwatch's ledger can't be read"));
        let preflight = judge(facts);
        assert!(!preflight.clear);
        assert_eq!(codes(&preflight.refusals), ["ledger_unreadable"]);
        assert!(preflight.memory.last_run.is_none());
    }

    #[test]
    fn no_footprint_is_a_fact_not_a_warning_but_unreadable_memory_warns() {
        let mut facts = clear();
        facts.footprint = Ok(None);
        let preflight = judge(facts);
        assert!(preflight.warnings.is_empty() && preflight.memory.last_run.is_none());
        let mut unreadable = clear();
        unreadable.available = Err(Error::os("GlobalMemoryStatusEx", 5));
        let preflight = judge(unreadable);
        assert_eq!(codes(&preflight.warnings), ["memory_unreadable"]);
        assert_eq!(preflight.memory.available_physical, None);
    }
}
