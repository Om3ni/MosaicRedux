#![cfg(test)]
//! Slices 3.1 and 3.2 through the real binary: Stop, requested → acknowledged → exited →
//! verified (`docs/design/conan-lifecycle.md` §4), and the explicit scuttle
//! (`conan-lifecycle.md`, amendment of 2026-10-26, items 1–4; `conan-recovery.md` §4.2 and
//! its amendment of the same date). The stand-in plays the server, with the variations that
//! make each path happen; every Overwatch keeps its records in a scratch `LOCALAPPDATA`.

mod common;
mod helm;
mod stage;

use std::fs;
use std::path::Path;
use std::time::Duration;

use common::Overwatch;
use helm::{PATIENCE, adopted, connect, plant_sound_world, journal, journal_events, last_journaled, ledger, on_server, quarters, settle, state_is};
use mosaic_core::conduit::client::Client;
use serde_json::{Value, json};
use stage::{Stage, lay_out};

/// A stage whose world is sound, booted with `variations`.
fn stage_with_world(variations: &[(&str, &str)]) -> Stage {
    let root = lay_out();
    plant_sound_world(&root);
    Stage::boot(root, variations)
}

/// Waits for the `op_done` of `op_id`, passing over snapshots, and returns its outcome.
async fn op_done(client: &mut Client, op_id: &Value) -> Value {
    let waited = tokio::time::timeout(PATIENCE, async {
        loop {
            let (event, data) = client.next_event().await.expect("the next event");
            if event == "op_done" && data["op_id"] == *op_id {
                assert_eq!(data["kind"], json!("stop"));
                return data["outcome"]["ok"].clone();
            }
        }
    });
    waited.await.expect("the stop never finished")
}

/// Adopts the stage's server, waits until `ready` holds, and stops it. Returns the Overwatch,
/// the connection and the stop's reply.
async fn adopt_and_stop(stage: &Stage, ready: impl Fn(&Value) -> bool) -> (Overwatch, Client, Value) {
    let (overwatch, mut client) = adopted(stage).await;
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, snapshot, ready).await;
    let requested = client.call("stop", Value::Null).await.expect("stop");
    assert_eq!(requested["joined"], json!(false));
    (overwatch, client, requested)
}

fn assay_copies_left(install: &Path) -> usize {
    fs::read_dir(quarters(install).join("assay")).map(|entries| entries.count()).unwrap_or(0)
}

#[tokio::test]
async fn a_stop_is_verified_by_the_clean_exit_and_the_assay() {
    let stage = stage_with_world(&[]);
    let world_before = fs::read(stage.world()).expect("read world");
    let (overwatch, mut client) = adopted(&stage).await;
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let running = settle(&mut client, snapshot, state_is("running")).await;
    assert_eq!(running["can"]["stop"], json!({"allowed": true, "reason": null}));

    let requested = client.call("stop", Value::Null).await.expect("stop");
    let op_id = requested["op_id"].clone();
    assert!(op_id.as_str().expect("op id").starts_with("stop-"));
    let outcome = op_done(&mut client, &op_id).await;
    assert_eq!(outcome["class"], json!("stopped_by_mosaic"));
    assert_eq!(outcome["reason"], Value::Null, "verified: no reason against it");
    assert_eq!(outcome["exit_code"], json!(0), "watched to its exit");
    assert_eq!(outcome["op_id"], op_id);
    assert_eq!((outcome["recoverable"].clone(), outcome["crash_record"].clone()), (json!(false), Value::Null));

    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let stopped = settle(&mut client, snapshot, state_is("stopped")).await;
    assert_eq!(stopped["last_exit"], outcome, "the snapshot holds the same outcome");
    assert_eq!((stopped["stop"].clone(), stopped["unclean_world"].clone()), (Value::Null, Value::Null));
    assert_eq!(stopped["can"]["stop"]["reason"], json!("not_running"));
    assert_eq!(client.call("stop", Value::Null).await.expect_err("nothing to stop").code, "not_running");

    let ledger = ledger(&stage.root);
    assert_eq!((ledger["run"].clone(), ledger["stop"].clone()), (Value::Null, Value::Null));
    assert_eq!((ledger["format"].clone(), ledger["last_exit"]["op_id"].clone()), (json!(conan_dlo::ledger::FORMAT), op_id.clone()));
    let events = journal_events(&stage.root);
    // This stand-in exits the moment its window goes, so whether a look catches the stop
    // acknowledged before the exit is chance: it isn't asserted here (the long teardown and
    // the lingering window below have one each).
    for event in ["stop_requested", "world_assayed", "run_exited"] {
        assert!(events.iter().any(|seen| seen == event), "{event} not journaled: {events:?}");
    }
    let assayed = journal(&stage.root).into_iter().find(|entry| entry["event"] == json!("world_assayed")).expect("assayed");
    assert_eq!(assayed["result"], json!("sound"), "{assayed}");
    assert_eq!(assay_copies_left(&stage.root), 0, "the copy is removed");
    assert_eq!(fs::read(stage.world()).expect("read world"), world_before, "the world itself is never written");
    drop(overwatch);
}

