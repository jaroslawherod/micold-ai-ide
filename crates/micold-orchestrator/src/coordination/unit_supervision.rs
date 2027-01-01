//! The orchestrator side of a unit's restart ladder (#2286 M9, M10): the per-unit ladder rows, the
//! `escalated`, `stuck` and `context_full` events, and the reset action.
//!
//! The decisions are `micold_core::coordination::unit_ladder`; this keeps the state and turns a
//! decision into an action. The daemon's `supervise_exit` stays the one crash counter that owns
//! `--resume`; the ladder adds the backoff before it and the unit-level breaker.
//!
//! Stub, until M5-M7 and M22 land: the rows live in memory (not on the unit row), the generation
//! is a counter here (no mailbox fencing), and nothing revokes a capability or credential.
//!
//! An exit the unit did not cause (a rollout, a template image patch rolling every instance,
//! #2819) is [`LadderCause::Rollout`]: it spends no attempt, so a rolled unit is not failed by it.
//! A failure keeps its cause in the `escalated` event.
//!
//! [`UnitSupervisor::observe`] also tells of a worker that a restart cut off in its turn, that ended
//! its turn with its item unfinished, or that stands at a prompt (#2995 FR-037, FR-038), each once it
//! lasted [`SETTLE_SECS`]. A turn that ended with a question in its text is told of at once, and in
//! place of the idle notice (#2901). The pointer of what it tells is parked in the outbox, which types it.

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::Mutex;

use micold_core::coordination::message::{
    MessageKind, MessageState, NewMessage, StoredMessage, RUNTIME_SENDER,
};
use micold_core::coordination::turn_lookup::{self, Effect, Observation, TurnLookup};
use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::coordination::wake::CoordinatorEvent;
use micold_core::coordination::worker_tuning::{WorkerFailure, CUT_OFF_SECS};
use micold_core::platform::protocol::messages::{
    ActivitySignal, CoordinatorCallError, SessionSummary, WireLifecycle,
};
use micold_core::sessions::structured::model::ModelChoice;

use super::messages::{asks, pointer_again, store_event_about, turn_end_unseen, MessageEnv};
use super::outbox::Outbox;
use super::worker_evidence::name_failure;
use micold_core::coordination::unit_ladder::{
    active_after, assess, check_reset, ladder_step, refuse_restart_while_alive, stable,
    ActivityReport, ActivityVerdict, Ladder, LadderCause, LadderStep, ResetFacts, BREAKER,
    STUCK_AFTER_SECS,
};
use micold_core::sessions::agent_run::AgentRunState;
use serde_json::json;

/// How long a worker stays cut off, idle or at a prompt, with nothing sent to it, before its
/// coordinator is told, in seconds.
const SETTLE_SECS: i64 = 30;

/// How long after its restart is due a cut-off turn is still taken for that restart's (#3157).
const STUCK_RESTART_SECS: i64 = 300;

/// What the event about a unit says of it beside what happened.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct About {
    /// `project / worktree`, as the coordinator reads it.
    pub reference: String,
    /// Its open item.
    pub task: Option<String>,
    /// Whether that item is in PLAN or IMPLEMENT and waits for nothing but its worker.
    pub needs_worker: bool,
    /// Whether it is in IMPLEMENT with no open pull request reported (#2900).
    pub awaits_report: bool,
    /// Which of its pull request reports were refused and stand, with the steps that miss (#3061 FR-013).
    pub refused: Option<String>,
    /// What its pod failed of, while only the message of the turn that this cut off tells it (#2996
    /// FR-005).
    pub failure: Option<WorkerFailure>,
    /// Whether the container of its own pod started again, so that the listener has an end of it to tell.
    pub started_again: bool,
    /// The newest end of that container that was looked at, in Unix seconds.
    pub last_end: Option<i64>,
}

impl About {
    /// Whether what cut off the turn of the session that is back since `began` is still to be read from
    /// the listener, which can be half a minute late. After [`CUT_OFF_SECS`] a failure has its own
    /// message.
    fn awaits_reason(&self, began: i64, now: i64) -> bool {
        let known = self.last_end.is_some_and(|end| end >= began - CUT_OFF_SECS);
        self.started_again && !known && now.saturating_sub(began) < CUT_OFF_SECS
    }
}

/// Where [`UnitSupervisor::observe`] looks a unit up, and leaves the pointers it makes.
pub struct Telling<'a> {
    /// Types the pointers.
    pub outbox: &'a Outbox,
    /// The unit's item; `None` when the board cannot be read. Asked only when there is something to
    /// tell.
    pub about: &'a dyn Fn(&StoredUnit) -> Option<About>,
    /// Starts the lookup of an unreported pull request for the turn end of this key and returns at
    /// once (#2900).
    pub look_up: &'a dyn Fn(&StoredUnit, &str),
    /// Notes that the session of a failed unit was seen without its process, or with a new one: once it
    /// is live it was started again (#2904).
    pub seen_down: &'a dyn Fn(&micold_core::coordination::unit::UnitId),
    /// Notes the [`SessionSummary::run`] of a unit's session; whether it was stored.
    pub ran: &'a dyn Fn(&micold_core::coordination::unit::UnitId, u32) -> bool,
}

/// What a coordinator is to do about `event_type`.
fn next_of(event_type: CoordinatorEvent) -> &'static str {
    match event_type {
        CoordinatorEvent::Stuck => {
            "read its last output with read_session_output, then send it on with send_session_input; it is \
             started again when it stays silent"
        }
        CoordinatorEvent::ContextFull => {
            "let it finish its step, then have it record what is done and left, and compact or go on \
             in a new session"
        }
        CoordinatorEvent::Escalated => {
            "it is not started again by itself: look at what it pushed, then close its unit with \
             close_unit or start its work again"
        }
        CoordinatorEvent::WorkerInterrupted => {
            "send it on with send_session_input: its last turn was cut off; list_queue shows whether \
             it still is"
        }
        CoordinatorEvent::WorkerIdle => {
            "read its last output, then answer it or send it on with send_session_input"
        }
        CoordinatorEvent::WorkerWaiting => {
            "read what it asks in its session and tell the user, who answers it there"
        }
        CoordinatorEvent::WorkerQuestion => {
            "answer it with send_session_input: there is no open question for answer_question; when \
             the decision is the user's, ask the user first"
        }
        _ => "nothing",
    }
}

/// The question with which a unit's last turn ended (#2901).
struct Asked {
    /// The key of that turn end, under which it is told.
    key: String,
    /// When it was seen first: the clock of a daemon may be ahead.
    seen_at: i64,
    /// `None` until the messages and the board could be read.
    result: Option<AskedResult>,
}

#[derive(Clone, Copy)]
enum AskedResult {
    Told,
    /// Seen to in another way: the idle notice comes as for any turn end.
    PassedOver,
}

/// The event of the question under `key`. The question itself is not in it: an action is logged.
fn question_event(key: String) -> UnitEvent {
    UnitEvent {
        event_type: CoordinatorEvent::WorkerQuestion,
        request_id: key,
        subject: "a worker ended its turn with a question".to_owned(),
        body:
            "the worker asked in its text and not with ask_coordinator, and does nothing until it \
               is answered; question is what it wrote"
                .to_owned(),
    }
}

/// A state of a worker that its coordinator is told of when it lasts.
struct Spell {
    event_type: CoordinatorEvent,
    /// When it began, Unix seconds: with the unit and the kind, what it is told under.
    began: i64,
}

impl Spell {
    /// The spell of the running session `summary`. One cut off is not told as idle too.
    fn of(summary: &SessionSummary) -> Option<Self> {
        let of = |event_type, began| Self { event_type, began };
        if let Some(at) = summary.interrupted_at {
            return Some(of(CoordinatorEvent::WorkerInterrupted, at));
        }
        // A daemon that does not say since when is not told of.
        let since = summary.state_since?;
        if summary.paused_on_user {
            return Some(of(CoordinatorEvent::WorkerWaiting, since));
        }
        let idle = summary.activity == ActivitySignal::AwaitingInput && !runs_an_agent(summary);
        idle.then(|| of(CoordinatorEvent::WorkerIdle, since))
    }

    fn event(&self, unit: &str) -> UnitEvent {
        let (kind, subject, cause) = match self.event_type {
            CoordinatorEvent::WorkerInterrupted => (
                "interrupted",
                "a worker was cut off in its turn",
                "a restart ended its turn: it is back with its conversation, and does nothing",
            ),
            CoordinatorEvent::WorkerWaiting => (
                "waiting",
                "a worker waits for the user",
                "it stands at a permission prompt or a question for the user",
            ),
            _ => (
                "idle",
                "a worker ended its turn with its task unfinished",
                "it does nothing, and has no question open",
            ),
        };
        UnitEvent {
            event_type: self.event_type,
            request_id: format!("{unit}:{kind}:{}", self.began),
            subject: subject.to_owned(),
            body: cause.to_owned(),
        }
    }
}

/// Whether the session of `summary` is in a turn that no user holds up.
fn works(summary: &SessionSummary) -> bool {
    summary.lifecycle == WireLifecycle::Running
        && !summary.paused_on_user
        && (summary.activity == ActivitySignal::Working || runs_an_agent(summary))
}

fn runs_an_agent(summary: &SessionSummary) -> bool {
    let running = |state| matches!(state, AgentRunState::Running);
    summary.agents.iter().any(|run| running(run.state))
}

/// A runtime event for the coordinator's inbox, to store with `messages::store_event`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitEvent {
    /// `escalated`, `stuck`, `context_full`, `compacted`, or the event of a spell.
    pub event_type: CoordinatorEvent,
    /// The transition key, so a replay stores nothing twice.
    pub request_id: String,
    /// One line.
    pub subject: String,
    /// The cause.
    pub body: String,
}

/// The context window, in tokens, of the model a session runs: the CLI's default 200k, or 1M for a
/// `[1m]` model id. Unknown models get the default.
fn context_window_of(model: Option<&str>) -> u64 {
    match model {
        Some(m) if m.contains("[1m]") => 1_000_000,
        _ => 200_000,
    }
}

/// The `context_full` detail: the tokens against the window, saying so when the context truly
/// exceeds it.
fn context_full_body(tokens: u64, window: u64) -> String {
    if tokens > window {
        format!("{tokens} of {window} tokens (over the window)")
    } else {
        format!("{tokens} of {window} tokens")
    }
}

/// What to do after an exit or a report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitAction {
    /// Nothing.
    None,
    /// Resume the same conversation, same attempt, no sooner than `at` (unix seconds).
    Resume {
        /// When the resume may run.
        at: i64,
    },
    /// The breaker opened: mark the unit `failed` and store this one event.
    Fail(UnitEvent),
    /// Store this event only.
    Emit(UnitEvent),
    /// Count a failure for a second silent window: kill, then resume at `at`.
    KillAndResume {
        /// When the resume may run.
        at: i64,
    },
}

#[derive(Default)]
struct Row {
    ladder: Ladder,
    stuck_sent_at: Option<i64>,
    /// The restart of it as stuck that no message has told of: between which times a turn that was
    /// cut off is that restart's, and for how long it was silent.
    stuck_restart: Option<(i64, i64, i64)>,
    context_full_sent: bool,
    /// The CLI's compactions already told to the coordinator (#2891).
    compactions_told: u32,
    generation: u64,
    /// Idle on purpose (waiting on CI): not laddered, not stuck.
    parked: bool,
    /// The process exited while parked; laddered on unpark.
    exited_while_parked: bool,
    /// Unix seconds of the last unpark; activity before it does not count as silence.
    unparked_at: Option<i64>,
    /// Unix seconds of its last activity, as last reported.
    active_at: Option<i64>,
    /// Unix seconds at which its session was last seen ended or starting again.
    ended_at: Option<i64>,
    /// Unix seconds when an agent run of it was last seen running.
    agent_ran_at: Option<i64>,
    /// The key of the spell last seen, and when it was seen first: the clock of a daemon may be ahead.
    spell_seen: Option<(String, i64)>,
    /// Whether its session was in a turn when it was last heard of.
    works: bool,
    /// The key of the spell last told, so that the store is asked once.
    spell_told: Option<String>,
    /// The lookup of an unreported pull request that was last started (#2900).
    lookup: Option<TurnLookup>,
    /// The question with which its last turn ended.
    asked: Option<Asked>,
}

