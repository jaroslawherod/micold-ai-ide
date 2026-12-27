//! A session process's raw output, addressed by byte position (#2061, research R1).
//!
//! The daemon keeps one [`TerminalLog`] per running PTY process: every byte the PTY produced, in a
//! ring of at most [`TERMINAL_LOG_BYTES`], each byte addressed by its offset since the process
//! started. A web client renders the bytes itself (xterm.js), and resumes from the position after
//! the last byte it saw: [`TerminalLog::read_from`] answers what is still retained from there, and
//! says which range is gone (FR-005, FR-012, `data-model.md`).
//!
//! Positions never span two processes: a restart is a new log with a new `epoch` (research R4).

use std::collections::VecDeque;
use std::ops::Range;

/// How many bytes of output a log retains (4 MiB, the Edge *Large output* cap).
pub const TERMINAL_LOG_BYTES: usize = 4 * 1024 * 1024;

/// The retained output of one PTY process.
#[derive(Debug, Clone)]
pub struct TerminalLog {
    epoch: u64,
    start: u64,
    ring: VecDeque<u8>,
    capacity: usize,
}

/// What a reader resuming at some position gets: the retained bytes from `from` on, and the range
/// it asked for that is no longer retained.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replay {
    /// The skipped range `requested..start`, when the reader asked for bytes the ring evicted.
    pub gap: Option<Range<u64>>,
    /// The position of the first byte of `bytes`.
    pub from: u64,
    /// The retained bytes `[from, end)`.
    pub bytes: Vec<u8>,
}

impl TerminalLog {
    /// An empty log of the process started as `epoch`, retaining [`TERMINAL_LOG_BYTES`].
    pub fn new(epoch: u64) -> Self {
        Self::with_capacity(epoch, TERMINAL_LOG_BYTES)
    }

    /// An empty log retaining at most `capacity` bytes (at least one).
    pub fn with_capacity(epoch: u64, capacity: usize) -> Self {
        Self {
            epoch,
            start: 0,
            ring: VecDeque::new(),
            capacity: capacity.max(1),
        }
    }

    /// The epoch of the process this log belongs to.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// The position of the oldest retained byte.
    pub fn start(&self) -> u64 {
        self.start
    }

    /// The position after the newest byte: the total output since the process started.
    pub fn end(&self) -> u64 {
        self.start + self.ring.len() as u64
    }

    /// Appends `bytes` and returns the position of their first byte. Evicts the oldest bytes past
    /// the capacity.
    pub fn append(&mut self, bytes: &[u8]) -> u64 {
        let pos = self.end();
        // Evict before extending, so the ring never grows past its capacity (a `VecDeque` keeps
        // whatever it grew to).
        let kept = &bytes[bytes.len().saturating_sub(self.capacity)..];
        let excess = (self.ring.len() + kept.len()).saturating_sub(self.capacity);
        self.ring.drain(..excess);
        self.start += (excess + bytes.len() - kept.len()) as u64;
        self.ring.extend(kept);
        pos
    }

    /// The retained bytes from position `r`. `r` before [`Self::start`] reports the evicted range as
    /// a gap; `r` past [`Self::end`] is clamped to the end (nothing to replay).
    pub fn read_from(&self, r: u64) -> Replay {
        let gap = (r < self.start).then_some(r..self.start);
        let from = r.clamp(self.start, self.end());
        let skip = (from - self.start) as usize;
        Replay {
            gap,
            from,
            bytes: self.ring.iter().skip(skip).copied().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_returns_contiguous_positions_and_read_from_zero_returns_everything() {
        let mut log = TerminalLog::new(3);
        assert_eq!(log.append(b"hello "), 0);
        assert_eq!(log.append(b"world"), 6);
        assert_eq!(log.epoch(), 3);
        assert_eq!(log.end(), 11);
        assert_eq!(
            log.read_from(0),
            Replay {
                gap: None,
                from: 0,
                bytes: b"hello world".to_vec()
            }
        );
    }

    #[test]
    fn read_from_a_mid_position_returns_the_tail() {
        let mut log = TerminalLog::new(1);
        log.append(b"abcdef");
        let replay = log.read_from(4);
        assert_eq!(
            (replay.gap, replay.from, replay.bytes),
            (None, 4, b"ef".to_vec())
        );
    }

    #[test]
    fn the_ring_evicts_the_oldest_bytes_past_its_capacity() {
        let mut log = TerminalLog::with_capacity(1, 4);
        log.append(b"abc");
        log.append(b"def");
        assert_eq!((log.start(), log.end()), (2, 6));
        assert_eq!(log.read_from(2).bytes, b"cdef".to_vec());
    }

    #[test]
    fn the_default_capacity_is_four_mebibytes() {
        let mut log = TerminalLog::new(1);
        log.append(&vec![b'x'; TERMINAL_LOG_BYTES + 10]);
        assert_eq!(log.start(), 10);
        assert_eq!(log.end(), TERMINAL_LOG_BYTES as u64 + 10);
    }

    #[test]
    fn reading_before_the_start_reports_the_evicted_range_as_a_gap() {
        let mut log = TerminalLog::with_capacity(1, 4);
        log.append(b"abcdefgh");
        let replay = log.read_from(1);
        assert_eq!(replay.gap, Some(1..4));
        assert_eq!((replay.from, replay.bytes), (4, b"efgh".to_vec()));
    }

    #[test]
    fn reading_past_the_end_is_clamped_to_the_end() {
        let mut log = TerminalLog::new(1);
        log.append(b"abc");
        let replay = log.read_from(99);
        assert_eq!(
            (replay.gap, replay.from, replay.bytes),
            (None, 3, Vec::new())
        );
    }

    /// Data-model invariant: replay from any `r`, then every later append, covers
    /// `[max(r, start), end)` with no byte twice and none missing.
    #[test]
    fn replay_then_live_appends_deliver_each_byte_exactly_once() {
        let source: Vec<u8> = (0..=255u8).cycle().take(100).collect();
        for r in [0u64, 5, 30, 60, 100, 150] {
            let mut log = TerminalLog::with_capacity(9, 32);
            log.append(&source[..60]);
            let replay = log.read_from(r);
            let mut seen = replay.bytes.clone();
            let mut next = replay.from + replay.bytes.len() as u64;
            for chunk in source[60..].chunks(7) {
                let pos = log.append(chunk);
                assert_eq!(
                    pos, next,
                    "live append is contiguous with the replay (r={r})"
                );
                seen.extend_from_slice(chunk);
                next = pos + chunk.len() as u64;
            }
            assert_eq!(replay.from, r.clamp(28, 60), "r={r}");
            assert_eq!(replay.gap, (r < 28).then_some(r..28), "r={r}");
            assert_eq!(seen, source[replay.from as usize..].to_vec(), "r={r}");
        }
    }
}
