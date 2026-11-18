//! The switchboard: the Overwatch's end of the conduit. It answers on the install's pipe,
//! greets each client, routes its requests to `protocol::answer`, and sends every client
//! each new snapshot and each announcement (`op_done`). Everything is bounded: a capped number of clients and a capped message
//! size. A client that stops reading delays only itself, and catches up to the latest
//! snapshot when it reads again. What it does and refuses goes in the memoir.

use std::ffi::{OsStr, OsString};
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use mosaic_core::conduit::frame::{Frame, WriteError, read_frame, write_message};
use mosaic_core::conduit::{
    ClientMessage, Error as WireError, Hello, MAX_MESSAGE_BYTES, OverwatchMessage, Outcome, PROTOCOL_VERSION, Request,
    Role, code,
};
use serde_json::Value;
use tokio::io::{AsyncWrite, BufReader, WriteHalf};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::sync::{Semaphore, mpsc, watch};

use crate::bulletin::Subscription;
use crate::error::{Code, Error, Result};
use crate::memoir::Memoir;
use crate::os::security::OnlyCurrentUser;
use crate::watchkeeper::Orders;
use crate::protocol::{self, Event, Message, Snapshot};

/// Clients served at once. One more is refused as `overwatch_busy`.
pub const MAX_CLIENTS: usize = 16;
/// Replies waiting for a slow client before its own requests stop being read.
const REPLY_QUEUE: usize = 32;
/// How long a connection may hold a client slot without completing `hello`. It decides
/// nothing about the server: it bounds a transport resource (`CLAUDE.md` §7), so sixteen
/// silent connections can't keep every real client out as `overwatch_busy`. A client sends
/// hello the moment the pipe opens; a local pipe never needs seconds for that.
pub const HANDSHAKE_DEADLINE: Duration = Duration::from_secs(5);

pub struct Switchboard {
    pipe_name: OsString,
    security: OnlyCurrentUser,
    memoir: Memoir,
    /// The instance whose connection is being awaited. The first one is created by `open`,
    /// so the name is proven ours before the Overwatch says it's serving.
    listening: NamedPipeServer,
    /// A second instance, already listening, so a client arriving while `listening` is being
    /// handed over still finds one free instead of "all instances busy".
    spare: NamedPipeServer,
}

impl Switchboard {
    /// Creates the pipe's first instance: local clients only, the current user only, and it
    /// must be the first instance of that name. A name another process already holds is
    /// refused rather than shared. Needs a Tokio runtime.
    pub fn open(pipe_name: &OsStr, memoir: Memoir) -> Result<Switchboard> {
        let mut security = OnlyCurrentUser::new()?;
        let listening = create_instance(pipe_name, &mut security, true)?;
        let spare = create_instance(pipe_name, &mut security, false)?;
        memoir.note(format!("switchboard: listening on {}", pipe_name.display()));
        Ok(Switchboard { pipe_name: pipe_name.to_owned(), security, memoir, listening, spare })
    }

    /// Serves until `shutdown` completes. Each connection runs on its own task. Two instances
    /// are always listening, so the pipe's name never lapses for another process to take,
    /// and a client arriving mid-handover isn't turned away.
    /// A client beyond `MAX_CLIENTS` is accepted only to be refused as `overwatch_busy`.
    pub async fn run(
        mut self,
        bulletin: Subscription,
        orders: Orders,
        shutdown: impl Future<Output = ()>,
    ) -> Result<()> {
        let slots = Arc::new(Semaphore::new(MAX_CLIENTS));
        tokio::pin!(shutdown);
        loop {
            let connected = tokio::select! {
                connected = self.listening.connect() => connected,
                () = &mut shutdown => return Ok(()),
            };
            let spare = create_instance(&self.pipe_name, &mut self.security, false)?;
            let next = std::mem::replace(&mut self.spare, spare);
            let instance = std::mem::replace(&mut self.listening, next);
            if let Err(error) = connected {
                // A client that vanished while connecting costs only itself.
                self.memoir.note(format!("switchboard: a client failed to connect: {error}"));
                continue;
            }
            let memoir = self.memoir.clone();
            let Ok(slot) = slots.clone().try_acquire_owned() else {
                tokio::spawn(async move { turn_away(instance, &memoir).await });
                continue;
            };
            let (bulletin, orders) = (bulletin.clone(), orders.clone());
            tokio::spawn(async move {
                converse(instance, bulletin, orders, memoir).await;
                drop(slot);
            });
        }
    }
}

