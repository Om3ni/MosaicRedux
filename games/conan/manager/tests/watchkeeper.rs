#![cfg(test)]
//! Slice 2.3 through the real binary: the watchkeeper reckons an install's state from its
//! ledger and the world, keeps it true, and adopts a Foreign server only when told
//! (`docs/design/conan-recovery.md` §3, §6 proofs 1–6). The stand-in plays the server;
//! every Overwatch keeps its records in a scratch `LOCALAPPDATA`.

mod common;
mod helm;
mod stage;

use std::fs::{self, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::{Overwatch, remove_install, scratch_folder, scratch_install};
use helm::{adopt, adopted, connect, journal, journal_events, ledger, quarters, reason_is, settle, state_is};
use conan_dlo::install::Install;
use mosaic_core::conduit::client::Client;
use mosaic_core::conduit::{Role, code as conduit_code};
use serde_json::{Value, json};
use stage::Stage;
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_WRITE;

/// The run the ledger on disk names, or null.
fn ledger_run(install: &Path) -> Value {
    ledger(install)["run"].clone()
}

/// Holds a log so that nothing else can read it, as an editor or a scanner might. The
/// stand-in, which opened it to write, still can.
fn shut_out_readers(log: &Path) -> fs::File {
    OpenOptions::new().read(true).share_mode(FILE_SHARE_WRITE).open(log).expect("hold the log")
}

#[tokio::test]
async fn a_foreign_server_is_adopted_on_request_and_reattached_after_an_overwatch_restart() {
    let stage = Stage::start();
    let mut overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;

    // Found, reported, never touched: Foreign, with its facts and Adopt allowed.
    let foreign = settle(&mut client, snapshot, state_is("foreign")).await;
    assert_eq!(foreign["server"]["pid"], json!(stage.server_pid));
    assert_eq!(foreign["server"]["role"], json!("server"));
    assert_eq!(foreign["server"]["origin"], Value::Null);
    assert_eq!(foreign["can"]["adopt"], json!({"allowed": true, "reason": null}));

    // An observer can see it but not adopt it.
    let (mut hub, _) = Client::connect(&overwatch.pipe, "hub", Role::Observer).await.expect("observer");
    assert_eq!(adopt(&mut hub, &foreign).await.expect_err("refused").code, conduit_code::OBSERVER_CANNOT_COMMAND);

    // A stale or wrong identity is refused, and nothing changes.
    let wrong = client.call("adopt", json!({"pid": stage.server_pid, "created": "1999-01-01T00:00:00.0000000Z"})).await;
    assert_eq!(wrong.expect_err("refused").code, "adopt_target_changed");

    // Adopted: the run is recorded with its log, and with its ports announced and owned it's Running.
    let adopted = adopt(&mut client, &foreign).await.expect("adopt");
    assert_eq!(adopted["pid"], json!(stage.server_pid));
    assert!(adopted["log"].as_str().expect("log path").ends_with("ConanSandbox.log"));
    let running = settle(&mut client, foreign, state_is("running")).await;
    assert_eq!(running["server"]["origin"], json!("adopted"));
    assert_eq!(running["server"]["game_port"], json!(stage.ports[0]));
    assert_eq!(running["server"]["query_port"], json!(stage.ports[1]));
    assert_eq!(running["can"]["adopt"]["reason"], json!("not_foreign"));
    // Adopting again repeats nothing and answers the same.
    assert_eq!(adopt(&mut client, &running).await.expect("repeat")["pid"], json!(stage.server_pid));

    // The Overwatch dies; the server doesn't. A new Overwatch reattaches by the record alone.
    overwatch.kill();
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    assert_ne!(snapshot["state"], json!("stopped"), "never Stopped before reckoning");
    let again = settle(&mut client, snapshot, state_is("running")).await;
    assert_eq!(again["server"]["pid"], json!(stage.server_pid));

    let ledger: Value = serde_json::from_slice(&fs::read(quarters(&stage.root).join("ledger.json")).expect("ledger")).expect("json");
    assert_eq!(ledger["run"]["origin"], json!("adopted"));
    assert!(ledger["run"]["log_open_stamp"].is_string());
    let events = journal_events(&stage.root);
    for event in ["ledger_created", "state", "adopted"] {
        assert!(events.iter().any(|seen| seen == event), "{event} not journaled: {events:?}");
    }
    let memoir = fs::read_to_string(quarters(&stage.root).join("memoir.log")).expect("memoir");
    assert!(memoir.contains("watchkeeper: adopted run"), "the memoir records it too");
    drop(overwatch);
}

#[tokio::test]
async fn a_watched_exit_is_classified_with_its_exit_code() {
    for (crash, class, code) in [(false, "stopped_outside_mosaic", 0), (true, "crashed", 1)] {
        let mut stage = Stage::start();
        let (overwatch, mut client) = adopted(&stage).await;
        let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
        settle(&mut client, snapshot, state_is("running")).await;
        if crash {
            stage.kill_server();
        } else {
            stage.close_server();
        }
        let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
        let stopped = settle(&mut client, snapshot, state_is("stopped")).await;
        assert_eq!(stopped["last_exit"]["class"], json!(class));
        assert_eq!(stopped["last_exit"]["exit_code"], json!(code), "watched, so the code is known");
        assert_eq!(stopped["last_exit"]["recoverable"], json!(false), "adopted runs are never recovered");
        let unclean = if crash { json!({"result": "sound", "detail": []}) } else { Value::Null };
        assert_eq!(stopped["unclean_world"], unclean, "a crash's -wal is checked on a copy");
        drop(overwatch);
    }
}

/// The crash record a snapshot's `last_exit` names, read back.
fn crash_record(stage: &Stage, last_exit: &Value) -> Value {
    let folder = PathBuf::from(last_exit["crash_record"].as_str().expect("a crash record"));
    assert!(folder.starts_with(quarters(&stage.root).join("crashes")), "{}", folder.display());
    assert!(folder.join("log-tail.log").exists(), "the run's last lines");
    serde_json::from_slice(&fs::read(folder.join("crash.json")).expect("crash.json")).expect("json")
}

const ACCESS_VIOLATION: u32 = 0xC000_0005;

#[tokio::test]
async fn a_watched_crash_is_recorded_with_its_code_its_totals_and_its_crash_id() {
    let mut stage = Stage::start();
    let (overwatch, mut client) = adopted(&stage).await;
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, snapshot, state_is("running")).await;
    stage.crash_server(ACCESS_VIOLATION);
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let stopped = settle(&mut client, snapshot, state_is("stopped")).await;
    assert_eq!(stopped["last_exit"]["exit_code"], json!(ACCESS_VIOLATION));
    let record = crash_record(&stage, &stopped["last_exit"]);
    assert_eq!(record["run"]["pid"], json!(stage.server_pid));
    assert_eq!(record["exit"]["watched"], json!(true));
    assert_eq!(record["exit"]["exit_code_hex"], json!("0xC0000005"));
    assert_eq!(record["exit"]["meaning"], json!("access violation (STATUS_ACCESS_VIOLATION)"));
    assert!(record["exit"]["uptime_seconds"].as_f64().is_some_and(|uptime| uptime > 0.0), "{}", record["exit"]);
    assert_eq!(record["classification"]["reason"], json!("exit_code_nonzero"));
    assert_eq!(record["classification"]["log_closed"], json!(false));
    assert_eq!(record["last_seen"]["control_window"], json!(true), "what the look before the crash saw");
    assert!(record["last_seen"]["cpu"]["user_seconds"].is_number(), "{}", record["last_seen"]);
    assert!(record["last_seen"]["io"]["write_bytes"].is_number(), "{}", record["last_seen"]);
    assert!(record["crash_guid"].as_str().is_some_and(|guid| guid.starts_with("UECC-Windows-")), "{}", record["crash_guid"]);
    drop(overwatch);
}

