//! When a session's transcript is read, and what is done with it (#3141, plan.md §2): one task,
//! one look at a time. The taps say what happened; a look turns that and what the files gained
//! into the analysis's inputs, notes the excess and hands the batches to the [`Outbox`].

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use micold_core::sessions::provider::claude_transcript;
use micold_core::sessions::secret_mask::SecretMask;
use micold_core::sessions::token_use::context::Setup;
use micold_core::sessions::token_use::{
    analyze, in_order, Entry, EntryKind, Incomplete, Input, Kinds, LaunchNote, State, UseBatch,
    UseRecord,
};
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

use super::state::{Conversation, SessionFile};
use super::transcripts::{borrowed, inputs, request_ids, Files};

/// How long after a turn's end the look is taken.
pub const AFTER_TURN: Duration = Duration::from_secs(1);
/// How often the files are looked at.
pub const INTERVAL: Duration = Duration::from_secs(10);
/// The most requests and bytes of a batch (contracts/link.md).
const BATCH_REQUESTS: usize = 100;
const BATCH_BYTES: usize = 200 * 1024;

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
    confirmed: Mutex<Vec<(String, Vec<String>)>>,
    added: tokio::sync::Notify,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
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

/// How many taps may wait; a tap that finds no room is dropped, never waited for (FR-004).
const TAPS: usize = 1024;

/// The way to the collector's task.
#[derive(Debug, Clone)]
pub struct Handle {
    taps: mpsc::Sender<Tap>,
    outbox: Arc<Outbox>,
}

impl Handle {
    /// Starts the collector's task.
    #[must_use]
    pub fn start(setting: Setting, interval: Duration) -> Self {
        let outbox = Arc::new(Outbox::default());
        let (taps, taken) = mpsc::channel(TAPS);
        let collector_outbox = Arc::clone(&outbox);
        tokio::spawn(async move {
            let made =
                tokio::task::spawn_blocking(move || Collector::new(setting, collector_outbox));
            if let Ok(collector) = made.await {
                run(collector, taken, interval).await;
            }
        });
        Self { taps, outbox }
    }

    /// A handle whose taps are the caller's to read, for tests of what the daemon says.
    #[doc(hidden)]
    #[must_use]
    pub fn spied() -> (Self, mpsc::Receiver<Tap>) {
        let (taps, taken) = mpsc::channel(TAPS);
        let outbox = Arc::default();
        (Self { taps, outbox }, taken)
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

/// What the collector takes from outside.
pub struct Setting {
    /// `<data_dir>/token-use`.
    pub dir: PathBuf,
    pub home: String,
    pub mask: Box<dyn Fn() -> SecretMask + Send>,
    /// Unix milliseconds.
    pub clock: Box<dyn Fn() -> i64 + Send>,
}

/// What happened to a conversation and no look has taken yet.
#[derive(Debug)]
enum Happened {
    Launch(Box<LaunchNote>),
    Reading {
        at: i64,
        usage: BTreeMap<String, Kinds>,
    },
    Idle(i64),
    Gone(i64),
}

impl Happened {
    fn input(&self) -> Input<'_> {
        match self {
            Self::Launch(note) => Input::Launch(note),
            Self::Reading { at, usage } => Input::Reading {
                at: *at,
                usage: usage.clone(),
            },
            Self::Idle(at) => Input::Idle { at: *at },
            Self::Gone(at) => Input::ProcessGone { at: *at },
        }
    }
}

/// One conversation as far as it is read.
struct Live {
    state: State,
    files: Files,
    launched: bool,
    at_least: bool,
    unreadable: bool,
}

#[derive(Default)]
struct Session {
    file: SessionFile,
    /// The conversation it runs.
    current: Option<String>,
    live: HashMap<String, Live>,
    happened: HashMap<String, Vec<Happened>>,
    /// What the last batch said.
    said: (bool, Option<Incomplete>),
}

impl Session {
    fn happen(&mut self, what: Happened) {
        if let Some(current) = &self.current {
            self.happened.entry(current.clone()).or_default().push(what);
        }
    }
}

pub struct Collector {
    setting: Setting,
    outbox: Arc<Outbox>,
    sessions: BTreeMap<String, Session>,
    /// The request ids of each older conversation's files, and how far they are read.
    read: BTreeMap<PathBuf, (Files, BTreeSet<String>)>,
}

/// The conversation's file, where the CLI writes it.
fn transcript(conversation: &Conversation) -> Option<PathBuf> {
    let id = Uuid::parse_str(&conversation.id).ok()?;
    Some(claude_transcript(
        &conversation.config_dir,
        &conversation.cwd,
        id,
    ))
}

/// Whether the file has no request yet, so no turn of it was closed before now.
fn untouched(conversation: &Conversation) -> bool {
    let mut ids = BTreeSet::new();
    if let Some(path) = transcript(conversation) {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let lines: Vec<String> = text.lines().map(str::to_owned).collect();
        request_ids(&lines, &mut ids);
    }
    ids.is_empty()
}

/// The text of each `.micold/flow/**/instructions.md`, with the name of its directory.
fn flow_steps(cwd: &Path) -> Vec<(String, String)> {
    fn walk(dir: &Path, depth: usize, into: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() && depth < 4 {
                walk(&path, depth + 1, into);
            } else if entry.file_name() == "instructions.md" {
                let step = dir.file_name().unwrap_or_default().to_string_lossy();
                if let Ok(text) = std::fs::read_to_string(&path) {
                    into.push((step.into_owned(), text));
                }
            }
        }
    }
    let mut all = Vec::new();
    walk(&cwd.join(".micold/flow"), 0, &mut all);
    all.sort();
    all
}

