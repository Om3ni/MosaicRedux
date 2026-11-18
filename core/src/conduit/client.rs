//! The client side of the conduit: connect to an Overwatch's pipe, say hello, then make calls
//! and receive events. Used by every game's GUI shell, its CLI and the Hub. It knows no game,
//! so it reads payloads as JSON (`AnyOverwatchMessage`).

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::io;
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader, ReadHalf, WriteHalf};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PIPE_BUSY};

use super::frame::{Frame, WriteError, read_frame, write_message};
use super::{
    AnyEvent, AnyOverwatchMessage, ClientMessage, Error, Hello, MAX_MESSAGE_BYTES, OverwatchMessage, PROTOCOL_VERSION,
    Request, Role, code,
};

/// What the Overwatch said in answer to `hello`.
#[derive(Debug, Clone, PartialEq)]
pub struct Welcome {
    pub overwatch_version: String,
    pub protocol_version: u32,
    pub snapshot: Value,
}

/// The event that carries the whole status. Only the latest one is worth keeping: a client
/// that missed earlier revisions resyncs from a revision gap (`gui-plumbing.md` §2).
pub const SNAPSHOT_EVENT: &str = "snapshot";
/// Events kept for `next_event` while calls are made without draining them. Beyond this the
/// caller is at fault, and the call fails with `event_backlog` rather than growing without
/// bound or dropping events silently.
pub const MAX_PENDING_EVENTS: usize = 256;
/// How often `open_pipe` tries again while every instance of the pipe is taken, and how long
/// it pauses between tries. A transport bound, like the Overwatch's handshake deadline: it
/// decides nothing about a server (`gui-plumbing.md`, amendment of 2026-10-25, typed payloads).
pub const PIPE_BUSY_ATTEMPTS: u32 = 100;
const PIPE_BUSY_PAUSE: Duration = Duration::from_millis(10);

/// Opens an Overwatch's pipe. "All pipe instances are busy" is transient: it happens while the
/// Overwatch hands an instance to a client that has just connected and creates the next
/// (`docs/evidence/manager-pipe-security.md` §7). So it's retried, as Tokio's named-pipe
/// documentation prescribes, up to `PIPE_BUSY_ATTEMPTS` times before `pipe_busy` is returned.
pub async fn open_pipe(pipe: &OsStr) -> Result<NamedPipeClient, Error> {
    let mut attempts = 0;
    loop {
        let error = match ClientOptions::new().open(pipe) {
            Ok(opened) => return Ok(opened),
            Err(error) => error,
        };
        let refused = match error.raw_os_error() {
            Some(os) if os == ERROR_PIPE_BUSY as i32 && attempts < PIPE_BUSY_ATTEMPTS => {
                attempts += 1;
                tokio::time::sleep(PIPE_BUSY_PAUSE).await;
                continue;
            }
            Some(os) if os == ERROR_PIPE_BUSY as i32 => {
                Error::new(code::PIPE_BUSY, "Every instance of the Overwatch's pipe stayed taken; try again")
                    .with("attempts", attempts)
            }
            Some(os) if os == ERROR_FILE_NOT_FOUND as i32 => {
                Error::new(code::OVERWATCH_NOT_RUNNING, "No Overwatch is running for this install")
            }
            _ => transport(&error),
        };
        return Err(refused.with("pipe", pipe.display()));
    }
}

pub struct Client {
    reader: BufReader<ReadHalf<NamedPipeClient>>,
    writer: WriteHalf<NamedPipeClient>,
    /// Events that arrived while a call was waiting for its response, in order, bounded by
    /// `admit`.
    events: VecDeque<(String, Value)>,
    next_id: u64,
}

impl Client {
    /// Connects and completes the handshake. Needs a Tokio runtime with I/O and time enabled.
    pub async fn connect(pipe: &OsStr, client: &str, role: Role) -> Result<(Client, Welcome), Error> {
        Client::greet(open_pipe(pipe).await?, client, role).await
    }

    /// Completes the handshake on a pipe `open_pipe` opened. An Overwatch that refuses at once
    /// (at its client limit, say) may close its end before the hello is written. The refusal
    /// it sent first is still read, so the caller learns why rather than seeing `transport`.
    pub async fn greet(pipe: NamedPipeClient, client: &str, role: Role) -> Result<(Client, Welcome), Error> {
        let (read, writer) = tokio::io::split(pipe);
        let mut connection = Client { reader: BufReader::new(read), writer, events: VecDeque::new(), next_id: 1 };
        let hello = ClientMessage::Hello(Hello { client: client.into(), role, protocol_version: PROTOCOL_VERSION });
        let sent = connection.send(&hello).await;
        let reply = match connection.receive().await {
            Ok(reply) => reply,
            // Nothing to read either: the failed send is the cause.
            Err(error) => return Err(sent.err().unwrap_or(error)),
        };
        match reply {
            OverwatchMessage::Refused { error } => Err(error),
            OverwatchMessage::Welcome { overwatch_version, protocol_version, snapshot } => {
                sent?;
                Ok((connection, Welcome { overwatch_version, protocol_version, snapshot }))
            }
            other => {
                sent?;
                Err(unexpected(&other))
            }
        }
    }

