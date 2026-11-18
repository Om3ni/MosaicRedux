#![cfg(test)]
//! Slice 4.1 through the real CLI, Overwatch pipe and stand-in server: the start preflight
//! reads every fact that would doom a start or put a world at risk, says what refuses and
//! what only warns, and changes nothing (`conan-lifecycle.md`, amendment of 2026-11-01).
//! Ports come from a `settings.json` naming free ones, so no test depends on what the
//! machine it runs on happens to hold 7777 or 27015 with.

mod common;
mod helm;
mod stage;

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::net::UdpSocket;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use common::{Overwatch, cli};
use helm::{adopt, adopted, connect, journal, ledger, quarters, settle, state_is};
use mosaic_core::conduit::client::Client;
use mosaic_core::conduit::{Role, code as conduit_code};
use serde_json::{Value, json};
use stage::Stage;

/// `DLO preflight`: its exit code and the report it printed.
fn preflight(install: &Path) -> (Option<i32>, Value) {
    let output = cli(install, "preflight", &[]);
    let report = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("no report: {}", String::from_utf8_lossy(&output.stderr)));
    (output.status.code(), report)
}

fn codes(errors: &Value) -> Vec<&str> {
    errors.as_array().expect("a list").iter().map(|error| error["code"].as_str().expect("a code")).collect()
}

/// The first of `errors` with `code` whose parameter `key` is `value`.
fn with_param<'a>(errors: &'a Value, code: &str, key: &str, value: &str) -> Option<&'a Value> {
    errors.as_array().expect("a list").iter().find(|error| error["code"] == json!(code) && error["params"][key] == json!(value))
}

/// Two UDP ports nothing holds at this moment.
fn free_ports() -> (u16, u16) {
    let (first, second) = (UdpSocket::bind("127.0.0.1:0").expect("bind"), UdpSocket::bind("127.0.0.1:0").expect("bind"));
    (first.local_addr().expect("addr").port(), second.local_addr().expect("addr").port())
}

fn name_ports(install: &Path, game: u16, query: u16) {
    let orders = json!({"format": 1, "ports": {"game": game, "query": query}});
    fs::write(quarters(install).join("settings.json"), orders.to_string()).expect("write settings.json");
}

/// A cleanly stopped stage under an Overwatch that has seen it, with free ports named.
async fn stopped() -> (Stage, Overwatch, Client) {
    let mut stage = Stage::start();
    stage.close_server();
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    settle(&mut client, snapshot, state_is("stopped")).await;
    let (game, query) = free_ports();
    name_ports(&stage.root, game, query);
    (stage, overwatch, client)
}

/// Every file under a folder, with its size and last write.
fn every_file(folder: &Path) -> BTreeMap<PathBuf, (u64, SystemTime)> {
    let mut found = BTreeMap::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).expect("read a folder") {
            let entry = entry.expect("a folder entry");
            let meta = entry.metadata().expect("its metadata");
            if meta.is_dir() {
                folders.push(entry.path());
            } else {
                found.insert(entry.path(), (meta.len(), meta.modified().expect("its last write")));
            }
        }
    }
    found
}

/// What the assay leaves in the Overwatch's quarters: nothing, once it's done.
fn copies_left(install: &Path) -> usize {
    match fs::read_dir(quarters(install).join("assay")) {
        Ok(entries) => entries.count(),
        Err(_) => 0,
    }
}

/// Holds a file so that nothing else can read it, as an editor or a scanner might.
fn shut_out(path: &Path) -> File {
    OpenOptions::new().read(true).share_mode(0).open(path).expect("hold the file")
}

