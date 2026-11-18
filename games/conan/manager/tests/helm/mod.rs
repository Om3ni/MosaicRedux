//! The helm: a test's hand on a running Overwatch. Connect to it, wait for the state a step
//! should reach, adopt the stage's server, and read the records the Overwatch keeps in its
//! scratch `LOCALAPPDATA`. Shared by the tests that drive the real binary.
// Each test file includes this module and uses only part of it.
#![allow(dead_code)]

use std::fs;
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::time::Duration;

use conan_dlo::census;
use conan_dlo::install::Install;
use mosaic_core::conduit::client::Client;
use mosaic_core::conduit::{Error, Role};
use serde_json::{Value, json};

use crate::common::{Overwatch, data_root};
use crate::stage::{EmptyStage, Stage};

/// How long a test waits for the Overwatch to see a change. Its own tick is one second.
pub const PATIENCE: Duration = Duration::from_secs(20);

pub async fn connect(overwatch: &Overwatch) -> (Client, Value) {
    let (client, welcome) = Client::connect(&overwatch.pipe, "test", Role::Operator).await.expect("connect");
    (client, welcome.snapshot)
}

/// Reads snapshots until one satisfies `wanted`, starting from `snapshot`. Other events
/// (`op_done`) are passed over.
pub async fn settle(client: &mut Client, mut snapshot: Value, wanted: impl Fn(&Value) -> bool) -> Value {
    let waited = tokio::time::timeout(PATIENCE, async {
        while !wanted(&snapshot) {
            snapshot = next_snapshot(client).await;
        }
        snapshot
    });
    waited.await.expect("the Overwatch never reached the expected state")
}

/// The next snapshot event.
pub async fn next_snapshot(client: &mut Client) -> Value {
    loop {
        let (event, data) = client.next_event().await.expect("the next event");
        if event == "snapshot" {
            return data;
        }
    }
}

pub fn state_is(state: &'static str) -> impl Fn(&Value) -> bool {
    move |snapshot| snapshot["state"] == json!(state)
}

pub fn reason_is(reason: &'static str) -> impl Fn(&Value) -> bool {
    move |snapshot| snapshot["reason"] == json!(reason)
}

/// Calls `method` naming the server the snapshot shows, by its PID and creation time.
pub async fn on_server(client: &mut Client, method: &str, snapshot: &Value) -> Result<Value, Error> {
    let server = &snapshot["server"];
    client.call(method, json!({"pid": server["pid"], "created": server["created"]})).await
}

pub async fn adopt(client: &mut Client, snapshot: &Value) -> Result<Value, Error> {
    on_server(client, "adopt", snapshot).await
}

/// Starts an Overwatch on the stage, adopts its Foreign server and waits for Running.
pub async fn adopted(stage: &Stage) -> (Overwatch, Client) {
    let overwatch = Overwatch::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&overwatch).await;
    let foreign = settle(&mut client, snapshot, state_is("foreign")).await;
    adopt(&mut client, &foreign).await.expect("adopt");
    (overwatch, client)
}

/// The install's data folder in an Overwatch's scratch `LOCALAPPDATA`.
pub fn quarters(install: &Path) -> PathBuf {
    let install = Install::open(install).expect("open install");
    data_root(install.root()).join("Mosaic").join("conan").join(install.id())
}

/// The ledger on disk, whole.
pub fn ledger(install: &Path) -> Value {
    serde_json::from_slice(&fs::read(quarters(install).join("ledger.json")).expect("ledger")).expect("json")
}

/// Each journal entry, whole.
pub fn journal(install: &Path) -> Vec<Value> {
    let text = fs::read_to_string(quarters(install).join("journal.jsonl")).expect("journal");
    text.lines().map(|line| serde_json::from_str::<Value>(line).expect("a JSON line")).collect()
}

/// The journal's event names, in order.
pub fn journal_events(install: &Path) -> Vec<String> {
    journal(install).iter().map(|entry| entry["event"].as_str().expect("event").to_string()).collect()
}

