//! A structured session (feature 938): the AI CLI over pipes rather than in a pseudo-terminal,
//! writing stream-json lines the daemon parses into typed events (contracts/claude-stream-json.md).
//!
//! The launch is a terminal session's — the same command, cwd, environment and argv, behind the
//! provider's [`structured_args`] (FR-005, FR-006) — and so is the lifecycle: the child and its
//! process tree are a [`SupervisedChild`], as a [`crate::sessions::supervisor::PtySession`]'s are (FR-009).
//!
//! [`structured_args`]: micold_core::sessions::provider::AiCliProvider::structured_args

pub mod backend;

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{self, BufRead, Write};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use backend::{backend_for, BackendStart, PermissionAsk, StructuredBackend};
use micold_core::sessions::session::{KindRefusal, PermissionMode, SessionId};
use micold_core::sessions::structured::acp::PermissionVerdict;
use micold_core::sessions::structured::commands::parse_initialize;
use micold_core::sessions::structured::control::{next_request_id, parse_set_model};
use micold_core::sessions::structured::effort::{EffortChoice, EffortLevel};
use micold_core::sessions::structured::input::{Message, QueueEntryId};
use micold_core::sessions::structured::model::ModelChoice;
use micold_core::sessions::structured::permission::PromptCall;
use micold_core::sessions::structured::Receipt;
use micold_core::sessions::structured::{
    ControlOutcome, EventHistory, InterruptAsk, LineSplitter, NoticeKind, SequencedEvent,
    StructuredEvent, Turn, TurnId, TurnState, UserMessageRefusal,
};
use micold_core::sessions::structured::{HandOverEnd, ReceiptSeen};
use micold_core::sessions::terminal::{launch_args, LaunchSpec};
use tokio::sync::{broadcast, oneshot};

use crate::platform::write_order::{WriteOrder, WritePlace};
use crate::sessions::stream_activity::StreamActivity;
use crate::sessions::supervision::ExitOutcome;
use crate::sessions::supervisor::{
    apply_session_base, ensure_cwd_exists, Supervised, SupervisedChild,
};

/// How many live events a viewer may fall behind before its receiver lags (R6).
const LIVE_CAPACITY: usize = 1024;

/// The bounds of an [`EventStream`]: its history's event count and line text (R5), and how many
/// live events a viewer may fall behind before its receiver lags (R6). Lowered only by tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamBounds {
    pub max_events: usize,
    pub max_bytes: usize,
    pub live_capacity: usize,
}

impl Default for StreamBounds {
    fn default() -> Self {
        Self {
            max_events: micold_core::sessions::structured::MAX_EVENTS,
            max_bytes: micold_core::sessions::structured::MAX_BYTES,
            live_capacity: LIVE_CAPACITY,
        }
    }
}

/// A structured session's events: the bounded history every viewer starts from, and the channel
/// each new event is broadcast on (R6, FR-016, FR-017). Kept by the daemon apart from the process,
/// so the events written before an exit are still there after it (FR-009).
pub struct EventStream {
    history: Mutex<EventHistory>,
    live: broadcast::Sender<SequencedEvent>,
}

impl Default for EventStream {
    fn default() -> Self {
        Self::with_bounds(StreamBounds::default())
    }
}

impl EventStream {
    /// An empty stream under `bounds`.
    pub fn with_bounds(bounds: StreamBounds) -> Self {
        Self {
            history: Mutex::new(EventHistory::with_bounds(
                bounds.max_events,
                bounds.max_bytes,
            )),
            live: broadcast::channel(bounds.live_capacity).0,
        }
    }

    /// A stream around a history restored from a saved one (research R14): `events` are the
    /// retained ones after `omitted` evicted, numbered from `omitted`, under `bounds`.
    pub fn restored(omitted: u64, events: Vec<StructuredEvent>, bounds: StreamBounds) -> Self {
        Self {
            history: Mutex::new(EventHistory::restored_with_bounds(
                omitted,
                events,
                bounds.max_events,
                bounds.max_bytes,
            )),
            live: broadcast::channel(bounds.live_capacity).0,
        }
    }

    /// The history as `(omitted, events, next_seq)` for a save, taken under the history lock so
    /// the three agree.
    pub fn saved_snapshot(&self) -> (u64, Vec<SequencedEvent>, u64) {
        let history = self.history.lock().unwrap_or_else(|e| e.into_inner());
        let (omitted, events) = history.snapshot();
        (omitted, events, history.next_seq())
    }

    /// The session's command list as the history holds it ([`CommandList::from_history`], FR-009),
    /// read under the history lock from the latest `Init` and `CommandsReported` alone, without
    /// copying the history (#943 FR-010, FR-018).
    ///
    /// [`CommandList::from_history`]: micold_core::sessions::structured::commands::CommandList::from_history
    pub fn command_list(&self) -> micold_core::sessions::structured::commands::CommandList {
        let history = self.history.lock().unwrap_or_else(|e| e.into_inner());
        let (mut init, mut reported) = (None, None);
        for event in history.iter().rev() {
            match event.event {
                StructuredEvent::Init { .. } if init.is_none() => init = Some(event),
                StructuredEvent::CommandsReported { .. } if reported.is_none() => {
                    reported = Some(event)
                }
                _ => {}
            }
            if init.is_some() && reported.is_some() {
                break;
            }
        }
        let latest: Vec<SequencedEvent> = init.into_iter().chain(reported).cloned().collect();
        micold_core::sessions::structured::commands::CommandList::from_history(&latest)
    }

    /// The `seq` the next event gets: what the periodic saver counts (a save is due after a new
    /// event).
    pub fn next_seq(&self) -> u64 {
        self.history
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .next_seq()
    }

    /// The models the latest `CommandsReported` note lists, with what each supports (#1554 R3):
    /// read under the history lock without copying the history; none before the CLI reported any.
    pub fn reported_models(&self) -> Vec<micold_core::sessions::structured::ReportedModel> {
        let history = self.history.lock().unwrap_or_else(|e| e.into_inner());
        latest_reported_models(history.iter().map(|e| &e.event)).to_vec()
    }

    /// Append an `EffortChanged` note naming `effort`, unless the history's last such note already
    /// names it (#1554 R5): checked and appended under the history lock.
    pub fn push_effort_note(
        &self,
        effort: &micold_core::sessions::structured::effort::EffortChoice,
    ) {
        let mut history = self.history.lock().unwrap_or_else(|e| e.into_inner());
        let last = history.iter().rev().find_map(|e| match &e.event {
            StructuredEvent::EffortChanged { effort } => Some(effort),
            _ => None,
        });
        if last == Some(effort) {
            return;
        }
        let sequenced = history.append(StructuredEvent::EffortChanged {
            effort: effort.clone(),
        });
        let _ = self.live.send(sequenced);
    }

    /// Append `event` to the history and broadcast it, under the history lock, so a viewer that
    /// [`Self::subscribe`]s sees each event exactly once: in its snapshot or on its receiver.
    pub fn push(&self, event: StructuredEvent) {
        let mut history = self.history.lock().unwrap_or_else(|e| e.into_inner());
        let sequenced = history.append(event);
        // No receiver is not an error: nobody is viewing the session.
        let _ = self.live.send(sequenced);
    }

    /// The history as `(omitted, events)` and a receiver of every later event, taken in one
    /// critical section (R6).
    pub fn subscribe(
        &self,
    ) -> (
        u64,
        Vec<SequencedEvent>,
        broadcast::Receiver<SequencedEvent>,
    ) {
        let history = self.history.lock().unwrap_or_else(|e| e.into_inner());
        let (omitted, events) = history.snapshot();
        (omitted, events, self.live.subscribe())
    }
}

/// Why a user message did not reach a structured session's CLI (FR-008). Its text is never in it.
#[derive(Debug)]
pub enum UserMessageUndelivered {
    /// Refused before anything was written.
    Refused(UserMessageRefusal),
    /// Accepted, and writing it to the CLI's stdin failed.
    WriteFailed(io::Error),
}

impl std::fmt::Display for UserMessageUndelivered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(why) => why.fmt(f),
            Self::WriteFailed(err) => write!(f, "The message could not be sent to the CLI: {err}"),
        }
    }
}

/// How long the daemon waits for the CLI's answer to a control request (#942 data-model
/// *ControlRequest*, FR-017).
pub const CONTROL_ANSWER_BOUND: Duration = Duration::from_secs(10);

/// How long an interrupt may go unanswered by the turn's end before every window is told it is
/// overdue (#941 FR-015). Lowered only by tests (`DaemonState::set_interrupt_overdue`).
pub const INTERRUPT_OVERDUE: Duration = Duration::from_secs(10);

/// Why a control request got no answer from the CLI (#943 I-4).
#[derive(Debug)]
pub enum ControlFailed {
    /// No answer within [`CONTROL_ANSWER_BOUND`].
    NoAnswer,
    /// The process's output ended first.
    Stopped,
    /// Writing the request to the CLI's stdin failed.
    Unsent(io::Error),
    /// The CLI has no such setter, or did not advertise it: nothing was sent.
    Unsupported,
}

/// How long an interrupt may wait for a startup handshake the agent never answers before the
/// process is killed and the turn ends interrupted.
pub const HANDSHAKE_GRACE: Duration = Duration::from_secs(15);

/// The user's side of an agent's permission request, handed over by the stdout reader: the call to
/// show, and where the verdict goes. The handler must answer once, and may do so from any thread.
pub type PermissionHandler =
    Arc<dyn Fn(PromptCall, Box<dyn FnOnce(PermissionVerdict) + Send>) + Send + Sync>;

