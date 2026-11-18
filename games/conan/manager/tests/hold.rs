#![cfg(test)]
//! Step A2 through the real binary: the hold (`conan-saves.md` and its amendments of
//! 2026-10-25 and 2026-11-18; `conan-recovery.md` §4.4–4.5). The snapshot after a verified stop
//! and after a clean exit from outside Mosaic, taken once; capture, mount and wipe only while
//! nothing runs; every check that refuses before anything moves; and a mount interrupted with
//! the world's place empty, which halts until a mount fills it. Every Overwatch keeps its
//! records in a scratch `LOCALAPPDATA`.

mod common;
mod helm;
mod stage;

use std::fs;
use std::path::{Path, PathBuf};

use common::{Overwatch, remove_install, scratch_install};
use helm::{adopted, connect, journal_events, ledger, quarters, settle, state_is};
use mosaic_core::conduit::client::Client;
use serde_json::{Value, json};
use stage::{Stage, lay_out};

/// A WAL-mode world with `rows` buildings, closed cleanly.
fn plant_world(root: &Path, rows: i64) {
    let world = root.join(r"ConanSandbox\Saved\game_0.db");
    let connection = rusqlite::Connection::open(&world).expect("create world");
    connection.pragma_update(None, "journal_mode", "wal").expect("wal mode");
    connection.execute_batch("CREATE TABLE IF NOT EXISTS buildings (id INTEGER PRIMARY KEY);").expect("table");
    for _ in 0..rows {
        connection.execute("INSERT INTO buildings (id) VALUES (NULL)", []).expect("row");
    }
    connection.close().expect("close cleanly");
}

fn rows(world: &Path) -> i64 {
    rusqlite::Connection::open(world).expect("open").query_row("SELECT count(*) FROM buildings", [], |row| row.get(0)).expect("count")
}

fn world(root: &Path) -> PathBuf {
    root.join(r"ConanSandbox\Saved\game_0.db")
}

fn hold(root: &Path) -> PathBuf {
    root.join("Mosaic-Backups")
}

