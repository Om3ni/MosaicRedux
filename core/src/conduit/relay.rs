//! What a GUI's shell relays to its window (`gui-plumbing.md` §4): an Overwatch's welcome, its
//! events, and the loss of the connection, each about one install. The shell writes these and
//! the window's client (`ui/src/client.ts`) reads them, so they're defined once, here, and the
//! window's type is generated from this one. Game-neutral: a snapshot and an event's data pass
//! through as the Overwatch sent them.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Error;

/// One thing the window hears, in order. After a loss, a new welcome starts again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export, export_to = "core/bindings/")]
pub enum Delivery {
    /// Connected: the Overwatch's version and its whole status.
    Welcome {
        overwatch_version: String,
        #[ts(type = "unknown")]
        snapshot: Value,
    },
    /// An event the Overwatch sent, snapshots included.
    Event {
        event: String,
        #[ts(type = "unknown")]
        data: Value,
    },
    /// The Overwatch can't be reached: why, as a typed error. Its last status is no longer true.
    Lost { error: Error },
}

/// A delivery with the install it's about, as the shell emits it, so a delivery from a watch
/// the window has left is told apart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "core/bindings/")]
pub struct Parcel {
    /// The install's id, as its game's Overwatch names it: which Overwatch this came from.
    pub install: String,
    pub delivery: Delivery,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn deliveries_have_the_shape_the_window_reads() {
        let welcome = Parcel { install: "abc".into(), delivery: Delivery::Welcome { overwatch_version: "2.0.0".into(), snapshot: json!({"revision": 1}) } };
        assert_eq!(
            serde_json::to_value(&welcome).expect("json"),
            json!({"install": "abc", "delivery": {"kind": "welcome", "overwatch_version": "2.0.0", "snapshot": {"revision": 1}}})
        );
        let event = Delivery::Event { event: "snapshot".into(), data: json!({"revision": 2}) };
        assert_eq!(serde_json::to_value(&event).expect("json"), json!({"kind": "event", "event": "snapshot", "data": {"revision": 2}}));
        let lost = serde_json::to_value(Delivery::Lost { error: Error::new("transport", "gone") }).expect("json");
        assert_eq!((lost["kind"].clone(), lost["error"]["code"].clone()), (json!("lost"), json!("transport")));
    }
}
