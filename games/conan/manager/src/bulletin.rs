//! The bulletin: the Overwatch's current snapshot, and the announcements that go with it. Each
//! change replaces the snapshot whole and raises its revision by one. Readers only ever see
//! the latest copy, so one that falls behind skips straight to the newest instead of
//! queueing old ones. Announcements (`op_done`) go to every client connected when they're
//! made; a client that falls `ANNOUNCEMENTS` behind loses the oldest, and still finds the
//! same outcome in the snapshot.

use tokio::sync::{broadcast, watch};

use crate::protocol::{Event, Snapshot};

/// Announcements held for a client that hasn't read them yet.
const ANNOUNCEMENTS: usize = 64;

pub struct Bulletin {
    sender: watch::Sender<Snapshot>,
    announcer: broadcast::Sender<Event>,
}

/// What a switchboard reads from the bulletin: the snapshot, and each client's own feed of
/// announcements.
pub struct Subscription {
    pub snapshots: watch::Receiver<Snapshot>,
    announcer: broadcast::Sender<Event>,
}

impl Subscription {
    /// A feed of the announcements made from now on.
    pub fn announcements(&self) -> broadcast::Receiver<Event> {
        self.announcer.subscribe()
    }
}

impl Clone for Subscription {
    fn clone(&self) -> Subscription {
        Subscription { snapshots: self.snapshots.clone(), announcer: self.announcer.clone() }
    }
}

impl Bulletin {
    /// Starts at revision 1, whatever `first` says.
    pub fn new(mut first: Snapshot) -> Bulletin {
        first.revision = 1;
        Bulletin { sender: watch::Sender::new(first), announcer: broadcast::Sender::new(ANNOUNCEMENTS) }
    }

    pub fn subscribe(&self) -> Subscription {
        Subscription { snapshots: self.sender.subscribe(), announcer: self.announcer.clone() }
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

    /// Tells every connected client. With no client connected nobody hears it, which loses
    /// nothing: the snapshot holds the same outcome.
    pub fn announce(&self, event: Event) {
        let _ = self.announcer.send(event);
    }
}