#[tokio::test]
async fn a_crash_while_no_overwatch_ran_is_recorded_from_the_log_alone() {
    let mut stage = Stage::start();
    let (mut overwatch, client) = adopted(&stage).await;
    drop(client);
    overwatch.kill();
    stage.crash_server(ACCESS_VIOLATION);
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let stopped = settle(&mut client, snapshot, state_is("stopped")).await;
    assert_eq!(stopped["last_exit"]["class"], json!("crashed"));
    let record = crash_record(&stage, &stopped["last_exit"]);
    assert_eq!(record["exit"]["watched"], json!(false));
    assert_eq!(record["exit"]["exit_code"], Value::Null, "nobody held its handle, so the code is gone");
    assert_eq!(record["last_seen"], Value::Null);
    assert_eq!(record["classification"]["log_closed"], json!(false), "classified from its log");
    assert!(record["crash_guid"].as_str().is_some_and(|guid| guid.starts_with("UECC-Windows-")));
    drop(overwatch);
}

#[tokio::test]
async fn the_last_exit_survives_an_overwatch_restart() {
    let mut stage = Stage::start();
    let (mut overwatch, mut client) = adopted(&stage).await;
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, snapshot, state_is("running")).await;
    stage.kill_server();
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let crashed = settle(&mut client, snapshot, state_is("stopped")).await;
    assert_eq!(crashed["last_exit"]["class"], json!("crashed"));
    drop(client);
    overwatch.kill();
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let after = settle(&mut client, snapshot, state_is("stopped")).await;
    assert_eq!(after["last_exit"], crashed["last_exit"], "a crash at 1 am still shows after an upgrade at 1:30");
    assert_eq!(after["last_exit"]["exit_code"], json!(1), "the watched code is recorded, not remembered");
    drop(overwatch);
}

