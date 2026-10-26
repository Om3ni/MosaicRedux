#![cfg(test)]
//! Slice 2.3 through the real binary: the overwatch reckons an install's state from its
//! ledger and the world, keeps it true, and adopts a Foreign server only when told
//! (`docs/design/conan-recovery.md` §3, §6 proofs 1–6). The stand-in plays the server;
//! every manager keeps its records in a scratch `LOCALAPPDATA`.

mod common;
mod stage;

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use common::{Manager, data_root, remove_install, scratch_folder, scratch_install};
use mosaic_conan::install::Install;
use mosaic_core::conduit::client::Client;
use mosaic_core::conduit::{Error, Role, code as conduit_code};
use serde_json::{Value, json};
use stage::Stage;

/// How long a test waits for the manager to see a change. Its own tick is one second.
const PATIENCE: Duration = Duration::from_secs(20);

async fn connect(manager: &Manager) -> (Client, Value) {
    let (client, welcome) = Client::connect(&manager.pipe, "test", Role::Operator).await.expect("connect");
    (client, welcome.snapshot)
}

/// Reads snapshots until one satisfies `wanted`, starting from `snapshot`.
async fn settle(client: &mut Client, mut snapshot: Value, wanted: impl Fn(&Value) -> bool) -> Value {
    let waited = tokio::time::timeout(PATIENCE, async {
        while !wanted(&snapshot) {
            snapshot = client.next_event().await.expect("the next snapshot").1;
        }
        snapshot
    });
    waited.await.expect("the manager never reached the expected state")
}

fn state_is(state: &'static str) -> impl Fn(&Value) -> bool {
    move |snapshot| snapshot["state"] == json!(state)
}

async fn adopt(client: &mut Client, snapshot: &Value) -> Result<Value, Error> {
    let server = &snapshot["server"];
    client.call("adopt", json!({"pid": server["pid"], "created": server["created"]})).await
}

/// The install's data folder in a manager's scratch `LOCALAPPDATA`.
fn quarters(install: &std::path::Path) -> PathBuf {
    let install = Install::open(install).expect("open install");
    data_root(install.root()).join("Mosaic").join("conan").join(install.id())
}

fn journal_events(install: &std::path::Path) -> Vec<String> {
    let text = fs::read_to_string(quarters(install).join("journal.jsonl")).expect("journal");
    text.lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("a JSON line")["event"].as_str().expect("event").to_string())
        .collect()
}

/// Starts a manager on the stage, adopts its Foreign server and waits for Running.
async fn adopted(stage: &Stage) -> (Manager, Client) {
    let manager = Manager::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&manager).await;
    let foreign = settle(&mut client, snapshot, state_is("foreign")).await;
    adopt(&mut client, &foreign).await.expect("adopt");
    (manager, client)
}

#[tokio::test]
async fn a_foreign_server_is_adopted_on_request_and_reattached_after_a_manager_restart() {
    let stage = Stage::start();
    let mut manager = Manager::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&manager).await;

    // Found, reported, never touched: Foreign, with its facts and Adopt allowed.
    let foreign = settle(&mut client, snapshot, state_is("foreign")).await;
    assert_eq!(foreign["server"]["pid"], json!(stage.server_pid));
    assert_eq!(foreign["server"]["role"], json!("server"));
    assert_eq!(foreign["server"]["origin"], Value::Null);
    assert_eq!(foreign["can"]["adopt"], json!({"allowed": true, "reason": null}));

    // An observer can see it but not adopt it.
    let (mut hub, _) = Client::connect(&manager.pipe, "hub", Role::Observer).await.expect("observer");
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

    // The manager dies; the server doesn't. A new manager reattaches by the record alone.
    manager.kill();
    let manager = Manager::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&manager).await;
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
    assert!(memoir.contains("overwatch: adopted run"), "the memoir records it too");
    drop(manager);
}

#[tokio::test]
async fn a_watched_exit_is_classified_with_its_exit_code() {
    for (crash, class, code) in [(false, "stopped_outside_mosaic", 0), (true, "crashed", 1)] {
        let mut stage = Stage::start();
        let (manager, mut client) = adopted(&stage).await;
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
        assert_eq!(stopped["unclean_world"], json!(crash));
        drop(manager);
    }
}

/// (stand-in variations, killed rather than closed, expected class, expected reason)
type UnwatchedExit = (&'static [(&'static str, &'static str)], bool, &'static str, Value);

