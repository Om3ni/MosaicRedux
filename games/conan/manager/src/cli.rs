//! The command line: `serve` runs the Overwatch; every other command asks that Overwatch over
//! its pipe. It decides nothing about the server (`gui-plumbing.md` §1–2).

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use mosaic_core::conduit::client::{Client, SNAPSHOT_EVENT};
use mosaic_core::conduit::{Error as ConduitError, Role, code as conduit_code};
use serde_json::{Value, json};

use crate::daemon;
use crate::error::{Code, Error, Result};

pub const USAGE: &str = "\
Usage: DLO status --install <folder>
       DLO adopt --install <folder> --pid <number> --created <time>
       DLO start --install <folder>
       DLO stop --install <folder>
       DLO scuttle --install <folder> --pid <number> --created <time>
       DLO dismiss-restore --install <folder>
       DLO preflight --install <folder>
       DLO restart --install <folder>
       DLO op-status --install <folder> --op-id <id>
       DLO serve --install <folder> [--lay enhanced|legacy]
       DLO slots --install <folder>
       DLO provision --install <folder>
       DLO capture --install <folder> --name <slot name>
       DLO delete-slot --install <folder> --name <slot name>
       DLO mount --install <folder> (--slot <name> | --conan-backup <file> | --archived <file> | --path <world.db>)
                 [--accept-damaged-world] [--accept-damaged-source] [--accept-other-build]
       DLO wipe --install <folder> [--delete-rolling-backups] [--accept-damaged-world]
       DLO set-mod-list --install <folder> --base <base> --list <file>
       DLO discard-mod-list-edit --install <folder>
       DLO resolve-mod-list --install <folder> --keep (yours | file)
       DLO add-workshop-mod --install <folder> --link <Workshop link or id>
       DLO rcon --install <folder> --command <line> [--confirmed]
       DLO broadcast --install <folder> --message <text>
       DLO rcon-history --install <folder>
       DLO set-rcon --install <folder> --enabled (true | false) [--password-file <file>]
       DLO set-setting --install <folder> --setting <name> (--value <text> | --value-file <file>)
       DLO resolve-setting --install <folder> --setting <name> --keep (yours | file)
       DLO set-launch --install <folder> --game-port <n> --query-port <n>
       DLO read-log --install <folder> --source (server | errors | players | chat | mods | journal | steamcmd)
       DLO tot-chat --install <folder>
       DLO schedule --install <folder>
       DLO set-schedule --install <folder> --file <schedule.json>
       DLO abort-countdown --install <folder>
       DLO search-workshop --install <folder> --text <words> [--page <n>]

  serve       Run as this install's Overwatch until Ctrl+C. Refused if another
              Overwatch already holds the install, or if run as administrator.
              Doesn't touch the server. Prints one line of JSON on stdout:
              {\"serving\":{…,\"pipe\":…}} once clients can connect, or
              {\"refused\":{\"code\":…,\"params\":…,\"message\":…}}.
              --lay sets up a new server's folder first: it must be empty or not
              exist yet; the server is downloaded into it on the branch named when
              the Overwatch is asked to (provision). A laid folder is served without
              Conan in it until the download lands.
  status      Print the running Overwatch's current snapshot as JSON. Requires serve.
  adopt       Ask the Overwatch to adopt the Foreign server identified by the PID and
              creation time printed in status. Requires serve.
  start       Ask the Overwatch to start the server, with the ports in its
              settings.json (7777 and 27015 when there's none), after the same
              checks as preflight; refused by any of them. Waits until the server
              is ready, however long its boot takes, and prints it as JSON; what the
              start went ahead despite is printed to stderr first. Ctrl+C stops the
              waiting only; the start carries on in the Overwatch. Requires serve,
              started outside any job that would end the server with it (never
              under cargo).
  stop        Ask the Overwatch to stop the server it manages, the way Funcom's
              launcher does, and wait for the outcome, however long the server
              takes to save and exit. Prints how the run ended as JSON. Ctrl+C stops
              the waiting only; the stop carries on in the Overwatch. Requires serve.
  scuttle     The kill: end the server the Overwatch manages at once, so it saves
              nothing more, whatever it's doing: running, hung, without a control
              window, a stop under way included.
              Identified by the PID and creation time printed in status. What the
              server wrote before stays; restoring an earlier world (mount) is the
              undo, and a restore is offered until one is made, the server is
              started, or dismiss-restore. Waits and prints as stop does.
  dismiss-restore
              Close the restore offer a scuttle left open, without restoring.
              Requires serve.
  preflight   Ask the Overwatch whether a start would go ahead now: what would
              refuse it (something running from the install, a port in use, a
              mod that can't be read) and what it would go ahead despite (an
              unclean last exit, too little memory). Prints the report as JSON.
              Changes nothing. Requires serve.
  restart     Ask the Overwatch to stop the server as stop does and, once that stop is
              verified, start it as start does. Refused before anything is touched
              if the stop couldn't be verified, or the settings or a mod would refuse
              the start. Waits for the server to be ready again and prints how the old
              run ended and the new server, as JSON. Ctrl+C stops the waiting only.
              Requires serve, started outside any job (never under cargo).
  op-status   Ask the Overwatch where an operation stands, by the op_id a start,
              stop or restart answered with: its record while it's under way, or
              its outcome once it has ended. Prints it as JSON. Requires serve.
  provision   Download the server into a folder laid with serve --lay, on the branch
              named there. Answers at once with its op_id; status shows it. Asked
              again after a failure, it resumes. Requires serve.
  slots       List the hold, <install>\\Mosaic-Backups: every slot, newest first, any
              staging folder an interruption left, and Conan's own backups. Reads
              only. Requires serve.
  capture     Copy the world into a new slot with that name; the world stays where
              it is. Only while nothing runs from the install. Requires serve.
  delete-slot Delete a slot, or a staging folder slots listed. Requires serve.
  mount       Put a slot, one of Conan's backups in ConanSandbox\\Saved, an archived
              copy of one (slots lists them), or a world file anywhere (--path, only
              read; its build is unknown), in place as the world. The source and the world are checked first, and the
              world is moved into a new slot before the source goes in. A source or
              world that fails its check, or a source from another server build, is
              refused unless its --accept- switch says otherwise. Only while nothing
              runs from the install. Requires serve.
  wipe        Move the world into a new slot, so the next start makes a fresh one.
              --delete-rolling-backups also deletes Conan's rolling backups after;
              never its upgrade snapshot. Only while nothing runs from the install.
              Requires serve.
  set-mod-list
              Replace the mod list with the one in <file>, one .pak path per line,
              made from <base> (status prints it as mod_list.base). Written at once
              while nothing runs from the install; otherwise queued, and written at
              the next stop. Each line is checked first. Requires serve.
  discard-mod-list-edit
              Drop the mod-list edit queued for the next stop. Requires serve.
  resolve-mod-list
              When modlist.txt was edited while an edit waited, keep yours or the
              file's. No start until one is kept. Requires serve.
  add-workshop-mod
              Add a Workshop mod by its link or id, once Steam confirms it. While the
              server is stopped it's downloaded now and its line written once it's
              there; while it runs, it's added at the next start. Requires serve.
  search-workshop
              One page of Conan's Workshop for some words, most popular first, through
              the Steam Web API key kept on the Mods screen. Requires serve.
  rcon        Send one line to the server's RCON and print its answer. Refused for a
              line that ends or restarts the server (Stop and Restart do that); a line
              that acts on the live world (sql, exec, con, SetServerSetting, building
              destruction) needs --confirmed. Requires serve, the server Running.
  broadcast   Say a message to everyone on the server through RCON. Requires serve.
  rcon-history
              The last RCON lines sent and what answered them. Requires serve.
  set-setting Any setting, by its name on the Settings screen (server_name, max_players,
              pvp, max_nudity, other:<Key>…): written now while the server is stopped,
              queued for its next stop while it runs (max_players, Mosaic's own, at once).
              A secret is read from --value-file, never the command line. Requires serve.
  resolve-setting
              End a queued setting: keep yours (only while stopped) or the file's,
              the answer to a conflict. Requires serve.
  read-log    Print the end of the server's console log or SteamCMD's, as the Logs
              screen first shows it (about 160 KB, in pieces); or a view of the server
              log from its start: errors, players (joins and leaves), chat, mods; or
              the end of this Overwatch's journal, a line per decision.
              Requires serve.
  tot-chat    Print what's been said in ToT Chat, from ToT's own file, oldest first
              (ToT keeps no times). Requires serve.
  schedule    Print the Scheduled actions box as the Overwatch keeps it, as JSON.
              Requires serve.
  set-schedule
              Save the Scheduled actions box whole, from a JSON file in the shape
              schedule prints: checked, then kept now in any state. Requires serve.
  abort-countdown
              End the restart countdown under way; everyone is told the restart is
              aborted, by RCON broadcast. Requires serve.
  set-launch  The game and query ports, Mosaic's own settings: used from the next
              start. Max players is a setting (set-setting). Requires serve.
  set-rcon    Turn RCON on or off in Game.ini, while the server is stopped. A new
              password is read from the first line of --password-file, never from
              the command line, which other programs can see. Requires serve.

Exit codes: 0 success (for stop: verified; for preflight: nothing refuses; for
start and restart: the server is ready); 1 Overwatch or install error, or a refusal;
2 usage; 3 the server stopped, but the stop couldn't be verified (stop, and restart,
which then doesn't start it); 4 something would refuse a start (preflight only);
5 the start failed: the server, or its stub, exited before it was ready, or a
restart's start was refused or failed (start and restart).";

/// The exit code of a stop that ended unverified (`USAGE`).
const UNVERIFIED: u8 = 3;
/// The exit code of a preflight that something refuses (`USAGE`).
const REFUSED: u8 = 4;
/// The exit code of a start that ended without a ready server (`USAGE`).
const START_FAILED: u8 = 5;

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Status { install: PathBuf },
    Adopt { install: PathBuf, pid: u32, created: String },
    Start { install: PathBuf },
    Stop { install: PathBuf },
    Scuttle { install: PathBuf, pid: u32, created: String },
    DismissRestore { install: PathBuf },
    Preflight { install: PathBuf },
    Restart { install: PathBuf },
    OpStatus { install: PathBuf, op_id: String },
    Serve { install: PathBuf, lay: Option<crate::standing_orders::Branch> },
    Slots { install: PathBuf },
    Provision { install: PathBuf },
    Capture { install: PathBuf, name: String },
    DeleteSlot { install: PathBuf, name: String },
    Mount { install: PathBuf, params: Value },
    Wipe { install: PathBuf, params: Value },
    SetModList { install: PathBuf, base: String, list: PathBuf },
    DiscardModListEdit { install: PathBuf },
    ResolveModList { install: PathBuf, keep: String },
    AddWorkshopMod { install: PathBuf, link: String },
    Rcon { install: PathBuf, command: String, confirmed: bool },
    Broadcast { install: PathBuf, message: String },
    RconHistory { install: PathBuf },
    SetRcon { install: PathBuf, enabled: bool, password_file: Option<PathBuf> },
    SetSetting { install: PathBuf, setting: String, value: Option<String>, value_file: Option<PathBuf> },
    ResolveSetting { install: PathBuf, setting: String, keep: String },
    SetLaunch { install: PathBuf, game_port: u16, query_port: u16 },
    ReadLog { install: PathBuf, source: String },
    TotChat { install: PathBuf },
    Schedule { install: PathBuf },
    SetSchedule { install: PathBuf, file: PathBuf },
    AbortCountdown { install: PathBuf },
    SearchWorkshop { install: PathBuf, text: String, page: u32 },
    Help,
}

pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Command> {
    let mut args = args.into_iter();
    match args.next() {
        None => Err(usage("No command given")),
        Some(word) if word == "--help" || word == "-h" || word == "help" => Ok(Command::Help),
        Some(word) if word == "status" => Ok(Command::Status { install: install_argument("status", args)? }),
        Some(word) if word == "adopt" => {
            let (install, pid, created) = process_arguments("adopt", args)?;
            Ok(Command::Adopt { install, pid, created })
        }
        Some(word) if word == "start" => Ok(Command::Start { install: install_argument("start", args)? }),
        Some(word) if word == "stop" => Ok(Command::Stop { install: install_argument("stop", args)? }),
        Some(word) if word == "scuttle" => {
            let (install, pid, created) = process_arguments("scuttle", args)?;
            Ok(Command::Scuttle { install, pid, created })
        }
        Some(word) if word == "dismiss-restore" => Ok(Command::DismissRestore { install: install_argument("dismiss-restore", args)? }),
        Some(word) if word == "preflight" => Ok(Command::Preflight { install: install_argument("preflight", args)? }),
        Some(word) if word == "restart" => Ok(Command::Restart { install: install_argument("restart", args)? }),
        Some(word) if word == "op-status" => {
            let (install, op_id) = op_arguments(args)?;
            Ok(Command::OpStatus { install, op_id })
        }
        Some(word) if word == "serve" => {
            let given = HoldArguments::parse("serve", args, &["--lay"], &[])?;
            let lay = match given.values.get("--lay").map(String::as_str) {
                None => None,
                Some("enhanced") => Some(crate::standing_orders::Branch::Enhanced),
                Some("legacy") => Some(crate::standing_orders::Branch::Legacy),
                Some(other) => return Err(usage(format!("--lay takes enhanced or legacy, not {other}"))),
            };
            Ok(Command::Serve { install: given.install, lay })
        }
        Some(word) if word == "slots" => Ok(Command::Slots { install: install_argument("slots", args)? }),
        Some(word) if word == "provision" => Ok(Command::Provision { install: install_argument("provision", args)? }),
        Some(word) if word == "capture" || word == "delete-slot" => {
            let command = word.to_string_lossy().into_owned();
            let given = HoldArguments::parse(&command, args, &["--name"], &[])?;
            let (install, name) = (given.install, given.values.get("--name").cloned().ok_or_else(|| usage(format!("{command} needs --name <slot name>")))?);
            Ok(if command == "capture" { Command::Capture { install, name } } else { Command::DeleteSlot { install, name } })
        }
        Some(word) if word == "mount" => {
            let given = HoldArguments::parse("mount", args, &["--slot", "--conan-backup", "--archived", "--path"], &["--accept-damaged-world", "--accept-damaged-source", "--accept-other-build"])?;
            let (slot, backup, archived, path) = (given.values.get("--slot"), given.values.get("--conan-backup"), given.values.get("--archived"), given.values.get("--path"));
            if [slot, backup, archived, path].iter().filter(|source| source.is_some()).count() != 1 {
                return Err(usage("mount needs exactly one of --slot <name>, --conan-backup <file>, --archived <file> and --path <world.db>"));
            }
            let params = json!({
                "slot": slot,
                "conan_backup": backup,
                "archived": archived,
                "path": path,
                "accept_damaged_world": given.switched("--accept-damaged-world"),
                "accept_damaged_source": given.switched("--accept-damaged-source"),
                "accept_other_build": given.switched("--accept-other-build"),
            });
            Ok(Command::Mount { install: given.install, params })
        }
        Some(word) if word == "set-mod-list" => {
            let given = HoldArguments::parse("set-mod-list", args, &["--base", "--list"], &[])?;
            let named = |name: &str| given.values.get(name).cloned().ok_or_else(|| usage(format!("set-mod-list needs {name}")));
            let (base, list) = (named("--base")?, PathBuf::from(named("--list")?));
            Ok(Command::SetModList { install: given.install, base, list })
        }
        Some(word) if word == "discard-mod-list-edit" => Ok(Command::DiscardModListEdit { install: install_argument("discard-mod-list-edit", args)? }),
        Some(word) if word == "resolve-mod-list" => {
            let given = HoldArguments::parse("resolve-mod-list", args, &["--keep"], &[])?;
            let keep = given.values.get("--keep").cloned().filter(|keep| keep == "yours" || keep == "file");
            let keep = keep.ok_or_else(|| usage("resolve-mod-list needs --keep yours or --keep file"))?;
            Ok(Command::ResolveModList { install: given.install, keep })
        }
        Some(word) if word == "search-workshop" => {
            let given = HoldArguments::parse("search-workshop", args, &["--text", "--page"], &[])?;
            let text = given.values.get("--text").cloned().ok_or_else(|| usage("search-workshop needs --text <words>"))?;
            let page = match given.values.get("--page") {
                Some(page) => page.parse().map_err(|_| usage("--page is a whole number from 1"))?,
                None => 1,
            };
            Ok(Command::SearchWorkshop { install: given.install, text, page })
        }
        Some(word) if word == "rcon" => {
            let given = HoldArguments::parse("rcon", args, &["--command"], &["--confirmed"])?;
            let command = given.values.get("--command").cloned().ok_or_else(|| usage("rcon needs --command <line>"))?;
            Ok(Command::Rcon { install: given.install, command, confirmed: given.switches.contains(&"--confirmed") })
        }
        Some(word) if word == "broadcast" => {
            let given = HoldArguments::parse("broadcast", args, &["--message"], &[])?;
            let message = given.values.get("--message").cloned().ok_or_else(|| usage("broadcast needs --message <text>"))?;
            Ok(Command::Broadcast { install: given.install, message })
        }
        Some(word) if word == "rcon-history" => {
            let given = HoldArguments::parse("rcon-history", args, &[], &[])?;
            Ok(Command::RconHistory { install: given.install })
        }
        Some(word) if word == "set-setting" => {
            let given = HoldArguments::parse("set-setting", args, &["--setting", "--value", "--value-file"], &[])?;
            let setting = given.values.get("--setting").cloned().ok_or_else(|| usage("set-setting needs --setting <name>"))?;
            let (value, value_file) = (given.values.get("--value").cloned(), given.values.get("--value-file").map(PathBuf::from));
            if value.is_some() == value_file.is_some() {
                return Err(usage("set-setting needs one of --value <text> or --value-file <file>"));
            }
            Ok(Command::SetSetting { install: given.install, setting, value, value_file })
        }
        Some(word) if word == "resolve-setting" => {
            let given = HoldArguments::parse("resolve-setting", args, &["--setting", "--keep"], &[])?;
            let setting = given.values.get("--setting").cloned().ok_or_else(|| usage("resolve-setting needs --setting <name>"))?;
            let keep = given.values.get("--keep").cloned().filter(|keep| keep == "yours" || keep == "file").ok_or_else(|| usage("resolve-setting needs --keep yours or --keep file"))?;
            Ok(Command::ResolveSetting { install: given.install, setting, keep })
        }
        Some(word) if word == "read-log" => {
            let given = HoldArguments::parse("read-log", args, &["--source"], &[])?;
            let source = given
                .values
                .get("--source")
                .cloned()
                .filter(|source| ["server", "errors", "players", "chat", "mods", "journal", "steamcmd"].contains(&source.as_str()))
                .ok_or_else(|| usage("read-log needs --source server, errors, players, chat, mods, journal or steamcmd"))?;
            Ok(Command::ReadLog { install: given.install, source })
        }
        Some(word) if word == "tot-chat" => Ok(Command::TotChat { install: install_argument("tot-chat", args)? }),
        Some(word) if word == "schedule" => Ok(Command::Schedule { install: install_argument("schedule", args)? }),
        Some(word) if word == "abort-countdown" => Ok(Command::AbortCountdown { install: install_argument("abort-countdown", args)? }),
        Some(word) if word == "set-schedule" => {
            let given = HoldArguments::parse("set-schedule", args, &["--file"], &[])?;
            let file = given.values.get("--file").map(PathBuf::from).ok_or_else(|| usage("set-schedule needs --file <schedule.json>"))?;
            Ok(Command::SetSchedule { install: given.install, file })
        }
        Some(word) if word == "set-launch" => {
            let given = HoldArguments::parse("set-launch", args, &["--game-port", "--query-port"], &[])?;
            let number = |name: &str| -> Result<Option<u64>> {
                given.values.get(name).map(|text| text.parse::<u64>().map_err(|_| usage(format!("{name} is a whole number")))).transpose()
            };
            let port = |name: &str| -> Result<u16> {
                let value = number(name)?.ok_or_else(|| usage(format!("set-launch needs {name} <n>")))?;
                u16::try_from(value).map_err(|_| usage(format!("{name} is 1 to 65535")))
            };
            Ok(Command::SetLaunch { install: given.install.clone(), game_port: port("--game-port")?, query_port: port("--query-port")? })
        }
        Some(word) if word == "set-rcon" => {
            let given = HoldArguments::parse("set-rcon", args, &["--enabled", "--password-file"], &[])?;
            let enabled = match given.values.get("--enabled").map(String::as_str) {
                Some("true") => true,
                Some("false") => false,
                _ => return Err(usage("set-rcon needs --enabled true or --enabled false")),
            };
            Ok(Command::SetRcon { install: given.install, enabled, password_file: given.values.get("--password-file").map(PathBuf::from) })
        }
        Some(word) if word == "add-workshop-mod" => {
            let given = HoldArguments::parse("add-workshop-mod", args, &["--link"], &[])?;
            let link = given.values.get("--link").cloned().ok_or_else(|| usage("add-workshop-mod needs --link <Workshop link or id>"))?;
            Ok(Command::AddWorkshopMod { install: given.install, link })
        }
        Some(word) if word == "wipe" => {
            let given = HoldArguments::parse("wipe", args, &[], &["--delete-rolling-backups", "--accept-damaged-world"])?;
            let params = json!({
                "delete_rolling_backups": given.switched("--delete-rolling-backups"),
                "accept_damaged_world": given.switched("--accept-damaged-world"),
            });
            Ok(Command::Wipe { install: given.install, params })
        }
        Some(word) => {
            let shown = word.to_string_lossy();
            Err(usage(format!("Unknown command {shown}")).with("command", shown))
        }
    }
}

/// `--install <folder> --pid <number> --created <time>`, each exactly once: a server named by
/// its identity, as `status` printed it.
fn process_arguments(command: &str, mut args: impl Iterator<Item = OsString>) -> Result<(PathBuf, u32, String)> {
    let mut install = None;
    let mut pid = None;
    let mut created = None;
    while let Some(arg) = args.next() {
        let value = args.next().ok_or_else(|| usage(format!("{arg:?} needs a value")))?;
        match arg.to_str() {
            Some("--install") if install.is_none() => install = Some(PathBuf::from(value)),
            Some("--pid") if pid.is_none() => {
                let number = value.to_str().and_then(|text| text.parse::<u32>().ok()).filter(|number| *number != 0);
                pid = Some(number.ok_or_else(|| usage("--pid needs a nonzero process ID"))?);
            }
            Some("--created") if created.is_none() => {
                let text = value.into_string().map_err(|_| usage("--created needs a text timestamp"))?;
                if text.is_empty() {
                    return Err(usage("--created needs a timestamp"));
                }
                created = Some(text);
            }
            _ => return Err(usage(format!("Unknown or repeated argument {}", arg.to_string_lossy()))),
        }
    }
    Ok((
        install.ok_or_else(|| usage(format!("{command} needs --install <folder>")))?,
        pid.ok_or_else(|| usage(format!("{command} needs --pid <number>")))?,
        created.ok_or_else(|| usage(format!("{command} needs --created <time>")))?,
    ))
}

/// `--install <folder> --op-id <id>`, each exactly once: an operation, by the id its request
/// answered with.
fn op_arguments(mut args: impl Iterator<Item = OsString>) -> Result<(PathBuf, String)> {
    let mut install = None;
    let mut op_id = None;
    while let Some(arg) = args.next() {
        let value = args.next().ok_or_else(|| usage(format!("{arg:?} needs a value")))?;
        match arg.to_str() {
            Some("--install") if install.is_none() => install = Some(PathBuf::from(value)),
            Some("--op-id") if op_id.is_none() => {
                let text = value.into_string().ok().filter(|text| !text.is_empty());
                op_id = Some(text.ok_or_else(|| usage("--op-id needs an operation's id"))?);
            }
            _ => return Err(usage(format!("Unknown or repeated argument {}", arg.to_string_lossy()))),
        }
    }
    Ok((
        install.ok_or_else(|| usage("op-status needs --install <folder>"))?,
        op_id.ok_or_else(|| usage("op-status needs --op-id <id>"))?,
    ))
}

/// A hold command's arguments: `--install <folder>` exactly once, and each named value or
/// switch it takes at most once. Anything else is a usage error.
struct HoldArguments {
    install: PathBuf,
    values: std::collections::BTreeMap<&'static str, String>,
    switches: Vec<&'static str>,
}

impl HoldArguments {
    fn parse(command: &str, mut args: impl Iterator<Item = OsString>, values: &[&'static str], switches: &[&'static str]) -> Result<HoldArguments> {
        let mut install = None;
        let mut given = HoldArguments { install: PathBuf::new(), values: std::collections::BTreeMap::new(), switches: Vec::new() };
        while let Some(arg) = args.next() {
            let shown = arg.to_string_lossy().into_owned();
            if let Some(switch) = switches.iter().find(|switch| **switch == shown) {
                if given.switches.contains(switch) {
                    return Err(usage(format!("{shown} was given twice")));
                }
                given.switches.push(switch);
                continue;
            }
            let value = args.next().ok_or_else(|| usage(format!("{shown} needs a value")))?;
            if shown == "--install" && install.is_none() {
                install = Some(PathBuf::from(value));
            } else if let Some(name) = values.iter().find(|name| **name == shown).filter(|name| !given.values.contains_key(**name)) {
                let text = value.into_string().ok().filter(|text| !text.is_empty()).ok_or_else(|| usage(format!("{shown} needs a value")))?;
                given.values.insert(name, text);
            } else {
                return Err(usage(format!("Unknown or repeated argument {shown}")).with("argument", shown));
            }
        }
        given.install = install.ok_or_else(|| usage(format!("{command} needs --install <folder>")))?;
        Ok(given)
    }

    fn switched(&self, switch: &str) -> bool {
        self.switches.contains(&switch)
    }
}

/// The one argument every install command takes: `--install <folder>`, exactly once.
fn install_argument(command: &str, mut args: impl Iterator<Item = OsString>) -> Result<PathBuf> {
    let mut install = None;
    while let Some(arg) = args.next() {
        if arg != "--install" {
            let shown = arg.to_string_lossy();
            return Err(usage(format!("Unknown argument {shown}")).with("argument", shown));
        }
        let value = args.next().ok_or_else(|| usage("--install needs a folder"))?;
        if install.replace(PathBuf::from(value)).is_some() {
            return Err(usage("--install was given twice"));
        }
    }
    install.ok_or_else(|| usage(format!("{command} needs --install <folder>")))
}

fn usage(message: impl Into<String>) -> Error {
    Error::new(Code::Usage, message)
}

pub fn run(args: impl IntoIterator<Item = OsString>) -> ExitCode {
    let outcome: std::result::Result<ExitCode, CliError> = parse(args).map_err(CliError::Local).and_then(|command| match command {
        Command::Help => {
            println!("{USAGE}");
            Ok(ExitCode::SUCCESS)
        }
        Command::Status { install } => {
            let snapshot = ask(&install, "snapshot", Value::Null)?;
            print_json(&snapshot)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Adopt { install, pid, created } => {
            let adopted = ask(&install, "adopt", json!({"pid": pid, "created": created}))?;
            print_json(&adopted)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Start { install } => {
            let started = see_through(&install, "start", Value::Null)?;
            print_json(&started)?;
            if started["ports_as_asked"] != json!(true) {
                eprintln!("the server didn't announce the ports it was asked to bind; see game_port and query_port");
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Stop { install } => {
            let outcome = see_through(&install, "stop", Value::Null)?;
            print_json(&outcome)?;
            let verified = outcome["class"] == json!("stopped_by_mosaic");
            Ok(if verified { ExitCode::SUCCESS } else { ExitCode::from(UNVERIFIED) })
        }
        Command::Scuttle { install, pid, created } => {
            let outcome = see_through(&install, "scuttle", json!({"pid": pid, "created": created}))?;
            print_json(&outcome)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::DismissRestore { install } => {
            print_json(&ask(&install, "dismiss_restore", Value::Null)?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Preflight { install } => {
            let preflight = ask(&install, "preflight", Value::Null)?;
            print_json(&preflight)?;
            Ok(if preflight["clear"] == json!(true) { ExitCode::SUCCESS } else { ExitCode::from(REFUSED) })
        }
        Command::Restart { install } => {
            let restarted = see_through(&install, "restart", Value::Null)?;
            print_json(&restarted)?;
            if restarted["started"]["ports_as_asked"] != json!(true) {
                eprintln!("the server didn't announce the ports it was asked to bind; see started.game_port and started.query_port");
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::OpStatus { install, op_id } => {
            let status = ask(&install, "op_status", json!({"op_id": op_id}))?;
            print_json(&status)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Provision { install } => {
            print_json(&ask(&install, "provision", json!({}))?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Slots { install } => {
            print_json(&ask(&install, "slots", Value::Null)?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Capture { install, name } => {
            print_json(&ask(&install, "capture", json!({"name": name}))?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::DeleteSlot { install, name } => {
            print_json(&ask(&install, "delete_slot", json!({"name": name}))?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Mount { install, params } => {
            print_json(&ask(&install, "mount", params)?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Wipe { install, params } => {
            print_json(&ask(&install, "wipe", params)?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::SetModList { install, base, list } => {
            let text = std::fs::read_to_string(&list).map_err(|error| CliError::Local(Error::file(Code::Usage, "read", &list, &error)))?;
            let paths: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
            print_json(&ask(&install, "set_mod_list", json!({"base": base, "paths": paths}))?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::DiscardModListEdit { install } => {
            print_json(&ask(&install, "discard_mod_list_edit", Value::Null)?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::ResolveModList { install, keep } => {
            print_json(&ask(&install, "resolve_mod_list", json!({"keep": keep}))?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Schedule { install } => {
            print_json(&ask(&install, "schedule", json!({}))?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::SetSchedule { install, file } => {
            let text = std::fs::read_to_string(&file).map_err(|error| CliError::Local(Error::file(Code::Usage, "read", &file, &error)))?;
            let schedule: Value = serde_json::from_str(&text).map_err(|error| CliError::Local(usage(format!("{} isn't JSON: {error}", file.display()))))?;
            print_json(&ask(&install, "set_schedule", json!({"schedule": schedule}))?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::AbortCountdown { install } => {
            print_json(&ask(&install, "abort_countdown", json!({}))?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::TotChat { install } => {
            let chat = ask(&install, "tot_chat", json!({}))?;
            match chat["kind"].as_str() {
                Some("read") => {
                    for channel in chat["channels"].as_array().into_iter().flatten() {
                        println!("Channel {} (written {}, {} older not shown)", channel["channel"].as_str().unwrap_or_default(), channel["written_at"].as_str().unwrap_or_default(), channel["earlier"]);
                        for message in channel["messages"].as_array().into_iter().flatten() {
                            match message["from"].as_str() {
                                Some(from) => println!("{from}: {}", message["text"].as_str().unwrap_or_default()),
                                None => println!("· {}", message["text"].as_str().unwrap_or_default()),
                            }
                        }
                    }
                    eprintln!("{}", chat["folder"].as_str().unwrap_or_default());
                    Ok(ExitCode::SUCCESS)
                }
                Some("absent") => {
                    eprintln!("ToT Chat has written nothing on this install.");
                    Ok(ExitCode::SUCCESS)
                }
                _ => {
                    eprintln!("ToT Chat's file can't be read: {} ({})", chat["why"].as_str().unwrap_or_default(), chat["file"].as_str().unwrap_or_default());
                    Ok(ExitCode::FAILURE)
                }
            }
        }
        Command::SearchWorkshop { install, text, page } => {
            print_json(&ask(&install, "search_workshop", json!({"text": text, "page": page}))?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::AddWorkshopMod { install, link } => {
            print_json(&ask(&install, "add_workshop_mod", json!({"link": link}))?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Rcon { install, command, confirmed } => {
            print_json(&ask(&install, "rcon_command", json!({"command": command, "confirmed": confirmed}))?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Broadcast { install, message } => {
            print_json(&ask(&install, "broadcast", json!({"message": message}))?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::RconHistory { install } => {
            print_json(&ask(&install, "rcon_history", Value::Null)?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::SetSetting { install, setting, value, value_file } => {
            // A secret is read from its file here and goes only to the Overwatch; it's never printed.
            let value = match (value, value_file) {
                (Some(value), _) => value,
                (None, Some(file)) => std::fs::read_to_string(&file).map_err(|error| CliError::Local(Error::file(Code::Usage, "read", &file, &error)))?.lines().next().unwrap_or_default().to_string(),
                (None, None) => return Err(CliError::Local(usage("set-setting needs --value or --value-file"))),
            };
            print_json(&ask(&install, "set_settings", json!({"changes": [{"setting": setting, "value": value}]}))?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::ResolveSetting { install, setting, keep } => {
            print_json(&ask(&install, "resolve_setting", json!({"setting": setting, "keep": keep}))?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::ReadLog { install, source } => {
            // Piece by piece, as the Logs screen reads it, until the end of what's there now.
            let mut from = Value::Null;
            loop {
                let piece = ask(&install, "read_log", json!({"source": source, "from": from}))?;
                print!("{}", piece["text"].as_str().unwrap_or_default());
                from = piece["place"].clone();
                if piece["more"] != json!(true) {
                    eprintln!("{} ({})", piece["path"].as_str().unwrap_or_default(), if piece["live"] == json!(true) { "live" } else { "not being written" });
                    break;
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::SetLaunch { install, game_port, query_port } => {
            print_json(&ask(&install, "set_launch", json!({"game_port": game_port, "query_port": query_port}))?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::SetRcon { install, enabled, password_file } => {
            // The password is read from its file here and goes only to the Overwatch; it's never
            // printed.
            let password = match password_file {
                None => None,
                Some(file) => {
                    let text = std::fs::read_to_string(&file).map_err(|error| CliError::Local(Error::file(Code::Usage, "read", &file, &error)))?;
                    Some(text.lines().next().unwrap_or_default().trim().to_string())
                }
            };
            print_json(&ask(&install, "set_rcon", json!({"enabled": enabled, "password": password}))?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Serve { install, lay } => {
            // One report on stdout, serving or refused (`daemon::StartReport`); logging goes to
            // stderr and the memoir.
            let mut announced = false;
            let opened = crate::quarters::root().and_then(|root| match lay {
                Some(branch) => crate::slipway::lay(&root, &install, branch).map(|(install, _)| install),
                None => crate::slipway::open(&root, &install),
            });
            let served = opened.and_then(|install| {
                daemon::run(&install, |pipe| {
                    announced = true;
                    daemon::StartReport::Serving {
                        install: install.root().display().to_string(),
                        pipe: pipe.to_string_lossy().into_owned(),
                        pid: std::process::id(),
                        version: crate::protocol::OVERWATCH_VERSION.into(),
                    }
                    .say();
                })
            });
            if let Err(error) = &served
                && !announced
            {
                daemon::StartReport::Refused(error.wire().clone()).say();
            }
            served.map_err(CliError::Local)?;
            Ok(ExitCode::SUCCESS)
        }
    });
    outcome.unwrap_or_else(|error| {
        eprintln!("error[{}]: {error}", error.code());
        if error.is_usage() {
            eprintln!("\n{USAGE}");
            ExitCode::from(2)
        } else if [crate::protocol::code::START_FAILED, crate::protocol::code::RESTART_START_FAILED].contains(&error.code()) {
            ExitCode::from(START_FAILED)
        } else if error.code() == crate::protocol::code::RESTART_HALTED {
            ExitCode::from(UNVERIFIED)
        } else {
            ExitCode::FAILURE
        }
    })
}

/// A CLI error can come from local argument/install work or from the Overwatch's conduit.
enum CliError {
    Local(Error),
    Conduit(ConduitError),
}

impl CliError {
    fn code(&self) -> &str {
        match self {
            CliError::Local(error) => error.code().as_str(),
            CliError::Conduit(error) => &error.code,
        }
    }

    fn is_usage(&self) -> bool {
        matches!(self, CliError::Local(error) if error.code() == Code::Usage)
    }
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CliError::Local(error) => error.fmt(f),
            CliError::Conduit(error) => error.fmt(f),
        }
    }
}

impl From<ConduitError> for CliError {
    fn from(error: ConduitError) -> Self {
        CliError::Conduit(error)
    }
}

fn ask(path: &std::path::Path, method: &str, params: Value) -> std::result::Result<Value, CliError> {
    converse(path, |mut client| async move { client.call(method, params).await })
}

/// Asks for a long operation and waits for its `op_done`, however long that takes: the
/// Overwatch decides when it's over, never a clock here. Returns its outcome. A restart's
/// progress is its stop's and its start's, followed by the `op_id`s the snapshot's `restart`
/// names. An operation joined may have ended already, so `op_status` is asked first.
fn see_through(path: &std::path::Path, method: &str, params: Value) -> std::result::Result<Value, CliError> {
    converse(path, |mut client| async move {
        let started = client.call(method, params).await?;
        // What a start goes ahead despite, said before it's waited on.
        for warning in started["warnings"].as_array().into_iter().flatten() {
            eprintln!("warning[{}]: {}", warning["code"].as_str().unwrap_or("?"), warning["message"].as_str().unwrap_or(""));
        }
        let op_id = started["op_id"].clone();
        if started["joined"] == json!(true) {
            let status = client.call("op_status", json!({"op_id": op_id})).await?;
            if !status["outcome"].is_null() {
                return finished(&status["outcome"]);
            }
        }
        let mut followed = vec![op_id.clone()];
        let mut told = None;
        loop {
            let (event, data) = client.next_event().await?;
            if event == SNAPSHOT_EVENT && data["restart"]["op_id"] == op_id {
                for half in [&data["restart"]["stop"], &data["restart"]["start"]] {
                    if !half.is_null() && !followed.contains(half) {
                        followed.push(half.clone());
                    }
                }
                continue;
            }
            if !followed.contains(&data["op_id"]) {
                continue;
            }
            match event.as_str() {
                "op_done" if data["op_id"] != op_id => {}
                "op_progress" => {
                    // On stderr, and only when it changes: stdout carries the outcome alone.
                    let progress = (data["acknowledged"].clone(), data["stage"].clone(), data["activity"].clone());
                    if told.as_ref() != Some(&progress) {
                        eprintln!("{}", progress_line(&data));
                        told = Some(progress);
                    }
                }
                "op_done" => return finished(&data["outcome"]),
                _ => {}
            }
        }
    })
}

/// An operation's outcome: its result, or the typed error it ended with.
fn finished(outcome: &Value) -> std::result::Result<Value, ConduitError> {
    if let Some(error) = outcome.get("err") {
        return Err(serde_json::from_value(error.clone()).map_err(|error| {
            ConduitError::new(conduit_code::INTERNAL, format!("The Overwatch's error outcome can't be read: {error}"))
        })?);
    }
    outcome.get("ok").cloned().ok_or_else(|| ConduitError::new(conduit_code::INTERNAL, "The Overwatch's outcome holds neither ok nor err"))
}

/// `stopping: the server took the stop; CPU moving, I/O still`, or
/// `starting: identifying; CPU moving, I/O moving`.
fn progress_line(progress: &Value) -> String {
    let doing = if progress["kind"] == json!("start") {
        format!("starting: {}", progress["stage"].as_str().unwrap_or("under way"))
    } else if progress["acknowledged"] == json!(true) {
        "stopping: the server took the stop".to_string()
    } else {
        "stopping: waiting for the server to take the stop".to_string()
    };
    let moving = |moved: &Value| if *moved == json!(true) { "moving" } else { "still" };
    let activity = &progress["activity"];
    if activity.is_null() {
        return doing;
    }
    format!("{doing}; CPU {}, I/O {}", moving(&activity["cpu"]), moving(&activity["io"]))
}

/// Connects to the install's Overwatch as an operator and runs `talk` on the connection.
fn converse<F, T>(path: &std::path::Path, talk: impl FnOnce(Client) -> F) -> std::result::Result<T, CliError>
where
    F: std::future::Future<Output = std::result::Result<T, ConduitError>>,
{
    // A laid install, still waiting for its server, is talked to as any other.
    let install = crate::quarters::root().and_then(|root| crate::slipway::open(&root, path)).map_err(CliError::Local)?;
    let pipe = install.overwatch_pipe_name().map_err(CliError::Local)?;
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|error| {
        CliError::Local(Error::new(Code::OsCall, format!("Can't start the CLI's runtime: {error}")))
    })?;
    runtime.block_on(async {
        let (client, _) = Client::connect(&pipe, "DLO", Role::Operator).await?;
        talk(client).await
    }).map_err(CliError::Conduit)
}

fn print_json(value: &Value) -> std::result::Result<(), CliError> {
    // Output is a client boundary: if encoding ever fails, report an internal error rather
    // than print a partial snapshot and claim success.
    let text = serde_json::to_string_pretty(value).map_err(|error| {
        CliError::Conduit(ConduitError::new(conduit_code::INTERNAL, format!("Can't print the Overwatch's reply: {error}")))
    })?;
    println!("{text}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    #[test]
    fn parses_status_with_an_install() {
        assert_eq!(
            parse(args(&["status", "--install", r"C:\Conan"])).expect("parse"),
            Command::Status { install: PathBuf::from(r"C:\Conan") }
        );
        assert_eq!(parse(args(&["--help"])).expect("parse"), Command::Help);
        assert_eq!(
            parse(args(&["adopt", "--install", r"C:\Conan", "--pid", "100", "--created", "2026-10-25T00:00:00.0000000Z"])).expect("parse"),
            Command::Adopt { install: PathBuf::from(r"C:\Conan"), pid: 100, created: "2026-10-25T00:00:00.0000000Z".into() }
        );
        assert_eq!(parse(args(&["stop", "--install", r"C:\Conan"])).expect("parse"), Command::Stop { install: PathBuf::from(r"C:\Conan") });
        assert_eq!(parse(args(&["start", "--install", r"C:\Conan"])).expect("parse"), Command::Start { install: PathBuf::from(r"C:\Conan") });
        assert_eq!(parse(args(&["preflight", "--install", r"C:\Conan"])).expect("parse"), Command::Preflight { install: PathBuf::from(r"C:\Conan") });
        assert_eq!(parse(args(&["restart", "--install", r"C:\Conan"])).expect("parse"), Command::Restart { install: PathBuf::from(r"C:\Conan") });
        assert_eq!(
            parse(args(&["op-status", "--op-id", "restart-1", "--install", r"C:\Conan"])).expect("parse"),
            Command::OpStatus { install: PathBuf::from(r"C:\Conan"), op_id: "restart-1".into() }
        );
    }

    #[test]
    fn parses_scuttle_and_dismiss_restore() {
        assert_eq!(
            parse(args(&["scuttle", "--install", "a", "--pid", "7", "--created", "2026-11-18T00:00:00.0000000Z"])).expect("parse"),
            Command::Scuttle { install: "a".into(), pid: 7, created: "2026-11-18T00:00:00.0000000Z".into() }
        );
        assert_eq!(parse(args(&["dismiss-restore", "--install", "a"])).expect("parse"), Command::DismissRestore { install: "a".into() });
        for bad in [&["scuttle", "--install", "a"][..], &["scuttle", "--install", "a", "--pid", "0", "--created", "x"][..], &["dismiss-restore"][..]] {
            assert_eq!(parse(args(bad)).expect_err("usage").code(), Code::Usage, "{bad:?}");
        }
    }

    #[test]
    fn parses_the_hold_s_commands() {
        assert_eq!(parse(args(&["slots", "--install", r"C:\Conan"])).expect("parse"), Command::Slots { install: r"C:\Conan".into() });
        assert_eq!(
            parse(args(&["capture", "--name", "dev world", "--install", r"C:\Conan"])).expect("parse"),
            Command::Capture { install: r"C:\Conan".into(), name: "dev world".into() }
        );
        assert_eq!(
            parse(args(&["delete-slot", "--install", r"C:\Conan", "--name", "dev world"])).expect("parse"),
            Command::DeleteSlot { install: r"C:\Conan".into(), name: "dev world".into() }
        );
        let Command::Mount { params, .. } = parse(args(&["mount", "--install", "a", "--conan-backup", "game_0_backup_1.db", "--accept-other-build"])).expect("parse") else {
            panic!("a mount");
        };
        assert_eq!(params, json!({"slot": null, "conan_backup": "game_0_backup_1.db", "archived": null, "path": null, "accept_damaged_world": false, "accept_damaged_source": false, "accept_other_build": true}));
        let Command::Wipe { params, .. } = parse(args(&["wipe", "--install", "a", "--delete-rolling-backups"])).expect("parse") else { panic!("a wipe") };
        assert_eq!(params, json!({"delete_rolling_backups": true, "accept_damaged_world": false}));
        for bad in [
            &["capture", "--install", "a"][..],
            &["capture", "--name", "x"][..],
            &["mount", "--install", "a"][..],
            &["mount", "--install", "a", "--slot", "x", "--conan-backup", "y"][..],
            &["mount", "--install", "a", "--slot", "x", "--slot", "y"][..],
            &["wipe", "--install", "a", "--accept-damaged-world", "--accept-damaged-world"][..],
            &["wipe", "--install", "a", "--force"][..],
        ] {
            assert_eq!(parse(args(bad)).expect_err("usage").code(), Code::Usage, "{bad:?}");
        }
    }

    #[test]
    fn the_mod_list_commands_parse() {
        assert_eq!(
            parse(args(&["set-mod-list", "--install", "a", "--base", "absent", "--list", "mods.txt"])).expect("parse"),
            Command::SetModList { install: "a".into(), base: "absent".into(), list: "mods.txt".into() }
        );
        assert_eq!(parse(args(&["discard-mod-list-edit", "--install", "a"])).expect("parse"), Command::DiscardModListEdit { install: "a".into() });
        assert_eq!(
            parse(args(&["add-workshop-mod", "--install", "a", "--link", "864199675"])).expect("parse"),
            Command::AddWorkshopMod { install: "a".into(), link: "864199675".into() }
        );
        assert_eq!(
            parse(args(&["rcon", "--install", "a", "--command", "sql select 1", "--confirmed"])).expect("parse"),
            Command::Rcon { install: "a".into(), command: "sql select 1".into(), confirmed: true }
        );
        assert_eq!(
            parse(args(&["set-rcon", "--install", "a", "--enabled", "true", "--password-file", "pw.txt"])).expect("parse"),
            Command::SetRcon { install: "a".into(), enabled: true, password_file: Some("pw.txt".into()) }
        );
        assert_eq!(parse(args(&["set-rcon", "--install", "a", "--enabled", "yes"])).expect_err("usage").code(), Code::Usage);
        assert_eq!(
            parse(args(&["set-setting", "--install", "a", "--setting", "region", "--value", "0"])).expect("parse"),
            Command::SetSetting { install: "a".into(), setting: "region".into(), value: Some("0".into()), value_file: None }
        );
        assert_eq!(parse(args(&["set-setting", "--install", "a", "--setting", "region"])).expect_err("no value").code(), Code::Usage);
        assert_eq!(
            parse(args(&["set-launch", "--install", "a", "--game-port", "7787", "--query-port", "27025"])).expect("parse"),
            Command::SetLaunch { install: "a".into(), game_port: 7787, query_port: 27025 }
        );
        assert_eq!(parse(args(&["set-launch", "--install", "a", "--game-port", "70000", "--query-port", "1"])).expect_err("port").code(), Code::Usage);
        assert_eq!(
            parse(args(&["broadcast", "--install", "a", "--message", "Restart in 5"])).expect("parse"),
            Command::Broadcast { install: "a".into(), message: "Restart in 5".into() }
        );
        assert_eq!(
            parse(args(&["resolve-mod-list", "--install", "a", "--keep", "file"])).expect("parse"),
            Command::ResolveModList { install: "a".into(), keep: "file".into() }
        );
        for bad in [
            &["set-mod-list", "--install", "a", "--base", "b"][..],
            &["set-mod-list", "--install", "a", "--list", "l"][..],
            &["resolve-mod-list", "--install", "a", "--keep", "mine"][..],
            &["resolve-mod-list", "--install", "a"][..],
        ] {
            assert_eq!(parse(args(bad)).expect_err("usage").code(), Code::Usage, "{bad:?}");
        }
    }

    #[test]
    fn malformed_command_lines_are_usage_errors() {
        for words in [
            &[][..],
            &["status"][..],
            &["status", "--install"][..],
            &["status", "--install", "a", "--install", "b"][..],
            &["status", "--force"][..],
            &["serve"][..],
            &["serve", "--install"][..],
            &["stop"][..],
            &["stop", "--install", "a", "--now"][..],
            &["force-stop", "--install", "a", "--pid", "1", "--created", "x"][..],
            &["preflight"][..],
            &["start"][..],
            &["start", "--install", "a", "--now"][..],
            &["preflight", "--install", "a", "--clear"][..],
            &["restart"][..],
            &["restart", "--install", "a", "--now"][..],
            &["op-status", "--install", "a"][..],
            &["op-status", "--op-id", "x"][..],
            &["op-status", "--install", "a", "--op-id", ""][..],
            &["op-status", "--install", "a", "--op-id", "x", "--op-id", "y"][..],
            &["reboot", "--install", "a"][..],
            &["adopt", "--install", "a", "--pid", "0", "--created", "now"][..],
            &["adopt", "--install", "a", "--pid", "1"][..],
            &["adopt", "--install", "a", "--pid", "1", "--created", "now", "--pid", "2"][..],
        ] {
            assert_eq!(parse(args(words)).expect_err("should fail").code(), Code::Usage, "{words:?}");
        }
    }
}
