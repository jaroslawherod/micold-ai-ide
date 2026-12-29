//! What the session service says to whoever collects token use (#3141): the taps, the handle they
//! go through and the batches that wait for the orchestrator. `sessions/token_use` collects them,
//! and [`super::runtime`] hands the handle over, so that no code here reads a transcript.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use micold_core::platform::mcp::jsonrpc::ListScope;
use micold_core::platform::token_use::{Kinds, LaunchNote, Owner, UseBatch};
use tokio::sync::{mpsc, oneshot};

use crate::platform::task_flows::FlowNames;

/// One launch, as `ai_cli_extra` makes it.
#[derive(Debug, Clone, Copy)]
pub struct Launch<'a> {
    /// Unix milliseconds.
    pub at: i64,
    pub conversation: &'a str,
    pub terminal: bool,
    /// `coordinator`, `worker`, or empty.
    pub role: &'a str,
    /// The system prompt, in the pieces of `role_prompt::render_parts`.
    pub pieces: &'a [(Owner, String)],
    /// What the tool server lists for the session; none when it is not bound.
    pub tools: Option<ListScope>,
    pub cwd: &'a Path,
    /// The worktrees of the other repositories.
    pub others: &'a [PathBuf],
    /// The plugin directory of the project's additions, when one was laid out.
    pub plugin: Option<&'a Path>,
    /// What the task's flow passes by name, for its worker.
    pub flow: Option<&'a FlowNames>,
    /// The user's config directory of the CLI, and its `.claude.json`.
    pub user: Option<&'a Path>,
    pub user_file: Option<&'a Path>,
}

/// What the handle asks of the collector's side, off the collector's task.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Reads {
    pub usage: fn(&serde_json::Value) -> BTreeMap<String, Kinds>,
    pub note: fn(&Launch<'_>) -> LaunchNote,
}

/// The time now, Unix milliseconds.
#[must_use]
pub fn unix_ms() -> i64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |since| since.as_millis() as i64)
}

/// What happened to a session. Times are Unix milliseconds.
#[derive(Debug)]
pub enum Tap {
    Launch {
        session: String,
        note: Box<LaunchNote>,
        cwd: PathBuf,
        config_dir: PathBuf,
        project: Option<String>,
    },
    /// A session of another CLI than Claude Code.
    OtherCli {
        session: String,
        terminal: bool,
        project: Option<String>,
    },
    /// The CLI says which conversation it runs (`init`, `SessionStart`).
    Conversation {
        session: String,
        conversation: String,
    },
    /// A `result` arrived with its `modelUsage`.
    Reading {
        session: String,
        at: i64,
        usage: BTreeMap<String, Kinds>,
    },
    /// A terminal session's turn ended.
    Idle { session: String, at: i64 },
    /// The process is gone.
    Gone { session: String, at: i64 },
    /// Turns without a running process are closed; answered when the look is taken.
    Drain {
        running: Vec<String>,
        reply: oneshot::Sender<()>,
    },
}

/// The batches that wait for the orchestrator, oldest first.
#[derive(Debug, Default)]
pub struct Outbox {
    queue: Mutex<VecDeque<UseBatch>>,
    pub(crate) confirmed: Mutex<Vec<(String, Vec<String>)>>,
    added: tokio::sync::Notify,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Outbox {
    pub fn push(&self, batch: UseBatch) {
        lock(&self.queue).push_back(batch);
        self.added.notify_one();
    }

    /// The front batch, once there is one.
    pub async fn next(&self) -> UseBatch {
        loop {
            if let Some(batch) = self.front() {
                return batch;
            }
            self.added.notified().await;
        }
    }

    /// The batch that goes next; it stays until [`Self::confirm`].
    pub fn front(&self) -> Option<UseBatch> {
        lock(&self.queue).front().cloned()
    }

    /// The orchestrator stored the front batch.
    pub fn confirm(&self) {
        if let Some(batch) = lock(&self.queue).pop_front() {
            let ids = batch.requests.into_iter().map(|r| r.id).collect();
            lock(&self.confirmed).push((batch.session, ids));
        }
    }

    /// How many requests wait.
    pub fn left(&self) -> u32 {
        let waiting: usize = lock(&self.queue).iter().map(|b| b.requests.len()).sum();
        waiting as u32
    }

    /// Whether no batch waits, also none without a request.
    pub fn is_empty(&self) -> bool {
        lock(&self.queue).is_empty()
    }
}

/// The way to the collector's task.
#[derive(Debug, Clone)]
pub struct Handle {
    taps: mpsc::Sender<Tap>,
    outbox: Arc<Outbox>,
    reads: Reads,
}

impl Handle {
    /// The way to whoever takes `taps` and fills `outbox`.
    pub(crate) fn new(taps: mpsc::Sender<Tap>, outbox: Arc<Outbox>, reads: Reads) -> Self {
        Self {
            taps,
            outbox,
            reads,
        }
    }

    /// The figures of a `result`'s `modelUsage`.
    pub(crate) fn usage(&self, model_usage: &serde_json::Value) -> BTreeMap<String, Kinds> {
        (self.reads.usage)(model_usage)
    }

    /// The note of `launch`.
    pub(crate) fn note(&self, launch: &Launch<'_>) -> LaunchNote {
        (self.reads.note)(launch)
    }

    /// Says what happened. It never waits.
    pub fn tap(&self, tap: Tap) {
        if self.taps.try_send(tap).is_err() {
            tracing::debug!("a token use tap was dropped");
        }
    }

    /// Closes the turns of the sessions that are not `running`, and waits until what there is to
    /// send is confirmed, at most `limit` in all. Gives how many requests are left.
    pub async fn drain(&self, running: Vec<String>, limit: Duration) -> u32 {
        let until = tokio::time::Instant::now() + limit;
        let (reply, looked) = oneshot::channel();
        let drain = Tap::Drain { running, reply };
        let taken = async {
            if self.taps.send(drain).await.is_err() || looked.await.is_err() {
                return;
            }
            while !self.outbox.is_empty() {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        let _ = tokio::time::timeout_at(until, taken).await;
        self.outbox.left()
    }

    #[must_use]
    pub fn outbox(&self) -> &Arc<Outbox> {
        &self.outbox
    }
}
