#![cfg(test)]
//! Step A7.1 through the real binary (`docs/design/conan-config.md`, the A7 openings): Home's
//! Essentials written while Stopped, keeping every other byte; queued while the server runs and
//! settled at the stop; a change the server made meanwhile is a conflict that asks and refuses a
//! start until chosen (regression case 7); max players passed at the start only when set. The raw
//! view (A7.2b) saves the same way, key by key.

mod common;
mod helm;
mod stage;

use std::fs;
use std::path::{Path, PathBuf};

use common::{Overwatch, cli};
use helm::{connect, last_journaled, ready, settle, snapshot, state_is};
use serde_json::{Value, json};
use stage::EmptyStage;

fn config(root: &Path, file: &str) -> PathBuf {
    root.join(r"ConanSandbox\Saved\Config\WindowsServer").join(file)
}

const SETTINGS: &str = ";METADATA=(Diff=true, UseCommands=true)\r\n[ServerSettings]\r\nMaxNudity=0\r\nserverRegion=1\r\nPVPEnabled=False\r\nThrallDamageToPlayersMultiplier=0.50000006\r\nServerPassword=\r\nAdminPassword=letmein\r\n";
const ENGINE: &str = "[Core.System]\r\nPaths=x\r\n[OnlineSubsystem]\r\nServerName=Old name\r\nServerPassword=\r\n";
const GAME: &str = ";METADATA=(Diff=true, UseCommands=true)\r\n[RconPlugin]\r\nRconEnabled=False\r\nRconPort=25575\r\nRconPassword=\r\n";

fn plant(root: &Path) {
    fs::create_dir_all(config(root, "")).expect("config");
    fs::write(config(root, "ServerSettings.ini"), SETTINGS).expect("ServerSettings.ini");
    fs::write(config(root, "Engine.ini"), ENGINE).expect("Engine.ini");
    fs::write(config(root, "Game.ini"), GAME).expect("Game.ini");
}

fn seen_row<'a>(seen: &'a Value, setting: &str) -> &'a Value {
    seen["essentials"]["rows"].as_array().expect("rows").iter().find(|row| row["facts"]["setting"] == json!(setting)).expect("row")
}

fn field<'a>(seen: &'a Value, setting: &str) -> &'a Value {
    &seen_row(seen, setting)["facts"]
}

