//! SteamCMD, Mosaic's own copy for one install, in that install's data folder
//! (`conan-mods.md`, A4 opening, item 2; `conan-automation.md`, A4.2 opening). Never the frozen
//! app's, never Funcom's launcher's (`CLAUDE.md` §12). It's run only once Windows trusts its
//! signature and the signer is Valve (A4.2 opening, item 4). What it says about the server app
//! is read from its own `app_info_print` output (`docs/evidence/conan-branches-2026-11-19.md` §4).

use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use crate::error::{Code, Error, Result};
use crate::keyvalues;
use crate::os::signature::{self, Signed};
use crate::quarters::Quarters;
use crate::standing_orders::Branch;

/// The server app (`docs/evidence/conan-mods.md` finding 4).
pub const SERVER_APP: &str = "443030";
/// The signers whose SteamCMD is run: Valve's certificates' display names. The zip's copy is
/// signed `CN=Valve`; the copy SteamCMD updates itself to is signed `CN=Valve Corp.`
/// (`docs/evidence/conan-branches-2026-11-19.md` §5). No other name is taken.
const SIGNERS: [&str; 2] = ["Valve", "Valve Corp."];

/// Where the install's SteamCMD lives.
pub fn program(quarters: &Quarters) -> PathBuf {
    quarters.path("steamcmd").join("steamcmd.exe")
}

/// Whether any process runs from this install's own SteamCMD folder, found by its program's
/// final path, never its name. "The SteamCMD Mosaic started has exited" isn't "SteamCMD is done":
/// one that updates itself carries the work on in another process
/// (`docs/evidence/conan-steamcmd-relaunch-2026-12-23.md`). The whole folder counts, since an
/// update renames `steamcmd.exe` while it runs. A process named `steamcmd.exe` that can't be
/// inspected counts as running: unknown is never idle.
pub fn running(quarters: &Quarters) -> Result<bool> {
    let folder = quarters.path("steamcmd");
    match std::fs::metadata(&folder) {
        Ok(_) => {}
        // No folder, nothing can run from it.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(Error::file(Code::DataFolder, "read", &folder, &error)),
    }
    let folder = crate::os::path::final_path(&folder)?;
    let observed: Vec<_> = crate::os::process::list()?.into_iter().filter_map(crate::census::observe).collect();
    Ok(runs_from(&folder, &observed))
}

/// The rule of `running`, apart from the machine.
fn runs_from<H>(folder: &Path, observed: &[crate::census::Observed<H>]) -> bool {
    observed.iter().any(|seen| match seen {
        crate::census::Observed::Located { image, .. } => image.starts_with(folder),
        crate::census::Observed::Blind(blind) => blind.image_name.eq_ignore_ascii_case("steamcmd.exe"),
    })
}

/// The install's SteamCMD, once it's there and Windows trusts its signature as Valve's.
pub fn ready(quarters: &Quarters) -> Result<PathBuf> {
    let program = program(quarters);
    if !program.is_file() {
        return Err(Error::new(Code::SteamcmdMissing, format!("SteamCMD isn't set up for this install ({} is missing)", program.display())).with("path", program.display()));
    }
    match signature::of(&program) {
        Signed::By(name) if SIGNERS.contains(&name.as_str()) => Ok(program),
        Signed::By(name) => Err(Error::new(Code::SteamcmdUntrusted, format!("{} is signed by {name}, not by Valve; it isn't run", program.display())).with("signer", name)),
        Signed::Untrusted(result) => Err(Error::new(Code::SteamcmdUntrusted, format!("Windows doesn't trust {}'s signature (0x{:08x}); it isn't run", program.display(), result as u32)).with("result", result)),
    }
}

/// The arguments of a start's update (`conan-automation.md`, A4.2c's contract, item 1): the
/// install's server to the plan's build on the branch, when there's one, then every Workshop
/// item, each with `validate`, as Funcom's launcher does. An install folder whose path SteamCMD
/// would split is refused, never quoted into something else.
pub fn download_arguments(install: &Path, branch: Branch, plan: &crate::refit::Plan) -> Result<Vec<String>> {
    let folder = install.display().to_string();
    if folder.chars().any(|c| c.is_whitespace() || c == '"') {
        return Err(Error::new(Code::SpawnFailed, format!("SteamCMD can't be given the install folder {folder} as one word")).with("path", &folder));
    }
    let mut arguments = vec!["+force_install_dir".to_string(), folder, "+login".into(), "anonymous".into()];
    if plan.server.is_some() {
        arguments.extend(["+app_update".into(), SERVER_APP.into(), "-beta".into(), branch.steam_name().into(), "validate".into()]);
    }
    for id in &plan.workshop {
        arguments.extend(["+workshop_download_item".into(), "440900".into(), id.clone(), "validate".into()]);
    }
    arguments.push("+quit".into());
    Ok(arguments)
}

