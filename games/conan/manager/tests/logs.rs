#![cfg(test)]
//! The Logs screen's reads through the real binary (`logbook`): the server's log while none runs is
//! the last run's `ConanSandbox.log`, read on from where the reader left off; SteamCMD's is its own
//! console log, and none yet is an empty piece, never an error.

mod common;
mod helm;
mod stage;

use std::fs;

use common::Overwatch;
use helm::{connect, settle, state_is};
use serde_json::{Value, json};
use stage::EmptyStage;

#[tokio::test]
async fn the_last_run_s_log_is_read_on_in_pieces_and_a_missing_one_is_empty() {
    let stage = EmptyStage::new();
    let logs = stage.root.join(r"ConanSandbox\Saved\Logs");
    fs::create_dir_all(&logs).expect("logs");
    fs::write(logs.join("ConanSandbox.log"), "Log file open\r\nLogInit: booting\r\n").expect("log");
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, first) = connect(&overwatch).await;
    settle(&mut client, first, state_is("stopped")).await;

    let piece = client.call("read_log", json!({"source": "server", "from": null})).await.expect("read");
    assert_eq!((piece["text"].clone(), piece["live"].clone(), piece["more"].clone()), (json!("Log file open\nLogInit: booting\n"), json!(false), json!(false)));
    assert!(piece["path"].as_str().expect("path").ends_with("ConanSandbox.log"));
    let mut log = fs::OpenOptions::new().append(true).open(logs.join("ConanSandbox.log")).expect("open");
    std::io::Write::write_all(&mut log, b"LogExit: Exiting.\r\n").expect("append");
    drop(log);
    let next = client.call("read_log", json!({"source": "server", "from": piece["place"]})).await.expect("read on");
    assert_eq!((next["text"].clone(), next["restarted"].clone()), (json!("LogExit: Exiting.\n"), json!(false)));

    let none = client.call("read_log", json!({"source": "steamcmd", "from": null})).await.expect("no SteamCMD log yet");
    assert_eq!((none["text"].clone(), none["place"].clone()), (json!(""), Value::Null));
    assert!(none["path"].as_str().expect("path").ends_with(r"logs\console_log.txt"));
    let refused = client.call("read_log", json!({"source": "C:/Windows/win.ini", "from": null})).await.expect_err("not a source");
    assert_eq!(refused.code, "invalid_params", "only the sources the Overwatch names");
    drop(overwatch);
}