/// Refuses a client because every slot is taken.
async fn turn_away(pipe: NamedPipeServer, memoir: &Memoir) {
    let (_, mut write) = tokio::io::split(pipe);
    let busy = WireError::new(code::OVERWATCH_BUSY, "The Overwatch is at its connection limit").with("limit", MAX_CLIENTS);
    send_refusal(&mut write, busy, memoir).await;
}

/// The most instances Windows allows one pipe; refused clients hold one only briefly.
const MAX_INSTANCES: usize = 254;

fn create_instance(pipe_name: &OsStr, security: &mut OnlyCurrentUser, first: bool) -> Result<NamedPipeServer> {
    let mut options = ServerOptions::new();
    options.first_pipe_instance(first).reject_remote_clients(true).max_instances(MAX_INSTANCES);
    // SAFETY: the attributes point at a SECURITY_ATTRIBUTES owned by `security`, alive for
    // the call.
    unsafe { options.create_with_security_attributes_raw(pipe_name, security.as_attributes()) }.map_err(|error| {
        Error::new(Code::PipeUnavailable, format!("Can't create the Overwatch's pipe: {error}"))
            .with("pipe", pipe_name.display())
            .with("first_instance", first)
            .with_os_error(&error)
    })
}

/// One client, from its hello to its disconnect.
async fn converse(pipe: NamedPipeServer, subscription: Subscription, orders: Orders, memoir: Memoir) {
    let (read, mut write) = tokio::io::split(pipe);
    let mut reader = BufReader::new(read);
    // Before the hello, so nothing announced once the client could have asked is missed.
    let announcements = subscription.announcements();
    let mut bulletin = subscription.snapshots;
    let Some((client, role)) = greet(&mut reader, &mut write, &mut bulletin, &memoir).await else {
        return;
    };
    memoir.note(format!("switchboard: {client:?} connected as {role:?}"));
    let (replies, queue) = mpsc::channel(REPLY_QUEUE);
    let delivery = tokio::spawn(deliver(write, queue, bulletin.clone(), announcements, memoir.clone()));
    loop {
        let reply = match read_frame(&mut reader, MAX_MESSAGE_BYTES).await {
            Ok(Frame::Line(line)) => {
                // A copy, so no borrow of the bulletin is held while waiting on the client.
                let snapshot = bulletin.borrow().clone();
                respond(role, &line, &snapshot, &orders).await
            }
            Ok(Frame::TooLarge) => refusal(too_large()),
            Ok(Frame::Closed) | Err(_) => break,
        };
        let ends = matches!(reply, OverwatchMessage::Refused { .. });
        if replies.send(reply).await.is_err() || ends {
            break;
        }
    }
    drop(replies);
    // The delivery task ends once it has written everything queued, or the client is gone.
    if let Err(error) = delivery.await {
        memoir.note(format!("switchboard: delivery to {client:?} failed: {error}"));
    }
    memoir.note(format!("switchboard: {client:?} disconnected"));
}