/// (stand-in variations, killed rather than closed, expected class, expected reason)
type UnwatchedExit = (&'static [(&'static str, &'static str)], bool, &'static str, Value);

#[tokio::test]
async fn an_exit_while_the_overwatch_was_down_is_classified_from_the_log_and_the_world() {
    let cases: [UnwatchedExit; 4] = [
        (&[], false, "stopped_outside_mosaic", Value::Null),
        (&[], true, "crashed", Value::Null),
        (&[("STANDIN_KEEP_WAL", "1")], false, "stopped_unverified", json!("wal_left_behind")),
        // Asked to exit, and died on the way out: its log says someone asked, so never a crash.
        (&[("STANDIN_DIE_ON_CLOSE", "0")], false, "stopped_unverified", json!("exit_unclean")),
    ];
    for (variations, crash, class, reason) in cases {
        let mut stage = Stage::start_with(variations);
        let (mut overwatch, client) = adopted(&stage).await;
        drop(client);
        overwatch.kill();
        if crash {
            stage.kill_server();
        } else {
            stage.close_server();
        }
        let overwatch = Overwatch::start_at(stage.root.clone());
        let (mut client, snapshot) = connect(&overwatch).await;
        let stopped = settle(&mut client, snapshot, state_is("stopped")).await;
        let memoir = fs::read_to_string(quarters(&stage.root).join("memoir.log")).expect("Overwatch diagnostics");
        assert_eq!(stopped["last_exit"]["class"], json!(class), "{variations:?} crash={crash}; exit={}; memoir={memoir}", stopped["last_exit"]);
        assert_eq!(stopped["last_exit"]["reason"], reason);
        assert_eq!(stopped["last_exit"]["exit_code"], Value::Null, "nobody watched it, so the code is gone");
        assert!(journal_events(&stage.root).iter().any(|event| event == "run_exited_unwatched"));
        drop(overwatch);
    }
}

/// The reasons the journal's state entries gave, in order.
fn state_reasons(install: &Path) -> Vec<Value> {
    journal(install).into_iter().filter(|entry| entry["event"] == json!("state")).map(|entry| entry["reason"].clone()).collect()
}