#[tokio::test]
async fn a_long_silent_teardown_is_seen_through_without_a_clock() {
    // Seven seconds at one busy core with no I/O and no log line: more than twice the looks
    // Stalled would need, were CPU not counted as progress.
    let stage = stage_with_world(&[("STANDIN_TEARDOWN_MS", "7000")]);
    let (overwatch, mut client, requested) = adopt_and_stop(&stage, state_is("running")).await;
    let op_id = requested["op_id"].clone();
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let stopping = settle(&mut client, snapshot, |seen| seen["stop"]["acknowledged"] == json!(true)).await;
    assert_eq!(stopping["state"], json!("stopping"));
    assert!(journal_events(&stage.root).iter().any(|event| event == "stop_acknowledged"));
    assert_eq!(stopping["can"]["stop"]["reason"], json!("stopping"));

    // Asking again joins the stop under way; nothing is sent twice.
    let again = client.call("stop", Value::Null).await.expect("join");
    assert_eq!((again["op_id"].clone(), again["joined"].clone()), (op_id.clone(), json!(true)));

    let (mut busy, mut progress) = (false, Vec::new());
    let outcome = tokio::time::timeout(PATIENCE, async {
        loop {
            let (event, data) = client.next_event().await.expect("the next event");
            match event.as_str() {
                "snapshot" => {
                    assert_ne!(data["state"], json!("stalled"), "a busy teardown is never Stalled: {data}");
                    busy |= data["activity"]["cpu"] == json!(true);
                }
                "op_progress" => progress.push(data),
                "op_done" if data["op_id"] == op_id => return data["outcome"]["ok"].clone(),
                _ => {}
            }
        }
    })
    .await
    .expect("the stop finished");
    assert!(busy, "its CPU was seen moving");
    assert_eq!(outcome["class"], json!("stopped_by_mosaic"));
    // A progress report at every tick look: several over a seven-second teardown, each for
    // this stop, telling that the server took it and that its CPU kept moving.
    assert!(progress.len() >= 3, "progress at every tick look: {progress:?}");
    assert!(progress.iter().all(|seen| seen["op_id"] == op_id && seen["kind"] == json!("stop") && seen["acknowledged"] == json!(true)));
    assert!(progress.iter().any(|seen| seen["activity"] == json!({"cpu": true, "io": false})), "{progress:?}");
    assert_eq!(journal_events(&stage.root).iter().filter(|event| *event == "stop_requested").count(), 1);
    drop(overwatch);
}