/// The ladder rows of the units this orchestrator supervises.
pub struct UnitSupervisor {
    rows: Mutex<HashMap<String, Row>>,
    /// The run of each unit's session that is stored, so that each push does not write it again.
    runs: Mutex<HashMap<String, u32>>,
    breaker: u8,
    stuck_after: i64,
}

impl Default for UnitSupervisor {
    /// The silent window is [`STUCK_AFTER_SECS`], or `MICOLD_UNIT_STUCK_AFTER_SECS` seconds when
    /// that is set to a positive number (a test cluster's short window).
    fn default() -> Self {
        let window = std::env::var("MICOLD_UNIT_STUCK_AFTER_SECS")
            .ok()
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(STUCK_AFTER_SECS);
        Self::new(BREAKER, window)
    }
}

impl UnitSupervisor {
    /// A supervisor with `breaker` failures allowed and `stuck_after` seconds of silence.
    pub fn new(breaker: u8, stuck_after: i64) -> Self {
        Self {
            rows: Mutex::default(),
            runs: Mutex::default(),
            breaker,
            stuck_after,
        }
    }

    fn rows(&self) -> std::sync::MutexGuard<'_, HashMap<String, Row>> {
        self.rows.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The ladder of `unit` (a default one when it has none).
    pub fn ladder(&self, unit: &str) -> Ladder {
        self.rows().get(unit).map(|r| r.ladder).unwrap_or_default()
    }

    /// When the session of `unit` was last seen ended and when it was last active (#3230).
    pub(super) fn seen_of(&self, unit: &str) -> (Option<i64>, Option<i64>) {
        let rows = self.rows();
        let row = rows.get(unit);
        row.map_or((None, None), |r| (r.ended_at, r.active_at))
    }

    /// The unit's process ended for `cause` at `now`.
    pub fn on_exit(&self, unit: &str, cause: LadderCause, now: i64) -> UnitAction {
        let mut rows = self.rows();
        let row = rows.entry(unit.to_owned()).or_default();
        if row.parked {
            row.exited_while_parked |= cause.counts();
            return UnitAction::None;
        }
        let (next, step) = ladder_step(row.ladder, cause, now, self.breaker);
        row.ladder = next;
        row.stuck_sent_at = None;
        match step {
            LadderStep::Resume { at } => UnitAction::Resume { at },
            LadderStep::Ignore => UnitAction::None,
            LadderStep::Fail => UnitAction::Fail(escalated(unit, &next)),
        }
    }

    /// Park or unpark `unit` (see [`Self::park`], [`Self::unpark`]).
    pub fn set_parked(&self, unit: &str, parked: bool, now: i64) -> UnitAction {
        let pending = {
            let mut rows = self.rows();
            let row = rows.entry(unit.to_owned()).or_default();
            if row.parked == parked {
                return UnitAction::None;
            }
            row.parked = parked;
            row.stuck_sent_at = None;
            if parked {
                return UnitAction::None;
            }
            row.unparked_at = Some(now);
            std::mem::take(&mut row.exited_while_parked)
        };
        if pending {
            self.on_exit(unit, LadderCause::Exited, now)
        } else {
            UnitAction::None
        }
    }

    /// Park `unit`: an exit is recorded but not laddered, and stuck detection skips it.
    pub fn park(&self, unit: &str) {
        self.set_parked(unit, true, 0);
    }

    /// Unpark `unit` at `now`: the idle clock restarts, and an exit seen while parked is laddered
    /// now (the returned action).
    pub fn unpark(&self, unit: &str, now: i64) -> UnitAction {
        self.set_parked(unit, false, now)
    }

    /// The unit stayed up for the stability window: its counter clears.
    pub fn on_stable(&self, unit: &str) {
        if let Some(row) = self.rows().get_mut(unit) {
            row.ladder = stable(row.ladder);
        }
    }

    /// The daemon's report of a live unit, at `now`.
    pub fn on_report(&self, unit: &str, report: &ActivityReport, now: i64) -> UnitAction {
        let verdict = {
            let mut rows = self.rows();
            let row = rows.entry(unit.to_owned()).or_default();
            let mut report = *report;
            report.parked |= row.parked;
            report.last_activity_at = report
                .last_activity_at
                .max(row.unparked_at.unwrap_or(i64::MIN));
            row.active_at = row.active_at.max(Some(report.last_activity_at));
            if now.saturating_sub(report.last_activity_at) <= self.stuck_after {
                row.stuck_sent_at = None;
            }
            assess(&report, now, self.stuck_after, row.stuck_sent_at)
        };
        match verdict {
            ActivityVerdict::Healthy | ActivityVerdict::Parked => UnitAction::None,
            ActivityVerdict::Stuck => {
                self.rows()
                    .entry(unit.to_owned())
                    .or_default()
                    .stuck_sent_at = Some(now);
                UnitAction::Emit(UnitEvent {
                    event_type: CoordinatorEvent::Stuck,
                    request_id: stuck_id(unit, report.last_activity_at),
                    subject: format!("{unit} is stuck"),
                    body: format!(
                        "no output or tool event for {} s and no open question",
                        now.saturating_sub(report.last_activity_at)
                    ),
                })
            }
            ActivityVerdict::Restart => match self.on_exit(unit, LadderCause::Stuck, now) {
                UnitAction::Resume { at } => {
                    let silent = now.saturating_sub(report.last_activity_at);
                    self.rows()
                        .entry(unit.to_owned())
                        .or_default()
                        .stuck_restart = Some((now - SETTLE_SECS, at + STUCK_RESTART_SECS, silent));
                    UnitAction::KillAndResume { at }
                }
                other => other,
            },
            ActivityVerdict::ContextFull => {
                let mut rows = self.rows();
                let row = rows.entry(unit.to_owned()).or_default();
                if std::mem::replace(&mut row.context_full_sent, true) {
                    return UnitAction::None;
                }
                UnitAction::Emit(UnitEvent {
                    event_type: CoordinatorEvent::ContextFull,
                    // The compactions told so far are part of the id: a fill after a compaction is news,
                    // and an id already stored would drop it.
                    request_id: format!(
                        "{unit}:context_full:{}:{}",
                        row.generation, row.compactions_told
                    ),
                    subject: format!("{unit} context is nearly full"),
                    body: context_full_body(
                        report.context_tokens.unwrap_or(0),
                        report.context_window,
                    ),
                })
            }
        }
    }

    /// The session's compaction count rose (#2891): one `compacted` event per rise, and
    /// `context_full` is armed again, as the context is small now.
    fn note_run(
        &self,
        telling: &Telling<'_>,
        unit: &micold_core::coordination::unit::UnitId,
        run: u32,
    ) {
        let key = unit.to_string();
        let runs = || self.runs.lock().unwrap_or_else(|e| e.into_inner());
        if runs().get(&key) != Some(&run) && (telling.ran)(unit, run) {
            runs().insert(key, run);
        }
    }

    fn on_compactions(&self, unit: &str, count: u32) -> Option<UnitEvent> {
        let mut rows = self.rows();
        let row = rows.entry(unit.to_owned()).or_default();
        if count <= row.compactions_told {
            return None;
        }
        row.compactions_told = count;
        row.context_full_sent = false;
        Some(UnitEvent {
            event_type: CoordinatorEvent::Compacted,
            request_id: format!("{unit}:compacted:{}:{count}", row.generation),
            subject: format!("{unit} compacted its context and went on"),
            body: format!("the worker's CLI compacted its context ({count} so far this run)"),
        })
    }

    /// The live path (#2286 M9): one session summary the watch read from `daemon`. A summary of a
    /// session that is no `running` unit's is ignored. A restart the daemon began feeds the ladder
    /// an exit; a give-up fails the unit and sends its one `escalated`; a running session's last
    /// activity feeds the stuck rule. Returns the action taken for a test or a log.
    ///
    /// The daemon already owns the crash counter and the resume (and backoff), so a `Resume` is not
    /// acted on here, and `KillAndResume` has no kill channel to the daemon yet. `context_tokens`
    /// is the daemon's structured usage report, so a nearly full context raises `context_full`.
    ///
    /// What is told goes into the inbox of the unit's coordinator, and its pointer into
    /// `telling.outbox` (#2995 FR-038).
    pub fn observe(
        &self,
        env: &MessageEnv<'_>,
        telling: &Telling<'_>,
        daemon: &str,
        summary: &SessionSummary,
    ) -> UnitAction {
        let Ok(units) = env.units.units() else {
            return UnitAction::None;
        };
        let session = summary.id.0.to_string();
        // A start that no watch was open for shows as another run alone (#3266).
        if let Some(run) = summary.run.map(std::num::NonZeroU32::get) {
            let its = units
                .iter()
                .filter(|u| u.daemon == daemon && u.session_id.as_deref() == Some(&*session));
            for unit in its {
                self.note_run(telling, &unit.record.id, run);
            }
        }
        let Some(unit) = units.iter().find(|u| is_live_unit_of(u, daemon, &session)) else {
            if matches!(
                summary.lifecycle,
                WireLifecycle::Restarting { .. } | WireLifecycle::Failed { .. }
            ) {
                tracing::info!(
                    daemon,
                    session,
                    "unit supervision: a crashing session is no live unit's"
                );
            }
            // Its daemon tells each start of a session, which no look at the sessions need see.
            let failed = |u: &&StoredUnit| {
                u.record.state == UnitState::Failed
                    && u.daemon == daemon
                    && u.session_id.as_deref() == Some(&*session)
            };
            if summary.lifecycle != WireLifecycle::Running {
                let unseen = units.iter().filter(failed).find(|u| !u.parking.seen_down);
                if let Some(unit) = unseen {
                    (telling.seen_down)(&unit.record.id);
                }
            }
            return UnitAction::None;
        };
        let key = unit.record.id.to_string();
        if matches!(
            summary.lifecycle,
            WireLifecycle::Restarting { .. } | WireLifecycle::Failed { .. }
        ) {
            tracing::info!(unit = %key, session, lifecycle = ?summary.lifecycle, "unit supervision: observed");
        }
        self.rows().entry(key.clone()).or_default().works = works(summary);
        // The row is the truth: a boot starts with no unit parked here (#2814 FR-031).
        self.set_parked(&key, unit.is_parked(), env.now);
        if unit.is_parked() {
            return UnitAction::None;
        }
        if summary.lifecycle != WireLifecycle::Running {
            self.rows().entry(key.clone()).or_default().ended_at = Some(env.now);
        }
        let mut action = match &summary.lifecycle {
            WireLifecycle::Restarting { attempts } => self.catch_up(&key, *attempts, env.now),
            WireLifecycle::Failed { .. } => self.catch_up(&key, u8::MAX, env.now),
            WireLifecycle::Running => match summary.last_activity_at {
                Some(last_activity_at) => {
                    if let Some(event) = self.on_compactions(&key, summary.compactions) {
                        UnitAction::Emit(event)
                    } else {
                        let report = ActivityReport {
                            context_tokens: summary.context_tokens,
                            context_window: context_window_of(match &summary.model {
                                ModelChoice::Named(name) => Some(name.as_str()),
                                ModelChoice::Default => None,
                            }),
                            last_activity_at,
                            open_question: summary.paused_on_user
                                || summary.activity == ActivitySignal::AwaitingInput,
                            parked: false,
                        };
                        self.on_report(&key, &report, env.now)
                    }
                }
                None => UnitAction::None,
            },
            _ => UnitAction::None,
        };
        // A later report can name an earlier last activity than one the coordinator heard of, so the
        // id alone does not tell that it heard of this silence (#3230 FR-013).
        if let (UnitAction::Emit(e), Some(last)) = (&action, summary.last_activity_at) {
            if e.event_type == CoordinatorEvent::Stuck && told_silence(env, unit, last) {
                action = UnitAction::None;
            }
        }
        if let UnitAction::Fail(e) | UnitAction::Emit(e) = &action {
            // A unit that stays `running` in the store has no mark, so its event tells of it.
            let failed = matches!(action, UnitAction::Fail(_))
                && match env.units.set_state(&unit.record.id, UnitState::Failed) {
                    Ok(()) => true,
                    Err(error) => {
                        tracing::warn!(unit = %key, "a failed worker was not stored as failed: {error}");
                        false
                    }
                };
            let about = (telling.about)(unit);
            // The mark of its item tells of a failed worker that has one: `item_blocked`.
            if failed && about.as_ref().is_some_and(|a| a.task.is_some()) {
                return action;
            }
            let about = about.unwrap_or_else(|| About {
                reference: format!("{} / {}", unit.record.project, unit.record.worktree),
                ..About::default()
            });
            let _ = tell(env, telling.outbox, unit, e, &about, None);
            return action;
        }
        if action == UnitAction::None && summary.lifecycle == WireLifecycle::Running {
            if let Some(event) = self.spell(env, telling, unit, summary) {
                return UnitAction::Emit(event);
            }
        }
        action
    }

