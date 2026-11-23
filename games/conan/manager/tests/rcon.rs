#![cfg(test)]
//! Step A6 through the real binary (`docs/design/conan-rcon.md`): the switch and the password
//! written to `Game.ini` only while Stopped; the Overwatch, the one RCON client, connecting once
//! the server is Running; a line answered, a line that ends the server refused, a line that acts
//! on the live world sent only confirmed; three wrong passwords stopping all tries. The stand-in
//! server answers RCON as the real one was seen to (`docs/evidence/conan-rcon-2026-11-22.md`).
//! The tests in which the Overwatch spawns run outside cargo's job (`tools/Gates/cargo-test.bat`).

mod common;
mod helm;
mod stage;

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};

use common::{Overwatch, cli};
use helm::{connect, journal_events, last_journaled, ready, settle, snapshot, state_is};
use serde_json::{Value, json};
use stage::EmptyStage;

fn game_ini(root: &Path) -> PathBuf {
    root.join(r"ConanSandbox\Saved\Config\WindowsServer\Game.ini")
}

/// `Game.ini` as both installs hold it: RCON off, no password (`conan-essentials-2026-11-19.md`
/// row 10), on the port given.
fn plant_game_ini(root: &Path, port: u16) {
    let path = game_ini(root);
    fs::create_dir_all(path.parent().expect("config")).expect("config");
    let config = path.parent().expect("config").to_path_buf();
    fs::write(path, format!(";METADATA=(Diff=true, UseCommands=true)\r\n[RconPlugin]\r\nRconEnabled=False\r\nRconPort={port}\r\nRconMaxKarma=60\r\nRconPassword=\r\n")).expect("Game.ini");
    // The other inis the passwords are read from.
    fs::write(config.join("Engine.ini"), "[OnlineSubsystem]\r\nServerPassword=\r\n").expect("Engine.ini");
    fs::write(config.join("ServerSettings.ini"), "[ServerSettings]\r\nAdminPassword=\r\n").expect("ServerSettings.ini");
}

fn free_tcp_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").expect("bind").local_addr().expect("address").port()
}

