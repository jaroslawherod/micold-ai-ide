//! The sending side of one resumable conn direction (#1730, contracts/resume.md), shared by the
//! daemon's virtual conns and the orchestrator's routes: one task numbers each frame from its
//! source, keeps it in the conn's [`Backlog`] until acknowledged, and writes it to the link it is
//! attached to. A lost link leaves it detached: frames are still numbered and kept, so the source
//! (a session's output, a client's requests) never waits on the network. Attaching it to a new link
//! first replays what the receiver lacks, preceded by a gap notice when the backlog overflowed, in
//! the same task as live frames, so nothing is reordered.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use bytes::Bytes;
use micold_core::fleet::resume::{Backlog, BacklogBound, Gap};
use tokio::sync::mpsc;

/// Builds the link payload of a frame given its seq.
pub type Stamp = Box<dyn Fn(u64, &Bytes) -> Bytes + Send + Sync>;

/// What a replay that starts past an overflow sends first, given the seq of the last evicted frame.
pub enum Gapped {
    /// A gap notice; the replay follows it.
    Notice(Bytes),
    /// A frame that ends the conn; nothing follows it. The sender then drops what its source
    /// gives and sends only this frame again on every later attach, until the receiver's end
    /// comes back and its handle is dropped.
    End(Bytes),
}

/// Builds what a replay past an overflow sends first; `None` to send nothing.
pub type GapNotice = Box<dyn Fn(u64, Gap) -> Option<Gapped> + Send + Sync>;

/// Attach the sender to a link whose receiver last got `last_seq`.
struct Attach {
    sink: mpsc::Sender<Bytes>,
    last_seq: u64,
}

/// The handle of one sending task. Dropping it lets the task end once its source has.
pub struct Resender {
    attach: mpsc::UnboundedSender<Attach>,
    backlog: Arc<Mutex<Backlog>>,
    /// The source has ended and its every frame is in the backlog.
    finished: Arc<AtomicBool>,
    task: tokio::task::AbortHandle,
}

impl Resender {
    /// Start sending what `source` yields, attached to `sink` from the first frame when given.
    pub fn spawn(
        source: mpsc::Receiver<Bytes>,
        sink: Option<mpsc::Sender<Bytes>>,
        bound: BacklogBound,
        stamp: Stamp,
        gap: GapNotice,
    ) -> Self {
        let backlog = Arc::new(Mutex::new(Backlog::new(bound)));
        let finished = Arc::new(AtomicBool::new(false));
        let (attach, commands) = mpsc::unbounded_channel();
        let state = Task {
            backlog: Arc::clone(&backlog),
            finished: Arc::clone(&finished),
            stamp,
            gap,
        };
        let task = tokio::spawn(run(source, commands, sink, state)).abort_handle();
        Self {
            attach,
            backlog,
            finished,
            task,
        }
    }

    /// Attach to a new link whose receiver last got `last_seq`: what follows is replayed first.
    pub fn attach(&self, sink: mpsc::Sender<Bytes>, last_seq: u64) {
        let _ = self.attach.send(Attach { sink, last_seq });
    }

    /// Stop sending at once, dropping what waits.
    pub fn abort(&self) {
        self.task.abort();
    }

    /// The receiver has every frame up to `seq`.
    pub fn ack(&self, seq: u64) {
        lock(&self.backlog).ack(seq);
    }

    /// Whether the source has ended with every frame it gave numbered and kept.
    pub fn finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }

    /// `(oldest_seq, next_seq)` of what is held now.
    pub fn position(&self) -> (u64, u64) {
        let backlog = lock(&self.backlog);
        (backlog.oldest_seq(), backlog.next_seq())
    }
}

fn lock(backlog: &Mutex<Backlog>) -> MutexGuard<'_, Backlog> {
    backlog
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What the sending task owns besides its channels.
struct Task {
    backlog: Arc<Mutex<Backlog>>,
    finished: Arc<AtomicBool>,
    stamp: Stamp,
    gap: GapNotice,
}