/// The batches of what a look found, each within the limits.
fn batches(
    of: &UseBatch,
    requests: Vec<UseRecord>,
    entries: Vec<(EntryKind, Entry)>,
) -> Vec<UseBatch> {
    let size = |v: &dyn erased::Size| v.bytes();
    let mut all = Vec::new();
    let mut one = of.clone();
    let mut bytes = 0;
    let full = |one: &UseBatch, bytes: usize, more: usize| {
        (!one.requests.is_empty() || !one.entries.is_empty()) && bytes + more > BATCH_BYTES
    };
    for request in requests {
        let more = size(&request);
        if full(&one, bytes, more) || one.requests.len() == BATCH_REQUESTS {
            all.push(std::mem::replace(&mut one, of.clone()));
            bytes = 0;
        }
        bytes += more;
        one.requests.push(request);
    }
    for entry in entries {
        let more = size(&entry);
        if full(&one, bytes, more) {
            all.push(std::mem::replace(&mut one, of.clone()));
            bytes = 0;
        }
        bytes += more;
        one.entries.push(entry);
    }
    all.push(one);
    all
}

mod erased {
    /// The bytes of a value as the link sends it.
    pub trait Size {
        fn bytes(&self) -> usize;
    }

    impl<T: serde::Serialize> Size for T {
        fn bytes(&self) -> usize {
            serde_json::to_vec(self).map_or(0, |v| v.len())
        }
    }
}

impl Collector {
    /// Takes up the sessions of an earlier run: none of their processes runs.
    pub fn new(setting: Setting, outbox: Arc<Outbox>) -> Self {
        let now = (setting.clock)();
        let mut sessions = BTreeMap::new();
        for id in SessionFile::sessions(&setting.dir) {
            let file = SessionFile::load(&setting.dir, &id);
            let mut session = Session {
                current: file.conversations.last().map(|c| c.id.clone()),
                said: (false, file.other_cli.then_some(Incomplete::OtherCli)),
                ..Session::default()
            };
            for conversation in &file.conversations {
                let mut all: Vec<Happened> = file
                    .launches
                    .iter()
                    .filter(|note| note.conversation == conversation.id)
                    .map(|note| Happened::Launch(Box::new(note.clone())))
                    .collect();
                all.push(Happened::Gone(now));
                session.happened.insert(conversation.id.clone(), all);
            }
            session.file = file;
            sessions.insert(id, session);
        }
        Self {
            setting,
            outbox,
            sessions,
            read: BTreeMap::new(),
        }
    }

    fn save(&self, session: &str) {
        let Some(one) = self.sessions.get(session) else {
            return;
        };
        if let Err(e) = one.file.save(&self.setting.dir, session) {
            tracing::warn!(session, error = %e, "the token use state was not written");
        }
    }

    /// Notes a conversation of `session`; an empty note of its excess while it has no closed turn.
    fn conversation(&mut self, session: &str, new: Conversation) {
        let one = self.sessions.entry(session.to_owned()).or_default();
        one.current = Some(new.id.clone());
        if !one.file.conversations.iter().any(|c| c.id == new.id) {
            one.file.conversations.push(new.clone());
        }
        if !one.file.excess.contains_key(&new.id) && untouched(&new) {
            one.file.excess.insert(new.id, Default::default());
        }
    }

