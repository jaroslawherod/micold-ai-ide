//! The change feed of `/api/ws` (FR-003, research R5, R8; BUG-2213). One poller lists every second
//! (and at once when a daemon links or leaves, or a daemon's watch sees its catalogue change),
//! diffs the list against the last one and appends the differences to the [`ChangeLog`], which
//! every subscriber reads from. A list opens no conversation with a daemon: the directory reads
//! the rows its per-daemon watches hold (`watch.rs`), which daemons keep current by pushing
//! `CatalogChanged` and `SessionChanged`; watches exist only while the feed polls. The poller runs only while someone subscribes, and ends the watches when the
//! last one leaves; its snapshot and log outlive a stop, so the first pass after a restart
//! appends what changed meanwhile and a resume across the gap stays exact. The epoch is random
//! per process: a resume against another orchestrator process resyncs.

use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use futures_util::FutureExt;
use micold_core::platform::client_api::diff::diff;
use micold_core::platform::client_api::log::{ChangeLog, Since};
use micold_core::platform::client_api::messages::{
    Change, ChangeKind, Position, ResyncReason, Snapshot,
};
use tokio::sync::broadcast;

use crate::fleet::directory::LinkDirectory;

/// How often the poller lists: it reads the rows the watches hold (which apply every catalogue and
/// session push the daemons make) and the registry, and costs no daemon attach. A daemon whose
/// watch is reopening is asked at most once per backoff step.
pub const POLL: Duration = Duration::from_secs(1);

/// The batches a subscriber may fall behind before it reads the log instead.
pub const BACKLOG: usize = 256;

/// The longest one pass may list before it is given up and the next one tries again.
const PASS_DEADLINE: Duration = Duration::from_secs(30);

/// The feed.
pub struct Feed {
    directory: Arc<dyn LinkDirectory>,
    poll: Duration,
    inner: Mutex<Inner>,
    /// Held for a whole pass, so passes finish in the order they list and an older list never
    /// replaces a newer snapshot.
    passing: tokio::sync::Mutex<()>,
    backlog: usize,
    diff: fn(&Snapshot, &Snapshot) -> Vec<ChangeKind>,
}

struct Inner {
    log: ChangeLog,
    snapshot: Option<Snapshot>,
    subscribers: usize,
    polling: bool,
    batches: broadcast::Sender<Vec<Change>>,
}

/// A subscriber's place in the feed: new batches arrive on `batches`. Dropping it unsubscribes.
pub struct Subscription {
    feed: Arc<Feed>,
    /// Every batch appended after the subscription began.
    pub batches: broadcast::Receiver<Vec<Change>>,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.feed.lock().subscribers -= 1;
    }
}

/// The answer to a subscribe.
pub enum Subscribed {
    /// A fresh snapshot; changes after its `seq` follow.
    Snapshot(Subscription, Box<Snapshot>),
    /// The changes after the asked position (maybe none); newer ones follow.
    Resumed(Subscription, Vec<Change>),
    /// The asked position cannot be served.
    ResyncNeeded {
        /// The feed's last seq.
        seq: u64,
        /// Why.
        reason: ResyncReason,
    },
}

/// A random epoch that a JavaScript number holds exactly (53 bits), never 0.
fn random_epoch() -> u64 {
    (uuid::Uuid::new_v4().as_u64_pair().0 >> 11).max(1)
}

