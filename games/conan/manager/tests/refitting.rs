#![cfg(test)]
//! Step A4.2c through the real binary, offline (`conan-automation.md`, A4.2c's contract): an
//! install Steam's manifest records gets a start with an update stage; a check that fails lets
//! the start go ahead on the installed build; a start found on record in its update stage by an
//! Overwatch that didn't drive it is ended, interrupted, never carried on (D6). A real download
//! needs a real, Valve-signed SteamCMD and Steam: that's the live proof's
//! (`docs/evidence/`). Every Overwatch keeps its records in a scratch `LOCALAPPDATA`.

mod common;
mod helm;
mod stage;

use std::fs;
use std::path::Path;

use common::{Overwatch, cli};
use helm::{connect, in_order, journal_events, last_journaled, ledger, quarters, ready, settle, state_is};
use serde_json::{Value, json};
use stage::EmptyStage;

/// Steam's record of an installed server build, as the DSL install holds it (trimmed).
fn plant_steam_manifest(root: &Path) {
    let manifest = root.join(r"steamapps\appmanifest_443030.acf");
    fs::create_dir_all(manifest.parent().expect("steamapps")).expect("steamapps");
    fs::write(manifest, "\"AppState\"\n{\n\t\"appid\"\t\t\"443030\"\n\t\"StateFlags\"\t\t\"4\"\n\t\"buildid\"\t\t\"26672347\"\n\t\"MountedConfig\"\n\t{\n\t\t\"BetaKey\"\t\t\"public\"\n\t}\n}\n").expect("manifest");
}

/// An unsigned program where the install's SteamCMD goes: never run, and never fetched over.
fn plant_untrusted_steamcmd(root: &Path) {
    let program = quarters(root).join(r"steamcmd\steamcmd.exe");
    fs::create_dir_all(program.parent().expect("folder")).expect("folder");
    fs::write(program, b"MZ not signed").expect("plant");
}

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn a_failed_check_lets_the_start_go_ahead_on_the_installed_build() {
    let stage = EmptyStage::new();
    // A first Overwatch makes the install's quarters and ledger; only then is anything planted
    // in them (quarters that exist before an Overwatch's first run read as a missing ledger).
    let first = Overwatch::start_at(stage.root.clone());
    let (mut client, seen) = connect(&first).await;
    settle(&mut client, seen, state_is("stopped")).await;
    drop(client);
    drop(first);
    plant_steam_manifest(&stage.root);
    plant_untrusted_steamcmd(&stage.root);
    let (overwatch, mut client, _ports) = ready(&stage, &[]).await;
    let output = cli(&stage.root, "start", &[]);
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    let now = client.call("snapshot", Value::Null).await.expect("snapshot");
    settle(&mut client, now, state_is("running")).await;
    // The start joins the check the Overwatch began at its own start, if it still runs.
    in_order(&stage.root, &["update_check_started", "start_requested", "update_check_failed", "update_skipped", "stub_spawned", "start_done"]);
    let skipped = last_journaled(&stage.root, "update_skipped");
    assert!(skipped["why"].as_str().expect("why").contains("trust"), "{skipped}");
    assert!(!journal_events(&stage.root).contains(&"steamcmd_started".to_string()), "an untrusted SteamCMD never runs");
    drop(overwatch);
}

#[tokio::test]
async fn a_start_found_in_its_update_stage_by_another_overwatch_is_ended_interrupted() {
    let stage = EmptyStage::new();
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, first) = connect(&overwatch).await;
    settle(&mut client, first, state_is("stopped")).await;
    drop(client);
    drop(overwatch);
    // As an Overwatch lost while its start was checking for updates would have left it.
    let mut record = ledger(&stage.root);
    record["operation"] = json!({
        "op_id": "start-1", "kind": "start", "requested_at": "2026-11-20T00:00:00.0000000Z",
        "stage": "checking", "ports": {"game": 7787, "query": 27025}, "refit": {}
    });
    fs::write(quarters(&stage.root).join("ledger.json"), serde_json::to_vec_pretty(&record).expect("json")).expect("plant");

    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, first) = connect(&overwatch).await;
    let seen = settle(&mut client, first, |seen| seen["state"] == json!("stopped") && seen["start"].is_null()).await;
    assert_eq!(seen["can"]["start"]["allowed"], json!(true), "Start is offered");
    let interrupted = last_journaled(&stage.root, "start_interrupted");
    assert_eq!((interrupted["op_id"].clone(), interrupted["stage"].clone()), (json!("start-1"), json!("checking")));
    assert_eq!(ledger(&stage.root)["operation"], Value::Null);
    assert!(!journal_events(&stage.root).contains(&"stub_spawned".to_string()), "never carried on to a spawn");
    drop(overwatch);
}

#[tokio::test]
async fn the_update_button_refuses_an_install_steam_didn_t_make_and_fails_when_the_check_does() {
    let stage = EmptyStage::new();
    let first = Overwatch::start_at(stage.root.clone());
    let (mut client, seen) = connect(&first).await;
    let stopped = settle(&mut client, seen, state_is("stopped")).await;
    assert_eq!(stopped["can"]["update"]["reason"], json!("not_steam_install"));
    assert_eq!(client.call("update", Value::Null).await.expect_err("refused").code, "not_steam_install");
    drop(client);
    drop(first);
    plant_steam_manifest(&stage.root);
    plant_untrusted_steamcmd(&stage.root);

    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, seen) = connect(&overwatch).await;
    // Once the Overwatch's own check at its start has failed, the button is offered.
    let quiet = settle(&mut client, seen, |seen| seen["state"] == json!("stopped") && seen["can"]["update"]["allowed"] == json!(true)).await;
    assert_eq!(quiet["can"]["update"]["allowed"], json!(true));
    let asked = client.call("update", Value::Null).await.expect("update");
    let op_id = asked["op_id"].clone();
    let (outcome, _) = helm::outcome_of(&mut client, &op_id).await;
    assert_eq!(outcome["err"]["code"], json!("update_check_failed"), "{outcome}");
    let failed = last_journaled(&stage.root, "update_failed");
    assert_eq!((failed["op_id"].clone(), failed["code"].clone()), (op_id, json!("update_check_failed")));
    assert!(!journal_events(&stage.root).contains(&"stub_spawned".to_string()), "an update never starts the server");
    drop(overwatch);
}