#[tokio::test]
async fn while_stopped_essentials_are_written_at_once_and_every_other_byte_kept() {
    let stage = EmptyStage::new();
    plant(&stage.root);
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, first) = connect(&overwatch).await;
    let stopped = settle(&mut client, first, state_is("stopped")).await;
    assert_eq!(stopped["essentials"]["applies"], json!("now"));
    assert_eq!(field(&stopped, "server_name")["value"], json!("Old name"));
    assert_eq!((field(&stopped, "admin_password")["value"].clone(), field(&stopped, "admin_password")["set"].clone()), (Value::Null, json!(true)), "a secret is only set or not");
    assert!(!stopped.to_string().contains("letmein"));

    let refused = client.call("set_settings", json!({"changes": [{"setting": "region", "value": "9"}, {"setting": "server_name", "value": "New"}]})).await.expect_err("region 9");
    assert_eq!(refused.code, "setting_invalid");
    assert!(fs::read_to_string(config(&stage.root, "Engine.ini")).expect("Engine.ini").contains("ServerName=Old name"), "a refused save changes nothing");

    let changes = json!({"changes": [{"setting": "server_name", "value": "Mosaic test"}, {"setting": "pvp", "value": "true"}, {"setting": "region", "value": "0"}, {"setting": "join_password", "value": "open sesame"}]});
    let saved = client.call("set_settings", changes).await.expect("saved");
    assert_eq!(saved["queued"], json!([]));
    let engine = ENGINE.replace("ServerName=Old name", "ServerName=Mosaic test").replace("\r\nServerPassword=\r\n", "\r\nServerPassword=open sesame\r\n");
    assert_eq!(fs::read_to_string(config(&stage.root, "Engine.ini")).expect("Engine.ini"), engine);
    let settings = SETTINGS.replace("serverRegion=1", "serverRegion=0").replace("PVPEnabled=False", "PVPEnabled=True");
    assert_eq!(fs::read_to_string(config(&stage.root, "ServerSettings.ini")).expect("ServerSettings.ini"), settings, "only those lines: the float noise and ServerSettings' own ServerPassword untouched");

    let launch = client.call("set_launch", json!({"game_port": 7787, "query_port": 27025})).await.expect("launch");
    assert_eq!(launch, json!({"game_port": 7787, "query_port": 27025}));
    assert_eq!(client.call("set_launch", json!({"game_port": 7787, "query_port": 7787})).await.expect_err("same port").code, "setting_invalid");
    assert_eq!(client.call("set_launch", json!({"game_port": 7787, "query_port": 27025, "max_players": 40})).await.expect_err("max players is a setting").code, "invalid_params");
    client.call("set_settings", json!({"changes": [{"setting": "max_players", "value": "40"}]})).await.expect("max players");
    let now = snapshot(&mut client).await;
    let after = settle(&mut client, now, |seen| field(seen, "max_players")["value"] == json!("40")).await;
    let region = seen_row(&after, "region");
    assert_eq!((region["label"].clone(), region["control"]["options"][1].clone()), (json!("Region"), json!({"value": "1", "label": "1 — North America"})), "Home's rows are the catalogue's, words and lists");
    assert_eq!((field(&after, "pvp")["value"].clone(), field(&after, "server_name")["value"].clone()), (json!("True"), json!("Mosaic test")));
    assert_eq!(after["essentials"]["second_join_password"], json!(false));
    assert!(!fs::read_to_string(helm::quarters(&stage.root).join("journal.jsonl")).expect("journal").contains("open sesame"), "never journaled");

    // A value in ServerSettings.ini's own ServerPassword is said, never written or read as the join password.
    fs::write(config(&stage.root, "ServerSettings.ini"), SETTINGS.replace("\r\nServerPassword=\r\n", "\r\nServerPassword=other\r\n")).expect("plant");
    let now = snapshot(&mut client).await;
    settle(&mut client, now, |seen| seen["essentials"]["second_join_password"] == json!(true)).await;
    drop(overwatch);
}

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn while_running_edits_wait_for_the_stop_and_a_change_the_server_made_asks() {
    let stage = EmptyStage::new();
    plant(&stage.root);
    let (overwatch, mut client, ports) = ready(&stage, &[]).await;
    client.call("set_launch", json!({"game_port": ports[0], "query_port": ports[1]})).await.expect("launch");
    client.call("set_settings", json!({"changes": [{"setting": "max_players", "value": "40"}]})).await.expect("max players");
    let output = cli(&stage.root, "start", &[]);
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    let started = last_journaled(&stage.root, "start_requested");
    assert!(started["arguments"].as_array().expect("arguments").contains(&json!("-MaxPlayers=40")), "{started}");
    let now = snapshot(&mut client).await;
    let running = settle(&mut client, now, state_is("running")).await;
    assert_eq!(running["essentials"]["applies"], json!("at_next_stop"));

    let saved = client.call("set_settings", json!({"changes": [{"setting": "server_name", "value": "Queued name"}, {"setting": "pvp", "value": "True"}]})).await.expect("queued");
    assert_eq!(saved["queued"], json!(["server_name", "pvp"]));
    assert!(fs::read_to_string(config(&stage.root, "Engine.ini")).expect("Engine.ini").contains("ServerName=Old name"), "never written while the server runs");
    let shown = client.call("raw_file", json!({"file": "ServerSettings.ini"})).await.expect("raw");
    let sent = shown["text"].as_str().expect("text");
    let raw = client.call("save_raw_file", json!({"file": "ServerSettings.ini", "sent": sent, "text": sent.replace("MaxNudity=0\r\n", "")})).await.expect("raw queued");
    assert_eq!(raw["queued"], json!(["max_nudity"]), "a key taken out waits for the stop too");
    // The server changes the name itself meanwhile, as an in-game admin change writes its file at once (T2).
    fs::write(config(&stage.root, "Engine.ini"), ENGINE.replace("ServerName=Old name", "ServerName=Changed in game")).expect("the server's own write");

    let output = cli(&stage.root, "stop", &[]);
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    let now = snapshot(&mut client).await;
    let stopped = settle(&mut client, now, |seen| seen["state"] == json!("stopped") && field(seen, "pvp")["value"] == json!("True")).await;
    let name = field(&stopped, "server_name");
    assert_eq!((name["conflict"]["file"].clone(), name["conflict"]["yours"].clone()), (json!("Changed in game"), json!("Queued name")), "{name}");
    assert_eq!(field(&stopped, "pvp")["pending"], Value::Null, "the edit whose base still held was written");
    assert!(!fs::read_to_string(config(&stage.root, "ServerSettings.ini")).expect("ServerSettings.ini").contains("MaxNudity"), "taken out at the stop");
    assert_eq!(client.call("start", Value::Null).await.expect_err("conflict").code, "settings_conflict", "no start until it's chosen");
    assert_eq!(stopped["setting_conflicts"], json!(1), "the rail is called to it");
    let general = client.call("settings_sheet", json!({"tab": "general", "find": null})).await.expect("sheet");
    assert_eq!((general["counts"][0]["tab"].clone(), general["counts"][0]["conflicts"].clone(), general["raw_conflicts"].clone()), (json!("general"), json!(1), json!(0)), "and the tab that holds it");

    client.call("resolve_setting", json!({"setting": "server_name", "keep": "yours"})).await.expect("keep mine");
    assert!(fs::read_to_string(config(&stage.root, "Engine.ini")).expect("Engine.ini").contains("ServerName=Queued name"));
    let now = snapshot(&mut client).await;
    let clear = settle(&mut client, now, |seen| field(seen, "server_name")["conflict"].is_null()).await;
    assert_eq!(clear["can"]["start"]["allowed"], json!(true));
    assert_eq!(clear["setting_conflicts"], json!(0));
    drop(overwatch);
}

