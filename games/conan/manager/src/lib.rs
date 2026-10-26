//! The Conan manager. So far: read-only facts about the processes running from one install
//! (build plan Phase 1); the manager process itself, with its claim on the install, its pipe
//! and handshake (slice 2.1); and the install's state, reckoned from its records and the
//! world and kept true, with Adopt (slice 2.3). Nothing here starts, stops or changes a
//! server.

pub mod bulletin;
pub mod calendar;
pub mod census;
pub mod claim;
pub mod cli;
pub mod daemon;
pub mod error;
pub mod identity;
pub mod inquest;
pub mod install;
pub mod journal;
pub mod ledger;
pub mod memoir;
pub mod os;
pub mod overwatch;
pub mod protocol;
pub mod quarters;
pub mod reckoning;
pub mod rolling;
pub mod run_log;
pub mod survey;
pub mod switchboard;
pub mod vitals;
