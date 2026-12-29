//! When a session's transcript is read, and what is done with it (#3141, plan.md §2): one task,
//! one look at a time. The taps say what happened; a look turns that and what the files gained
//! into the analysis's inputs, notes the excess and hands the batches to the [`Outbox`].

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use micold_core::sessions::secret_mask::SecretMask;
use micold_core::sessions::token_use::{Kinds, LaunchNote, UseBatch};
use tokio::sync::{mpsc, oneshot};

/// How long after a turn's end the look is taken.
pub const AFTER_TURN: Duration = Duration::from_secs(1);
/// How often the files are looked at.
pub const INTERVAL: Duration = Duration::from_secs(10);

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
    confirmed: Mutex<Vec<(String, Vec<String>)>>,
}

impl Outbox {
    pub fn push(&self, batch: UseBatch) {
        todo!("{batch:?}")
    }

    /// The batch that goes next; it stays until [`Self::confirm`].
    pub fn front(&self) -> Option<UseBatch> {
        todo!()
    }

    /// The orchestrator stored the front batch.
    pub fn confirm(&self) {
        todo!()
    }

    /// How many requests wait.
    pub fn left(&self) -> u32 {
        todo!()
    }
}

/// What the collector takes from outside.
pub struct Setting {
    /// `<data_dir>/token-use`.
    pub dir: PathBuf,
    pub home: String,
    pub mask: Box<dyn Fn() -> SecretMask + Send>,
    /// Unix milliseconds.
    pub clock: Box<dyn Fn() -> i64 + Send>,
}

pub struct Collector {
    setting: Setting,
    outbox: Arc<Outbox>,
}

impl Collector {
    /// Takes up the sessions of an earlier run: none of their processes runs.
    pub fn new(setting: Setting, outbox: Arc<Outbox>) -> Self {
        Self { setting, outbox }
    }

    pub fn tap(&mut self, tap: Tap) {
        todo!("{tap:?} {:?}", self.setting.dir)
    }

    /// Reads what is new and hands out what it gives.
    pub fn look(&mut self) {
        todo!("{:?}", self.outbox)
    }
}

/// The collector's one task.
pub async fn run(collector: Collector, taps: mpsc::Receiver<Tap>, interval: Duration) {
    todo!("{} {taps:?} {interval:?}", collector.outbox.left())
}
