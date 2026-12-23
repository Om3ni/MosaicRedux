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

/// A real PNG of the given pixels, as a Dev Kit `preview.png` would be.
fn png_of(width: u32, height: u32, mut pixel: impl FnMut(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let pixels: Vec<u8> = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| pixel(x, y)).collect();
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("header");
    writer.write_image_data(&pixels).expect("pixels");
    writer.finish().expect("finish");
    out
}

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

/// Every line of a list, page by page, as the Mods screen reads them (amendment of 2026-12-23):
/// `file`, `queued` or `conflict`.
async fn lines_of(client: &mut Client, list: &str) -> Value {
    let mut lines = Vec::new();
    let mut from = 0;
    loop {
        let page = client.call("mod_lines", json!({"list": list, "from": from})).await.expect("a page");
        lines.extend(page["lines"].as_array().expect("lines").iter().cloned());
        match page["next"].as_u64() {
            Some(next) => from = next,
            None => return Value::Array(lines),
        }
    }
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
    let listed = settle(&mut client, now, |seen| seen["mod_list"]["lines"] == json!(2)).await;
    let lines = lines_of(&mut client, "file").await;
    assert_eq!(lines[0]["name"], json!("Alpha"));
    assert_eq!(lines[0]["workshop_id"], Value::Null);
    assert_eq!(lines[0]["problem"], Value::Null);
    assert_ne!(listed["mod_list"]["revision"], stopped["mod_list"]["revision"], "a new list is a new revision");
    assert_eq!(client.call("mod_lines", json!({"list": "queued", "from": 0})).await.expect_err("none queued").code, "no_modlist_edit");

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
    assert_eq!(pending["mod_list"]["pending"]["lines"], json!(2));
    let queued_lines = lines_of(&mut client, "queued").await;
    assert_eq!(paths(&queued_lines), vec![second.clone(), first.clone()]);
    assert_eq!(queued_lines[0]["name"], json!("Second"));
    assert_eq!(pending["mod_list"]["pending"]["conflict"], Value::Null);
    assert_eq!(paths(&lines_of(&mut client, "file").await), vec![first.clone()], "the file's own lines, as they are");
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
    assert_eq!(conflict["mod_list"]["pending"]["conflict"], json!(1));
    assert_eq!(paths(&lines_of(&mut client, "conflict").await), vec![by_hand.clone()]);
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
    assert_eq!(seen["mod_list"]["pending"]["lines"], json!(1));
    assert_eq!(paths(&lines_of(&mut client, "queued").await), vec![second.clone()], "the docket is on disk");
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
async fn a_cook_s_picture_is_sent_as_a_miniature_that_fits_one_message() {
    let root = scratch_install("outfit-picture");
    let kit = root.join("kit");
    let cook = |name: &str, png: Vec<u8>| {
        let pak = kit.join(format!(r"UE4\Saved\Mods\{name}\Output\{name}.pak"));
        fs::create_dir_all(pak.parent().expect("output")).expect("output");
        fs::write(&pak, b"pak").expect("pak");
        let preview = kit.join(format!(r"UE4\Content\Mods\{name}\preview.png"));
        fs::create_dir_all(preview.parent().expect("source")).expect("source");
        fs::write(preview, png).expect("preview");
        pak.display().to_string()
    };
    // A picture over a megabyte, as the user's own preview is (845 KB): noise, so it can't compress.
    let mut seed = 0x9E37_79B9u32;
    let large_png = png_of(1024, 1024, |_, _| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed.to_le_bytes()
    });
    assert!(large_png.len() > 1_000_000, "{}", large_png.len());
    let mut broken = png_of(40, 40, |x, y| [x as u8, y as u8, 0, 255]);
    broken.truncate(broken.len() / 2);
    let (small, large, torn) = (cook("Small", png_of(64, 40, |_, _| [200, 10, 10, 255])), cook("Large", large_png), cook("Torn", broken));
    fs::create_dir_all(root.join(r"ConanSandbox\Mods")).expect("Mods");
    fs::write(modlist(&root), format!("{small}\r\n{large}\r\n{torn}\r\n")).expect("modlist");
    let overwatch = Overwatch::start_at(root.clone());
    let (mut client, first) = connect(&overwatch).await;
    let stopped = settle(&mut client, first, state_is("stopped")).await;
    assert_eq!(stopped["mod_list"]["lines"], json!(3));
    let lines = lines_of(&mut client, "file").await;
    assert_eq!(lines[0]["local_picture"], json!(true));
    assert_eq!(lines[1]["local_picture"], json!(true), "however large, it's offered");
    let picture = client.call("mod_picture", json!({ "line": small })).await.expect("small");
    assert!(picture["data_url"].as_str().expect("url").starts_with("data:image/png;base64,iVBORw0KGgo"));
    let picture = client.call("mod_picture", json!({ "line": large })).await.expect("a miniature of the large one");
    let url = picture["data_url"].as_str().expect("url");
    assert!(url.len() < 40 * 1024 * 4 / 3 + 64, "{}", url.len());
    let error = client.call("mod_picture", json!({ "line": torn })).await.expect_err("torn");
    assert_eq!(error.code, "no_picture");
    assert!(error.message.contains("isn't a PNG that can be read"), "{}", error.message);
    // The connection survives the refusal: the next call is answered.
    client.call("snapshot", Value::Null).await.expect("still connected");
    let error = client.call("mod_picture", json!({ "line": r"C:\Elsewhere\Kit\UE4\Saved\Mods\X\Output\X.pak" })).await.expect_err("not listed");
    assert_eq!(error.code, "no_picture");
    drop(overwatch);
    remove_install(&root);
}

