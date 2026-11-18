#![cfg(test)]
//! Slice 4.2 through the real binary: a start creates the stand-in's stub suspended, records
//! it, resumes it, identifies its server as the stub's child and sees it to Ready
//! (`conan-lifecycle.md` §3, `conan-recovery.md` §4.1, and their amendments of 2026-11-08).
//!
//! An Overwatch starts a server only outside any job that could end it, and cargo runs every test
//! inside a job that forbids leaving it. So the tests in which the Overwatch really spawns are
//! ignored under `cargo test`; `tools/Gates/cargo-test.bat` runs them directly, outside cargo's
//! job (`tools/Gates/outside-cargo.py`). The rest run under cargo, and the first relies on its
//! job.

mod common;
mod helm;
mod stage;

use std::fs;
use std::net::UdpSocket;
use std::path::Path;
use std::time::Duration;

use common::{Overwatch, cli};
use helm::{connect, in_order, last_journaled, ledger, op_status, outcome_of, quarters, ready, residents, settle, state_is};
use conan_dlo::install::Install;
use serde_json::{Value, json};
use stage::{EmptyStage, Stage, alive, cpu_time, created_of};

fn plant_start(install: &Path, operation: Value) {
    let mut record = ledger(install);
    record["operation"] = operation;
    fs::write(quarters(install).join("ledger.json"), record.to_string()).expect("plant the start's record");
}

// ---- under cargo -------------------------------------------------------------------------

#[tokio::test]
async fn inside_cargo_s_job_a_start_is_refused_and_nothing_runs() {
    let stage = EmptyStage::new();
    let (overwatch, mut client, _) = ready(&stage, &[]).await;
    let refused = client.call("start", Value::Null).await.expect_err("refused inside a job that keeps its children");
    assert_eq!(refused.code, "overwatch_in_job", "{refused:?} (this test runs under cargo test, whose job forbids leaving it)");
    assert_eq!(residents(&stage.root), 0, "no stub was left behind");
    assert_eq!(ledger(&stage.root)["operation"], Value::Null, "the start's record was rolled back");
    let failed = last_journaled(&stage.root, "start_failed");
    assert_eq!((failed["stage"].clone(), failed["code"].clone()), (json!("spawning"), json!("overwatch_in_job")));
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    assert_eq!((snapshot["state"].clone(), snapshot["start"].clone()), (json!("stopped"), Value::Null));
    drop(overwatch);
}

#[tokio::test]
async fn a_start_its_preflight_refuses_spawns_nothing_and_names_every_refusal() {
    let stage = EmptyStage::new();
    let (overwatch, mut client, ports) = ready(&stage, &[]).await;
    let held = UdpSocket::bind(("127.0.0.1", ports[1])).expect("hold the query port");
    let refused = client.call("start", Value::Null).await.expect_err("refused");
    assert_eq!(refused.code, "port_in_use", "{refused:?}");
    assert_eq!(refused.params.get("kind").map(String::as_str), Some("query"));

    let mods = stage.root.join(r"ConanSandbox\Mods");
    fs::create_dir_all(&mods).expect("the Mods folder");
    fs::write(mods.join("modlist.txt"), format!("{}\r\n", mods.join("Gone.pak").display())).expect("modlist");
    let refused = client.call("start", Value::Null).await.expect_err("refused");
    assert_eq!(refused.code, "port_in_use", "the first refusal, as the preflight orders them");
    assert_eq!(refused.params.get("also").map(String::as_str), Some("mod_missing"), "{refused:?}");
    drop(held);

    assert_eq!(residents(&stage.root), 0);
    assert_eq!(ledger(&stage.root)["operation"], Value::Null);
    assert_eq!(last_journaled(&stage.root, "start_refused")["refusals"], json!(["port_in_use", "mod_missing"]));
    drop(overwatch);
}

#[tokio::test]
async fn a_server_already_running_from_the_install_refuses_a_start() {
    let mut stage = Stage::start();
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let foreign = settle(&mut client, snapshot, state_is("foreign")).await;
    assert_eq!(foreign["can"]["start"], json!({"allowed": false, "reason": "install_in_use"}));
    let refused = client.call("start", Value::Null).await.expect_err("refused");
    assert_eq!(refused.code, "install_in_use");
    stage.close_server();
    drop(overwatch);
}

