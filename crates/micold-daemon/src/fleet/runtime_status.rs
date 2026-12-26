//! The daemon's `status.json` (feature 489, FR-011, research R4): its pid, version and how many
//! sessions run on it, written beside the lock file whenever the count changes, and where its
//! orchestrator link stands (#1725, FR-012), rewritten whenever that changes.
//!
//! It is how an operator inside the pod reads the link's state (`docs/daemon.md`). It is written
//! atomically; a crash leaves the file of the dead process behind, so compare its pid.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use micold_core::fleet::endpoint::Endpoint;
use micold_core::fleet::link_status::{
    DaemonStatus, LinkStatusReport, STATUS_FILE, STATUS_VERSION,
};
use micold_core::platform::protocol::version::{
    BUILD_FINGERPRINT, PACKAGE_VERSION, PROTOCOL_VERSION,
};
use tokio::sync::watch;

use crate::fleet::orchestrator_link::LinkState;
use crate::platform::state::DaemonState;

/// How often the session count is compared with what the file says.
const TICK: Duration = Duration::from_millis(200);

/// Where the file lives: beside the lock file.
pub fn path(endpoint: &Endpoint) -> PathBuf {
    endpoint.lock_path.with_file_name(STATUS_FILE)
}

/// This daemon's status with `running_sessions` sessions and its link's `link` report.
pub fn snapshot(
    endpoint: &Endpoint,
    running_sessions: u32,
    link: Option<LinkStatusReport>,
) -> DaemonStatus {
    DaemonStatus {
        status_version: STATUS_VERSION,
        pid: std::process::id(),
        package_version: PACKAGE_VERSION.to_string(),
        build: BUILD_FINGERPRINT.to_string(),
        protocol_version: PROTOCOL_VERSION,
        running_sessions,
        endpoint: endpoint.socket_path.display().to_string(),
        link,
    }
}

/// Write `status` atomically: a reader sees the old file or the new one, never half of one.
pub fn write(endpoint: &Endpoint, status: &DaemonStatus) -> io::Result<()> {
    let target = path(endpoint);
    let part = target.with_extension("json.part");
    std::fs::write(&part, status.to_json())?;
    std::fs::rename(&part, &target)
}

/// Keep the file true for the life of the daemon: written at once, then whenever the count of
/// running sessions or the orchestrator link's status changes. `link` is the link task's status
/// cell; `None` (no link enabled) writes no `link` object.
pub fn spawn(
    state: Arc<DaemonState>,
    endpoint: Endpoint,
    link: Option<watch::Receiver<LinkState>>,
) {
    tokio::spawn(async move {
        let mut written: Option<(u32, Option<LinkStatusReport>)> = None;
        let mut ticker = tokio::time::interval(TICK);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            let running = u32::try_from(state.live_session_count()).unwrap_or(u32::MAX);
            let now = (running, link.as_ref().map(|l| l.borrow().report()));
            if written.as_ref() == Some(&now) {
                continue;
            }
            match write(&endpoint, &snapshot(&endpoint, now.0, now.1.clone())) {
                Ok(()) => written = Some(now),
                Err(e) => tracing::warn!(error = %e, "could not write status.json"),
            }
        }
    });
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn endpoint(dir: &std::path::Path) -> Endpoint {
        Endpoint {
            socket_path: dir.join("d.sock"),
            lock_path: dir.join("d.lock"),
        }
    }

    #[test]
    fn the_file_sits_beside_the_lock_and_carries_this_build() {
        let dir = tempfile::tempdir().unwrap();
        let ep = endpoint(dir.path());
        write(&ep, &snapshot(&ep, 2, None)).unwrap();
        assert_eq!(path(&ep), dir.path().join("status.json"));
        let text = std::fs::read_to_string(path(&ep)).unwrap();
        let status: DaemonStatus = serde_json::from_str(&text).unwrap();
        assert_eq!(status.running_sessions, 2);
        assert_eq!(status.package_version, PACKAGE_VERSION);
        assert_eq!(status.pid, std::process::id());
        assert!(!dir.path().join("status.json.part").exists());
    }

    #[test]
    fn a_rewrite_replaces_the_count() {
        let dir = tempfile::tempdir().unwrap();
        let ep = endpoint(dir.path());
        write(&ep, &snapshot(&ep, 2, None)).unwrap();
        write(&ep, &snapshot(&ep, 0, None)).unwrap();
        let text = std::fs::read_to_string(path(&ep)).unwrap();
        let status: DaemonStatus = serde_json::from_str(&text).unwrap();
        assert_eq!(status.running_sessions, 0);
    }
}
