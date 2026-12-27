//! The backup of this daemon's coordinator state areas to its orchestrator (#2460 M4, FR-022,
//! plan *Design* 8).
//!
//! A daemon whose verdict listed `coordinator-area-backup/1` sends one
//! `ClientMsg::CoordinatorAreaBundle` per area after its commits: [`QUIET`] after the last commit
//! with no further one, and at most [`MAX_WAIT`] after the first commit not yet sent. After each
//! link confirmation every area it holds goes once. A bundle over [`BUNDLE_CAP`] is not sent: the
//! frame carries its head and size alone (the over-cap notice). A bundle goes in parts of at most
//! [`PART`] bytes on the link's backup queue, which its writer serves only when no other frame
//! waits: no frame holds the writer past its deadline, and a pong or a routed frame never waits
//! behind more than one part. The rule is pure, so a test drives it with a manual clock, as
//! `facts.rs`'s.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use micold_core::platform::protocol::messages::ClientMsg;
use tokio::sync::mpsc;

use crate::coordination::state_area::{AreaBundle, BUNDLE_CAP};
use crate::platform::state::DaemonState;

/// How long an area stays quiet after a commit before its bundle goes.
pub const QUIET: Duration = Duration::from_secs(5);

/// The longest a commit waits to be sent while commits keep coming.
pub const MAX_WAIT: Duration = Duration::from_secs(30);

/// The most bytes of a bundle in one frame: about 350 KB as base64, written well within the
/// link's 9 s write deadline on an uplink of a few hundred kbit/s.
pub const PART: usize = 256 * 1024;

/// When and how large a daemon sends its areas' bundles; tests shorten them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackupTiming {
    /// The quiet after the last commit.
    pub quiet: Duration,
    /// The longest after the first unsent commit.
    pub max_wait: Duration,
    /// The largest bundle sent; a larger one is the over-cap notice.
    pub cap: u64,
    /// The most bytes of a bundle in one frame.
    pub part: usize,
}

impl Default for BackupTiming {
    fn default() -> Self {
        Self {
            quiet: QUIET,
            max_wait: MAX_WAIT,
            cap: BUNDLE_CAP,
            part: PART,
        }
    }
}

/// `timing` when the verdict `listed` the backup capability; `None`, and nothing is ever sent,
/// when it did not: an older orchestrator cannot decode the frame.
pub fn enabled<'a>(
    listed: impl IntoIterator<Item = &'a String>,
    timing: BackupTiming,
) -> Option<BackupTiming> {
    micold_core::coordination::work_order::takes_area_backup(listed).then_some(timing)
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

/// The frames of `coordinator`'s `bundle`, in order: its bytes in parts of at most `part` bytes,
/// each with its offset, or the over-cap notice alone when it has none.
#[must_use]
pub fn frames(coordinator: &str, bundle: AreaBundle, part: usize) -> Vec<ClientMsg> {
    let one = |offset: usize, bytes: Option<Vec<u8>>| ClientMsg::CoordinatorAreaBundle {
        coordinator: coordinator.to_owned(),
        head: bundle.head.clone(),
        size: bundle.size,
        offset: offset as u64,
        bundle: bytes,
    };
    match &bundle.bytes {
        None => vec![one(0, None)],
        Some(bytes) if bytes.is_empty() => vec![one(0, Some(Vec::new()))],
        Some(bytes) => bytes
            .chunks(part.max(1))
            .enumerate()
            .map(|(i, chunk)| one(i * part.max(1), Some(chunk.to_vec())))
            .collect(),
    }
}

/// Send `state`'s area bundles on `out`, the link's backup queue, as `timing` says, for as long as
/// the link stands: every area at once, then each after its commits. Bundles are made one at a
/// time on a blocking thread and their parts go back to back, waiting for room on the queue, so an
/// area's bundles go in the order they were made.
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
                    for part in frames(&coordinator, bundle, timing.part) {
                        if out.send(encode(&part)).await.is_err() {
                            return; // The link ended.
                        }
                    }
                    rule.sent(&coordinator);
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
        assert_eq!(timing.part, 256 * 1024);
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
        let without = vec![micold_core::coordination::work_order::CAP_DAEMON_FACTS.to_owned()];
        assert_eq!(enabled(&without, timing), None);
        let with =
            vec![micold_core::coordination::work_order::CAP_COORDINATOR_AREA_BACKUP.to_owned()];
        assert_eq!(enabled(&with, timing), Some(timing));
    }

    #[test]
    fn an_over_cap_area_sends_the_notice_alone_with_head_and_size() {
        let head = "0123456789abcdef0123456789abcdef01234567".to_string();
        let notice = frames(
            "c1",
            AreaBundle {
                head: head.clone(),
                size: BUNDLE_CAP + 1,
                bytes: None,
            },
            PART,
        );
        assert_eq!(
            notice,
            vec![ClientMsg::CoordinatorAreaBundle {
                coordinator: "c1".into(),
                head,
                size: BUNDLE_CAP + 1,
                offset: 0,
                bundle: None,
            }]
        );
    }

    /// Review A M4 F1: no frame holds more than a part, so none holds the link's writer past its
    /// deadline; the parts, joined in order at their offsets, are the bundle.
    #[test]
    fn a_bundle_goes_in_parts_no_larger_than_the_part_size_in_order() {
        let bytes: Vec<u8> = (0..10).collect();
        let parts = frames(
            "c1",
            AreaBundle {
                head: "h".into(),
                size: 10,
                bytes: Some(bytes.clone()),
            },
            4,
        );
        let mut joined = Vec::new();
        for part in &parts {
            let ClientMsg::CoordinatorAreaBundle {
                coordinator,
                head,
                size,
                offset,
                bundle: Some(b),
            } = part
            else {
                panic!("a part with bytes: {part:?}");
            };
            assert_eq!(
                (coordinator.as_str(), head.as_str(), *size),
                ("c1", "h", 10)
            );
            assert_eq!(*offset, joined.len() as u64, "parts in order");
            assert!(b.len() <= 4, "a part of {} bytes", b.len());
            joined.extend_from_slice(b);
        }
        assert_eq!(joined, bytes);
        assert_eq!(parts.len(), 3);
    }

    #[test]
    fn an_empty_bundle_is_one_empty_part() {
        let parts = frames(
            "c1",
            AreaBundle {
                head: "h".into(),
                size: 0,
                bytes: Some(Vec::new()),
            },
            4,
        );
        assert!(matches!(
            parts.as_slice(),
            [ClientMsg::CoordinatorAreaBundle { offset: 0, bundle: Some(b), .. }] if b.is_empty()
        ));
    }
}
