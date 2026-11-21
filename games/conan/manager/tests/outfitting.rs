#![cfg(test)]
//! Step A4.1 through the real binary: the mod list as the window edits it (`conan-mods.md`,
//! A4.1's contract). Written at once while nothing runs; queued while a server runs, and written
//! at its stop; a file changed by hand meanwhile is a conflict that refuses a start until the
//! user chooses; `modlist.txt` is never written while the server runs (`CLAUDE.md` §11 case 7).
//! Every Overwatch keeps its records in a scratch `LOCALAPPDATA`.

mod common;
mod helm;
mod stage;

use std::fs;
use std::path::{Path, PathBuf};

use common::{Overwatch, remove_install, scratch_install};
use helm::{adopted, connect, in_order, quarters, settle, snapshot, state_is};
use mosaic_core::conduit::client::Client;
use serde_json::{Value, json};
use stage::{Stage, lay_out};

fn modlist(root: &Path) -> PathBuf {
    root.join(r"ConanSandbox\Mods\modlist.txt")
}

/// A `.pak` the list can point at, beside the install.
fn pak(root: &Path, name: &str) -> String {
    let folder = root.join("cooks");
    fs::create_dir_all(&folder).expect("cooks");
    let path = folder.join(format!("{name}.pak"));
    fs::write(&path, b"pak").expect("pak");
    path.display().to_string()
}

/// The paths of a list of lines, as the snapshot describes them.
fn paths(lines: &Value) -> Vec<String> {
    lines.as_array().expect("lines").iter().map(|line| line["path"].as_str().expect("path").to_string()).collect()
}

async fn set(client: &mut Client, base: &Value, paths: &[&str]) -> Result<Value, String> {
    client.call("set_mod_list", json!({"base": base, "paths": paths})).await.map_err(|error| error.code)
}

#[tokio::test]
async fn while_stopped_an_edit_is_written_at_once_from_its_base_and_the_old_file_kept() {
    let root = scratch_install("outfit-stopped");
    let overwatch = Overwatch::start_at(root.clone());
    let (mut client, first) = connect(&overwatch).await;
    let stopped = settle(&mut client, first, state_is("stopped")).await;
    assert_eq!(stopped["mod_list"]["applies"], json!("now"));
    assert_eq!(stopped["mod_list"]["base"], json!("absent"));
    let (a, b) = (pak(&root, "Alpha"), pak(&root, "Beta"));

    let written = set(&mut client, &stopped["mod_list"]["base"], &[&a, &b]).await.expect("written");
    assert_eq!(written, json!({"written": true, "kept": null}), "nothing was there to keep");
    assert_eq!(fs::read_to_string(modlist(&root)).expect("modlist"), format!("{a}\r\n{b}\r\n"));

    let now = snapshot(&mut client).await;
    let listed = settle(&mut client, now, |seen| seen["mod_list"]["lines"].as_array().is_some_and(|lines| lines.len() == 2)).await;
    assert_eq!(listed["mod_list"]["lines"][0]["name"], json!("Alpha"));
    assert_eq!(listed["mod_list"]["lines"][0]["workshop_id"], Value::Null);
    assert_eq!(listed["mod_list"]["lines"][0]["problem"], Value::Null);

    // An edit made from a base the file no longer holds changes nothing.
    assert_eq!(set(&mut client, &json!("absent"), &[&b]).await, Err("modlist_changed".into()));
    // Every line is checked before anything is written.
    let base = listed["mod_list"]["base"].clone();
    assert_eq!(set(&mut client, &base, &["Mods\\A.pak"]).await, Err("modlist_line_refused".into()));
    assert_eq!(set(&mut client, &base, &[&a, &a.to_uppercase()]).await, Err("modlist_line_refused".into()));
    let missing = root.join("cooks").join("Missing.pak").display().to_string();
    assert_eq!(set(&mut client, &base, &[&missing]).await, Err("modlist_line_refused".into()));
    assert_eq!(fs::read_to_string(modlist(&root)).expect("modlist"), format!("{a}\r\n{b}\r\n"), "refusals wrote nothing");

    // A reorder replaces the file, keeping the one it replaced.
    let kept = set(&mut client, &base, &[&b, &a]).await.expect("reordered");
    let kept = PathBuf::from(kept["kept"].as_str().expect("kept"));
    assert_eq!(fs::read_to_string(&kept).expect("kept copy"), format!("{a}\r\n{b}\r\n"));
    assert!(kept.starts_with(quarters(&root)), "kept in the install's data folder");
    assert_eq!(fs::read_to_string(modlist(&root)).expect("modlist"), format!("{b}\r\n{a}\r\n"));
    drop(overwatch);
    remove_install(&root);
}

