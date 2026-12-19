//! The backup of this daemon's coordinator state areas to its orchestrator (#2460 M4, FR-022,
//! plan *Design* 8).
//!
//! A daemon whose verdict listed `coordinator-area-backup/1` sends one
//! `ClientMsg::CoordinatorAreaBundle` per area after its commits: [`QUIET`] after the last commit
//! with no further one, and at most [`MAX_WAIT`] after the first commit not yet sent. After each
//! link confirmation every area it holds goes once. A bundle over [`BUNDLE_CAP`] is not sent: the
//! frame carries its head and size alone (the over-cap notice). The rule is pure, so a test drives
//! it with a manual clock, as `facts.rs`'s.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use micold_core::protocol::messages::ClientMsg;
use tokio::sync::mpsc;

use crate::state::DaemonState;
use crate::state_area::{AreaBundle, BUNDLE_CAP};

/// How long an area stays quiet after a commit before its bundle goes.
pub const QUIET: Duration = Duration::from_secs(5);

/// The longest a commit waits to be sent while commits keep coming.
pub const MAX_WAIT: Duration = Duration::from_secs(30);

/// When and how large a daemon sends its areas' bundles; tests shorten them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackupTiming {
    /// The quiet after the last commit.
    pub quiet: Duration,
    /// The longest after the first unsent commit.
    pub max_wait: Duration,
    /// The largest bundle sent; a larger one is the over-cap notice.
    pub cap: u64,
}

impl Default for BackupTiming {
    fn default() -> Self {
        Self {
            quiet: QUIET,
            max_wait: MAX_WAIT,
            cap: BUNDLE_CAP,
        }
    }
}

/// `timing` when the verdict `listed` the backup capability; `None`, and nothing is ever sent,
/// when it did not: an older orchestrator cannot decode the frame.
pub fn enabled<'a>(
    listed: impl IntoIterator<Item = &'a String>,
    timing: BackupTiming,
) -> Option<BackupTiming> {
    micold_core::work_order::takes_area_backup(listed).then_some(timing)
}

/// One area's commits not yet sent.
#[derive(Debug, Clone, Copy)]
struct Unsent {
    /// The first commit not yet sent.
    first: Instant,
    /// The last commit.
    last: Instant,
    /// Due at once: the link was just confirmed.
    now: bool,
}

/// Which areas' bundles go when: pure, so a test drives it with a manual clock.
#[derive(Debug)]
pub struct BackupRule {
    timing: BackupTiming,
    unsent: BTreeMap<String, Unsent>,
}

impl BackupRule {
    #[must_use]
    pub fn new(timing: BackupTiming) -> Self {
        Self {
            timing,
            unsent: BTreeMap::new(),
        }
    }

    /// `coordinator`'s area committed at `now`.
    pub fn mark(&mut self, coordinator: &str, now: Instant) {
        self.unsent
            .entry(coordinator.to_owned())
            .and_modify(|u| u.last = now)
            .or_insert(Unsent {
                first: now,
                last: now,
                now: false,
            });
    }

    /// `coordinator`'s area goes at once: the link was just confirmed.
    pub fn mark_now(&mut self, coordinator: &str, now: Instant) {
        self.mark(coordinator, now);
        if let Some(unsent) = self.unsent.get_mut(coordinator) {
            unsent.now = true;
        }
    }