#[tokio::test]
async fn an_exit_requested_outside_mosaic_is_stopping_and_a_stop_is_refused_until_it_ends() {
    // Funcom's launcher, or a person, closes it. Its log says so while its window stays, as
    // the server Mosaic started on 2026-11-08 kept its window for 65 s
    // (`docs/evidence/conan-start-2026-11-08.md`, finding 6).
    let mut stage = Stage::start_with(&[("STANDIN_WINDOW_LINGERS", "1")]);
    let (overwatch, mut client) = adopted(&stage).await;
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, snapshot, state_is("running")).await;
    stage.ask_server_to_exit();
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let stopping = settle(&mut client, snapshot, reason_is("stopping_outside_mosaic")).await;
    assert_eq!(stopping["state"], json!("stopping"));
    assert_eq!(stopping["server"]["control_window"], json!(true), "told by the log, with the window still there");
    assert_eq!(stopping["stop"], Value::Null, "no stop of Mosaic's");
    assert_eq!(stopping["can"]["stop"]["reason"], json!("stopping_outside_mosaic"));
    assert_eq!(stopping["can"]["start"]["reason"], json!("stopping_outside_mosaic"));
    assert_eq!(stopping["can"]["force_stop"]["reason"], json!("not_stalled"), "a shutdown under way is never forced while it moves");
    assert_eq!(client.call("stop", Value::Null).await.expect_err("nothing to add").code, "stopping_outside_mosaic");
    assert_eq!(ledger(&stage.root)["stop"], Value::Null, "nothing recorded");
    assert!(!journal_events(&stage.root).iter().any(|event| event == "stop_requested"), "nothing posted");

    fs::write(stage.root.join(r"ConanSandbox\Saved\standin-release"), b"").expect("release the window");
    let stopped = settle(&mut client, stopping, state_is("stopped")).await;
    let last = &stopped["last_exit"];
    assert_eq!((last["class"].clone(), last["reason"].clone()), (json!("stopped_outside_mosaic"), Value::Null));
    assert_eq!((last["op_id"].clone(), last["exit_code"].clone()), (Value::Null, json!(0)));
    assert!(state_reasons(&stage.root).contains(&json!("stopping_outside_mosaic")));
    assert_eq!(stage.stub.wait().expect("the stub exits with its server").code(), Some(0));
    drop(overwatch);
}

#[tokio::test]
async fn a_server_tearing_down_without_its_window_after_an_outside_request_is_stopping_not_unknown() {
    // The window goes at once, then a long silent teardown at one busy core
    // (`docs/evidence/conan-automation.md` §3): D3's Unknown, before the log was read for it.
    let stage = Stage::start_with(&[("STANDIN_TEARDOWN_MS", "4000")]);
    let (overwatch, mut client) = adopted(&stage).await;
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, snapshot, state_is("running")).await;
    stage.ask_server_to_exit();
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let windowless = |seen: &Value| seen["reason"] == json!("stopping_outside_mosaic") && seen["server"]["control_window"] == json!(false);
    let stopping = settle(&mut client, snapshot, windowless).await;
    assert_eq!(stopping["state"], json!("stopping"));
    assert_eq!(stopping["can"]["force_stop"]["reason"], json!("not_stalled"), "a window gone in a shutdown isn't a reason to force");
    let stopped = settle(&mut client, stopping, state_is("stopped")).await;
    assert_eq!(stopped["last_exit"]["class"], json!("stopped_outside_mosaic"));
    let reasons = state_reasons(&stage.root);
    assert!(!reasons.contains(&json!("alive_no_control_window")), "{reasons:?}");
    drop(overwatch);
}

#[tokio::test]
async fn an_outside_request_the_server_dies_during_is_unverified_with_a_crash_record_never_crashed() {
    // Run 28488 was asked to exit by Funcom's launcher and died in its silent teardown
    // (`docs/evidence/conan-crash-record-smoke-2026-10-25.md`, update of 2026-10-26).
    let stage = Stage::start_with(&[("STANDIN_DIE_ON_CLOSE", "3")]);
    let (overwatch, mut client) = adopted(&stage).await;
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, snapshot, state_is("running")).await;
    stage.ask_server_to_exit();
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let stopped = settle(&mut client, snapshot, state_is("stopped")).await;
    let last = &stopped["last_exit"];
    assert_eq!((last["class"].clone(), last["reason"].clone()), (json!("stopped_unverified"), json!("exit_code_nonzero")));
    assert_eq!((last["exit_code"].clone(), last["recoverable"].clone()), (json!(3), json!(false)));
    let record = crash_record(&stage, last);
    assert_eq!(record["format"], json!(3));
    assert_eq!(record["under_way"], json!({"stop": null, "start": null, "restart": null}), "nothing of Mosaic's was under way");
    let classification = &record["classification"];
    assert_eq!((classification["exit_requested"].clone(), classification["stop_requested"].clone()), (json!(true), json!(false)), "asked, but not by Mosaic");
    drop(overwatch);
}