#[tokio::test]
async fn a_stop_is_acknowledged_by_the_server_s_log_while_its_window_stays() {
    // The server Mosaic started on 2026-11-08 logged `Engine exit requested` 0.43 s after
    // WM_CLOSE and kept its control window for 65 s more (`docs/evidence/conan-start-2026-11-08.md`,
    // finding 6).
    let stage = stage_with_world(&[("STANDIN_WINDOW_LINGERS", "1")]);
    let (overwatch, mut client, requested) = adopt_and_stop(&stage, state_is("running")).await;
    let op_id = requested["op_id"].clone();
    let mark = ledger(&stage.root)["stop"]["log_mark"].as_u64().expect("the log's length, recorded with the stop");
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let taken = settle(&mut client, snapshot, |seen| seen["stop"]["acknowledged"] == json!(true)).await;
    assert_eq!(taken["state"], json!("stopping"));
    assert_eq!(taken["server"]["control_window"], json!(true), "taken by the log, with the window still there");
    let entries = journal(&stage.root);
    let asked = entries.iter().find(|entry| entry["event"] == json!("stop_requested")).expect("requested");
    assert_eq!(asked["log_mark"], json!(mark));
    let acknowledged: Vec<&Value> = entries.iter().filter(|entry| entry["event"] == json!("stop_acknowledged")).collect();
    assert_eq!(acknowledged.len(), 1, "{acknowledged:?}");
    assert_eq!((&acknowledged[0]["op_id"], &acknowledged[0]["fact"]), (&op_id, &json!("Engine exit requested in the run's log")));
    let log = fs::read(stage.root.join(r"ConanSandbox\Saved\Logs\ConanSandbox.log")).expect("the run's log");
    let needle = b"LogCore: Engine exit requested";
    let at = log.windows(needle.len()).position(|window| window == needle).expect("the request is logged");
    assert!(at as u64 >= mark, "the request was written after the mark: {at} < {mark}");

    // Released, the server lets its window go and exits cleanly. The window's going asks for no
    // second acknowledgement, and the stop is verified as any is.
    fs::write(stage.root.join(r"ConanSandbox\Saved\standin-release"), b"").expect("release the window");
    let outcome = op_done(&mut client, &op_id).await;
    assert_eq!((outcome["class"].clone(), outcome["reason"].clone()), (json!("stopped_by_mosaic"), Value::Null));
    assert_eq!(journal_events(&stage.root).iter().filter(|event| *event == "stop_acknowledged").count(), 1);
    drop(overwatch);
}

/// Stops a server booted with `variations` and returns how the stop ended, with the stage.
async fn stop_outcome(stage: Stage) -> (Value, Stage) {
    let (overwatch, mut client, requested) = adopt_and_stop(&stage, state_is("running")).await;
    let outcome = op_done(&mut client, &requested["op_id"]).await;
    drop(overwatch);
    (outcome, stage)
}

#[tokio::test]
async fn a_stop_that_leaves_the_wal_behind_is_unverified() {
    let (outcome, _stage) = stop_outcome(stage_with_world(&[("STANDIN_KEEP_WAL", "1")])).await;
    assert_eq!((outcome["class"].clone(), outcome["reason"].clone()), (json!("stopped_unverified"), json!("wal_left_behind")));
    assert_eq!(outcome["crash_record"], Value::Null, "it didn't die");
}

#[tokio::test]
async fn a_stop_the_server_dies_during_is_unverified_with_a_crash_record_never_crashed() {
    let (outcome, stage) = stop_outcome(stage_with_world(&[("STANDIN_DIE_ON_CLOSE", "0")])).await;
    assert_eq!((outcome["class"].clone(), outcome["reason"].clone()), (json!("stopped_unverified"), json!("exit_unclean")));
    assert_eq!(outcome["recoverable"], json!(false), "never restarted by crash recovery");
    let record = outcome["crash_record"].as_str().expect("a crash record is written");
    assert!(Path::new(record).starts_with(quarters(&stage.root).join("crashes")));
    drop(stage);

    let (outcome, _stage) = stop_outcome(stage_with_world(&[("STANDIN_DIE_ON_CLOSE", "3")])).await;
    assert_eq!((outcome["class"].clone(), outcome["reason"].clone()), (json!("stopped_unverified"), json!("exit_code_nonzero")));
    assert_eq!(outcome["exit_code"], json!(3));
    assert!(outcome["crash_record"].is_string());
}

