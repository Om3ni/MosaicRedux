#![cfg(test)]
//! Slice 4.3 through the real binary: Restart, an ordinary stop, verified, then an ordinary
//! start (`conan-lifecycle.md` §5, `conan-recovery.md` §4.3 and its amendment of 2026-11-08,
//! slice 4.3 opening), and `op_status` (§5).
//!
//! As in `start.rs`, the tests in which the Overwatch really starts a server are ignored under
//! `cargo test` and run outside cargo's job by `tools/Gates/cargo-test.bat`
//! (`tools/Gates/outside-cargo.py`). The rest run under cargo.

mod common;
mod helm;
mod stage;

use std::fs;
use std::path::Path;
use std::time::Duration;

use common::{Overwatch, cli};
use helm::{
    adopted, connect, in_order, journal, last_journaled, ledger, on_server, op_status, outcome_of, quarters, ready, reason_is,
    residents, settle, state_is,
};
use mosaic_core::conduit::Role;
use mosaic_core::conduit::client::Client;
use serde_json::{Value, json};
use stage::{EmptyStage, Stage, alive};

/// A mod list naming a mod that doesn't exist, which refuses any start.
fn plant_missing_mod(install: &Path) {
    let mods = install.join(r"ConanSandbox\Mods");
    fs::create_dir_all(&mods).expect("the Mods folder");
    fs::write(mods.join("modlist.txt"), format!("{}\r\n", mods.join("Gone.pak").display())).expect("modlist");
}

/// The journal's `op_done` entries, each `(op_id, kind)`, in order.
fn op_dones(install: &Path) -> Vec<(Value, Value)> {
    journal(install).into_iter().filter(|entry| entry["event"] == json!("op_done")).map(|entry| (entry["op_id"].clone(), entry["kind"].clone())).collect()
}

/// An Overwatch that has started the stand-in and seen it Running.
async fn running(stage: &EmptyStage, vars: &[(&str, &str)]) -> (Overwatch, Client, Value) {
    let (overwatch, mut client, _) = ready(stage, vars).await;
    let started = client.call("start", Value::Null).await.expect("start");
    let (outcome, _) = outcome_of(&mut client, &started["op_id"]).await;
    assert!(outcome["ok"].is_object(), "{outcome}");
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let running = settle(&mut client, snapshot, state_is("running")).await;
    (overwatch, client, running)
}

/// The snapshot once the restart's stop has been taken by the server.
async fn restart_stop_taken(client: &mut Client) -> Value {
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(client, snapshot, |seen| seen["restart"]["stage"] == json!("stopping") && seen["stop"]["acknowledged"] == json!(true)).await
}

/// Nothing runs from the install, a few looks after the restart ended: no start followed.
async fn nothing_starts(install: &Path) {
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(residents(install), 0, "no start followed");
}

// ---- under cargo -------------------------------------------------------------------------

#[tokio::test]
async fn a_restart_that_couldnt_finish_is_refused_before_its_stop_is_sent() {
    let stage = Stage::start();
    let (overwatch, mut client) = adopted(&stage).await;
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let running = settle(&mut client, snapshot, state_is("running")).await;
    assert_eq!(running["can"]["restart"], json!({"allowed": true, "reason": null}));

    // A mod list its start would refuse: refused now, with nothing posted.
    plant_missing_mod(&stage.root);
    let refused = client.call("restart", Value::Null).await.expect_err("refused");
    assert_eq!(refused.code, "mod_missing", "{refused:?}");
    assert!(alive(stage.server_pid), "the server was never asked to stop");
    let record = ledger(&stage.root);
    assert_eq!((record["stop"].clone(), record["restart"].clone()), (Value::Null, Value::Null));
    assert_eq!(last_journaled(&stage.root, "restart_refused")["refusals"], json!(["mod_missing"]));
    assert!(!journal(&stage.root).iter().any(|entry| entry["event"] == json!("stop_requested")));
    fs::remove_file(stage.root.join(r"ConanSandbox\Mods\modlist.txt")).expect("the mod list goes");

    // A run whose log can't be found: its stop could never be verified. The stand-in keeps its
    // log open as the server does, so the record is made to name a log no file carries.
    drop(client);
    let mut overwatch = overwatch;
    overwatch.kill();
    let mut planted = ledger(&stage.root);
    planted["run"]["log_open_stamp"] = json!("01/01/20 00:00:00");
    fs::write(quarters(&stage.root).join("ledger.json"), planted.to_string()).expect("plant the run's record");
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let blind = settle(&mut client, snapshot, reason_is("log_missing")).await;
    assert_eq!(blind["can"]["restart"], json!({"allowed": false, "reason": "log_missing"}));
    assert_eq!(blind["can"]["stop"]["allowed"], json!(true), "a plain stop is still offered");
    let refused = client.call("restart", Value::Null).await.expect_err("refused");
    assert_eq!(refused.code, "log_missing");
    assert!(alive(stage.server_pid));
    drop(overwatch);
}