/// Why a running session's CLI did not change its permission mode (FR-017): the user is told this.
#[derive(Debug)]
pub enum ModeChangeFailed {
    /// The CLI answered `error`: its text.
    Refused(String),
    /// No answer within [`CONTROL_ANSWER_BOUND`].
    NoAnswer,
    /// The process's output ended first.
    Stopped,
    /// Writing the request to the CLI's stdin failed.
    Unsent(io::Error),
}

impl From<ControlFailed> for ModeChangeFailed {
    fn from(failed: ControlFailed) -> Self {
        match failed {
            ControlFailed::NoAnswer => Self::NoAnswer,
            ControlFailed::Stopped => Self::Stopped,
            ControlFailed::Unsent(err) => Self::Unsent(err),
            ControlFailed::Unsupported => {
                Self::Refused("This agent has no such setting.".to_owned())
            }
        }
    }
}

impl std::fmt::Display for ModeChangeFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(text) => f.write_str(text),
            Self::NoAnswer => f.write_str("Claude did not answer the mode change."),
            Self::Stopped => f.write_str("Claude stopped before it answered."),
            Self::Unsent(err) => write!(f, "The mode change could not be sent to the CLI: {err}"),
        }
    }
}

/// The control requests of one process waiting for their answers (data-model *ControlRequest*): a
/// request id's `oneshot`, resolved by the stdout reader on the `control_response` for it. At the
/// end of the output every waiter is dropped, which ends its wait, and no new one is taken.
struct ControlWaiters(Mutex<Option<HashMap<String, oneshot::Sender<ControlOutcome>>>>);

impl ControlWaiters {
    fn new() -> Self {
        Self(Mutex::new(Some(HashMap::new())))
    }

    /// A receiver of `request_id`'s answer; `None` once the output ended.
    fn wait_for(&self, request_id: &str) -> Option<oneshot::Receiver<ControlOutcome>> {
        let (sender, receiver) = oneshot::channel();
        lock(&self.0)
            .as_mut()?
            .insert(request_id.to_string(), sender);
        Some(receiver)
    }

    /// Stop waiting for `request_id`.
    fn forget(&self, request_id: &str) {
        if let Some(waiting) = lock(&self.0).as_mut() {
            waiting.remove(request_id);
        }
    }

    /// The CLI answered `request_id`; an answer nobody waits for is dropped.
    fn resolve(&self, request_id: &str, outcome: &ControlOutcome) {
        let waiter = lock(&self.0).as_mut().and_then(|w| w.remove(request_id));
        if let Some(waiter) = waiter {
            let _ = waiter.send(outcome.clone());
        }
    }

    /// The output ended: every wait ends unanswered, and later ones at once.
    fn close(&self) {
        lock(&self.0).take();
    }
}

/// A `set_model` request written to the CLI and not answered yet (#943 R7): the choice it asks
/// for, and whether it was deferred past a turn (its refusal is then a [`StructuredEvent::ModelRefused`]
/// note; an idle one's refusal is its requester's answer).
struct ModelAsk {
    choice: ModelChoice,
    deferred: bool,
}

/// The `set_model` requests of one process waiting for their answers, by request id.
type ModelAsks = Mutex<HashMap<String, ModelAsk>>;

/// The note the answer to `ask` becomes, in the answer's place (#943 R7, FR-015, FR-016): an
/// accepted change names the model the CLI resolved (the choice's name when it named none); a
/// deferred one it refused, its reason; an idle refusal, nothing.
fn model_note(ask: &ModelAsk, outcome: &ControlOutcome) -> Option<StructuredEvent> {
    match outcome {
        ControlOutcome::Success(_) => Some(StructuredEvent::ModelChanged {
            model: parse_set_model(outcome).unwrap_or_else(|_| ask.choice.cli_value().to_owned()),
        }),
        ControlOutcome::Error { message, .. } if ask.deferred => {
            Some(StructuredEvent::ModelRefused {
                model: ask.choice.cli_value().to_owned(),
                message: message.clone(),
            })
        }
        ControlOutcome::Error { .. } => None,
    }
}

/// The models the latest `CommandsReported` note among `events` (oldest first) lists; none when
/// there is no such note (#1554 R3).
pub fn latest_reported_models<'a>(
    events: impl DoubleEndedIterator<Item = &'a StructuredEvent>,
) -> &'a [micold_core::sessions::structured::ReportedModel] {
    events
        .rev()
        .find_map(|event| match event {
            StructuredEvent::CommandsReported { models, .. } => Some(models.as_slice()),
            _ => None,
        })
        .unwrap_or_default()
}

/// An `apply_flag_settings` effort request written to the CLI and not answered yet (#1554 R1, R4,
/// R5).
struct EffortAsk {
    /// The choice its answer is noted under; none for a re-apply after a model change (R4), which
    /// is never noted.
    choice: Option<EffortChoice>,
    /// Written at a turn's end: its refusal is an [`StructuredEvent::EffortRefused`] note (FR-005);
    /// an idle one's refusal is its requester's answer.
    deferred: bool,
    /// The level it asks for, and the level asked for before it, which stays when it is refused.
    level: Option<EffortLevel>,
    before: Option<EffortLevel>,
}

/// The effort requests of one process waiting for their answers, by request id.
type EffortAsks = Mutex<HashMap<String, EffortAsk>>;

/// The level the CLI was last asked for: launched with, or sent and not refused (#1554 R4).
type EffortSent = Mutex<Option<EffortLevel>>;

impl EffortAsk {
    /// Its request was refused or never reached the CLI: the level asked for before it is the
    /// CLI's again, unless a later request was sent since.
    fn undo(&self, sent: &EffortSent) {
        let mut sent = lock(sent);
        if *sent == self.level {
            *sent = self.before.clone();
        }
    }
}

/// The note the answer to `ask` becomes (#1554 FR-004, FR-005): an accepted change, the choice from
/// here on; a deferred one refused, its reason; an idle refusal or a re-apply, nothing.
fn effort_note(ask: &EffortAsk, outcome: &ControlOutcome) -> Option<StructuredEvent> {
    let effort = ask.choice.clone()?;
    match outcome {
        ControlOutcome::Success(_) => Some(StructuredEvent::EffortChanged { effort }),
        ControlOutcome::Error { message, .. } if ask.deferred => {
            Some(StructuredEvent::EffortRefused {
                effort,
                message: message.clone(),
            })
        }
        ControlOutcome::Error { .. } => None,
    }
}

/// An effort change waiting for the turn in progress to end (#1554 R1, R4): the level to ask for,
/// and the user's choice it is noted under (none for a re-apply after a model change).
struct PendingEffort {
    choice: Option<EffortChoice>,
    level: Option<EffortLevel>,
}

/// Why a running session's CLI did not change its effort (#1554 FR-005): the sentence the user is
/// shown.
pub fn effort_change_failed(failed: &ControlFailed) -> String {
    match failed {
        ControlFailed::NoAnswer => "Claude did not answer the effort change.".to_owned(),
        ControlFailed::Stopped => "Claude stopped before it answered.".to_owned(),
        ControlFailed::Unsent(err) => {
            format!("The effort change could not be sent to the CLI: {err}")
        }
        ControlFailed::Unsupported => "This agent has no effort setting.".to_owned(),
    }
}

/// The CLI's answer to a control request, waited for up to [`CONTROL_ANSWER_BOUND`]: `Ok` on its
/// `success`, its refusal's text, or why there was no answer.
async fn control_answer(
    answer: oneshot::Receiver<ControlOutcome>,
) -> Result<(), Result<String, ControlFailed>> {
    match tokio::time::timeout(CONTROL_ANSWER_BOUND, answer).await {
        Ok(Ok(ControlOutcome::Success(_))) => Ok(()),
        Ok(Ok(ControlOutcome::Error { message, .. })) => Err(Ok(message)),
        Ok(Err(_)) => Err(Err(ControlFailed::Stopped)),
        Err(_) => Err(Err(ControlFailed::NoAnswer)),
    }
}

/// Why a running session's CLI did not change its model (#943 FR-016): the sentence the user is
/// shown.
pub fn model_change_failed(failed: &ControlFailed) -> String {
    match failed {
        ControlFailed::NoAnswer => "Claude did not answer the model change.".to_owned(),
        ControlFailed::Stopped => "Claude stopped before it answered.".to_owned(),
        ControlFailed::Unsent(err) => {
            format!("The model change could not be sent to the CLI: {err}")
        }
        ControlFailed::Unsupported => {
            "This agent does not advertise a model setting; the choice applies to its next session."
                .to_owned()
        }
    }
}

/// What ended a turn ([`TurnClosed`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClosedBy {
    /// The CLI's `result`.
    Result,
    /// The end of the process's output; `TurnClosed::turn` is the turn it cut off, if one was
    /// open.
    Exit,
}

/// A turn the stdout reader ended, or the end of a process's output, on its way to the input
/// driver (#941 data-model *Daemon*, research R2). Named apart from the activity's turn end.
#[derive(Clone, PartialEq, Eq)]
pub struct TurnClosed {
    pub session: SessionId,
    /// The process's [`StructuredSession::serial`], so a late end of an earlier process is told
    /// from the current one's.
    pub process: u64,
    /// The turn that ended; `None` for an output that ended between turns, and for the `result` of a
    /// turn that the CLI began itself.
    pub turn: Option<TurnId>,
    pub by: ClosedBy,
    /// Whether an interrupt was asked for during the turn.
    pub interrupted: bool,
    /// The last text of a turn that ended by itself and without an error, as the CLI reported it:
    /// not masked, and never logged (#2901).
    pub closing_text: Option<String>,
}

