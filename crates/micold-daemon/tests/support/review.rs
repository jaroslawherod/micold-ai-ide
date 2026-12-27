//! Shared support for the review tests: a stand-in `claude` that records what is typed into it, a
//! service over a store directory, and windows connected over in-memory duplexes.
#![allow(dead_code)]

#[path = "conn.rs"]
pub mod conn;
#[path = "env.rs"]
mod env;

// Not every test file that includes this uses every name.
#[allow(unused_imports)]
pub use conn::{connect, Client};
#[allow(unused_imports)]
pub use env::Env;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use micold_core::platform::settings::JsonFileSettingsStore;
use micold_core::workspaces::store::JsonFileStore;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;

/// The tests change process-wide variables (`PATH`, `HOME`); one at a time.
pub static ENV: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// How long a test waits for something it expects.
pub const BOUND: Duration = Duration::from_secs(30);
/// How long a test waits to be sure something does not come.
pub const QUIET: Duration = Duration::from_millis(500);

/// A service over `store`. Called twice, the second is the first restarted.
pub fn service(store: &Path) -> Arc<DaemonState> {
    Arc::new(DaemonState::new(Catalog::load(
        Box::new(JsonFileStore::at(store.join("projects.json"))),
        Box::new(JsonFileSettingsStore::at(store.join("settings.json"))),
    )))
}

/// The stand-in `claude`: waits `<bin>/slow` seconds when that file exists, asks for bracketed
/// paste (unless `<bin>/nopaste.<--session-id>` exists), draws a prompt, and appends everything
/// typed into it to `<bin>/input.<--session-id or --resume id>`.
#[cfg(unix)]
pub fn install_claude(bin: &Path) {
    let dir = bin.display();
    let path = bin.join("claude");
    std::fs::write(
        &path,
        format!(
            "#!/bin/sh\n\
             sid=''; prev=''\n\
             for a in \"$@\"; do case \"$prev\" in --session-id|--resume) sid=\"$a\";; esac; prev=\"$a\"; done\n\
             [ -e '{dir}'/slow ] && sleep \"$(cat '{dir}'/slow)\"\n\
             [ -e '{dir}'/nopaste.\"$sid\" ] || printf '\\033[?2004h'\n\
             printf 'ready> '\n\
             exec cat >> '{dir}'/input.\"$sid\"\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// The bytes a submission of `prompt` types into a terminal with bracketed paste on.
pub fn submitted(prompt: &str) -> String {
    format!("\u{1b}[200~{prompt}\u{1b}[201~\n")
}