/// Reads the hello, within `HANDSHAKE_DEADLINE`, and answers it. None ends the connection,
/// after a refusal if one is due.
async fn greet<R, W>(
    reader: &mut R,
    write: &mut W,
    bulletin: &mut watch::Receiver<Snapshot>,
    memoir: &Memoir,
) -> Option<(String, Role)>
where
    R: tokio::io::AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let hello = match tokio::time::timeout(HANDSHAKE_DEADLINE, read_frame(reader, MAX_MESSAGE_BYTES)).await {
        Ok(Ok(Frame::Line(line))) => serde_json::from_slice::<ClientMessage>(&line).ok(),
        Ok(Ok(Frame::TooLarge)) => {
            send_refusal(write, too_large(), memoir).await;
            return None;
        }
        Ok(Ok(Frame::Closed) | Err(_)) => return None,
        Err(_elapsed) => {
            let late = WireError::new(code::HANDSHAKE_TIMED_OUT, "No hello arrived in time; closing the connection")
                .with("deadline_ms", HANDSHAKE_DEADLINE.as_millis());
            send_refusal(write, late, memoir).await;
            return None;
        }
    };
    match hello {
        Some(ClientMessage::Hello(Hello { client, role, protocol_version })) if protocol_version == PROTOCOL_VERSION => {
            let welcome = OverwatchMessage::Welcome {
                overwatch_version: protocol::OVERWATCH_VERSION.into(),
                protocol_version: PROTOCOL_VERSION,
                snapshot: bulletin.borrow_and_update().clone(),
            };
            send(write, &welcome, memoir).await.then_some((client, role))
        }
        Some(ClientMessage::Hello(Hello { protocol_version, .. })) => {
            let unsupported =
                WireError::new(code::UNSUPPORTED_PROTOCOL_VERSION, "This Overwatch speaks a different protocol version")
                    .with("requested", protocol_version)
                    .with("supported", PROTOCOL_VERSION);
            send_refusal(write, unsupported, memoir).await;
            None
        }
        _ => {
            let required = WireError::new(code::HANDSHAKE_REQUIRED, "The first message must be a valid hello");
            send_refusal(write, required, memoir).await;
            None
        }
    }
}

/// Writes queued replies, each new snapshot and each announcement, in order, until the queue
/// closes or the client goes. A refusal is the last thing written.
async fn deliver(
    mut write: WriteHalf<NamedPipeServer>,
    mut queue: mpsc::Receiver<Message>,
    mut bulletin: watch::Receiver<Snapshot>,
    mut announcements: broadcast::Receiver<Event>,
    memoir: Memoir,
) {
    loop {
        let message = tokio::select! {
            reply = queue.recv() => match reply {
                Some(reply) => reply,
                None => return,
            },
            changed = bulletin.changed() => {
                if changed.is_err() {
                    return; // The Overwatch is shutting down.
                }
                OverwatchMessage::Event(Event::Snapshot(Box::new(bulletin.borrow_and_update().clone())))
            }
            announced = announcements.recv() => match announced {
                Ok(event) => OverwatchMessage::Event(event),
                // The client fell behind and lost the oldest; the snapshot still holds each
                // outcome (`bulletin`), so it's said and the delivery goes on.
                Err(RecvError::Lagged(lost)) => {
                    memoir.note(format!("switchboard: a slow client missed {lost} announcements"));
                    continue;
                }
                Err(RecvError::Closed) => return,
            }
        };
        let ends = matches!(message, OverwatchMessage::Refused { .. });
        if !send(&mut write, &message, &memoir).await || ends {
            return;
        }
    }
}

/// The reply to one line from a greeted client: parsing and routing only.
pub async fn respond(role: Role, line: &[u8], snapshot: &Snapshot, orders: &Orders) -> Message {
    match serde_json::from_slice::<ClientMessage>(line) {
        Ok(ClientMessage::Request(Request { id, method, params })) => OverwatchMessage::Response {
            id: Some(id),
            outcome: protocol::answer(role, &method, params, snapshot, orders).await.into(),
        },
        Ok(ClientMessage::Hello(_)) => OverwatchMessage::Response {
            id: None,
            outcome: Outcome::Err(WireError::new(code::MALFORMED_MESSAGE, "This connection has already said hello")),
        },
        Err(error) => OverwatchMessage::Response {
            id: id_of(line),
            outcome: Outcome::Err(
                WireError::new(code::MALFORMED_MESSAGE, "That isn't a valid message").with("detail", error),
            ),
        },
    }
}

/// The id of a request too malformed to parse, if it carries a readable one.
fn id_of(line: &[u8]) -> Option<u64> {
    serde_json::from_slice::<Value>(line).ok()?.get("id")?.as_u64()
}

fn too_large() -> WireError {
    WireError::new(code::MESSAGE_TOO_LARGE, "A message was larger than the limit; closing the connection")
        .with("limit", MAX_MESSAGE_BYTES)
}

fn refusal(error: WireError) -> Message {
    OverwatchMessage::Refused { error }
}

/// Best effort by nature: the connection is ending either way.
async fn send_refusal<W: AsyncWrite + Unpin>(write: &mut W, error: WireError, memoir: &Memoir) {
    memoir.note(format!("switchboard: refusing a client: {}", error.code));
    send(write, &refusal(error), memoir).await;
}