    /// The areas whose bundle goes at `now`, by coordinator.
    #[must_use]
    pub fn due(&self, now: Instant) -> Vec<String> {
        self.unsent
            .iter()
            .filter(|(_, u)| now >= self.due_at(u))
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// The earliest moment an area is due, if any is waiting.
    #[must_use]
    pub fn next_due(&self) -> Option<Instant> {
        self.unsent.values().map(|u| self.due_at(u)).min()
    }

    fn due_at(&self, unsent: &Unsent) -> Instant {
        if unsent.now {
            unsent.first
        } else {
            (unsent.last + self.timing.quiet).min(unsent.first + self.timing.max_wait)
        }
    }

    /// `coordinator`'s bundle went (or its area is gone): nothing of it waits.
    pub fn sent(&mut self, coordinator: &str) {
        self.unsent.remove(coordinator);
    }

    /// `coordinator`'s bundle could not go at `now` (a full queue, a failed `git`): it stays
    /// unsent and is due again after the quiet.
    pub fn retry(&mut self, coordinator: &str, now: Instant) {
        self.unsent.insert(
            coordinator.to_owned(),
            Unsent {
                first: now,
                last: now,
                now: false,
            },
        );
    }
}

/// The frame of `coordinator`'s `bundle`: the bytes, or the over-cap notice when it has none.
#[must_use]
pub fn frame(coordinator: &str, bundle: AreaBundle) -> ClientMsg {
    ClientMsg::CoordinatorAreaBundle {
        coordinator: coordinator.to_owned(),
        head: bundle.head,
        size: bundle.size,
        bundle: bundle.bytes,
    }
}

/// Send `state`'s area bundles on `out` as `timing` says, for as long as the link stands: every
/// area at once, then each after its commits. Bundles are made one at a time on a blocking thread,
/// so an area's bundles go in the order they were made. A full queue leaves the area unsent.
pub async fn send(
    state: Arc<DaemonState>,
    timing: BackupTiming,
    out: mpsc::Sender<Bytes>,
    encode: fn(&ClientMsg) -> Bytes,
) {
    let mut rule = BackupRule::new(timing);
    let listing = Arc::clone(&state);
    let held = tokio::task::spawn_blocking(move || listing.area_ids())
        .await
        .unwrap_or_default();
    let now = Instant::now();
    for coordinator in held {
        rule.mark_now(&coordinator, now);
    }
    let dirty = Arc::clone(state.dirty_areas());
    loop {
        for coordinator in dirty.take() {
            rule.mark(&coordinator, Instant::now());
        }
        for coordinator in rule.due(Instant::now()) {
            let (making, id) = (Arc::clone(&state), coordinator.clone());
            let made = tokio::task::spawn_blocking(move || making.area_bundle(&id, timing.cap))
                .await
                .unwrap_or_else(|e| Err(std::io::Error::other(e)));
            match made {
                Ok(Some(bundle)) => {
                    if out.try_send(encode(&frame(&coordinator, bundle))).is_ok() {
                        rule.sent(&coordinator);
                    } else {
                        rule.retry(&coordinator, Instant::now());
                    }
                }
                Ok(None) => rule.sent(&coordinator),
                Err(e) => {
                    tracing::warn!(coordinator, error = %e, "the state area backup was not made");
                    rule.retry(&coordinator, Instant::now());
                }
            }
        }
        match rule.next_due() {
            Some(at) => {
                tokio::select! {
                    () = dirty.changed() => {}
                    () = tokio::time::sleep_until(at.into()) => {}
                }
            }
            None => dirty.changed().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(t0: Instant, secs: u64) -> Instant {
        t0 + Duration::from_secs(secs)
    }

    #[test]
    fn the_default_timing_is_the_contract_one() {
        let timing = BackupTiming::default();
        assert_eq!(timing.quiet, Duration::from_secs(5));
        assert_eq!(timing.max_wait, Duration::from_secs(30));
        assert_eq!(timing.cap, 4 * 1024 * 1024);
    }

    #[test]
    fn a_bundle_is_due_five_seconds_after_the_last_commit() {
        let t0 = Instant::now();
        let mut rule = BackupRule::new(BackupTiming::default());
        assert!(rule.due(t0).is_empty());
        assert_eq!(rule.next_due(), None);
        rule.mark("c1", t0);
        rule.mark("c1", after(t0, 3));
        assert!(rule.due(after(t0, 7)).is_empty(), "3 s + 5 s not yet");
        assert_eq!(rule.next_due(), Some(after(t0, 8)));
        assert_eq!(rule.due(after(t0, 8)), vec!["c1".to_string()]);
        rule.sent("c1");
        assert!(rule.due(after(t0, 60)).is_empty(), "nothing unsent");
    }

    #[test]
    fn commits_that_keep_coming_are_sent_thirty_seconds_after_the_first() {
        let t0 = Instant::now();
        let mut rule = BackupRule::new(BackupTiming::default());
        for second in (0..=29).step_by(2) {
            rule.mark("c1", after(t0, second));
            assert!(rule.due(after(t0, second)).is_empty());
        }
        assert_eq!(rule.due(after(t0, 30)), vec!["c1".to_string()]);
    }

    #[test]
    fn every_area_is_due_at_once_after_a_link_confirmation() {
        let t0 = Instant::now();
        let mut rule = BackupRule::new(BackupTiming::default());
        rule.mark_now("c1", t0);
        rule.mark_now("c2", t0);
        assert_eq!(rule.due(t0), vec!["c1".to_string(), "c2".to_string()]);
        rule.sent("c1");
        assert_eq!(rule.due(t0), vec!["c2".to_string()]);
    }

    #[test]
    fn an_unsent_bundle_is_due_again_after_the_quiet() {
        let t0 = Instant::now();
        let mut rule = BackupRule::new(BackupTiming::default());
        rule.mark_now("c1", t0);
        rule.retry("c1", after(t0, 1));
        assert!(rule.due(after(t0, 5)).is_empty());
        assert_eq!(rule.due(after(t0, 6)), vec!["c1".to_string()]);
    }

    #[test]
    fn nothing_is_sent_when_the_verdict_lacks_the_capability() {
        let timing = BackupTiming::default();
        let without = vec![micold_core::work_order::CAP_DAEMON_FACTS.to_owned()];
        assert_eq!(enabled(&without, timing), None);
        let with = vec![micold_core::work_order::CAP_COORDINATOR_AREA_BACKUP.to_owned()];
        assert_eq!(enabled(&with, timing), Some(timing));
    }

    #[test]
    fn an_over_cap_area_sends_the_notice_with_head_and_size() {
        let head = "0123456789abcdef0123456789abcdef01234567".to_string();
        let notice = frame(
            "c1",
            AreaBundle {
                head: head.clone(),
                size: BUNDLE_CAP + 1,
                bytes: None,
            },
        );
        assert_eq!(
            notice,
            ClientMsg::CoordinatorAreaBundle {
                coordinator: "c1".into(),
                head: head.clone(),
                size: BUNDLE_CAP + 1,
                bundle: None,
            }
        );
        let full = frame(
            "c1",
            AreaBundle {
                head,
                size: 2,
                bytes: Some(vec![1, 2]),
            },
        );
        assert!(matches!(
            full,
            ClientMsg::CoordinatorAreaBundle { bundle: Some(b), .. } if b == [1, 2]
        ));
    }
}