    /// Tells of the state that the running `unit` is in, when it lasted [`SETTLE_SECS`], nothing was
    /// sent to the worker in that time, and it was not told before. The board and the messages are read
    /// only then.
    fn spell(
        &self,
        env: &MessageEnv<'_>,
        telling: &Telling<'_>,
        unit: &StoredUnit,
        summary: &SessionSummary,
    ) -> Option<UnitEvent> {
        let key = unit.record.id.as_str();
        if runs_an_agent(summary) {
            let mut rows = self.rows();
            rows.entry(key.to_owned()).or_default().agent_ran_at = Some(env.now);
        }
        if let ControlFlow::Break(told) = self.question(env, telling, unit, summary) {
            return told;
        }
        let spell = Spell::of(summary)?;
        let (event, began) = {
            let mut rows = self.rows();
            let row = rows.entry(key.to_owned()).or_default();
            let event = spell.event(key);
            let seen = match &row.spell_seen {
                Some((id, at)) if *id == event.request_id => *at,
                _ => env.now,
            };
            row.spell_seen = Some((event.request_id.clone(), seen));
            let began = spell.began.min(seen);
            let since = [Some(began), row.agent_ran_at, row.unparked_at];
            let since = since.into_iter().flatten().max().unwrap_or(began);
            if env.now.saturating_sub(since) < SETTLE_SECS
                || row.spell_told.as_ref() == Some(&event.request_id)
            {
                return None;
            }
            (event, began)
        };
        let idle = event.event_type == CoordinatorEvent::WorkerIdle;
        let all = env.messages.list(unit.record.coordinator.as_str()).ok()?;
        if told_before(env, telling.outbox, &all, &event)? {
            self.spell_told(key, &event);
            return Some(event);
        }
        let session = unit.session_id.as_deref();
        let sent_now = all.iter().any(|(m, _)| {
            m.message.to_session.as_deref() == session
                && env.now.saturating_sub(m.created_at) < SETTLE_SECS
        });
        if sent_now || (idle && asks(&all, key)) {
            return None;
        }
        let about = (telling.about)(unit)?;
        if idle && !about.needs_worker {
            return None;
        }
        if event.event_type == CoordinatorEvent::WorkerInterrupted
            && about.awaits_reason(began, env.now)
        {
            return None;
        }
        if idle {
            let due = Observation::Due {
                key: &event.request_id,
                awaits_report: about.awaits_report,
            };
            match self.look_step(key, due, env.now) {
                Some(Effect::LookUp) => {
                    (telling.look_up)(unit, &event.request_id);
                    return None;
                }
                Some(Effect::Hold) => return None,
                _ => {}
            }
        }
        let mut event = event;
        if event.event_type == CoordinatorEvent::WorkerInterrupted {
            self.name_stuck_restart(key, began, &mut event);
        }
        tell(env, telling.outbox, unit, &event, &about, None).ok()?;
        self.spell_told(key, &event);
        Some(event)
    }

    /// Tells of the question with which the last turn of the running `unit` ended (#2901), on the first
    /// look at which the messages and the board can be read. `Break` stands in for the idle notice of
    /// that turn end and its lookup, with the event when this look told it.
    fn question(
        &self,
        env: &MessageEnv<'_>,
        telling: &Telling<'_>,
        unit: &StoredUnit,
        summary: &SessionSummary,
    ) -> ControlFlow<Option<UnitEvent>> {
        // The daemon keeps the question only while no later turn began: `Working` beside it is a
        // background agent's work (#3135).
        let at_rest = !summary.paused_on_user
            && summary.interrupted_at.is_none()
            && matches!(
                summary.activity,
                ActivitySignal::AwaitingInput | ActivitySignal::Working
            );
        let Some(question) = summary.closing_question.as_ref().filter(|_| at_rest) else {
            return ControlFlow::Continue(());
        };
        let id = unit.record.id.as_str();
        let key = format!("{id}:question:{}", question.ended_at);
        let (seen_at, unparked_at) = {
            let mut rows = self.rows();
            let row = rows.entry(id.to_owned()).or_default();
            match &row.asked {
                Some(asked) if asked.key == key => match asked.result {
                    Some(AskedResult::Told) => return ControlFlow::Break(None),
                    Some(AskedResult::PassedOver) => return ControlFlow::Continue(()),
                    None => {}
                },
                _ => {
                    row.asked = Some(Asked {
                        key: key.clone(),
                        seen_at: env.now,
                        result: None,
                    });
                    // A lookup for the turn end before counts no more.
                    row.spell_seen = None;
                }
            }
            (
                row.asked.as_ref().map_or(env.now, |a| a.seen_at),
                row.unparked_at,
            )
        };
        let event = question_event(key);
        // The daemon's clock may be ahead of this one.
        let end = question.ended_at.min(seen_at);
        let unparked = unparked_at.is_some_and(|at| at > end);
        let told = self.tell_question(env, telling, unit, &event, &question.text, (end, unparked));
        let Some(result) = told else {
            return ControlFlow::Break(None);
        };
        self.asked_result(id, result);
        match result {
            AskedResult::Told => ControlFlow::Break(Some(event)),
            AskedResult::PassedOver => ControlFlow::Continue(()),
        }
    }

    /// Stores the event of a question and parks its pointer; `None` when it has to be tried again.
    fn tell_question(
        &self,
        env: &MessageEnv<'_>,
        telling: &Telling<'_>,
        unit: &StoredUnit,
        event: &UnitEvent,
        text: &str,
        (end, unparked): (i64, bool),
    ) -> Option<AskedResult> {
        let all = env.messages.list(unit.record.coordinator.as_str()).ok()?;
        if told_before(env, telling.outbox, &all, event)? {
            return Some(AskedResult::Told);
        }
        let session = unit.session_id.as_deref();
        if unparked || !turn_end_unseen(&all, unit.record.id.as_str(), session, end) {
            return Some(AskedResult::PassedOver);
        }
        let about = (telling.about)(unit)?;
        tell(env, telling.outbox, unit, event, &about, Some(text)).ok()?;
        Some(AskedResult::Told)
    }

    fn asked_result(&self, unit: &str, result: AskedResult) {
        if let Some(asked) = self.rows().get_mut(unit).and_then(|r| r.asked.as_mut()) {
            asked.result = Some(result);
        }
    }

    /// Whether the end of `unit`'s pod now cuts off a turn, or cut off one that is still to be told.
    pub fn cuts_off_a_turn(&self, unit: &str) -> bool {
        self.rows().get(unit).is_some_and(|row| row.works) || self.is_cut_off_untold(unit)
    }

    /// Whether the turn of `unit` was cut off and its message is still to go out.
    pub fn is_cut_off_untold(&self, unit: &str) -> bool {
        let rows = self.rows();
        let Some(row) = rows.get(unit) else {
            return false;
        };
        let seen = row.spell_seen.as_ref().map(|(key, _)| key);
        let cut_off = seen.is_some_and(|key| key.starts_with(&format!("{unit}:interrupted:")));
        cut_off && seen != row.spell_told.as_ref()
    }

    fn look_step(&self, unit: &str, seen: Observation<'_>, now: i64) -> Option<Effect> {
        let mut rows = self.rows();
        let row = rows.entry(unit.to_owned()).or_default();
        let (lookup, effect) = turn_lookup::step(row.lookup.take(), seen, now);
        row.lookup = lookup;
        effect
    }

    /// Whether what the lookup of the turn end `key` found at `now` counts: it is in time, and
    /// `unit` still stands at that turn end (#2900 FR-011).
    pub fn lookup_found(&self, unit: &str, key: &str, now: i64) -> bool {
        let fit = self.rows().get(unit).is_some_and(|row| {
            !row.parked && !row.works && row.spell_seen.as_ref().is_some_and(|(k, _)| k == key)
        });
        self.look_step(unit, Observation::Found { key, fit }, now) == Some(Effect::Go)
    }

    /// The lookup of the turn end `key` is over: its notice waits no more.
    pub fn lookup_ended(&self, unit: &str, key: &str, now: i64) {
        self.look_step(unit, Observation::Ended { key }, now);
    }

    /// Says in `event`, of a turn of `unit` cut off, that the runtime's own restart did it (#3157).
    /// A named failure of its pod takes the place of this cause.
    fn name_stuck_restart(&self, unit: &str, cut_at: i64, event: &mut UnitEvent) {
        let rows = self.rows();
        let restart = rows.get(unit).and_then(|r| r.stuck_restart);
        let its = |(from, until, _): &(i64, i64, i64)| (*from..=*until).contains(&cut_at);
        if let Some((.., silent)) = restart.filter(its) {
            event.body = format!(
                "the runtime restarted its session as stuck ({silent} s with no output or tool \
                 event), which ended its turn: it is back with its conversation, and does nothing"
            );
        }
    }

    fn spell_told(&self, unit: &str, event: &UnitEvent) {
        let mut rows = self.rows();
        let row = rows.entry(unit.to_owned()).or_default();
        row.spell_told = Some(event.request_id.clone());
        if event.event_type == CoordinatorEvent::WorkerInterrupted {
            row.stuck_restart = None;
        }
    }

    /// Count the daemon's exits not yet on the ladder: `attempts` of them (all up to the breaker
    /// when `attempts` is `u8::MAX`, a give-up). The last action decides.
    fn catch_up(&self, key: &str, attempts: u8, now: i64) -> UnitAction {
        let mut action = UnitAction::None;
        while self.ladder(key).failures < attempts.min(self.breaker)
            && !matches!(action, UnitAction::Fail(_))
        {
            action = self.on_exit(key, LadderCause::Exited, now);
        }
        action
    }

    /// A request to restart `unit` while its process is up is refused (M23).
    pub fn restart_requested(&self, process_up: bool) -> Result<(), &'static str> {
        refuse_restart_while_alive(process_up)
    }

    /// Reset `unit`: the preconditions, then a new mailbox generation (returned; M22 will fence on
    /// it) and a cleared ladder. The caller re-injects the preamble and notifies the asker once.
    pub fn reset(&self, unit: &str, facts: &ResetFacts) -> Result<u64, &'static str> {
        check_reset(facts)?;
        let mut rows = self.rows();
        let row = rows.entry(unit.to_owned()).or_default();
        row.generation += 1;
        row.ladder = Ladder::default();
        row.stuck_sent_at = None;
        row.stuck_restart = None;
        row.context_full_sent = false;
        row.compactions_told = 0;
        Ok(row.generation)
    }
}

