//! The command line: parses arguments, runs the command, prints the result. It decides
//! nothing about the server; the survey supplies every fact it prints.

use std::ffi::OsString;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;

use crate::census::Role;
use crate::daemon;
use crate::error::{Code, Error, Result};
use crate::install::{CONTROL_WINDOW_CLASS, Install};
use crate::os::endpoint::{Endpoint, Protocol};
use crate::os::window::TopWindow;
use crate::survey::{self, Survey, Surveyed};

pub const USAGE: &str = "\
Usage: mosaic-conan status --install <folder>
       mosaic-conan serve --install <folder>

  serve    Run as this install's manager until Ctrl+C. Refused if another
           manager already holds the install, or if run as administrator.
           Doesn't touch the server.
  status   Read-only facts about the processes running from a Conan install:
           identity, parent, CPU and I/O, windows, ports, and whether a Mosaic
           manager holds the install. Starts, stops and changes nothing.

Exit codes: 0 requested facts read; 1 error; 2 usage; 3 incomplete (a named
server candidate or a fact about an identified process couldn't be inspected).";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Status { install: PathBuf },
    Serve { install: PathBuf },
    Help,
}

pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Command> {
    let mut args = args.into_iter();
    match args.next() {
        None => Err(usage("No command given")),
        Some(word) if word == "--help" || word == "-h" || word == "help" => Ok(Command::Help),
        Some(word) if word == "status" => Ok(Command::Status { install: install_argument("status", args)? }),
        Some(word) if word == "serve" => Ok(Command::Serve { install: install_argument("serve", args)? }),
        Some(word) => {
            let shown = word.to_string_lossy();
            Err(usage(format!("Unknown command {shown}")).with("command", shown))
        }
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
    let outcome = parse(args).and_then(|command| match command {
        Command::Help => {
            println!("{USAGE}");
            Ok(ExitCode::SUCCESS)
        }
        Command::Status { install } => {
            let survey = survey::take(&Install::open(&install)?)?;
            println!("{}", render(&survey).join("\n"));
            Ok(if survey.is_complete() { ExitCode::SUCCESS } else { ExitCode::from(3) })
        }
        Command::Serve { install } => {
            let install = Install::open(&install)?;
            daemon::run(&install, |pipe| {
                // One line on stdout says the manager is reachable; logging goes to stderr.
                println!("serving {} on {}", install.root().display(), pipe.to_string_lossy());
            })?;
            Ok(ExitCode::SUCCESS)
        }
    });
    outcome.unwrap_or_else(|error| {
        eprintln!("error[{}]: {error}", error.code().as_str());
        if error.code() == Code::Usage {
            eprintln!("\n{USAGE}");
            ExitCode::from(2)
        } else {
            ExitCode::FAILURE
        }
    })
}

/// The survey as lines of text.
pub fn render(survey: &Survey) -> Vec<String> {
    let manager = if survey.manager_present {
        "a Mosaic manager holds this install"
    } else {
        "no Mosaic manager holds this install"
    };
    let mut lines = vec![
        format!("Install   {}", survey.install.display()),
        format!("Manager   {manager} (mutex {})", survey.manager_mutex.to_string_lossy()),
        String::new(),
    ];
    if survey.residents.is_empty() {
        lines.push("No process was identified from this install.".into());
    } else {
        lines.push(format!("Processes identified from this install: {}", survey.residents.len()));
        for resident in &survey.residents {
            lines.push(String::new());
            lines.extend(render_resident(resident));
        }
    }
    if !survey.suspects.is_empty() {
        lines.push(String::new());
        lines.push("INCOMPLETE: a server from this install can't be ruled out.".into());
        for blind in &survey.suspects {
            lines.push(format!(
                "  PID {} is named {} but can't be inspected: {}",
                blind.pid,
                blind.image_name.to_string_lossy(),
                blind.reason
            ));
        }
    }
    if survey.residents.iter().any(|resident| !resident.vitals.is_complete() || resident.windows.is_err() || resident.endpoints.is_err()) {
        lines.push(String::new());
        lines.push("INCOMPLETE: one or more facts about an identified process couldn't be read.".into());
    }
    if !survey.uninspected.is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "{} other process(es) can't be inspected by this user (services and other accounts); none is named like a Conan server.",
            survey.uninspected.len()
        ));
    }
    lines
}

