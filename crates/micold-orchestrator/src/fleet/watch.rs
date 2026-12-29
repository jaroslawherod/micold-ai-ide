//! One long-lived watch per online daemon (BUG-2213, FR-003a, SC-009). The feed used to list by
//! opening a conversation with every daemon each second, which the daemon logs as an attach and a
//! detach. A watch opens one conversation of the orchestrator's own (`orchestrator-watch`), takes
//! the rows from its `Welcome` and from every `CatalogChanged` the daemon pushes to its clients,
//! and drains everything else. The directory reads the rows the watches hold, so a pass costs the
//! daemon nothing.
//!
//! A watch that ends (link drop, `StreamEnded`, slow consumer, refusal) is reopened after a delay
//! that doubles from 1 s to 30 s and starts again after a healthy period, while the daemon stays
//! online; it stops when the daemon is not online. Its rows are never served while it is down.
//! A daemon whose link is gone is listed by the one-shot ask, as before (it costs the daemon
//! nothing). A daemon whose link is up but whose watch is in backoff is asked at most once per
//! backoff step and otherwise reported as unavailable, so its previous rows stay, marked
//! unreachable: a failing watch never turns into an attach per feed pass.
//!
//! Watches run only while the feed polls ([`Watches::start`] and [`Watches::stop`]), except those of
//! a live unit's daemon ([`Watches::ensure`], #2286); a list made outside a subscription asks each
//! daemon once. Besides `CatalogChanged`, a watch applies each
//! `SessionChanged` to the rows it holds, so a change the daemon pushes only as one is not lost.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use micold_core::fleet::record::Health;
use micold_core::platform::client_api::messages::{
    ConfirmationOperation, ConfirmationParent, IssuePrompt, PendingConfirmation,
};
use micold_core::platform::protocol::messages::{
    AdoptParent, ClientMsg, ConfirmOperation, DaemonMsg, ProjectSnapshot, SessionSummary,
};
use micold_core::platform::protocol::routing::WireDaemonId;
use micold_core::sessions::session::SessionId;
use tokio::sync::{watch, Notify};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::list::Conversation;
use crate::platform::runtime::Shared;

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
    /// The conversation ended: it holds no rows. A reopen is due after the backoff.
    Down,
    /// The daemon has no link: nothing could be opened.
    Unlinked,
}

#[derive(Debug, Clone)]
struct Seen {
    phase: Phase,
    rows: Option<Vec<ProjectSnapshot>>,
    /// Counts the times the watch went down, so a daemon is asked once per backoff step.
    step: u64,
    /// The agent confirmations the daemon shows its windows and has not withdrawn (#2284).
    confirmations: Vec<HeldConfirmation>,
}

/// One of the daemon's pending confirmations as its watch holds it (#2284).
#[derive(Debug, Clone, PartialEq, Eq)]
struct HeldConfirmation {
    id: u64,
    operation: ConfirmOperation,
    target: String,
    requester: String,
    deadline: Instant,
    self_targeted: bool,
    unsaved_files: Option<u32>,
    unpushed_commits: Option<u32>,
    /// The agent's call no longer waits (#2349).
    retained: bool,
    /// What is written to GitHub (#2816).
    issue: Option<IssuePrompt>,
}

/// Apply a `ConfirmationRequested` or `ConfirmationWithdrawn` to `held`; whether it was one.
/// A prompt the daemon replays (a reconnect) replaces the one held.
fn apply_confirmation(held: &mut Vec<HeldConfirmation>, msg: &DaemonMsg, now: Instant) -> bool {
    match msg {
        DaemonMsg::ConfirmationRequested {
            id,
            caller_label,
            operation,
            target_label,
            expires_in_ms,
            loss,
            self_targeted,
            retained,
            issue,
            ..
        } => {
            held.retain(|h| h.id != *id);
            let count = |len: usize, more: u32| u32::try_from(len).unwrap_or(u32::MAX) + more;
            held.push(HeldConfirmation {
                id: *id,
                operation: operation.clone(),
                target: target_label.clone(),
                requester: caller_label.clone(),
                deadline: now + Duration::from_millis(u64::from(*expires_in_ms)),
                self_targeted: *self_targeted,
                retained: *retained,
                issue: issue.clone().map(|draft| IssuePrompt {
                    repository: draft.repository,
                    number: draft.number,
                    title: draft.title,
                    body: draft.body,
                }),
                unsaved_files: loss.as_ref().map(|l| count(l.files.len(), l.files_more)),
                unpushed_commits: loss
                    .as_ref()
                    .map(|l| count(l.commits.len(), l.commits_more)),
            });
            true
        }
        DaemonMsg::ConfirmationWithdrawn { id } => {
            held.retain(|h| h.id != *id);
            true
        }
        _ => false,
    }
}

