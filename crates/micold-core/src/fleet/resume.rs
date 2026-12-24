//! Resumable routed conns (#1730 FR-007, contracts/resume.md): the pure bookkeeping of one conn
//! direction. The sender keeps every frame it sent in a [`Backlog`] until the receiver acknowledges
//! it, numbering frames densely from 1; the receiver's [`Receiver`] drops what it already has. On
//! relink the receiver names its last seq and the sender replays what follows, preceded by a
//! [`Gap`] when the bounded backlog no longer reaches back that far.

use std::collections::VecDeque;
use std::time::Duration;

use bytes::Bytes;
use serde::{Deserialize, Serialize};

pub use crate::platform::protocol::routing::ConnResume;
use crate::platform::protocol::routing::ConnectionId;

/// How long both sides keep a lost link's conns for a relink (research R6).
pub const RESUME_WINDOW: Duration = Duration::from_secs(15 * 60);

/// A receiver acknowledges at most this often...
pub const ACK_INTERVAL: Duration = Duration::from_secs(1);

/// ...or after this many frames, whichever comes first.
pub const ACK_EVERY: u64 = 256;

/// The most frames one conn direction keeps unacknowledged (research R5).
pub const MAX_BACKLOG_FRAMES: usize = 65_536;

/// The most bytes one conn direction keeps unacknowledged (research R5).
pub const MAX_BACKLOG_BYTES: usize = 64 * 1024 * 1024;

/// How much a [`Backlog`] keeps, whichever limit is reached first. Tests inject a tiny one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BacklogBound {
    /// Frames.
    pub frames: usize,
    /// Bytes, summed over the frames' payloads.
    pub bytes: usize,
}

impl Default for BacklogBound {
    fn default() -> Self {
        Self {
            frames: MAX_BACKLOG_FRAMES,
            bytes: MAX_BACKLOG_BYTES,
        }
    }
}

/// What a daemon announces of one parked conn in its link preamble (FR-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnPosition {
    /// The conn.
    pub conn: ConnectionId,
    /// The oldest outbound seq it still holds (`next_seq` when it holds none).
    pub oldest_seq: u64,
    /// The seq its next outbound frame will get.
    pub next_seq: u64,
    /// The last inbound seq it received.
    pub inbound_last: u64,
    /// The conn's server has ended; its backlog ends with the end frame.
    pub ended: bool,
}

/// Frames a receiver will never get, because the backlog evicted them. `None` counts are
/// "unknown" (the orchestrator restarted and holds no position, FR-008).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gap {
    /// Frames lost.
    pub frames: Option<u64>,
    /// Bytes lost.
    pub bytes: Option<u64>,
}

/// What a receiver at `last_seq` is sent on relink: a gap first when there is one, then frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replay {
    /// The evicted frames after `last_seq`, when there are any.
    pub gap: Option<Gap>,
    /// The seq of the last evicted frame, which a gap notice carries so the frames after it are
    /// dense again. Meaningful only with `gap`.
    pub gap_seq: u64,
    /// The retained frames after `last_seq`, in order.
    pub frames: Vec<(u64, Bytes)>,
}

/// The most evicted frames a [`Backlog`] remembers one by one; older evictions are summed into one
/// count, so a long outage costs a fixed amount of memory (their exact bytes are then unknown).
const EVICTED_DETAIL: usize = 65_536;

/// One conn direction's sent, unacknowledged frames.
///
/// Eviction takes the oldest unacknowledged frame, so the evicted frames are always the contiguous
/// seqs between the last acknowledged one and [`Backlog::oldest_seq`]: their count is exact for
/// any receiver position. Their bytes are kept per frame for the last [`EVICTED_DETAIL`] of them.
#[derive(Debug, Clone)]
pub struct Backlog {
    frames: VecDeque<(u64, Bytes)>,
    bytes: usize,
    next_seq: u64,
    acked: u64,
    /// The latest evicted, unacknowledged frames, `(seq, bytes)`, in seq order.
    evicted: VecDeque<(u64, usize)>,
    /// Evictions older than `evicted` holds: the last such seq. Their bytes are not kept.
    summed_through: u64,
    bound: BacklogBound,
}

impl Default for Backlog {
    fn default() -> Self {
        Self::new(BacklogBound::default())
    }
}

impl Backlog {
    /// An empty backlog whose first frame gets seq 1.
    pub fn new(bound: BacklogBound) -> Self {
        Self {
            frames: VecDeque::new(),
            bytes: 0,
            next_seq: 1,
            acked: 0,
            evicted: VecDeque::new(),
            summed_through: 0,
            bound,
        }
    }

    /// The seq the next pushed frame gets.
    pub fn next_seq(&self) -> u64 {
        self.next_seq
    }

    /// The oldest seq still held; [`Self::next_seq`] when none is.
    pub fn oldest_seq(&self) -> u64 {
        self.frames.front().map_or(self.next_seq, |(seq, _)| *seq)
    }

