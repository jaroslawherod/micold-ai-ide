//! The session host alone, for this crate's process tests and `mise run daemon`. The shipped
//! `micold-daemon` binary is `micold-orchestrator`'s: the same entry point behind the
//! orchestrator's modes.

// As the shipped binary: a release build on Windows opens no console window (feature 030, FR-005).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    micold_daemon::platform::cli::main();
}