    /// Sends one request and waits for its response. Events that arrive meanwhile are kept
    /// for `next_event`: only the latest snapshot, every other kind in order, at most
    /// `MAX_PENDING_EVENTS`. The Overwatch's own refusal comes back as its typed error.
    pub async fn call(&mut self, method: &str, params: Value) -> Result<Value, Error> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&ClientMessage::Request(Request { id, method: method.into(), params })).await?;
        loop {
            match self.receive().await? {
                OverwatchMessage::Response { id: Some(answered), outcome } if answered == id => return outcome.into(),
                OverwatchMessage::Event(AnyEvent { event, data }) => admit(&mut self.events, event, data)?,
                OverwatchMessage::Refused { error } => return Err(error),
                other => return Err(unexpected(&other)),
            }
        }
    }

    /// Waits until there's an event to read: one kept from a call, or the first bytes of a
    /// message on the pipe. It consumes nothing, so it's cancel safe: a relay can race it
    /// against its own requests (`tokio::select!`), abandon it any number of times, and call
    /// `next_event` once it resolves. `next_event` itself isn't: abandoned mid-message, it would
    /// lose the bytes it had read. A closed pipe resolves it too, and `next_event` then says so.
    pub async fn arrival(&mut self) -> Result<(), Error> {
        if !self.events.is_empty() {
            return Ok(());
        }
        self.reader.fill_buf().await.map(|_| ()).map_err(|error| transport(&error))
    }

    /// The next event, in arrival order.
    pub async fn next_event(&mut self) -> Result<(String, Value), Error> {
        if let Some(event) = self.events.pop_front() {
            return Ok(event);
        }
        match self.receive().await? {
            OverwatchMessage::Event(AnyEvent { event, data }) => Ok((event, data)),
            OverwatchMessage::Refused { error } => Err(error),
            other => Err(unexpected(&other)),
        }
    }

    async fn send(&mut self, message: &ClientMessage) -> Result<(), Error> {
        write_message(&mut self.writer, message).await.map_err(|failure| match failure {
            WriteError::TooLarge { bytes } => {
                Error::new(code::MESSAGE_TOO_LARGE, "This client's message is over the size limit")
                    .with("bytes", bytes)
                    .with("limit", MAX_MESSAGE_BYTES)
            }
            WriteError::Encode(error) => {
                Error::new(code::INTERNAL, "This client couldn't encode its message").with("detail", error)
            }
            WriteError::Io(error) => transport(&error),
        })
    }

    async fn receive(&mut self) -> Result<AnyOverwatchMessage, Error> {
        match read_frame(&mut self.reader, MAX_MESSAGE_BYTES).await.map_err(|error| transport(&error))? {
            Frame::Line(line) => serde_json::from_slice(&line).map_err(|error| {
                Error::new(code::MALFORMED_MESSAGE, "The Overwatch sent a message this client can't read")
                    .with("detail", error)
            }),
            Frame::TooLarge => Err(Error::new(code::MESSAGE_TOO_LARGE, "The Overwatch sent an oversized message")
                .with("limit", MAX_MESSAGE_BYTES)),
            Frame::Closed => Err(Error::new(code::CONNECTION_CLOSED, "The Overwatch closed the connection")),
        }
    }
}

/// Queues an event that arrived mid-call. A snapshot replaces any snapshot already waiting,
/// since each carries the whole status; anything else is kept in order up to the bound.
fn admit(events: &mut VecDeque<(String, Value)>, event: String, data: Value) -> Result<(), Error> {
    if event == SNAPSHOT_EVENT {
        events.retain(|(kind, _)| kind != SNAPSHOT_EVENT);
    } else if events.len() >= MAX_PENDING_EVENTS {
        return Err(Error::new(code::EVENT_BACKLOG, "Events piled up unread during calls; reconnect for a fresh snapshot")
            .with("limit", MAX_PENDING_EVENTS)
            .with("event", event));
    }
    events.push_back((event, data));
    Ok(())
}

fn transport(error: &io::Error) -> Error {
    Error::new(code::TRANSPORT, format!("The pipe failed: {error}")).with_os_error(error)
}