    /// Keep `frame` (which carries [`Self::next_seq`]) and return its seq. The oldest frames past
    /// the bound are evicted and counted.
    pub fn push(&mut self, frame: Bytes) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.bytes += frame.len();
        self.frames.push_back((seq, frame));
        while self.frames.len() > self.bound.frames || self.bytes > self.bound.bytes {
            let Some((old, payload)) = self.frames.pop_front() else {
                break;
            };
            self.bytes -= payload.len();
            self.evicted.push_back((old, payload.len()));
            if self.evicted.len() > EVICTED_DETAIL {
                if let Some((summed, _)) = self.evicted.pop_front() {
                    self.summed_through = summed;
                }
            }
        }
        seq
    }

    /// The receiver has every frame up to `seq`: forget them.
    pub fn ack(&mut self, seq: u64) {
        self.acked = self.acked.max(seq);
        while self.frames.front().is_some_and(|(s, _)| *s <= self.acked) {
            if let Some((_, payload)) = self.frames.pop_front() {
                self.bytes -= payload.len();
            }
        }
        while self.evicted.front().is_some_and(|(s, _)| *s <= self.acked) {
            self.evicted.pop_front();
        }
    }

    /// What a receiver that last got `last_seq` is sent: the evicted frames after it as a gap,
    /// then the retained ones.
    pub fn replay_from(&self, last_seq: u64) -> Replay {
        // Every seq between the receiver's last and the oldest kept was evicted.
        let gap_seq = self.oldest_seq() - 1;
        // A receiver behind the acknowledged seq (a stale position) lost nothing it acknowledged.
        let count = gap_seq.saturating_sub(last_seq.max(self.acked));
        let bytes = (last_seq.max(self.acked) >= self.summed_through).then(|| {
            self.evicted
                .iter()
                .filter(|(s, _)| *s > last_seq)
                .map(|(_, n)| *n as u64)
                .sum()
        });
        Replay {
            gap: (count > 0).then_some(Gap {
                frames: Some(count),
                bytes,
            }),
            gap_seq,
            frames: self
                .frames
                .iter()
                .filter(|(s, _)| *s > last_seq)
                .cloned()
                .collect(),
        }
    }

    /// Frames held now.
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Whether none is held.
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }
}

/// What a [`Receiver`] makes of an incoming seq.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accept {
    /// The next frame: deliver it.
    New,
    /// Already delivered: drop it silently.
    Duplicate,
    /// After a gap of this many frames (a gap notice covers them): deliver it.
    Gap(u64),
}

/// The receiving side of one conn direction.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Receiver {
    last_seq: u64,
}

impl Receiver {
    /// The last seq delivered.
    pub fn last_seq(&self) -> u64 {
        self.last_seq
    }

