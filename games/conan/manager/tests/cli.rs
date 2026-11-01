#![cfg(test)]
//! Slice 2.4 through the real CLI, manager pipe and stand-in server. The CLI must never
//! infer a server state of its own or adopt a process other than the one the manager showed.

mod common;
mod stage;

use std::path::Path;
use std::process::{Command, Output};
use std::time::Duration;

use common::{Manager, data_root};
use mosaic_core::conduit::client::Client;
use mosaic_core::conduit::Role;
use serde_json::{Value, json};
use stage::Stage;

fn cli(install: &Path, command: &str, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mosaic-conan"))
        .arg(command)
        .arg("--install")
        .arg(install)
        .args(arguments)
        .env("LOCALAPPDATA", data_root(install))
        .output()
        .expect("run the CLI")
}

fn snapshot(install: &Path) -> Value {
    let output = cli(install, "status", &[]);
    assert!(output.status.success(), "status: {}", String::from_utf8_lossy(&output.stderr));
    serde_json::from_slice(&output.stdout).expect("the CLI prints the manager's JSON snapshot")
}

fn error(output: &Output, code: &str) {
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(&format!("error[{code}]")),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
}

async fn await_state(client: &mut Client, mut observed: Value, state: &str) {
    tokio::time::timeout(Duration::from_secs(20), async {
        while observed["state"] != state {
            observed = client.next_event().await.expect("snapshot").1;
        }
    }).await.expect("manager reached the requested state");
}

#[tokio::test]
async fn cli_status_and_adopt_follow_the_manager_across_a_restart() {
    let stage = Stage::start();
    // A running server does not make a CLI snapshot possible without its manager.
    error(&cli(&stage.root, "status", &[]), "manager_not_running");

    let mut manager = Manager::start_at(stage.root.clone());
    let (mut client, welcome) = Client::connect(&manager.pipe, "test", Role::Observer).await.expect("connect");
    await_state(&mut client, welcome.snapshot, "foreign").await;

    let foreign = snapshot(&stage.root);
    assert_eq!(foreign["state"], json!("foreign"));
    assert_eq!(foreign["server"]["pid"], json!(stage.server_pid));
    assert_eq!(foreign["can"]["adopt"]["allowed"], json!(true));
    let pid = stage.server_pid.to_string();
    let created = foreign["server"]["created"].as_str().expect("creation time");

    error(&cli(&stage.root, "adopt", &["--pid", &pid, "--created", "1999-01-01T00:00:00.0000000Z"]), "adopt_target_changed");
    assert_eq!(snapshot(&stage.root)["state"], json!("foreign"));

    let answer = cli(&stage.root, "adopt", &["--pid", &pid, "--created", created]);
    assert!(answer.status.success(), "adopt: {}", String::from_utf8_lossy(&answer.stderr));
    let adopted: Value = serde_json::from_slice(&answer.stdout).expect("adopt reply");
    assert_eq!(adopted["pid"], json!(stage.server_pid));
    assert_eq!(adopted["created"], json!(created));
    await_state(&mut client, foreign, "running").await;
    assert_eq!(snapshot(&stage.root)["state"], json!("running"));

    manager.kill();
    error(&cli(&stage.root, "status", &[]), "manager_not_running");
    let restarted = Manager::start_at(stage.root.clone());
    let (mut client, welcome) = Client::connect(&restarted.pipe, "test", Role::Observer).await.expect("reconnect");
    await_state(&mut client, welcome.snapshot, "running").await;
    let running = snapshot(&stage.root);
    assert_eq!(running["state"], json!("running"));
    assert_eq!(running["server"]["pid"], json!(stage.server_pid));
    assert_eq!(running["server"]["origin"], json!("adopted"));
    drop(restarted);
}

/// Starts a manager on the stage and adopts its server through the CLI, as a person would.
async fn adopt_through_the_cli(stage: &Stage) -> Manager {
    let manager = Manager::start_at(stage.root.clone());
    let (mut client, welcome) = Client::connect(&manager.pipe, "test", Role::Observer).await.expect("connect");
    await_state(&mut client, welcome.snapshot, "foreign").await;
    let foreign = snapshot(&stage.root);
    let (pid, created) = (stage.server_pid.to_string(), foreign["server"]["created"].as_str().expect("created").to_string());
    assert!(cli(&stage.root, "adopt", &["--pid", &pid, "--created", &created]).status.success());
    await_state(&mut client, foreign, "running").await;
    manager
}

#[tokio::test]
async fn cli_stop_waits_for_the_outcome_and_its_exit_code_says_whether_it_was_verified() {
    let stage = Stage::start();
    let manager = adopt_through_the_cli(&stage).await;
    let stopped = cli(&stage.root, "stop", &[]);
    assert_eq!(stopped.status.code(), Some(0), "stop: {}", String::from_utf8_lossy(&stopped.stderr));
    let outcome: Value = serde_json::from_slice(&stopped.stdout).expect("the stop's outcome");
    assert_eq!((outcome["class"].clone(), outcome["reason"].clone()), (json!("stopped_by_mosaic"), Value::Null));
    assert_eq!(snapshot(&stage.root)["state"], json!("stopped"), "the CLI returned only once the manager saw the exit");
    error(&cli(&stage.root, "stop", &[]), "not_running");
    drop(manager);
    drop(stage);

    let unclean = Stage::start_with(&[("STANDIN_KEEP_WAL", "1")]);
    let manager = adopt_through_the_cli(&unclean).await;
    let stopped = cli(&unclean.root, "stop", &[]);
    assert_eq!(stopped.status.code(), Some(3), "stopped, but not verified");
    let outcome: Value = serde_json::from_slice(&stopped.stdout).expect("the stop's outcome");
    assert_eq!(outcome["reason"], json!("wal_left_behind"));
    drop(manager);
}