#[tokio::test]
async fn an_exit_while_the_manager_was_down_is_classified_from_the_log_and_the_world() {
    let cases: [UnwatchedExit; 3] = [
        (&[], false, "stopped_outside_mosaic", Value::Null),
        (&[], true, "crashed", Value::Null),
        (&[("STANDIN_KEEP_WAL", "1")], false, "stopped_unverified", json!("wal_left_behind")),
    ];
    for (variations, crash, class, reason) in cases {
        let mut stage = Stage::start_with(variations);
        let (mut manager, client) = adopted(&stage).await;
        drop(client);
        manager.kill();
        if crash {
            stage.kill_server();
        } else {
            stage.close_server();
        }
        let manager = Manager::start_at(stage.root.clone());
        let (mut client, snapshot) = connect(&manager).await;
        let stopped = settle(&mut client, snapshot, state_is("stopped")).await;
        assert_eq!(stopped["last_exit"]["class"], json!(class), "{variations:?} crash={crash}");
        assert_eq!(stopped["last_exit"]["reason"], reason);
        assert_eq!(stopped["last_exit"]["exit_code"], Value::Null, "nobody watched it, so the code is gone");
        assert!(journal_events(&stage.root).iter().any(|event| event == "run_exited_unwatched"));
        drop(manager);
    }
}

#[tokio::test]
async fn a_rotated_log_is_found_by_its_stamp_and_a_new_server_is_foreign() {
    let mut stage = Stage::start();
    let (mut manager, client) = adopted(&stage).await;
    drop(client);
    manager.kill();
    stage.close_server();
    // Someone boots the server again while the manager is away: our run's log is rotated.
    stage.reboot(&[]);
    let manager = Manager::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&manager).await;
    let foreign = settle(&mut client, snapshot, state_is("foreign")).await;
    assert_eq!(foreign["server"]["pid"], json!(stage.server_pid), "the new run is Foreign, never adopted");
    // Its clean close was found in its -backup- log, but the new run has the world open, so the
    // old run's -wal can't be checked: a clean log alone is not the full clean sequence.
    assert_eq!(foreign["last_exit"]["class"], json!("stopped_unverified"), "{}", foreign["last_exit"]);
    assert_eq!(foreign["last_exit"]["reason"], json!("world_in_use"));
    drop(manager);
}

#[tokio::test]
async fn a_missing_log_leaves_the_exit_unverified() {
    let mut stage = Stage::start();
    let (mut manager, client) = adopted(&stage).await;
    drop(client);
    manager.kill();
    stage.close_server();
    fs::remove_dir_all(stage.install().logs()).expect("lose the logs");
    let manager = Manager::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&manager).await;
    let stopped = settle(&mut client, snapshot, state_is("stopped")).await;
    assert_eq!(stopped["last_exit"]["class"], json!("stopped_unverified"));
    assert_eq!(stopped["last_exit"]["reason"], json!("log_missing"));
    drop(manager);
}

#[tokio::test]
async fn a_torn_or_missing_ledger_is_unknown_until_discarded_and_never_deleted() {
    let mut manager = Manager::start();
    let install = manager.install.clone();
    let (mut client, snapshot) = connect(&manager).await;
    settle(&mut client, snapshot, state_is("stopped")).await;
    drop(client);
    manager.kill();

    let ledger = quarters(&install).join("ledger.json");
    for (planted, reason) in [(Some("{\"format\":1,\"install\""), "ledger_unreadable"), (None, "ledger_missing")] {
        match planted {
            Some(torn) => fs::write(&ledger, torn).expect("tear the ledger"),
            None => fs::remove_file(&ledger).expect("lose the ledger"),
        }
        let restarted = Manager::start_at(install.clone());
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
    drop(manager);
}

#[tokio::test]
async fn a_suspended_stub_is_foreign_with_no_cpu_and_is_not_adopted() {
    let mut stage = Stage::start();
    stage.kill_server();
    let stub = stage.suspended_stub();
    let manager = Manager::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&manager).await;
    let foreign = settle(&mut client, snapshot, state_is("foreign")).await;
    assert_eq!(foreign["server"]["pid"], json!(stub));
    assert_eq!(foreign["server"]["role"], json!("stub"));
    assert_eq!(foreign["server"]["cpu_used"], json!(false), "zero CPU time since creation");
    assert_eq!(foreign["can"]["adopt"]["reason"], json!("not_a_server"));
    assert_eq!(adopt(&mut client, &foreign).await.expect_err("refused").code, "not_a_server");
    drop(manager);
}

#[tokio::test]
async fn adopt_changes_nothing_when_the_ledger_cannot_be_written() {
    let stage = Stage::start();
    let manager = Manager::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&manager).await;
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
    drop(manager);
}

#[tokio::test]
async fn a_moved_install_offers_its_old_records_and_adopting_them_keeps_the_old_folder() {
    let data = scratch_folder("moved-data");
    let before = scratch_install("moved");
    let old_id = Install::open(&before).expect("open").id();
    let mut first = Manager::start_with_data(before.clone(), &data);
    let (mut client, snapshot) = connect(&first).await;
    settle(&mut client, snapshot, state_is("stopped")).await;
    drop(client);
    first.kill();

    let after = before.with_file_name(format!("{}-moved", before.file_name().expect("name").to_string_lossy()));
    fs::rename(&before, &after).expect("move the install");
    let second = Manager::start_with_data(after.clone(), &data);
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