    /// Take `seq`: a duplicate is refused, anything newer becomes the last delivered.
    pub fn accept(&mut self, seq: u64) -> Accept {
        if seq <= self.last_seq {
            return Accept::Duplicate;
        }
        let skipped = seq - self.last_seq - 1;
        self.last_seq = seq;
        if skipped == 0 {
            Accept::New
        } else {
            Accept::Gap(skipped)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(n: usize) -> Bytes {
        Bytes::from(vec![7_u8; n])
    }

    fn seqs(replay: &Replay) -> Vec<u64> {
        replay.frames.iter().map(|(s, _)| *s).collect()
    }

    #[test]
    fn seqs_are_dense_from_one() {
        let mut backlog = Backlog::default();
        let got: Vec<u64> = (0..5).map(|_| backlog.push(frame(3))).collect();
        assert_eq!(got, vec![1, 2, 3, 4, 5]);
        assert_eq!(backlog.next_seq(), 6);
        assert_eq!(backlog.oldest_seq(), 1);
    }

    #[test]
    fn an_ack_trims_what_it_covers() {
        let mut backlog = Backlog::default();
        for _ in 0..5 {
            backlog.push(frame(1));
        }
        backlog.ack(3);
        assert_eq!(backlog.len(), 2);
        assert_eq!(backlog.oldest_seq(), 4);
        // An older ack changes nothing.
        backlog.ack(1);
        assert_eq!(backlog.len(), 2);
        backlog.ack(5);
        assert!(backlog.is_empty());
        assert_eq!(backlog.oldest_seq(), 6);
    }

    #[test]
    fn replay_sends_what_follows_the_receivers_last_seq() {
        let mut backlog = Backlog::default();
        for _ in 0..6 {
            backlog.push(frame(1));
        }
        backlog.ack(2);
        let replay = backlog.replay_from(4);
        assert_eq!(replay.gap, None);
        assert_eq!(seqs(&replay), vec![5, 6]);
        assert!(backlog.replay_from(6).frames.is_empty());
    }

    #[test]
    fn eviction_past_the_frame_bound_is_counted_as_a_gap() {
        let mut backlog = Backlog::new(BacklogBound {
            frames: 3,
            bytes: usize::MAX,
        });
        for n in 1..=7 {
            backlog.push(frame(n));
        }
        assert_eq!(backlog.oldest_seq(), 5);
        let replay = backlog.replay_from(2);
        // Seqs 3 and 4 were evicted after the receiver's 2: 3 + 4 bytes.
        assert_eq!(
            replay.gap,
            Some(Gap {
                frames: Some(2),
                bytes: Some(7)
            })
        );
        assert_eq!(replay.gap_seq, 4);
        assert_eq!(seqs(&replay), vec![5, 6, 7]);
        // A receiver that had everything evicted sees no gap.
        assert_eq!(backlog.replay_from(4).gap, None);
    }

    #[test]
    fn eviction_past_the_byte_bound_is_counted_too() {
        let mut backlog = Backlog::new(BacklogBound {
            frames: usize::MAX,
            bytes: 10,
        });
        backlog.push(frame(6));
        backlog.push(frame(6));
        assert_eq!(backlog.len(), 1);
        let replay = backlog.replay_from(0);
        assert_eq!(
            replay.gap,
            Some(Gap {
                frames: Some(1),
                bytes: Some(6)
            })
        );
        assert_eq!(seqs(&replay), vec![2]);
    }

    #[test]
    fn an_ack_forgets_the_evictions_it_covers() {
        let mut backlog = Backlog::new(BacklogBound {
            frames: 1,
            bytes: usize::MAX,
        });
        for _ in 0..4 {
            backlog.push(frame(1));
        }
        backlog.ack(2);
        let replay = backlog.replay_from(2);
        assert_eq!(
            replay.gap,
            Some(Gap {
                frames: Some(1),
                bytes: Some(1)
            })
        );
        assert_eq!(seqs(&replay), vec![4]);
    }

    #[test]
    fn evictions_past_the_detail_keep_an_exact_count_and_unknown_bytes() {
        let mut backlog = Backlog::new(BacklogBound {
            frames: 1,
            bytes: usize::MAX,
        });
        let total = EVICTED_DETAIL as u64 + 10;
        for _ in 0..total {
            backlog.push(frame(2));
        }
        assert!(backlog.evicted.len() <= EVICTED_DETAIL, "bounded memory");
        let early = backlog.replay_from(0);
        assert_eq!(
            early.gap,
            Some(Gap {
                frames: Some(total - 1),
                bytes: None
            })
        );
        let late = backlog.replay_from(total - 3);
        assert_eq!(
            late.gap,
            Some(Gap {
                frames: Some(2),
                bytes: Some(4)
            })
        );
    }

    #[test]
    fn a_stale_position_behind_the_ack_sees_no_gap() {
        let mut backlog = Backlog::default();
        for _ in 0..10 {
            backlog.push(frame(1));
        }
        backlog.ack(10);
        let replay = backlog.replay_from(7);
        assert_eq!(replay.gap, None);
        assert!(replay.frames.is_empty());
    }

    #[test]
    fn a_receiver_drops_duplicates_and_reports_gaps() {
        let mut receiver = Receiver::default();
        assert_eq!(receiver.accept(1), Accept::New);
        assert_eq!(receiver.accept(2), Accept::New);
        assert_eq!(receiver.accept(2), Accept::Duplicate);
        assert_eq!(receiver.accept(1), Accept::Duplicate);
        assert_eq!(receiver.accept(5), Accept::Gap(2));
        assert_eq!(receiver.last_seq(), 5);
        assert_eq!(receiver.accept(6), Accept::New);
    }

    #[test]
    fn push_ack_replay_loop_never_loses_a_frame_without_a_gap() {
        // Property-style: a receiver that acks now and then and resumes at random points gets
        // every seq exactly once, counting gaps, for several bounds.
        for bound in [1_usize, 2, 5, 64] {
            let mut backlog = Backlog::new(BacklogBound {
                frames: bound,
                bytes: usize::MAX,
            });
            let mut receiver = Receiver::default();
            let mut accounted = 0_u64;
            for step in 1..=200_u64 {
                backlog.push(frame((step % 7) as usize + 1));
                if step % 13 == 0 {
                    let replay = backlog.replay_from(receiver.last_seq());
                    if let Some(gap) = replay.gap {
                        accounted += gap.frames.unwrap();
                        receiver.accept(replay.gap_seq);
                    }
                    for (seq, _) in replay.frames {
                        assert_eq!(receiver.accept(seq), Accept::New, "bound {bound}");
                        accounted += 1;
                    }
                    backlog.ack(receiver.last_seq());
                }
            }
            let replay = backlog.replay_from(receiver.last_seq());
            accounted +=
                replay.gap.and_then(|g| g.frames).unwrap_or(0) + replay.frames.len() as u64;
            assert_eq!(accounted, 200, "bound {bound}");
        }
    }
}
