//! Micold AI IDE — render-free shared core.
//!
//! This crate holds the pure, GUI-independent domain model shared by the client and the
//! daemon: application/session/worktree state, local-first persistence, project discovery,
//! the AI-CLI provider abstraction, and (feature 010) the client<->daemon wire protocol.
//!
//! It has **no dependency on a GUI crate or on any PTY/VT crate** — that boundary is enforced by
//! this crate's `Cargo.toml` (FR-040), so the entire core is unit-testable with
//! `cargo test -p micold-core` without building the GUI stack (Constitution Principle I).
//!
//! The web client (`apps/client`) renders; the PTY/VT session host lives in
//! `micold-daemon`.

pub mod access;
pub mod coordination;
pub mod fleet;
pub mod platform;
pub mod review;
pub mod sessions;
pub mod trackers;
pub mod workspaces;
