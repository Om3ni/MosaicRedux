//! The bulletin: the manager's current snapshot. Each change replaces it whole and raises its
//! revision by one. Readers only ever see the latest copy, so one that falls behind skips
//! straight to the newest instead of queueing old ones.

use tokio::sync::watch;

use crate::protocol::Snapshot;

pub struct Bulletin {
    sender: watch::Sender<Snapshot>,
}

impl Bulletin {
    /// Starts at revision 1, whatever `first` says.
    pub fn new(mut first: Snapshot) -> Bulletin {
        first.revision = 1;
        Bulletin { sender: watch::Sender::new(first) }
    }

    pub fn subscribe(&self) -> watch::Receiver<Snapshot> {
        self.sender.subscribe()
    }

    /// Applies a change and, if it changed anything, publishes the result with the next
    /// revision. An observation that finds nothing new sends nothing.
    pub fn revise(&self, change: impl FnOnce(&mut Snapshot)) {
        self.sender.send_if_modified(|snapshot| {
            let before = snapshot.clone();
            change(snapshot);
            if *snapshot == before {
                return false;
            }
            snapshot.revision = before.revision + 1;
            true
        });
    }
}
