#![cfg(test)]
//! Step A7.1 through the real binary (`docs/design/conan-config.md`, the A7 openings): Home's
//! Essentials written while Stopped, keeping every other byte; queued while the server runs and
//! settled at the stop; a change the server made meanwhile is a conflict that asks and refuses a
//! start until chosen (regression case 7); max players passed at the start only when set.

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

fn field<'a>(seen: &'a Value, setting: &str) -> &'a Value {
    seen["essentials"]["fields"].as_array().expect("fields").iter().find(|field| field["setting"] == json!(setting)).expect("field")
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

    let launch = client.call("set_launch", json!({"game_port": 7787, "query_port": 27025, "max_players": 40})).await.expect("launch");
    assert_eq!(launch["max_players"], json!(40));
    assert_eq!(client.call("set_launch", json!({"game_port": 7787, "query_port": 7787, "max_players": null})).await.expect_err("same port").code, "setting_invalid");
    let now = snapshot(&mut client).await;
    let after = settle(&mut client, now, |seen| seen["essentials"]["max_players"] == json!(40)).await;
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
    client.call("set_launch", json!({"game_port": ports[0], "query_port": ports[1], "max_players": 40})).await.expect("launch");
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
    // The server changes the name itself meanwhile, as an in-game admin change writes its file at once (T2).
    fs::write(config(&stage.root, "Engine.ini"), ENGINE.replace("ServerName=Old name", "ServerName=Changed in game")).expect("the server's own write");

    let output = cli(&stage.root, "stop", &[]);
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    let now = snapshot(&mut client).await;
    let stopped = settle(&mut client, now, |seen| seen["state"] == json!("stopped") && field(seen, "pvp")["value"] == json!("True")).await;
    let name = field(&stopped, "server_name");
    assert_eq!((name["conflict"]["file"].clone(), name["conflict"]["yours"].clone()), (json!("Changed in game"), json!("Queued name")), "{name}");
    assert_eq!(field(&stopped, "pvp")["pending"], Value::Null, "the edit whose base still held was written");
    assert_eq!(client.call("start", Value::Null).await.expect_err("conflict").code, "settings_conflict", "no start until it's chosen");

    client.call("resolve_setting", json!({"setting": "server_name", "keep": "yours"})).await.expect("keep mine");
    assert!(fs::read_to_string(config(&stage.root, "Engine.ini")).expect("Engine.ini").contains("ServerName=Queued name"));
    let now = snapshot(&mut client).await;
    let clear = settle(&mut client, now, |seen| field(seen, "server_name")["conflict"].is_null()).await;
    assert_eq!(clear["can"]["start"]["allowed"], json!(true));
    drop(overwatch);
}
