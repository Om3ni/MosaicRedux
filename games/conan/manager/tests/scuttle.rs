#![cfg(test)]
//! Step A3 through the real binary: Scuttle, the user's emergency kill (`conan-lifecycle.md`,
//! amendments of 2026-11-18). Any live run Mosaic manages ends at once, a stop under way
//! included; it ends Stopped (unverified), `scuttled`, with no after-stop snapshot; and a
//! restore is offered until a mount restores one or the user dismisses it. Every Overwatch
//! keeps its records in a scratch `LOCALAPPDATA`.

mod common;
mod helm;
mod stage;

use std::fs;

use helm::{adopted, connect, journal_events, ledger, outcome_of, plant_sound_world, settle, snapshot, state_is};
use mosaic_core::conduit::client::Client;
use serde_json::{Value, json};
use stage::{Stage, lay_out};

/// A stage with a world and one of Conan's backups, booted with `variations`.
fn stage_with_backup(variations: &[(&str, &str)]) -> Stage {
    let root = lay_out();
    plant_sound_world(&root);
    fs::copy(root.join(r"ConanSandbox\Saved\game_0.db"), root.join(r"ConanSandbox\Saved\game_0_backup_1.db")).expect("a backup");
    Stage::boot(root, variations)
}

async fn scuttle(client: &mut Client, of: &Value) -> Result<Value, mosaic_core::conduit::Error> {
    client.call("scuttle", json!({"pid": of["server"]["pid"], "created": of["server"]["created"]})).await
}

#[tokio::test]
async fn a_running_server_is_scuttled_at_once_unverified_with_a_restore_offered() {
    let stage = stage_with_backup(&[]);
    let overwatch = common::Overwatch::start_at(stage.root.clone());
    let (mut client, welcome) = connect(&overwatch).await;
    let foreign = settle(&mut client, welcome, state_is("foreign")).await;
    assert_eq!(foreign["can"]["scuttle"]["reason"], json!("not_managed"));
    assert_eq!(scuttle(&mut client, &foreign).await.expect_err("foreign").code, "not_managed", "never a Foreign server");
    helm::adopt(&mut client, &foreign).await.expect("adopt");
    let now = snapshot(&mut client).await;
    let running = settle(&mut client, now, state_is("running")).await;
    assert_eq!(running["can"]["scuttle"], json!({"allowed": true, "reason": null}));
    assert_eq!(running["can"]["force_stop"]["reason"], json!("not_stalled"), "Force keeps its narrower rule");
    let wrong = json!({"pid": running["server"]["pid"], "created": "2020-01-01T00:00:00.0000000Z"});
    assert_eq!(client.call("scuttle", wrong).await.expect_err("changed").code, "force_target_changed");

    let requested = scuttle(&mut client, &running).await.expect("scuttle");
    let (outcome, _) = outcome_of(&mut client, &requested["op_id"]).await;
    let ended = &outcome["ok"];
    assert_eq!((ended["class"].clone(), ended["reason"].clone()), (json!("stopped_unverified"), json!("scuttled")), "{outcome}");
    assert_eq!((ended["recoverable"].clone(), ended["crash_record"].clone(), ended["snapshot"].clone()), (json!(false), Value::Null, Value::Null));
    assert_eq!(ended["restore_offer"], json!("open"));

    let now = snapshot(&mut client).await;
    let stopped = settle(&mut client, now, state_is("stopped")).await;
    assert_eq!(stopped["last_exit"]["restore_offer"], json!("open"));
    assert_eq!(stopped["can"]["dismiss_restore"], json!({"allowed": true, "reason": null}));
    assert_eq!(stopped["can"]["scuttle"]["reason"], json!("not_running"));
    assert!(!stage.root.join(r"Mosaic-Backups").read_dir().map(|entries| entries.flatten().any(|entry| entry.file_name().to_string_lossy().starts_with("after-stop"))).unwrap_or(false), "no after-stop snapshot");
    let listed = client.call("slots", Value::Null).await.expect("slots");
    assert_eq!(listed["archive"].as_array().expect("archive").len(), 1, "Conan's backup is archived after the exit: {listed}");
    let events = journal_events(&stage.root);
    for event in ["scuttle_requested", "run_exited", "conan_backups_archived"] {
        assert!(events.iter().any(|seen| seen == event), "{event} not journaled: {events:?}");
    }
    assert_eq!(ledger(&stage.root)["format"], json!(conan_dlo::ledger::FORMAT));

    // A restore closes the offer, saying which world went in.
    let mounted = client.call("mount", json!({"conan_backup": "game_0_backup_1.db", "accept_damaged_world": true})).await.expect("restore");
    assert!(mounted["before"]["name"].as_str().expect("the scuttled world's slot").starts_with("before-mount "));
    let now = snapshot(&mut client).await;
    let restored = settle(&mut client, now, |seen| seen["last_exit"]["restore_offer"] != json!("open")).await;
    assert_eq!(restored["last_exit"]["restore_offer"], json!({"restored": "Conan's backup game_0_backup_1.db"}));
    assert_eq!(restored["can"]["dismiss_restore"]["reason"], json!("no_restore_offer"));
    assert_eq!(client.call("dismiss_restore", Value::Null).await.expect_err("none open").code, "no_restore_offer");
    drop(client);
    drop(overwatch);
}