#[tokio::test]
async fn with_nothing_running_a_restart_is_refused_and_start_is_the_way() {
    let stage = EmptyStage::new();
    let (overwatch, mut client, _) = ready(&stage, &[]).await;
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    assert_eq!(snapshot["can"]["restart"], json!({"allowed": false, "reason": "not_running"}));
    assert_eq!(client.call("restart", Value::Null).await.expect_err("refused").code, "not_running");
    assert_eq!(ledger(&stage.root)["restart"], Value::Null);
    drop(overwatch);
}

#[tokio::test]
async fn a_manual_restart_found_between_its_stop_and_its_start_is_never_continued() {
    let stage = EmptyStage::new();
    let (mut overwatch, _client, _) = ready(&stage, &[]).await;
    overwatch.kill();
    let mut planted = ledger(&stage.root);
    planted["restart"] = json!({"op_id": "restart-1", "requested_at": "2026-11-08T00:00:00.0000000Z", "stage": "stopped", "stop": "stop-1"});
    fs::write(quarters(&stage.root).join("ledger.json"), planted.to_string()).expect("plant the restart");
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let stopped = settle(&mut client, snapshot, |seen| seen["state"] == json!("stopped") && seen["restart"].is_null()).await;
    assert_eq!(stopped["can"]["start"], json!({"allowed": true, "reason": null}), "Start is offered instead");
    assert_eq!(ledger(&stage.root)["restart"], Value::Null);
    let status = op_status(&mut client, &json!("restart-1")).await.expect("op_status");
    let error = &status["outcome"]["err"];
    assert_eq!((status["kind"].clone(), error["code"].clone(), error["params"]["stage"].clone()), (json!("restart"), json!("restart_interrupted"), json!("stopped")));
    nothing_starts(&stage.root).await;
    drop(overwatch);
}

#[tokio::test]
async fn op_status_says_unknown_for_an_operation_never_held_and_observers_may_ask() {
    let stage = EmptyStage::new();
    let (overwatch, _client, _) = ready(&stage, &[]).await;
    let (mut observer, _) = Client::connect(&overwatch.pipe, "test", Role::Observer).await.expect("connect as an observer");
    let unknown = op_status(&mut observer, &json!("stop-1")).await.expect_err("unknown");
    assert_eq!(unknown.code, "op_unknown", "{unknown:?}");
    assert_eq!(observer.call("restart", Value::Null).await.expect_err("an observer can't command").code, "observer_cannot_command");
    drop(overwatch);
}

