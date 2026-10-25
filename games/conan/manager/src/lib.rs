//! The Conan manager. So far: read-only facts about the processes running from one install
//! (build plan Phase 1). Nothing here starts, stops or changes a server.

pub mod census;
pub mod cli;
pub mod error;
pub mod identity;
pub mod install;
pub mod os;
pub mod survey;
pub mod vitals;