#[tokio::test]
async fn a_rotated_log_is_found_by_its_stamp_and_a_new_server_is_foreign() {
    let mut stage = Stage::start();
    let (mut overwatch, client) = adopted(&stage).await;
    drop(client);
    overwatch.kill();
    stage.close_server();
    // Someone boots the server again while the Overwatch is away: our run's log is rotated.
    stage.reboot(&[]);
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let foreign = settle(&mut client, snapshot, state_is("foreign")).await;
    assert_eq!(foreign["server"]["pid"], json!(stage.server_pid), "the new run is Foreign, never adopted");
    // Its clean close was found in its -backup- log, but the new run has the world open, so the
    // old run's -wal can't be checked: a clean log alone is not the full clean sequence.
    assert_eq!(foreign["last_exit"]["class"], json!("stopped_unverified"), "{}", foreign["last_exit"]);
    assert_eq!(foreign["last_exit"]["reason"], json!("world_in_use"));
    drop(overwatch);
}

#[tokio::test]
async fn a_missing_log_leaves_the_exit_unverified() {
    let mut stage = Stage::start();
    let (mut overwatch, client) = adopted(&stage).await;
    drop(client);
    overwatch.kill();
    stage.close_server();
    fs::remove_dir_all(stage.install().logs()).expect("lose the logs");
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let stopped = settle(&mut client, snapshot, state_is("stopped")).await;
    assert_eq!(stopped["last_exit"]["class"], json!("stopped_unverified"));
    assert_eq!(stopped["last_exit"]["reason"], json!("log_missing"));
    drop(overwatch);
}

#[tokio::test]
async fn a_log_that_cannot_be_read_keeps_the_run_until_it_can() {
    let mut stage = Stage::start();
    let (mut overwatch, client) = adopted(&stage).await;
    drop(client);
    overwatch.kill();
    stage.close_server();
    let held = shut_out_readers(&stage.log());
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let blocked = settle(&mut client, snapshot, reason_is("facts_unreadable")).await;
    assert_eq!(blocked["state"], json!("unknown"));
    assert!(ledger_run(&stage.root).is_object(), "the run is kept, never cleared as log_missing");
    drop(held);
    let stopped = settle(&mut client, blocked, state_is("stopped")).await;
    assert_eq!(stopped["last_exit"]["class"], json!("stopped_outside_mosaic"), "{}", stopped["last_exit"]);
    assert_eq!(ledger_run(&stage.root), Value::Null);
    drop(overwatch);
}

#[tokio::test]
async fn a_watched_run_whose_log_cannot_be_read_keeps_its_exit_code() {
    let mut stage = Stage::start();
    let (overwatch, mut client) = adopted(&stage).await;
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, snapshot, state_is("running")).await;
    let held = shut_out_readers(&stage.log());
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, snapshot, reason_is("facts_unreadable")).await;
    stage.close_server();
    // Gone, but its log still can't be read: a few looks later the exit still waits.
    tokio::time::sleep(Duration::from_secs(3)).await;
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    assert_eq!((&snapshot["state"], &snapshot["reason"]), (&json!("unknown"), &json!("facts_unreadable")));
    assert!(ledger_run(&stage.root).is_object());
    drop(held);
    let stopped = settle(&mut client, snapshot, state_is("stopped")).await;
    assert_eq!(stopped["last_exit"]["class"], json!("stopped_outside_mosaic"), "{}", stopped["last_exit"]);
    assert_eq!(stopped["last_exit"]["exit_code"], json!(0), "the handle was held, so the code was kept");
    assert!(journal_events(&stage.root).iter().any(|event| event == "run_exited"));
    drop(overwatch);
}

