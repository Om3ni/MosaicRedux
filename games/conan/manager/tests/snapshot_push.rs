#![cfg(test)]
//! Snapshots pushed through the real switchboard: every client gets each new revision, and
//! a client that stops reading delays only itself, then skips to the latest snapshot.

mod common;

use std::ffi::OsString;

use common::{remove_install, scratch_install, scratch_memoir};
use mosaic_conan::bulletin::Bulletin;
use mosaic_conan::overwatch::Orders;
use mosaic_conan::protocol::Snapshot;
use mosaic_conan::switchboard::Switchboard;
use mosaic_core::conduit::Role;
use mosaic_core::conduit::client::Client;
use serde_json::{Value, json};

const PUBLISHES: u64 = 5_000;

async fn read_until(client: &mut Client, revision: u64) -> Vec<u64> {
    let mut seen = Vec::new();
    loop {
        let (event, data) = client.next_event().await.expect("event");
        assert_eq!(event, "snapshot");
        let current = data["revision"].as_u64().expect("revision");
        seen.push(current);
        if current == revision {
            return seen;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn every_client_reaches_the_latest_revision_and_a_slow_one_holds_up_no_one() {
    let pipe: OsString = format!(r"\\.\pipe\MosaicTestPush{}", std::process::id()).into();
    let install = scratch_install("push");
    let switchboard = Switchboard::open(&pipe, scratch_memoir(&install)).expect("switchboard");
    // Revision 0 proves the bulletin numbers from 1 whatever it's given.
    let bulletin = Bulletin::new(Snapshot { revision: 0, ..Snapshot::opening("test".into()) });
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let serving = tokio::spawn(switchboard.run(bulletin.subscribe(), Orders::unheard(), async move {
        let _ = stopped.await;
    }));

    let (mut slow, slow_welcome) = Client::connect(&pipe, "slow", Role::Observer).await.expect("slow client");
    let (mut fast, _) = Client::connect(&pipe, "fast", Role::Observer).await.expect("fast client");
    assert_eq!(slow_welcome.snapshot["revision"], json!(1), "the bulletin starts at revision 1");

    // The slow client reads nothing while thousands of snapshots go out.
    for n in 0..PUBLISHES {
        bulletin.revise(|snapshot| snapshot.reason = Some(n.to_string()));
    }
    let latest = PUBLISHES + 1;
    let fast_saw = read_until(&mut fast, latest).await;
    assert!(fast_saw.windows(2).all(|pair| pair[0] < pair[1]), "revisions only ever grow");

    // Then it reads, and arrives at the same latest snapshot, still connected.
    let slow_saw = read_until(&mut slow, latest).await;
    assert!(slow_saw.len() < PUBLISHES as usize, "a reader that fell behind skips old revisions");
    assert_eq!(slow.call("snapshot", Value::Null).await.expect("still connected")["revision"], json!(latest));

    let _ = stop.send(());
    serving.await.expect("switchboard task").expect("switchboard");
    remove_install(&install);
}