    pub fn tap(&mut self, tap: Tap) {
        match tap {
            Tap::Launch {
                session,
                note,
                cwd,
                config_dir,
                project,
            } => {
                let new = Conversation {
                    id: note.conversation.clone(),
                    cwd,
                    config_dir,
                };
                self.conversation(&session, new);
                let one = self.sessions.entry(session.clone()).or_default();
                one.file.terminal = note.terminal;
                one.file.project = project;
                one.file.launches.push((*note).clone());
                one.happen(Happened::Launch(note));
                self.save(&session);
            }
            Tap::OtherCli {
                session,
                terminal,
                project,
            } => {
                let one = self.sessions.entry(session).or_default();
                one.file.terminal = terminal;
                one.file.project = project;
                one.file.other_cli = true;
            }
            Tap::Conversation {
                session,
                conversation,
            } => {
                let now = (self.setting.clock)();
                let Some(one) = self.sessions.get_mut(&session) else {
                    return;
                };
                if one.current.as_ref() == Some(&conversation) {
                    return;
                }
                let before = one
                    .file
                    .conversations
                    .iter()
                    .find(|c| Some(&c.id) == one.current.as_ref());
                let (Some(before), Some(note)) = (before, one.file.launches.last()) else {
                    return;
                };
                let new = Conversation {
                    id: conversation.clone(),
                    ..before.clone()
                };
                let note = LaunchNote {
                    at: now,
                    conversation,
                    ..note.clone()
                };
                // `/clear` ends the old conversation's turn.
                one.happen(Happened::Idle(now));
                one.file.launches.push(note.clone());
                self.conversation(&session, new);
                if let Some(one) = self.sessions.get_mut(&session) {
                    one.happen(Happened::Launch(Box::new(note)));
                }
                self.save(&session);
            }
            Tap::Reading { session, at, usage } => {
                self.happen(&session, Happened::Reading { at, usage });
            }
            // A structured session's turn ends with its `result`.
            Tap::Idle { session, at } => {
                if self.sessions.get(&session).is_some_and(|s| s.file.terminal) {
                    self.happen(&session, Happened::Idle(at));
                }
            }
            Tap::Gone { session, at } => self.happen(&session, Happened::Gone(at)),
            Tap::Drain { running, reply } => {
                let now = (self.setting.clock)();
                for (id, one) in &mut self.sessions {
                    if !running.contains(id) {
                        one.happen(Happened::Gone(now));
                    }
                }
                self.look();
                let _ = reply.send(());
            }
        }
    }

    fn happen(&mut self, session: &str, what: Happened) {
        if let Some(one) = self.sessions.get_mut(session) {
            one.happen(what);
        }
    }

    /// The request ids of the other conversations whose files were made before `conversation`'s,
    /// those of `own`, the session that is looked at, too. Each file is read once, as far as it
    /// grew since.
    fn copied(&mut self, own: &SessionFile, conversation: &Conversation) -> BTreeSet<String> {
        let made = |c: &Conversation| std::fs::metadata(transcript(c)?).ok()?.modified().ok();
        let newest = made(conversation);
        let mut ids = BTreeSet::new();
        let sessions = self.sessions.values().map(|s| &s.file).chain([own]);
        for other in sessions.flat_map(|file| &file.conversations) {
            if other.id == conversation.id || newest.is_none() || made(other) >= newest {
                continue;
            }
            if let Some(path) = transcript(other) {
                let (files, seen) = self
                    .read
                    .entry(path.clone())
                    .or_insert_with(|| (Files::new(path), BTreeSet::new()));
                for found in files.read() {
                    request_ids(&found.lines, seen);
                }
                ids.extend(seen.iter().cloned());
            }
        }
        ids
    }

    fn live(&mut self, session: &Session, conversation: &Conversation) -> Option<Live> {
        let path = transcript(conversation)?;
        let first = session.file.conversations.first().map(|c| &c.id) == Some(&conversation.id);
        let setup = Setup {
            home: self.setting.home.clone(),
            flow_steps: flow_steps(&conversation.cwd),
            mask: (self.setting.mask)(),
        };
        let note = session.file.excess.get(&conversation.id).cloned();
        Some(Live {
            state: State::new(
                &conversation.id,
                note,
                self.copied(&session.file, conversation),
                setup,
                first,
            ),
            files: Files::new(path),
            launched: false,
            at_least: false,
            unreadable: false,
        })
    }