/// The journal holds these events in this order (others may come between).
pub fn in_order(install: &Path, events: &[&str]) {
    let journaled = journal_events(install);
    let mut from = 0;
    for event in events {
        let at = journaled[from..].iter().position(|seen| seen == event);
        let at = at.unwrap_or_else(|| panic!("{event} isn't journaled after the event before it: {journaled:?}"));
        from += at + 1;
    }
}

pub fn last_journaled(install: &Path, event: &str) -> Value {
    journal(install).into_iter().rfind(|entry| entry["event"] == json!(event)).unwrap_or_else(|| panic!("{event} isn't journaled"))
}

/// How many processes run from the install now.
pub fn residents(install: &Path) -> usize {
    census::take(&Install::open(install).expect("open the install")).expect("a census").residents.len()
}

/// Two UDP ports nothing holds now.
pub fn free_ports() -> [u16; 2] {
    let (first, second) = (UdpSocket::bind("127.0.0.1:0").expect("bind"), UdpSocket::bind("127.0.0.1:0").expect("bind"));
    [first.local_addr().expect("addr").port(), second.local_addr().expect("addr").port()]
}

/// Names the instance's ports in its settings, as a start passes them to the stub.
pub fn name_ports(install: &Path, ports: [u16; 2]) {
    let orders = json!({"format": 1, "ports": {"game": ports[0], "query": ports[1]}});
    fs::write(quarters(install).join("settings.json"), orders.to_string()).expect("write settings.json");
}

/// An Overwatch on an empty stage, with `vars` for the servers it starts, settled Stopped with a
/// start allowed, and free ports named.
pub async fn ready(stage: &EmptyStage, vars: &[(&str, &str)]) -> (Overwatch, Client, [u16; 2]) {
    let overwatch = Overwatch::start_with_env(stage.root.clone(), vars);
    let (mut client, snapshot) = connect(&overwatch).await;
    let stopped = settle(&mut client, snapshot, state_is("stopped")).await;
    assert_eq!(stopped["can"]["start"], json!({"allowed": true, "reason": null}));
    let ports = free_ports();
    name_ports(&stage.root, ports);
    (overwatch, client, ports)
}

/// Reads events until the operation's `op_done`, and returns its outcome with the start stages
/// its `op_progress` told along the way.
pub async fn outcome_of(client: &mut Client, op_id: &Value) -> (Value, Vec<String>) {
    let mut stages: Vec<String> = Vec::new();
    let waited = tokio::time::timeout(PATIENCE, async {
        loop {
            let (event, data) = client.next_event().await.expect("an event");
            if data["op_id"] != *op_id {
                continue;
            }
            match event.as_str() {
                "op_progress" => {
                    if let Some(stage) = data["stage"].as_str()
                        && stages.last().map(String::as_str) != Some(stage)
                    {
                        stages.push(stage.to_string());
                    }
                }
                "op_done" => return data["outcome"].clone(),
                _ => {}
            }
        }
    });
    let outcome = waited.await.expect("the operation never ended");
    (outcome, stages)
}

/// Where an operation stands, as the Overwatch's `op_status` says.
pub async fn op_status(client: &mut Client, op_id: &Value) -> Result<Value, Error> {
    client.call("op_status", json!({"op_id": op_id})).await
}

/// The Overwatch's snapshot, asked for now.
pub async fn snapshot(client: &mut Client) -> Value {
    client.call("snapshot", Value::Null).await.expect("snapshot")
}

/// A real WAL-mode SQLite world with two buildings, closed cleanly, as a clean exit leaves one.
pub fn plant_sound_world(root: &Path) {
    let world = root.join(r"ConanSandbox\Saved\game_0.db");
    let connection = rusqlite::Connection::open(&world).expect("create world");
    connection.pragma_update(None, "journal_mode", "wal").expect("wal mode");
    connection
        .execute_batch("CREATE TABLE buildings (id INTEGER PRIMARY KEY); INSERT INTO buildings VALUES (1), (2);")
        .expect("table");
    connection.close().expect("close cleanly");
}
