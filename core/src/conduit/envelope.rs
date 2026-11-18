//! The envelope every message travels in, one JSON object per line. It's game-neutral: a
//! game's Overwatch supplies its snapshot and event types as `S` and `E`, and declares its
//! methods with `conduit::method` (`docs/design/gui-plumbing.md`, amendment of 2026-10-25,
//! typed payloads). A payload the envelope can't know is `unknown` in TypeScript, so a
//! client must take its type from the game's generated bindings.

use std::collections::BTreeMap;
use std::{fmt, io};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The protocol version this build speaks. A client and an Overwatch that disagree stop at the
/// handshake with `unsupported_protocol_version`. Version 2 (2026-11-18) renamed the
/// role on the wire: `overwatch_version`, the snapshot's `overwatch`, and the `overwatch_*` and
/// `watchkeeper_unavailable` codes.
pub const PROTOCOL_VERSION: u32 = 2;

/// The largest message either side accepts, not counting its newline.
pub const MAX_MESSAGE_BYTES: usize = 64 * 1024;

/// Declared by the client in its hello, and taken at its word. The trust boundary is the
/// Windows user: the pipe admits only the current user's processes
/// (`docs/evidence/manager-pipe-security.md` §4), and any of them could already close the
/// server or edit its world directly, so a credential would add a step and no boundary.
/// `Observer` is a restraint the Overwatch enforces so a Hub defect can never command
/// (`gui-plumbing.md`, amendment of 2026-10-25). Remote access adds authentication at its
/// own adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "core/bindings/")]
pub enum Role {
    /// May send commands: a game's GUI, the CLI.
    Operator,
    /// Status only: the Hub. The Overwatch refuses its commands.
    Observer,
}

/// Client → Overwatch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "core/bindings/")]
pub enum ClientMessage {
    /// The first message on every connection.
    Hello(Hello),
    Request(Request),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "core/bindings/")]
pub struct Hello {
    pub client: String,
    pub role: Role,
    pub protocol_version: u32,
}

/// One call. `params` are the method's own (`Method`); omitted means null.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "core/bindings/")]
pub struct Request {
    pub id: u64,
    pub method: String,
    #[serde(default)]
    #[ts(type = "unknown", optional = nullable)]
    pub params: Value,
}

/// Overwatch → client. `S` is the Overwatch's snapshot and `E` its events, which serialize as
/// `{"event": …, "data": …}`. A client that doesn't know the game reads both as plain JSON
/// (`AnyOverwatchMessage` in Rust).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "core/bindings/")]
pub enum OverwatchMessage<S, E> {
    /// The answer to `hello`, with the full current snapshot.
    Welcome { overwatch_version: String, protocol_version: u32, snapshot: S },
    /// The answer to one request. `id` is null only when the request was too malformed to
    /// carry one.
    Response {
        id: Option<u64>,
        #[serde(flatten)]
        outcome: Outcome,
    },
    /// Something the client didn't ask for, such as a new snapshot.
    Event(E),
    /// The Overwatch is ending this connection, and why.
    Refused { error: Error },
}

/// An Overwatch message read without knowing the game.
pub type AnyOverwatchMessage = OverwatchMessage<Value, AnyEvent>;

/// An event read without knowing the game: its kind and its data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnyEvent {
    pub event: String,
    pub data: Value,
}

/// `{"ok": …}` or `{"err": …}`. The result's type is the method's (`Method`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "core/bindings/")]
pub enum Outcome {
    Ok(#[ts(type = "unknown")] Value),
    Err(Error),
}

impl From<Result<Value, Error>> for Outcome {
    fn from(result: Result<Value, Error>) -> Self {
        match result {
            Ok(value) => Outcome::Ok(value),
            Err(error) => Outcome::Err(error),
        }
    }
}

impl From<Outcome> for Result<Value, Error> {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Ok(value) => Ok(value),
            Outcome::Err(error) => Err(error),
        }
    }
}

/// A typed error on the wire (`CLAUDE.md` §6.6): a stable code, its parameters, and the
/// Overwatch's wording for people. Clients branch on `code` only. TypeScript calls it
/// `ConduitError` so it never shadows the language's own `Error`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "core/bindings/", rename = "ConduitError")]
pub struct Error {
    pub code: String,
    #[serde(default)]
    pub params: BTreeMap<String, String>,
    pub message: String,
}

