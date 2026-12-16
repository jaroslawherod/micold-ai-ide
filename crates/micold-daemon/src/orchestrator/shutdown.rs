//! Graceful shutdown on SIGTERM (#1742, FR-007, FR-008, research R7). The first SIGTERM or SIGINT
//! starts a drain: `/readyz` fails, listeners stop accepting, peers get a reconnect notice and
//! their tasks finish what is in hand. A watchdog thread forces the exit at the deadline, so the
//! orchestrator beats the Kubernetes grace period even with a stuck write. A later signal is
//! logged and changes nothing.

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use futures_util::{Stream, StreamExt as _};
use micold_core::orchestrator::metrics::Metrics;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use super::ops::Readiness;

/// How long after the first signal the process exits, drained or not (FR-008). The chart's
/// `terminationGracePeriodSeconds` is 30 s.
pub const DRAIN_DEADLINE: Duration = Duration::from_secs(25);

/// The exit status of a forced exit (the watchdog at the deadline): not 0, so a drain that did not
/// finish is told from a clean one by whoever reads the status.
pub const FORCED_EXIT_CODE: i32 = 3;
const _: () = assert!(FORCED_EXIT_CODE != 0);

/// The close code of a peer told to reconnect elsewhere: "service restart" (RFC 6455 section 7.4.2,
/// the IANA registry), which the web client and the daemon link read as "redial at once".
pub const CLOSE_GOING_AWAY: u16 = 1012;

/// A signal that asks the process to stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// SIGTERM, what Kubernetes sends.
    Term,
    /// SIGINT, a terminal's interrupt.
    Int,
}

/// When the drain started and when it is forced to end.
#[derive(Clone, Copy, Debug)]
pub struct Draining {
    /// The first signal.
    pub since: Instant,
    /// `since` plus the deadline: fixed by the first signal.
    pub deadline: Instant,
}

struct Inner {
    token: CancellationToken,
    tracker: TaskTracker,
    /// Phase two of the drain: cancelled once the client side has finished, so a daemon's link
    /// still carries the replies to requests a client had in hand (US3.3).
    links_token: CancellationToken,
    links: TaskTracker,
    deadline: Duration,
    draining: Mutex<Option<Draining>>,
    /// Set when the drain finished, so the watchdog stands down.
    finished: (Mutex<bool>, Condvar),
    /// What the watchdog does at the deadline: exit the process.
    forced: Box<dyn Fn() + Send + Sync>,
    /// Run by the first trigger, before the token is cancelled: readiness and the gauge.
    on_drain: Mutex<Vec<Box<dyn Fn() + Send>>>,
}

impl std::fmt::Debug for Shutdown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shutdown")
            .field("draining", &self.is_draining())
            .finish()
    }
}

/// The shutdown state every listener and connection task shares: a token cancelled by the first
/// signal and a tracker of the tasks the drain waits for.
#[derive(Clone)]
pub struct Shutdown(Arc<Inner>);

impl Default for Shutdown {
    /// A shutdown that exits the process (status [`FORCED_EXIT_CODE`]) 25 s after the first signal.
    fn default() -> Self {
        Self::with_deadline(DRAIN_DEADLINE, || std::process::exit(FORCED_EXIT_CODE))
    }
}

