//! A PTY process's output log and its live readers (#2061, research R1, R4).
//!
//! The reader thread of [`crate::sessions::supervisor::PtySession`] appends every chunk it reads here before
//! the VT parser sees it. A connection opens a reader with [`OutputLog::open`]: the replay and the
//! subscription are taken under one lock, so the replay followed by the live chunks covers every
//! byte from the reader's position once (`data-model.md`, FR-012).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use micold_core::platform::protocol::messages::TerminalLogCursor;
use micold_core::sessions::terminal_log::{Replay, TerminalLog};
use tokio::sync::mpsc;

/// The epoch counter: one value per PTY process this daemon process started (research R4).
static NEXT_EPOCH: AtomicU64 = AtomicU64::new(0);

/// Where this daemon process's epochs start: its start time in microseconds, so a restarted
/// daemon never reuses an epoch a client still holds (review A).
fn epoch_base() -> u64 {
    static BASE: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *BASE.get_or_init(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_micros() as u64)
    })
}

/// Live chunks a reader may fall behind by before it is dropped; it then reopens from its
/// position and gets a gap for what the ring evicted (at most 8 KiB each, so about 2 MiB).
pub const LIVE_QUEUE: usize = 256;

/// A live chunk: its position and its bytes.
pub type LogChunk = (u64, Arc<[u8]>);

/// One PTY process's output log.
#[derive(Debug)]
pub struct OutputLog {
    inner: Mutex<Inner>,
}

#[derive(Debug)]
struct Inner {
    log: TerminalLog,
    readers: Vec<mpsc::Sender<LogChunk>>,
    /// The PTY reached end of file: no reader is added, every open one ends.
    closed: bool,
}

/// What a reader opening the log gets before the live chunks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    /// The log's epoch.
    pub epoch: u64,
    /// The oldest retained position.
    pub start: u64,
    /// The reader's position belonged to another epoch: it starts over from `start`.
    pub reset: bool,
    /// The retained bytes from the reader's position, and the range it lost.
    pub replay: Replay,
    /// The process's output is complete: nothing follows the replay.
    pub closed: bool,
}

impl OutputLog {
    /// Whether the process's output is complete.
    pub fn is_closed(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).closed
    }
}

impl Default for OutputLog {
    fn default() -> Self {
        Self::new()
    }
}

impl OutputLog {
    /// An empty log for a process that starts now, with the next epoch.
    pub fn new() -> Self {
        let epoch = epoch_base() + NEXT_EPOCH.fetch_add(1, Ordering::Relaxed);
        Self::from_log(TerminalLog::new(epoch))
    }

    /// A log over `log` (tests choose the capacity).
    pub fn from_log(log: TerminalLog) -> Self {
        Self {
            inner: Mutex::new(Inner {
                log,
                readers: Vec::new(),
                closed: false,
            }),
        }
    }

    /// Ends every reader: the process's output is complete.
    pub fn close(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.closed = true;
        inner.readers.clear();
    }

    /// Appends `bytes` and hands them to every open reader; a reader whose receiver is gone or
    /// that fell [`LIVE_QUEUE`] chunks behind is dropped.
    pub fn append(&self, bytes: &[u8]) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let pos = inner.log.append(bytes);
        if inner.readers.is_empty() {
            return;
        }
        let chunk: Arc<[u8]> = Arc::from(bytes);
        inner
            .readers
            .retain(|reader| reader.try_send((pos, Arc::clone(&chunk))).is_ok());
    }

    /// Opens a reader at `from` (the oldest retained byte when `None` or of another epoch): the
    /// replay, and a receiver of every later chunk. The receiver ends when the log closes or the
    /// reader falls behind; [`Opening::closed`] says which.
    pub fn open(&self, from: Option<TerminalLogCursor>) -> (Opening, mpsc::Receiver<LogChunk>) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let epoch = inner.log.epoch();
        let start = inner.log.start();
        let (reset, position) = match from {
            Some(cursor) if cursor.epoch == epoch => (false, cursor.pos),
            Some(_) => (true, start),
            None => (false, start),
        };
        let replay = inner.log.read_from(position);
        let (tx, rx) = mpsc::channel(LIVE_QUEUE);
        let closed = inner.closed;
        if !closed {
            inner.readers.push(tx);
        }
        (
            Opening {
                epoch,
                start,
                reset,
                replay,
                closed,
            },
            rx,
        )
    }

    /// The log's epoch.
    pub fn epoch(&self) -> u64 {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .log
            .epoch()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_new_log_has_a_later_epoch() {
        let (a, b) = (OutputLog::new(), OutputLog::new());
        assert!(b.epoch() > a.epoch());
    }

    #[test]
    fn a_reader_gets_the_replay_then_each_later_chunk_once() {
        let log = OutputLog::from_log(TerminalLog::with_capacity(7, 4));
        log.append(b"abcdef");
        let (opening, mut rx) = log.open(Some(TerminalLogCursor { epoch: 7, pos: 1 }));
        assert_eq!((opening.epoch, opening.start, opening.reset), (7, 2, false));
        assert_eq!(opening.replay.gap, Some(1..2));
        assert_eq!(opening.replay.bytes, b"cdef".to_vec());
        log.append(b"gh");
        let (pos, bytes) = rx.try_recv().expect("a live chunk");
        assert_eq!((pos, &*bytes), (6, &b"gh"[..]));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_cursor_of_another_epoch_resets_to_the_start() {
        let log = OutputLog::from_log(TerminalLog::new(9));
        log.append(b"xyz");
        let (opening, _rx) = log.open(Some(TerminalLogCursor { epoch: 8, pos: 100 }));
        assert!(opening.reset);
        assert_eq!(
            (opening.replay.from, opening.replay.bytes),
            (0, b"xyz".to_vec())
        );
    }

    #[test]
    fn a_reader_that_falls_behind_is_dropped() {
        let log = OutputLog::from_log(TerminalLog::new(1));
        let (_, mut rx) = log.open(None);
        for _ in 0..=LIVE_QUEUE {
            log.append(b"a");
        }
        assert!(log.inner.lock().unwrap().readers.is_empty());
        let mut got = 0;
        while rx.try_recv().is_ok() {
            got += 1;
        }
        assert_eq!(got, LIVE_QUEUE);
    }

    #[test]
    fn closing_ends_every_reader_and_a_later_open_says_so() {
        let log = OutputLog::from_log(TerminalLog::new(1));
        let (_, mut rx) = log.open(None);
        log.append(b"x");
        log.close();
        assert!(rx.try_recv().is_ok());
        assert!(matches!(
            rx.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        ));
        let (opening, _) = log.open(None);
        assert!(opening.closed);
        assert_eq!(opening.replay.bytes, b"x".to_vec());
    }

    #[test]
    fn a_closed_reader_is_dropped() {
        let log = OutputLog::from_log(TerminalLog::new(1));
        let (_, rx) = log.open(None);
        drop(rx);
        log.append(b"a");
        assert!(log.inner.lock().unwrap().readers.is_empty());
    }
}