fn render_resident(resident: &Surveyed) -> Vec<String> {
    let role = match resident.role {
        Role::Server => "server",
        Role::Stub => "stub",
        Role::Other => "other",
    };
    let parent = match (resident.role, resident.started_by_stub) {
        (Role::Server, true) => format!("started by the stub (PID {})", resident.parent),
        (Role::Server, false) => format!("parent PID {}, not a stub from this install", resident.parent),
        _ => format!("parent PID {}", resident.parent),
    };
    let indent = "          ";
    let mut lines = vec![
        format!("  {role:<6}  PID {}, created {}, {parent}", resident.identity.pid, resident.identity.created),
        format!("{indent}{}", resident.identity.image.display()),
    ];
    match &resident.vitals.cpu {
        Ok(cpu) => {
            lines.push(format!(
                "{indent}CPU {} (user {}, kernel {})",
                seconds(cpu.user + cpu.kernel),
                seconds(cpu.user),
                seconds(cpu.kernel)
            ));
        }
        Err(error) => lines.push(format!("{indent}CPU unreadable: {error}")),
    }
    match &resident.vitals.io {
        Ok(io) => {
            lines.push(format!(
                "{indent}I/O read {}, written {}, other {}",
                bytes(io.read_bytes),
                bytes(io.write_bytes),
                bytes(io.other_bytes)
            ));
        }
        Err(error) => lines.push(format!("{indent}I/O unreadable: {error}")),
    }
    match &resident.vitals.exited {
        Ok(true) => lines.push(format!("{indent}exited while being surveyed")),
        Ok(false) => {}
        Err(error) => lines.push(format!("{indent}exit state unreadable: {error}")),
    }
    match &resident.windows {
        Ok(windows) => {
            if resident.role == Role::Server {
                lines.push(format!("{indent}control window: {}", control_window(windows)));
            }
            lines.push(format!("{indent}top-level windows: {}", windows.len()));
        }
        Err(error) => lines.push(format!("{indent}windows unreadable: {error}")),
    }
    match &resident.endpoints {
        Ok(endpoints) => lines.push(format!("{indent}ports: {}", ports(endpoints))),
        Err(error) => lines.push(format!("{indent}ports unreadable: {error}")),
    }
    lines
}

fn control_window(windows: &[TopWindow]) -> String {
    match windows.iter().find(|window| window.class == CONTROL_WINDOW_CLASS) {
        Some(window) => {
            format!("present (\"{}\", {})", window.title, if window.visible { "visible" } else { "hidden" })
        }
        None => "absent".into(),
    }
}

fn ports(endpoints: &[Endpoint]) -> String {
    if endpoints.is_empty() {
        return "none".into();
    }
    let shown: Vec<String> = endpoints
        .iter()
        .map(|endpoint| {
            let protocol = if endpoint.protocol == Protocol::Udp { "UDP" } else { "TCP listening" };
            format!("{protocol} {}", SocketAddr::new(endpoint.address, endpoint.port))
        })
        .collect();
    shown.join(", ")
}

/// 100 ns ticks as seconds, to the millisecond.
fn seconds(ticks: u64) -> String {
    format!("{}.{:03} s", ticks / 10_000_000, ticks % 10_000_000 / 10_000)
}