fn row<'a>(sheet: &'a Value, setting: &str) -> &'a Value {
    sheet["rows"].as_array().expect("rows").iter().find(|row| row["facts"]["setting"] == json!(setting)).unwrap_or_else(|| panic!("{setting} in {sheet}"))
}

#[tokio::test]
async fn the_settings_screen_reads_every_tab_and_saves_any_setting_by_its_kind() {
    let stage = EmptyStage::new();
    plant(&stage.root);
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, first) = connect(&overwatch).await;
    settle(&mut client, first, state_is("stopped")).await;

    let general = client.call("settings_sheet", json!({"tab": "general", "find": null})).await.expect("general");
    assert_eq!(general["counts"][0], json!({"tab": "general", "count": 9, "conflicts": 0}));
    let nudity = row(&general, "max_nudity");
    assert_eq!((nudity["label"].clone(), nudity["key"].clone(), nudity["facts"]["value"].clone()), (json!("Maximum nudity"), json!("MaxNudity"), json!("0")));
    assert_eq!(nudity["control"]["options"][2], json!({"value": "2", "label": "Full"}));
    assert_eq!(row(&general, "join_password")["control"], json!({"kind": "secret"}));
    assert_eq!(row(&general, "max_players")["file"], json!("settings.json"));

    let other = client.call("settings_sheet", json!({"tab": "other", "find": null})).await.expect("other");
    let rows: Vec<&Value> = other["rows"].as_array().expect("rows").iter().map(|row| &row["facts"]["setting"]).collect();
    assert_eq!(rows, vec![&json!("other:ThrallDamageToPlayersMultiplier")], "catalogued keys and the second join password aren't Other");
    assert_eq!(row(&other, "other:ThrallDamageToPlayersMultiplier")["control"], json!({"kind": "decimal"}));
    let found = client.call("settings_sheet", json!({"tab": "general", "find": "playerxp"})).await.expect("find");
    assert!(found["rows"].as_array().expect("rows").iter().all(|row| row["tab"] == json!("progression")), "a search crosses the tabs, matching keys whatever their case: {found}");
    assert_eq!(found["rows"].as_array().expect("rows").len(), 5);

    assert_eq!(client.call("set_settings", json!({"changes": [{"setting": "max_nudity", "value": "3"}]})).await.expect_err("not on the list").code, "setting_invalid");
    assert_eq!(client.call("set_settings", json!({"changes": [{"setting": "max_allowed_ping", "value": "501"}]})).await.expect_err("out of range").code, "setting_invalid");
    assert_eq!(client.call("set_settings", json!({"changes": [{"setting": "other:ConfigVersion", "value": "1"}]})).await.expect_err("not a field").code, "setting_invalid");
    let changes = json!({"changes": [{"setting": "max_nudity", "value": "2"}, {"setting": "other:ThrallDamageToPlayersMultiplier", "value": "0.5"}, {"setting": "max_players", "value": "12"}]});
    let saved = client.call("set_settings", changes).await.expect("saved");
    assert_eq!(saved["written"], json!(["max_nudity", "other:ThrallDamageToPlayersMultiplier", "max_players"]));
    let settings = SETTINGS.replace("MaxNudity=0", "MaxNudity=2");
    assert_eq!(fs::read_to_string(config(&stage.root, "ServerSettings.ini")).expect("ServerSettings.ini"), settings, "0.5 is the server's 0.50000006 (R2 class B): nothing written for it");
    let now = snapshot(&mut client).await;
    settle(&mut client, now, |seen| field(seen, "max_players")["value"] == json!("12")).await;

    // The hours grids (A7.2c): a cell is a key, its time typed HH:MM and written packed.
    let pvp = client.call("settings_sheet", json!({"tab": "pvp", "find": null})).await.expect("pvp");
    assert_eq!(pvp["counts"][3], json!({"tab": "pvp", "count": 10, "conflicts": 0}), "each grid counts once");
    let start = row(&pvp, "pvp_hours.monday.start");
    assert_eq!((start["control"].clone(), start["cell"]["column"].clone(), start["cell"]["day"].clone()), (json!({"kind": "clock"}), json!("start"), json!("Monday")));
    assert_eq!(client.call("set_settings", json!({"changes": [{"setting": "pvp_hours.monday.end", "value": "24:00"}]})).await.expect_err("not a time").code, "setting_invalid");
    client.call("set_settings", json!({"changes": [{"setting": "pvp_hours.monday.start", "value": "16:00"}, {"setting": "pvp_hours.monday.active", "value": "True"}]})).await.expect("hours");
    let file = fs::read_to_string(config(&stage.root, "ServerSettings.ini")).expect("ServerSettings.ini");
    assert!(file.contains("PVPTimeMondayStart=1600\r\n") && file.contains("PVPEnabledMonday=True\r\n"), "{file}");
    let pvp = client.call("settings_sheet", json!({"tab": "pvp", "find": null})).await.expect("pvp");
    assert_eq!(row(&pvp, "pvp_hours.monday.start")["facts"]["value"], json!("16:00"), "shown as a time, never the packed number");
    drop(overwatch);
}