#[tokio::test]
async fn a_world_that_fails_its_integrity_check_leaves_the_stop_unverified() {
    let root = lay_out();
    fs::write(root.join(r"ConanSandbox\Saved\game_0.db"), vec![0x5A_u8; 8192]).expect("plant a damaged world");
    let (outcome, stage) = stop_outcome(Stage::boot(root, &[])).await;
    assert_eq!((outcome["class"].clone(), outcome["reason"].clone()), (json!("stopped_unverified"), json!("integrity_failed")));
    let assayed = journal(&stage.root).into_iter().find(|entry| entry["event"] == json!("world_assayed")).expect("assayed");
    assert_eq!(assayed["result"], json!("failed"));
    assert_eq!(assay_copies_left(&stage.root), 0);
}

#[tokio::test]
async fn a_server_that_hangs_after_close_is_stalled_asks_about_a_scuttle_and_only_a_named_one_ends_it() {
    let stage = stage_with_world(&[("STANDIN_HANG_ON_CLOSE", "1")]);
    let (overwatch, mut client, requested) = adopt_and_stop(&stage, state_is("running")).await;
    let op_id = requested["op_id"].clone();
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let stalled = settle(&mut client, snapshot, state_is("stalled")).await;
    assert_eq!(stalled["reason"], json!("stopping"));
    assert_eq!(stalled["activity"], json!({"cpu": false, "io": false}));
    assert_eq!(stalled["can"]["scuttle"], json!({"allowed": true, "reason": null}));
    assert_eq!(stalled["can"]["stop"]["reason"], json!("stopping"));
    // The stall is reported at once; the question waits for the install's 15 minutes.
    assert_eq!((stalled["stall"]["ask"].clone(), stalled["stall"]["ask_after_minutes"].clone()), (json!(false), json!(15)), "{}", stalled["stall"]);
    assert!(!journal_events(&stage.root).contains(&"stall_question".to_string()));
    // A settings file that can't be read never becomes the default: the question comes at once.
    fs::write(quarters(&stage.root).join("settings.json"), "{").expect("plant");
    let asked = settle(&mut client, stalled.clone(), |seen| seen["stall"]["ask"] == json!(true)).await;
    assert_eq!(asked["stall"]["ask_after_minutes"], Value::Null);
    assert!(asked["stall"]["problem"].as_str().expect("problem").contains("settings.json"), "{}", asked["stall"]);
    assert_eq!(asked["stall"]["since"], stalled["stall"]["since"], "the same stall");
    assert_eq!(last_journaled(&stage.root, "stall_question")["after_minutes"], Value::Null);

    // A scuttle must name the process running now.
    let wrong = client.call("scuttle", json!({"pid": stage.server_pid, "created": "1999-01-01T00:00:00.0000000Z"})).await;
    assert_eq!(wrong.expect_err("refused").code, "force_target_changed");
    assert_eq!(ledger(&stage.root)["stop"]["forced"], Value::Null, "nothing recorded for a refused scuttle");

    let forced = on_server(&mut client, "scuttle", &stalled).await.expect("scuttle");
    assert_eq!((forced["op_id"].clone(), forced["joined"].clone()), (op_id.clone(), json!(true)), "the stop under way is the one scuttled");
    let outcome = op_done(&mut client, &op_id).await;
    assert_eq!((outcome["class"].clone(), outcome["reason"].clone()), (json!("stopped_unverified"), json!("scuttled")));
    assert_eq!((outcome["crash_record"].clone(), outcome["recoverable"].clone()), (Value::Null, json!(false)));
    assert!(journal_events(&stage.root).iter().any(|event| event == "scuttle_requested"));
    let stopped = client.call("snapshot", Value::Null).await.expect("snapshot");
    assert_eq!(settle(&mut client, stopped, state_is("stopped")).await["stall"], Value::Null, "no stall once it has ended");
    drop(overwatch);
}