/// The worktree's directory name and the parent an adoption's prompt names.
fn adoption_of(operation: &ConfirmOperation) -> Option<(String, ConfirmationParent)> {
    let ConfirmOperation::AdoptWorktree { dir_name, parent } = operation else {
        return None;
    };
    let parent = match parent {
        AdoptParent::ProjectRoot => ConfirmationParent::ProjectRoot,
        AdoptParent::Worktree {
            dir_name,
            display_name,
        } => ConfirmationParent::Worktree {
            name: display_name.clone(),
            dir_name: dir_name.clone(),
        },
    };
    Some((dir_name.clone(), parent))
}

fn operation_of(operation: &ConfirmOperation) -> ConfirmationOperation {
    match operation {
        ConfirmOperation::DeleteWorktree { .. } => ConfirmationOperation::DeleteWorktree,
        ConfirmOperation::DeleteSession => ConfirmationOperation::DeleteSession,
        ConfirmOperation::StopSession => ConfirmationOperation::StopSession,
        ConfirmOperation::InterruptSession => ConfirmationOperation::InterruptSession,
        ConfirmOperation::SendInput => ConfirmationOperation::SendInput,
        ConfirmOperation::CreateIssue => ConfirmationOperation::CreateIssue,
        ConfirmOperation::CommentOnIssue => ConfirmationOperation::CommentOnIssue,
        ConfirmOperation::AdoptWorktree { .. } => ConfirmationOperation::AdoptWorktree,
    }
}

struct Entry {
    seen: watch::Receiver<Seen>,
    task: JoinHandle<()>,
    /// Cuts a wait for a link short: the link is back.
    relinked: Arc<Notify>,
    /// The `step` the one-shot ask was last made for.
    asked: Arc<AtomicU64>,
}

/// What a daemon's watch makes of a list.
#[derive(Debug)]
pub enum Rows {
    /// The daemon's current rows.
    Held(Vec<ProjectSnapshot>),
    /// Ask the daemon once instead.
    Ask,
    /// The watch is reopening: no rows now, and no ask either.
    Reopening,
}