#[tokio::test]
async fn a_stub_recorded_but_never_resumed_is_resumed_by_the_next_overwatch() {
    let mut stage = EmptyStage::new();
    let (mut overwatch, _client, ports) = ready(&stage, &[]).await;
    overwatch.kill();
    let (pid, thread) = stage.suspended_stub(ports);
    plant_start(&stage.root, json!({
        "op_id": "start-1",
        "kind": "start",
        "requested_at": "2026-11-08T00:00:00.0000000Z",
        "stage": "spawned",
        "ports": {"game": ports[0], "query": ports[1]},
        "stub": {"pid": pid, "created": created_of(pid), "image": Install::open(&stage.root).expect("open the install").stub().display().to_string(), "thread": thread},
    }));
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let running = settle(&mut client, snapshot, state_is("running")).await;
    assert_eq!(running["server"]["origin"], json!("spawned"));
    assert_eq!(last_journaled(&stage.root, "stub_resumed")["found"], json!("Resumed { was: 1 }"));
    in_order(&stage.root, &["stub_resumed", "server_identified", "start_done"]);
    assert_eq!(last_journaled(&stage.root, "start_done")["ports_as_asked"], json!(true));
    assert_eq!(ledger(&stage.root)["operation"], Value::Null);
    drop(overwatch);
}

#[tokio::test]
async fn a_spawn_interrupted_before_its_stub_was_recorded_is_never_retried() {
    let mut stage = EmptyStage::new();
    let (mut overwatch, _client, ports) = ready(&stage, &[]).await;
    overwatch.kill();
    let (pid, _) = stage.suspended_stub(ports);
    plant_start(&stage.root, json!({
        "op_id": "start-1",
        "kind": "start",
        "requested_at": "2026-11-08T00:00:00.0000000Z",
        "stage": "spawning",
        "ports": {"game": ports[0], "query": ports[1]},
    }));
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let foreign = settle(&mut client, snapshot, state_is("foreign")).await;
    let server = &foreign["server"];
    assert_eq!((server["pid"].clone(), server["role"].clone(), server["cpu_used"].clone()), (json!(pid), json!("stub"), json!(false)));
    assert_eq!(foreign["start"], Value::Null);
    assert_eq!(last_journaled(&stage.root, "start_interrupted")["stage"], json!("spawning"));
    assert_eq!(ledger(&stage.root)["operation"], Value::Null);
    // A client that missed its op_done asks after it (`conan-recovery.md` §5).
    let status = op_status(&mut client, &json!("start-1")).await.expect("op_status");
    assert_eq!((status["kind"].clone(), status["outcome"]["err"]["code"].clone()), (json!("start"), json!("start_interrupted")), "{status}");
    // Nothing resumes it: a few looks later it still hasn't run.
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(alive(pid));
    assert_eq!(cpu_time(pid), 0, "never resumed");
    drop(overwatch);
}

