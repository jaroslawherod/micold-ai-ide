//! The input that waits: what was typed while a session starts or while the sessions are held, the
//! starts that wait for a worker's start-up script, and each structured session's queue with the writer that saves it.
//!
//! The part has its own lock, above the core and the live sessions and below the leaves: a section
//! that must agree with the catalog or with what is running takes it under those, and nothing
//! takes those while it is held. A queue's file is written by the writer's own thread.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::mpsc;
use std::sync::Arc;

use micold_core::platform::protocol::messages::SessionProcess;
use micold_core::sessions::session::SessionId;
use micold_core::sessions::structured::input::SessionInput;
use micold_core::sessions::structured::SavedMessage;
use micold_core::sessions::terminal_history::HistoryStore;

use crate::platform::ranked_lock::{ranks, RankedGuard, RankedMutex};

/// One input batch held back: serial, bytes and the targeted process.
pub type HeldInput = (u64, Vec<u8>, Option<SessionProcess>);

/// What keeps the sessions from working (#2996, D94): each ends by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// The orchestrator's.
    Turns,
    /// That of a worker's start-up script, while it runs.
    Script,
}

/// What became of the wish to end a [`Hold`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    /// It is not there, or a release runs already.
    NotNow,
    /// It is over, and the other hold goes on keeping the sessions.
    OtherHolds,
    /// What was typed is to be written now, with [`Queues::take_typed_or_end_hold`].
    Begun,
}

/// A structured session's queue as it was at one change, on its way to the queue writer (#941
/// research R9). Its pictures are never logged.
struct QueueSnapshot {
    session: SessionId,
    /// Rises with every snapshot of any session: the writer drops one older than one it wrote.
    generation: u64,
    entries: Vec<SavedMessage>,
}

/// Start the one thread that writes queue snapshots to `store`, in generation order (research
/// R9): a snapshot older than one already written for its session is dropped, so two quick
/// changes never land out of order. Saving off, the store writes nothing; a removed session's
/// snapshot writes nothing either (`HistoryStore::forget`). The thread ends with the state.
fn spawn_queue_writer(store: Arc<HistoryStore>) -> Option<mpsc::Sender<QueueSnapshot>> {
    let (sender, snapshots) = mpsc::channel::<QueueSnapshot>();
    let spawned = std::thread::Builder::new()
        .name("queue-writer".into())
        .spawn(move || {
            let mut written: HashMap<SessionId, u64> = HashMap::new();
            for snapshot in snapshots {
                let last = written.entry(snapshot.session).or_insert(0);
                if snapshot.generation <= *last {
                    continue;
                }
                *last = snapshot.generation;
                if let Err(err) = store.save_queue(snapshot.session, &snapshot.entries) {
                    tracing::warn!(session = %snapshot.session.0, %err, "the queue was not saved");
                }
            }
        });
    match spawned {
        Ok(_) => Some(sender),
        Err(err) => {
            tracing::warn!(%err, "no queue writer: queues are kept in memory only");
            None
        }
    }
}

/// A number above every input id an earlier run of this daemon gave (#3001 R5): the start time in
/// milliseconds times 1000. Below 2^53 until the year 2255, so a JSON number carries it exactly.
fn first_input_id() -> u64 {
    let started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    (started.as_millis() as u64).saturating_mul(1000)
}