/// A staged install with a mod list of one, its server adopted and Running.
async fn running_with(name: &str) -> (Stage, Overwatch, Client, String, Value) {
    let root = lay_out();
    let first = pak(&root, name);
    fs::create_dir_all(root.join(r"ConanSandbox\Mods")).expect("Mods");
    fs::write(modlist(&root), format!("{first}\r\n")).expect("modlist");
    let stage = Stage::boot(root, &[]);
    let (overwatch, mut client) = adopted(&stage).await;
    let now = snapshot(&mut client).await;
    let running = settle(&mut client, now, state_is("running")).await;
    (stage, overwatch, client, first, running)
}

#[tokio::test]
async fn while_running_an_edit_waits_for_the_stop_and_is_written_after_it() {
    let (stage, overwatch, mut client, first, running) = running_with("First").await;
    assert_eq!(running["mod_list"]["applies"], json!("at_next_stop"));
    let second = pak(&stage.root, "Second");
    let before = fs::read(modlist(&stage.root)).expect("modlist");

    let queued = set(&mut client, &running["mod_list"]["base"], &[&second, &first]).await.expect("queued");
    assert_eq!(queued, json!({"written": false, "kept": null}));
    let now = snapshot(&mut client).await;
    let pending = settle(&mut client, now, |seen| !seen["mod_list"]["pending"].is_null()).await;
    assert_eq!(paths(&pending["mod_list"]["pending"]["lines"]), vec![second.clone(), first.clone()]);
    assert_eq!(pending["mod_list"]["pending"]["lines"][0]["name"], json!("Second"));
    assert_eq!(pending["mod_list"]["pending"]["conflict"], Value::Null);
    assert_eq!(fs::read(modlist(&stage.root)).expect("modlist"), before, "never written while the server runs");

    client.call("stop", Value::Null).await.expect("stop");
    let now = snapshot(&mut client).await;
    let applied = settle(&mut client, now, |seen| seen["state"] == json!("stopped") && seen["mod_list"]["pending"].is_null()).await;
    assert_eq!(applied["mod_list"]["applies"], json!("now"));
    assert_eq!(fs::read_to_string(modlist(&stage.root)).expect("modlist"), format!("{second}\r\n{first}\r\n"));
    in_order(&stage.root, &["mod_list_queued", "run_exited", "mod_list_written"]);
    drop(overwatch);
}

#[tokio::test]
async fn a_file_changed_by_hand_meanwhile_is_a_conflict_that_refuses_a_start_until_chosen() {
    let (stage, overwatch, mut client, first, running) = running_with("Mine").await;
    let second = pak(&stage.root, "Queued");
    set(&mut client, &running["mod_list"]["base"], &[&first, &second]).await.expect("queued");
    // Someone edits the file while the server runs.
    let by_hand = pak(&stage.root, "ByHand");
    fs::write(modlist(&stage.root), format!("{by_hand}\r\n")).expect("hand edit");

    client.call("stop", Value::Null).await.expect("stop");
    let now = snapshot(&mut client).await;
    let conflict = settle(&mut client, now, |seen| seen["state"] == json!("stopped") && !seen["mod_list"]["pending"]["conflict"].is_null()).await;
    assert_eq!(paths(&conflict["mod_list"]["pending"]["conflict"]), vec![by_hand.clone()]);
    assert_eq!(fs::read_to_string(modlist(&stage.root)).expect("modlist"), format!("{by_hand}\r\n"), "never resolved silently");
    assert_eq!(client.call("start", Value::Null).await.expect_err("refused").code, "modlist_conflict");

    let kept = client.call("resolve_mod_list", json!({"keep": "yours"})).await.expect("kept yours");
    assert_eq!(kept, json!({"written": true}));
    assert_eq!(fs::read_to_string(modlist(&stage.root)).expect("modlist"), format!("{first}\r\n{second}\r\n"));
    assert_eq!(client.call("resolve_mod_list", json!({"keep": "file"})).await.expect_err("nothing").code, "no_modlist_edit");
    in_order(&stage.root, &["mod_list_queued", "mod_list_conflict", "mod_list_conflict_resolved", "mod_list_written"]);
    drop(overwatch);
}