/// The arguments that ask for the server app's info, anonymously, touching no install.
pub fn app_info_arguments() -> [&'static str; 7] {
    ["+login", "anonymous", "+app_info_update", "1", "+app_info_print", SERVER_APP, "+quit"]
}

/// The latest build of `branch`, from what `app_info_print` printed.
pub fn latest_build(output: &str, branch: Branch) -> Result<String> {
    let unreadable = |why: String| Error::new(Code::SteamcmdOutput, format!("SteamCMD's app info can't be read: {why}"));
    let app = keyvalues::block_in_output(output, SERVER_APP)
        .ok_or_else(|| unreadable(format!("it printed no app {SERVER_APP}")))?
        .map_err(|malformed| unreadable(format!("expected {} at byte {}", malformed.expected, malformed.at)))?;
    let name = branch.steam_name();
    let build = app.text(&["depots", "branches", name, "buildid"]).ok_or_else(|| unreadable(format!("it names no branch {name}")).with("branch", name))?;
    if build.is_empty() || !build.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(unreadable(format!("branch {name}'s build id {build:?} isn't a number")));
    }
    Ok(build.to_string())
}

/// Valve's SteamCMD for Windows (A4.2 opening, item 4).
const DOWNLOAD_HOST: &str = "steamcdn-a.akamaihd.net";
const DOWNLOAD_PATH: &str = "/client/installer/steamcmd.zip";
/// The most of the zip read: it was 774,825 bytes on 2026-11-19.
const MOST_ZIP: usize = 16 * 1024 * 1024;
/// The most of SteamCMD's output kept from one run; app info was 14 KB.
const MOST_OUTPUT: u64 = 4 * 1024 * 1024;
/// How long each try of a check is given before its SteamCMD is ended and tried again: the user's
/// 2, 5 and 7 minutes (`conan-automation.md`, amendment of 2026-11-20, item 2). Only ever a
/// check, which writes nothing to the install.
pub const CHECK_TRIES: [Duration; 3] = [Duration::from_secs(120), Duration::from_secs(300), Duration::from_secs(420)];
/// How often a running try is looked at: a looking clock only.
const LOOK_EVERY: Duration = Duration::from_millis(250);
/// No console window for SteamCMD.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// What the fetch kept: the program and what it was fetched as, for the journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    pub program: PathBuf,
    pub zip_bytes: usize,
    pub zip_sha1: String,
}

/// Fetches SteamCMD from Valve into the install's data folder, unpacks it with Windows' own
/// `tar.exe`, and keeps it only if `ready` trusts it; otherwise it's removed and refused.
pub fn fetch(quarters: &Quarters) -> Result<Fetched> {
    let program = program(quarters);
    let folder = program.parent().map(Path::to_path_buf).unwrap_or_else(|| quarters.path("steamcmd"));
    std::fs::create_dir_all(&folder).map_err(|error| Error::file(Code::DataFolder, "create", &folder, &error))?;
    let answer = crate::os::web::ask(DOWNLOAD_HOST, DOWNLOAD_PATH, crate::os::web::Ask::Get, MOST_ZIP)?;
    if answer.status != 200 {
        return Err(Error::new(Code::SteamcmdMissing, format!("Valve's SteamCMD download answered {}", answer.status)).with("status", answer.status));
    }
    let zip = folder.join("steamcmd.zip");
    crate::os::file::replace(&zip, &answer.body)?;
    let tar = tar_program()?;
    let unpacked = Command::new(&tar).arg("-xf").arg(&zip).arg("-C").arg(&folder).creation_flags(CREATE_NO_WINDOW).status();
    let _ = std::fs::remove_file(&zip);
    match unpacked {
        Ok(status) if status.success() => {}
        Ok(status) => return Err(Error::new(Code::SteamcmdMissing, format!("tar.exe couldn't unpack SteamCMD's zip ({status})"))),
        Err(error) => return Err(Error::new(Code::OsCall, format!("Can't run {}: {error}", tar.display())).with_os_error(&error)),
    }
    if let Err(refused) = ready(quarters) {
        let _ = std::fs::remove_file(&program);
        return Err(refused);
    }
    Ok(Fetched { program, zip_bytes: answer.body.len(), zip_sha1: sha1_smol::Sha1::from(&answer.body).digest().to_string() })
}