/// Writes one message; false when it couldn't be, which ends the connection, and the cause is
/// noted. A message this Overwatch couldn't frame (too large, or not encodable) is its own
/// defect, never passed off as a disconnect: nothing was written, so the client is told with
/// an `internal` refusal before the connection closes.
async fn send<W: AsyncWrite + Unpin>(write: &mut W, message: &Message, memoir: &Memoir) -> bool {
    let defect = match write_message(write, message).await {
        Ok(()) => return true,
        Err(WriteError::Io(error)) => {
            memoir.note(format!("switchboard: a message couldn't be delivered, so the connection ends: {error}"));
            return false;
        }
        Err(WriteError::TooLarge { bytes }) => {
            WireError::new(code::INTERNAL, "The Overwatch produced a message over the size limit; closing the connection")
                .with("bytes", bytes)
                .with("limit", MAX_MESSAGE_BYTES)
        }
        Err(WriteError::Encode(error)) => {
            WireError::new(code::INTERNAL, "The Overwatch couldn't encode a message; closing the connection")
                .with("detail", error)
        }
    };
    memoir.note(format!("switchboard: refusing a client after this Overwatch's own defect: {defect}"));
    if let Err(failure) = write_message(write, &refusal(defect)).await {
        memoir.note(format!("switchboard: the refusal couldn't be delivered: {failure}"));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use mosaic_core::conduit::AnyOverwatchMessage;

    fn snapshot() -> Snapshot {
        // A fixed `since`, so two snapshots built a moment apart are equal.
        Snapshot { since: "2026-10-25T00:00:00.0000000Z".into(), ..Snapshot::opening(r"C:\Conan".into()) }
    }

    async fn reply(role: Role, line: &[u8]) -> Message {
        respond(role, line, &snapshot(), &Orders::unheard()).await
    }

    fn error_of(message: Message) -> (Option<u64>, String) {
        match message {
            OverwatchMessage::Response { id, outcome: Outcome::Err(error) } => (id, error.code),
            other => panic!("expected an error response, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_request_is_answered_with_its_id() {
        assert_eq!(
            reply(Role::Observer, br#"{"type":"request","id":9,"method":"snapshot"}"#).await,
            OverwatchMessage::Response { id: Some(9), outcome: Outcome::Ok(serde_json::to_value(snapshot()).expect("json")) }
        );
    }

    #[tokio::test]
    async fn malformed_lines_are_typed_errors_keeping_any_readable_id() {
        assert_eq!(error_of(reply(Role::Operator, b"not json").await), (None, code::MALFORMED_MESSAGE.into()));
        assert_eq!(
            error_of(reply(Role::Operator, br#"{"type":"request","id":5}"#).await),
            (Some(5), code::MALFORMED_MESSAGE.into())
        );
        assert_eq!(
            error_of(reply(Role::Operator, br#"{"type":"hello","client":"x","role":"operator","protocol_version":2}"#).await),
            (None, code::MALFORMED_MESSAGE.into())
        );
    }

    #[tokio::test]
    async fn an_observer_command_is_refused_through_the_router() {
        assert_eq!(
            error_of(reply(Role::Observer, br#"{"type":"request","id":2,"method":"adopt"}"#).await),
            (Some(2), code::OBSERVER_CANNOT_COMMAND.into())
        );
    }

    #[tokio::test]
    async fn an_oversized_message_of_its_own_is_refused_as_internal_not_dropped() {
        let mut written = Vec::new();
        let oversized: Message = OverwatchMessage::Response {
            id: Some(1),
            outcome: Outcome::Ok(Value::String("x".repeat(MAX_MESSAGE_BYTES))),
        };
        assert!(!send(&mut written, &oversized, &Memoir::scratch("oversized")).await, "the connection ends");
        let told: AnyOverwatchMessage = serde_json::from_slice(&written).expect("one refusal, framed");
        match told {
            OverwatchMessage::Refused { error } => {
                assert_eq!(error.code, code::INTERNAL);
                assert_eq!(error.params.get("limit").map(String::as_str), Some(MAX_MESSAGE_BYTES.to_string().as_str()));
            }
            other => panic!("expected an internal refusal, got {other:?}"),
        }
    }
}