fn bytes(count: u64) -> String {
    const UNITS: [&str; 4] = ["KiB", "MiB", "GiB", "TiB"];
    if count < 1024 {
        return format!("{count} B");
    }
    let mut value = count as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::census::Blind;
    use crate::identity::{CreationTime, ProcessIdentity};
    use crate::os::process::Io;
    use crate::vitals::{CpuTime, Vitals};

    fn args(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    fn surveyed_server() -> Survey {
        Survey {
            install: PathBuf::from(r"C:\Conan"),
            manager_mutex: OsString::from("test-mutex"),
            manager_present: false,
            residents: vec![Surveyed {
                identity: ProcessIdentity {
                    pid: 100,
                    image: PathBuf::from(r"C:\Conan\ConanSandbox\Binaries\Win64\ConanSandboxServer-Win64-Shipping.exe"),
                    created: CreationTime::from_filetime(116_444_736_000_000_000),
                },
                parent: 80,
                role: Role::Server,
                started_by_stub: false,
                vitals: Vitals {
                    cpu: Ok(CpuTime { kernel: 10_000_000, user: 20_000_000 }),
                    io: Ok(Io::default()),
                    exited: Ok(false),
                },
                windows: Ok(Vec::new()),
                endpoints: Ok(Vec::new()),
            }],
            suspects: Vec::new(),
            uninspected: Vec::new(),
        }
    }

    #[test]
    fn parses_status_with_an_install() {
        assert_eq!(
            parse(args(&["status", "--install", r"C:\Conan"])).expect("parse"),
            Command::Status { install: PathBuf::from(r"C:\Conan") }
        );
        assert_eq!(parse(args(&["--help"])).expect("parse"), Command::Help);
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
        ] {
            assert_eq!(parse(args(words)).expect_err("should fail").code(), Code::Usage, "{words:?}");
        }
    }

    #[test]
    fn formats_quantities() {
        assert_eq!(seconds(12_345_678), "1.234 s");
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(1536), "1.5 KiB");
        assert_eq!(bytes(5 * 1024 * 1024 * 1024), "5.0 GiB");
    }

    #[test]
    fn an_unreadable_exit_state_keeps_cpu_and_io_visible_but_marks_facts_incomplete() {
        let mut survey = surveyed_server();
        survey.residents[0].vitals.exited = Err(Error::new(Code::OsCall, "wait denied"));
        assert!(!survey.is_complete());
        let output = render(&survey).join("\n");
        assert!(output.contains("CPU 3.000 s"));
        assert!(output.contains("I/O read 0 B"));
        assert!(output.contains("exit state unreadable: wait denied"));
        assert!(output.contains("INCOMPLETE: one or more facts"));
        assert!(!output.contains("CPU unreadable"));
    }

    #[test]
    fn each_unreadable_process_fact_makes_the_survey_incomplete() {
        assert!(surveyed_server().is_complete());

        let mut survey = surveyed_server();
        survey.residents[0].vitals.cpu = Err(Error::new(Code::OsCall, "cpu denied"));
        assert!(!survey.is_complete());

        let mut survey = surveyed_server();
        survey.residents[0].vitals.io = Err(Error::new(Code::OsCall, "io denied"));
        assert!(!survey.is_complete());

        let mut survey = surveyed_server();
        survey.residents[0].windows = Err(Error::new(Code::OsCall, "windows denied"));
        assert!(!survey.is_complete());

        let mut survey = surveyed_server();
        survey.residents[0].endpoints = Err(Error::new(Code::OsCall, "ports denied"));
        assert!(!survey.is_complete());
    }

    #[test]
    fn an_uninspectable_server_candidate_never_produces_an_absence_claim() {
        let mut survey = surveyed_server();
        survey.residents.clear();
        survey.suspects.push(Blind {
            pid: 200,
            image_name: OsString::from("ConanSandboxServer.exe"),
            reason: Error::new(Code::OsCall, "access denied"),
        });
        assert!(!survey.is_complete());
        let output = render(&survey).join("\n");
        assert!(output.contains("No process was identified from this install."));
        assert!(output.contains("INCOMPLETE: a server from this install can't be ruled out."));
        assert!(!output.contains("No process is running"));
    }
}