async fn run(
    mut source: mpsc::Receiver<Bytes>,
    mut commands: mpsc::UnboundedReceiver<Attach>,
    mut sink: Option<mpsc::Sender<Bytes>>,
    task: Task,
) {
    let mut source_open = true;
    let mut commands_open = true;
    // Set once a replay ended the conn: the only frame left to send.
    let mut ending: Option<Bytes> = None;
    while source_open || commands_open {
        tokio::select! {
            biased;
            command = commands.recv(), if commands_open => match command {
                None => {
                    commands_open = false;
                    // Nobody can attach it again: with no link and no handle, nothing is left to do.
                    if sink.is_none() {
                        return;
                    }
                }
                Some(Attach { sink: new, last_seq }) => {
                    sink = Some(new);
                    if let Some(end) = &ending {
                        send(&mut sink, end.clone()).await;
                        sink = None;
                        continue;
                    }
                    let replay = lock(&task.backlog).replay_from(last_seq);
                    let mut frames = Vec::with_capacity(replay.frames.len() + 1);
                    match replay.gap.and_then(|lost| (task.gap)(replay.gap_seq, lost)) {
                        Some(Gapped::Notice(notice)) => frames.push(notice),
                        Some(Gapped::End(end)) => {
                            send(&mut sink, end.clone()).await;
                            sink = None;
                            ending = Some(end);
                            continue;
                        }
                        None => {}
                    }
                    frames.extend(replay.frames.into_iter().map(|(_, f)| f));
                    for frame in frames {
                        if !send(&mut sink, frame).await {
                            break;
                        }
                    }
                }
            },
            frame = source.recv(), if source_open => match frame {
                None => {
                    source_open = false;
                    task.finished.store(true, Ordering::Release);
                }
                // An ended conn takes nothing more.
                Some(_) if ending.is_some() => {}
                Some(frame) => {
                    let payload = {
                        let mut backlog = lock(&task.backlog);
                        let payload = (task.stamp)(backlog.next_seq(), &frame);
                        backlog.push(payload.clone());
                        payload
                    };
                    send(&mut sink, payload).await;
                }
            },
        }
    }
}

/// Write to the attached link; a link gone detaches. `false` when detached.
async fn send(sink: &mut Option<mpsc::Sender<Bytes>>, payload: Bytes) -> bool {
    let Some(tx) = sink else { return false };
    if tx.send(payload).await.is_err() {
        *sink = None;
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbered() -> Stamp {
        Box::new(|seq, frame| {
            let mut out = seq.to_be_bytes().to_vec();
            out.extend_from_slice(frame);
            Bytes::from(out)
        })
    }

    fn seq_of(payload: &Bytes) -> u64 {
        u64::from_be_bytes(payload[..8].try_into().unwrap())
    }

    #[tokio::test]
    async fn a_reattached_sender_replays_then_goes_live_in_order() {
        let (source_tx, source) = mpsc::channel(16);
        let (sink_tx, mut sink) = mpsc::channel(16);
        let resender = Resender::spawn(
            source,
            Some(sink_tx),
            BacklogBound::default(),
            numbered(),
            Box::new(|_, _| None),
        );
        source_tx.send(Bytes::from_static(b"a")).await.unwrap();
        assert_eq!(seq_of(&sink.recv().await.unwrap()), 1);
        drop(sink);
        // Detached: frames are kept.
        source_tx.send(Bytes::from_static(b"b")).await.unwrap();
        source_tx.send(Bytes::from_static(b"c")).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        let (sink_tx, mut sink) = mpsc::channel(16);
        resender.attach(sink_tx, 1);
        source_tx.send(Bytes::from_static(b"d")).await.unwrap();
        let got: Vec<u64> = [
            sink.recv().await.unwrap(),
            sink.recv().await.unwrap(),
            sink.recv().await.unwrap(),
        ]
        .iter()
        .map(seq_of)
        .collect();
        assert_eq!(got, vec![2, 3, 4]);
    }

    #[tokio::test]
    async fn an_ending_gap_is_sent_again_on_every_attach_and_nothing_else() {
        let (source_tx, source) = mpsc::channel(16);
        let resender = Resender::spawn(
            source,
            None,
            BacklogBound {
                frames: 1,
                bytes: usize::MAX,
            },
            numbered(),
            Box::new(|_, _| Some(Gapped::End(Bytes::from_static(b"end")))),
        );
        for _ in 0..3 {
            source_tx.send(Bytes::from_static(b"x")).await.unwrap();
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        for _ in 0..2 {
            let (sink_tx, mut sink) = mpsc::channel(16);
            resender.attach(sink_tx, 0);
            assert_eq!(sink.recv().await.unwrap(), Bytes::from_static(b"end"));
            // The source still drains (its sender never sees a closed queue), and nothing follows.
            source_tx.send(Bytes::from_static(b"y")).await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            assert!(sink.try_recv().is_err());
        }
    }

    #[tokio::test]
    async fn an_overflowed_backlog_sends_its_gap_notice_first() {
        let (source_tx, source) = mpsc::channel(16);
        let resender = Resender::spawn(
            source,
            None,
            BacklogBound {
                frames: 2,
                bytes: usize::MAX,
            },
            numbered(),
            Box::new(|seq, gap| {
                let notice = format!("gap {seq} {:?}", gap.frames.unwrap());
                Some(Gapped::Notice(Bytes::from(notice)))
            }),
        );
        for _ in 0..5 {
            source_tx.send(Bytes::from_static(b"x")).await.unwrap();
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        let (sink_tx, mut sink) = mpsc::channel(16);
        resender.attach(sink_tx, 0);
        assert_eq!(sink.recv().await.unwrap(), Bytes::from_static(b"gap 3 3"));
        assert_eq!(seq_of(&sink.recv().await.unwrap()), 4);
        assert_eq!(seq_of(&sink.recv().await.unwrap()), 5);
        assert_eq!(resender.position(), (4, 6));
        resender.ack(5);
        assert_eq!(resender.position(), (6, 6));
    }
}