#[tokio::test]
async fn an_exit_that_cannot_be_recorded_is_not_claimed_until_it_is() {
    let mut stage = Stage::start();
    let (overwatch, mut client) = adopted(&stage).await;
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, snapshot, state_is("running")).await;
    // A folder where the staged ledger must go makes the atomic write fail.
    let blocker = quarters(&stage.root).join("ledger.json.new");
    fs::create_dir(&blocker).expect("block the ledger write");
    stage.close_server();
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let blocked = settle(&mut client, snapshot, reason_is("ledger_unwritable")).await;
    assert_eq!(blocked["state"], json!("unknown"));
    assert_eq!(blocked["last_exit"], Value::Null, "no exit is shown before it's recorded");
    assert_eq!(blocked["record_failures"].as_array().map(Vec::len), Some(1), "{}", blocked["record_failures"]);
    assert!(ledger_run(&stage.root).is_object());
    assert!(!journal_events(&stage.root).iter().any(|event| event.starts_with("run_exited")), "nor journaled");
    fs::remove_dir(&blocker).expect("unblock");
    let stopped = settle(&mut client, blocked, state_is("stopped")).await;
    assert_eq!(stopped["last_exit"]["exit_code"], json!(0), "the watched exit, retried with its code");
    assert_eq!(stopped["record_failures"], json!([]), "the failure clears once the write lands");
    assert_eq!(ledger_run(&stage.root), Value::Null);
    drop(overwatch);
}

#[tokio::test]
async fn a_torn_or_missing_ledger_is_unknown_until_discarded_and_never_deleted() {
    let mut overwatch = Overwatch::start();
    let install = overwatch.install.clone();
    let (mut client, snapshot) = connect(&overwatch).await;
    settle(&mut client, snapshot, state_is("stopped")).await;
    drop(client);
    overwatch.kill();

    let ledger = quarters(&install).join("ledger.json");
    for (planted, reason) in [(Some("{\"format\":1,\"install\""), "ledger_unreadable"), (None, "ledger_missing")] {
        match planted {
            Some(torn) => fs::write(&ledger, torn).expect("tear the ledger"),
            None => fs::remove_file(&ledger).expect("lose the ledger"),
        }
        let restarted = Overwatch::start_at(install.clone());
        let (mut client, snapshot) = connect(&restarted).await;
        let unknown = settle(&mut client, snapshot, |snapshot| snapshot["reason"] == json!(reason)).await;
        assert_eq!(unknown["state"], json!("unknown"), "never Stopped: the history is lost, not empty");
        assert_eq!(unknown["can"]["adopt"]["reason"], json!(reason));
        assert_eq!(unknown["can"]["discard_ledger"]["allowed"], json!(true));

        let discarded = client.call("discard_ledger", Value::Null).await.expect("discard");
        match planted {
            Some(torn) => {
                let aside = discarded["set_aside"].as_str().expect("set aside");
                assert_eq!(fs::read_to_string(aside).expect("kept"), torn, "set aside, never deleted");
            }
            None => assert_eq!(discarded["set_aside"], Value::Null),
        }
        let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
        let stopped = settle(&mut client, snapshot, state_is("stopped")).await;
        assert_eq!(stopped["can"]["discard_ledger"]["reason"], json!("ledger_readable"));
        drop(client);
        drop(restarted);
    }
    drop(overwatch);
}

#[tokio::test]
async fn a_suspended_stub_is_foreign_with_no_cpu_and_is_not_adopted() {
    let mut stage = Stage::start();
    stage.kill_server();
    let stub = stage.suspended_stub();
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let foreign = settle(&mut client, snapshot, state_is("foreign")).await;
    assert_eq!(foreign["server"]["pid"], json!(stub));
    assert_eq!(foreign["server"]["role"], json!("stub"));
    assert_eq!(foreign["server"]["cpu_used"], json!(false), "zero CPU time since creation");
    assert_eq!(foreign["can"]["adopt"]["reason"], json!("not_a_server"));
    assert_eq!(adopt(&mut client, &foreign).await.expect_err("refused").code, "not_a_server");
    drop(overwatch);
}

