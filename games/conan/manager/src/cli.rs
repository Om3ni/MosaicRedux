//! The command line: `serve` runs the manager; every other command asks that manager over
//! its pipe. It decides nothing about the server (`gui-plumbing.md` §1–2).

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use mosaic_core::conduit::client::Client;
use mosaic_core::conduit::{Error as ConduitError, Role, code as conduit_code};
use serde_json::{Value, json};

use crate::daemon;
use crate::error::{Code, Error, Result};
use crate::install::Install;

pub const USAGE: &str = "\
Usage: mosaic-conan status --install <folder>
       mosaic-conan adopt --install <folder> --pid <number> --created <time>
       mosaic-conan serve --install <folder>

  serve    Run as this install's manager until Ctrl+C. Refused if another
           manager already holds the install, or if run as administrator.
           Doesn't touch the server.
  status   Print the running manager's current snapshot as JSON. Requires serve.
  adopt    Ask the manager to adopt the Foreign server identified by the PID and
           creation time printed in status. Requires serve.

Exit codes: 0 success; 1 manager or install error; 2 usage.";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Status { install: PathBuf },
    Adopt { install: PathBuf, pid: u32, created: String },
    Serve { install: PathBuf },
    Help,
}

pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Command> {
    let mut args = args.into_iter();
    match args.next() {
        None => Err(usage("No command given")),
        Some(word) if word == "--help" || word == "-h" || word == "help" => Ok(Command::Help),
        Some(word) if word == "status" => Ok(Command::Status { install: install_argument("status", args)? }),
        Some(word) if word == "adopt" => adopt_arguments(args),
        Some(word) if word == "serve" => Ok(Command::Serve { install: install_argument("serve", args)? }),
        Some(word) => {
            let shown = word.to_string_lossy();
            Err(usage(format!("Unknown command {shown}")).with("command", shown))
        }
    }
}

fn adopt_arguments(mut args: impl Iterator<Item = OsString>) -> Result<Command> {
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
    Ok(Command::Adopt {
        install: install.ok_or_else(|| usage("adopt needs --install <folder>"))?,
        pid: pid.ok_or_else(|| usage("adopt needs --pid <number>"))?,
        created: created.ok_or_else(|| usage("adopt needs --created <time>"))?,
    })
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
        Command::Serve { install } => {
            let install = Install::open(&install).map_err(CliError::Local)?;
            daemon::run(&install, |pipe| {
                // One line on stdout says the manager is reachable; logging goes to stderr.
                println!("serving {} on {}", install.root().display(), pipe.to_string_lossy());
            }).map_err(CliError::Local)?;
            Ok(ExitCode::SUCCESS)
        }
    });
    outcome.unwrap_or_else(|error| {
        eprintln!("error[{}]: {error}", error.code());
        if error.is_usage() {
            eprintln!("\n{USAGE}");
            ExitCode::from(2)
        } else {
            ExitCode::FAILURE
        }
    })
}

/// A CLI error can come from local argument/install work or from the manager's conduit.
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
    let install = Install::open(path).map_err(CliError::Local)?;
    let pipe = install.manager_pipe_name().map_err(CliError::Local)?;
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|error| {
        CliError::Local(Error::new(Code::OsCall, format!("Can't start the CLI's runtime: {error}")))
    })?;
    runtime.block_on(async {
        let (mut client, _) = Client::connect(&pipe, "mosaic-conan", Role::Operator).await?;
        client.call(method, params).await
    }).map_err(CliError::Conduit)
}

fn print_json(value: &Value) -> std::result::Result<(), CliError> {
    // Output is a client boundary: if encoding ever fails, report an internal error rather
    // than print a partial snapshot and claim success.
    let text = serde_json::to_string_pretty(value).map_err(|error| {
        CliError::Conduit(ConduitError::new(conduit_code::INTERNAL, format!("Can't print the manager's reply: {error}")))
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
            &["adopt", "--install", "a", "--pid", "0", "--created", "now"][..],
            &["adopt", "--install", "a", "--pid", "1"][..],
            &["adopt", "--install", "a", "--pid", "1", "--created", "now", "--pid", "2"][..],
        ] {
            assert_eq!(parse(args(words)).expect_err("should fail").code(), Code::Usage, "{words:?}");
        }
    }
}