// ---- outside cargo's job -----------------------------------------------------------------

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn a_start_runs_its_stub_suspended_then_resumed_and_its_server_to_ready() {
    let stage = EmptyStage::new();
    let (mut overwatch, mut client, ports) = ready(&stage, &[]).await;
    let output = cli(&stage.root, "start", &[]);
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    let started: Value = serde_json::from_slice(&output.stdout).expect("the start's result");
    assert_eq!(
        (started["game_port"].clone(), started["query_port"].clone(), started["ports_as_asked"].clone()),
        (json!(ports[0]), json!(ports[1]), json!(true))
    );
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let running = settle(&mut client, snapshot, state_is("running")).await;
    assert_eq!(running["server"]["pid"], started["pid"]);
    assert_eq!((running["server"]["origin"].clone(), running["server"]["started_by_stub"].clone()), (json!("spawned"), json!(true)));
    assert_eq!((running["start"].clone(), running["can"]["start"]["reason"].clone()), (Value::Null, json!("already_running")));
    let record = ledger(&stage.root);
    assert_eq!(record["run"]["origin"], json!("spawned"));
    assert!(record["run"]["stub_pid"].is_u64() && record["run"]["log_open_stamp"].is_string(), "{record}");
    assert_eq!(record["operation"], Value::Null);
    in_order(&stage.root, &["start_requested", "stub_spawned", "stub_resumed", "server_identified", "start_done"]);
    let requested = last_journaled(&stage.root, "start_requested");
    let told = json!([format!("-Port={}", ports[0]), format!("-QueryPort={}", ports[1])]);
    assert_eq!(requested["arguments"], told, "the stub is told its ports and nothing else");

    // Detached: the Overwatch dies and the server doesn't; the next Overwatch reattaches by the record.
    let pid = started["pid"].as_u64().expect("the server's PID") as u32;
    overwatch.kill();
    assert!(alive(pid), "the server outlived its Overwatch");
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let again = settle(&mut client, snapshot, state_is("running")).await;
    assert_eq!((again["server"]["pid"].clone(), again["server"]["origin"].clone()), (json!(pid), json!("spawned")));

    // Mosaic's own stop of a server it started is verified, as any other.
    let output = cli(&stage.root, "stop", &[]);
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    drop(overwatch);
}

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn a_slow_boot_is_starting_until_its_ports_are_owned_and_a_repeat_joins_it() {
    let stage = EmptyStage::new();
    let (overwatch, mut client, ports) = ready(&stage, &[("STANDIN_BOOT_MS", "4000")]).await;
    let requested = client.call("start", Value::Null).await.expect("start");
    assert_eq!((requested["joined"].clone(), requested["warnings"].clone()), (json!(false), json!([])));
    let again = client.call("start", Value::Null).await.expect("a repeat");
    assert_eq!((again["op_id"].clone(), again["joined"].clone()), (requested["op_id"].clone(), json!(true)), "joined, not repeated");
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let booting = settle(&mut client, snapshot, |snapshot| snapshot["start"]["stage"] == json!("starting")).await;
    assert_eq!((booting["state"].clone(), booting["server"]["role"].clone()), (json!("starting"), json!("server")));
    assert_eq!(booting["start"]["ports"], json!({"game": ports[0], "query": ports[1]}));
    assert_eq!(booting["can"]["start"]["reason"], json!("starting"));
    let (outcome, stages) = outcome_of(&mut client, &requested["op_id"]).await;
    assert_eq!(outcome["ok"]["ports_as_asked"], json!(true), "{outcome}");
    assert!(stages.iter().any(|stage| stage == "starting"), "{stages:?}");
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    assert_eq!(snapshot["state"], json!("running"));
    assert_eq!(residents(&stage.root), 2, "one stub and one server: nothing was started twice");
    drop(overwatch);
}

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn a_server_that_dies_while_booting_fails_the_start_and_its_exit_is_classified() {
    let stage = EmptyStage::new();
    let (overwatch, mut client, _) = ready(&stage, &[("STANDIN_FAIL_BOOT_MS", "3000")]).await;
    let output = cli(&stage.root, "start", &[]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(5), "{stderr}");
    assert!(stderr.contains("error[start_failed]"), "{stderr}");
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let stopped = settle(&mut client, snapshot, state_is("stopped")).await;
    let last_exit = &stopped["last_exit"];
    assert_eq!((last_exit["class"].clone(), last_exit["exit_code"].clone()), (json!("crashed"), json!(3)));
    assert_eq!(last_exit["recoverable"], json!(true), "a crash of a run Mosaic spawned");
    assert_eq!((stopped["start"].clone(), ledger(&stage.root)["operation"].clone()), (Value::Null, Value::Null));
    let failed = last_journaled(&stage.root, "start_failed");
    assert_eq!((failed["class"].clone(), failed["exit_code"].clone()), (json!("crashed"), json!(3)));
    drop(overwatch);
}

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn a_stub_that_exits_before_its_server_appears_fails_the_start() {
    let stage = EmptyStage::new();
    let (overwatch, mut client, _) = ready(&stage, &[("STANDIN_STUB_EXIT", "1")]).await;
    let requested = client.call("start", Value::Null).await.expect("start");
    let (outcome, _) = outcome_of(&mut client, &requested["op_id"]).await;
    let error = &outcome["err"];
    assert_eq!(error["code"], json!("start_failed"), "{outcome}");
    assert_eq!((error["params"]["stage"].clone(), error["params"]["exit_code"].clone()), (json!("identifying"), json!("1")));
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    assert_eq!((snapshot["state"].clone(), snapshot["last_exit"].clone(), snapshot["start"].clone()), (json!("stopped"), Value::Null, Value::Null));
    assert_eq!(residents(&stage.root), 0);
    // It left nothing in the snapshot; op_status still has its outcome.
    let status = op_status(&mut client, &requested["op_id"]).await.expect("op_status");
    assert_eq!(status["outcome"], outcome, "the outcome its op_done carried");
    drop(overwatch);
}

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn a_stop_during_boot_takes_the_start_s_place_and_is_verified() {
    let stage = EmptyStage::new();
    let (overwatch, mut client, _) = ready(&stage, &[("STANDIN_BOOT_MS", "15000")]).await;
    let requested = client.call("start", Value::Null).await.expect("start");
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let booting = settle(&mut client, snapshot, |snapshot| {
        snapshot["start"]["stage"] == json!("starting") && snapshot["server"]["control_window"] == json!(true)
    })
    .await;
    assert_eq!(booting["can"]["stop"], json!({"allowed": true, "reason": null}));
    let stop = client.call("stop", Value::Null).await.expect("stop");
    let (start_outcome, _) = outcome_of(&mut client, &requested["op_id"]).await;
    assert_eq!((start_outcome["err"]["code"].clone(), start_outcome["err"]["params"]["by"].clone()), (json!("start_abandoned"), stop["op_id"].clone()));
    let (stop_outcome, _) = outcome_of(&mut client, &stop["op_id"]).await;
    assert_eq!(stop_outcome["ok"]["class"], json!("stopped_by_mosaic"), "{stop_outcome}");
    assert_eq!(ledger(&stage.root)["operation"], Value::Null);
    drop(overwatch);
}

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn a_start_s_server_without_a_control_window_may_only_be_forced() {
    let stage = EmptyStage::new();
    let (overwatch, mut client, _) = ready(&stage, &[("STANDIN_NO_WINDOW", "1")]).await;
    let requested = client.call("start", Value::Null).await.expect("start");
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let windowless = settle(&mut client, snapshot, |snapshot| {
        snapshot["start"]["stage"] == json!("starting") && snapshot["server"]["role"] == json!("server")
    })
    .await;
    // Never Running without its window, and never Unknown while its own start lasts. An idle
    // stand-in may already read as Stalled, with what it was doing as the reason.
    let state = (windowless["state"].clone(), windowless["reason"].clone());
    assert!(state == (json!("starting"), Value::Null) || state == (json!("stalled"), json!("starting")), "{state:?}");
    assert_eq!(windowless["can"]["stop"]["reason"], json!("no_control_window"));
    assert_eq!(windowless["can"]["force_stop"], json!({"allowed": true, "reason": null}));
    let server = &windowless["server"];
    let forced = client.call("force_stop", json!({"pid": server["pid"], "created": server["created"]})).await.expect("force");
    let (start_outcome, _) = outcome_of(&mut client, &requested["op_id"]).await;
    assert_eq!((start_outcome["err"]["code"].clone(), start_outcome["err"]["params"]["by"].clone()), (json!("start_abandoned"), forced["op_id"].clone()));
    let (force_outcome, _) = outcome_of(&mut client, &forced["op_id"]).await;
    assert_eq!((force_outcome["ok"]["class"].clone(), force_outcome["ok"]["reason"].clone()), (json!("stopped_unverified"), json!("forced")));
    drop(overwatch);
}

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn an_overwatch_lost_mid_boot_is_succeeded_by_one_that_sees_the_start_through() {
    let stage = EmptyStage::new();
    let (mut overwatch, mut client, _) = ready(&stage, &[("STANDIN_BOOT_MS", "8000")]).await;
    let requested = client.call("start", Value::Null).await.expect("start");
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, snapshot, |snapshot| snapshot["start"]["stage"] == json!("starting")).await;
    overwatch.kill();
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    assert_ne!(snapshot["state"], json!("stopped"), "never Stopped before reckoning");
    let resumed = settle(&mut client, snapshot, state_is("starting")).await;
    assert_eq!((resumed["start"]["op_id"].clone(), resumed["server"]["origin"].clone()), (requested["op_id"].clone(), json!("spawned")));
    let (outcome, _) = outcome_of(&mut client, &requested["op_id"]).await;
    assert_eq!(outcome["ok"]["ports_as_asked"], json!(true), "{outcome}");
    assert_eq!(ledger(&stage.root)["operation"], Value::Null);
    drop(overwatch);
}