    /// Reads what is new and hands out what it gives.
    pub fn look(&mut self) {
        for (session, ids) in std::mem::take(&mut *lock(&self.outbox.confirmed)) {
            if let Some(one) = self.sessions.get_mut(&session) {
                one.file.stored.extend(ids);
                self.save(&session);
            }
        }
        let all: Vec<String> = self.sessions.keys().cloned().collect();
        for session in all {
            self.look_at(&session);
        }
    }

    fn look_at(&mut self, id: &str) {
        let Some(mut session) = self.sessions.remove(id) else {
            return;
        };
        let mut requests = Vec::new();
        let mut entries: BTreeMap<(u8, String), (EntryKind, Entry)> = BTreeMap::new();
        let mut noted = false;
        for conversation in session.file.conversations.clone() {
            let mut live = match session.live.remove(&conversation.id) {
                Some(live) => live,
                None => match self.live(&session, &conversation) {
                    Some(live) => live,
                    None => continue,
                },
            };
            let happened = session
                .happened
                .remove(&conversation.id)
                .unwrap_or_default();
            let found = live.files.read();
            let lines = borrowed(&found);
            let mut all = inputs(&found, &lines);
            all.extend(happened.iter().map(Happened::input));
            let first_launch = !live.launched;
            live.launched |= happened.iter().any(|h| matches!(h, Happened::Launch(_)));
            let mut excess = None;
            for input in in_order(first_launch, all) {
                let out = analyze(&mut live.state, input);
                requests.extend(out.requests);
                for (kind, entry) in out.entries {
                    entries.insert((kind as u8, entry.id.clone()), (kind, entry));
                }
                live.at_least = out.at_least;
                live.unreadable = out.unreadable;
                excess = Some(out.excess);
            }
            if let Some(excess) = excess {
                let before = session.file.excess.get(&conversation.id);
                if before != Some(&excess) && (before.is_some() || excess != Default::default()) {
                    session.file.excess.insert(conversation.id.clone(), excess);
                    noted = true;
                }
            }
            session.live.insert(conversation.id.clone(), live);
        }
        // The excess is on disk before a record that holds it goes out.
        if noted {
            if let Err(e) = session.file.save(&self.setting.dir, id) {
                tracing::warn!(session = id, error = %e, "the token use state was not written");
            }
        }
        requests.retain(|r| !session.file.stored.contains(&r.id));
        let at_least = session.live.values().any(|l| l.at_least);
        let unreadable = session.live.values().any(|l| l.unreadable);
        let incomplete = if session.file.other_cli {
            Some(Incomplete::OtherCli)
        } else {
            unreadable.then_some(Incomplete::Unreadable)
        };
        let changed = (at_least, incomplete) != session.said;
        if changed || !requests.is_empty() || !entries.is_empty() {
            session.said = (at_least, incomplete);
            let head = UseBatch {
                n: 0,
                sent_at: 0,
                session: id.to_owned(),
                terminal: session.file.terminal,
                project: session.file.project.clone(),
                requests: Vec::new(),
                entries: Vec::new(),
                at_least,
                incomplete,
            };
            for batch in batches(&head, requests, entries.into_values().collect()) {
                self.outbox.push(batch);
            }
            // Said once, also after a restart.
            if session.file.other_cli {
                if let Err(e) = session.file.save(&self.setting.dir, id) {
                    tracing::warn!(session = id, error = %e, "the token use state was not written");
                }
            }
        }
        self.sessions.insert(id.to_owned(), session);
    }
}

/// The collector's one task: a look each `interval`, and [`AFTER_TURN`] after a turn's end, each
/// on a blocking thread.
pub async fn run(mut collector: Collector, mut taps: mpsc::Receiver<Tap>, interval: Duration) {
    let mut next = tokio::time::Instant::now() + interval;
    loop {
        tokio::select! {
            tap = taps.recv() => {
                let Some(tap) = tap else { return };
                if matches!(tap, Tap::Reading { .. } | Tap::Idle { .. } | Tap::Gone { .. }) {
                    next = next.min(tokio::time::Instant::now() + AFTER_TURN);
                }
                let taken = tokio::task::spawn_blocking(move || {
                    collector.tap(tap);
                    collector
                });
                let Ok(taken) = taken.await else { return };
                collector = taken;
            }
            () = tokio::time::sleep_until(next) => {
                let looked = tokio::task::spawn_blocking(move || {
                    collector.look();
                    collector
                });
                let Ok(looked) = looked.await else { return };
                collector = looked;
                next = tokio::time::Instant::now() + interval;
            }
        }
    }
}
