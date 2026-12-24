//! The orchestrator (#1724): the process that daemons link to and clients talk to.
//!
//! `micold-core` holds its pure rules; this crate wires them to sockets, stores and clusters. It
//! builds on the daemon's library, never the other way round, and builds the `micold-daemon`
//! binary, which holds both.

pub mod access;
pub mod coordination;
pub mod fleet;
pub mod platform;
pub mod review;
pub mod sessions;
pub mod trackers;
pub mod workspaces;