#[tokio::test]
async fn a_local_pak_is_named_by_its_packed_modinfo_and_stays_local() {
    let root = scratch_install("outfit-lading");
    let cooks = root.join("cooks");
    fs::create_dir_all(&cooks).expect("cooks");
    // A synthetic pak in the observed layout (`docs/evidence/conan-pak-index-2026-11-21.md`),
    // naming Workshop item 3721090132; no real mod's data.
    let laden = cooks.join("FixtureMod.pak");
    fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join(r"tests\fixtures\laden-mod.pak"), &laden).expect("fixture");
    let torn = pak(&root, "Torn");
    let workshop = root.join(r"steamapps\workshop\content\440900\3721090132\ModAdmin.pak");
    fs::create_dir_all(workshop.parent().expect("item")).expect("item");
    fs::write(&workshop, b"pak").expect("item pak");
    fs::create_dir_all(root.join(r"ConanSandbox\Mods")).expect("Mods");
    fs::write(modlist(&root), format!("{}\r\n{torn}\r\n{}\r\n", laden.display(), workshop.display())).expect("modlist");
    let overwatch = Overwatch::start_at(root.clone());
    let (mut client, first) = connect(&overwatch).await;
    settle(&mut client, first, state_is("stopped")).await;
    let lines = &lines_of(&mut client, "file").await;
    assert_eq!((lines[0]["name"].clone(), lines[0]["packed_workshop_id"].clone(), lines[0]["workshop_id"].clone()), (json!("Fixture Mod 1.0"), json!("3721090132"), Value::Null), "{}", lines[0]);
    assert_eq!(lines[0]["twin"], json!(true), "the same item is on the list from the Workshop");
    assert_eq!(lines[0]["packed_problem"], Value::Null);
    assert_eq!(lines[1]["name"], json!("Torn"), "an unreadable pak keeps its file's name");
    assert!(lines[1]["packed_problem"].as_str().expect("why").contains("too small"), "{}", lines[1]);
    assert_eq!((lines[2]["workshop_id"].clone(), lines[2]["twin"].clone()), (json!("3721090132"), json!(false)), "the Workshop line itself is left as it is");
    drop(overwatch);
    remove_install(&root);
}

#[tokio::test]
async fn a_long_list_crosses_in_pages_and_the_snapshot_stays_small() {
    // 2026-12-23: 67 Workshop mods put the snapshot over the conduit's 64 KiB, and every client
    // lost the Overwatch. Lines with long paths, well past that, in one list.
    let root = scratch_install("outfit-long");
    let folder = root.join("cooks").join("a-folder-name-long-enough-that-two-hundred-lines-of-it-outgrow-one-message");
    fs::create_dir_all(&folder).expect("cooks");
    let wanted: Vec<String> = (0..200)
        .map(|n| {
            let path = folder.join(format!("A_Mod_With_A_Long_File_Name_Number_{n:03}.pak"));
            fs::write(&path, b"pak").expect("pak");
            path.display().to_string()
        })
        .collect();
    fs::create_dir_all(root.join(r"ConanSandbox\Mods")).expect("Mods");
    fs::write(modlist(&root), wanted.iter().map(|path| format!("{path}\r\n")).collect::<String>()).expect("modlist");
    let overwatch = Overwatch::start_at(root.clone());
    let (mut client, first) = connect(&overwatch).await;
    let stopped = settle(&mut client, first, state_is("stopped")).await;
    assert_eq!(stopped["mod_list"]["lines"], json!(200));
    assert!(serde_json::to_vec(&stopped).expect("json").len() < 32 * 1024, "the snapshot doesn't grow with the list");

    let page = client.call("mod_lines", json!({"list": "file", "from": 0})).await.expect("first page");
    let next = page["next"].as_u64().expect("more than one page");
    assert!(next > 0 && next < 200, "{next}");
    assert_eq!((page["total"].clone(), page["revision"].clone()), (json!(200), stopped["mod_list"]["revision"].clone()));
    assert_eq!(paths(&lines_of(&mut client, "file").await), wanted, "every line, in order, once");
    let past = client.call("mod_lines", json!({"list": "file", "from": 500})).await.expect("past the end");
    assert_eq!((page_len(&past), past["next"].clone()), (0, Value::Null));
    drop(overwatch);
    remove_install(&root);
}

fn page_len(page: &Value) -> usize {
    page["lines"].as_array().expect("lines").len()
}
