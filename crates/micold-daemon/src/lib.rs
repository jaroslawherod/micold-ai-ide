//! Micold session daemon — the user-space host that owns every PTY/VT session so they outlive the
//! UI (feature 010). Headless by design: no GUI, fully testable without a graphical environment
//! (Constitution Principle I, FR-039).
//!
//! Phase 2 laid the transport spine — endpoint location, the single-instance startup sequence, and
//! the connection accept loop with the strict handshake. Phase 3 (plan W3) adds the PTY/VT stack:
//! the daemon owns every session's `Term` and child process ([`supervisor`], [`terminal`]) so they
//! outlive the UI. The shadow-diff framer that streams the interpreted grid to clients lands next.

pub mod access;
pub mod coordination;
pub mod fleet;
#[cfg(test)]
#[path = "../../micold-core/tests/support/log_capture.rs"]
mod log_capture;
pub mod platform;
pub mod review;
pub mod sessions;
pub mod trackers;
pub mod workspaces;

pub use crate::platform::server::run;