// ---- outside cargo's job -----------------------------------------------------------------

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn a_restart_is_a_verified_stop_then_a_start_and_each_operation_ends_once() {
    let stage = EmptyStage::new();
    let (overwatch, mut client, running) = running(&stage, &[]).await;
    let old = running["server"]["pid"].clone();
    let output = cli(&stage.root, "restart", &[]);
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    let restarted: Value = serde_json::from_slice(&output.stdout).expect("the restart's result");
    let (stopped, started) = (&restarted["stopped"], &restarted["started"]);
    assert_eq!((stopped["class"].clone(), stopped["pid"].clone()), (json!("stopped_by_mosaic"), old.clone()), "{restarted}");
    assert_eq!(started["ports_as_asked"], json!(true));
    assert_ne!(started["pid"], old, "a new run");

    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let again = settle(&mut client, snapshot, |seen| seen["state"] == json!("running") && seen["restart"].is_null()).await;
    assert_eq!((again["server"]["pid"].clone(), again["server"]["origin"].clone()), (started["pid"].clone(), json!("spawned")));
    let record = ledger(&stage.root);
    assert_eq!((record["restart"].clone(), record["operation"].clone(), record["stop"].clone()), (Value::Null, Value::Null, Value::Null));
    assert_eq!(residents(&stage.root), 2, "one stub and one server");

    // In order, and every operation ended once: the stop, then the start, then the restart.
    in_order(&stage.root, &["stop_requested", "restart_requested", "world_assayed", "run_exited", "restart_stopped", "start_requested", "start_done"]);
    let requested = last_journaled(&stage.root, "restart_requested");
    let restart_id = requested["op_id"].clone();
    assert_eq!(last_journaled(&stage.root, "start_requested")["restart"], restart_id);
    let dones = op_dones(&stage.root);
    let tail = &dones[dones.len() - 3..];
    assert_eq!(
        tail.iter().map(|(_, kind)| kind.clone()).collect::<Vec<_>>(),
        [json!("stop"), json!("start"), json!("restart")],
        "{dones:?}"
    );
    assert_eq!((tail[0].0.clone(), tail[2].0.clone()), (requested["stop"].clone(), restart_id.clone()));
    assert_eq!(dones.iter().filter(|(op_id, _)| *op_id == restart_id).count(), 1);
    let status = op_status(&mut client, &restart_id).await.expect("op_status");
    assert_eq!(status["outcome"]["ok"], restarted, "op_status has the same outcome");
    drop(overwatch);
}

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn a_restart_whose_stop_dies_halts_with_the_server_stopped_and_records_the_restart_in_the_crash() {
    let stage = EmptyStage::new();
    let (overwatch, mut client, _) = running(&stage, &[("STANDIN_DIE_ON_CLOSE", "3")]).await;
    let output = cli(&stage.root, "restart", &[]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(3), "{stderr}");
    assert!(stderr.contains("error[restart_halted]"), "{stderr}");
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let stopped = settle(&mut client, snapshot, |seen| seen["state"] == json!("stopped") && seen["restart"].is_null()).await;
    let last_exit = &stopped["last_exit"];
    assert_eq!((last_exit["class"].clone(), last_exit["reason"].clone()), (json!("stopped_unverified"), json!("exit_code_nonzero")));
    assert_eq!(last_exit["recoverable"], json!(false));
    let requested = last_journaled(&stage.root, "restart_requested");
    let crash: Value = serde_json::from_slice(&fs::read(Path::new(last_exit["crash_record"].as_str().expect("a crash record")).join("crash.json")).expect("crash.json")).expect("json");
    assert_eq!(crash["format"], json!(3));
    let under_way = &crash["under_way"];
    assert_eq!((under_way["restart"]["op_id"].clone(), under_way["restart"]["stage"].clone()), (requested["op_id"].clone(), json!("stopping")));
    assert_eq!((under_way["stop"]["op_id"].clone(), under_way["start"].clone()), (requested["stop"].clone(), Value::Null));
    let status = op_status(&mut client, &requested["op_id"]).await.expect("op_status");
    assert_eq!(status["outcome"]["err"]["params"]["reason"], json!("exit_code_nonzero"));
    nothing_starts(&stage.root).await;
    drop(overwatch);
}

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn a_start_refused_after_a_verified_stop_ends_the_restart_and_a_repeat_joins_it() {
    let stage = EmptyStage::new();
    let (overwatch, mut client, _) = running(&stage, &[("STANDIN_TEARDOWN_MS", "3000")]).await;
    let requested = client.call("restart", Value::Null).await.expect("restart");
    assert_eq!(requested["joined"], json!(false));
    let again = client.call("restart", Value::Null).await.expect("a repeat");
    assert_eq!((again["op_id"].clone(), again["joined"].clone()), (requested["op_id"].clone(), json!(true)), "joined, not repeated");
    let taken = restart_stop_taken(&mut client).await;
    assert_eq!((taken["state"].clone(), taken["can"]["start"]["reason"].clone()), (json!("stopping"), json!("restarting")));
    assert_eq!(taken["can"]["restart"]["reason"], json!("restarting"));
    // While the old run tears down, its mod list changes to one no start can take.
    plant_missing_mod(&stage.root);
    let (outcome, _) = outcome_of(&mut client, &requested["op_id"]).await;
    let error = &outcome["err"];
    assert_eq!((error["code"].clone(), error["params"]["code"].clone()), (json!("restart_start_failed"), json!("mod_missing")), "{outcome}");
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let stopped = settle(&mut client, snapshot, state_is("stopped")).await;
    assert_eq!((stopped["last_exit"]["class"].clone(), stopped["restart"].clone()), (json!("stopped_by_mosaic"), Value::Null));
    assert_eq!(stopped["can"]["stop"]["reason"], json!("not_running"), "with the restart over, nothing is left to stop");
    assert_eq!(last_journaled(&stage.root, "start_refused")["restart"], requested["op_id"]);
    nothing_starts(&stage.root).await;
    drop(overwatch);
}

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn a_stop_during_a_restart_joins_its_stop_and_no_start_follows() {
    let stage = EmptyStage::new();
    let (overwatch, mut client, _) = running(&stage, &[("STANDIN_TEARDOWN_MS", "4000")]).await;
    let requested = client.call("restart", Value::Null).await.expect("restart");
    let taken = restart_stop_taken(&mut client).await;
    let stop_id = taken["restart"]["stop"].clone();
    assert_eq!(taken["stop"]["op_id"], stop_id);
    assert_eq!(taken["can"]["stop"], json!({"allowed": true, "reason": null}), "a Stop makes the restart give way, so it's offered");
    let stop = client.call("stop", Value::Null).await.expect("stop");
    assert_eq!((stop["op_id"].clone(), stop["joined"].clone()), (stop_id.clone(), json!(true)), "the stop under way is joined");
    let (restart_outcome, _) = outcome_of(&mut client, &requested["op_id"]).await;
    assert_eq!((restart_outcome["err"]["code"].clone(), restart_outcome["err"]["params"]["by"].clone()), (json!("restart_abandoned"), stop_id.clone()));
    let (stop_outcome, _) = outcome_of(&mut client, &stop_id).await;
    assert_eq!(stop_outcome["ok"]["class"], json!("stopped_by_mosaic"), "{stop_outcome}");
    assert_eq!(journal(&stage.root).iter().filter(|entry| entry["event"] == json!("stop_requested")).count(), 1, "one stop was posted, never two");
    nothing_starts(&stage.root).await;
    drop(overwatch);
}

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn a_force_during_a_restart_takes_its_place() {
    let stage = EmptyStage::new();
    let (overwatch, mut client, _) = running(&stage, &[("STANDIN_HANG_ON_CLOSE", "1")]).await;
    let requested = client.call("restart", Value::Null).await.expect("restart");
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let stalled = settle(&mut client, snapshot, |seen| seen["can"]["force_stop"]["allowed"] == json!(true)).await;
    assert_eq!(stalled["restart"]["stage"], json!("stopping"));
    let forced = on_server(&mut client, "force_stop", &stalled).await.expect("force");
    let (restart_outcome, _) = outcome_of(&mut client, &requested["op_id"]).await;
    assert_eq!((restart_outcome["err"]["code"].clone(), restart_outcome["err"]["params"]["by"].clone()), (json!("restart_abandoned"), forced["op_id"].clone()));
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let stopped = settle(&mut client, snapshot, state_is("stopped")).await;
    assert_eq!((stopped["last_exit"]["reason"].clone(), stopped["restart"].clone()), (json!("forced"), Value::Null));
    nothing_starts(&stage.root).await;
    drop(overwatch);
}

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn an_overwatch_lost_during_a_restart_s_stop_sees_the_stop_through_and_never_starts() {
    let stage = EmptyStage::new();
    let (mut overwatch, mut client, _) = running(&stage, &[("STANDIN_TEARDOWN_MS", "6000")]).await;
    let requested = client.call("restart", Value::Null).await.expect("restart");
    let taken = restart_stop_taken(&mut client).await;
    let stop_id = taken["restart"]["stop"].clone();
    overwatch.kill();
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let stopped = settle(&mut client, snapshot, state_is("stopped")).await;
    assert_eq!((stopped["last_exit"]["class"].clone(), stopped["last_exit"]["op_id"].clone()), (json!("stopped_by_mosaic"), stop_id));
    assert_eq!((stopped["restart"].clone(), stopped["can"]["start"]["allowed"].clone()), (Value::Null, json!(true)), "Start is offered instead");
    let status = op_status(&mut client, &requested["op_id"]).await.expect("op_status");
    let error = &status["outcome"]["err"];
    assert_eq!((error["code"].clone(), error["params"]["stage"].clone()), (json!("restart_interrupted"), json!("stopping")), "{status}");
    nothing_starts(&stage.root).await;
    drop(overwatch);
}

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn an_overwatch_lost_during_a_restart_s_start_is_succeeded_by_one_that_finishes_it() {
    let stage = EmptyStage::new();
    let (mut overwatch, mut client, _) = running(&stage, &[("STANDIN_BOOT_MS", "6000")]).await;
    let requested = client.call("restart", Value::Null).await.expect("restart");
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let booting = settle(&mut client, snapshot, |seen| seen["restart"]["stage"] == json!("starting") && seen["start"]["stage"] == json!("starting")).await;
    assert_eq!(booting["restart"]["start"], booting["start"]["op_id"]);
    overwatch.kill();
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let (outcome, _) = outcome_of(&mut client, &requested["op_id"]).await;
    assert_eq!(outcome["ok"]["stopped"]["class"], json!("stopped_by_mosaic"), "{outcome}");
    assert_eq!(outcome["ok"]["started"]["pid"], booting["server"]["pid"]);
    let running = settle(&mut client, snapshot, |seen| seen["state"] == json!("running") && seen["restart"].is_null()).await;
    assert_eq!(running["server"]["origin"], json!("spawned"));
    drop(overwatch);
}

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn a_restart_during_a_start_takes_the_start_s_place_and_sees_its_own_through() {
    let stage = EmptyStage::new();
    let (overwatch, mut client, _) = ready(&stage, &[("STANDIN_BOOT_MS", "5000")]).await;
    let started = client.call("start", Value::Null).await.expect("start");
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let booting = settle(&mut client, snapshot, |seen| {
        seen["start"]["stage"] == json!("starting") && seen["server"]["control_window"] == json!(true)
    })
    .await;
    assert_eq!(booting["can"]["restart"], json!({"allowed": true, "reason": null}));
    let requested = client.call("restart", Value::Null).await.expect("restart");
    // Read from the journal: waiting on snapshots here could pass the start's op_done by.
    let stop_id = last_journaled(&stage.root, "restart_requested")["stop"].clone();
    let (start_outcome, _) = outcome_of(&mut client, &started["op_id"]).await;
    assert_eq!((start_outcome["err"]["code"].clone(), start_outcome["err"]["params"]["by"].clone()), (json!("start_abandoned"), stop_id));
    let (outcome, _) = outcome_of(&mut client, &requested["op_id"]).await;
    assert_eq!(outcome["ok"]["stopped"]["class"], json!("stopped_by_mosaic"), "{outcome}");
    drop(overwatch);
}
