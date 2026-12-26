//! The Conan Overwatch. So far: read-only facts about the processes running from one install
//! (build plan Phase 1); the Overwatch process itself, with its claim on the install, its pipe
//! and handshake (slice 2.1); the install's state, reckoned from its records and the world
//! and kept true, with Adopt (slice 2.3); Stop, verified by the clean exit sequence (slice
//! 3.1); the explicit force (slice 3.2); the start preflight (slice 4.1); Start, with its stub
//! created suspended and recorded before it runs (slice 4.2); Restart, a verified stop
//! then a start, with `op_status` (slice 4.3); and the hold, where worlds are stowed: capture,
//! mount and wipe, and the snapshot after every clean exit (step A2). Nothing here updates a
//! server.

pub mod articles;
pub mod assay;
pub mod bulletin;
pub mod beacon;
pub mod bearings;
pub mod bells;
pub mod calendar;
pub mod census;
pub mod charter;
pub mod claim;
pub mod collation;
pub mod cli;
pub mod cursor;
pub mod daemon;
pub mod docket;
pub mod error;
pub mod hold;
pub mod identity;
pub mod inquest;
pub mod install;
pub mod journal;
pub mod keyvalues;
pub mod lading;
pub mod gvas;
pub mod logbook;
pub mod ledger;
pub mod memoir;
pub mod miniature;
pub mod modlist;
pub mod muster;
pub mod os;
pub mod papers;
pub mod watchkeeper;
pub mod watch_bill;
pub mod waybill;
pub mod workshop;
pub mod protocol;
pub mod pulse;
pub mod quarters;
pub mod rcon;
pub mod reckoning;
pub mod refit;
pub mod relief;
pub mod reveille;
pub mod roll_call;
pub mod rolling;
pub mod run_log;
pub mod scuttlebutt;
pub mod sieve;
pub mod sitrep;
pub mod slipway;
pub mod standing_orders;
pub mod steam_key;
pub mod steamcmd;
pub mod survey;
pub mod switchboard;
pub mod vitals;