impl Shutdown {
    /// A shutdown that calls `forced` when `deadline` passes after the first signal and the drain
    /// is not finished (tests pass a short one and a flag; the process exits with [`FORCED_EXIT_CODE`]).
    pub fn with_deadline(deadline: Duration, forced: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Arc::new(Inner {
            token: CancellationToken::new(),
            tracker: TaskTracker::new(),
            links_token: CancellationToken::new(),
            links: TaskTracker::new(),
            deadline,
            draining: Mutex::new(None),
            finished: (Mutex::new(false), Condvar::new()),
            forced: Box::new(forced),
            on_drain: Mutex::new(Vec::new()),
        }))
    }

    /// Run `hook` at the first trigger, before any listener is told to stop.
    pub fn on_drain(&self, hook: impl Fn() + Send + 'static) {
        self.0
            .on_drain
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(Box::new(hook));
    }

    /// At the first trigger `/readyz` fails (US3.1) and the `shutting_down` gauge reads 1;
    /// `/metrics` keeps answering.
    pub fn report_to(&self, readiness: Arc<Readiness>, metrics: Arc<Metrics>) {
        self.on_drain(move || {
            readiness.set_draining();
            metrics.set_shutting_down();
        });
    }

    /// Cancelled by the first signal.
    pub fn token(&self) -> &CancellationToken {
        &self.0.token
    }

    /// The tasks the drain waits for: connection tasks are tracked here.
    pub fn tracker(&self) -> &TaskTracker {
        &self.0.tracker
    }

    /// Cancelled after the clients are gone (phase two): the links flush, close 1012 and end.
    pub fn links_token(&self) -> &CancellationToken {
        &self.0.links_token
    }

    /// The daemon links the drain waits for, after the clients.
    pub fn links_tracker(&self) -> &TaskTracker {
        &self.0.links
    }

    /// Whether a signal arrived.
    pub fn is_draining(&self) -> bool {
        self.0.token.is_cancelled()
    }

    /// The drain's start and deadline once a signal arrived.
    pub fn draining(&self) -> Option<Draining> {
        *self
            .0
            .draining
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Start the drain. The first call cancels the token and starts the watchdog thread; a later
    /// one is logged and leaves the deadline as it is (FR-008). True for the first.
    pub fn trigger(&self) -> bool {
        let mut draining = self
            .0
            .draining
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if draining.is_some() {
            tracing::info!("shutdown already in progress: signal ignored");
            return false;
        }
        let since = Instant::now();
        let deadline = since + self.0.deadline;
        *draining = Some(Draining { since, deadline });
        drop(draining);
        tracing::info!(
            deadline_secs = self.0.deadline.as_secs_f64(),
            "shutting down"
        );
        // A plain thread, not a task: a stuck runtime must not keep it from exiting.
        let this = self.clone();
        std::thread::Builder::new()
            .name("shutdown-watchdog".into())
            .spawn(move || this.watchdog(deadline))
            .expect("the watchdog thread starts");
        for hook in self
            .0
            .on_drain
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
        {
            hook();
        }
        self.0.token.cancel();
        true
    }

    fn watchdog(&self, deadline: Instant) {
        let (done, wake) = &self.0.finished;
        let mut done = done
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while !*done {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                tracing::warn!("shutdown deadline passed: forcing exit");
                (self.0.forced)();
                return;
            };
            done = wake
                .wait_timeout(done, left)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }

    /// The drain finished in time: the watchdog stands down.
    pub fn finished(&self) {
        let (done, wake) = &self.0.finished;
        *done
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = true;
        wake.notify_all();
    }

    /// Wait for the tracked tasks in two phases: the clients (none is added after this), then,
    /// with their replies delivered, the links are told to go and awaited too.
    pub async fn wait_for_tasks(&self) {
        self.0.tracker.close();
        self.0.tracker.wait().await;
        self.0.links_token.cancel();
        self.0.links.close();
        self.0.links.wait().await;
    }

    /// Map each signal of `signals` to [`Shutdown::trigger`]; the task ends with the stream.
    pub fn watch<S>(&self, signals: S) -> tokio::task::JoinHandle<()>
    where
        S: Stream<Item = Signal> + Send + 'static,
    {
        let this = self.clone();
        tokio::spawn(async move {
            let mut signals = std::pin::pin!(signals);
            while let Some(signal) = signals.next().await {
                tracing::info!(?signal, "stop signal received");
                this.trigger();
            }
        })
    }

    /// [`Shutdown::watch`] over the process's SIGTERM and SIGINT. The handlers are installed when
    /// this is called (inside the runtime), so a signal before the first poll is held, not fatal.
    #[cfg(unix)]
    pub fn watch_process(&self) -> std::io::Result<tokio::task::JoinHandle<()>> {
        use tokio::signal::unix::{signal, SignalKind};
        let term = signal(SignalKind::terminate())?;
        let int = signal(SignalKind::interrupt())?;
        let signals = futures_util::stream::unfold((term, int), |(mut term, mut int)| async move {
            let which = tokio::select! {
                _ = term.recv() => Signal::Term,
                _ = int.recv() => Signal::Int,
            };
            Some((which, (term, int)))
        });
        Ok(self.watch(signals))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn counting(deadline: Duration) -> (Shutdown, Arc<AtomicUsize>) {
        let forced = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&forced);
        let shutdown = Shutdown::with_deadline(deadline, move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        (shutdown, forced)
    }

    /// Each of SIGTERM and SIGINT, as the first and as the second signal, triggers once; the
    /// second leaves the deadline where the first put it (FR-008).
    #[tokio::test]
    async fn the_signal_task_maps_both_signals_to_one_trigger() {
        for pair in [
            [Signal::Term, Signal::Int],
            [Signal::Int, Signal::Term],
            [Signal::Term, Signal::Term],
            [Signal::Int, Signal::Int],
        ] {
            let (shutdown, _forced) = counting(Duration::from_secs(60));
            let first = futures_util::stream::iter(pair[..1].to_vec());
            shutdown.watch(first).await.unwrap();
            assert!(shutdown.is_draining(), "{pair:?}: the first signal drains");
            let at = shutdown.draining().unwrap();
            let second = futures_util::stream::iter(pair[1..].to_vec());
            shutdown.watch(second).await.unwrap();
            let after = shutdown.draining().unwrap();
            assert_eq!(at.deadline, after.deadline, "{pair:?}: the deadline holds");
            assert_eq!(at.since, after.since);
            shutdown.finished();
        }
    }

    /// A trigger after the first reports it was ignored, and the deadline is `since + deadline`.
    #[test]
    fn a_second_trigger_is_ignored() {
        let (shutdown, _forced) = counting(Duration::from_secs(60));
        assert!(shutdown.trigger());
        let at = shutdown.draining().unwrap();
        assert_eq!(at.deadline - at.since, Duration::from_secs(60));
        assert!(!shutdown.trigger());
        shutdown.finished();
    }

    /// The watchdog forces the exit at the deadline, once, and stands down when the drain ends
    /// first.
    #[test]
    fn the_watchdog_forces_the_exit_at_the_deadline_unless_the_drain_finished() {
        let (stuck, forced) = counting(Duration::from_millis(50));
        let started = Instant::now();
        stuck.trigger();
        while forced.load(Ordering::SeqCst) == 0 {
            assert!(started.elapsed() < Duration::from_secs(10), "never forced");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(
            started.elapsed() >= Duration::from_millis(50),
            "forced early"
        );
        let (clean, forced) = counting(Duration::from_millis(100));
        clean.trigger();
        clean.finished();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(
            forced.load(Ordering::SeqCst),
            0,
            "a finished drain is not forced"
        );
    }
}