#[tokio::test]
async fn the_raw_view_shows_a_file_masked_and_saves_it_key_by_key() {
    let stage = EmptyStage::new();
    plant(&stage.root);
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, first) = connect(&overwatch).await;
    settle(&mut client, first, state_is("stopped")).await;

    let shown = client.call("raw_file", json!({"file": "ServerSettings.ini"})).await.expect("raw");
    let mask = shown["mask"].as_str().expect("mask");
    let sent = shown["text"].as_str().expect("text").to_string();
    assert_eq!(sent, SETTINGS.replace("AdminPassword=letmein", &format!("AdminPassword={mask}")), "every other byte as the file holds it");
    assert!(!shown.to_string().contains("letmein"));
    assert_eq!(client.call("raw_file", json!({"file": r"..\..\Saved\Logs\ConanSandbox.log"})).await.expect_err("not an ini").code, "raw_file_refused");

    let save = |text: String| json!({"file": "ServerSettings.ini", "sent": sent.clone(), "text": text});
    let comment = client.call("save_raw_file", save(sent.replace(";METADATA", ";NOTE"))).await.expect_err("a comment");
    assert_eq!((comment.code.as_str(), comment.params["line"].as_str()), ("raw_line_refused", "1"));
    let invalid = client.call("save_raw_file", save(sent.replace("PVPEnabled=False", "PVPEnabled=Maybe"))).await.expect_err("not a switch");
    assert_eq!((invalid.code.as_str(), invalid.params["line"].as_str()), ("setting_invalid", "5"), "checked as its field is");
    assert_eq!(fs::read_to_string(config(&stage.root, "ServerSettings.ini")).expect("ServerSettings.ini"), SETTINGS, "a refused save writes nothing");

    let edited = sent.replace("PVPEnabled=False", "PVPEnabled=True").replace("MaxNudity=0\r\n", "") + "ElderThingSpawnRate=2\r\n";
    let saved = client.call("save_raw_file", save(edited)).await.expect("saved");
    assert_eq!(saved["written"], json!(["pvp", "other:ElderThingSpawnRate", "max_nudity"]));
    let written = SETTINGS.replace("PVPEnabled=False", "PVPEnabled=True").replace("MaxNudity=0\r\n", "") + "ElderThingSpawnRate=2\r\n";
    assert_eq!(fs::read_to_string(config(&stage.root, "ServerSettings.ini")).expect("ServerSettings.ini"), written, "the password left masked is left as it was");

    let stale = client.call("save_raw_file", save(sent.replace("serverRegion=1", "serverRegion=2").replace("PVPEnabled=False", "PVPEnabled=True"))).await.expect_err("shown before the save");
    assert_eq!(stale.code, "raw_file_changed", "an edited key's line changed since it was shown: read again");
    drop(overwatch);
}
