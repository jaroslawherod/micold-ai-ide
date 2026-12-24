//! The `micold-daemon` binary entry point (feature 010).
//!
//! Started by the client (feature 028 US1); can also be run directly (`mise run daemon`) when you
//! want it in the foreground. All logic lives in the libraries so it is testable headlessly: this file
//! picks the orchestrator's modes, and `micold_daemon::platform::cli` does the rest.
//!
//! # The process ends by returning, never by exiting
//!
//! [`micold_daemon::run`] returns `Ok(())` when the idle window expires (data-model G5 step 6), and
//! this function then returns normally — so the `#[tokio::main]` runtime shuts down, every `Drop`
//! runs, and the process leaves nothing behind (research R4, lifecycle contract §3.12–3.13). A
//! `std::process::exit` on that path would skip all of it: the bound listener's socket file would
//! stay on disk and each live session's process tree would be orphaned to the machine's init,
//! turning a clean idle stop into exactly the residue the feature exists to avoid.
//!
//! The `exit` on the fatal-error path comes after `start` has already returned and its runtime has
//! already been dropped. It sets a non-zero status for a daemon that could not start; it does not
//! cut a shutdown short. The `status-line` relay exits before any runtime exists (feature 490).

// A release build on Windows opens no console window of its own, for the app or for the daemon it
// starts (feature 030, FR-005). Debug builds keep the console so `cargo run` output stays visible.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use micold_orchestrator::fleet::{e2e_link, listener};
use micold_orchestrator::platform::runtime::{self, parse_mode, Mode};

fn main() {
    // `orchestrator`: the registry mode (#1724). It hosts no session, so it takes no singleton,
    // settings or log set-up from the daemon below. Anything else is the daemon, unchanged.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    match parse_mode(&args) {
        Mode::Orchestrator => {
            if let Err(e) = runtime::main(&args[1..]) {
                eprintln!("micold-daemon: orchestrator: {e}");
                std::process::exit(1);
            }
            return;
        }
        Mode::Listener => {
            if let Err(e) = listener::main() {
                eprintln!("micold-daemon: listener: {e}");
                std::process::exit(1);
            }
            return;
        }
        Mode::Daemon => {}
    }
    // `e2e-link idle | register | list`: the kind e2e suites' test daemon (#1981). Same reasons as
    // `orchestrator`: it hosts no session, so it takes no singleton, settings or log set-up.
    if args.first().map(|a| a.as_os_str()) == Some(std::ffi::OsStr::new("e2e-link")) {
        std::process::exit(e2e_link::main(&args[1..]));
    }
    micold_daemon::platform::cli::main();
}