impl Feed {
    /// A feed over `directory`, polling every `poll` while subscribed; a subscriber may fall
    /// `backlog` batches behind before it reads the log.
    pub fn new(directory: Arc<dyn LinkDirectory>, poll: Duration, backlog: usize) -> Arc<Self> {
        Arc::new(Self {
            directory,
            poll,
            inner: Mutex::new(Inner {
                log: ChangeLog::new(random_epoch()),
                snapshot: None,
                subscribers: 0,
                polling: false,
                batches: broadcast::channel(backlog.max(1)).0,
            }),
            passing: tokio::sync::Mutex::new(()),
            backlog: backlog.max(1),
            diff,
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The feed's epoch.
    pub fn epoch(&self) -> u64 {
        self.lock().log.epoch()
    }

    /// The feed's last seq.
    pub fn last_seq(&self) -> u64 {
        self.lock().log.last_seq()
    }

    /// Every change after `seq` of the current epoch (for a subscriber that fell behind).
    pub fn since(&self, seq: u64) -> Since {
        let inner = self.lock();
        inner.log.since(inner.log.epoch(), seq)
    }

    /// Subscribe from `since`, or from a fresh snapshot.
    pub async fn subscribe(self: &Arc<Self>, since: Option<Position>) -> Subscribed {
        // A stopped poller's snapshot may be stale: list first.
        let stale = {
            let inner = self.lock();
            inner.snapshot.is_none() || !inner.polling
        };
        if since.is_none() && stale {
            // This subscriber starts the poller below: its first list already reads the watches.
            self.directory.start_watching();
            self.pass().await;
        }
        let mut inner = self.lock();
        let resumed = match since {
            None => None,
            Some(position) => match inner.log.since(position.epoch, position.seq) {
                Since::Changes(changes) => Some(changes),
                Since::ResyncNeeded(reason) => {
                    return Subscribed::ResyncNeeded {
                        seq: inner.log.last_seq(),
                        reason,
                    }
                }
            },
        };
        // Under the lock that appends: the receiver sees exactly the batches after this position.
        let subscription = Subscription {
            feed: Arc::clone(self),
            batches: inner.batches.subscribe(),
        };
        inner.subscribers += 1;
        if !inner.polling {
            inner.polling = true;
            // Under the lock the poller stops under: a stop never ends a start's watches.
            self.directory.start_watching();
            tokio::spawn(Arc::clone(self).poll_while_subscribed());
        }
        match resumed {
            Some(changes) => Subscribed::Resumed(subscription, changes),
            None => {
                let mut snapshot = inner.snapshot.clone().unwrap_or_default();
                snapshot.epoch = inner.log.epoch();
                snapshot.seq = inner.log.last_seq();
                Subscribed::Snapshot(subscription, Box::new(snapshot))
            }
        }
    }

    /// List once, and append and broadcast what changed since the last list. A list that panics or
    /// takes too long is logged and leaves the snapshot for the next pass (#3150): the poller must
    /// outlive it, or every later subscriber gets the same old snapshot until a restart.
    async fn pass(&self) {
        let _passing = self.passing.lock().await;
        let listed = AssertUnwindSafe(self.directory.list()).catch_unwind();
        let new = match tokio::time::timeout(PASS_DEADLINE, listed).await {
            Ok(Ok(new)) => new,
            Ok(Err(_)) => {
                tracing::error!("the feed's list panicked; the last snapshot stays");
                return;
            }
            Err(_) => {
                tracing::error!("the feed's list did not finish; the last snapshot stays");
                return;
            }
        };
        let pushed = self.directory.pushed();
        let mut inner = self.lock();
        // Who subscribed before the first list succeeded holds an empty snapshot: diff from that.
        let empty = Snapshot::default();
        let held = inner.snapshot.as_ref();
        let diffed = match held.or((inner.subscribers > 0).then_some(&empty)) {
            Some(old) => std::panic::catch_unwind(AssertUnwindSafe(|| (self.diff)(old, &new))),
            None => Ok(Vec::new()),
        };
        match diffed {
            Ok(mut kinds) => {
                kinds.extend(pushed);
                if !kinds.is_empty() {
                    let changes = inner.log.append(kinds);
                    // No receiver is not an error: the log keeps the changes for a resume.
                    let _ = inner.batches.send(changes);
                }
            }
            Err(_) => {
                // No changes lead from `old` to `new`: a new epoch and a closed channel make
                // every client reconnect and take the snapshot whole.
                tracing::error!("the feed's diff panicked; its clients start again");
                inner.log = ChangeLog::new(random_epoch());
                inner.batches = broadcast::channel(self.backlog).0;
            }
        }
        inner.snapshot = Some(new);
    }

    async fn poll_while_subscribed(self: Arc<Self>) {
        loop {
            {
                let mut inner = self.lock();
                if inner.subscribers == 0 {
                    inner.polling = false;
                    self.directory.stop_watching();
                    return;
                }
            }
            self.pass().await;
            tokio::select! {
                () = tokio::time::sleep(self.poll) => {}
                () = self.directory.changed() => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use futures_util::future::{BoxFuture, FutureExt};
    use micold_core::platform::client_api::messages::{ContentEntry, Daemon, DaemonStatus};

    use super::*;
    use crate::fleet::directory::ApiError;

    /// Lists `old` slowly the first time and `new` at once after.
    #[derive(Default)]
    struct SlowFirst(AtomicUsize);

    fn snapshot(id: &str) -> Snapshot {
        Snapshot {
            daemons: vec![Daemon {
                id: id.to_owned(),
                name: id.to_owned(),
                status: DaemonStatus::Online,
            }],
            ..Snapshot::default()
        }
    }

    impl LinkDirectory for SlowFirst {
        fn list(&self) -> BoxFuture<'_, Snapshot> {
            let first = self.0.fetch_add(1, Ordering::SeqCst) == 0;
            async move {
                if first {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    snapshot("old")
                } else {
                    snapshot("new")
                }
            }
            .boxed()
        }

        fn read_session<'a>(
            &'a self,
            _: &'a str,
            _: &'a str,
            _: &'a str,
            _: bool,
        ) -> BoxFuture<'a, Result<Vec<ContentEntry>, ApiError>> {
            async { Ok(Vec::new()) }.boxed()
        }

        fn changed(&self) -> BoxFuture<'_, ()> {
            std::future::pending().boxed()
        }
    }

    #[tokio::test]
    async fn concurrent_passes_never_replace_a_newer_list_with_an_older_one() {
        let feed = Feed::new(Arc::new(SlowFirst::default()), POLL, BACKLOG);
        tokio::join!(feed.pass(), async {
            tokio::time::sleep(Duration::from_millis(10)).await;
            feed.pass().await;
        });
        let snapshot = feed.lock().snapshot.clone().unwrap();
        assert_eq!(snapshot.daemons[0].id, "new");
    }

    /// What one list of a [`Script`] does; past the script, it answers `new`.
    enum Step {
        Answer(&'static str),
        Panic,
        Hang,
    }

    struct Script(Mutex<std::collections::VecDeque<Step>>);

    impl Script {
        fn feed(steps: impl IntoIterator<Item = Step>) -> Arc<Feed> {
            let script = Self(Mutex::new(steps.into_iter().collect()));
            Feed::new(Arc::new(script), POLL, BACKLOG)
        }
    }

    impl LinkDirectory for Script {
        fn list(&self) -> BoxFuture<'_, Snapshot> {
            let step = self.0.lock().unwrap().pop_front();
            async move {
                match step {
                    Some(Step::Answer(id)) => snapshot(id),
                    Some(Step::Panic) => panic!("a list that panics"),
                    Some(Step::Hang) => std::future::pending().await,
                    None => snapshot("new"),
                }
            }
            .boxed()
        }

        fn read_session<'a>(
            &'a self,
            _: &'a str,
            _: &'a str,
            _: &'a str,
            _: bool,
        ) -> BoxFuture<'a, Result<Vec<ContentEntry>, ApiError>> {
            async { Ok(Vec::new()) }.boxed()
        }

        fn changed(&self) -> BoxFuture<'_, ()> {
            std::future::pending().boxed()
        }
    }

    /// What a subscriber that arrives now is shown.
    async fn shown(feed: &Arc<Feed>) -> String {
        match feed.subscribe(None).await {
            Subscribed::Snapshot(_, snapshot) => snapshot.daemons[0].id.clone(),
            _ => panic!("expected a snapshot"),
        }
    }

    /// #3150: a pass that panicked or never ended stopped the poller for good while it still counted
    /// as running, so every later subscriber got the same old snapshot until a restart.
    #[tokio::test(start_paused = true)]
    async fn a_failed_pass_does_not_freeze_the_feed() {
        for failure in [Step::Panic, Step::Hang] {
            let feed = Script::feed([Step::Answer("old"), failure]);
            let _first = feed.subscribe(None).await;
            tokio::time::sleep(PASS_DEADLINE * 2).await;
            assert_eq!(shown(&feed).await, "new");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn who_subscribed_before_the_first_list_succeeded_is_sent_its_rows() {
        let feed = Script::feed([Step::Panic]);
        let Subscribed::Snapshot(mut first, empty) = feed.subscribe(None).await else {
            panic!("expected a snapshot");
        };
        assert!(empty.daemons.is_empty());
        let sent = tokio::time::timeout(PASS_DEADLINE, first.batches.recv()).await;
        assert_eq!(sent.expect("sent").expect("open").len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_diff_that_panics_ends_the_subscriptions_and_takes_the_new_list() {
        let feed = Script::feed([Step::Answer("old")]);
        let feed = {
            let mut feed = Arc::into_inner(feed).unwrap();
            feed.diff = |_, _| panic!("a diff that panics");
            Arc::new(feed)
        };
        let Subscribed::Snapshot(mut first, old) = feed.subscribe(None).await else {
            panic!("expected a snapshot");
        };
        tokio::time::sleep(POLL * 3).await;
        assert!(matches!(
            first.batches.try_recv(),
            Err(broadcast::error::TryRecvError::Closed)
        ));
        assert_ne!(feed.epoch(), old.epoch);
        assert_eq!(shown(&feed).await, "new");
    }
}