#[tokio::test]
async fn a_stopped_install_is_clear_and_the_report_changes_nothing() {
    let (stage, overwatch, _client) = stopped().await;
    let ports = named_ports(&stage.root);
    let (files, record) = (every_file(&stage.root), fs::read(quarters(&stage.root).join("ledger.json")).expect("ledger"));

    let (code, report) = preflight(&stage.root);

    assert_eq!(code, Some(0), "{report}");
    assert_eq!(report["clear"], json!(true));
    assert_eq!((report["refusals"].clone(), report["warnings"].clone()), (json!([]), json!([])));
    assert_eq!(report["ports"], ports);
    assert_eq!((report["unclean_world"].clone(), report["mods"].clone()), (Value::Null, Value::Null));
    assert!(report["memory"]["available_physical"].as_u64().expect("free memory") > 0);
    assert!(report["memory"]["available_commit"].as_u64().expect("free commit") > 0);
    assert_eq!(report["memory"]["last_run"], Value::Null, "no run has been watched");

    assert_eq!(every_file(&stage.root), files, "the install is exactly as it was");
    assert_eq!(fs::read(quarters(&stage.root).join("ledger.json")).expect("ledger"), record);
    let journaled = journal(&stage.root).into_iter().rfind(|entry| entry["event"] == json!("preflight")).expect("journaled");
    assert_eq!((journaled["clear"].clone(), journaled["refusals"].clone()), (json!(true), json!([])));
    drop(overwatch);
}

/// The ports the stage's `settings.json` names, as the report should show them.
fn named_ports(install: &Path) -> Value {
    let orders: Value = serde_json::from_slice(&fs::read(quarters(install).join("settings.json")).expect("settings")).expect("json");
    orders["ports"].clone()
}

#[tokio::test]
async fn a_running_server_refuses_on_every_count_and_is_left_untouched() {
    let mut stage = Stage::start();
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    settle(&mut client, snapshot, state_is("foreign")).await;
    name_ports(&stage.root, stage.ports[0], stage.ports[1]);

    let (code, report) = preflight(&stage.root);

    assert_eq!(code, Some(4), "a refusal has its own exit code: {report}");
    assert_eq!(report["clear"], json!(false));
    let pid = stage.server_pid.to_string();
    assert!(with_param(&report["refusals"], "install_in_use", "pid", &pid).is_some(), "{report}");
    let found = codes(&report["refusals"]);
    assert_eq!(found.iter().filter(|code| **code == "install_in_use").count(), 2, "the server and its stub: {found:?}");
    assert!(with_param(&report["refusals"], "port_in_use", "kind", "game").is_some_and(|refusal| refusal["params"]["pid"] == json!(pid)), "{report}");
    assert!(with_param(&report["refusals"], "port_in_use", "kind", "query").is_some_and(|refusal| refusal["params"]["pid"] == json!(pid)), "{report}");
    assert_eq!(report["unclean_world"], Value::Null, "a running server's -wal says nothing about an exit");

    // Nothing was sent to it: still Foreign, recorded nowhere, and it closes cleanly.
    let now = client.call("snapshot", Value::Null).await.expect("snapshot");
    assert_eq!(now["state"], json!("foreign"));
    assert_eq!(ledger(&stage.root)["run"], Value::Null);
    stage.close_server();
    drop(overwatch);
}

#[tokio::test]
async fn any_other_program_running_from_the_install_refuses() {
    let (mut stage, overwatch, _client) = stopped().await;
    let pid = stage.run_other().to_string();
    let (code, report) = preflight(&stage.root);
    assert_eq!((code, codes(&report["refusals"])), (Some(4), vec!["install_in_use"]));
    assert!(with_param(&report["refusals"], "install_in_use", "pid", &pid).is_some(), "{report}");
    drop(overwatch);
}

#[tokio::test]
async fn a_port_held_by_any_program_at_any_address_refuses() {
    let (stage, overwatch, _client) = stopped().await;
    // Held by this test, nothing to do with the install, on the unspecified v4 address and
    // the v6 loopback: neither is the address a server would bind.
    let game = UdpSocket::bind("0.0.0.0:0").expect("bind v4");
    let query = UdpSocket::bind("[::1]:0").expect("bind v6");
    let held = (game.local_addr().expect("addr").port(), query.local_addr().expect("addr").port());
    name_ports(&stage.root, held.0, held.1);

    let (code, report) = preflight(&stage.root);

    assert_eq!((code, codes(&report["refusals"])), (Some(4), vec!["port_in_use", "port_in_use"]));
    let pid = std::process::id().to_string();
    for (kind, port) in [("game", held.0), ("query", held.1)] {
        let refusal = with_param(&report["refusals"], "port_in_use", "kind", kind).expect("refused");
        assert_eq!(refusal["params"]["port"], json!(port.to_string()));
        assert_eq!(refusal["params"]["pid"], json!(pid), "it says who holds it");
    }
    drop(overwatch);
}