#[tokio::test]
async fn a_server_with_no_control_window_is_refused_a_stop_and_may_be_scuttled() {
    let stage = stage_with_world(&[("STANDIN_NO_WINDOW", "1")]);
    let (overwatch, mut client) = adopted(&stage).await;
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let windowless = settle(&mut client, snapshot, |seen| {
        seen["reason"] == json!("alive_no_control_window") && seen["can"]["scuttle"]["allowed"] == json!(true)
    })
    .await;
    assert_eq!(windowless["can"]["stop"]["reason"], json!("no_control_window"));
    assert_eq!(client.call("stop", Value::Null).await.expect_err("refused").code, "no_control_window");
    assert_eq!(ledger(&stage.root)["stop"], Value::Null, "a refused stop records nothing");

    let forced = on_server(&mut client, "scuttle", &windowless).await.expect("scuttle");
    assert_eq!(forced["joined"], json!(false));
    let outcome = op_done(&mut client, &forced["op_id"]).await;
    assert_eq!((outcome["class"].clone(), outcome["reason"].clone()), (json!("stopped_unverified"), json!("scuttled")));
    drop(overwatch);
}

#[tokio::test]
async fn a_window_that_ignores_close_is_a_stop_under_way_and_never_stalled_while_busy() {
    let stage = stage_with_world(&[("STANDIN_IGNORE_CLOSE", "1")]);
    let (overwatch, mut client, _) = adopt_and_stop(&stage, state_is("running")).await;
    // More looks than Stalled needs: the server keeps working, so it isn't Stalled, and the
    // stop isn't acknowledged because the window stays.
    tokio::time::sleep(Duration::from_secs(5)).await;
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    assert_eq!(snapshot["state"], json!("stopping"));
    assert_eq!(snapshot["stop"]["acknowledged"], json!(false));
    assert_eq!(snapshot["stall"], Value::Null, "a busy server brings no stall question");
    assert!(!journal_events(&stage.root).iter().any(|event| event == "stop_reposted"), "a stop this Overwatch posted isn't re-posted");
    drop(overwatch);
}

#[tokio::test]
async fn a_stop_under_way_survives_an_overwatch_restart_and_is_verified_by_the_next() {
    let stage = stage_with_world(&[("STANDIN_TEARDOWN_MS", "6000")]);
    let (mut overwatch, mut client, requested) = adopt_and_stop(&stage, state_is("running")).await;
    let op_id = requested["op_id"].clone();
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, snapshot, |seen| seen["stop"]["acknowledged"] == json!(true)).await;
    overwatch.kill();

    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let stopping = settle(&mut client, snapshot, state_is("stopping")).await;
    assert_eq!(stopping["stop"]["op_id"], op_id, "the same stop, from the record");
    let outcome = op_done(&mut client, &op_id).await;
    assert_eq!(outcome["class"], json!("stopped_by_mosaic"));
    assert_eq!(outcome["exit_code"], json!(0), "the new Overwatch watched the exit by its handle");
    drop(overwatch);
}

#[tokio::test]
async fn a_stop_that_finishes_while_no_overwatch_runs_is_verified_when_one_returns() {
    let mut stage = stage_with_world(&[("STANDIN_TEARDOWN_MS", "1500")]);
    let (mut overwatch, _lost, requested) = adopt_and_stop(&stage, state_is("running")).await;
    let op_id = requested["op_id"].clone();
    overwatch.kill();
    assert_eq!(stage.stub.wait().expect("the stub exits with its server").code(), Some(0));

    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let stopped = settle(&mut client, snapshot, state_is("stopped")).await;
    let last = &stopped["last_exit"];
    assert_eq!((last["class"].clone(), last["reason"].clone()), (json!("stopped_by_mosaic"), Value::Null));
    assert_eq!((last["op_id"].clone(), last["exit_code"].clone()), (op_id, Value::Null), "nobody held a handle at the exit");
    assert!(journal_events(&stage.root).iter().any(|event| event == "run_exited_unwatched"));
    drop(overwatch);
}