#[tokio::test]
async fn while_stopped_rcon_is_switched_on_with_a_password_and_nothing_is_sent() {
    let stage = EmptyStage::new();
    plant_game_ini(&stage.root, 25575);
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, first) = connect(&overwatch).await;
    let stopped = settle(&mut client, first, state_is("stopped")).await;
    assert_eq!((stopped["rcon"]["enabled"].clone(), stopped["rcon"]["standing"].clone(), stopped["rcon"]["password_set"].clone()), (json!(false), json!("off"), json!(false)));
    assert_eq!(stopped["can"]["set_rcon"]["allowed"], json!(true));
    let refused = client.call("set_rcon", json!({"enabled": true, "password": null})).await.expect_err("no password");
    assert_eq!(refused.code, "rcon_needs_password");
    let set = client.call("set_rcon", json!({"enabled": true, "password": "hunter2"})).await.expect("set");
    assert_eq!(set, json!({"enabled": true, "password_changed": true, "queued": false}));
    let text = fs::read_to_string(game_ini(&stage.root)).expect("Game.ini");
    assert!(text.contains("\r\nRconEnabled=True\r\n") && text.contains("\r\nRconPassword=hunter2\r\n") && text.contains("RconMaxKarma=60"), "{text}");
    let now = snapshot(&mut client).await;
    let on = settle(&mut client, now, |seen| seen["rcon"]["enabled"] == json!(true)).await;
    assert_eq!((on["rcon"]["standing"].clone(), on["rcon"]["password_set"].clone(), on["rcon"]["port"].clone()), (json!("waiting"), json!(true), json!(25575)));
    assert!(!on.to_string().contains("hunter2"), "the password is never in a snapshot");
    assert_eq!(on["can"]["rcon_command"]["reason"], json!("rcon_not_running"));
    let refused = client.call("rcon_command", json!({"command": "ListPlayers", "confirmed": false})).await.expect_err("not running");
    assert_eq!(refused.code, "rcon_not_running");
    let passwords = client.call("passwords", Value::Null).await.expect("passwords");
    assert_eq!(passwords["rcon"], json!("hunter2"), "revealed only when asked");
    let written = last_journaled(&stage.root, "setting_written");
    assert_eq!(written["setting"], json!("rcon_password"), "journaled by name, never by value");
    assert!(!fs::read_to_string(helm::quarters(&stage.root).join("journal.jsonl")).expect("journal").contains("hunter2"), "never journaled");
    drop(overwatch);
}

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn a_running_server_is_talked_to_and_what_ends_it_is_refused() {
    let stage = EmptyStage::new();
    let port = free_tcp_port();
    plant_game_ini(&stage.root, port);
    let port_text = port.to_string();
    let (overwatch, mut client, _) = ready(&stage, &[("STANDIN_RCON_PORT", port_text.as_str()), ("STANDIN_RCON_PASSWORD", "hunter2")]).await;
    client.call("set_rcon", json!({"enabled": true, "password": "hunter2"})).await.expect("set");
    let output = cli(&stage.root, "start", &[]);
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    let now = snapshot(&mut client).await;
    let ready_now = settle(&mut client, now, |seen| seen["state"] == json!("running") && seen["rcon"]["standing"] == json!("ready") && !seen["rcon"]["sheet"].as_array().expect("sheet").is_empty()).await;
    // The cheat sheet is the server's own help, without what ends the server.
    let sheet: Vec<&str> = ready_now["rcon"]["sheet"].as_array().expect("sheet").iter().map(|entry| entry["command"].as_str().expect("command")).collect();
    assert_eq!(sheet, ["ListPlayers", "sql", "broadcast"]);
    assert_eq!((ready_now["rcon"]["sheet"][1]["fill"].clone(), ready_now["rcon"]["sheet"][1]["live_world"].clone()), (json!("sql <query>"), json!(true)));
    assert_eq!(ready_now["can"]["rcon_command"]["allowed"], json!(true));
    assert!(ready_now["capabilities"].as_array().expect("capabilities").iter().any(|capability| capability["name"] == json!("rcon") && capability["status"] == json!("ok")));
    // The switch while the server runs is queued for the next stop, never written to its file now.
    let queued = client.call("set_rcon", json!({"enabled": false, "password": null})).await.expect("queued");
    assert_eq!(queued["queued"], json!(true));
    assert!(fs::read_to_string(game_ini(&stage.root)).expect("Game.ini").contains("RconEnabled=True"), "not written while running");

    let answer = client.call("rcon_command", json!({"command": "ListPlayers", "confirmed": false})).await.expect("ListPlayers");
    assert!(answer["reply"].as_str().expect("reply").starts_with("Idx | Char name"), "{answer}");
    let answer = client.call("broadcast", json!({"message": "Restart in 5"})).await.expect("broadcast");
    assert_eq!(answer["reply"], json!("Message has been broadcast."));
    for ends in ["shutdown", "Restart now"] {
        assert_eq!(client.call("rcon_command", json!({"command": ends, "confirmed": true})).await.expect_err("ends the server").code, "rcon_ends_server", "{ends}");
    }
    assert_eq!(client.call("rcon_command", json!({"command": "sql select 1", "confirmed": false})).await.expect_err("unconfirmed").code, "rcon_confirm_live_world");
    let answer = client.call("rcon_command", json!({"command": "sql select 1", "confirmed": true})).await.expect("confirmed");
    assert_eq!(answer["reply"], json!("Unknown command: sql select 1"), "the answer is the stand-in's to this line, not the one before");
    assert_eq!(client.call("rcon_command", json!({"command": "", "confirmed": false})).await.expect_err("empty").code, "rcon_line_invalid");

    let history = client.call("rcon_history", Value::Null).await.expect("history");
    let commands: Vec<&str> = history["entries"].as_array().expect("entries").iter().map(|entry| entry["command"].as_str().expect("command")).collect();
    assert_eq!(commands, ["ListPlayers", "broadcast Restart in 5", "sql select 1"], "only what was sent");
    assert_eq!(history["entries"][1]["by"], json!("broadcast"));
    let events = journal_events(&stage.root);
    assert!(events.iter().filter(|event| *event == "rcon_command").count() == 4 && events.contains(&"rcon_refused_line".to_string()), "three lines and the sheet's help: {events:?}");
    let journal = fs::read_to_string(helm::quarters(&stage.root).join("journal.jsonl")).expect("journal");
    assert!(!journal.contains("hunter2"));

    // A new Overwatch reads the history back from the journal (decision 4).
    drop(client);
    drop(overwatch);
    let again = Overwatch::start_at(stage.root.clone());
    let (mut client, first) = connect(&again).await;
    settle(&mut client, first, |seen| seen["state"] == json!("running")).await;
    let history = client.call("rcon_history", Value::Null).await.expect("history");
    assert_eq!(history["entries"].as_array().expect("entries").len(), 3, "{history}");
    let output = cli(&stage.root, "stop", &[]);
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    let now = snapshot(&mut client).await;
    settle(&mut client, now, |seen| seen["rcon"]["enabled"] == json!(false)).await;
    assert!(fs::read_to_string(game_ini(&stage.root)).expect("Game.ini").contains("RconEnabled=False"), "the queued switch, written at the stop");
    drop(again);
}

#[tokio::test]
#[ignore = "the Overwatch spawns: run outside cargo's job by tools/Gates/cargo-test.bat"]
async fn three_wrong_passwords_in_a_row_stop_every_try_until_the_password_changes() {
    let stage = EmptyStage::new();
    let port = free_tcp_port();
    plant_game_ini(&stage.root, port);
    let port_text = port.to_string();
    let (overwatch, mut client, _) = ready(&stage, &[("STANDIN_RCON_PORT", port_text.as_str()), ("STANDIN_RCON_PASSWORD", "the-servers")]).await;
    client.call("set_rcon", json!({"enabled": true, "password": "not-the-servers"})).await.expect("set");
    let output = cli(&stage.root, "start", &[]);
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    let now = snapshot(&mut client).await;
    let refused = settle(&mut client, now, |seen| seen["rcon"]["standing"] == json!("refused")).await;
    assert_eq!(refused["rcon"]["refusals"], json!(1), "the connect at Running was the first try");
    for _ in 0..2 {
        assert_eq!(client.call("rcon_command", json!({"command": "ListPlayers", "confirmed": false})).await.expect_err("refused").code, "rcon_refused");
    }
    let now = snapshot(&mut client).await;
    let locked = settle(&mut client, now, |seen| seen["rcon"]["standing"] == json!("locked_out")).await;
    assert_eq!((locked["rcon"]["refusals"].clone(), locked["can"]["rcon_command"]["reason"].clone()), (json!(3), json!("rcon_locked_out")));
    assert_eq!(client.call("rcon_command", json!({"command": "ListPlayers", "confirmed": false})).await.expect_err("locked").code, "rcon_locked_out", "no fourth try");
    assert!(journal_events(&stage.root).contains(&"rcon_locked_out".to_string()));
    let output = cli(&stage.root, "stop", &[]);
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    drop(overwatch);
}