/// Windows' own `tar.exe`, in System32 since Windows 10: never one found on the PATH.
fn tar_program() -> Result<PathBuf> {
    let root = std::env::var_os("SystemRoot").ok_or_else(|| Error::new(Code::OsCall, "SystemRoot isn't set, so Windows' tar.exe can't be found"))?;
    let tar = Path::new(&root).join("System32").join("tar.exe");
    if tar.is_file() { Ok(tar) } else { Err(Error::new(Code::OsCall, format!("Windows' tar.exe isn't at {}", tar.display()))) }
}

/// What a check says as it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checking {
    /// A try began: its number (from 1) and how long it's given.
    Try(usize, Duration),
    /// A try got no answer in time, and its SteamCMD was ended.
    Unanswered(usize),
}

/// Runs SteamCMD's app-info read, up to three tries (`CHECK_TRIES`), and returns its output.
/// A try that hasn't finished in its time is ended and tried again; one that finishes is the
/// answer, whatever its exit code (its output says whether it read the app). Each step is told to
/// `progress`.
pub fn app_info(program: &Path, progress: &Sender<Checking>) -> Result<String> {
    for (index, given) in CHECK_TRIES.iter().enumerate() {
        let number = index + 1;
        let _ = progress.send(Checking::Try(number, *given));
        if let Some(output) = one_try(program, &app_info_arguments(), *given)? {
            return Ok(output);
        }
        let _ = progress.send(Checking::Unanswered(number));
    }
    Err(Error::new(Code::SteamcmdOutput, format!("SteamCMD didn't answer in {} tries (2, 5 and 7 minutes)", CHECK_TRIES.len())))
}