/// What the lock guards.
pub struct Queues {
    /// Each structured session's input: its queue, the queue's hold and its turn counter (#941
    /// research R1). Made by the session's first process start, kept across its processes, and
    /// dropped with its event stream.
    inputs: HashMap<SessionId, SessionInput>,
    /// The first turn and entry id of this run's inputs (#3001 R5): its start time, so none
    /// repeats after a restart.
    first_id: u64,
    /// Where a queue's snapshots go to be saved (#941 research R9): the queue writer's channel,
    /// made with the history store; `None` without one.
    saves: Option<mpsc::Sender<QueueSnapshot>>,
    /// The generation the next queue snapshot gets: one counter for every session, so the writer
    /// tells a snapshot older than one it wrote.
    generation: u64,
    /// The [`SessionInput::revision`] each session's last snapshot was taken at.
    saved: HashMap<SessionId, u64>,
    /// Sessions whose start is in flight, each holding the input typed while it runs, in arrival
    /// order (BUG-009, T125). Present only for the duration of a start.
    starting: HashMap<SessionId, Vec<HeldInput>>,
    /// The orchestrator's hold: no session may start or begin a turn (#2996).
    turns_held: bool,
    /// A worker's start-up script runs: the same, until it ended (#2996).
    script_runs: bool,
    /// The hold ends: what was typed meanwhile is being written.
    releasing: bool,
    /// What was typed for a terminal's AI process while they are held, in the order it came.
    typed_while_held: Vec<(SessionId, HeldInput)>,
    /// The starts that wait for the script, by their number (#2996). One that is not here any more
    /// was called off.
    queued_starts: BTreeMap<u64, SessionId>,
    /// The number of the next of them.
    next_queued_start: u64,
    /// The sessions that resume once the script ended and nothing holds them (#2996).
    resume_after_script: BTreeSet<SessionId>,
}

/// See the module documentation.
pub struct InputQueues {
    queues: RankedMutex<Queues>,
}

impl Default for InputQueues {
    fn default() -> Self {
        Self {
            queues: RankedMutex::new(
                ranks::INPUT_QUEUES,
                Queues {
                    inputs: HashMap::new(),
                    first_id: first_input_id(),
                    saves: None,
                    generation: 0,
                    saved: HashMap::new(),
                    starting: HashMap::new(),
                    turns_held: false,
                    script_runs: false,
                    releasing: false,
                    typed_while_held: Vec::new(),
                    queued_starts: BTreeMap::new(),
                    next_queued_start: 0,
                    resume_after_script: BTreeSet::new(),
                },
            ),
        }
    }
}

impl InputQueues {
    #[track_caller]
    pub fn lock(&self) -> RankedGuard<'_, Queues> {
        self.queues.lock()
    }
}

impl Queues {
    /// Save queue snapshots to `store` from now on.
    pub fn start_writer(&mut self, store: Arc<HistoryStore>) {
        self.saves = spawn_queue_writer(store);
    }

    pub fn get(&self, session: SessionId) -> Option<&SessionInput> {
        self.inputs.get(&session)
    }

    pub fn get_mut(&mut self, session: SessionId) -> Option<&mut SessionInput> {
        self.inputs.get_mut(&session)
    }

    /// `session`'s input, made empty when it has none.
    pub fn entry(&mut self, session: SessionId) -> &mut SessionInput {
        let first = self.first_id;
        self.inputs
            .entry(session)
            .or_insert_with(|| SessionInput::starting_at(first))
    }

    pub fn sessions_with_input(&self) -> Vec<SessionId> {
        self.inputs.keys().copied().collect()
    }

    /// Take the saved `queue` as `session`'s input, unless it has one already; says whether it
    /// was taken.
    pub fn restore(&mut self, session: SessionId, queue: Vec<SavedMessage>) -> bool {
        if self.inputs.contains_key(&session) {
            return false;
        }
        let restored = SessionInput::restored(queue, self.first_id);
        // What the file holds already: saved again only after a change.
        self.saved.insert(session, restored.revision());
        self.inputs.insert(session, restored);
        true
    }

    /// Drop `session`'s input: the session is gone.
    pub fn forget(&mut self, session: SessionId) {
        self.inputs.remove(&session);
        self.saved.remove(&session);
    }

    /// Hand a snapshot of `session`'s queue to the writer when it changed since the last one.
    /// Under the lock, so snapshots are numbered in the order of the changes.
    pub fn save(&mut self, session: SessionId) {
        let (Some(saves), Some(input)) = (&self.saves, self.inputs.get(&session)) else {
            return;
        };
        let revision = input.revision();
        if self.saved.get(&session) == Some(&revision) {
            return;
        }
        self.generation += 1;
        let snapshot = QueueSnapshot {
            session,
            generation: self.generation,
            entries: input.to_save(),
        };
        if saves.send(snapshot).is_ok() {
            self.saved.insert(session, revision);
        }
    }

    /// Every queue counts as unsaved again.
    pub fn forget_saved(&mut self) {
        self.saved.clear();
    }

