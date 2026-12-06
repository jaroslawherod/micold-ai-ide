//! One long-lived watch per online daemon (BUG-2213, FR-003a, SC-009). The feed used to list by
//! opening a conversation with every daemon each second, which the daemon logs as an attach and a
//! detach. A watch opens one conversation of the orchestrator's own (`orchestrator-watch`), takes
//! the rows from its `Welcome` and from every `CatalogChanged` the daemon pushes to its clients,
//! and drains everything else. The directory reads the rows the watches hold, so a pass costs the
//! daemon nothing.
//!
//! A watch that ends (link drop, `StreamEnded`, slow consumer, refusal) is reopened after a delay
//! that doubles from 1 s to 30 s and starts again after a healthy period, while the daemon stays
//! online; it stops when the daemon is not online. A daemon with no live watch is listed by the
//! one-shot ask, as before: its rows are never served from a watch that is down.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use micold_core::orchestrator::Health;
use micold_core::protocol::messages::{DaemonMsg, ProjectSnapshot};
use micold_core::protocol::routing::WireDaemonId;
use tokio::sync::{watch, Notify};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::list::Conversation;
use super::Shared;

/// The build a watch names in its `Hello`, as the daemon logs it.
pub const BUILD: &str = "orchestrator-watch";

/// The first delay before a watch is reopened, and the one after a healthy period.
pub const BACKOFF_MIN: Duration = Duration::from_secs(1);

/// The longest delay before a watch is reopened.
pub const BACKOFF_MAX: Duration = Duration::from_secs(30);

/// How long a watch must have lived for its end to count as a fresh start.
pub const HEALTHY: Duration = Duration::from_secs(30);

/// Where a daemon's watch stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The first conversation is not yet welcomed.
    Opening,
    /// The rows are the daemon's current truth.
    Live,
    /// The conversation ended: it holds no rows.
    Down,
}

#[derive(Debug, Clone)]
struct Seen {
    phase: Phase,
    rows: Option<Vec<ProjectSnapshot>>,
}

struct Entry {
    seen: watch::Receiver<Seen>,
    task: JoinHandle<()>,
}

/// The watches of every online daemon, started when a list first asks for one.
pub struct Watches {
    shared: Arc<Shared>,
    entries: Mutex<HashMap<WireDaemonId, Entry>>,
    /// Poked when a watch's rows changed, so the feed lists at once (SC-006).
    changed: Arc<Notify>,
}

/// The delay to wait before the next reopen, and the one after it: `delay` after a watch that
/// lived `lived` and ended. A healthy one starts again from [`BACKOFF_MIN`].
fn next_delay(delay: Duration, lived: Duration) -> Duration {
    if lived >= HEALTHY {
        BACKOFF_MIN
    } else {
        (delay * 2).min(BACKOFF_MAX)
    }
}

impl Watches {
    /// No watches yet.
    pub fn new(shared: Arc<Shared>) -> Self {
        Self {
            shared,
            entries: Mutex::default(),
            changed: Arc::new(Notify::new()),
        }
    }

    fn entries(&self) -> std::sync::MutexGuard<'_, HashMap<WireDaemonId, Entry>> {
        self.entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Resolves when a watch's rows changed since the last call returned.
    pub async fn changed(&self) {
        self.changed.notified().await;
    }

    /// `daemon`'s project rows from its watch, starting the watch if there is none. Waits for the
    /// first `Welcome` of a new watch. `None` when the watch is not up: the caller asks once
    /// instead.
    pub async fn rows(&self, daemon: &WireDaemonId) -> Option<Vec<ProjectSnapshot>> {
        let mut seen = {
            let mut entries = self.entries();
            match entries.get(daemon) {
                Some(entry) if !entry.task.is_finished() => entry.seen.clone(),
                _ => {
                    let entry = self.start(daemon);
                    let seen = entry.seen.clone();
                    entries.insert(daemon.clone(), entry);
                    seen
                }
            }
        };
        // A closed channel (the watch ended with the daemon) still holds the last thing it saw.
        let _ = seen.wait_for(|s| s.phase != Phase::Opening).await;
        // A lost link parks the watch's route for the resume window instead of ending it: its rows
        // are not current while there is no link, and the daemon is listed as the ask finds it.
        let rows = seen.borrow().rows.clone();
        rows.filter(|_| self.shared.hub().has_link(daemon))
    }