/// Whether `all` holds `event` already: told by an earlier process, with other words perhaps, or one
/// whose pointer could not be made. Its pointer is parked; `None` when that cannot be done now.
fn told_before(
    env: &MessageEnv<'_>,
    outbox: &Outbox,
    all: &[(StoredMessage, MessageState)],
    event: &UnitEvent,
) -> Option<bool> {
    let mut all = all.iter();
    let Some(earlier) = all.find(|(m, _)| is_event(&m.message, &event.request_id)) else {
        return Some(false);
    };
    outbox.park(env.now, pointer_again(env, earlier).ok()?);
    Some(true)
}

/// Stores `e` about `unit` and parks its pointer, if a line is due. `question`
/// is what the worker asked in its text.
fn tell(
    env: &MessageEnv<'_>,
    outbox: &Outbox,
    unit: &StoredUnit,
    e: &UnitEvent,
    about: &About,
    question: Option<&str>,
) -> Result<(), CoordinatorCallError> {
    let (coordinator, id) = (unit.record.coordinator.as_str(), unit.record.id.as_str());
    let mut body = json!({
        "task": about.task,
        "ref": about.reference,
        "cause": e.body,
        "next": next_of(e.event_type),
    });
    if let Some(question) = question {
        body["question"] = json!(question);
    }
    let refused = about.refused.as_ref().filter(|refused| !refused.is_empty());
    if let Some(refused) = refused.filter(|_| e.event_type == CoordinatorEvent::WorkerIdle) {
        body["refused"] = json!(refused);
        body["next"] = json!(format!(
            "{refused}. Its worker runs these steps and reports again: send it on with send_session_input; a \
             step that cannot pass is corrected in the project's flow files, and the work queued again"
        ));
    }
    let failure = about.failure.as_ref();
    if let Some(failure) = failure.filter(|_| e.event_type == CoordinatorEvent::WorkerInterrupted) {
        name_failure(&mut body, failure);
        // Tells this failure from a later one of its kind.
        body["at"] = json!(failure.at);
        body["cause"] = json!(format!(
            "its workspace {} and started again, which ended its turn: it is back with its \
             conversation, and does nothing",
            failure.words()
        ));
        let next = next_of(e.event_type);
        body["next"] = json!(format!("{next}; get_worker_diagnostics has more"));
    }
    let body = body.to_string();
    let (_, pointer) = store_event_about(
        env,
        coordinator,
        Some(id),
        &e.request_id,
        e.event_type,
        &e.subject,
        &body,
    )?;
    outbox.park(env.now, pointer);
    Ok(())
}

/// The request id of the `stuck` of `unit` whose silence began at `since`.
fn stuck_id(unit: &str, since: i64) -> String {
    format!("{unit}:stuck:{since}")
}

/// The unit of a `stuck` and when its silence began; `None` for any other message.
pub(super) fn silence_of(message: &NewMessage) -> Option<(&str, i64)> {
    let stuck = CoordinatorEvent::Stuck.as_str();
    if message.event_type.as_deref() != Some(stuck) || message.from_session != RUNTIME_SENDER {
        return None;
    }
    let (unit, since) = message.request_id.rsplit_once(":stuck:")?;
    Some((unit, since.parse().ok()?))
}

/// Whether the coordinator of `unit` has a `stuck` of a silence that no activity followed up to `last`, its
/// last activity: the worker did nothing since. What cannot be read is not told of.
fn told_silence(env: &MessageEnv<'_>, unit: &StoredUnit, last: i64) -> bool {
    let id = unit.record.id.as_str();
    let all = env.messages.list(unit.record.coordinator.as_str());
    all.is_ok_and(|all| {
        all.iter()
            .filter_map(|(m, _)| silence_of(&m.message))
            .any(|(of, since)| of == id && !active_after(last, since))
    })
}

/// Whether `message` is the runtime's event under `request_id`.
pub(super) fn is_event(message: &NewMessage, request_id: &str) -> bool {
    message.kind == MessageKind::Event
        && message.from_session == RUNTIME_SENDER
        && message.request_id == request_id
}

fn is_live_unit_of(unit: &StoredUnit, daemon: &str, session: &str) -> bool {
    unit.record.state == UnitState::Running
        && unit.daemon == daemon
        && unit.session_id.as_deref() == Some(session)
}