    /// Mark a start of `session` as in flight. Idempotent: input already held stays.
    pub fn begin_start(&mut self, session: SessionId) {
        self.starting.entry(session).or_default();
    }

    pub fn is_starting(&self, session: SessionId) -> bool {
        self.starting.contains_key(&session)
    }

    pub fn any_starting(&self) -> bool {
        !self.starting.is_empty()
    }

    pub fn starting_sessions(&self) -> HashSet<SessionId> {
        self.starting.keys().copied().collect()
    }

    /// [`Self::is_starting`], or it waits for the start-up script to resume.
    pub fn is_starting_or_waiting(&self, session: SessionId) -> bool {
        self.is_starting(session) || self.held() && self.resume_after_script.contains(&session)
    }

    /// The sessions with a start in flight, also one that waits for the start-up script.
    pub fn starting_or_waiting(&self) -> HashSet<SessionId> {
        let mut all = self.starting_sessions();
        if self.held() {
            all.extend(&self.resume_after_script);
        }
        all
    }

    /// Hold `input` when `session` is starting; says whether it was held.
    pub fn hold_for_start(
        &mut self,
        session: SessionId,
        input: impl FnOnce() -> HeldInput,
    ) -> bool {
        let Some(held) = self.starting.get_mut(&session) else {
            return false;
        };
        held.push(input());
        true
    }

    /// What was held for `session`'s start, to be written off the lock. `None` ends the start:
    /// nothing was left, seen under the lock, so no input can overtake a held one. Also `None`
    /// when no start was in flight.
    pub fn take_held_for_start(&mut self, session: SessionId) -> Option<Vec<HeldInput>> {
        let held = self.starting.get_mut(&session)?;
        if held.is_empty() {
            self.starting.remove(&session);
            return None;
        }
        Some(std::mem::take(held))
    }

    /// Whether the sessions are kept from working, by the orchestrator or by the start-up script.
    pub fn held(&self) -> bool {
        self.turns_held || self.script_runs
    }

    pub fn held_by(&self, hold: Hold) -> bool {
        match hold {
            Hold::Turns => self.turns_held,
            Hold::Script => self.script_runs,
        }
    }

    pub fn releasing(&self) -> bool {
        self.releasing
    }

    pub fn hold(&mut self, hold: Hold) {
        self.set(hold, true);
    }

    fn set(&mut self, hold: Hold, on: bool) {
        match hold {
            Hold::Turns => self.turns_held = on,
            Hold::Script => self.script_runs = on,
        }
        if !self.held() {
            self.resume_after_script.clear();
        }
    }

    /// Begin to release `own`, or end it at once when the other hold keeps the sessions.
    pub fn start_release(&mut self, own: Hold) -> Release {
        if !self.held_by(own) || self.releasing {
            return Release::NotNow;
        }
        if self.turns_held && self.script_runs {
            self.set(own, false);
            return Release::OtherHolds;
        }
        self.releasing = true;
        Release::Begun
    }

    /// Number a start of `session` that has to wait for the start-up script; `None` when it does
    /// not wait. Not behind a hold of the orchestrator, which refuses a start.
    pub fn queue_start(&mut self, session: SessionId) -> Option<u64> {
        (self.script_runs && !self.turns_held).then(|| {
            self.next_queued_start += 1;
            self.queued_starts.insert(self.next_queued_start, session);
            self.next_queued_start
        })
    }

    pub fn is_queued(&self, number: u64) -> bool {
        self.queued_starts.contains_key(&number)
    }

    pub fn start_is_queued(&self, session: SessionId) -> bool {
        self.queued_starts.values().any(|queued| *queued == session)
    }

    pub fn any_start_queued(&self) -> bool {
        !self.queued_starts.is_empty()
    }

    pub fn start_is_over(&mut self, number: u64) {
        self.queued_starts.remove(&number);
    }

    /// Call off the starts of `session` that wait for the start-up script.
    pub fn call_off_start(&mut self, session: SessionId) {
        self.queued_starts.retain(|_, queued| *queued != session);
        self.resume_after_script.remove(&session);
    }