#[tokio::test]
async fn adopt_changes_nothing_when_the_ledger_cannot_be_written() {
    let stage = Stage::start();
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let foreign = settle(&mut client, snapshot, state_is("foreign")).await;
    // A folder where the staged ledger must go makes the atomic write fail.
    let blocker = quarters(&stage.root).join("ledger.json.new");
    fs::create_dir(&blocker).expect("block the ledger write");
    let refused = adopt(&mut client, &foreign).await.expect_err("refused");
    assert_eq!(refused.code, "data_folder");
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    assert_eq!(snapshot["state"], json!("foreign"), "write before act: nothing was adopted");
    let ledger: Value = serde_json::from_slice(&fs::read(quarters(&stage.root).join("ledger.json")).expect("ledger")).expect("json");
    assert_eq!(ledger.get("run"), None);
    fs::remove_dir(blocker).expect("unblock");
    drop(overwatch);
}

#[tokio::test]
async fn a_moved_install_offers_its_old_records_and_adopting_them_keeps_the_old_folder() {
    let data = scratch_folder("moved-data");
    let before = scratch_install("moved");
    let old_id = Install::open(&before).expect("open").id();
    let mut first = Overwatch::start_with_data(before.clone(), &data);
    let (mut client, snapshot) = connect(&first).await;
    settle(&mut client, snapshot, state_is("stopped")).await;
    drop(client);
    first.kill();

    let after = before.with_file_name(format!("{}-moved", before.file_name().expect("name").to_string_lossy()));
    fs::rename(&before, &after).expect("move the install");
    let second = Overwatch::start_with_data(after.clone(), &data);
    let (mut client, snapshot) = connect(&second).await;
    let offered = settle(&mut client, snapshot, |snapshot| !snapshot["orphans"].as_array().is_none_or(Vec::is_empty)).await;
    assert_eq!(offered["orphans"][0]["id"], json!(old_id));
    assert_eq!(offered["orphans"][0]["install"], json!(Install::open(&after).expect("open").root().with_file_name(before.file_name().expect("name")).display().to_string()));
    assert_eq!(offered["can"]["adopt_ledger"]["allowed"], json!(true));

    let taken = client.call("adopt_ledger", json!({"id": old_id})).await.expect("adopt the ledger");
    let retired = PathBuf::from(taken["retired_as"].as_str().expect("retired"));
    assert!(retired.exists(), "the old folder is kept, renamed");
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let settled = settle(&mut client, snapshot, |snapshot| snapshot["orphans"] == json!([])).await;
    assert_eq!(settled["can"]["adopt_ledger"]["reason"], json!("no_orphans"));
    assert_eq!(
        client.call("adopt_ledger", json!({"id": old_id})).await.expect_err("gone").code,
        "no_orphans",
        "a retired folder is never offered again"
    );
    drop(client);
    drop(second);
    drop(first);
    remove_install(&after);
    common::remove_scratch(&data);
}

#[tokio::test]
async fn a_look_for_moved_installs_that_could_not_finish_is_never_shown_as_none() {
    let data = scratch_folder("orphan-scan-data");
    let install = scratch_install("orphan-scan");
    let conan = data.join("Mosaic").join("conan");
    fs::create_dir_all(&conan).expect("the data folder");
    // A junction to nowhere: listed by the folder, but it can't be checked.
    let id = "0123456789abcdef0123456789abcdef01234567";
    let dangling = conan.join(id);
    let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&dangling).arg(data.join("gone")).output().expect("mklink");
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    let overwatch = Overwatch::start_with_data(install.clone(), &data);
    let (mut client, snapshot) = connect(&overwatch).await;
    let stopped = settle(&mut client, snapshot, state_is("stopped")).await;
    assert_eq!(stopped["orphans"], json!([]));
    let problems = stopped["orphan_problems"].as_array().expect("problems");
    assert!(problems.iter().any(|problem| problem.as_str().is_some_and(|problem| problem.contains(id))), "{problems:?}");
    assert_eq!(stopped["can"]["adopt_ledger"]["reason"], json!("orphan_scan_incomplete"), "an incomplete look is never \"none\"");
    let refused = client.call("adopt_ledger", json!({"id": id})).await.expect_err("refused");
    assert_eq!(refused.code, "orphan_scan_incomplete");
    drop(client);
    drop(overwatch);
    fs::remove_dir(&dangling).expect("remove the junction");
    remove_install(&install);
    common::remove_scratch(&data);
}