    fn start(&self, daemon: &WireDaemonId) -> Entry {
        let (tx, seen) = watch::channel(Seen {
            phase: Phase::Opening,
            rows: None,
        });
        let task = tokio::spawn(run(
            Arc::clone(&self.shared),
            daemon.clone(),
            tx,
            Arc::clone(&self.changed),
        ));
        Entry { seen, task }
    }

    /// End every watch: nobody listens to the feed.
    pub fn stop(&self) {
        for (_, entry) in self.entries().drain() {
            entry.task.abort();
        }
    }
}

impl Drop for Watches {
    fn drop(&mut self) {
        self.stop();
    }
}

fn online(shared: &Shared, daemon: &WireDaemonId) -> bool {
    shared
        .registry()
        .list()
        .iter()
        .any(|r| &r.id == daemon && r.health == Health::Online)
}

/// A watch's life: open, read until the conversation ends, wait, open again, until the daemon is
/// not online.
async fn run(
    shared: Arc<Shared>,
    daemon: WireDaemonId,
    seen: watch::Sender<Seen>,
    changed: Arc<Notify>,
) {
    let mut delay = BACKOFF_MIN;
    while online(&shared, &daemon) {
        match Conversation::open_as(&shared, &daemon, BUILD) {
            // No link to open on costs the daemon nothing: look again soon, so a daemon that
            // dials back is watched at once.
            Err(_) => {
                settle(&seen, &changed);
                tokio::time::sleep(BACKOFF_MIN).await;
            }
            Ok(conversation) => {
                let opened = Instant::now();
                read(conversation, &seen, &changed).await;
                settle(&seen, &changed);
                let lived = opened.elapsed();
                if lived >= HEALTHY {
                    delay = BACKOFF_MIN;
                }
                tokio::time::sleep(delay).await;
                delay = next_delay(delay, lived);
            }
        }
    }
    settle(&seen, &changed);
}

/// The conversation is not up: its rows are no longer the daemon's truth. The feed lists at once,
/// so the daemon's rows show as unreachable within the bound of SC-006.
fn settle(seen: &watch::Sender<Seen>, changed: &Notify) {
    let was_live = seen.borrow().phase == Phase::Live;
    seen.send_modify(|s| {
        s.phase = Phase::Down;
        s.rows = None;
    });
    if was_live {
        changed.notify_one();
    }
}

/// Read `conversation` until it ends: rows from the `Welcome` and each `CatalogChanged`; the rest
/// is drained.
async fn read(mut conversation: Conversation, seen: &watch::Sender<Seen>, changed: &Notify) {
    while let Ok(msg) = conversation.recv().await {
        let catalog = match msg {
            DaemonMsg::Welcome { catalog, .. } | DaemonMsg::CatalogChanged { catalog } => catalog,
            _ => continue,
        };
        let rows = catalog.projects;
        let differs = seen.borrow().rows.as_ref() != Some(&rows);
        seen.send_modify(|s| {
            s.phase = Phase::Live;
            s.rows = Some(rows);
        });
        if differs {
            changed.notify_one();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SC-009: delays grow 1 s, 2 s, 4 s … to a 30 s cap, and a healthy watch starts over.
    #[test]
    fn delays_double_to_the_cap_and_a_healthy_watch_starts_over() {
        let quick = Duration::from_secs(1);
        let mut delay = BACKOFF_MIN;
        let mut seen = Vec::new();
        for _ in 0..7 {
            seen.push(delay.as_secs());
            delay = next_delay(delay, quick);
        }
        assert_eq!(seen, [1, 2, 4, 8, 16, 30, 30]);
        assert_eq!(next_delay(delay, HEALTHY), BACKOFF_MIN);
    }
}