fn escalated(unit: &str, ladder: &Ladder) -> UnitEvent {
    let cause = ladder.last_cause.map_or("unit.unknown", LadderCause::code);
    UnitEvent {
        event_type: CoordinatorEvent::Escalated,
        request_id: format!("{unit}:escalated"),
        subject: format!("{unit} failed after {} failures", ladder.failures),
        body: cause.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_one_million_model_has_a_one_million_window() {
        assert_eq!(context_window_of(None), 200_000);
        assert_eq!(context_window_of(Some("sonnet")), 200_000);
        assert_eq!(context_window_of(Some("opus[1m]")), 1_000_000);
    }

    #[test]
    fn context_full_says_so_only_when_the_context_exceeds_the_window() {
        assert_eq!(
            context_full_body(190_000, 200_000),
            "190000 of 200000 tokens"
        );
        assert_eq!(
            context_full_body(287_978, 200_000),
            "287978 of 200000 tokens (over the window)"
        );
    }

    fn report(last: i64) -> ActivityReport {
        ActivityReport {
            context_tokens: None,
            context_window: 200_000,
            last_activity_at: last,
            open_question: false,
            parked: false,
        }
    }

    #[test]
    fn parked_silence_is_never_stuck_and_an_exit_spends_nothing() {
        let s = UnitSupervisor::new(BREAKER, 60);
        s.park("u");
        assert_eq!(s.on_report("u", &report(0), 15 * 60 + 1), UnitAction::None);
        assert_eq!(s.on_report("u", &report(0), 99_999), UnitAction::None);
        for _ in 0..5 {
            assert_eq!(s.on_exit("u", LadderCause::Exited, 5), UnitAction::None);
        }
        assert_eq!(s.ladder("u").failures, 0);
    }

    #[test]
    fn unpark_resets_the_idle_clock_and_ladders_a_parked_exit() {
        let s = UnitSupervisor::new(BREAKER, 60);
        s.park("u");
        s.on_exit("u", LadderCause::Exited, 5);
        assert_eq!(s.unpark("u", 1000), UnitAction::Resume { at: 1010 });
        assert_eq!(s.ladder("u").failures, 1);
        assert_eq!(s.on_report("u", &report(0), 1030), UnitAction::None);
        assert!(matches!(
            s.on_report("u", &report(0), 1061),
            UnitAction::Emit(_)
        ));
    }

    #[test]
    fn a_never_parked_unit_unparks_to_nothing() {
        let s = UnitSupervisor::default();
        assert_eq!(s.unpark("u", 9), UnitAction::None);
    }

    #[test]
    fn three_exits_fail_with_one_escalated_that_names_the_cause() {
        let s = UnitSupervisor::default();
        assert_eq!(
            s.on_exit("u", LadderCause::Exited, 100),
            UnitAction::Resume { at: 110 }
        );
        assert_eq!(
            s.on_exit("u", LadderCause::Exited, 200),
            UnitAction::Resume { at: 230 }
        );
        let UnitAction::Fail(event) = s.on_exit("u", LadderCause::Exited, 300) else {
            panic!("the third failure opens the breaker");
        };
        assert_eq!(event.event_type, CoordinatorEvent::Escalated);
        assert!(event.body.contains("unit.exited"), "{event:?}");
    }

    #[test]
    fn rollouts_and_a_stale_base_do_not_count() {
        let s = UnitSupervisor::default();
        for _ in 0..10 {
            assert_eq!(s.on_exit("u", LadderCause::Rollout, 0), UnitAction::None);
            assert_eq!(s.on_exit("u", LadderCause::StaleBase, 0), UnitAction::None);
        }
        assert_eq!(s.ladder("u").failures, 0);
    }

    #[test]
    fn a_stable_unit_starts_again_from_zero() {
        let s = UnitSupervisor::default();
        s.on_exit("u", LadderCause::Exited, 0);
        s.on_stable("u");
        assert_eq!(s.ladder("u"), Ladder::default());
    }

    #[test]
    fn silence_emits_stuck_once_then_a_second_window_restarts() {
        let s = UnitSupervisor::new(BREAKER, 60);
        assert_eq!(s.on_report("u", &report(0), 30), UnitAction::None);
        let UnitAction::Emit(e) = s.on_report("u", &report(0), 61) else {
            panic!("stuck");
        };
        assert_eq!(e.event_type, CoordinatorEvent::Stuck);
        assert_eq!(s.on_report("u", &report(0), 90), UnitAction::None);
        assert_eq!(
            s.on_report("u", &report(0), 125),
            UnitAction::KillAndResume { at: 135 }
        );
        assert_eq!(s.ladder("u").failures, 1);
    }

    #[test]
    fn context_full_is_sent_once_until_a_reset() {
        let s = UnitSupervisor::default();
        let mut r = report(100);
        r.context_tokens = Some(190_000);
        assert!(matches!(s.on_report("u", &r, 100), UnitAction::Emit(_)));
        assert_eq!(s.on_report("u", &r, 101), UnitAction::None);
    }

    #[test]
    fn a_reset_refuses_with_a_code_and_changes_nothing() {
        let s = UnitSupervisor::default();
        s.on_exit("u", LadderCause::Exited, 0);
        let mut facts = ResetFacts {
            caller_is_coordinator: true,
            owned: true,
            unpushed_unmerged: true,
            answer_unsent: false,
        };
        assert_eq!(s.reset("u", &facts), Err("unpushed_work"));
        assert_eq!(s.ladder("u").failures, 1);
        facts.unpushed_unmerged = false;
        assert_eq!(s.reset("u", &facts), Ok(1));
        assert_eq!(s.ladder("u"), Ladder::default());
    }

    mod live {
        use super::*;
        use crate::fleet::watch::tests::summary;
        use micold_core::coordination::message::MemoryMessageStore;
        use micold_core::coordination::message::MessageStore;
        use micold_core::coordination::unit::NewUnit;
        use micold_core::fleet::store::MemoryUnitStore;
        use micold_core::fleet::store::UnitStore;
        use micold_core::sessions::session::{SessionId, SessionLabel};

        pub(super) struct Rig {
            pub(super) messages: MemoryMessageStore,
            pub(super) units: MemoryUnitStore,
            pub(super) sup: UnitSupervisor,
            id: SessionId,
            pub(super) outbox: Outbox,
            /// What the board says of the unit; `None`: it cannot be read.
            pub(super) about: Option<About>,
            /// The turn ends a lookup was started for.
            pub(super) looked: std::cell::RefCell<Vec<String>>,
        }

        pub(super) fn rig() -> Rig {
            let units = MemoryUnitStore::default();
            let id = SessionId(uuid::Uuid::new_v4());
            let new = NewUnit::new("p", "w", "d1")
                .unwrap()
                .with_session(id.0.to_string());
            units.start_unit(new).unwrap();
            Rig {
                messages: MemoryMessageStore::default(),
                units,
                sup: UnitSupervisor::new(BREAKER, 60),
                id,
                outbox: Outbox::default(),
                about: Some(About::default()),
                looked: Default::default(),
            }
        }

        impl Rig {
            fn see(&self, env: &MessageEnv<'_>, daemon: &str, s: &SessionSummary) -> UnitAction {
                let telling = Telling {
                    outbox: &self.outbox,
                    about: &|_| self.about.clone(),
                    look_up: &|_, key| self.looked.borrow_mut().push(key.to_owned()),
                    seen_down: &|unit| self.looked.borrow_mut().push(format!("down {unit}")),
                    ran: &|unit, run| {
                        self.looked.borrow_mut().push(format!("run {run} {unit}"));
                        true
                    },
                };
                self.sup.observe(env, &telling, daemon, s)
            }

            /// The session as `of` changes it, seen at `now`.
            pub(super) fn seen(&self, now: i64, of: impl Fn(&mut SessionSummary)) -> UnitAction {
                let env = MessageEnv {
                    messages: &self.messages,
                    units: &self.units,
                    now,
                };
                self.seen_in(&env, of)
            }

            /// [`Self::seen`] over the stores and at the time of `env`.
            pub(super) fn seen_in(
                &self,
                env: &MessageEnv<'_>,
                of: impl Fn(&mut SessionSummary),
            ) -> UnitAction {
                let mut s = summary(self.id, SessionLabel::Pending);
                s.last_activity_at = Some(env.now);
                of(&mut s);
                self.see(env, "d1", &s)
            }

            /// The types of the events, with the coordinator's inbox taken as read.
            pub(super) fn told(&self) -> Vec<String> {
                let all = self.messages.list_all().unwrap();
                let events = all.into_iter().map(|(m, _)| m.message.event_type.unwrap());
                events.collect()
            }

            /// Their bodies.
            pub(super) fn bodies(&self) -> Vec<serde_json::Value> {
                let all = self.messages.list_all().unwrap().into_iter();
                all.map(|(m, _)| serde_json::from_str(&m.message.body).unwrap())
                    .collect()
            }

            pub(super) fn unit(&self) -> StoredUnit {
                self.units.units().unwrap().remove(0)
            }

            fn observe(
                &self,
                daemon: &str,
                lifecycle: WireLifecycle,
                last: Option<i64>,
                now: i64,
            ) -> UnitAction {
                let env = MessageEnv {
                    messages: &self.messages,
                    units: &self.units,
                    now,
                };
                let mut s = summary(self.id, SessionLabel::Pending);
                s.lifecycle = lifecycle;
                s.last_activity_at = last;
                self.see(&env, daemon, &s)
            }
            fn observe_context(&self, tokens: Option<u64>, now: i64) -> UnitAction {
                let env = MessageEnv {
                    messages: &self.messages,
                    units: &self.units,
                    now,
                };
                let mut s = summary(self.id, SessionLabel::Pending);
                s.lifecycle = WireLifecycle::Running;
                s.last_activity_at = Some(now);
                s.context_tokens = tokens;
                self.see(&env, "d1", &s)
            }
            fn observe_compactions(
                &self,
                tokens: Option<u64>,
                compactions: u32,
                now: i64,
            ) -> UnitAction {
                let env = MessageEnv {
                    messages: &self.messages,
                    units: &self.units,
                    now,
                };
                let mut s = summary(self.id, SessionLabel::Pending);
                s.lifecycle = WireLifecycle::Running;
                s.last_activity_at = Some(now);
                s.context_tokens = tokens;
                s.compactions = compactions;
                self.see(&env, "d1", &s)
            }
            fn state(&self) -> UnitState {
                self.units.units().unwrap()[0].record.state
            }
            fn events(&self) -> usize {
                self.messages.list_all().unwrap().len()
            }
        }

        /// #3266: each run of a unit's session is noted once, whatever the unit's state.
        #[test]
        fn a_run_of_a_unit_s_session_is_noted_once() {
            let r = rig();
            r.seen(100, |s| s.run = std::num::NonZeroU32::new(1));
            r.seen(101, |s| s.run = std::num::NonZeroU32::new(1));
            let unit = r.unit().record.id;
            r.units.set_state(&unit, UnitState::Failed).unwrap();
            r.seen(102, |s| s.run = std::num::NonZeroU32::new(1));
            r.seen(103, |s| s.run = std::num::NonZeroU32::new(2));
            let noted = [format!("run 1 {unit}"), format!("run 2 {unit}")];
            assert_eq!(*r.looked.borrow(), noted);
        }

        /// The real path: the daemon pushes each restart and the give-up as a catalog row, one
        /// summary after another, never a `Failed` that skips the ladder.
        #[test]
        fn restarts_then_a_give_up_fail_the_unit_with_one_escalated_naming_the_cause() {
            let r = rig();
            r.observe("d1", WireLifecycle::Restarting { attempts: 1 }, None, 100);
            r.observe("d1", WireLifecycle::Restarting { attempts: 2 }, None, 130);
            assert_eq!(r.state(), UnitState::Running);
            let failed = WireLifecycle::Failed {
                reason: "crash loop".into(),
                attempts: 3,
            };
            assert!(matches!(
                r.observe("d1", failed, None, 200),
                UnitAction::Fail(_)
            ));
            assert_eq!(r.state(), UnitState::Failed);
            let events = r.messages.list_all().unwrap();
            assert_eq!(events.len(), 1);
            assert!(format!("{events:?}").contains("unit.exited"), "{events:?}");
        }

        /// #2904: a daemon tells each start of a session, which no look need see.
        #[test]
        fn a_failed_unit_whose_session_starts_again_is_noted_as_seen_down() {
            let r = rig();
            let unit = r.units.units().unwrap()[0].record.id.clone();
            r.observe("d1", WireLifecycle::Starting, None, 90);
            r.units.set_state(&unit, UnitState::Failed).unwrap();
            r.observe("d1", WireLifecycle::Running, Some(100), 100);
            r.observe("d2", WireLifecycle::Starting, None, 101);
            assert!(r.looked.borrow().is_empty(), "{:?}", r.looked);
            r.observe("d1", WireLifecycle::Starting, None, 102);
            assert_eq!(*r.looked.borrow(), [format!("down {unit}")]);
        }

        #[test]
        fn a_running_session_over_ninety_percent_of_its_window_raises_context_full_once() {
            let r = rig();
            assert_eq!(r.observe_context(Some(100_000), 10), UnitAction::None);
            assert_eq!(r.observe_context(None, 11), UnitAction::None);
            assert!(matches!(
                r.observe_context(Some(185_000), 12),
                UnitAction::Emit(_)
            ));
            assert_eq!(r.events(), 1);
            assert_eq!(r.observe_context(Some(190_000), 13), UnitAction::None);
            assert_eq!(r.events(), 1);
        }

        /// #2891: a compaction is told to the coordinator once, and re-arms `context_full` so a
        /// later fill raises it again.
        #[test]
        fn a_compaction_is_reported_once_and_rearms_context_full() {
            let r = rig();
            assert!(matches!(
                r.observe_compactions(Some(185_000), 0, 10),
                UnitAction::Emit(_)
            ));
            assert_eq!(
                r.observe_compactions(Some(185_000), 0, 11),
                UnitAction::None
            );
            let UnitAction::Emit(event) = r.observe_compactions(Some(30_000), 1, 12) else {
                panic!("a compaction must be reported");
            };
            assert_eq!(event.event_type, CoordinatorEvent::Compacted);
            assert!(event.subject.contains("compacted"), "{}", event.subject);
            assert_eq!(r.observe_compactions(Some(31_000), 1, 13), UnitAction::None);
            assert!(matches!(
                r.observe_compactions(Some(185_000), 1, 14),
                UnitAction::Emit(e) if e.event_type == CoordinatorEvent::ContextFull
            ));
            assert!(matches!(
                r.observe_compactions(Some(40_000), 2, 15),
                UnitAction::Emit(e) if e.event_type == CoordinatorEvent::Compacted
            ));
            assert_eq!(r.events(), 4);
        }

        #[test]
        fn a_named_one_million_model_widens_the_window() {
            let r = rig();
            let env = MessageEnv {
                messages: &r.messages,
                units: &r.units,
                now: 10,
            };
            let mut s = summary(r.id, SessionLabel::Pending);
            s.lifecycle = WireLifecycle::Running;
            s.last_activity_at = Some(10);
            s.model = ModelChoice::Named(
                micold_core::sessions::structured::model::ModelName::parse("opus[1m]").unwrap(),
            );
            s.context_tokens = Some(500_000);
            assert_eq!(r.see(&env, "d1", &s), UnitAction::None);
            s.context_tokens = Some(950_000);
            assert!(matches!(r.see(&env, "d1", &s), UnitAction::Emit(_)));
        }

        #[test]
        fn a_give_up_fails_the_unit_with_one_escalated() {
            let r = rig();
            let failed = || WireLifecycle::Failed {
                reason: "x".into(),
                attempts: 3,
            };
            assert!(matches!(
                r.observe("d1", failed(), None, 100),
                UnitAction::Fail(_)
            ));
            assert_eq!(r.state(), UnitState::Failed);
            assert_eq!(r.events(), 1);
        }

        #[test]
        fn restarts_feed_the_ladder_and_a_rollout_does_not() {
            let r = rig();
            let a = r.observe("d1", WireLifecycle::Restarting { attempts: 2 }, None, 5);
            assert_eq!(a, UnitAction::Resume { at: 35 });
            assert_eq!(
                r.sup
                    .ladder(&r.units.units().unwrap()[0].record.id.to_string())
                    .failures,
                2
            );
            // A rollout leaves the daemon at no spent attempt: the ladder is not moved.
            let r = rig();
            assert_eq!(
                r.observe("d1", WireLifecycle::Restarting { attempts: 0 }, None, 5),
                UnitAction::None
            );
            assert_eq!(r.state(), UnitState::Running);
        }

        fn silent_since(r: &Rig, last: i64, now: i64) -> UnitAction {
            r.seen(now, |s| {
                s.lifecycle = WireLifecycle::Running;
                s.last_activity_at = Some(last);
            })
        }

        fn stucks(r: &Rig) -> usize {
            r.told().iter().filter(|t| *t == "stuck").count()
        }

        /// #3230 FR-013, SC-006: one `stuck` for one silence, also from a new process.
        #[test]
        fn a_silence_is_told_once_even_by_a_new_supervisor() {
            let mut r = rig();
            assert!(matches!(silent_since(&r, 0, 61), UnitAction::Emit(_)));
            for look in 0..10 {
                silent_since(&r, 0, 62 + look);
            }
            assert_eq!(stucks(&r), 1);
            r.sup = UnitSupervisor::new(BREAKER, 60);
            assert_eq!(silent_since(&r, 0, 200), UnitAction::None);
            assert_eq!(stucks(&r), 1);
            // It goes on, and is silent for as long again.
            silent_since(&r, 299, 300);
            assert!(matches!(silent_since(&r, 299, 400), UnitAction::Emit(_)));
            assert_eq!(stucks(&r), 2);
        }

        /// #3230 research R8: the start of a silence moves back when a later look reports an earlier
        /// last activity than the one the coordinator heard of.
        #[test]
        fn a_silence_whose_start_moved_back_is_not_told_again() {
            let mut r = rig();
            assert!(matches!(silent_since(&r, 100, 161), UnitAction::Emit(_)));
            r.sup = UnitSupervisor::new(BREAKER, 60);
            assert_eq!(silent_since(&r, 0, 200), UnitAction::None);
            assert_eq!(stucks(&r), 1);
        }

        /// #3349: the daemon reads one instant of activity as one second or the next.
        #[test]
        fn a_second_of_jitter_in_the_last_activity_is_no_new_silence() {
            let mut r = rig();
            assert!(matches!(silent_since(&r, 100, 161), UnitAction::Emit(_)));
            r.sup = UnitSupervisor::new(BREAKER, 60);
            assert_eq!(silent_since(&r, 101, 200), UnitAction::None);
            assert_eq!(stucks(&r), 1);
        }

        #[test]
        fn what_was_seen_of_a_session_is_kept() {
            let r = rig();
            let id = r.unit().record.id.to_string();
            silent_since(&r, 5, 10);
            assert_eq!(r.sup.seen_of(&id), (None, Some(5)));
            r.observe("d1", WireLifecycle::Idle, None, 20);
            assert_eq!(r.sup.seen_of(&id), (Some(20), Some(5)));
        }

        #[test]
        fn silence_sends_stuck_and_another_daemon_or_session_is_ignored() {
            let r = rig();
            assert_eq!(
                r.observe("d1", WireLifecycle::Running, Some(0), 30),
                UnitAction::None
            );
            assert!(matches!(
                r.observe("d1", WireLifecycle::Running, Some(0), 61),
                UnitAction::Emit(_)
            ));
            assert_eq!(r.events(), 1);
            assert_eq!(
                r.observe("d2", WireLifecycle::Running, Some(0), 200),
                UnitAction::None
            );
            assert_eq!(
                r.observe("d1", WireLifecycle::Running, None, 200),
                UnitAction::None
            );
            assert_eq!(
                r.observe("d1", WireLifecycle::Idle, Some(0), 200),
                UnitAction::None
            );
        }
    }

    /// #2995 FR-037, FR-038: a worker that is cut off, idle or at a prompt.
    mod spells {
        use super::live::{rig, Rig};
        use super::*;
        use micold_core::coordination::message::{
            AnsweredBy, Insert, MemoryMessageStore, MessageState, MessageStore, StatePatch,
            StoredMessage,
        };
        use micold_core::coordination::unit::{CoordinatorId, NewUnit, UnitError, UnitId};
        use micold_core::coordination::worker_tuning::EvidenceKind;
        use micold_core::fleet::store::{MemoryUnitStore, StoreError, UnitStore};
        use micold_core::platform::protocol::messages::ClosingQuestion;
        use micold_core::sessions::agent_run::AgentRun;
        use micold_core::sessions::closing_question::QUESTION_LIMIT;
        use micold_core::sessions::session::AiCli;
        use micold_core::sessions::session::SessionId;

        /// A rig whose unit has an item in IMPLEMENT.
        fn at_work() -> Rig {
            let mut r = rig();
            r.about = Some(About {
                reference: "p / w".into(),
                task: Some("t".into()),
                needs_worker: true,
                ..About::default()
            });
            r
        }

        #[test]
        fn the_idle_notice_waits_for_one_lookup_of_an_unreported_pull_request() {
            let mut r = at_work();
            r.about.as_mut().unwrap().awaits_report = true;
            r.seen(100, idle(100));
            r.seen(130, idle(100));
            r.seen(135, idle(100));
            let looked = r.looked.borrow().clone();
            assert_eq!(looked.len(), 1);
            assert!(r.told().is_empty());
            let unit = r.unit().record.id.to_string();
            assert!(r.sup.lookup_found(&unit, &looked[0], 136));
            r.sup.lookup_ended(&unit, &looked[0], 137);
            assert!(!r.sup.lookup_found(&unit, &looked[0], 138));
            r.seen(140, idle(100));
            assert_eq!(r.told(), [CoordinatorEvent::WorkerIdle.as_str()]);
        }

        /// #3061 FR-013: what the coordinator reads names the steps, and it is told as often as before.
        #[test]
        fn the_idle_notice_names_the_steps_that_a_refused_report_lacks() {
            const REFUSED: &str = "a#5 was not accepted, step review/1 (review): never ran";
            let mut r = at_work();
            let refused = |text: &str| Some(text.to_owned());
            r.about.as_mut().unwrap().refused = refused(REFUSED);
            r.seen(100, idle(100));
            for at in [130, 160, 190] {
                r.seen(at, idle(100));
            }
            assert_eq!(r.told(), [CoordinatorEvent::WorkerIdle.as_str()]);
            let body = r.bodies()[0].clone();
            assert_eq!(body["refused"], REFUSED);
            assert!(body["next"].as_str().unwrap().contains(REFUSED), "{body}");
            r.about.as_mut().unwrap().refused = refused("");
            r.seen(300, idle(300));
            r.seen(330, idle(300));
            let body = r.bodies()[1].clone();
            assert_eq!(body.get("refused"), None);
            assert_eq!(body["next"], next_of(CoordinatorEvent::WorkerIdle));
        }

        #[test]
        fn a_lookup_that_does_not_end_holds_the_notice_back_no_longer_than_its_limit() {
            let mut r = at_work();
            r.about.as_mut().unwrap().awaits_report = true;
            r.seen(100, idle(100));
            r.seen(130, idle(100));
            r.seen(155, idle(100));
            assert_eq!(r.told(), [CoordinatorEvent::WorkerIdle.as_str()]);
        }

        #[test]
        fn no_lookup_without_an_awaited_report_at_a_prompt_or_with_an_agent_in_the_background() {
            let mut r = at_work();
            r.seen(100, idle(100));
            r.seen(130, idle(100));
            assert!(r.looked.borrow().is_empty());

            r.about.as_mut().unwrap().awaits_report = true;
            for at in [200, 230] {
                r.seen(at, |s| {
                    idle(200)(s);
                    s.paused_on_user = true;
                });
            }
            for at in [300, 330] {
                r.seen(at, |s| {
                    idle(300)(s);
                    s.agents = vec![run()];
                });
            }
            assert!(r.looked.borrow().is_empty());
        }

        #[test]
        fn what_a_lookup_found_counts_only_while_the_session_stands_at_that_turn_end() {
            let mut r = at_work();
            r.about.as_mut().unwrap().awaits_report = true;
            r.seen(100, idle(100));
            r.seen(130, idle(100));
            let key = r.looked.borrow()[0].clone();
            let unit = r.unit().record.id.to_string();
            assert!(!r.sup.lookup_found(&unit, "another", 131));
            r.seen(132, |s| s.activity = ActivitySignal::Working);
            assert!(!r.sup.lookup_found(&unit, &key, 133));
            r.seen(134, idle(100));
            assert!(r.sup.lookup_found(&unit, &key, 135));
            r.sup.set_parked(&unit, true, 136);
            assert!(!r.sup.lookup_found(&unit, &key, 137));
        }

        fn idle(since: i64) -> impl Fn(&mut SessionSummary) {
            move |s| {
                s.activity = ActivitySignal::AwaitingInput;
                s.state_since = Some(since);
            }
        }

        fn at_prompt(since: i64) -> impl Fn(&mut SessionSummary) {
            move |s| {
                s.paused_on_user = true;
                s.state_since = Some(since);
            }
        }

        fn cut_off(at: i64) -> impl Fn(&mut SessionSummary) {
            move |s| s.interrupted_at = Some(at)
        }

        fn message(r: &Rig, kind: MessageKind, to_session: Option<String>, now: i64) -> String {
            let unit = r.unit();
            let stored = r.messages.insert(
                NewMessage {
                    kind,
                    ..crate::coordination::messages::worker_event(
                        unit.record.coordinator.as_str(),
                        to_session.as_deref(),
                        Some(unit.record.id.as_str()),
                        &format!("m{now}"),
                        "x",
                        "s",
                        "b",
                    )
                },
                now,
            );
            match stored.unwrap() {
                micold_core::coordination::message::Insert::New(m) => m.id,
                other => panic!("{other:?}"),
            }
        }

        #[test]
        fn each_is_told_once_after_thirty_seconds_and_wakes_the_coordinator() {
            type Of = Box<dyn Fn(&mut SessionSummary)>;
            type Case = (CoordinatorEvent, fn(i64) -> Of);
            let of: [Case; 3] = [
                (CoordinatorEvent::WorkerInterrupted, |at| {
                    Box::new(cut_off(at))
                }),
                (CoordinatorEvent::WorkerIdle, |at| Box::new(idle(at))),
                (CoordinatorEvent::WorkerWaiting, |at| {
                    Box::new(at_prompt(at))
                }),
            ];
            for (kind, spell) in of {
                let r = at_work();
                assert_eq!(r.seen(129, spell(100)), UnitAction::None, "{kind:?}");
                let UnitAction::Emit(told) = r.seen(130, spell(100)) else {
                    panic!("{kind:?} is not told");
                };
                assert_eq!(told.event_type, kind);
                let coordinator = r.unit().record.coordinator.to_string();
                assert_eq!(r.outbox.asked(), [coordinator], "{kind:?}");
                r.seen(200, spell(100));
                assert_eq!(r.told(), [kind.as_str()], "told once");
                let body = r.messages.list_all().unwrap()[0].0.message.body.clone();
                let body: serde_json::Value = serde_json::from_str(&body).unwrap();
                assert_eq!(
                    (&body["task"], &body["ref"]),
                    (&json!("t"), &json!("p / w"))
                );
                for field in ["cause", "next"] {
                    let text = body[field].as_str().unwrap();
                    assert!(!text.contains("daemon") && !text.contains("pod"), "{text}");
                }
                // The next spell is a new one.
                r.seen(300, spell(250));
                assert_eq!(r.told(), [kind.as_str(); 2]);
            }
        }

        /// #2996 FR-005: what ended the container is waited for, and not for ever.
        #[test]
        fn a_cut_off_turn_waits_for_the_end_of_its_container_to_be_read() {
            let told_at = |edit: &dyn Fn(&mut About)| {
                let mut r = at_work();
                edit(r.about.as_mut().unwrap());
                (100..200).find(|now| r.seen(*now, cut_off(100)) != UnitAction::None)
            };
            assert_eq!(
                told_at(&|_| {}),
                Some(130),
                "another pod has no end to tell"
            );
            assert_eq!(told_at(&|a| a.started_again = true), Some(150));
            let ended = |at| {
                move |a: &mut About| {
                    a.started_again = true;
                    a.last_end = Some(at);
                }
            };
            assert_eq!(told_at(&ended(95)), Some(130), "one without a fault, too");
            assert_eq!(told_at(&ended(20)), Some(150), "that is an earlier one");
        }

        /// #2996 FR-005: the message of the cut-off turn says what ended the pod, while nothing else did.
        #[test]
        fn a_turn_cut_off_by_a_failure_names_it_and_a_later_spell_does_not() {
            let mut r = at_work();
            let id = r.unit().record.id.to_string();
            assert!(!r.sup.cuts_off_a_turn(&id), "never heard of");
            r.seen(90, |s| s.activity = ActivitySignal::Working);
            assert!(r.sup.cuts_off_a_turn(&id));
            r.about.as_mut().unwrap().failure = Some(WorkerFailure {
                kind: EvidenceKind::OutOfMemory,
                at: 95,
                limit: Some("4Gi".into()),
                exit_code: Some(137),
                source: "end:95".into(),
                attempt: 0,
                told: true,
                why: None,
                waits_until: Some(145),
            });
            let back = |s: &mut SessionSummary| {
                idle(100)(s);
                cut_off(100)(s);
            };
            r.seen(100, back);
            assert!(r.sup.cuts_off_a_turn(&id), "that is still to be told");
            r.seen(130, back);
            assert!(!r.sup.cuts_off_a_turn(&id), "it is told");
            r.seen(200, idle(160));
            let bodies = r.bodies();
            assert_eq!(
                r.told(),
                [
                    CoordinatorEvent::WorkerInterrupted.as_str(),
                    CoordinatorEvent::WorkerIdle.as_str()
                ]
            );
            assert_eq!(
                (
                    &bodies[0]["reason"],
                    &bodies[0]["limit"],
                    &bodies[0]["exit_code"]
                ),
                (&json!("out_of_memory"), &json!("4Gi"), &json!(137))
            );
            assert_eq!(bodies[1].get("reason"), None, "{}", bodies[1]);
        }

        #[test]
        fn an_orchestrator_that_restarts_tells_nothing_again() {
            let mut r = at_work();
            r.seen(130, cut_off(100));
            r.seen(230, idle(200));
            r.sup = UnitSupervisor::new(BREAKER, 60);
            // Its board may read otherwise by now.
            r.about.as_mut().unwrap().reference = "q / w".into();
            r.seen(300, cut_off(100));
            r.seen(330, idle(200));
            assert_eq!(
                r.told(),
                [
                    CoordinatorEvent::WorkerInterrupted.as_str(),
                    CoordinatorEvent::WorkerIdle.as_str()
                ]
            );
        }

        /// A unit silent in its turn since 30: told `stuck` at 100, restarted at 160.
        fn restarted_as_stuck() -> Rig {
            let r = at_work();
            let silent = |s: &mut SessionSummary| {
                s.activity = ActivitySignal::Working;
                s.last_activity_at = Some(30);
            };
            r.seen(100, silent);
            let second = r.seen(160, silent);
            assert!(
                matches!(second, UnitAction::KillAndResume { .. }),
                "{second:?}"
            );
            r
        }

        #[test]
        fn a_stuck_restart_is_named_though_the_cut_off_is_told_late() {
            let r = restarted_as_stuck();
            r.seen(2_000, cut_off(170));
            r.seen(2_000 + SETTLE_SECS, cut_off(170));
            let cause = body_of(&r, 1)["cause"].as_str().unwrap().to_owned();
            assert!(cause.contains("stuck"), "{cause}");
        }

        /// The cause the message of a turn cut off at `at` gives.
        fn cause_of_cut_off(r: &Rig, at: i64) -> String {
            r.seen(at, cut_off(at));
            r.seen(at + SETTLE_SECS, cut_off(at));
            assert_eq!(
                r.told(),
                ["stuck", CoordinatorEvent::WorkerInterrupted.as_str()]
            );
            body_of(r, 1)["cause"].as_str().unwrap().to_owned()
        }

        /// #3157: the coordinator reads that the runtime's own restart cut the turn off.
        #[test]
        fn a_turn_cut_off_by_a_stuck_restart_says_so() {
            let cause = cause_of_cut_off(&restarted_as_stuck(), 170);
            assert!(cause.contains("stuck"), "{cause}");
        }

        #[test]
        fn a_later_cut_off_is_not_blamed_on_an_old_stuck_restart() {
            let cause = cause_of_cut_off(&restarted_as_stuck(), 2_000);
            assert!(!cause.contains("stuck"), "{cause}");
        }

        #[test]
        fn one_cut_off_is_not_told_as_idle_too() {
            let r = at_work();
            r.seen(200, |s| {
                idle(100)(s);
                cut_off(100)(s);
            });
            r.seen(400, |s| {
                idle(100)(s);
                cut_off(100)(s);
            });
            assert_eq!(r.told(), [CoordinatorEvent::WorkerInterrupted.as_str()]);
        }

        #[test]
        fn an_item_that_needs_no_worker_now_has_none_idle() {
            let mut r = at_work();
            // In CI or REVIEW/SHIP, on hold, or waiting for room; then a board that cannot be read.
            r.about.as_mut().unwrap().needs_worker = false;
            r.seen(200, idle(100));
            let about = r.about.take();
            r.seen(202, idle(100));
            assert!(r.told().is_empty());
            r.about = about;
            r.about.as_mut().unwrap().needs_worker = true;
            r.seen(204, idle(100));
            assert_eq!(
                r.told(),
                [CoordinatorEvent::WorkerIdle.as_str()],
                "asked again"
            );
        }

        #[test]
        fn a_worker_with_an_open_question_is_not_told_as_idle_until_it_is_answered() {
            let r = at_work();
            let question = message(&r, MessageKind::Question, None, 90);
            r.seen(200, idle(100));
            assert_eq!(r.told().len(), 1, "the question alone");
            let by = AnsweredBy::Coordinator;
            assert!(r.messages.claim_answer(&question, &by, "a").unwrap());
            r.seen(202, idle(100));
            assert_eq!(r.told()[1], CoordinatorEvent::WorkerIdle.as_str());
        }

        #[test]
        fn a_message_sent_to_the_worker_puts_it_off_and_one_without_effect_does_not_stop_it() {
            let r = at_work();
            message(&r, MessageKind::Event, r.unit().session_id, 120);
            r.seen(149, idle(100));
            assert_eq!(r.told().len(), 1);
            r.seen(150, idle(100));
            assert_eq!(r.told()[1], CoordinatorEvent::WorkerIdle.as_str());
        }

        #[test]
        fn an_agent_run_is_work() {
            let r = at_work();
            let running = |s: &mut SessionSummary| {
                idle(100)(s);
                s.agents = vec![run()];
            };
            r.seen(200, running);
            r.seen(210, idle(100));
            assert!(r.told().is_empty(), "it ended ten seconds ago");
            r.seen(230, idle(100));
            assert_eq!(r.told(), [CoordinatorEvent::WorkerIdle.as_str()]);
        }

        fn run() -> AgentRun {
            AgentRun {
                agent_id: "a".into(),
                agent_type: None,
                transcript: None,
                state: AgentRunState::Running,
                provider: AiCli::ClaudeCode,
            }
        }

        #[test]
        fn input_during_a_spell_neither_repeats_nor_delays_it() {
            let r = at_work();
            for now in [110, 120, 130, 140, 150] {
                // `last_activity_at` moves with each look, as a keystroke moves it.
                r.seen(now, idle(100));
            }
            assert_eq!(r.told(), [CoordinatorEvent::WorkerIdle.as_str()]);
        }

        #[test]
        fn a_daemon_whose_clock_is_ahead_is_told_of_in_time() {
            let r = at_work();
            r.seen(100, cut_off(9_000));
            r.seen(129, cut_off(9_000));
            assert!(r.told().is_empty());
            r.seen(130, cut_off(9_000));
            assert_eq!(r.told(), [CoordinatorEvent::WorkerInterrupted.as_str()]);
        }

        #[test]
        fn a_daemon_that_does_not_say_since_when_is_not_told_of() {
            let r = at_work();
            r.seen(200, |s| s.activity = ActivitySignal::AwaitingInput);
            r.seen(200, |s| s.paused_on_user = true);
            assert!(r.told().is_empty());
        }

        #[test]
        fn a_failed_worker_with_an_item_is_told_by_the_mark_of_its_item_alone() {
            let r = at_work();
            let failed = WireLifecycle::Failed {
                reason: "x".into(),
                attempts: 3,
            };
            let action = r.seen(200, |s| s.lifecycle = failed.clone());
            assert!(matches!(action, UnitAction::Fail(_)));
            assert_eq!(r.unit().record.state, UnitState::Failed);
            assert!(r.told().is_empty());
        }

        /// As after a turn that the CLI began itself.
        #[test]
        fn one_that_works_again_and_stops_is_told_as_idle_again() {
            let r = at_work();
            r.seen(130, idle(100));
            r.seen(140, |s| {
                s.activity = ActivitySignal::Working;
                s.state_since = Some(140);
            });
            r.seen(150, idle(145));
            assert_eq!(r.told(), [CoordinatorEvent::WorkerIdle.as_str()]);
            r.seen(175, idle(145));
            assert_eq!(
                r.told(),
                [
                    CoordinatorEvent::WorkerIdle.as_str(),
                    CoordinatorEvent::WorkerIdle.as_str()
                ]
            );
        }

        /// Stores that fail at one write while `down`.
        struct Flaky<'a> {
            messages: &'a MemoryMessageStore,
            units: &'a MemoryUnitStore,
            /// Whether it fails once it holds a message, so that a pointer cannot be made.
            down: bool,
            /// Whether its messages cannot be read.
            unread: bool,
        }

        impl Flaky<'_> {
            fn check(&self) -> Result<(), StoreError> {
                let error = StoreError::Unavailable {
                    target: "test".into(),
                    reason: "down".into(),
                };
                if self.down {
                    Err(error)
                } else {
                    Ok(())
                }
            }
        }

        impl MessageStore for Flaky<'_> {
            fn insert(&self, message: NewMessage, now: i64) -> Result<Insert, StoreError> {
                self.messages.insert(message, now)
            }
            fn list(&self, c: &str) -> Result<Vec<(StoredMessage, MessageState)>, StoreError> {
                if self.unread {
                    return Err(StoreError::Unavailable {
                        target: "test".into(),
                        reason: "unread".into(),
                    });
                }
                let all = self.messages.list(c)?;
                if !all.is_empty() {
                    self.check()?;
                }
                Ok(all)
            }
            fn list_all(&self) -> Result<Vec<(StoredMessage, MessageState)>, StoreError> {
                self.messages.list_all()
            }
            fn patch(&self, id: &str, patch: &StatePatch) -> Result<bool, StoreError> {
                self.check()?;
                self.messages.patch(id, patch)
            }
            fn mark(&self, ids: &[String], patch: &StatePatch) -> Result<(), StoreError> {
                self.check()?;
                self.messages.mark(ids, patch)
            }
            fn claim_answer(&self, id: &str, by: &AnsweredBy, a: &str) -> Result<bool, StoreError> {
                self.messages.claim_answer(id, by, a)
            }
            fn release_answer(&self, id: &str, answer: &str) -> Result<bool, StoreError> {
                self.messages.release_answer(id, answer)
            }
        }

        impl UnitStore for Flaky<'_> {
            fn ensure_coordinator(&self) -> Result<CoordinatorId, UnitError> {
                self.units.ensure_coordinator()
            }
            fn start_unit(&self, new: NewUnit) -> Result<StoredUnit, UnitError> {
                self.units.start_unit(new)
            }
            fn live_unit(&self, p: &str, w: &str) -> Result<Option<StoredUnit>, UnitError> {
                self.units.live_unit(p, w)
            }
            fn units(&self) -> Result<Vec<StoredUnit>, UnitError> {
                self.units.units()
            }
            fn set_state(&self, id: &UnitId, state: UnitState) -> Result<(), UnitError> {
                self.check()?;
                self.units.set_state(id, state)
            }
            fn set_pr(&self, id: &UnitId, pr: u64) -> Result<(), UnitError> {
                self.units.set_pr(id, pr)
            }
            fn raise_attempt(&self, id: &UnitId) -> Result<u32, UnitError> {
                self.units.raise_attempt(id)
            }
        }

        #[test]
        fn a_failure_that_could_not_be_stored_is_told_by_its_own_event() {
            let r = at_work();
            let down = Flaky {
                messages: &MemoryMessageStore::default(),
                units: &r.units,
                down: true,
                unread: false,
            };
            let env = MessageEnv {
                messages: &r.messages,
                units: &down,
                now: 200,
            };
            let failed = r.seen_in(&env, |s| {
                s.lifecycle = WireLifecycle::Failed {
                    reason: "x".into(),
                    attempts: 3,
                };
            });
            assert!(matches!(failed, UnitAction::Fail(_)));
            assert_eq!(r.unit().record.state, UnitState::Running);
            assert_eq!(r.told(), ["escalated"], "no mark of its item tells it");
        }

        #[test]
        fn a_pointer_that_could_not_be_made_is_made_on_the_next_look() {
            let mut r = at_work();
            for (now, down) in [(130, true), (132, false), (134, false)] {
                let messages = Flaky {
                    messages: &r.messages,
                    units: &r.units,
                    down,
                    unread: false,
                };
                let env = MessageEnv {
                    messages: &messages,
                    units: &r.units,
                    now,
                };
                r.seen_in(&env, idle(100));
                assert_eq!(r.told(), [CoordinatorEvent::WorkerIdle.as_str()]);
                assert_eq!(r.outbox.asked().len(), usize::from(!down), "at {now}");
                // Its words may be others by then.
                r.about.as_mut().unwrap().reference = "q / w".into();
            }
        }

        #[test]
        fn neither_stuck_nor_compacted_asks_for_a_line_at_once() {
            let r = at_work();
            r.seen(100, |s| s.compactions = 1);
            assert_eq!(r.told(), [CoordinatorEvent::Compacted.as_str()]);
            assert!(r.outbox.asked().is_empty());
            r.seen(200, |s| s.last_activity_at = Some(100));
            assert_eq!(r.told(), [CoordinatorEvent::Compacted.as_str(), "stuck"]);
            assert!(r.outbox.asked().is_empty(), "each waits its time");
        }

        /// #2901: a turn that ended with a question in its text.
        const ASKED: &str = "Should I push?";

        fn asked(at: i64) -> impl Fn(&mut SessionSummary) {
            move |s| {
                idle(at)(s);
                s.closing_question = Some(Box::new(ClosingQuestion {
                    text: ASKED.into(),
                    ended_at: at,
                }));
            }
        }

        fn body_of(r: &Rig, n: usize) -> serde_json::Value {
            let body = r.messages.list_all().unwrap()[n].0.message.body.clone();
            serde_json::from_str(&body).unwrap()
        }

        #[test]
        fn a_session_at_a_prompt_or_cut_off_has_no_question_to_tell() {
            type Of = fn(&mut SessionSummary);
            let not_ended: [Of; 2] = [
                |s| s.paused_on_user = true,
                |s| s.interrupted_at = Some(100),
            ];
            for of in not_ended {
                let r = at_work();
                r.seen(100, |s| {
                    asked(100)(s);
                    of(s);
                });
                assert!(r.told().is_empty(), "{:?}", r.told());
            }
        }

        #[test]
        fn a_turn_end_that_was_seen_to_is_not_told_as_a_question() {
            type Before = fn(&Rig, &str);
            let seen_to: [(&str, Before); 6] = [
                ("a question whose asker went after the end", |r, _| {
                    let id = message(r, MessageKind::Question, None, 90);
                    let patch = StatePatch {
                        asker_gone_at: Some(101),
                        ..StatePatch::default()
                    };
                    r.messages.patch(&id, &patch).unwrap();
                }),
                ("parked at the look", |r, _| {
                    let unit = r.unit().record.id.to_string();
                    r.sup.set_parked(&unit, true, 101);
                }),
                ("an open question", |r, _| {
                    message(r, MessageKind::Question, None, 90);
                }),
                ("a message sent after the end", |r, session| {
                    message(r, MessageKind::Event, Some(session.to_owned()), 101);
                }),
                ("a question dismissed after the end", |r, _| {
                    let id = message(r, MessageKind::Question, None, 90);
                    let patch = StatePatch {
                        dismissed_at: Some(101),
                        ..StatePatch::default()
                    };
                    r.messages.patch(&id, &patch).unwrap();
                }),
                ("unparked after the end", |r, _| {
                    let unit = r.unit().record.id.to_string();
                    r.sup.set_parked(&unit, true, 101);
                    r.sup.set_parked(&unit, false, 102);
                }),
            ];
            for (what, before) in seen_to {
                let r = at_work();
                let session = r.unit().session_id.unwrap();
                before(&r, &session);
                let stored = r.told().len();
                r.seen(105, asked(100));
                assert_eq!(r.told().len(), stored, "{what}");
            }
        }

        #[test]
        fn a_message_sent_before_the_turn_ended_does_not_hide_its_question() {
            let r = at_work();
            let session = r.unit().session_id;
            message(&r, MessageKind::Event, session, 99);
            r.seen(100, asked(100));
            assert_eq!(
                r.told().last().map(String::as_str),
                Some(CoordinatorEvent::WorkerQuestion.as_str())
            );
        }

        #[test]
        fn a_message_after_the_first_look_counts_though_the_daemon_clock_is_ahead() {
            let mut r = at_work();
            let about = r.about.take();
            r.seen(100, asked(1000));
            let session = r.unit().session_id;
            message(&r, MessageKind::Event, session, 101);
            r.about = about;
            r.seen(105, asked(1000));
            assert_eq!(r.told().len(), 1, "{:?}", r.told());
        }

        #[test]
        fn a_passed_over_turn_end_is_idle_and_so_is_a_later_one_without_a_question() {
            let r = at_work();
            let session = r.unit().session_id;
            message(&r, MessageKind::Event, session, 101);
            r.seen(105, asked(100));
            r.seen(135, asked(100));
            r.seen(200, idle(200));
            r.seen(230, idle(200));
            assert_eq!(
                r.told()[1..],
                [
                    CoordinatorEvent::WorkerIdle.as_str(),
                    CoordinatorEvent::WorkerIdle.as_str()
                ]
            );
        }

        #[test]
        fn a_question_is_told_on_the_first_look_with_its_text() {
            let r = at_work();
            let UnitAction::Emit(told) = r.seen(100, asked(100)) else {
                panic!("the question is not told");
            };
            assert_eq!(told.event_type, CoordinatorEvent::WorkerQuestion);
            assert!(!format!("{told:?}").contains(ASKED), "an action is logged");
            let unit = r.unit();
            assert_eq!(r.outbox.asked(), [unit.record.coordinator.to_string()]);
            let message = r.messages.list_all().unwrap()[0].0.message.clone();
            assert_eq!(message.event_type.as_deref(), Some("worker_question"));
            assert_eq!(message.unit.as_deref(), Some(unit.record.id.as_str()));
            assert_eq!(message.subject, "a worker ended its turn with a question");
            assert_eq!(
                body_of(&r, 0),
                json!({
                    "task": "t", "ref": "p / w",
                    "cause": "the worker asked in its text and not with ask_coordinator, and does \
                              nothing until it is answered; question is what it wrote",
                    "question": ASKED,
                    "next": "answer it with send_session_input: there is no open question for \
                             answer_question; when the decision is the user's, ask the user first",
                })
            );
        }

        #[test]
        fn a_question_is_told_in_every_phase_without_a_task_and_with_an_agent_running() {
            let mut r = at_work();
            r.about.as_mut().unwrap().needs_worker = false;
            r.seen(100, asked(100));
            r.about.as_mut().unwrap().task = None;
            r.seen(200, asked(200));
            r.about.as_mut().unwrap().needs_worker = true;
            r.seen(300, |s| {
                asked(300)(s);
                s.agents = vec![run()];
            });
            assert_eq!(r.told(), [CoordinatorEvent::WorkerQuestion.as_str(); 3]);
            assert_eq!(body_of(&r, 1)["task"], serde_json::Value::Null);
        }

        #[test]
        fn a_question_waits_for_messages_and_a_board_that_can_be_read() {
            let mut r = at_work();
            let messages = Flaky {
                messages: &r.messages,
                units: &r.units,
                down: false,
                unread: true,
            };
            let env = MessageEnv {
                messages: &messages,
                units: &r.units,
                now: 100,
            };
            r.seen_in(&env, asked(100));
            assert!(r.told().is_empty());
            let about = r.about.take();
            r.seen(150, asked(100));
            assert!(r.told().is_empty());
            r.about = about;
            r.seen(155, asked(100));
            assert_eq!(r.told(), [CoordinatorEvent::WorkerQuestion.as_str()]);
        }

        /// #3135: a background agent's tool made the session count as working before the question
        /// could be told.
        #[test]
        fn a_question_is_told_once_while_a_background_agent_works() {
            let mut r = at_work();
            let about = r.about.take();
            r.seen(100, asked(100));
            assert!(r.told().is_empty());
            r.about = about;
            for now in [105, 110, 200] {
                r.seen(now, |s| {
                    asked(100)(s);
                    s.activity = ActivitySignal::Working;
                    s.agents = vec![run()];
                });
            }
            assert_eq!(r.told(), [CoordinatorEvent::WorkerQuestion.as_str()]);
        }

        #[test]
        fn a_question_comes_after_a_context_that_is_full() {
            let r = at_work();
            for now in [100, 105] {
                r.seen(now, |s| {
                    asked(100)(s);
                    s.context_tokens = Some(190_000);
                });
            }
            assert_eq!(
                r.told(),
                ["context_full", CoordinatorEvent::WorkerQuestion.as_str()]
            );
        }

        #[test]
        fn a_question_is_told_once_and_in_place_of_the_idle_notice_and_its_lookup() {
            let mut r = at_work();
            r.about.as_mut().unwrap().awaits_report = true;
            for now in [100, 105, 130, 135, 200] {
                r.seen(now, asked(100));
            }
            r.sup = UnitSupervisor::new(BREAKER, 60);
            r.about.as_mut().unwrap().reference = "q / w".into();
            for now in [210, 240, 300] {
                r.seen(now, asked(100));
            }
            assert_eq!(r.told(), [CoordinatorEvent::WorkerQuestion.as_str()]);
            assert!(r.looked.borrow().is_empty());
            // The next turn end is another one.
            r.seen(400, asked(400));
            assert_eq!(r.told(), [CoordinatorEvent::WorkerQuestion.as_str(); 2]);
        }

        #[test]
        fn a_question_whose_pointer_could_not_be_made_gets_it_on_the_next_look() {
            let r = at_work();
            for (now, down) in [(100, true), (105, false), (110, false)] {
                let messages = Flaky {
                    messages: &r.messages,
                    units: &r.units,
                    down,
                    unread: false,
                };
                let env = MessageEnv {
                    messages: &messages,
                    units: &r.units,
                    now,
                };
                r.seen_in(&env, asked(100));
                assert_eq!(r.told(), [CoordinatorEvent::WorkerQuestion.as_str()]);
                assert_eq!(r.outbox.asked().len(), usize::from(!down), "at {now}");
            }
        }

        #[test]
        fn a_question_drops_the_lookup_of_the_turn_end_before() {
            for readable in [true, false] {
                let mut r = at_work();
                r.about.as_mut().unwrap().awaits_report = true;
                r.seen(100, idle(100));
                r.seen(130, idle(100));
                let key = r.looked.borrow()[0].clone();
                if !readable {
                    r.about = None;
                }
                r.seen(135, asked(135));
                let unit = r.unit().record.id.to_string();
                assert!(!r.sup.lookup_found(&unit, &key, 136), "{readable}");
            }
        }

        #[test]
        fn each_worker_that_asks_is_told_to_its_own_coordinator() {
            let r = at_work();
            let other = |worktree: &str, coordinator: Option<&str>| {
                let id = SessionId(uuid::Uuid::new_v4());
                let mut new = NewUnit::new("p", worktree, "d1")
                    .unwrap()
                    .with_session(id.0.to_string());
                if let Some(coordinator) = coordinator {
                    new = new.for_coordinator(CoordinatorId::new(coordinator));
                }
                let unit = r.units.start_unit(new).unwrap();
                (id, unit.record.id.to_string())
            };
            let (second, second_unit) = other("w2", None);
            let (third, third_unit) = other("w3", Some("c-other"));
            r.seen(100, asked(100));
            for id in [second, third] {
                r.seen(100, |s| {
                    asked(100)(s);
                    s.id = id;
                });
            }
            let units = |coordinator: &str| -> Vec<String> {
                let all = r.messages.list(coordinator).unwrap().into_iter();
                all.map(|(m, _)| m.message.unit.unwrap()).collect()
            };
            let own = r.unit().record;
            assert_eq!(
                units(own.coordinator.as_str()),
                [own.id.to_string(), second_unit]
            );
            assert_eq!(units("c-other"), [third_unit]);
        }

        #[test]
        fn a_question_that_json_escapes_stays_readable() {
            let r = at_work();
            let text = "\u{1}".repeat(QUESTION_LIMIT - 1) + "?";
            r.seen(100, |s| {
                asked(100)(s);
                s.closing_question.as_mut().unwrap().text = text.clone();
            });
            assert_eq!(body_of(&r, 0)["question"], json!(text));
        }
    }

    #[test]
    fn a_live_unit_refuses_a_restart() {
        let s = UnitSupervisor::default();
        assert_eq!(s.restart_requested(true), Err("unit_alive"));
        assert_eq!(s.restart_requested(false), Ok(()));
    }
}
