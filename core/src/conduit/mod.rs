//! The conduit: how a client talks to a game's Overwatch over its local pipe
//! (`docs/design/gui-plumbing.md` §1–3). It's game-neutral: the framing, the envelope
//! (handshake, requests, responses, events, refusals), the wire form of typed errors, the
//! way an Overwatch declares its methods, the client, and what a GUI's shell relays to its window.
//! What a snapshot holds and which methods exist belong to each game's Overwatch.

pub mod client;
pub mod envelope;
pub mod frame;
pub mod method;
pub mod relay;

pub use envelope::{
    AnyEvent, AnyOverwatchMessage, ClientMessage, Error, Hello, MAX_MESSAGE_BYTES, OverwatchMessage, Outcome,
    PROTOCOL_VERSION, Request, Role, code,
};
pub use method::{Method, NoParams};