/// Adopts the stage's server, then kills the Overwatch and plants a prepared stop in its
/// ledger. This is also the durable state after a failed post whose rollback write failed.
async fn lose_a_stop(stage: &Stage) -> String {
    let (mut overwatch, mut client) = adopted(stage).await;
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, snapshot, state_is("running")).await;
    overwatch.kill();
    let mut planted = ledger(&stage.root);
    let op_id = "stop-134000000000000000".to_string();
    planted["stop"] = json!({"op_id": op_id, "requested_at": "2026-10-26T00:00:00.0000000Z", "acknowledged": false});
    fs::write(quarters(&stage.root).join("ledger.json"), planted.to_string()).expect("plant the stop");
    op_id
}

#[tokio::test]
async fn a_prepared_stop_is_withdrawn_without_an_automatic_post() {
    let stage = stage_with_world(&[]);
    let op_id = lose_a_stop(&stage).await;
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let running = settle(&mut client, snapshot, |seen| seen["state"] == json!("running") && seen["stop"].is_null()).await;
    assert_eq!(running["can"]["stop"]["allowed"], json!(true));
    assert_eq!(ledger(&stage.root)["stop"], Value::Null);
    assert!(!journal_events(&stage.root).iter().any(|event| event == "stop_reposted"));
    let withdrawn = journal(&stage.root).into_iter().find(|entry| entry["event"] == json!("stop_not_delivered")).expect("withdrawn");
    assert_eq!(withdrawn["op_id"], json!(op_id));
    // A withdrawn stop leaves no last_exit; op_status answers for it (`conan-recovery.md` §5).
    let status = helm::op_status(&mut client, &json!(op_id)).await.expect("op_status");
    assert_eq!((status["kind"].clone(), status["outcome"]["err"]["code"].clone()), (json!("stop"), json!("stop_not_delivered")), "{status}");
    drop(overwatch);
}

#[tokio::test]
async fn a_prepared_stop_the_server_took_is_delivered_by_its_log_not_withdrawn() {
    // An Overwatch lost between WM_CLOSE and writing its confirmation leaves the stop prepared.
    // The server took it: its log says so after the stop's mark while its window stays, as the
    // server Mosaic started on 2026-11-08 kept its window for 65 s
    // (`docs/evidence/conan-start-2026-11-08.md`, finding 6).
    let stage = stage_with_world(&[("STANDIN_WINDOW_LINGERS", "1")]);
    let (mut overwatch, mut client, requested) = adopt_and_stop(&stage, state_is("running")).await;
    let op_id = requested["op_id"].clone();
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, snapshot, |seen| seen["stop"]["acknowledged"] == json!(true)).await;
    overwatch.kill();
    let mut planted = ledger(&stage.root);
    planted["stop"]["posted"] = json!(false);
    planted["stop"]["acknowledged"] = json!(false);
    fs::write(quarters(&stage.root).join("ledger.json"), planted.to_string()).expect("lose the confirmation");

    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let taken = |seen: &Value| seen["state"] == json!("stopping") && seen["stop"]["acknowledged"] == json!(true);
    let stopping = settle(&mut client, snapshot, taken).await;
    assert_eq!(stopping["stop"]["op_id"], op_id, "the same stop, from the record");
    assert_eq!(stopping["server"]["control_window"], json!(true), "delivered by the log, with the window still there");
    let stop = ledger(&stage.root)["stop"].clone();
    assert_eq!((stop["posted"].clone(), stop["acknowledged"].clone()), (json!(true), json!(true)));
    let entries = journal(&stage.root);
    let delivered: Vec<&Value> = entries.iter().filter(|entry| entry["event"] == json!("stop_delivery_confirmed")).collect();
    assert_eq!(delivered.len(), 1, "{delivered:?}");
    assert_eq!((&delivered[0]["op_id"], &delivered[0]["log_mark"]), (&op_id, &stop["log_mark"]));
    assert_eq!(delivered[0]["fact"], json!("Engine exit requested in the run's log"));
    assert!(!entries.iter().any(|entry| entry["event"] == json!("stop_not_delivered")), "never withdrawn");

    // Released, it exits cleanly, and the stop is verified as a posted one is.
    fs::write(stage.root.join(r"ConanSandbox\Saved\standin-release"), b"").expect("release the window");
    let outcome = op_done(&mut client, &op_id).await;
    assert_eq!((outcome["class"].clone(), outcome["reason"].clone()), (json!("stopped_by_mosaic"), Value::Null));
    assert_eq!(outcome["exit_code"], json!(0), "the new Overwatch watched the exit by its handle");
    drop(overwatch);
}