impl Error {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Error { code: code.into(), params: BTreeMap::new(), message: message.into() }
    }

    pub fn with(mut self, key: &str, value: impl fmt::Display) -> Self {
        self.params.insert(key.into(), value.to_string());
        self
    }

    /// Adds the Windows error number behind an I/O failure, when it carries one.
    pub fn with_os_error(self, error: &io::Error) -> Self {
        match error.raw_os_error() {
            Some(os_error) => self.with("os_error", os_error),
            None => self,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

/// The codes the conduit itself produces. Each game's Overwatch adds its own.
pub mod code {
    /// A line that isn't a valid message.
    pub const MALFORMED_MESSAGE: &str = "malformed_message";
    /// A line longer than `MAX_MESSAGE_BYTES`. The connection is closed: framing is lost.
    pub const MESSAGE_TOO_LARGE: &str = "message_too_large";
    /// Anything other than `hello` as a connection's first message.
    pub const HANDSHAKE_REQUIRED: &str = "handshake_required";
    /// A connection that held a client slot without completing `hello` within the Overwatch's
    /// handshake deadline. The connection is closed so the slot goes back to clients that do.
    pub const HANDSHAKE_TIMED_OUT: &str = "handshake_timed_out";
    pub const UNSUPPORTED_PROTOCOL_VERSION: &str = "unsupported_protocol_version";
    /// An observer sent a request that isn't on the Overwatch's list of queries.
    pub const OBSERVER_CANNOT_COMMAND: &str = "observer_cannot_command";
    pub const UNKNOWN_METHOD: &str = "unknown_method";
    pub const INVALID_PARAMS: &str = "invalid_params";
    /// No Overwatch's pipe exists under that name.
    pub const OVERWATCH_NOT_RUNNING: &str = "overwatch_not_running";
    /// The Overwatch is at its connection limit, and said so.
    pub const OVERWATCH_BUSY: &str = "overwatch_busy";
    /// Every instance of the pipe stayed taken through the client's bounded retry
    /// (`client::open_pipe`). Transient: try again.
    pub const PIPE_BUSY: &str = "pipe_busy";
    /// The other side closed the connection.
    pub const CONNECTION_CLOSED: &str = "connection_closed";
    /// Reading or writing the pipe failed.
    pub const TRANSPORT: &str = "transport";
    /// The client's own fault: it made calls without draining events until its bounded queue
    /// filled. Events are missing, so the connection is no longer a true picture; drop it and
    /// reconnect for a fresh snapshot.
    pub const EVENT_BACKLOG: &str = "event_backlog";
    /// The Overwatch failed to produce its own reply, such as one over the size limit: a
    /// defect, reported rather than hidden.
    pub const INTERNAL: &str = "internal";
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn messages_have_the_documented_shapes() {
        let hello = ClientMessage::Hello(Hello { client: "cli".into(), role: Role::Observer, protocol_version: 1 });
        assert_eq!(
            serde_json::to_value(&hello).expect("hello"),
            json!({"type": "hello", "client": "cli", "role": "observer", "protocol_version": 1})
        );
        let ok: AnyOverwatchMessage = OverwatchMessage::Response { id: Some(7), outcome: Outcome::Ok(json!({"x": 1})) };
        assert_eq!(serde_json::to_value(&ok).expect("ok"), json!({"type": "response", "id": 7, "ok": {"x": 1}}));
        let err: AnyOverwatchMessage = OverwatchMessage::Response {
            id: None,
            outcome: Outcome::Err(Error::new(code::MALFORMED_MESSAGE, "bad").with("line", 1)),
        };
        assert_eq!(
            serde_json::to_value(&err).expect("err"),
            json!({"type": "response", "id": null, "err": {"code": "malformed_message", "params": {"line": "1"}, "message": "bad"}})
        );
        let event: AnyOverwatchMessage = OverwatchMessage::Event(AnyEvent { event: "snapshot".into(), data: json!({"r": 1}) });
        assert_eq!(serde_json::to_value(&event).expect("event"), json!({"type": "event", "event": "snapshot", "data": {"r": 1}}));
    }

    #[test]
    fn overwatch_messages_round_trip() {
        let messages: [AnyOverwatchMessage; 5] = [
            OverwatchMessage::Welcome { overwatch_version: "2.0.0".into(), protocol_version: 1, snapshot: json!({"r": 1}) },
            OverwatchMessage::Response { id: Some(1), outcome: Outcome::Ok(json!(null)) },
            OverwatchMessage::Response { id: Some(2), outcome: Outcome::Err(Error::new(code::UNKNOWN_METHOD, "no")) },
            OverwatchMessage::Event(AnyEvent { event: "notice".into(), data: json!("x") }),
            OverwatchMessage::Refused { error: Error::new(code::HANDSHAKE_REQUIRED, "hello first") },
        ];
        for message in messages {
            let text = serde_json::to_string(&message).expect("serialize");
            assert_eq!(serde_json::from_str::<AnyOverwatchMessage>(&text).expect("parse"), message);
        }
    }

    #[test]
    fn client_messages_reject_unknown_fields_and_types() {
        for text in [
            r#"{"type":"hello","client":"x","role":"operator","protocol_version":1,"admin":true}"#,
            r#"{"type":"request","id":1,"method":"m","sudo":1}"#,
            r#"{"type":"welcome"}"#,
            r#"{"type":"hello","client":"x","role":"god","protocol_version":1}"#,
        ] {
            assert!(serde_json::from_str::<ClientMessage>(text).is_err(), "{text}");
        }
        let hello: ClientMessage =
            serde_json::from_str(r#"{"type":"hello","client":"x","role":"operator","protocol_version":1}"#).expect("hello");
        assert_eq!(hello, ClientMessage::Hello(Hello { client: "x".into(), role: Role::Operator, protocol_version: 1 }));
        let request: ClientMessage = serde_json::from_str(r#"{"type":"request","id":3,"method":"snapshot"}"#).expect("request");
        assert_eq!(request, ClientMessage::Request(Request { id: 3, method: "snapshot".into(), params: Value::Null }));
    }
}