/// One try: its output, or None when it didn't finish in time and was ended.
fn one_try(program: &Path, arguments: &[&str], given: Duration) -> Result<Option<String>> {
    let mut child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|error| Error::new(Code::OsCall, format!("Can't run {}: {error}", program.display())).with_os_error(&error))?;
    // SteamCMD and whatever it starts end together when this try is ended.
    let leash = match crate::os::job::Leash::hold(&child) {
        Ok(leash) => leash,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    let Some(stdout) = child.stdout.take() else {
        return Err(Error::new(Code::OsCall, "SteamCMD's output couldn't be read"));
    };
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = stdout.take(MOST_OUTPUT).read_to_end(&mut bytes);
        read.map(|_| bytes)
    });
    let began = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if began.elapsed() < given => std::thread::sleep(LOOK_EVERY),
            Ok(None) => {
                // The user's approved bound for a check (amendment of 2026-11-20, item 2).
                leash.end()?;
                let _ = child.wait();
                let _ = reader.join();
                return Ok(None);
            }
            Err(error) => return Err(Error::new(Code::OsCall, format!("Can't watch SteamCMD: {error}")).with_os_error(&error)),
        }
    }
    let bytes = reader
        .join()
        .map_err(|_| Error::new(Code::OsCall, "SteamCMD's output reader failed"))?
        .map_err(|error| Error::new(Code::OsCall, format!("Can't read SteamCMD's output: {error}")).with_os_error(&error))?;
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUTPUT: &str = include_str!("../tests/fixtures/appinfo-443030.txt");

    #[test]
    fn steamcmd_runs_while_any_process_runs_from_its_folder_or_one_by_its_name_can_t_be_seen() {
        use crate::census::{Blind, Observed};
        use crate::identity::CreationTime;
        let folder = Path::new(r"C:\Quarters\abc\steamcmd");
        let at = |image: &str| Observed::Located { pid: 7, parent: 1, image: PathBuf::from(image), created: CreationTime::from_filetime(1), handle: () };
        let blind = |name: &str| Observed::Blind(Blind { pid: 8, image_name: name.into(), reason: Error::new(Code::DataFolder, "denied") });
        // 2026-12-22: the SteamCMD Mosaic started exited in 3 s; another carried the download on.
        assert!(runs_from(folder, &[at(r"C:\Quarters\abc\steamcmd\steamcmd.exe")]));
        assert!(runs_from(folder, &[at(r"C:\Quarters\abc\steamcmd\steamcmd.exe.old")]), "renamed by its own update");
        assert!(runs_from(folder, &[at(r"C:\Quarters\abc\steamcmd\bin\steamservice.exe")]));
        assert!(runs_from(folder, &[blind("SteamCMD.exe")]), "unknown is never idle");
        assert!(!runs_from(folder, &[at(r"C:\Quarters\other\steamcmd\steamcmd.exe")]), "another install's SteamCMD is its own");
        assert!(!runs_from(folder, &[at(r"C:\Quarters\abc\steamcmd-old\steamcmd.exe"), blind("explorer.exe")]));
        assert!(!runs_from::<()>(folder, &[]));
    }

    #[test]
    fn the_latest_build_of_each_branch_is_read_from_steamcmd_s_output() {
        assert_eq!(latest_build(OUTPUT, Branch::Enhanced).expect("public"), "26672347");
        assert_eq!(latest_build(OUTPUT, Branch::Legacy).expect("legacy"), "24269196");
        assert_eq!(latest_build(&OUTPUT.replace("\n", "\r\n"), Branch::Enhanced).expect("as SteamCMD writes it"), "26672347");
    }

    #[test]
    fn output_that_doesnt_say_is_an_error_never_up_to_date() {
        for (output, why) in [
            ("Connecting anonymously to Steam Public...FAILED (No Connection)\n", "no app printed"),
            (&OUTPUT[..OUTPUT.len() / 2], "cut off"),
            (&OUTPUT.replace("\"public\"", "\"other\""), "no such branch"),
            (&OUTPUT.replace("\"26672347\"", "\"\""), "no build"),
        ] {
            assert_eq!(latest_build(output, Branch::Enhanced).expect_err(why).code(), Code::SteamcmdOutput, "{why}");
        }
    }

    #[test]
    fn a_try_that_doesnt_finish_in_its_time_is_ended_and_one_that_does_is_the_answer() {
        let cmd = std::path::PathBuf::from(std::env::var_os("ComSpec").expect("ComSpec"));
        let began = Instant::now();
        let slow = one_try(&cmd, &["/c", "ping", "-n", "30", "127.0.0.1"], Duration::from_millis(600)).expect("ran");
        assert_eq!(slow, None, "ended, not waited for");
        assert!(began.elapsed() < Duration::from_secs(10), "ended at its bound, not at ping's end");
        let quick = one_try(&cmd, &["/c", "echo", "443030"], Duration::from_secs(30)).expect("ran");
        assert_eq!(quick.as_deref().map(str::trim), Some("443030"));
        assert_eq!(CHECK_TRIES.map(|given| given.as_secs()), [120, 300, 420], "the user's 2, 5 and 7 minutes");
    }

    #[test]
    fn an_update_asks_for_the_server_only_when_found_and_every_workshop_item() {
        let plan = crate::refit::Plan { server: Some("26700000".into()), workshop: vec!["11".into()], expected: Vec::new(), found: true, warnings: Vec::new() };
        let arguments = download_arguments(Path::new(r"C:\DSL\Conan"), Branch::Legacy, &plan).expect("arguments");
        assert_eq!(
            arguments,
            [r"+force_install_dir", r"C:\DSL\Conan", "+login", "anonymous", "+app_update", "443030", "-beta", "conan-exiles-legacy", "validate", "+workshop_download_item", "440900", "11", "validate", "+quit"]
        );
        let mods_only = crate::refit::Plan { server: None, ..plan };
        assert!(!download_arguments(Path::new(r"C:\DSL\Conan"), Branch::Enhanced, &mods_only).expect("arguments").contains(&"+app_update".to_string()));
        assert_eq!(download_arguments(Path::new(r"C:\My Servers\Conan"), Branch::Enhanced, &mods_only).expect_err("a space").code(), Code::SpawnFailed);
    }

    #[test]
    fn steamcmd_is_run_only_when_it_s_there_and_signed_by_valve() {
        let (root, quarters) = Quarters::scratch("steamcmd");
        assert_eq!(ready(&quarters).expect_err("missing").code(), Code::SteamcmdMissing);
        std::fs::create_dir_all(program(&quarters).parent().expect("folder")).expect("folder");
        std::fs::write(program(&quarters), b"MZ not signed").expect("plant");
        assert_eq!(ready(&quarters).expect_err("unsigned").code(), Code::SteamcmdUntrusted);
        std::fs::remove_dir_all(root).expect("clean up");
    }
}