/// An install nothing runs from, with a world of `rows` buildings, and its Overwatch, Stopped.
async fn stopped_install(label: &str, rows: i64) -> (PathBuf, Overwatch, Client) {
    let root = scratch_install(label);
    fs::create_dir_all(root.join(r"ConanSandbox\Saved")).expect("Saved");
    plant_world(&root, rows);
    let overwatch = Overwatch::start_at(root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    settle(&mut client, snapshot, state_is("stopped")).await;
    (root, overwatch, client)
}

async fn snapshot(client: &mut Client) -> Value {
    client.call("snapshot", Value::Null).await.expect("snapshot")
}

async fn refused(client: &mut Client, method: &str, params: Value) -> String {
    client.call(method, params).await.expect_err("refused").code
}

#[tokio::test]
async fn a_verified_stop_is_snapshotted_once_and_the_hold_lists_it() {
    let root = lay_out();
    plant_world(&root, 2);
    // One of Conan's own backups, which the stop archives before a next boot could thin it.
    fs::copy(world(&root), root.join(r"ConanSandbox\Saved\game_0_backup_1.db")).expect("a rolling backup");
    let stage = Stage::boot(root, &[]);
    let (mut overwatch, mut client) = adopted(&stage).await;
    let now = snapshot(&mut client).await;
    let running = settle(&mut client, now, state_is("running")).await;
    for method in ["capture", "mount", "wipe"] {
        assert_eq!(running["can"][method]["reason"], json!("already_running"), "{method}");
    }
    assert_eq!(refused(&mut client, "capture", json!({"name": "x"})).await, "already_running");
    assert_eq!(refused(&mut client, "wipe", json!({})).await, "already_running");

    client.call("stop", Value::Null).await.expect("stop");
    let taken = |seen: &Value| seen["state"] == json!("stopped") && seen["last_exit"]["snapshot"]["taken"].is_string();
    let now = snapshot(&mut client).await;
    let stopped = settle(&mut client, now, taken).await;
    assert_eq!(stopped["last_exit"]["class"], json!("stopped_by_mosaic"));
    let slot = stopped["last_exit"]["snapshot"]["taken"].as_str().expect("slot").to_string();
    assert!(slot.starts_with("after-stop "), "{slot}");

    let listed = client.call("slots", Value::Null).await.expect("slots");
    assert_eq!(listed["slots"].as_array().expect("slots").len(), 1, "{listed}");
    let manifest = &listed["slots"][0]["manifest"];
    assert_eq!((manifest["trigger"].clone(), manifest["check"].clone(), manifest["verified_stop"].clone()), (json!("after_stop"), json!("sound"), json!(true)));
    assert_eq!(rows(&hold(&stage.root).join(&slot).join("game_0.db")), 2);
    assert!(journal_events(&stage.root).iter().any(|event| event == "after_stop_snapshot"));
    let archived = listed["archive"].as_array().expect("archive");
    assert_eq!(archived.len(), 1, "{listed}");
    assert!(archived[0]["file"].as_str().expect("file").starts_with("game_0_backup "), "{listed}");
    assert!(stage.root.join(r"ConanSandbox\Saved\game_0_backup_1.db").exists(), "Conan's own copy stays");
    assert!(journal_events(&stage.root).iter().any(|event| event == "conan_backups_archived"));

    // Taken once: a new Overwatch finds it recorded and makes no second.
    overwatch.kill();
    drop(client);
    let again = Overwatch::start_at(stage.root.clone());
    let (mut client, welcome) = connect(&again).await;
    settle(&mut client, welcome, state_is("stopped")).await;
    let listed = client.call("slots", Value::Null).await.expect("slots");
    assert_eq!(listed["slots"].as_array().expect("slots").len(), 1, "{listed}");
    drop(again);
}

#[tokio::test]
async fn a_clean_exit_from_outside_mosaic_is_snapshotted_too() {
    let root = lay_out();
    plant_world(&root, 3);
    let mut stage = Stage::boot(root, &[]);
    let (overwatch, mut client) = adopted(&stage).await;
    let now = snapshot(&mut client).await;
    settle(&mut client, now, state_is("running")).await;
    stage.close_server();
    let taken = |seen: &Value| seen["state"] == json!("stopped") && seen["last_exit"]["snapshot"]["taken"].is_string();
    let now = snapshot(&mut client).await;
    let stopped = settle(&mut client, now, taken).await;
    assert_eq!(stopped["last_exit"]["class"], json!("stopped_outside_mosaic"));
    let slot = stopped["last_exit"]["snapshot"]["taken"].as_str().expect("slot");
    assert_eq!(rows(&hold(&stage.root).join(slot).join("game_0.db")), 3);
    drop(overwatch);
}

#[tokio::test]
async fn an_archive_kept_at_zero_is_off_and_an_archived_copy_can_be_mounted() {
    let root = lay_out();
    plant_world(&root, 3);
    fs::copy(world(&root), root.join(r"ConanSandbox\Saved\game_0_backup_1.db")).expect("a rolling backup");
    let mut stage = Stage::boot(root, &[]);
    let (overwatch, mut client) = adopted(&stage).await;
    let now = snapshot(&mut client).await;
    settle(&mut client, now, state_is("running")).await;
    let off = json!({"format": 1, "ports": {"game": 7777, "query": 27015}, "archive_keep": 0});
    fs::write(quarters(&stage.root).join("settings.json"), off.to_string()).expect("archive off");
    stage.close_server();
    let now = snapshot(&mut client).await;
    settle(&mut client, now, |seen| seen["state"] == json!("stopped") && seen["last_exit"]["snapshot"]["taken"].is_string()).await;
    assert!(!hold(&stage.root).join("conan-archive").exists(), "off: nothing archived");

    // On again, with the default: the next stop archives the backup, and the copy mounts.
    fs::remove_file(quarters(&stage.root).join("settings.json")).expect("defaults");
    stage.reboot(&[]);
    let now = snapshot(&mut client).await;
    let foreign = settle(&mut client, now, state_is("foreign")).await;
    helm::adopt(&mut client, &foreign).await.expect("adopt");
    let now = snapshot(&mut client).await;
    settle(&mut client, now, state_is("running")).await;
    stage.close_server();
    let now = snapshot(&mut client).await;
    let second = foreign["server"]["pid"].clone();
    let ended = |seen: &Value| seen["state"] == json!("stopped") && seen["last_exit"]["pid"] == second && seen["last_exit"]["snapshot"]["taken"].is_string();
    settle(&mut client, now, ended).await;
    let listed = client.call("slots", Value::Null).await.expect("slots");
    let file = listed["archive"][0]["file"].as_str().expect("an archived copy").to_string();
    let mounted = client.call("mount", json!({"archived": file, "accept_other_build": true})).await.expect("mount the copy");
    assert_eq!(mounted["source"], json!(format!("archived copy {file}")));
    assert_eq!(rows(&world(&stage.root)), 3);
    drop(client);
    drop(overwatch);
}

#[tokio::test]
async fn a_crash_gets_no_after_stop_snapshot() {
    let root = lay_out();
    plant_world(&root, 1);
    let mut stage = Stage::boot(root, &[]);
    let (overwatch, mut client) = adopted(&stage).await;
    let now = snapshot(&mut client).await;
    settle(&mut client, now, state_is("running")).await;
    stage.kill_server();
    let now = snapshot(&mut client).await;
    let stopped = settle(&mut client, now, state_is("stopped")).await;
    assert_eq!((stopped["last_exit"]["class"].clone(), stopped["last_exit"]["snapshot"].clone()), (json!("crashed"), Value::Null));
    assert!(!hold(&stage.root).exists(), "nothing captured");
    drop(overwatch);
}

#[tokio::test]
async fn capture_mount_and_wipe_go_through_the_hold_and_refuse_before_anything_moves() {
    let (root, overwatch, mut client) = stopped_install("hold-round-trip", 2).await;
    let stopped = snapshot(&mut client).await;
    for method in ["capture", "mount", "wipe"] {
        assert_eq!(stopped["can"][method], json!({"allowed": true, "reason": null}), "{method}");
    }
    let captured = client.call("capture", json!({"name": "two"})).await.expect("capture");
    assert_eq!(captured["slot"]["name"], json!("two"));
    assert_eq!(refused(&mut client, "capture", json!({"name": "two"})).await, "slot_exists");
    assert_eq!(refused(&mut client, "capture", json!({"name": "a/b"})).await, "slot_name_invalid");

    // The world moves on; the slot doesn't.
    plant_world(&root, 3);
    assert_eq!(rows(&world(&root)), 5);

    // No build is installed here, so a slot's can't be matched: refused, nothing moved.
    assert_eq!(refused(&mut client, "mount", json!({"slot": "two"})).await, "other_build");
    assert_eq!(rows(&world(&root)), 5, "the world is untouched");
    assert_eq!(snapshot(&mut client).await["stowage"], Value::Null, "the record is as it was");
    assert_eq!(refused(&mut client, "mount", json!({"slot": "two", "conan_backup": "game_0_backup_1.db"})).await, "invalid_params");
    assert_eq!(refused(&mut client, "mount", json!({"slot": "nope", "accept_other_build": true})).await, "no_such_slot");

    let mounted = client.call("mount", json!({"slot": "two", "accept_other_build": true})).await.expect("mount");
    assert_eq!(rows(&world(&root)), 2, "the slot's world is in place");
    let before = mounted["before"]["name"].as_str().expect("before slot").to_string();
    assert!(before.starts_with("before-mount "), "{before}");
    assert_eq!(rows(&hold(&root).join(&before).join("game_0.db")), 5, "the replaced world is kept");
    assert_eq!(rows(&hold(&root).join("two").join("game_0.db")), 2, "the source slot is untouched");

    // A damaged backup of Conan's: refused unless accepted.
    let backup = root.join(r"ConanSandbox\Saved\game_0_backup_1.db");
    fs::write(&backup, vec![0x5A_u8; 8192]).expect("plant a damaged backup");
    assert_eq!(refused(&mut client, "mount", json!({"conan_backup": "game_0_backup_1.db"})).await, "source_damaged");
    assert_eq!(rows(&world(&root)), 2, "nothing moved");
    assert!(!fs::read_dir(root.join(r"ConanSandbox\Saved")).expect("Saved").any(|entry| entry.expect("entry").file_name().to_string_lossy().contains("incoming")), "its copy is removed");
    client.call("mount", json!({"conan_backup": "game_0_backup_1.db", "accept_damaged_source": true})).await.expect("mounted as asked");
    assert_eq!(fs::read(&backup).expect("backup").len(), 8192, "Conan's file stays as it was");

    // Now the world itself is damaged: a wipe refuses unless accepted, and keeps it marked.
    assert_eq!(refused(&mut client, "wipe", json!({})).await, "world_damaged");
    assert!(world(&root).exists(), "nothing moved");
    let wiped = client.call("wipe", json!({"accept_damaged_world": true, "delete_rolling_backups": true})).await.expect("wipe");
    assert_eq!(wiped["before"]["manifest"]["check"], json!("failed"), "{wiped}");
    assert_eq!(wiped["rolling_backups_deleted"], json!(["game_0_backup_1.db"]));
    assert!(!world(&root).exists() && !backup.exists());
    // A reply comes before the snapshot that follows it, so the snapshot is waited for.
    let now = snapshot(&mut client).await;
    let after = settle(&mut client, now, |seen| seen["stowage"].is_null() && seen["can"]["start"]["allowed"] == json!(true)).await;
    assert_eq!(after["state"], json!("stopped"));
    assert_eq!(refused(&mut client, "capture", json!({"name": "nothing"})).await, "no_world");

    for crafted in ["..", r"..\ConanSandbox", "missing"] {
        assert!(client.call("delete_slot", json!({"name": crafted})).await.is_err(), "{crafted}");
    }
    client.call("delete_slot", json!({"name": "two"})).await.expect("delete");
    let events = journal_events(&root);
    for event in ["slot_captured", "mount_refused", "mount_done", "wipe_refused", "wipe_done", "rolling_backup_deleted", "slot_deleted"] {
        assert!(events.iter().any(|seen| seen == event), "{event} not journaled: {events:?}");
    }
    drop(client);
    drop(overwatch);
    remove_install(&root);
}

/// Writes `stowage` into the ledger an Overwatch left, as an interrupted mount or wipe leaves it.
fn record_stowage(root: &Path, stowage: Value) {
    let mut ledger = ledger(root);
    ledger["stowage"] = stowage;
    fs::write(quarters(root).join("ledger.json"), serde_json::to_vec_pretty(&ledger).expect("json")).expect("write the ledger");
}

#[tokio::test]
async fn a_mount_interrupted_after_the_world_moved_halts_until_a_mount_fills_its_place() {
    let (root, mut overwatch, mut client) = stopped_install("hold-interrupted", 4).await;
    client.call("capture", json!({"name": "base"})).await.expect("capture");
    overwatch.kill();
    drop(client);

    // As an Overwatch lost mid-move leaves it: its source copied beside the world, and the world
    // half moved into the staging folder.
    let prepared = root.join(r"ConanSandbox\Saved\game_0.db.incoming-mount-1");
    fs::copy(hold(&root).join("base").join("game_0.db"), &prepared).expect("a prepared source");
    let staging = hold(&root).join(".incoming-mount-1");
    fs::create_dir_all(&staging).expect("staging");
    fs::rename(world(&root), staging.join("game_0.db")).expect("moved");
    let slot = "before-mount 2026-11-18T00-00-00Z";
    record_stowage(&root, json!({
        "op_id": "mount-1", "kind": "mount", "requested_at": "2026-11-18T00:00:00.0000000Z",
        "stage": "stowing", "slot": slot, "source": {"slot": "base"}
    }));

    let overwatch = Overwatch::start_at(root.clone());
    let (mut client, welcome) = connect(&overwatch).await;
    let halted = settle(&mut client, welcome, |seen| seen["stowage"]["stage"] == json!("placing")).await;
    assert_eq!(halted["can"]["start"]["reason"], json!("mount_interrupted"));
    assert_eq!(halted["can"]["capture"]["reason"], json!("mount_interrupted"));
    assert_eq!(halted["can"]["mount"], json!({"allowed": true, "reason": null}));
    assert_eq!(refused(&mut client, "start", Value::Null).await, "mount_interrupted");
    assert_eq!(refused(&mut client, "wipe", json!({})).await, "mount_interrupted");
    assert_eq!(refused(&mut client, "delete_slot", json!({"name": slot})).await, "slot_in_use");
    assert!(!world(&root).exists(), "nothing filled the place by itself");
    assert_eq!(rows(&hold(&root).join(slot).join("game_0.db")), 4, "the move was completed into its slot");

    // Restoring the slot the world went into fills the place, and the halted mount's copy goes.
    client.call("mount", json!({"slot": slot, "accept_other_build": true})).await.expect("restore");
    assert_eq!(rows(&world(&root)), 4);
    assert!(!prepared.exists(), "nothing of the halted mount is left beside the world");
    let now = snapshot(&mut client).await;
    settle(&mut client, now, |seen| seen["stowage"].is_null() && seen["can"]["start"]["allowed"] == json!(true)).await;
    assert!(journal_events(&root).iter().any(|event| event == "stowage_move_completed"));
    drop(client);
    drop(overwatch);
    remove_install(&root);
}

#[tokio::test]
async fn a_mount_interrupted_before_anything_moved_is_undone() {
    let (root, mut overwatch, mut client) = stopped_install("hold-unchecked", 1).await;
    client.call("capture", json!({"name": "base"})).await.expect("capture");
    overwatch.kill();
    drop(client);
    let incoming = root.join(r"ConanSandbox\Saved\game_0.db.incoming-mount-1");
    fs::copy(world(&root), &incoming).expect("a prepared source");
    record_stowage(&root, json!({
        "op_id": "mount-1", "kind": "mount", "requested_at": "2026-11-18T00:00:00.0000000Z",
        "stage": "checking", "slot": "before-mount x", "source": {"slot": "base"}
    }));

    let overwatch = Overwatch::start_at(root.clone());
    let (mut client, welcome) = connect(&overwatch).await;
    let settled = settle(&mut client, welcome, |seen| seen["state"] == json!("stopped") && seen["stowage"].is_null()).await;
    assert_eq!(settled["can"]["start"]["allowed"], json!(true));
    assert!(!incoming.exists(), "its copy is removed");
    assert_eq!(rows(&world(&root)), 1, "the world never moved");
    drop(client);
    drop(overwatch);
    remove_install(&root);
}