    /// `sessions` resume once the start-up script ended, if one runs.
    pub fn resume_after_script(&mut self, sessions: &[SessionId]) {
        if self.script_runs {
            self.resume_after_script.extend(sessions);
        }
    }

    /// Keep what was typed for `session`'s AI process; says how much waits now.
    pub fn type_while_held(&mut self, session: SessionId, input: HeldInput) -> usize {
        self.typed_while_held.push((session, input));
        self.typed_while_held.len()
    }

    /// What was typed meanwhile, to be written off the lock. `None` ends `own` hold: nothing
    /// was left, seen under the lock.
    pub fn take_typed_or_end_hold(&mut self, own: Hold) -> Option<Vec<(SessionId, HeldInput)>> {
        if self.typed_while_held.is_empty() {
            self.set(own, false);
            self.releasing = false;
            return None;
        }
        Some(std::mem::take(&mut self.typed_while_held))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id() -> SessionId {
        SessionId(uuid::Uuid::new_v4())
    }

    fn input(serial: u64) -> HeldInput {
        (serial, b"x".to_vec(), None)
    }

    #[test]
    fn input_typed_during_a_start_is_given_back_in_order_and_then_the_start_ends() {
        let queues = InputQueues::default();
        let mut queues = queues.lock();
        let session = id();
        assert!(!queues.hold_for_start(session, || input(1)));
        queues.begin_start(session);
        assert!(queues.hold_for_start(session, || input(1)));
        assert!(queues.hold_for_start(session, || input(2)));
        queues.begin_start(session);
        let held = queues.take_held_for_start(session).unwrap();
        assert_eq!(held.iter().map(|h| h.0).collect::<Vec<_>>(), [1, 2]);
        assert!(queues.is_starting(session));
        assert_eq!(queues.take_held_for_start(session), None);
        assert!(!queues.any_starting());
    }

    #[test]
    fn a_hold_is_released_once_and_ends_when_nothing_is_left() {
        let queues = InputQueues::default();
        let mut queues = queues.lock();
        assert_eq!(queues.start_release(Hold::Turns), Release::NotNow);
        queues.hold(Hold::Turns);
        assert_eq!(queues.type_while_held(id(), input(1)), 1);
        assert_eq!(queues.start_release(Hold::Turns), Release::Begun);
        assert_eq!(queues.start_release(Hold::Turns), Release::NotNow);
        assert_eq!(queues.take_typed_or_end_hold(Hold::Turns).unwrap().len(), 1);
        assert!(queues.held());
        assert_eq!(queues.take_typed_or_end_hold(Hold::Turns), None);
        assert!(!queues.held() && !queues.releasing());
    }

    #[test]
    fn each_hold_ends_by_itself_and_a_start_waits_for_the_script_only() {
        let queues = InputQueues::default();
        let mut queues = queues.lock();
        let (session, other) = (id(), id());
        assert_eq!(queues.queue_start(session), None);
        queues.hold(Hold::Script);
        let number = queues.queue_start(session).expect("it waits");
        queues.resume_after_script(&[session, other]);
        assert!(queues.is_queued(number) && queues.is_starting_or_waiting(other));
        queues.call_off_start(session);
        assert!(!queues.any_start_queued() && !queues.is_starting_or_waiting(session));
        queues.hold(Hold::Turns);
        assert_eq!(queues.queue_start(session), None);
        assert_eq!(queues.start_release(Hold::Script), Release::OtherHolds);
        assert!(queues.held() && !queues.held_by(Hold::Script) && !queues.releasing());
        assert!(queues.is_starting_or_waiting(other));
        assert_eq!(queues.start_release(Hold::Turns), Release::Begun);
        assert_eq!(queues.take_typed_or_end_hold(Hold::Turns), None);
        assert!(!queues.held() && queues.starting_or_waiting().is_empty());
    }

    #[test]
    fn a_saved_queue_does_not_replace_the_one_in_memory() {
        let queues = InputQueues::default();
        let mut queues = queues.lock();
        let session = id();
        assert!(queues.restore(session, Vec::new()));
        assert!(!queues.restore(session, Vec::new()));
        queues.forget(session);
        assert!(queues.get(session).is_none());
    }
}