#[tokio::test]
async fn a_confirmed_post_stays_in_flight_across_an_overwatch_restart() {
    let stage = stage_with_world(&[("STANDIN_IGNORE_CLOSE", "1")]);
    let (mut overwatch, _client, requested) = adopt_and_stop(&stage, state_is("running")).await;
    let op_id = requested["op_id"].clone();
    assert_eq!(ledger(&stage.root)["stop"]["posted"], json!(true), "the successful post is durable");
    overwatch.kill();

    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let stopping = settle(&mut client, snapshot, state_is("stopping")).await;
    assert_eq!(stopping["stop"]["op_id"], op_id);
    assert_eq!(ledger(&stage.root)["stop"]["posted"], json!(true));
    assert!(!journal_events(&stage.root).iter().any(|event| event == "stop_reposted"));
    drop(overwatch);
}

#[tokio::test]
async fn a_failed_initial_post_is_withdrawn_and_never_reposted() {
    // Two control windows: which one to close would be a guess, so every post fails.
    let stage = stage_with_world(&[("STANDIN_TWO_WINDOWS", "1")]);
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    settle(&mut client, snapshot, state_is("foreign")).await;
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    let adopted = on_server(&mut client, "adopt", &snapshot).await.expect("adopt");
    assert_eq!(adopted["pid"], json!(stage.server_pid));
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, snapshot, state_is("running")).await;
    // Asking again is a new stop, and its failure is the operator's to see.
    let refused = client.call("stop", Value::Null).await.expect_err("two windows: not delivered");
    assert_eq!(refused.code, "os_call");
    assert_eq!(ledger(&stage.root)["stop"], Value::Null, "nothing claimed");
    assert!(!journal_events(&stage.root).iter().any(|event| event == "stop_reposted"));
    drop(overwatch);
}

#[tokio::test]
async fn a_server_running_from_the_install_at_the_exit_leaves_the_stop_unverified() {
    // The stand-in's clean exit, with another server from the install running by then: it
    // would hold the world, so its files can't speak for the run that ended.
    let mut stage = stage_with_world(&[("STANDIN_TEARDOWN_MS", "3000")]);
    let (overwatch, mut client) = adopted(&stage).await;
    let snapshot = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, snapshot, state_is("running")).await;
    stage.run_second_server();
    let requested = client.call("stop", Value::Null).await.expect("stop");
    let outcome = op_done(&mut client, &requested["op_id"]).await;
    assert_eq!((outcome["class"].clone(), outcome["reason"].clone()), (json!("stopped_unverified"), json!("world_in_use")));
    assert_eq!(outcome["exit_code"], json!(0), "a clean exit, not a crash");
    assert!(!journal_events(&stage.root).iter().any(|event| event == "world_assayed"), "no copy is made of a world in use");
    assert_eq!(assay_copies_left(&stage.root), 0);
    drop(overwatch);
}

#[tokio::test]
async fn stop_and_scuttle_refuse_a_foreign_server_and_touch_nothing() {
    let stage = stage_with_world(&[]);
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let foreign = settle(&mut client, snapshot, state_is("foreign")).await;
    assert_eq!(foreign["can"]["stop"]["reason"], json!("not_managed"));
    assert_eq!(foreign["can"]["scuttle"]["reason"], json!("not_managed"));
    assert_eq!(client.call("stop", Value::Null).await.expect_err("refused").code, "not_managed");
    assert_eq!(on_server(&mut client, "scuttle", &foreign).await.expect_err("refused").code, "not_managed");
    let still = client.call("snapshot", Value::Null).await.expect("snapshot");
    assert_eq!((still["state"].clone(), still["server"]["pid"].clone()), (json!("foreign"), json!(stage.server_pid)));
    assert_eq!(ledger(&stage.root)["stop"], Value::Null);
    drop(overwatch);
}