#[tokio::test]
async fn settings_that_cant_be_trusted_refuse_and_never_read_as_the_defaults() {
    let (stage, overwatch, _client) = stopped().await;
    let settings = quarters(&stage.root).join("settings.json");

    fs::write(&settings, br#"{"format": 1, "ports": {"game": 7777}}"#).expect("plant");
    let (code, report) = preflight(&stage.root);
    assert_eq!((code, codes(&report["refusals"])), (Some(4), vec!["settings_unreadable"]));
    assert_eq!(report["ports"], Value::Null, "no ports were checked, and none are claimed");

    let held = shut_out(&settings);
    let (code, report) = preflight(&stage.root);
    assert_eq!((code, codes(&report["refusals"])), (Some(4), vec!["settings_unreadable"]));
    drop(held);

    fs::remove_file(&settings).expect("remove");
    let (_, report) = preflight(&stage.root);
    assert_eq!(report["ports"], json!({"game": 7777, "query": 27015}), "no file is the one case that means the defaults");
    drop(overwatch);
}

#[tokio::test]
async fn every_mod_line_must_lead_to_a_file_the_server_could_read() {
    let (stage, overwatch, _client) = stopped().await;
    let mods = stage.root.join(r"ConanSandbox\Mods");
    fs::create_dir_all(&mods).expect("the Mods folder");
    let modlist = mods.join("modlist.txt");
    let (fine, locked, gone) = (mods.join("Fine.pak"), mods.join("Locked.pak"), mods.join("Gone.pak"));
    fs::write(&fine, b"pak").expect("a mod");
    fs::write(&locked, b"pak").expect("a mod");
    let held = shut_out(&locked);
    let lines = format!("\u{feff}{}\r\n\r\nRelative.pak\r\n{}\r\n{}\r\n", fine.display(), gone.display(), locked.display());
    fs::write(&modlist, lines).expect("modlist");

    let (code, report) = preflight(&stage.root);

    assert_eq!((code, codes(&report["refusals"])), (Some(4), vec!["mod_path_not_absolute", "mod_missing", "mod_unreadable"]));
    assert_eq!(report["refusals"][1]["params"]["line"], json!("4"), "counted as written, blank lines included");
    assert_eq!(report["mods"].as_array().expect("the list, in order").len(), 4);
    drop(held);

    // A list that can't be read is an error, never an empty list.
    fs::write(&modlist, format!("{}\r\n", fine.display())).expect("modlist");
    let held = shut_out(&modlist);
    let (code, report) = preflight(&stage.root);
    assert_eq!((code, codes(&report["refusals"])), (Some(4), vec!["modlist_unreadable"]));
    assert_eq!(report["mods"], Value::Null);
    drop(held);

    let (code, report) = preflight(&stage.root);
    assert_eq!((code, report["mods"].clone()), (Some(0), json!([fine.display().to_string()])));
    drop(overwatch);
}

#[tokio::test]
async fn an_unclean_world_is_checked_on_a_copy_and_only_ever_warns() {
    let mut stage = Stage::start();
    stage.kill_server();
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let shown = settle(&mut client, snapshot, |snapshot| state_is("stopped")(snapshot) && !snapshot["unclean_world"].is_null()).await;
    let (game, query) = free_ports();
    name_ports(&stage.root, game, query);
    let files = every_file(&stage.root);

    let (code, report) = preflight(&stage.root);

    assert_eq!(code, Some(0), "it warns; it never refuses a start a person asked for: {report}");
    assert_eq!(report["clear"], json!(true));
    assert_eq!(codes(&report["warnings"]), ["last_exit_unclean"]);
    assert_eq!(report["unclean_world"], shown["unclean_world"], "one check, one answer");
    assert_eq!(every_file(&stage.root), files, "the world and its -wal are as the exit left them");
    assert_eq!(copies_left(&stage.root), 0);

    // The world goes bad: the changed files are checked again, and it's still only a warning.
    fs::write(stage.world(), vec![0x5A_u8; 8192]).expect("plant a damaged world");
    let (code, report) = preflight(&stage.root);
    assert_eq!((code, codes(&report["warnings"])), (Some(0), vec!["world_damaged"]), "{report}");
    assert_eq!(report["unclean_world"]["result"], json!("failed"));
    assert_eq!(copies_left(&stage.root), 0);
    drop(overwatch);
}

#[tokio::test]
async fn a_watched_exit_leaves_a_footprint_and_an_unwatched_one_leaves_it_standing() {
    let mut stage = Stage::start();
    let (mut overwatch, mut client) = adopted(&stage).await;
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, snapshot, state_is("running")).await;
    let watched = stage.server_pid;
    stage.close_server();
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, snapshot, state_is("stopped")).await;

    let (_, report) = preflight(&stage.root);
    let last_run = &report["memory"]["last_run"];
    assert_eq!(last_run["pid"], json!(watched));
    assert!(last_run["peak_working_set"].as_u64().expect("working set") > 0, "{report}");
    assert!(last_run["peak_commit"].as_u64().expect("commit") > 0, "{report}");
    assert_eq!(ledger(&stage.root)["footprint"]["pid"], json!(watched), "durable");

    // The next run ends with no Overwatch watching: what it needed can't be known.
    stage.reboot(&[]);
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    // The stub is seen a moment before its server, and a stub can't be adopted.
    let foreign = settle(&mut client, snapshot, |snapshot| state_is("foreign")(snapshot) && snapshot["server"]["role"] == json!("server")).await;
    adopt(&mut client, &foreign).await.expect("adopt");
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, snapshot, state_is("running")).await;
    overwatch.kill();
    stage.close_server();
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    settle(&mut client, snapshot, state_is("stopped")).await;
    let (_, report) = preflight(&stage.root);
    assert_eq!(report["memory"]["last_run"]["pid"], json!(watched), "the previous footprint names its own run");
    drop(overwatch);
}

