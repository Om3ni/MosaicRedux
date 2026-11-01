//! The helm: a test's hand on a running manager. Connect to it, wait for the state a step
//! should reach, adopt the stage's server, and read the records the manager keeps in its
//! scratch `LOCALAPPDATA`. Shared by the tests that drive the real binary.
// Each test file includes this module and uses only part of it.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use mosaic_conan::install::Install;
use mosaic_core::conduit::client::Client;
use mosaic_core::conduit::{Error, Role};
use serde_json::{Value, json};

use crate::common::{Manager, data_root};
use crate::stage::Stage;

/// How long a test waits for the manager to see a change. Its own tick is one second.
pub const PATIENCE: Duration = Duration::from_secs(20);

pub async fn connect(manager: &Manager) -> (Client, Value) {
    let (client, welcome) = Client::connect(&manager.pipe, "test", Role::Operator).await.expect("connect");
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
    waited.await.expect("the manager never reached the expected state")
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

/// Starts a manager on the stage, adopts its Foreign server and waits for Running.
pub async fn adopted(stage: &Stage) -> (Manager, Client) {
    let manager = Manager::start_at(stage.root.clone());
    let (mut client, snapshot) = connect(&manager).await;
    let foreign = settle(&mut client, snapshot, state_is("foreign")).await;
    adopt(&mut client, &foreign).await.expect("adopt");
    (manager, client)
}

/// The install's data folder in a manager's scratch `LOCALAPPDATA`.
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