/// Without the closing text, so that no log shows it.
impl std::fmt::Debug for TurnClosed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TurnClosed")
            .field("session", &self.session)
            .field("process", &self.process)
            .field("turn", &self.turn)
            .field("by", &self.by)
            .field("interrupted", &self.interrupted)
            .finish_non_exhaustive()
    }
}

/// What a process's stdout said of messages sent now (#3218), on its way to the input driver: which
/// one the agent has or may not have got, or that the CLI reports what it receives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandOverReport {
    pub session: SessionId,
    /// The process's [`StructuredSession::serial`].
    pub process: u64,
    pub ended: Option<Handed>,
    /// Another turn is open than before the line it was read from, or none, and that line was no
    /// `result`, which is reported by itself.
    pub turn_changed: bool,
}

/// Where a message sent now went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handed {
    Received(QueueEntryId),
    Returned(QueueEntryId),
}

/// What a structured session's stdout reader reports to the input driver, in the order it read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputReport {
    TurnClosed(TurnClosed),
    HandOver(HandOverReport),
}

/// The serial of the next structured process this daemon run spawns.
static NEXT_SERIAL: AtomicU64 = AtomicU64::new(1);

/// Where a structured session's events go, in order: the stdout reader's events and the
/// [`StructuredEvent::UserSent`] note of a message being written (#941 research R3). Its lock is
/// held by the reader across ending a turn and passing the event on, and by a writer only to set
/// or pass on its note, never across the write itself.
struct Emit {
    on_event: Box<dyn FnMut(StructuredEvent) + Send>,
    /// The note of the message being written: passed on before the next line the reader reads,
    /// or after the write, whichever is first; dropped when the write fails first.
    sending: Option<StructuredEvent>,
}

impl Emit {
    fn emit(&mut self, event: StructuredEvent) {
        self.flush();
        (self.on_event)(event);
    }

    fn flush(&mut self) {
        if let Some(note) = self.sending.take() {
            (self.on_event)(note);
        }
    }
}

/// One daemon-hosted structured session: the CLI's child process with piped stdin, stdout and
/// stderr. Stdout is read line by line into events, stderr into the daemon's log (FR-010).
pub struct StructuredSession {
    id: SessionId,
    /// The wire protocol of this session's CLI (#2740): what goes to stdin and what a line means.
    backend: Arc<dyn StructuredBackend>,
    process: SupervisedChild,
    /// When it last wrote, and the tool calls it waits for (#3157).
    activity: Arc<StreamActivity>,
    /// The last line the CLI wrote to stderr: why it exited, when it says (#2205).
    last_stderr: Arc<Mutex<Option<String>>>,
    /// The CLI's stdin, which user messages and control requests are written to (FR-008, #942
    /// R6). Behind a mutex so a write takes `&self` and two writes never interleave; `None` once
    /// teardown closed it.
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    /// The user messages still to be written: an interrupt waits for its turn's own (#941 R4), and
    /// a message for those before it (#3218 R5).
    unwritten: WriteOrder<TurnId>,
    /// Control requests waiting for the CLI's answer, shared with the stdout reader.
    control: Arc<ControlWaiters>,
    /// The `set_model` requests not answered yet, shared with the stdout reader, which turns each
    /// answer into its note (#943 R7).
    model_asks: Arc<ModelAsks>,
    /// The effort requests not answered yet, shared with the stdout reader, which turns each answer
    /// into its note (#1554 R5).
    effort_asks: Arc<EffortAsks>,
    /// The effort level the CLI was last asked for (#1554 R4), shared with the stdout reader, which
    /// puts the one before back when a request is refused.
    effort_sent: Arc<EffortSent>,
    /// The model the CLI runs: launched with, or the last `set_model` it accepted (#1554 R4).
    cli_model: Arc<Mutex<ModelChoice>>,
    /// An effort change made during a turn, written after the deferred model when it ends (#1554
    /// R1, R4).
    deferred_effort: Mutex<Option<PendingEffort>>,
    /// Whether the latest effort pick deferred past a turn was written ([`Self::effort_pick_written`]).
    effort_pick_sent: AtomicBool,
    /// A model chosen while a turn was in progress (#943 FR-015): written before the next user
    /// message, or once the turn's `result` is in, whichever is first. A later pick replaces it.
    /// Taken only under the stdin mutex, so it is written once.
    deferred_model: Mutex<Option<ModelChoice>>,
    /// This process's turn (research R7): a new process starts `Idle`, so a restart resets it.
    /// Shared with the stdout reader, which ends the turn on a `result` and at end-of-file. Taken
    /// under the daemon's state lock by every decision on the turn (#941 R1), never the other way
    /// round.
    turn: Arc<Mutex<TurnState>>,
    /// Where events go, shared with the stdout reader (#941 R3).
    emit: Arc<Mutex<Emit>>,
    /// Set by the stdout reader at its end-of-file, before it reports the end.
    stdout_ended: Arc<AtomicBool>,
    /// This process's serial in the daemon run.
    serial: u64,
    /// The stdout and stderr reader threads, joined by [`Self::teardown`].
    readers: Mutex<Vec<JoinHandle<()>>>,
    /// Set when both readers have seen end-of-file.
    output_ended: Arc<ReadersDone>,
    /// Set by the first [`Self::teardown`]; a later call does nothing.
    torn_down: AtomicBool,
    /// Set before the daemon kills the process: its exit was asked for, so an idle exit adds no
    /// note (#2232 R1 b).
    stop_asked: Arc<AtomicBool>,
    /// Where an interrupt ends the session's pending permission requests, for a backend whose
    /// protocol makes the client answer them on cancel (#2740 M2a review M1): set once by
    /// [`Self::spawn_serving`].
    cancel_endings: std::sync::OnceLock<Arc<crate::sessions::permission::Endings>>,
}

/// How many of a session's two readers have not yet seen end-of-file.
#[derive(Default)]
struct ReadersDone(std::sync::atomic::AtomicUsize);