fn unexpected(message: &AnyOverwatchMessage) -> Error {
    Error::new(code::MALFORMED_MESSAGE, "The Overwatch sent a message out of turn").with("message", format!("{message:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::io::AsyncWriteExt;
    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

    fn kinds(events: &VecDeque<(String, Value)>) -> Vec<&str> {
        events.iter().map(|(kind, _)| kind.as_str()).collect()
    }

    /// A pipe whose server has refused the client and closed its end, as an Overwatch at its
    /// client limit does, returned once a write to it fails: the close has taken effect
    /// (`docs/evidence/manager-pipe-security.md` §9).
    async fn refused_and_closed(label: &str) -> NamedPipeClient {
        let name = format!(r"\\.\pipe\MosaicTest{label}{}", std::process::id());
        let mut server: NamedPipeServer = ServerOptions::new().create(&name).expect("server");
        let mut opened = open_pipe(OsStr::new(&name)).await.expect("open");
        server.connect().await.expect("accept");
        let refusal: AnyOverwatchMessage = OverwatchMessage::Refused { error: Error::new(code::OVERWATCH_BUSY, "busy") };
        write_message(&mut server, &refusal).await.expect("refuse");
        drop(server);
        for _ in 0..1_000 {
            if opened.write_all(b"\n").await.is_err() {
                return opened;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        panic!("writes kept succeeding after the server closed");
    }

    #[tokio::test]
    async fn a_closed_server_s_last_message_is_still_readable_after_writes_fail() {
        let frame = read_frame(&mut BufReader::new(refused_and_closed("ClosedOrder").await), MAX_MESSAGE_BYTES).await;
        assert!(matches!(frame, Ok(Frame::Line(line)) if line.starts_with(br#"{"type":"refused""#)), "the refusal survives");
    }

    #[tokio::test]
    async fn waiting_for_an_arrival_consumes_nothing_however_often_it_is_abandoned() {
        let name = format!(r"\\.\pipe\MosaicTestArrival{}", std::process::id());
        let mut server: NamedPipeServer = ServerOptions::new().create(&name).expect("server");
        let opened = open_pipe(OsStr::new(&name)).await.expect("open");
        server.connect().await.expect("accept");
        let welcome: AnyOverwatchMessage =
            OverwatchMessage::Welcome { overwatch_version: "2.0.0".into(), protocol_version: PROTOCOL_VERSION, snapshot: json!({"revision": 1}) };
        write_message(&mut server, &welcome).await.expect("welcome");
        let (mut client, _) = Client::greet(opened, "test", Role::Observer).await.expect("greet");
        for _ in 0..5 {
            let waited = tokio::time::timeout(Duration::from_millis(5), client.arrival()).await;
            assert!(waited.is_err(), "nothing has arrived yet, so the wait is abandoned");
        }
        // An event several times the reader's buffer, sent in pieces, with waits abandoned
        // between them: it must still come out whole.
        let note = "x".repeat(40_000);
        let event: AnyOverwatchMessage = OverwatchMessage::Event(AnyEvent { event: "op_progress".into(), data: json!({"note": note}) });
        let mut line = serde_json::to_vec(&event).expect("json");
        line.push(b'\n');
        for piece in line.chunks(9_000) {
            server.write_all(piece).await.expect("a piece");
            server.flush().await.expect("flush");
            let _ = tokio::time::timeout(Duration::from_millis(2), client.arrival()).await;
        }
        let (kind, data) = client.next_event().await.expect("the event");
        assert_eq!((kind.as_str(), data["note"].as_str().map(str::len)), ("op_progress", Some(40_000)));
    }

    #[tokio::test]
    async fn a_refusal_sent_before_the_hello_arrives_is_reported_not_a_transport_error() {
        let refused = Client::greet(refused_and_closed("EarlyRefusal").await, "test", Role::Operator).await;
        assert_eq!(refused.err().map(|error| error.code), Some(code::OVERWATCH_BUSY.to_string()));
    }

    #[test]
    fn only_the_latest_snapshot_is_kept_and_other_events_stay_in_order() {
        let mut events = VecDeque::new();
        admit(&mut events, "snapshot".into(), json!({"revision": 1})).expect("first");
        admit(&mut events, "op_progress".into(), json!({"op_id": 1})).expect("progress");
        admit(&mut events, "snapshot".into(), json!({"revision": 2})).expect("second");
        admit(&mut events, "snapshot".into(), json!({"revision": 3})).expect("third");
        assert_eq!(kinds(&events), ["op_progress", "snapshot"]);
        assert_eq!(events.back().expect("snapshot").1["revision"], json!(3));
    }

    #[test]
    fn the_queue_is_bounded_and_overflow_is_a_typed_error() {
        let mut events = VecDeque::new();
        for n in 0..MAX_PENDING_EVENTS {
            admit(&mut events, "op_progress".into(), json!(n)).expect("within the bound");
        }
        let overflow = admit(&mut events, "op_progress".into(), json!(-1)).expect_err("over the bound");
        assert_eq!(overflow.code, code::EVENT_BACKLOG);
        assert_eq!(events.len(), MAX_PENDING_EVENTS, "nothing was dropped silently");
    }

    #[test]
    fn a_full_queue_still_takes_one_snapshot_because_it_replaces_its_predecessor() {
        let mut events = VecDeque::new();
        for n in 0..MAX_PENDING_EVENTS {
            admit(&mut events, "op_progress".into(), json!(n)).expect("within the bound");
        }
        admit(&mut events, "snapshot".into(), json!({"revision": 9})).expect("first snapshot");
        admit(&mut events, "snapshot".into(), json!({"revision": 10})).expect("replaces the first");
        assert_eq!(events.iter().filter(|(kind, _)| kind == "snapshot").count(), 1);
        assert_eq!(events.len(), MAX_PENDING_EVENTS + 1);
    }
}