#[tokio::test]
async fn a_queued_edit_can_be_discarded_and_survives_an_overwatch_restart() {
    let (stage, overwatch, mut client, first, running) = running_with("Kept").await;
    let second = pak(&stage.root, "Later");
    set(&mut client, &running["mod_list"]["base"], &[&second]).await.expect("queued");
    drop(client);
    drop(overwatch);

    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, first_seen) = connect(&overwatch).await;
    let seen = settle(&mut client, first_seen, |seen| !seen["mod_list"]["pending"].is_null()).await;
    assert_eq!(paths(&seen["mod_list"]["pending"]["lines"]), vec![second.clone()], "the docket is on disk");
    let discarded = client.call("discard_mod_list_edit", Value::Null).await.expect("discarded");
    assert_eq!(discarded, json!({"paths": [second]}));
    assert_eq!(client.call("discard_mod_list_edit", Value::Null).await.expect_err("nothing").code, "no_modlist_edit");
    assert_eq!(fs::read_to_string(modlist(&stage.root)).expect("modlist"), format!("{first}\r\n"), "the file is left as it is");
    drop(overwatch);
}

#[tokio::test]
async fn a_workshop_mod_is_refused_offline_when_its_link_names_none_or_it_s_listed_already() {
    let root = scratch_install("outfit-workshop");
    let listed = root.join(r"steamapps\workshop\content\440900\3721090132\ModAdmin.pak");
    fs::create_dir_all(listed.parent().expect("folder")).expect("folder");
    fs::write(&listed, b"pak").expect("pak");
    fs::create_dir_all(root.join(r"ConanSandbox\Mods")).expect("Mods");
    fs::write(modlist(&root), format!("{}\r\n", listed.display())).expect("modlist");
    let overwatch = Overwatch::start_at(root.clone());
    let (mut client, first) = connect(&overwatch).await;
    settle(&mut client, first, state_is("stopped")).await;

    let error = client.call("add_workshop_mod", json!({ "link": "https://evil.example/?id=1" })).await.expect_err("not Steam's");
    assert_eq!((error.code.as_str(), error.params["why"].as_str()), ("modlist_line_refused", "not_a_workshop_item"));
    // Refused before Steam is asked: nothing leaves the machine for a mod already listed.
    let error = client.call("add_workshop_mod", json!({ "link": "https://steamcommunity.com/sharedfiles/filedetails/?id=3721090132" })).await.expect_err("twice");
    assert_eq!((error.code.as_str(), error.params["why"].as_str()), ("modlist_line_refused", "twice"));
    drop(overwatch);
    remove_install(&root);
}

#[tokio::test]
async fn a_cook_s_picture_is_sent_only_when_it_fits_one_message() {
    let root = scratch_install("outfit-picture");
    let kit = root.join("kit");
    let cook = |name: &str, picture: usize| {
        let pak = kit.join(format!(r"UE4\Saved\Mods\{name}\Output\{name}.pak"));
        fs::create_dir_all(pak.parent().expect("output")).expect("output");
        fs::write(&pak, b"pak").expect("pak");
        let preview = kit.join(format!(r"UE4\Content\Mods\{name}\preview.png"));
        fs::create_dir_all(preview.parent().expect("source")).expect("source");
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.resize(picture, 0);
        fs::write(preview, png).expect("preview");
        pak.display().to_string()
    };
    let (small, large) = (cook("Small", 2_000), cook("Large", 845_000));
    fs::create_dir_all(root.join(r"ConanSandbox\Mods")).expect("Mods");
    fs::write(modlist(&root), format!("{small}\r\n{large}\r\n")).expect("modlist");
    let overwatch = Overwatch::start_at(root.clone());
    let (mut client, first) = connect(&overwatch).await;
    let stopped = settle(&mut client, first, state_is("stopped")).await;
    assert_eq!(stopped["mod_list"]["lines"][0]["local_picture"], json!(true));
    assert_eq!(stopped["mod_list"]["lines"][1]["local_picture"], json!(false), "too large to send: not offered");
    let picture = client.call("mod_picture", json!({ "line": small })).await.expect("small");
    assert!(picture["data_url"].as_str().expect("url").starts_with("data:image/png;base64,iVBORw0KGgo"));
    let error = client.call("mod_picture", json!({ "line": large })).await.expect_err("too large");
    assert_eq!(error.code, "no_picture");
    // The connection survives the refusal: the next call is answered.
    client.call("snapshot", Value::Null).await.expect("still connected");
    let error = client.call("mod_picture", json!({ "line": r"C:\Elsewhere\Kit\UE4\Saved\Mods\X\Output\X.pak" })).await.expect_err("not listed");
    assert_eq!(error.code, "no_picture");
    drop(overwatch);
    remove_install(&root);
}