impl ReadersDone {
    fn all(&self) -> bool {
        self.0.load(Ordering::Acquire) == 0
    }
    fn one_done(&self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

impl StructuredSession {
    /// Spawn `spec`'s AI CLI as a structured session: [`structured_args`], then `launch_args(spec)`,
    /// then `extra_args` (the activity wiring and, last, the tool server), in `spec.cwd` with
    /// `spec.env` over the provider's `structured_env` (feature 944) over the daemon's environment
    /// cleaned as a terminal session's is (R3). Each line
    /// the CLI writes to stdout reaches `on_event` as one event, in order, and a trailing partial
    /// line at end-of-file as one more (FR-014). A `result` ends the turn; at end-of-file a turn
    /// still in progress ends with a `TurnEndedWithoutResult` note, after the last line (R7), and
    /// then `on_end` runs: the process's output is over (#942 FR-011). `on_report` is told of each
    /// `result`, after the event, and of the output's end, before `on_end` (#941 R2), and of what
    /// became of each message sent now, before the `result` that told it (#3218).
    ///
    /// The first line written to the CLI's stdin is an `initialize` control request (#943 R1); its
    /// answer reaches `on_event` as a [`StructuredEvent::CommandsReported`] note in the answer's
    /// place, and a refused answer as nothing.
    ///
    /// Refused if `spec.cwd` does not exist (FR-006c), and for a CLI with no structured mode
    /// (FR-003).
    ///
    /// [`structured_args`]: micold_core::sessions::provider::AiCliProvider::structured_args
    pub fn spawn(
        id: SessionId,
        spec: &LaunchSpec,
        extra_args: &[OsString],
        on_event: impl FnMut(StructuredEvent) + Send + 'static,
        on_report: impl FnMut(InputReport) + Send + 'static,
        on_end: impl FnOnce() + Send + 'static,
    ) -> io::Result<Self> {
        Self::spawn_resuming(
            id, spec, extra_args, None, None, on_event, on_report, on_end,
        )
    }

    /// [`Self::spawn`] for the daemon: an ACP agent's permission requests become tasks on `tasks`
    /// (see [`crate::sessions::permission::serve_acp`]), served by the service with the state.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_serving(
        id: SessionId,
        spec: &LaunchSpec,
        extra_args: &[OsString],
        tasks: tokio::sync::mpsc::UnboundedSender<crate::platform::state::AcpTask>,
        endings: Arc<crate::sessions::permission::Endings>,
        on_event: impl FnMut(StructuredEvent) + Send + 'static,
        on_report: impl FnMut(InputReport) + Send + 'static,
        on_end: impl FnOnce() + Send + 'static,
    ) -> io::Result<Self> {
        let watching = Arc::clone(&endings);
        let handler: PermissionHandler = Arc::new(move |call, reply| {
            // Watched here, on the reader thread, before the request is queued: the turn's or the
            // process's end is signalled from this same thread, after the line that asked, so an
            // end can never fall between the ask and the task that serves it (review M2).
            let ending = watching.watch(id);
            // A send fails only once the service is stopping: the agent is told nothing, and its
            // process ends with the service.
            let _ = tasks.send(Box::new(move |state| {
                Box::pin(async move {
                    crate::sessions::permission::serve_acp(&state, id, call, ending, reply).await;
                })
            }));
        });
        let session = Self::spawn_resuming(
            id,
            spec,
            extra_args,
            None,
            Some(handler),
            on_event,
            on_report,
            on_end,
        )?;
        let _ = session.cancel_endings.set(endings);
        Ok(session)
    }

    /// [`Self::spawn`] that resumes the provider's own conversation `resume` (an ACP `sessionId`,
    /// [`Self::provider_session_id`] of the process before), where the CLI's protocol can; a CLI
    /// that cannot starts a new conversation and says so (#2740).
    ///
    /// `permissions` serves the CLI's own permission requests (ACP): without it each is declined.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_resuming(
        id: SessionId,
        spec: &LaunchSpec,
        extra_args: &[OsString],
        resume: Option<String>,
        permissions: Option<PermissionHandler>,
        on_event: impl FnMut(StructuredEvent) + Send + 'static,
        on_report: impl FnMut(InputReport) + Send + 'static,
        on_end: impl FnOnce() + Send + 'static,
    ) -> io::Result<Self> {
        ensure_cwd_exists(&spec.cwd)?;
        let provider = spec.provider.provider();
        let Some(structured) = provider.structured_args() else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                KindRefusal::NotSupported(spec.provider).to_string(),
            ));
        };
        let start = BackendStart {
            cwd: &spec.cwd,
            resume: resume.as_deref(),
        };
        let Some(backend) = backend_for(spec.provider, &start) else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("{} has no structured backend yet", provider.display_name()),
            ));
        };
        let command_in = |prefix: Option<Vec<OsString>>| {
            let mut argv = prefix.unwrap_or_default();
            argv.push(provider.command().into());
            let mut cmd = Command::new(&argv[0]);
            cmd.args(&argv[1..]);
            // First: what the environment is cleaned of depends on it.
            cmd.current_dir(&spec.cwd);
            apply_session_base(&mut cmd);
            cmd.envs(provider.structured_env().iter().copied())
                .envs(spec.env.iter().map(|(k, v)| (k, v)));
            cmd
        };
        let direct = command_in(None);
        let path = direct
            .get_envs()
            .find(|(name, _)| *name == "PATH")
            .map_or_else(
                || std::env::var_os("PATH"),
                |(_, value)| value.map(ToOwned::to_owned),
            );
        let mut cmd = match crate::sessions::session_exec::prefix(
            provider.command().as_ref(),
            path.as_deref(),
            Some(&spec.cwd),
            crate::sessions::session_exec::Reaper::Wrapper,
        ) {
            None => direct,
            wrapped => command_in(wrapped),
        };
        micold_core::platform::process::no_window(&mut cmd);
        // Its own process group, as a PTY child is its own session: the group is what teardown
        // ends (FR-036).
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        cmd.args(structured)
            .args(launch_args(spec))
            .args(extra_args)
            .env(crate::sessions::worktree_procs::SESSION_CWD_VAR, &spec.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = micold_core::access::socket_peers::spawn(&mut cmd)?;
        // Before anything else, as for a PTY child: on Windows this puts the child in its job.
        let tree = crate::platform::os::ProcessTree::adopt(child.id());
        let stdin = Arc::new(Mutex::new(child.stdin.take()));
        let reader_stdin = Arc::clone(&stdin);
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let process = SupervisedChild::new(Supervised::new(Box::new(child), tree));
        let (Some(stdout), Some(stderr)) = (stdout, stderr) else {
            let _ = process.kill();
            return Err(io::Error::other("the structured child has no output pipes"));
        };

        let output_ended = Arc::new(ReadersDone(2.into()));
        let last_stderr: Arc<Mutex<Option<String>>> = Arc::default();
        let reader_stderr = Arc::clone(&last_stderr);
        let reader_backend = Arc::clone(&backend);
        let turn = Arc::new(Mutex::new(TurnState::default()));
        let reader_turn = Arc::clone(&turn);
        let control = Arc::new(ControlWaiters::new());
        let reader_control = Arc::clone(&control);
        let initialize = next_request_id();
        let reader_initialize = initialize.clone();
        let model_asks: Arc<ModelAsks> = Arc::default();
        let reader_asks = Arc::clone(&model_asks);
        let effort_asks: Arc<EffortAsks> = Arc::default();
        let reader_effort_asks = Arc::clone(&effort_asks);
        let effort_sent = Arc::new(Mutex::new(spec.effort.clone()));
        let reader_effort_sent = Arc::clone(&effort_sent);
        let cli_model = Arc::new(Mutex::new(spec.model.clone()));
        let reader_cli_model = Arc::clone(&cli_model);
        let activity: Arc<StreamActivity> = Arc::default();
        let reader_activity = Arc::clone(&activity);
        let mut on_event = on_event;
        let emit = Arc::new(Mutex::new(Emit {
            on_event: Box::new(move |event| {
                reader_activity.note(&event);
                if let StructuredEvent::ControlResponse {
                    request_id,
                    outcome,
                    ..
                } = &event
                {
                    // #943 R1: the answer to the spawn's `initialize` becomes, in its place, the
                    // `CommandsReported` note; a refusal adds nothing.
                    if *request_id == reader_initialize {
                        if let ControlOutcome::Success(_) = outcome {
                            let (commands, models) = parse_initialize(outcome);
                            on_event(StructuredEvent::CommandsReported { commands, models });
                        }
                        return;
                    }
                    reader_control.resolve(request_id, outcome);
                    // #943 R7: a `set_model` answer becomes its note in its place.
                    if let Some(ask) = lock(&reader_asks).remove(request_id.as_str()) {
                        if let ControlOutcome::Success(_) = outcome {
                            // #1554 R4: before its note, which re-applies the effort for it.
                            *lock(&reader_cli_model) = ask.choice.clone();
                        }
                        if let Some(note) = model_note(&ask, outcome) {
                            on_event(note);
                        }
                        return;
                    }
                    // #1554 R5: so does an effort answer.
                    if let Some(ask) = lock(&reader_effort_asks).remove(request_id.as_str()) {
                        if let ControlOutcome::Error { message, .. } = outcome {
                            ask.undo(&reader_effort_sent);
                            if ask.choice.is_none() {
                                tracing::warn!(session = %id.0, %message, "the CLI refused the effort re-applied for its model");
                            }
                        }
                        if let Some(note) = effort_note(&ask, outcome) {
                            on_event(note);
                        }
                        return;
                    }
                }
                on_event(event);
            }),
            sending: None,
        }));
        let reader_emit = Arc::clone(&emit);
        let reader_emit_reply = Arc::clone(&emit);
        let stdout_ended = Arc::new(AtomicBool::new(false));
        let reader_ended = Arc::clone(&stdout_ended);
        let serial = NEXT_SERIAL.fetch_add(1, Ordering::Relaxed);
        let reader_control = Arc::clone(&control);
        let stop_asked = Arc::new(AtomicBool::new(false));
        let reader_stop_asked = Arc::clone(&stop_asked);
        let readers = [
            spawn_reader(
                format!("stream-out-{id}"),
                Arc::clone(&output_ended),
                move || {
                    let mut on_report = on_report;
                    let idle_note = read_events(
                        stdout,
                        &*reader_backend,
                        &reader_turn,
                        &reader_emit,
                        &reader_stop_asked,
                        // What the backend asks of the daemon in answer to a line (#2740).
                        |line| write_reply(id, &reader_stdin, &reader_emit_reply, line),
                        // A permission request waits for the user, off this thread.
                        |ask| {
                            let call = ask.call.clone();
                            let (stdin, emit, backend) = (
                                Arc::clone(&reader_stdin),
                                Arc::clone(&reader_emit_reply),
                                Arc::clone(&reader_backend),
                            );
                            let answer = move |verdict| {
                                let line = backend.encode_permission_reply(&ask, verdict);
                                write_reply(id, &stdin, &emit, &line);
                                ask
                            };
                            match &permissions {
                                Some(handler) => {
                                    handler(
                                        call,
                                        Box::new(move |verdict| {
                                            answer(verdict);
                                        }),
                                    );
                                }
                                None => {
                                    let ask = answer(PermissionVerdict::Cancelled);
                                    lock(&reader_emit_reply).emit(StructuredEvent::Notice {
                                        kind: NoticeKind::Info,
                                        text: format!(
                                            "Declined a permission request: {}",
                                            ask.call.tool_name
                                        ),
                                    });
                                }
                            }
                        },
                        |read| {
                            on_report(match read {
                                Read::TurnClosed {
                                    turn,
                                    by,
                                    interrupted,
                                    closing_text,
                                } => {
                                    if by == ClosedBy::Exit {
                                        reader_ended.store(true, Ordering::Release);
                                    }
                                    InputReport::TurnClosed(TurnClosed {
                                        session: id,
                                        process: serial,
                                        turn,
                                        by,
                                        interrupted,
                                        closing_text,
                                    })
                                }
                                Read::HandOver {
                                    ended,
                                    turn_changed,
                                } => InputReport::HandOver(HandOverReport {
                                    session: id,
                                    process: serial,
                                    ended,
                                    turn_changed,
                                }),
                            });
                        },
                    );
                    reader_control.close();
                    on_end();
                    // After the process end, so a request it withdraws says so, not "turn ended"
                    // (#2232 R1 d): the idle note ends no turn.
                    if let Some(note) = idle_note {
                        (lock(&reader_emit).on_event)(note);
                    }
                },
            ),
            spawn_reader(
                format!("stream-err-{id}"),
                Arc::clone(&output_ended),
                move || log_stderr(id, stderr, &reader_stderr),
            ),
        ];
        // A reader that could not start leaves no owner for the child: end it here.
        let readers = match readers.into_iter().collect::<io::Result<Vec<_>>>() {
            Ok(readers) => readers,
            Err(e) => {
                let _ = process.kill();
                return Err(e);
            }
        };
        let session = Self {
            id,
            backend,
            process,
            activity,
            last_stderr,
            stdin,
            unwritten: WriteOrder::default(),
            control,
            model_asks,
            effort_asks,
            effort_sent,
            cli_model,
            deferred_effort: Mutex::new(None),
            effort_pick_sent: AtomicBool::new(false),
            deferred_model: Mutex::new(None),
            turn,
            emit,
            stdout_ended,
            serial,
            readers: Mutex::new(readers),
            output_ended,
            torn_down: AtomicBool::new(false),
            stop_asked,
            cancel_endings: std::sync::OnceLock::new(),
        };
        // #943 R1: ask for the commands and models before anything else reaches stdin; the
        // answer is not waited for. A CLI that cannot take it leaves the list unknown.
        if let Err(err) = session.write_initialize(&initialize) {
            tracing::warn!(session = %id.0, %err, "the initialize request could not be written");
        }
        Ok(session)
    }

    /// The provider's own id of the conversation this process runs (an ACP `sessionId`), once the
    /// agent has opened it: what [`Self::spawn_resuming`] takes to resume it (#2740).
    pub fn provider_session_id(&self) -> Option<String> {
        self.backend.provider_session_id()
    }

    /// The session's stable identity.
    pub fn id(&self) -> SessionId {
        self.id
    }

    /// Whether the child is still running: [`SupervisedChild::is_alive`].
    pub fn is_alive(&self) -> bool {
        self.process.is_alive()
    }

    /// The child's exit outcome once it has exited: [`SupervisedChild::exit_outcome`].
    pub fn exit_outcome(&self) -> Option<ExitOutcome> {
        let said = self
            .last_stderr
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        self.process
            .exit_outcome()
            .map(|outcome| with_cli_words(outcome, said.as_deref()))
    }

    /// The child's OS process id, if known.
    pub fn pid(&self) -> Option<u32> {
        self.process.pid()
    }

    /// Terminate and reap the child and its process tree: [`SupervisedChild::kill`].
    pub fn kill(&self) -> io::Result<()> {
        self.stop_asked.store(true, Ordering::Release);
        self.process.kill()
    }

    /// Whether both readers have seen end-of-file.
    pub fn output_ended(&self) -> bool {
        self.output_ended.all()
    }

    /// This process's serial in the daemon run: a later process of the session has a higher one.
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// When the process last wrote, and whether a tool call of it is still open (#3157).
    pub fn stream_activity(&self) -> (Option<micold_core::platform::clock::Uptime>, bool) {
        self.activity.of()
    }

    /// Whether the CLI can be sent a message: the child runs and its output has not ended.
    pub fn is_running(&self) -> bool {
        self.is_alive() && !self.stdout_ended.load(Ordering::Acquire)
    }

    /// This process's turn, locked. The daemon takes it under its state lock, so every decision
    /// on the turn (deliver, queue, interrupt) sees the turn as it is and opens one in the same
    /// section that read it idle (#941 R1).
    pub fn turn(&self) -> std::sync::MutexGuard<'_, TurnState> {
        lock(&self.turn)
    }

    /// The turn as the windows are shown it (#941 contracts/wire.md *StructuredInput*).
    pub fn phase(&self) -> micold_core::platform::protocol::messages::TurnPhase {
        use micold_core::platform::protocol::messages::TurnPhase;
        if !self.is_running() {
            return TurnPhase::NotRunning;
        }
        match self.turn().now() {
            Turn::Idle => TurnPhase::Idle,
            Turn::InTurn {
                turn, interrupt, ..
            } => TurnPhase::Busy { turn, interrupt },
        }
    }

    /// Whether a message to this CLI can carry pictures (#3520).
    pub fn carries_pictures(&self) -> bool {
        self.backend.carries_pictures()
    }

    /// The place of `turn`'s message in the order of the writes. Taken in the lock section that
    /// decided the message, and dropped once it was written or its failure was handled.
    pub fn will_write(&self, turn: TurnId) -> WritePlace<TurnId> {
        self.unwritten.place(turn)
    }

    /// Write `message`, for which the daemon opened `turn`, to the CLI as one stream-json user
    /// message (#941 FR-003, FR-027), and note it as [`StructuredEvent::UserSent`] with its
    /// pictures' names before any line of its turn (R3). On a failed write nothing was delivered:
    /// the note is dropped and the turn closed again. Never logs the text or the pictures.
    pub fn write_user_message(&self, turn: TurnId, message: &Message) -> io::Result<()> {
        self.unwritten.wait_before(turn);
        lock(&self.emit).sending = Some(message.sent_note());
        let written = self.write_message(message, uuid::Uuid::new_v4(), true);
        {
            let mut emit = lock(&self.emit);
            if written.is_ok() {
                emit.flush();
            } else {
                emit.sending = None;
            }
        }
        if written.is_err() {
            let mut state = lock(&self.turn);
            if state.is_open(turn) {
                state.abandon();
            }
        }
        written
    }

    /// Write `message`, sent now, as `turn`'s and named `uuid` (#3218), after every message decided
    /// before it. Its note waits until the agent has it. `opens`: it opened `turn`; one that goes
    /// into the open turn leaves a deferred model and effort for the turn's end. After a failure the
    /// caller tells the turn ([`TurnState::write_failed`]).
    pub fn write_hand_over(
        &self,
        turn: TurnId,
        uuid: uuid::Uuid,
        message: &Message,
        opens: bool,
    ) -> io::Result<()> {
        self.unwritten.wait_before(turn);
        self.write_message(message, uuid, opens)
    }

    /// One user message's line. `opens`: a model chosen during the turn before goes first (#943
    /// FR-015), then the effort (#1554 R1).
    fn write_message(&self, message: &Message, uuid: uuid::Uuid, opens: bool) -> io::Result<()> {
        let line = self
            .backend
            .encode_user_message(&message.text, &message.images, uuid);
        let mut stdin = lock(&self.stdin);
        if opens {
            self.write_deferred(&mut stdin);
        }
        write_whole(&mut stdin, &line)
    }

    /// Ask the CLI to interrupt `turn` with an `interrupt` control request (#941 R4, P-4), when
    /// `turn` is still this process's open turn, and note it as [`StructuredEvent::InterruptAsked`]
    /// before the request goes out, so the note lands inside the turn. The check, the note and the
    /// write are made under the stdin mutex: a message of a later turn is written only after it,
    /// so the request never reaches a turn it was not for. The answer is not waited on: the turn's
    /// `result` ends the turn (contracts/claude-input.md *Interrupt*), and an unanswered request
    /// is what the overdue notice covers. `Ok(false)`: the turn ended first, nothing written.
    pub fn write_interrupt(&self, turn: TurnId) -> io::Result<bool> {
        loop {
            let mut stdin = lock(&self.stdin);
            {
                let mut emit = lock(&self.emit);
                if !lock(&self.turn).is_open(turn) {
                    return Ok(false);
                }
                if self.unwritten.up_to(turn) {
                    // The turn is open but its own message is not written yet (its write is
                    // spawned after the turn opens): let it go first, so the request follows the
                    // message it interrupts. A failed write closes the turn, which ends this wait.
                    drop(emit);
                    drop(stdin);
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                }
                emit.emit(StructuredEvent::InterruptAsked);
            }
            write_whole(
                &mut stdin,
                &self.backend.encode_interrupt(&next_request_id()),
            )?;
            drop(stdin);
            // The agent waits for the answer of each request it asked, and the user can no longer
            // give one: withdraw them, which answers each `cancelled` (review M1).
            if self.backend.answers_prompts_on_cancel() {
                if let Some(endings) = self.cancel_endings.get() {
                    endings.end(
                        self.id,
                        micold_core::platform::protocol::messages::WithdrawReason::TurnEnded,
                    );
                }
            }
            return Ok(true);
        }
    }

    /// Whether the CLI's startup handshake is still open: an interrupt then cancels nothing in the
    /// agent, and one that never answers needs [`Self::watch_stalled_interrupt`].
    pub fn handshake_open(&self) -> bool {
        self.backend.handshake_open()
    }

    /// [`Self::watch_stalled_interrupt_after`] with [`HANDSHAKE_GRACE`].
    pub fn watch_stalled_interrupt(self: &Arc<Self>, turn: TurnId) {
        self.watch_stalled_interrupt_after(turn, HANDSHAKE_GRACE);
    }

    /// After an interrupt of `turn` written while the handshake was open: end the process if the
    /// turn is still open after `grace` (an agent that never answers cannot cancel its turn), so
    /// the reader's end-of-file closes it interrupted. Runs on its own thread.
    pub fn watch_stalled_interrupt_after(self: &Arc<Self>, turn: TurnId, grace: Duration) {
        let session = Arc::clone(self);
        let started = std::thread::Builder::new()
            .name(format!("stream-stall-{}", self.id))
            .spawn(move || {
                std::thread::sleep(grace);
                if lock(&session.turn).is_open(turn)
                    && session.handshake_open()
                    && !session.output_ended()
                {
                    tracing::warn!(session = %session.id.0, "the agent never answered its handshake; ending it for the interrupt");
                    let _ = session.kill();
                }
            });
        if let Err(err) = started {
            tracing::warn!(session = %self.id.0, %err, "the stalled-interrupt watch did not start");
        }
    }

    /// Write the backend's startup request, when its protocol has one.
    fn write_initialize(&self, request_id: &str) -> io::Result<()> {
        match self.backend.encode_initialize(request_id) {
            Some(line) => self.write_line(&line),
            None => Ok(()),
        }
    }

    /// Write one whole line to the CLI's stdin, under its mutex.
    fn write_line(&self, line: &str) -> io::Result<()> {
        write_whole(&mut lock(&self.stdin), line)
    }

    /// Ask the CLI to answer later turns with `choice` (#943 R7, FR-015): write one `set_model`
    /// control request now, and hand back its id and the receiver of its answer, for
    /// [`Self::model_answer`]. The answer also becomes a `ModelChanged` note in the events when it
    /// accepts. A write that fails leaves nothing waiting.
    pub fn ask_model(
        &self,
        choice: &ModelChoice,
    ) -> Result<(String, oneshot::Receiver<ControlOutcome>), ControlFailed> {
        let request_id = next_request_id();
        let line = self
            .backend
            .encode_set_model(&request_id, choice)
            .ok_or(ControlFailed::Unsupported)?;
        let answer = self
            .control
            .wait_for(&request_id)
            .ok_or(ControlFailed::Stopped)?;
        self.note_model_ask(&request_id, choice, false);
        if let Err(err) = self.write_line(&line) {
            self.forget_model_ask(&request_id);
            return Err(ControlFailed::Unsent(err));
        }
        Ok((request_id, answer))
    }

    /// The CLI's answer to [`Self::ask_model`]'s request `request_id`, waited for up to
    /// [`CONTROL_ANSWER_BOUND`]: `Ok` when it accepted, else its reason (FR-016).
    pub async fn model_answer(
        &self,
        request_id: &str,
        answer: oneshot::Receiver<ControlOutcome>,
    ) -> Result<(), String> {
        match control_answer(answer).await {
            Ok(()) => Ok(()),
            Err(Ok(refused)) => Err(refused),
            Err(Err(failed)) => {
                self.forget_model_ask(request_id);
                Err(model_change_failed(&failed))
            }
        }
    }

    /// Ask the CLI to answer later turns with effort `level` (`None`: its own default) for the
    /// user's `choice` (#1554 R1, R5, FR-004, FR-006): write one `apply_flag_settings` control
    /// request now, and hand back its id and the receiver of its answer, for
    /// [`Self::effort_answer`]. Its `success` also becomes an `EffortChanged` note naming `choice`.
    /// A model or an effort deferred past the turn just ended and not written yet goes first, as
    /// before a user message: this pick is the later one, so the CLI ends on it. A write that
    /// fails leaves nothing waiting.
    pub fn ask_effort(
        &self,
        choice: &EffortChoice,
        level: Option<&EffortLevel>,
    ) -> Result<(String, oneshot::Receiver<ControlOutcome>), ControlFailed> {
        let request_id = next_request_id();
        let line = self
            .backend
            .encode_apply_effort(&request_id, level)
            .ok_or(ControlFailed::Unsupported)?;
        let answer = self
            .control
            .wait_for(&request_id)
            .ok_or(ControlFailed::Stopped)?;
        let mut stdin = lock(&self.stdin);
        self.write_deferred(&mut stdin);
        self.note_effort_ask(&request_id, Some(choice.clone()), level.cloned(), false);
        if let Err(err) = write_whole(&mut stdin, &line) {
            self.forget_effort_ask(&request_id);
            return Err(ControlFailed::Unsent(err));
        }
        Ok((request_id, answer))
    }

    /// The CLI's answer to [`Self::ask_effort`]'s request `request_id`, waited for up to
    /// [`CONTROL_ANSWER_BOUND`]: `Ok` when it accepted, else its reason (FR-005).
    pub async fn effort_answer(
        &self,
        request_id: &str,
        answer: oneshot::Receiver<ControlOutcome>,
    ) -> Result<(), String> {
        match control_answer(answer).await {
            Ok(()) => Ok(()),
            Err(Ok(refused)) => Err(refused),
            Err(Err(failed)) => {
                self.forget_effort_ask(request_id);
                Err(effort_change_failed(&failed))
            }
        }
    }

    fn forget_effort_ask(&self, request_id: &str) {
        self.control.forget(request_id);
        if let Some(ask) = lock(&self.effort_asks).remove(request_id) {
            ask.undo(&self.effort_sent);
        }
    }

    /// Note request `request_id`, asking for `level`, as waiting for its answer, and `level` as
    /// the one the CLI was last asked for.
    fn note_effort_ask(
        &self,
        request_id: &str,
        choice: Option<EffortChoice>,
        level: Option<EffortLevel>,
        deferred: bool,
    ) {
        let before = std::mem::replace(&mut *lock(&self.effort_sent), level.clone());
        lock(&self.effort_asks).insert(
            request_id.to_owned(),
            EffortAsk {
                choice,
                deferred,
                level,
                before,
            },
        );
    }

    /// Ask the CLI for effort `level` for the user's `choice` once the turn in progress is over
    /// (#1554 R1, FR-004): after the deferred model, before the next user message or at the turn's
    /// `result` ([`Self::flush_deferred`]). Replaces a change deferred before and not written yet;
    /// whether that was a user's pick, which the CLI then never saw.
    pub fn defer_effort(&self, choice: &EffortChoice, level: Option<&EffortLevel>) -> bool {
        self.effort_pick_sent.store(false, Ordering::SeqCst);
        lock(&self.deferred_effort)
            .replace(PendingEffort {
                choice: Some(choice.clone()),
                level: level.cloned(),
            })
            .is_some_and(|replaced| replaced.choice.is_some())
    }

    /// Whether the latest user's effort pick deferred past a turn was written to the CLI (#1554
    /// FR-005): not while it waits for the turn's end, nor when its write failed.
    pub fn effort_pick_written(&self) -> bool {
        let pending = lock(&self.deferred_effort)
            .as_ref()
            .is_some_and(|pending| pending.choice.is_some());
        !pending && self.effort_pick_sent.load(Ordering::SeqCst)
    }

    /// Make `level` the effort the CLI is asked for once no turn is open, with no note (#1554 R4:
    /// the level the choice gives for a new model): a change still deferred takes it in place of
    /// its own; otherwise one is deferred, unless `level` is what the CLI was last asked for.
    pub fn defer_effort_level(&self, level: Option<EffortLevel>) {
        let mut deferred = lock(&self.deferred_effort);
        match deferred.as_mut() {
            Some(pending) => pending.level = level,
            None if *lock(&self.effort_sent) != level => {
                *deferred = Some(PendingEffort {
                    choice: None,
                    level,
                });
            }
            None => {}
        }
    }

    /// [`Self::defer_effort_level`], then written at once when no turn is open (#1554 R4).
    pub fn reapply_effort(&self, level: Option<EffortLevel>) {
        self.defer_effort_level(level);
        self.flush_deferred();
    }

    /// The model the CLI runs: the one it was launched with, or the last it accepted (#1554 R4).
    pub fn cli_model(&self) -> ModelChoice {
        lock(&self.cli_model).clone()
    }

    /// Ask the CLI for `choice` once the turn in progress is over (#943 FR-015): before the next
    /// user message, or at the turn's `result` ([`Self::flush_deferred`]). Replaces a choice
    /// deferred before and not written yet.
    pub fn defer_model(&self, choice: ModelChoice) {
        *lock(&self.deferred_model) = Some(choice);
    }

    /// Write the deferred model choice, then the deferred effort, if any, when no turn is open
    /// (#943 FR-015, #1554 R1): the input driver's step after a turn's `result`. A turn opened
    /// meanwhile writes them before its message.
    pub fn flush_deferred(&self) {
        let mut stdin = lock(&self.stdin);
        if lock(&self.turn).is_idle() {
            self.write_deferred(&mut stdin);
        }
    }

    /// Write the deferred model, then the deferred effort, on `stdin`, whose mutex the caller holds.
    fn write_deferred(&self, stdin: &mut Option<ChildStdin>) {
        self.write_deferred_model(stdin);
        self.write_deferred_effort(stdin);
    }

    /// Write the deferred effort as an `apply_flag_settings` request on `stdin`, whose mutex the
    /// caller holds; its answer is an `EffortChanged` or `EffortRefused` note (none for a re-apply).
    /// A failed write is logged: the choice stays saved for the next launch.
    fn write_deferred_effort(&self, stdin: &mut Option<ChildStdin>) {
        let Some(PendingEffort { choice, level }) = lock(&self.deferred_effort).take() else {
            return;
        };
        let request_id = next_request_id();
        // A CLI with no effort setter is sent nothing (its choice applies to the next launch).
        let Some(line) = self
            .backend
            .encode_apply_effort(&request_id, level.as_ref())
        else {
            return;
        };
        let pick = choice.is_some();
        if pick {
            self.effort_pick_sent.store(true, Ordering::SeqCst);
        }
        self.note_effort_ask(&request_id, choice, level, true);
        if let Err(err) = write_whole(stdin, &line) {
            if pick {
                self.effort_pick_sent.store(false, Ordering::SeqCst);
            }
            self.forget_effort_ask(&request_id);
            tracing::warn!(session = %self.id.0, %err, "the deferred effort change could not be written");
        }
    }

    /// Write the deferred choice as a `set_model` request on `stdin`, whose mutex the caller holds;
    /// its answer is a `ModelChanged` or `ModelRefused` note. A failed write is logged: the choice
    /// stays persisted for the next launch.
    fn write_deferred_model(&self, stdin: &mut Option<ChildStdin>) {
        let Some(choice) = lock(&self.deferred_model).take() else {
            return;
        };
        let request_id = next_request_id();
        // A CLI with no model setter, or none advertised, is sent nothing (the next launch applies it).
        let Some(line) = self.backend.encode_set_model(&request_id, &choice) else {
            return;
        };
        self.note_model_ask(&request_id, &choice, true);
        if let Err(err) = write_whole(stdin, &line) {
            self.forget_model_ask(&request_id);
            tracing::warn!(session = %self.id.0, %err, "the deferred model change could not be written");
        }
    }

    fn note_model_ask(&self, request_id: &str, choice: &ModelChoice, deferred: bool) {
        lock(&self.model_asks).insert(
            request_id.to_owned(),
            ModelAsk {
                choice: choice.clone(),
                deferred,
            },
        );
    }

    fn forget_model_ask(&self, request_id: &str) {
        self.control.forget(request_id);
        lock(&self.model_asks).remove(request_id);
    }

    /// Ask the CLI to switch to `mode` with a `set_permission_mode` control request, and wait for
    /// its answer up to [`CONTROL_ANSWER_BOUND`] (#942 R6, FR-017). A request already pending is
    /// not touched. The write may block briefly on the pipe, as a user message's does.
    pub async fn set_permission_mode(&self, mode: PermissionMode) -> Result<(), ModeChangeFailed> {
        let request_id = next_request_id();
        if let Some(why) = self.backend.mode_refusal(mode) {
            return Err(ModeChangeFailed::Refused(why));
        }
        // A CLI with no mode to switch (or none advertised): the mode is Micold's alone.
        let Some(line) = self.backend.encode_set_mode(&request_id, mode) else {
            return Ok(());
        };
        match self.send_control(&request_id, &line).await? {
            ControlOutcome::Success(_) => Ok(()),
            ControlOutcome::Error { message, .. } => Err(ModeChangeFailed::Refused(message)),
        }
    }

    /// Write `line`, a control request for `request_id`, to the CLI's stdin and wait up to
    /// [`CONTROL_ANSWER_BOUND`] for its answer (#942 R6, #943 I-4). A request already pending is
    /// not touched. The write may block briefly on the pipe, as a user message's does.
    pub async fn send_control(
        &self,
        request_id: &str,
        line: &str,
    ) -> Result<ControlOutcome, ControlFailed> {
        let answer = self
            .control
            .wait_for(request_id)
            .ok_or(ControlFailed::Stopped)?;
        if let Err(err) = self.write_line(line) {
            self.control.forget(request_id);
            return Err(ControlFailed::Unsent(err));
        }
        match tokio::time::timeout(CONTROL_ANSWER_BOUND, answer).await {
            Ok(Ok(outcome)) => Ok(outcome),
            Ok(Err(_)) => Err(ControlFailed::Stopped),
            Err(_) => {
                self.control.forget(request_id);
                Err(ControlFailed::NoAnswer)
            }
        }
    }

    /// End the session: kill its process tree, close its stdin, wait up to `wait` for both readers'
    /// end-of-file — so every line the CLI wrote has become an event — and join them. A second call
    /// does nothing; [`Drop`] calls it.
    pub fn teardown(&self, wait: Duration) {
        if self.torn_down.swap(true, Ordering::AcqRel) {
            return;
        }
        let _ = self.kill();
        drop(self.stdin.lock().ok().and_then(|mut stdin| stdin.take()));
        let deadline = std::time::Instant::now() + wait;
        while !self.output_ended() {
            if std::time::Instant::now() >= deadline {
                tracing::warn!(
                    session = %self.id.0,
                    ?wait,
                    "the structured session's output did not end after the stop; keeping what was read"
                );
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let readers = self
            .readers
            .lock()
            .map(|mut readers| std::mem::take(&mut *readers))
            .unwrap_or_default();
        for reader in readers {
            let _ = reader.join();
        }
    }
}

impl Drop for StructuredSession {
    fn drop(&mut self) {
        self.teardown(crate::sessions::supervisor::TEARDOWN_WAIT);
    }
}

/// Write one whole line to `stdin`, whose mutex the caller holds; a closed one is a broken pipe.
fn write_whole(stdin: &mut Option<ChildStdin>, line: &str) -> io::Result<()> {
    match stdin.as_mut() {
        Some(stdin) => stdin
            .write_all(line.as_bytes())
            .and_then(|()| stdin.flush()),
        None => Err(io::Error::from(io::ErrorKind::BrokenPipe)),
    }
}

/// Run `read` on a thread named `name`, counting it done in `done` when it returns.
fn spawn_reader(
    name: String,
    done: Arc<ReadersDone>,
    read: impl FnOnce() + Send + 'static,
) -> io::Result<JoinHandle<()>> {
    std::thread::Builder::new().name(name).spawn(move || {
        // Counted on unwind too, so a panicking reader does not hold every teardown to its wait.
        let _done = CountsDone(done);
        read();
    })
}

/// Counts its reader done when dropped.
struct CountsDone(Arc<ReadersDone>);

impl Drop for CountsDone {
    fn drop(&mut self) {
        self.0.one_done();
    }
}

/// A mutex's guard, poison or not: the guarded state stays sound across a panic.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// What [`read_events`] reports while it reads.
enum Read {
    TurnClosed {
        turn: Option<TurnId>,
        by: ClosedBy,
        interrupted: bool,
        closing_text: Option<String>,
    },
    /// A message sent now ended its way; `None`: the CLI reports what it receives (#3218).
    HandOver {
        ended: Option<Handed>,
        turn_changed: bool,
    },
}

/// Put the note of a message sent now, when the agent has it, in the history here.
fn note_hand_over(emit: &mut Emit, ended: HandOverEnd) -> Handed {
    match ended {
        HandOverEnd::Received(entry, note) => {
            emit.emit(*note);
            Handed::Received(entry)
        }
        HandOverEnd::Returned(entry) => Handed::Returned(entry),
    }
}

/// Read `stdout` to its end, one event per line in order, the trailing partial line last (R4,
/// FR-014), each followed by `turn` (R7) under `emit`'s lock, so a message written meanwhile is
/// noted after the event that ended the turn before it (#941 R3). No line, however unreadable,
/// stops the reading. A message sent now is noted where the agent got it: at its receipt, or before
/// the first event of its answer, and reported (#3218). Each `result` is reported after its event,
/// with the turn it ended; none for a turn that the CLI began itself, as when a background command
/// ended (#2995). At
/// the end, a turn still in progress ends with its note, the last event of this process, and the
/// end is reported with the turn it cut off. An idle exit the daemon did not ask for
/// (`stop_asked`) returns its note instead, for the caller to emit after the process end.
#[allow(clippy::too_many_arguments)]
fn read_events(
    stdout: impl io::Read,
    backend: &dyn StructuredBackend,
    turn: &Mutex<TurnState>,
    emit: &Mutex<Emit>,
    stop_asked: &AtomicBool,
    reply: impl FnMut(&str),
    on_ask: impl FnMut(PermissionAsk),
    mut on_read: impl FnMut(Read),
) -> Option<StructuredEvent> {
    read_lines(stdout, backend, reply, on_ask, |line| {
        let event = match line {
            FromCli::Event(event) => *event,
            FromCli::Receipt(receipt) => {
                let mut emit = lock(emit);
                // The turn's lock is released before the note goes on, which takes the history's.
                let ReceiptSeen {
                    first,
                    ended,
                    turn_changed,
                } = lock(turn).on_receipt(&receipt);
                let handed = ended.map(|ended| note_hand_over(&mut emit, ended));
                drop(emit);
                if first || handed.is_some() {
                    on_read(Read::HandOver {
                        ended: handed,
                        turn_changed,
                    });
                }
                return;
            }
        };
        let (result, closing_text) = match &event {
            StructuredEvent::Result {
                is_error, result, ..
            } => (true, result.clone().filter(|_| !is_error)),
            _ => (false, None),
        };
        let (handed, ended) = {
            let mut emit = lock(emit);
            // The turn's lock is released before the event goes on, which takes the history's.
            let (handed, ended) = {
                let mut turn = lock(turn);
                (turn.before_event(&event), turn.on_event(&event))
            };
            let handed = handed.map(|ended| note_hand_over(&mut emit, ended));
            emit.emit(event);
            (handed, ended)
        };
        if handed.is_some() {
            on_read(Read::HandOver {
                ended: handed,
                turn_changed: false,
            });
        }
        if result {
            let interrupted = ended.is_some_and(|ended| ended.interrupted);
            on_read(Read::TurnClosed {
                turn: ended.map(|ended| ended.turn),
                by: ClosedBy::Result,
                interrupted,
                closing_text: closing_text.filter(|_| !interrupted),
            });
        }
    });
    let (cut_off, idle_note) = {
        let mut emit = lock(emit);
        let (cut_off, note) = {
            let mut turn = lock(turn);
            let cut_off = match turn.now() {
                Turn::InTurn {
                    turn, interrupt, ..
                } => Some((turn, interrupt != InterruptAsk::None)),
                Turn::Idle => None,
            };
            (cut_off, turn.on_exit(stop_asked.load(Ordering::Acquire)))
        };
        // Passed on as it is: the note of a message whose write is still going on waits for that
        // write's own outcome. An idle exit's note goes back to the caller, to follow the process end.
        let idle_note = match (cut_off, note) {
            (Some(_), Some(note)) => {
                (emit.on_event)(note);
                None
            }
            (_, note) => note,
        };
        (cut_off, idle_note)
    };
    on_read(Read::TurnClosed {
        turn: cut_off.map(|(turn, _)| turn),
        by: ClosedBy::Exit,
        interrupted: cut_off.is_some_and(|(_, interrupted)| interrupted),
        closing_text: None,
    });
    idle_note
}

/// What one line of the CLI's stdout is to the daemon.
enum FromCli {
    Event(Box<StructuredEvent>),
    Receipt(Receipt),
}

/// Write `line`, a reply to the agent's own request (a held prompt, a permission answer), to the
/// CLI's stdin. A lost reply leaves the agent waiting: say so rather than stall the turn
/// unexplained.
fn write_reply(id: SessionId, stdin: &Mutex<Option<ChildStdin>>, emit: &Mutex<Emit>, line: &str) {
    if let Err(err) = write_whole(&mut lock(stdin), line) {
        tracing::warn!(session = %id.0, %err, "a reply to the agent could not be written");
        lock(emit).emit(StructuredEvent::Notice {
            kind: NoticeKind::Info,
            text: format!("A reply to the agent could not be sent: {err}"),
        });
    }
}

/// Read `stdout` to its end, each line's events and receipt in order, the trailing partial line last.
fn read_lines(
    mut stdout: impl io::Read,
    backend: &dyn StructuredBackend,
    mut reply: impl FnMut(&str),
    mut on_ask: impl FnMut(PermissionAsk),
    mut on_line: impl FnMut(FromCli),
) {
    let mut one = |line: &str| {
        let outcome = backend.on_line(line);
        for write in &outcome.writes {
            reply(write);
        }
        for ask in outcome.asks {
            on_ask(ask);
        }
        if let Some(receipt) = outcome.receipt {
            on_line(FromCli::Receipt(receipt));
        }
        for event in outcome.events {
            on_line(FromCli::Event(Box::new(event)));
        }
    };
    let mut splitter = LineSplitter::default();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match stdout.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                for line in splitter.push(&buf[..n]) {
                    one(&line);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    if let Some(line) = splitter.finish() {
        one(&line);
    }
}

/// Log each line the CLI writes to stderr with its session, never as an event (FR-010), and keep
/// the last non-blank one for the exit's account (#2205).
fn log_stderr(id: SessionId, stderr: impl io::Read, last: &Mutex<Option<String>>) {
    for line in io::BufReader::new(stderr).lines() {
        let Ok(line) = line else { break };
        tracing::warn!(session = %id.0, "claude stderr: {line}");
        let said = line.trim();
        if !said.is_empty() {
            *last
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(said.to_owned());
        }
    }
}

/// The most of the CLI's last stderr line a crash's account carries.
const CLI_WORDS_MAX: usize = 300;

/// `outcome` with the CLI's last stderr line added to a crash's account, so a give-up names why the
/// CLI exited (`--dangerously-skip-permissions cannot be used with root/sudo privileges`), not
/// only its status (#2205). A clean exit, or a crash with nothing said, is unchanged.
fn with_cli_words(outcome: ExitOutcome, said: Option<&str>) -> ExitOutcome {
    match (outcome, said) {
        (ExitOutcome::Crashed { how }, Some(said)) => {
            let mut said = said.trim_end_matches('.').to_owned();
            if said.len() > CLI_WORDS_MAX {
                let mut end = CLI_WORDS_MAX;
                while !said.is_char_boundary(end) {
                    end -= 1;
                }
                said.truncate(end);
                said.push('…');
            }
            ExitOutcome::Crashed {
                how: format!("{how}; the CLI said: {said}"),
            }
        }
        (outcome, _) => outcome,
    }
}

/// The most one `StructuredEvents` message's encoding may take (contracts/wire.md, R6): half the
/// frame limit, so a message never comes near it.
pub const MESSAGE_LIMIT: usize = micold_core::platform::protocol::envelope::MAX_FRAME_LENGTH / 2;

/// Room left in each message for everything but its events: the variant and field names, the
/// session id, `omitted`, `live` and the brackets take about 120 bytes of JSON.
const MESSAGE_OVERHEAD: usize = 256;

/// The JSON length of `event`, as the wire encodes control messages, counted without a buffer.
fn encoded_len(event: &SequencedEvent) -> usize {
    struct Count(usize);
    impl Write for Count {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0 += buf.len();
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut count = Count(0);
    // Serializing an event cannot fail: every field is a string, number, bool or JSON value.
    let _ = serde_json::to_writer(&mut count, event);
    count.0
}

/// `event` as `session`'s viewers are sent it, with its encoded length plus the comma that
/// separates it from the next: itself, or, when it alone would not fit in a message, an
/// `OversizedOnWire` stand-in under its `seq`, logged (R6, FR-014). The history keeps it whole.
fn on_wire_sized(session: SessionId, event: SequencedEvent) -> (SequencedEvent, usize) {
    let bytes = encoded_len(&event) + 1;
    if bytes <= MESSAGE_LIMIT - MESSAGE_OVERHEAD {
        return (event, bytes);
    }
    tracing::warn!(
        session = %session.0,
        seq = event.seq,
        bytes,
        "a structured event too large for one message is sent as OversizedOnWire"
    );
    let stand_in = SequencedEvent {
        seq: event.seq,
        event: StructuredEvent::OversizedOnWire {
            original_bytes: bytes as u64 - 1,
        },
    };
    let bytes = encoded_len(&stand_in) + 1;
    (stand_in, bytes)
}

/// A live event of `session` as its viewers are sent it: see [`on_wire_sized`].
pub fn on_wire(session: SessionId, event: SequencedEvent) -> SequencedEvent {
    on_wire_sized(session, event).0
}

/// `session`'s history cut into the events of consecutive messages, each under
/// [`MESSAGE_LIMIT`], in order; a stand-in for an oversized event in a message of its own (R6).
/// An empty history is one empty message, so a viewer is always sent where its log starts. `ReadStructuredEvents` relies
/// on this: a session with no history is still answered with one (empty) message.
pub fn history_messages(
    session: SessionId,
    history: Vec<SequencedEvent>,
) -> Vec<Vec<SequencedEvent>> {
    let mut messages = Vec::new();
    let mut current = Vec::new();
    let mut size = 0;
    for event in history {
        let (event, bytes) = on_wire_sized(session, event);
        // Only the daemon makes a stand-in: no CLI line parses to one.
        let oversized = matches!(event.event, StructuredEvent::OversizedOnWire { .. });
        if !current.is_empty() && (oversized || size + bytes > MESSAGE_LIMIT - MESSAGE_OVERHEAD) {
            messages.push(std::mem::take(&mut current));
            size = 0;
        }
        current.push(event);
        size += bytes;
        if oversized {
            messages.push(std::mem::take(&mut current));
            size = 0;
        }
    }
    if !current.is_empty() || messages.is_empty() {
        messages.push(current);
    }
    messages
}

#[cfg(test)]
mod tests {
    use super::*;
    use micold_core::sessions::structured::parse_line;

    /// #2205: a crash's account names what the CLI last said on stderr, cut to a bound; a clean
    /// exit, or a crash with nothing said, is unchanged.
    #[test]
    fn a_crash_carries_the_clis_last_stderr_line() {
        let crashed = || ExitOutcome::Crashed {
            how: "exit status 1".into(),
        };
        assert_eq!(
            with_cli_words(
                crashed(),
                Some("--dangerously-skip-permissions cannot be used with root/sudo privileges for security reasons.")
            ),
            ExitOutcome::Crashed {
                how: "exit status 1; the CLI said: --dangerously-skip-permissions cannot be used with root/sudo privileges for security reasons".into()
            }
        );
        assert_eq!(with_cli_words(crashed(), None), crashed());
        assert_eq!(
            with_cli_words(ExitOutcome::Clean, Some("bye")),
            ExitOutcome::Clean
        );
        let ExitOutcome::Crashed { how } = with_cli_words(crashed(), Some(&"é".repeat(400)))
        else {
            panic!("a crash stays a crash");
        };
        assert!(how.ends_with('…') && how.len() < 340, "{how}");
    }

    fn events_of(bytes: &[u8]) -> Vec<StructuredEvent> {
        let mut got = Vec::new();
        read_lines(
            bytes,
            &backend::ClaudeBackend,
            |_| {},
            |ask| panic!("no permission ask expected: {ask:?}"),
            |line| match line {
                FromCli::Event(event) => got.push(*event),
                FromCli::Receipt(receipt) => panic!("no receipt expected: {receipt:?}"),
            },
        );
        got
    }

    #[test]
    fn every_line_and_the_trailing_partial_one_become_events_in_order() {
        let got = events_of(b"not json\n\n{\"type\":\"res");
        let expected: Vec<StructuredEvent> = ["not json", "", "{\"type\":\"res"]
            .into_iter()
            .map(parse_line)
            .collect();
        assert_eq!(got, expected);
    }

    #[test]
    fn a_subscriber_gets_each_event_once_in_its_snapshot_or_live() {
        let stream = EventStream::default();
        stream.push(parse_line("one"));
        let (omitted, history, mut live) = stream.subscribe();
        stream.push(parse_line("two"));
        assert_eq!(omitted, 0);
        assert_eq!(history.iter().map(|e| e.seq).collect::<Vec<_>>(), vec![0]);
        assert_eq!(live.try_recv().map(|e| e.seq), Ok(1));
        assert!(live.try_recv().is_err(), "nothing twice");
    }
}
