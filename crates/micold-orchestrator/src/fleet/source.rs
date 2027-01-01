//! One part of the orchestrator state as the snapshot reads it (#3172): a read that hangs or fails
//! costs only its own rows, which stay as they were, and is named in the log.

use std::future::Future;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use tokio::task::JoinHandle;
use tokio::time::Instant;

/// The longest a snapshot waits for one read; well under the feed's pass deadline.
pub(crate) const DEADLINE: Duration = Duration::from_secs(5);

/// The wait for a source that is already down, so it does not delay every pass.
const DOWN_WAIT: Duration = Duration::from_millis(500);

/// How long after a read that has not answered another one is tried beside it.
const RETRY_AFTER: Duration = Duration::from_secs(30);

/// The reads of one source left running at once: a blocked thread cannot be cancelled.
const MAX_HUNG: usize = 3;

/// One source's reads.
pub(crate) struct Source<T> {
    name: &'static str,
    state: Mutex<State<T>>,
}

struct State<T> {
    /// The number of the last read started, and of the last one whose rows were given out.
    started: u64,
    shown: u64,
    /// The last read failed or did not answer in time, and was logged.
    down: bool,
    /// The reads past their wait, still running.
    hung: Vec<Hung<T>>,
}

struct Hung<T> {
    number: u64,
    since: Instant,
    read: JoinHandle<Result<T, String>>,
}

impl<T: Send + 'static> Source<T> {
    /// The source the log calls `name`.
    pub(crate) fn new(name: &'static str) -> Self {
        Self {
            name,
            state: Mutex::new(State {
                started: 0,
                shown: 0,
                down: false,
                hung: Vec::new(),
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// What `read` answers, or `None` when there is nothing newer than before. A read that does not
    /// answer in time is left running, and its rows are given out once it does.
    pub(crate) async fn read<F>(&self, read: F) -> Option<T>
    where
        F: Future<Output = Result<T, String>> + Send + 'static,
    {
        let finished: Vec<Hung<T>> = {
            let mut state = self.lock();
            let (finished, hung) = std::mem::take(&mut state.hung)
                .into_iter()
                .partition(|hung| hung.read.is_finished());
            state.hung = hung;
            finished
        };
        let mut late = None;
        for hung in finished {
            // A late failure was logged when the read missed its wait.
            if let Ok(Ok(rows)) = hung.read.await {
                let mut state = self.lock();
                if hung.number > state.shown {
                    state.shown = hung.number;
                    late = Some(rows);
                }
            }
        }
        // `down` stays until a read answers in time: an always slow source is logged once.
        if late.is_some() {
            return late;
        }

        let (number, wait) = {
            let mut state = self.lock();
            let recent = state
                .hung
                .iter()
                .any(|hung| hung.since.elapsed() < RETRY_AFTER);
            if recent || state.hung.len() >= MAX_HUNG {
                return None;
            }
            state.started += 1;
            let wait = if state.down { DOWN_WAIT } else { DEADLINE };
            (state.started, wait)
        };
        let since = Instant::now();
        let mut running = tokio::spawn(read);
        let answered = tokio::time::timeout(wait, &mut running).await;

        let mut state = self.lock();
        let failed = match answered {
            Ok(Ok(Ok(rows))) => {
                if std::mem::take(&mut state.down) {
                    tracing::info!(source = self.name, "part of the state is read again");
                }
                state.shown = state.shown.max(number);
                return Some(rows);
            }
            Ok(Ok(Err(error))) => error,
            Ok(Err(panic)) => panic.to_string(),
            Err(_) => {
                state.hung.push(Hung {
                    number,
                    since,
                    read: running,
                });
                "no answer".to_owned()
            }
        };
        if !std::mem::replace(&mut state.down, true) {
            tracing::error!(
                source = self.name,
                error = %failed,
                "part of the state was not read; its last rows stay"
            );
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use super::*;
    use crate::fleet::test_log::Log;

    fn source() -> Source<u32> {
        Source::new("tasks")
    }

    async fn answer(value: u32) -> Result<u32, String> {
        Ok(value)
    }

    #[tokio::test(start_paused = true)]
    async fn a_hung_read_is_waited_for_once_and_no_more_are_started_beside_it() {
        let log = Log::default();
        let _guard = log.capture();
        let source = source();
        let reads = Arc::new(AtomicUsize::new(0));
        let hang = || {
            let reads = Arc::clone(&reads);
            async move {
                reads.fetch_add(1, Ordering::SeqCst);
                std::future::pending().await
            }
        };
        let started = Instant::now();
        assert_eq!(source.read(hang()).await, None);
        assert_eq!(started.elapsed(), DEADLINE);
        assert!(log.take("tasks").contains("no answer"));

        let started = Instant::now();
        assert_eq!(source.read(hang()).await, None);
        assert_eq!(started.elapsed(), Duration::ZERO);

        for _ in 0..MAX_HUNG * 2 {
            tokio::time::sleep(RETRY_AFTER).await;
            assert_eq!(source.read(hang()).await, None);
        }
        assert_eq!(reads.load(Ordering::SeqCst), MAX_HUNG);
        assert_eq!(log.lines(), 0, "no line on every poll");
    }

    #[tokio::test(start_paused = true)]
    async fn a_source_that_answers_again_is_read_again() {
        let log = Log::default();
        let _guard = log.capture();
        let source = source();
        assert_eq!(source.read(std::future::pending()).await, None);
        log.take("was not read");
        tokio::time::sleep(RETRY_AFTER).await;
        assert_eq!(source.read(answer(2)).await, Some(2));
        log.take("read again");
    }

    #[tokio::test(start_paused = true)]
    async fn an_always_slow_source_is_shown_late_and_logged_once() {
        let log = Log::default();
        let _guard = log.capture();
        let source = source();
        let slow = |value| async move {
            tokio::time::sleep(DEADLINE * 2).await;
            Ok(value)
        };
        assert_eq!(source.read(slow(1)).await, None);
        tokio::time::sleep(DEADLINE * 2).await;
        assert_eq!(source.read(slow(2)).await, Some(1));
        assert_eq!(source.read(slow(2)).await, None);
        tokio::time::sleep(DEADLINE * 2).await;
        assert_eq!(source.read(slow(3)).await, Some(2));
        assert_eq!(log.lines(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_late_answer_never_replaces_a_newer_one() {
        let source = source();
        let slow = async {
            tokio::time::sleep(RETRY_AFTER * 2).await;
            Ok(1)
        };
        assert_eq!(source.read(slow).await, None);
        tokio::time::sleep(RETRY_AFTER).await;
        assert_eq!(source.read(answer(2)).await, Some(2));
        tokio::time::sleep(RETRY_AFTER * 2).await;
        assert_eq!(source.read(answer(3)).await, Some(3));
    }

    #[tokio::test]
    async fn a_failing_read_is_logged_once_with_its_source() {
        let log = Log::default();
        let _guard = log.capture();
        let source = source();
        let fail = || async { Err("the store is gone".to_owned()) };
        assert_eq!(source.read(fail()).await, None);
        assert_eq!(source.read(fail()).await, None);
        let line = log.take("was not read");
        assert!(line.contains("tasks") && line.contains("the store is gone"));
        assert_eq!(log.lines(), 0);
    }
}