#[tokio::test]
async fn a_ledger_that_cant_be_read_refuses_rather_than_reading_as_no_history() {
    let (stage, mut overwatch, _client) = stopped().await;
    let record = quarters(&stage.root).join("ledger.json");
    for (planted, reason) in [("not a ledger", "ledger_unreadable"), (r#"{"format": 9999, "install": "x"}"#, "ledger_newer")] {
        overwatch.kill();
        fs::write(&record, planted).expect("plant");
        overwatch = Overwatch::start_at(stage.root.clone());
        let (mut client, snapshot) = connect(&overwatch).await;
        settle(&mut client, snapshot, state_is("unknown")).await;

        let (code, report) = preflight(&stage.root);

        assert_eq!(code, Some(4), "it still answers, in any state: {report}");
        assert_eq!(codes(&report["refusals"]), [reason]);
        assert_eq!(report["memory"]["last_run"], Value::Null);
        assert_eq!(fs::read(&record).expect("ledger"), planted.as_bytes(), "reported, never rewritten");
    }
    drop(overwatch);
}

#[tokio::test]
async fn it_takes_an_operator_and_an_overwatch() {
    let (stage, mut overwatch, _client) = stopped().await;
    let (mut hub, _) = Client::connect(&overwatch.pipe, "hub", Role::Observer).await.expect("observer");
    let refused = hub.call("preflight", Value::Null).await.expect_err("an observer can't");
    assert_eq!(refused.code, conduit_code::OBSERVER_CANNOT_COMMAND);

    overwatch.kill();
    let output = cli(&stage.root, "preflight", &[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("error[overwatch_not_running]"), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(output.stdout.is_empty(), "no report is ever made up without an Overwatch");
}