/// The watches of every online daemon, started when a list first asks for one.
pub struct Watches {
    shared: Arc<Shared>,
    entries: Mutex<HashMap<WireDaemonId, Entry>>,
    /// Poked when a watch's rows changed, so the feed lists at once (SC-006).
    changed: Arc<Notify>,
    /// Whether the feed polls: only then does a list start watches.
    enabled: AtomicBool,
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
            enabled: AtomicBool::new(false),
        }
    }

    /// The feed polls: lists may start watches.
    pub fn start(&self) {
        self.enabled.store(true, Ordering::SeqCst);
    }

    /// Have `daemon`'s watch running whether or not a client subscribes: the unit ladder reads the
    /// sessions of a live unit through it (#2286 M9). A watch that ended is spawned again; one for a
    /// daemon that is not online ends at once and is spawned again on the next call.
    pub fn ensure(&self, daemon: &WireDaemonId) {
        let mut entries = self.entries();
        if entries.get(daemon).is_some_and(|e| !e.task.is_finished()) {
            return;
        }
        let entry = self.spawn(daemon);
        entries.insert(daemon.clone(), entry);
    }

    /// The session summaries `daemon`'s live watch holds: what the unit ladder reads again on its
    /// own clock, because a silent session pushes nothing (#2286 M9). Empty with no live watch.
    pub fn held_summaries(&self, daemon: &WireDaemonId) -> Vec<SessionSummary> {
        let entries = self.entries();
        let Some(entry) = entries.get(daemon) else {
            return Vec::new();
        };
        let seen = entry.seen.borrow();
        if seen.phase != Phase::Live {
            return Vec::new();
        }
        seen.rows
            .as_deref()
            .map(catalog_summaries)
            .unwrap_or_default()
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

    /// What `daemon`'s watch gives a list, starting the watch if there is none and the feed
    /// polls. Waits for the first `Welcome` of a new watch.
    pub async fn rows(&self, daemon: &WireDaemonId) -> Rows {
        let (mut seen, relinked, asked) = {
            let mut entries = self.entries();
            if !self.enabled.load(Ordering::SeqCst) {
                return Rows::Ask;
            }
            match entries.get(daemon) {
                Some(entry) if !entry.task.is_finished() => (
                    entry.seen.clone(),
                    Arc::clone(&entry.relinked),
                    Arc::clone(&entry.asked),
                ),
                _ => {
                    let entry = self.spawn(daemon);
                    let held = (
                        entry.seen.clone(),
                        Arc::clone(&entry.relinked),
                        Arc::clone(&entry.asked),
                    );
                    entries.insert(daemon.clone(), entry);
                    held
                }
            }
        };
        // A closed channel (the watch ended with the daemon) still holds the last thing it saw.
        let _ = seen.wait_for(|s| s.phase != Phase::Opening).await;
        // A lost link parks the watch's route for the resume window instead of ending it: its rows
        // are not current while there is no link, and the daemon is listed as the ask finds it.
        if !self.shared.hub().has_link(daemon) {
            return Rows::Ask;
        }
        let (phase, rows, step) = {
            let s = seen.borrow();
            (s.phase, s.rows.clone(), s.step)
        };
        match (phase, rows) {
            (Phase::Live, Some(rows)) => Rows::Held(rows),
            // The link is back before the watch looked: have it look now.
            (Phase::Unlinked, _) => {
                relinked.notify_one();
                Rows::Reopening
            }
            // In backoff with the link up: one ask per step, so that a daemon whose watch never
            // lives is still listed, and no attach per feed pass.
            _ if asked.swap(step, Ordering::SeqCst) != step => Rows::Ask,
            _ => Rows::Reopening,
        }
    }

    /// The agent confirmations every watched daemon waits on the user for, by daemon and id, with
    /// the time each has left now (#2284). A watch that is not live holds none.
    pub fn confirmations(&self) -> Vec<PendingConfirmation> {
        let now = Instant::now();
        let mut items: Vec<PendingConfirmation> = self
            .entries()
            .iter()
            .flat_map(|(daemon, entry)| {
                let seen = entry.seen.borrow();
                seen.confirmations
                    .iter()
                    .filter(|h| h.deadline > now)
                    .map(|h| {
                        let (target_dir, parent) = adoption_of(&h.operation).unzip();
                        PendingConfirmation {
                            daemon: daemon.as_str().to_owned(),
                            id: h.id,
                            operation: operation_of(&h.operation),
                            target: h.target.clone(),
                            target_dir,
                            parent,
                            requester: h.requester.clone(),
                            expires_in_ms: u32::try_from((h.deadline - now).as_millis())
                                .unwrap_or(u32::MAX),
                            self_targeted: h.self_targeted,
                            unsaved_files: h.unsaved_files,
                            unpushed_commits: h.unpushed_commits,
                            retained: h.retained,
                            issue: h.issue.clone(),
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        items.sort_by(|a, b| (&a.daemon, a.id).cmp(&(&b.daemon, b.id)));
        items
    }

    fn spawn(&self, daemon: &WireDaemonId) -> Entry {
        let (tx, seen) = watch::channel(Seen {
            phase: Phase::Opening,
            rows: None,
            step: 0,
            confirmations: Vec::new(),
        });
        let relinked = Arc::new(Notify::new());
        let task = tokio::spawn(run(
            Arc::clone(&self.shared),
            daemon.clone(),
            tx,
            Arc::clone(&self.changed),
            Arc::clone(&relinked),
        ));
        Entry {
            seen,
            task,
            relinked,
            asked: Arc::new(AtomicU64::new(0)),
        }
    }

    /// End every watch: nobody listens to the feed.
    pub fn stop(&self) {
        let mut entries = self.entries();
        self.enabled.store(false, Ordering::SeqCst);
        for (_, entry) in entries.drain() {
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
/// not online. The wait doubles after each end that was not a healthy period, with or without a
/// link; a wait for a link ends early when a list sees it back.
async fn run(
    shared: Arc<Shared>,
    daemon: WireDaemonId,
    seen: watch::Sender<Seen>,
    changed: Arc<Notify>,
    relinked: Arc<Notify>,
) {
    let mut delay = BACKOFF_MIN;
    while online(&shared, &daemon) {
        match Conversation::open_as(&shared, &daemon, BUILD) {
            // No link to open on costs the daemon nothing.
            Err(_) => {
                settle(&seen, &changed, Phase::Unlinked);
                tokio::select! {
                    () = tokio::time::sleep(delay) => {}
                    () = relinked.notified() => {}
                }
                delay = next_delay(delay, Duration::ZERO);
            }
            Ok(conversation) => {
                eprintln!("DBG watch open {daemon}");
                let opened = Instant::now();
                read(conversation, &seen, &changed, &shared, daemon.as_str()).await;
                eprintln!("DBG watch closed {daemon}");
                settle(&seen, &changed, Phase::Down);
                let lived = opened.elapsed();
                if lived >= HEALTHY {
                    delay = BACKOFF_MIN;
                }
                tokio::time::sleep(delay).await;
                delay = next_delay(delay, lived);
            }
        }
    }
    settle(&seen, &changed, Phase::Down);
}

/// The conversation is not up: its rows are no longer the daemon's truth. The feed lists at once,
/// so the daemon's rows show as unreachable within the bound of SC-006.
fn settle(seen: &watch::Sender<Seen>, changed: &Notify, phase: Phase) {
    let was_live = seen.borrow().phase == Phase::Live;
    seen.send_modify(|s| {
        s.phase = phase;
        s.rows = None;
        s.confirmations.clear();
        s.step += 1;
    });
    if was_live {
        changed.notify_one();
    }
}

/// The build a unit restart names in its `Hello`: the watch tests count `BUILD`'s conversations.
const RESTART_BUILD: &str = "orchestrator-unit-restart";

/// Carry out what the unit ladder asked of `session` on `daemon`. Only a stuck unit's second
/// silent window asks anything of the daemon: stop the process now, start it again (the same
/// conversation) when the ladder's backoff says (#2286 M9).
pub(crate) fn act_on(
    shared: &Arc<Shared>,
    daemon: &str,
    session: SessionId,
    action: &crate::coordination::unit_supervision::UnitAction,
) {
    let crate::coordination::unit_supervision::UnitAction::KillAndResume { at } = action else {
        return;
    };
    let wait = u64::try_from(at.saturating_sub(unix_now())).unwrap_or(0);
    let (shared, daemon) = (
        Arc::clone(shared),
        daemon.parse::<WireDaemonId>().unwrap_or_default(),
    );
    tokio::spawn(async move {
        let Ok(mut conversation) = Conversation::open_as(&shared, &daemon, RESTART_BUILD) else {
            return;
        };
        tracing::info!(%session, "unit supervision: stopping a stuck session");
        if conversation
            .send(&ClientMsg::SessionStop { session })
            .is_err()
        {
            return;
        }
        tokio::time::sleep(Duration::from_secs(wait.max(1))).await;
        tracing::info!(%session, "unit supervision: resuming a stuck session");
        let _ = conversation.send(&ClientMsg::SessionStart {
            session,
            allow_additional_session: false,
        });
        // Long enough for the daemon to read the start before the link closes.
        tokio::time::sleep(Duration::from_secs(2)).await;
    });
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// Read `conversation` until it ends: rows from the `Welcome` and each `CatalogChanged`, a
/// session's summary from each `SessionChanged`; the rest is drained.
async fn read(
    mut conversation: Conversation,
    seen: &watch::Sender<Seen>,
    changed: &Notify,
    shared: &Arc<Shared>,
    daemon: &str,
) {
    while let Ok(msg) = conversation.recv().await {
        eprintln!("DBG watch got {}", format!("{msg:?}").chars().take(30).collect::<String>());
        if matches!(
            msg,
            DaemonMsg::ConfirmationRequested { .. } | DaemonMsg::ConfirmationWithdrawn { .. }
        ) {
            let now = Instant::now();
            seen.send_modify(|s| {
                apply_confirmation(&mut s.confirmations, &msg, now);
            });
            continue;
        }
        let differs = match msg {
            DaemonMsg::Welcome { catalog, .. } | DaemonMsg::CatalogChanged { catalog } => {
                // A coordinator's state area stays in the rows, tagged by `area`, so its own session
                // reaches the client snapshot (#2778 D18); the registry and the lists drop it
                // (#2460 FR-018, list.rs).
                let rows = catalog.projects;
                // The daemon announces a restart and a give-up as a catalog change, not as a
                // `SessionChanged`, so the unit ladder reads the catalog's summaries too (#2286 M9).
                let observed = catalog_summaries(&rows);
                let (owned, owned_daemon) = (Arc::clone(shared), daemon.to_owned());
                let acted = tokio::task::spawn_blocking(move || {
                    let mut acted = Vec::new();
                    for summary in &observed {
                        acted.push((summary.id, owned.observe_unit(&owned_daemon, summary)));
                    }
                    acted
                })
                .await
                .unwrap_or_default();
                for (session, action) in acted {
                    act_on(shared, daemon, session, &action);
                }
                let differs = seen.borrow().rows.as_ref() != Some(&rows);
                seen.send_modify(|s| {
                    s.phase = Phase::Live;
                    s.rows = Some(rows);
                });
                differs
            }
            DaemonMsg::SessionChanged { session, summary } => {
                // The unit ladder reads each live summary (#2286 M9); it does store IO.
                let (owned, owned_daemon, observed) =
                    (Arc::clone(shared), daemon.to_owned(), summary.clone());
                let action = tokio::task::spawn_blocking(move || {
                    owned.observe_unit(&owned_daemon, &observed)
                })
                .await;
                if let Ok(action) = action {
                    act_on(shared, daemon, summary.id, &action);
                }
                seen.send_if_modified(|s| {
                    let held = s.rows.iter_mut().flatten().flat_map(|p| &mut p.sessions);
                    replace_summary(held, session, &summary)
                })
            }
            _ => continue,
        };
        if differs {
            changed.notify_one();
        }
    }
}

/// Every session summary the catalog rows hold, for the unit ladder to read.
fn catalog_summaries(
    rows: &[micold_core::platform::protocol::messages::ProjectSnapshot],
) -> Vec<SessionSummary> {
    rows.iter()
        .flat_map(|p| p.sessions.iter().cloned())
        .collect()
}

/// Put `summary` in place of the held summary of `session`; whether any differed.
fn replace_summary<'a>(
    held: impl Iterator<Item = &'a mut SessionSummary>,
    session: SessionId,
    summary: &SessionSummary,
) -> bool {
    let mut differs = false;
    for held in held.filter(|h| h.id == session && *h != summary) {
        held.clone_from(summary);
        differs = true;
    }
    differs
}

#[cfg(test)]
pub(crate) mod tests {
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

    use bytes::Bytes;
    use micold_core::fleet::announce::LinkAnnouncement;
    use micold_core::fleet::registry::{Claim, Registry};
    use micold_core::fleet::store::MemoryRegistryStore;
    use micold_core::platform::daemon_config::Kind;
    use micold_core::platform::protocol::messages::{ActivitySignal, WireLifecycle};
    use micold_core::platform::protocol::routing::{decode_routed_payload, ListKind, RoutedBody};
    use micold_core::platform::protocol::version::PROTOCOL_VERSION;
    use micold_core::sessions::session::{AiCli, SessionLabel};
    use tokio::sync::mpsc;

    use crate::platform::runtime::{Shared, SystemClock};
    use crate::platform::save::SaveWorker;

    /// An orchestrator with daemon `d1` online, and the frames it sends `d1`'s link.
    struct Rig {
        shared: Arc<Shared>,
        daemon: WireDaemonId,
        frames: mpsc::Receiver<Bytes>,
        _saving: SaveWorker,
    }

    fn rig(linked: bool) -> Rig {
        let daemon = WireDaemonId::new("d1").unwrap();
        let mut registry = Registry::new();
        let announcement = LinkAnnouncement {
            format: 1,
            id: daemon.clone(),
            kind: Kind::Kubernetes.into(),
            name: "d1".to_owned(),
            protocol_version: PROTOCOL_VERSION,
            capabilities: Default::default(),
            tenant: None,
            streams: Vec::new(),
            boot_id: None,
            project_identities: Vec::new(),
        };
        let now = std::time::Instant::now();
        let Claim::Reserved { link, .. } = registry.claim(&announcement, now) else {
            panic!("not reserved");
        };
        registry.confirm(link, now, 100).unwrap();
        let (saving, saves) = SaveWorker::start(Arc::new(MemoryRegistryStore::default())).unwrap();
        let shared = Arc::new(Shared::new(
            Arc::new(SystemClock),
            registry,
            saves,
            Arc::default(),
        ));
        let (tx, frames) = mpsc::channel(64);
        if linked {
            shared.hub().register_link(&daemon, tx);
        }
        Rig {
            shared,
            daemon,
            frames,
            _saving: saving,
        }
    }

    /// Every conversation opened on the link, as `(build, when)`, each ended by the daemon at
    /// once (`StreamEnded`), until `until` has passed.
    async fn ending_every_conversation(rig: &mut Rig, until: Duration) -> Vec<(String, Instant)> {
        let start = Instant::now();
        let mut opened = Vec::new();
        while let Ok(Some(frame)) = tokio::time::timeout_at(start + until, rig.frames.recv()).await
        {
            let Ok(routed) = decode_routed_payload(&frame) else {
                continue;
            };
            let RoutedBody::Opaque(inner) = routed.body else {
                continue;
            };
            let text = String::from_utf8_lossy(inner);
            let build = [BUILD, "orchestrator-list"]
                .into_iter()
                .find(|b| text.contains(b));
            if let Some(build) = build {
                opened.push((build.to_owned(), Instant::now()));
                rig.shared
                    .hub()
                    .from_daemon(&rig.daemon, routed.header.conn.0, 1, None, &[]);
            }
        }
        opened
    }

    fn gaps(opened: &[(String, Instant)], build: &str) -> Vec<f64> {
        let at: Vec<Instant> = opened
            .iter()
            .filter(|(b, _)| b == build)
            .map(|(_, t)| *t)
            .collect();
        at.windows(2)
            .map(|w| (w[1] - w[0]).as_secs_f64().round())
            .collect()
    }

    /// SC-009: a watch the daemon ends again and again is reopened after 1 s, 2 s, 4 s, 8 s, and a
    /// list made on each feed pass in between asks the daemon once per step, not once per pass.
    /// Red on `origin/main`, where the feed attached to the daemon on every pass.
    #[tokio::test(start_paused = true)]
    async fn a_watch_that_keeps_ending_backs_off_and_the_feed_does_not_ask_per_pass() {
        let mut rig = rig(true);
        let watches = Arc::new(Watches::new(Arc::clone(&rig.shared)));
        watches.start();
        let passes = tokio::spawn({
            let (watches, shared) = (Arc::clone(&watches), Arc::clone(&rig.shared));
            async move {
                // The feed's pass, every 100 ms for 20 s.
                for _ in 0..200 {
                    let _ = super::super::list::gather_watched(
                        &shared,
                        ListKind::Projects,
                        Some(&watches),
                    )
                    .await;
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
        });
        let opened = ending_every_conversation(&mut rig, Duration::from_secs(20)).await;
        passes.await.unwrap();

        let watched = gaps(&opened, BUILD);
        assert!(watched.len() >= 3, "{opened:?}");
        assert_eq!(watched[..3], [1.0, 2.0, 4.0], "{opened:?}");
        let asked = opened.iter().filter(|(b, _)| b != BUILD).count();
        let steps = opened.iter().filter(|(b, _)| b == BUILD).count();
        assert!(
            asked <= steps + 1,
            "{asked} asks over {steps} watches: an ask per backoff step at most"
        );
    }

    /// #2286 M9: a stuck unit's second silent window stops the session at once and starts it again
    /// when the ladder's backoff is up; nothing else the ladder asks reaches the daemon.
    #[tokio::test(start_paused = true)]
    async fn a_stuck_unit_is_stopped_then_started_again_at_the_backoff() {
        use crate::coordination::unit_supervision::UnitAction;
        let mut rig = rig(true);
        let session = SessionId(uuid::Uuid::from_u128(7));
        act_on(&rig.shared, rig.daemon.as_str(), session, &UnitAction::None);
        act_on(
            &rig.shared,
            rig.daemon.as_str(),
            session,
            &UnitAction::Resume { at: 0 },
        );
        act_on(
            &rig.shared,
            rig.daemon.as_str(),
            session,
            &UnitAction::KillAndResume {
                at: unix_now() + 30,
            },
        );
        let start = Instant::now();
        let mut seen: Vec<(&str, u64)> = Vec::new();
        while let Ok(Some(frame)) =
            tokio::time::timeout_at(start + Duration::from_secs(40), rig.frames.recv()).await
        {
            let Ok(routed) = decode_routed_payload(&frame) else {
                continue;
            };
            let RoutedBody::Opaque(inner) = routed.body else {
                continue;
            };
            let text = String::from_utf8_lossy(inner);
            for word in ["SessionStop", "SessionStart"] {
                if text.contains(word) {
                    seen.push((word, start.elapsed().as_secs()));
                }
            }
        }
        assert_eq!(seen.len(), 2, "{seen:?}");
        assert_eq!(seen[0].0, "SessionStop");
        assert!(seen[0].1 <= 1, "{seen:?}");
        assert_eq!(seen[1].0, "SessionStart");
        assert!((29..=31).contains(&seen[1].1), "{seen:?}");
    }

    /// T061: with no link there is nothing to watch from: the one-shot ask answers (offline), and
    /// the same before the feed polls.
    #[tokio::test(start_paused = true)]
    async fn a_daemon_without_a_link_or_a_polling_feed_is_asked() {
        let rig_unlinked = rig(false);
        let watches = Watches::new(Arc::clone(&rig_unlinked.shared));
        assert!(matches!(
            watches.rows(&rig_unlinked.daemon).await,
            Rows::Ask
        ));
        watches.start();
        assert!(matches!(
            watches.rows(&rig_unlinked.daemon).await,
            Rows::Ask
        ));
        let mut linked = rig(true);
        let idle = Watches::new(Arc::clone(&linked.shared));
        assert!(matches!(idle.rows(&linked.daemon).await, Rows::Ask));
        assert!(linked.frames.try_recv().is_err(), "no watch was started");
    }

    /// The second of the backoff: with no link the wait doubles too, and a link that comes back
    /// ends it at the next list.
    #[tokio::test(start_paused = true)]
    async fn a_watch_with_no_link_waits_longer_each_time_until_the_link_is_back() {
        let mut rig = rig(false);
        let watches = Arc::new(Watches::new(Arc::clone(&rig.shared)));
        watches.start();
        let _ = watches.rows(&rig.daemon).await;
        tokio::time::sleep(Duration::from_secs(5)).await;
        // Tries at 0 s, 1 s, 3 s: not one a second.
        let tries = watches.entries()[&rig.daemon].seen.borrow().step;
        assert_eq!(tries, 3, "the waits double");
        let (tx, frames) = mpsc::channel(64);
        rig.shared.hub().register_link(&rig.daemon, tx);
        rig.frames = frames;
        let _ = watches.rows(&rig.daemon).await;
        let opened = ending_every_conversation(&mut rig, Duration::from_millis(100)).await;
        assert!(
            opened.iter().any(|(b, _)| b == BUILD),
            "a list that sees the link back has the watch look at once: {opened:?}"
        );
    }

    pub(crate) fn summary(session: SessionId, title: SessionLabel) -> SessionSummary {
        SessionSummary {
            daemon: Default::default(),
            id: session,
            worktree_dir: None,
            title,
            lifecycle: WireLifecycle::Running,
            activity: ActivitySignal::Unknown,
            provider: AiCli::ClaudeCode,
            kind: Default::default(),
            permission_mode: Default::default(),
            auto_unavailable: false,
            model: Default::default(),
            effort: Default::default(),
            env_received: Vec::new(),
            binding_notice: None,
            lost_to_oom: false,
            context_tokens: None,
            last_activity_at: None,
            compactions: 0,
            reported_model: None,
            closing_question: None,
            input_serial: 0,
            live_shells: Vec::new(),
            attention_seq: 0,
            unread: false,
            origin: None,
            agents: Vec::new(),
            main: false,
            paused_on_user: false,
            hook_activity: None,
            interrupted_at: None,
            state_since: None,
        }
    }

    fn requested(id: u64, operation: ConfirmOperation) -> DaemonMsg {
        DaemonMsg::ConfirmationRequested {
            issue: None,
            id,
            project: std::path::PathBuf::from("/p"),
            caller: SessionId::new(),
            caller_label: "main".to_owned(),
            operation,
            target_label: "fix login".to_owned(),
            expires_in_ms: 60_000,
            loss: None,
            self_targeted: false,
            target_daemon: None,
            retained: false,
        }
    }

    /// #2349 US3: the daemon's re-announcement of a prompt past its 60 s (same id, `retained`,
    /// the retained period's time left) replaces the held one in place, and is listed retained.
    #[test]
    fn a_retained_re_announcement_replaces_the_held_prompt_in_place() {
        let now = Instant::now();
        let mut held = Vec::new();
        apply_confirmation(&mut held, &requested(1, ConfirmOperation::SendInput), now);
        let mut again = requested(1, ConfirmOperation::SendInput);
        if let DaemonMsg::ConfirmationRequested {
            expires_in_ms,
            retained,
            ..
        } = &mut again
        {
            *expires_in_ms = 540_000;
            *retained = true;
        }
        apply_confirmation(&mut held, &again, now);
        assert_eq!(held.len(), 1);
        assert!(held[0].retained);
        assert_eq!(held[0].deadline, now + Duration::from_secs(540));
    }

    /// #2284: a prompt the daemon shows its windows is held until it withdraws it, so the web
    /// client can show it; a replay of one held replaces it. Red on `origin/main`, where the watch
    /// drained these messages and no browser ever saw a confirmation.
    #[test]
    fn a_confirmation_is_held_until_the_daemon_withdraws_it() {
        let now = Instant::now();
        let mut held = Vec::new();
        assert!(apply_confirmation(
            &mut held,
            &requested(1, ConfirmOperation::StopSession),
            now
        ));
        assert!(apply_confirmation(
            &mut held,
            &requested(2, ConfirmOperation::DeleteSession),
            now
        ));
        assert!(apply_confirmation(
            &mut held,
            &requested(1, ConfirmOperation::StopSession),
            now
        ));
        assert_eq!(held.iter().map(|h| h.id).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(held[1].requester, "main");
        assert_eq!(held[1].target, "fix login");
        assert_eq!(held[1].deadline, now + Duration::from_secs(60));
        assert!(apply_confirmation(
            &mut held,
            &DaemonMsg::ConfirmationWithdrawn { id: 2 },
            now
        ));
        assert_eq!(held.iter().map(|h| h.id).collect::<Vec<_>>(), [1]);
        assert!(!apply_confirmation(
            &mut held,
            &DaemonMsg::CatalogChanged {
                catalog: Default::default()
            },
            now
        ));
    }

    /// #2284: what a worktree delete would lose is counted with the entries beyond the lists, and
    /// every operation maps to its client-API name.
    #[test]
    fn a_worktree_delete_holds_what_it_would_lose_and_every_operation_is_named() {
        let loss = micold_core::platform::protocol::messages::LossSummary {
            files: vec!["a".to_owned(), "b".to_owned()],
            files_more: 3,
            commits: Vec::new(),
            commits_more: 4,
            unreadable: false,
        };
        let mut msg = requested(
            9,
            ConfirmOperation::DeleteWorktree {
                stop_sessions: true,
                delete_branch: false,
            },
        );
        if let DaemonMsg::ConfirmationRequested {
            loss: slot,
            self_targeted,
            ..
        } = &mut msg
        {
            *slot = Some(loss);
            *self_targeted = true;
        }
        let mut held = Vec::new();
        assert!(apply_confirmation(&mut held, &msg, Instant::now()));
        assert_eq!(held[0].unsaved_files, Some(5));
        assert_eq!(held[0].unpushed_commits, Some(4));
        assert!(held[0].self_targeted);
        for (operation, want) in [
            (
                ConfirmOperation::DeleteWorktree {
                    stop_sessions: false,
                    delete_branch: false,
                },
                ConfirmationOperation::DeleteWorktree,
            ),
            (
                ConfirmOperation::DeleteSession,
                ConfirmationOperation::DeleteSession,
            ),
            (
                ConfirmOperation::StopSession,
                ConfirmationOperation::StopSession,
            ),
            (
                ConfirmOperation::InterruptSession,
                ConfirmationOperation::InterruptSession,
            ),
            (
                ConfirmOperation::SendInput,
                ConfirmationOperation::SendInput,
            ),
            (
                ConfirmOperation::AdoptWorktree {
                    dir_name: "feat-x".to_owned(),
                    parent: AdoptParent::ProjectRoot,
                },
                ConfirmationOperation::AdoptWorktree,
            ),
        ] {
            assert_eq!(operation_of(&operation), want);
        }
    }

    /// A restart or a give-up arrives as a catalog row, so every project's sessions are observed.
    #[test]
    fn catalog_rows_yield_every_projects_session_summaries() {
        let (a, b) = (SessionId::new(), SessionId::new());
        let mut one = micold_core::platform::protocol::messages::ProjectSnapshot {
            daemon: WireDaemonId::local(),
            identity: Default::default(),
            path: "/repo".into(),
            display_name: "repo".into(),
            is_git_repo: true,
            available: true,
            worktrees: vec![],
            sessions: vec![],
            github_repo: None,
            clone: None,
            area: None,
        };
        one.sessions.push(summary(a, SessionLabel::Pending));
        let mut two = one.clone();
        two.sessions = vec![summary(b, SessionLabel::Pending)];
        let got = catalog_summaries(&[one, two]);
        assert_eq!(got.iter().map(|s| s.id).collect::<Vec<_>>(), [a, b]);
    }

    /// A `SessionChanged` replaces the held summary of that session alone.
    #[test]
    fn a_session_changed_replaces_that_sessions_summary_only() {
        let (a, b) = (SessionId::new(), SessionId::new());
        let mut held = [
            summary(a, SessionLabel::Pending),
            summary(b, SessionLabel::Pending),
        ];
        let renamed = summary(a, SessionLabel::Named("fix login".to_owned()));
        assert!(replace_summary(held.iter_mut(), a, &renamed));
        assert_eq!(held[0], renamed);
        assert_eq!(held[1], summary(b, SessionLabel::Pending));
        assert!(!replace_summary(held.iter_mut(), a, &renamed), "no change");
    }
}