#[tokio::test]
async fn a_stop_already_saving_can_be_scuttled_and_the_offer_dismissed() {
    // Seconds of teardown after the window goes: a stop well under way.
    let stage = stage_with_backup(&[("STANDIN_TEARDOWN_MS", "8000")]);
    let (overwatch, mut client) = adopted(&stage).await;
    let now = snapshot(&mut client).await;
    let running = settle(&mut client, now, state_is("running")).await;
    let stop = client.call("stop", Value::Null).await.expect("stop");
    let now = snapshot(&mut client).await;
    let stopping = settle(&mut client, now, |seen| seen["stop"]["acknowledged"] == json!(true)).await;
    assert_eq!(stopping["can"]["scuttle"], json!({"allowed": true, "reason": null}), "allowed while the stop saves");
    let requested = scuttle(&mut client, &running).await.expect("scuttle");
    assert_eq!((requested["op_id"].clone(), requested["joined"].clone()), (stop["op_id"].clone(), json!(true)), "it takes the stop's place");
    let (outcome, _) = outcome_of(&mut client, &stop["op_id"]).await;
    assert_eq!(outcome["ok"]["reason"], json!("scuttled"), "{outcome}");

    let now = snapshot(&mut client).await;
    settle(&mut client, now, |seen| seen["state"] == json!("stopped") && seen["last_exit"]["restore_offer"] == json!("open")).await;
    client.call("dismiss_restore", Value::Null).await.expect("dismiss");
    let now = snapshot(&mut client).await;
    let dismissed = settle(&mut client, now, |seen| seen["last_exit"]["restore_offer"] == json!("dismissed")).await;
    assert_eq!(dismissed["can"]["dismiss_restore"]["reason"], json!("no_restore_offer"));
    assert!(journal_events(&stage.root).iter().any(|event| event == "restore_offer_closed"));
    drop(client);
    drop(overwatch);
}

#[tokio::test]
async fn the_offer_survives_an_overwatch_restart() {
    let stage = stage_with_backup(&[]);
    let (mut overwatch, mut client) = adopted(&stage).await;
    let now = snapshot(&mut client).await;
    let running = settle(&mut client, now, state_is("running")).await;
    let requested = scuttle(&mut client, &running).await.expect("scuttle");
    outcome_of(&mut client, &requested["op_id"]).await;
    overwatch.kill();
    drop(client);
    let again = common::Overwatch::start_at(stage.root.clone());
    let (mut client, welcome) = connect(&again).await;
    let stopped = settle(&mut client, welcome, state_is("stopped")).await;
    assert_eq!((stopped["last_exit"]["reason"].clone(), stopped["last_exit"]["restore_offer"].clone()), (json!("scuttled"), json!("open")));
    drop(client);
    drop(again);
}
