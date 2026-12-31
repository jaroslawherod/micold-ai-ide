//! The hand-off of a finished task (#3060, FR-028 to FR-032): its worker gets one more turn, in which it
//! settles the issue. [`look`] brings the worker's session back, types the prompt and sees how the turn
//! ends, by the rules of [`micold_core::coordination::hand_off`]; [`settle`] reads the issue afterwards
//! and tells the coordinator when it is open. While a hand-off is open its unit stays as it is; once it is
//! over [`super::merge_gate`] closes the unit like that of any item that is Done.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError, TryLockError};

use micold_core::coordination::hand_off::{
    step, HandOff, HandOffOutcome, HandOffState, Observation, TRY_SECS,
};
use micold_core::coordination::message::{MessageKind, NewMessage};
use micold_core::coordination::task_flow::{
    ContextIssue, PromptForm, TaskContext, TaskFlow, BUNDLE_FORMAT,
};
use micold_core::coordination::unit::{StoredUnit, UnitError, UnitState};
use micold_core::coordination::wake::CoordinatorEvent;
use micold_core::coordination::worker_place::PodAt;
use micold_core::coordination::worker_pod::{WorkerRecord, WorkerState};
use micold_core::platform::client_api::messages::{Session, Snapshot};
use micold_core::platform::client_api::token_use::{Figures, Period, Subject, SubjectKind};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use micold_core::trackers::github::GithubRepo;
use micold_daemon::trackers::github_http::{GhRest as _, HttpGh};
use serde_json::json;

use super::board_sessions::{
    asks_for_pod, replace, seen, task_so_far, workspace_is_lost, Held, Seen, SessionsEnv,
    LISTED_TRIES, RESUME_SECS, RESUME_TRIES, STOP_SECS,
};
use super::messages::{close_questions_of, event, pointers_of, store_event_about, unread_pointer};
use super::operations::send_session_input::SESSION_INPUT_EVENT;
use super::queue::{internal, QueueEnv};
use crate::coordination::board_store::Loaded;
use crate::coordination::hand_offs_store::SqlHandOffsStore;
use crate::coordination::queue_store::StoredTask;
use crate::coordination::service::CoordinationService;
use crate::sessions::token_use::TokenUse;

/// The longest text of a report, in bytes: the event that carries it has more to say.
pub const MAX_REPORT_BYTES: usize = 8 * 1024;
/// How long after the prompt a session in no turn has not begun it yet, in seconds.
const BEGIN_SECS: i64 = 30;
/// How long an issue that cannot be read is tried again before the coordinator is told that, in seconds.
const READ_SECS: i64 = 10 * 60;
/// How often it is tried again, in seconds.
const READ_EVERY: i64 = 30;
/// Why a try failed whose session did not come up: a new one takes its place then (FR-028).
const NOT_STARTED: &str = "its session did not start";
/// Why a try failed whose pod did not come back: the next one asks for it again, in the same conversation.
const NOT_BACK: &str = "its workspace did not come back";

/// What the last look saw of each session, by the task: only what two looks agree on counts. `None` for a
/// workspace that is gone.
#[derive(Debug, Default)]
pub struct HandOffLooks {
    last: Mutex<BTreeMap<String, Option<Seen>>>,
    settling: Mutex<()>,
    read: Mutex<BTreeMap<String, i64>>,
    /// The try in which the pod of its worker was asked for, by the task. One that is forgotten with a restart
    /// is asked for once more.
    asked: Mutex<BTreeMap<String, u32>>,
}

/// Looks at the worker of each open hand-off. Whether one changed. **Blocking.**
pub fn look(
    env: &SessionsEnv<'_>,
    store: &SqlHandOffsStore,
    looks: &HandOffLooks,
) -> Result<bool, CoordinatorCallError> {
    let open = store.open().map_err(internal)?;
    let last = || looks.last.lock().unwrap_or_else(PoisonError::into_inner);
    let mut asked = looks.asked.lock().unwrap_or_else(PoisonError::into_inner);
    asked.retain(|task, _| open.contains_key(task));
    if open.is_empty() {
        last().clear();
        return Ok(false);
    }
    let queue = &env.queue;
    let units = queue.units.units().map_err(internal)?;
    let board = queue.queue.board(&units).map_err(internal)?;
    let rows = queue.queue.worker_rows().map_err(internal)?;
    let snapshot = env.handle.block_on(env.directory.list());
    let (mut now_seen, mut changed) = (BTreeMap::new(), false);
    for (id, hand_off) in open {
        let Some(task) = board.task(&id) else {
            continue;
        };
        let of_it = |u: &&StoredUnit| Some(u.record.id.as_str()) == task.unit.as_deref();
        let unit = units.iter().find(of_it);
        let session = unit.and_then(|u| u.session_id.as_deref());
        let of_it = |s: &&Session| Some(s.id.as_str()) == session;
        let shown = snapshot.sessions.iter().find(of_it);
        let one = One {
            env,
            store,
            board: &board,
            snapshot: &snapshot,
            task,
            hand_off,
            unit,
            shown,
            at: unit.map_or(Seen::Unknown, |unit| at_prompt(&snapshot, unit, shown)),
        };
        let mut twice = |seen: Option<Seen>| {
            now_seen.insert(id.clone(), seen);
            last().get(&id) == Some(&seen)
        };
        // One that cannot go on holds up no other, and its own time runs on.
        let failed = |error: CoordinatorCallError| {
            tracing::warn!(task = id, code = %error.code, "hand-off not looked at: {}", error.message);
        };
        changed |= match one.look(&rows, &mut twice, &mut asked) {
            Ok(changed) => changed,
            Err(error) => {
                failed(error);
                let waits = one.saw(Observation::Waits);
                waits.map_err(failed).unwrap_or_default()
            }
        };
    }
    *last() = now_seen;
    Ok(changed)
}

/// [`seen`], but a session that asks the user something is in its turn: a text that is typed there would be
/// taken for the answer.
fn at_prompt(snapshot: &Snapshot, unit: &StoredUnit, shown: Option<&Session>) -> Seen {
    match seen(snapshot, unit, shown) {
        Seen::Live { .. } if shown.is_some_and(|s| s.paused_on_user) => Seen::Live { idle: false },
        at => at,
    }
}

/// The hand-off of `unit` is over while its session starts, or runs before it was told anything. A parked
/// unit counts as stopped, so what is still to be stopped is noted. The driver of a pod does it by itself.
pub(super) fn stops_later(
    queue: &QueueEnv<'_>,
    unit: &StoredUnit,
) -> Result<(), CoordinatorCallError> {
    let id = &unit.record.id;
    let rows = queue.queue.worker_rows().map_err(internal)?;
    if unit.is_parked() && !rows.iter().any(|row| row.unit == id.as_str()) {
        queue.queue.stop_later(id, queue.now).map_err(internal)?;
    }
    Ok(())
}

/// One open hand-off.
struct One<'a, 'e> {
    env: &'a SessionsEnv<'e>,
    store: &'a SqlHandOffsStore,
    board: &'a Loaded,
    snapshot: &'a Snapshot,
    task: &'a StoredTask,
    hand_off: HandOff,
    unit: Option<&'a StoredUnit>,
    /// Its session, when it is listed.
    shown: Option<&'a Session>,
    at: Seen,
}

impl One<'_, '_> {
    /// Stores what `seen` makes of it. Whether that changed it, and nobody else did meanwhile.
    fn saw(&self, seen: Observation<'_>) -> Result<bool, CoordinatorCallError> {
        let next = step(self.hand_off.clone(), seen, self.env.queue.now);
        if next == self.hand_off {
            return Ok(false);
        }
        let runs = |u: &&StoredUnit| u.parking.resume_started_at.is_some() || self.at != Seen::Down;
        let given_up = next.state == HandOffState::GivenUp;
        if let Some(unit) = self.unit.filter(|_| given_up).filter(runs) {
            // Before the end is stored: nobody looks at the session after it.
            stops_later(&self.env.queue, unit)?;
        }
        let id = self.task.task.id.as_str();
        let stored = self.store.change(id, &self.hand_off, &next);
        let stored = stored.map_err(internal)?;
        if stored && next.state != self.hand_off.state {
            let why = next.note.as_deref().unwrap_or_default();
            tracing::info!(
                task = id,
                state = next.state.as_str(),
                tries = next.tries,
                why,
                "board: hand-off"
            );
        }
        Ok(stored)
    }

    fn look(
        &self,
        rows: &[WorkerRecord],
        twice: &mut dyn FnMut(Option<Seen>) -> bool,
        asked: &mut BTreeMap<String, u32>,
    ) -> Result<bool, CoordinatorCallError> {
        // Its coordinator closed it, or was removed.
        let live = |u: &&StoredUnit| u.record.state != UnitState::Done;
        let Some(unit) = self.unit.filter(live) else {
            return self.saw(Observation::Lost("its worker was closed"));
        };
        let Some(session) = unit.session_id.as_deref() else {
            return self.saw(Observation::Lost("its worker has no session"));
        };
        let row = rows.iter().find(|row| row.unit == unit.record.id.as_str());
        let leaves = |row: &WorkerRecord| {
            row.over.is_some() || row.state == WorkerState::Releasing || row.is_lost()
        };
        if row.is_some_and(leaves) {
            return self.saw(Observation::Lost("its workspace is gone"));
        }
        // Whatever is still listed of it.
        if let Some(row) = row.filter(|row| row.is_without_pod()) {
            return self.brings_pod_back(unit, row, asked);
        }
        // A held task is left alone (#2956); its try has not begun.
        if self.task.on_hold() {
            return self.saw(Observation::NoRoom);
        }
        let at = self.at;
        if at != Seen::Unknown && workspace_is_lost(self.snapshot, unit, self.shown) {
            let sure = twice(None);
            let gone = Observation::Lost("its workspace is gone");
            return self.saw(if sure { gone } else { Observation::Waits });
        }
        let sure = twice(Some(at));
        if let Some(since) = unit.person_since.filter(|_| at == Seen::Down) {
            // A person's start may still be under way (FR-035). A session of theirs that ended is no longer
            // theirs once the runtime brings it back.
            if !sure || self.env.queue.now - since < RESUME_SECS {
                return self.saw(Observation::Waits);
            }
            let left = self.env.queue.queue.person_left(&unit.record.id, since);
            if !left.map_err(internal)? {
                // They started it anew, or ended it, since the look began.
                return self.saw(Observation::Waits);
            }
        }
        let held = Held {
            task: self.task,
            unit,
            session,
            wants: true,
            owes: false,
            pod: row,
        };
        match self.hand_off.state {
            HandOffState::Due => self.brings_back(&held, sure),
            _ => self.ends(&held, sure),
        }
    }

    /// The prompt was typed: how its turn ends.
    fn ends(&self, h: &Held<'_>, sure: bool) -> Result<bool, CoordinatorCallError> {
        let now = self.env.queue.now;
        let begun = self
            .hand_off
            .prompted_at
            .is_none_or(|at| now - at >= BEGIN_SECS);
        let ended = match self.at {
            Seen::Down if sure => Some("its session ended"),
            Seen::Live { idle: true } if sure && begun && !self.waits(h)? => {
                Some("its turn ended without a report")
            }
            _ => None,
        };
        self.saw(ended.map_or(Observation::Waits, Observation::Failed))
    }

    /// Whether the worker waits for an answer, or something came for it since the prompt: then the end of a
    /// turn is not that of the hand-off. The prompt named what was unread before.
    fn waits(&self, h: &Held<'_>) -> Result<bool, CoordinatorCallError> {
        let env = self.env.queue.message_env();
        let coordinator = &self.task.task.coordinator;
        let all = env.messages.list(coordinator).map_err(internal)?;
        let asks = all.iter().any(|(m, s)| {
            m.message.kind == MessageKind::Question
                && m.message.from_session == h.session
                && s.answered_by.is_none()
                && s.dismissed_at.is_none()
                && s.asker_gone_at.is_none()
        });
        let since = |at: i64| self.hand_off.prompted_at.is_none_or(|asked| at > asked);
        let to_read = all.iter().any(|(m, s)| {
            m.message.to_session.as_deref() == Some(h.session)
                && since(m.created_at)
                && s.acked_at.is_none()
                && s.asker_gone_at.is_none()
        });
        Ok(asks || to_read)
    }

    /// The pod of its worker was given back while the task was open (#2968): it is asked for, and waited for as
    /// long as every place is taken. Its driver tries three times; after that this try has failed.
    fn brings_pod_back(
        &self,
        unit: &StoredUnit,
        row: &WorkerRecord,
        asked: &mut BTreeMap<String, u32>,
    ) -> Result<bool, CoordinatorCallError> {
        let (id, this) = (&self.task.task.id, self.hand_off.tries);
        let comes = row.pod == PodAt::Resuming && row.wanted_since.is_some();
        if comes || row.pod == PodAt::Suspending {
            return self.saw(Observation::Waits);
        }
        if row.by_hand && row.wanted_since.is_some() {
            return self.saw(Observation::NoRoom);
        }
        // One that gave up before was the board's or a person's.
        if row.gave_up() && asked.get(id) == Some(&this) {
            return self.saw(Observation::Failed(NOT_BACK));
        }
        if !self.runs_again(unit)? {
            return self.saw(Observation::Waits);
        }
        if asks_for_pod(&self.env.queue, row)? {
            asked.insert(id.clone(), this);
        }
        Ok(true)
    }

    /// Whether `unit`, whose worker may have failed or been stopped before somebody else merged its work, is
    /// running. Not while another worker has its worktree by now: this one waits for it, as long as a try may
    /// take.
    fn runs_again(&self, unit: &StoredUnit) -> Result<bool, CoordinatorCallError> {
        if unit.record.state == UnitState::Running {
            return Ok(true);
        }
        let units = self.env.queue.units;
        match units.set_state(&unit.record.id, UnitState::Running) {
            Ok(()) => Ok(true),
            Err(UnitError::LiveUnitExists) => Ok(false),
            Err(error) => Err(internal(error)),
        }
    }

    /// The worker is to get its prompt: at once when its session is live and in no turn, else once it was
    /// resumed. A session that did not come up is replaced by a new one in the same workspace.
    fn brings_back(&self, h: &Held<'_>, sure: bool) -> Result<bool, CoordinatorCallError> {
        let at = self.at;
        let (env, id) = (self.env, &h.unit.record.id);
        let (store, now) = (env.queue.queue, env.queue.now);
        let parking = h.unit.parking;
        if let Seen::Live { idle } = at {
            // It was parked a moment ago, and its stop may not show yet.
            let claimed = parking.resume_started_at.is_some() || parking.brief_due;
            let stops = parking.at.is_some_and(|at| now - at < STOP_SECS) && !claimed;
            if !idle || !sure || stops {
                return self.saw(Observation::Waits);
            }
            return self.prompts(h);
        }
        if at == Seen::Unknown || (at == Seen::Down && !sure) {
            return self.saw(Observation::Waits);
        }
        if let Some(claimed) = parking.resume_started_at {
            if now - claimed < RESUME_SECS {
                return self.saw(Observation::Waits);
            }
            if !store.resume_failed(id, claimed).map_err(internal)? {
                return Ok(false);
            }
            return self.saw(Observation::Failed(NOT_STARTED));
        }
        if at == Seen::Starting {
            // Somebody or its daemon starts it.
            return self.saw(Observation::Waits);
        }
        // A pod of its own is there for it alone (#2968).
        if h.pod.is_none() && !(env.room)(&h.unit.daemon) {
            return self.saw(Observation::NoRoom);
        }
        if !self.runs_again(h.unit)? {
            return self.saw(Observation::Waits);
        }
        store.park_unit(id, now).map_err(internal)?;
        if !store.claim_resume(id, now).map_err(internal)? {
            return Ok(false);
        }
        // The conversation cannot go on either when its daemon does not know it any more.
        let gone = self.hand_off.tries > 0 && self.shown.is_none();
        if gone || self.hand_off.note.as_deref() == Some(NOT_STARTED) {
            // One that was made and not stored is not waited for: this is the last try.
            let failures = RESUME_TRIES + LISTED_TRIES;
            replace(env, h, self.snapshot, self.shown, at, failures)?;
        } else {
            let resumed = env.directory.restart_session(&h.unit.daemon, h.session);
            if let Err(error) = env.handle.block_on(resumed) {
                tracing::warn!(task = self.task.task.id, error = %error.message, "board: a session was not resumed for its hand-off");
            }
        }
        Ok(true)
    }

    /// Types the prompt. It is noted first: a worker may report before this process gets on.
    fn prompts(&self, h: &Held<'_>) -> Result<bool, CoordinatorCallError> {
        let (env, id) = (self.env, self.task.task.id.as_str());
        let text = self.prompt(h)?;
        if !self.saw(Observation::Ready)? {
            return Ok(false);
        }
        let sent = env.directory.send_prompt(&h.unit.daemon, h.session, &text);
        if let Err(error) = env.handle.block_on(sent) {
            tracing::warn!(task = id, error = %error.message, "board: a worker was not told of its hand-off");
            // The next look types it, until the time of this try is over.
            let typed = step(self.hand_off.clone(), Observation::Ready, env.queue.now);
            let undone = self.store.change(id, &typed, &self.hand_off);
            undone.map_err(internal)?;
            return Ok(false);
        }
        let unit = &h.unit.record.id;
        env.queue.queue.unpark_unit(unit).map_err(internal)?;
        (env.came_up)(unit.as_str());
        Ok(true)
    }

    fn prompt(&self, h: &Held<'_>) -> Result<String, CoordinatorCallError> {
        let env = self.env;
        let id = self.task.task.id.as_str();
        let handed = (env.flow_of)(id).map_err(internal)?;
        let context = handed
            .as_ref()
            .and_then(|flow| TaskContext::read(&flow.context).ok());
        let no_issue = context.and_then(|context| context.issue).is_none();
        let flow = handed.and_then(|flow| TaskFlow::read(&flow.bundle).ok());
        let spent = match &flow {
            Some(flow) if flow.format == BUNDLE_FORMAT => Some(spent(env, id)?),
            _ => None,
        };
        let index = flow
            .filter(|flow| flow.worker_prompt.form == PromptForm::Replacement)
            .map(|flow| flow.index);
        let coordinator = &self.task.task.coordinator;
        let unread = unread_pointer(&env.queue.message_env(), coordinator, h.session)?;
        let before = if h.unit.parking.brief_due {
            let plan = env.queue.queue.plan(id).map_err(internal)?;
            let plan = plan.map(|(body, _)| body);
            Some(task_so_far(self.task, plan.as_deref(), self.board))
        } else {
            None
        };
        Ok(words(&Words {
            before: before.as_deref(),
            index: index.as_deref(),
            spent: spent.as_deref(),
            no_issue,
            unread: unread.as_ref().map(|pointer| pointer.text.as_str()),
            again: self.hand_off.prompted_at.is_some(),
        }))
    }
}

/// What the task `id` spent up to now: its recorded tokens by kind and the verdicts of its reviews.
fn spent(env: &SessionsEnv<'_>, id: &str) -> Result<String, CoordinatorCallError> {
    let queue = env.queue.queue;
    let subject = Subject {
        kind: SubjectKind::Task,
        id: id.to_owned(),
    };
    let none = (BTreeSet::new(), BTreeMap::new());
    let view = TokenUse::new(Arc::clone(&queue.db))
        .view(&subject, Period::All, None, &none.0, &none.1)
        .map_err(internal)?;
    let tokens = view.filter(|view| view.total.total > 0);
    // The last view of the task, of whichever start: it has the rounds of the earlier ones too.
    let steps = queue.steps().last(id).map_err(internal)?;
    let mut rounds: Vec<(&str, u32)> = Vec::new();
    if let Some((_, _, view)) = &steps {
        for step in view.actions.iter().flat_map(|action| &action.steps) {
            let Some(of) = view.rounds.get(&step.id) else {
                continue;
            };
            rounds.push((&step.name, of.clean + of.changes));
        }
    }
    Ok(spent_line(
        tokens.map(|view| (view.total, view.at_least)),
        &rounds,
    ))
}

/// The line of a comment on the issue; `at_least` when some of the use was not collected.
fn spent_line(tokens: Option<(Figures, bool)>, rounds: &[(&str, u32)]) -> String {
    let tokens = tokens.map_or_else(
        || "not recorded".to_owned(),
        |(of, at_least)| {
            format!(
                "{}input {}, cache write {}, cache read {}, output {}",
                if at_least { "at least " } else { "" },
                of.input,
                of.written,
                of.read,
                of.output
            )
        },
    );
    let total: u32 = rounds.iter().map(|(_, rounds)| rounds).sum();
    let each: Vec<String> = rounds
        .iter()
        .map(|(step, rounds)| format!("{step} {rounds}"))
        .collect();
    let each = if each.is_empty() {
        String::new()
    } else {
        format!(" ({})", each.join(", "))
    };
    format!("Tokens: {tokens}; review rounds: {total}{each}. Before this hand-off.")
}

/// What the prompt of a hand-off depends on.
#[derive(Default)]
struct Words<'a> {
    /// The task so far, for a session that knows nothing of it.
    before: Option<&'a str>,
    /// The table of the flow, for a worker whose instructions have none (FR-017).
    index: Option<&'a str>,
    /// The tokens and review rounds of the task, for a flow of format 2 (#3062 FR-023).
    spent: Option<&'a str>,
    /// The task has no issue: that line goes into the report.
    no_issue: bool,
    /// The line about its unread messages.
    unread: Option<&'a str>,
    /// It was asked before.
    again: bool,
}

fn words(w: &Words<'_>) -> String {
    let mut text = String::new();
    if let Some(before) = w.before {
        text.push_str(before);
        text.push_str(
            "\n\n(You take over this task from an earlier session that worked in this directory.)\n\n",
        );
    }
    text.push_str(
        "Your task is in HANDOFF: its work is merged or reported. One more turn is left, the hand-off: \
         change no code in it. Call \
         `\"$MICOLD_FLOW_PROGRAM\" at done`, then `\"$MICOLD_FLOW_PROGRAM\" next`, and do each step that it \
         gives, as the skill `micold-flow:run-flow` says, until it answers `action done`. Then call the \
         MCP tool `report_hand_off(prs_merged, issue, body, changes_needed?, remaining?)`: whether \
         all your pull requests are merged, whether the issue is `closed`, `open` or `none`, in \
         `changes_needed` what of this task's own scope is still needed (it sends the task back to \
         IMPLEMENT), in `remaining` what else is left; `body` says how you checked each line.",
    );
    let minutes = TRY_SECS / 60;
    text.push_str(&format!(" You have {minutes} minutes."));
    if let Some(spent) = w.spent {
        let into = if w.no_issue {
            "the `body` of your report"
        } else {
            "your comment on the issue"
        };
        text.push_str(&format!(" Put this line into {into} as it is: \"{spent}\""));
    }
    if w.again {
        text.push_str(" You were asked before and did not report: go on where it stopped.");
    }
    if let Some(index) = w.index {
        text.push_str("\n\n");
        text.push_str(index.trim_end());
    }
    if let Some(unread) = w.unread {
        text.push_str("\n\n");
        text.push_str(unread);
    }
    text
}

/// Settles the hand-offs that are over: reads the issue of one that was reported, and tells the coordinator
/// of an issue that is open and of a hand-off that was given up, once. **Blocking**, and GitHub may take
/// its time: a run that finds another at it does nothing.
pub(crate) fn settle(coordination: &CoordinationService) {
    let looks = &coordination.hand_off_looks;
    let _run = match looks.settling.try_lock() {
        Ok(run) => run,
        Err(TryLockError::Poisoned(run)) => run.into_inner(),
        Err(TryLockError::WouldBlock) => return,
    };
    match settle_all(coordination, looks) {
        Ok(true) => coordination.messages_changed(),
        Ok(false) => {}
        Err(error) => {
            tracing::warn!(code = %error.code, "hand-offs not settled: {}", error.message);
        }
    }
}

fn settle_all(
    coordination: &CoordinationService,
    looks: &HandOffLooks,
) -> Result<bool, CoordinatorCallError> {
    let over = coordination.hand_offs.unsettled().map_err(internal)?;
    let mut read = looks.read.lock().unwrap_or_else(PoisonError::into_inner);
    read.retain(|task, _| over.contains_key(task));
    if over.is_empty() {
        return Ok(false);
    }
    let env = coordination.queue_env();
    let mut any = false;
    for (id, hand_off) in over {
        let Some(task) = env.queue.get(&id).map_err(internal)? else {
            continue;
        };
        let issue = issue_of(coordination, &id)?;
        let message = if hand_off.state == HandOffState::GivenUp {
            let preset = preset_next(coordination, &id)?;
            Some(given_up(&task, issue.as_ref(), &hand_off, preset))
        } else {
            if read.get(&id).is_some_and(|at| env.now - at < READ_EVERY) {
                continue;
            }
            read.insert(id.clone(), env.now);
            match left(coordination, &task, issue.as_ref(), &hand_off) {
                Ok(message) => message,
                Err(why) if env.now - hand_off.since < READ_SECS => {
                    tracing::warn!(task = id, why, "the issue of a hand-off was not read");
                    continue;
                }
                Err(why) => {
                    let why = format!("it is not known whether the issue is closed: {why}");
                    Some(left_open(&task, issue.as_ref(), &hand_off, Some(&why)))
                }
            }
        };
        if let Some(unit) = task.unit.as_deref() {
            close_questions_of(&env.message_env(), &task.task.coordinator, unit)?;
            tell_unread(&env, &task, unit)?;
        }
        tell(&env, coordination, &id, message.as_ref())?;
        any = true;
    }
    Ok(any)
}

/// Tells the coordinator what was sent to the worker `unit` of `task` and is unread now that its hand-off
/// is over: nobody reads it any more (SC-007).
fn tell_unread(
    env: &QueueEnv<'_>,
    task: &StoredTask,
    unit: &str,
) -> Result<(), CoordinatorCallError> {
    let menv = env.message_env();
    let coordinator = &task.task.coordinator;
    let all = menv.messages.list(coordinator).map_err(internal)?;
    let is_sent = |m: &NewMessage| {
        m.to_session.is_some()
            && m.unit.as_deref() == Some(unit)
            && (m.kind == MessageKind::Answer
                || m.event_type.as_deref() == Some(SESSION_INPUT_EVENT))
    };
    for (sent, _) in all
        .iter()
        .filter(|(m, s)| is_sent(&m.message) && s.acked_at.is_none())
    {
        let asked = sent.message.reply_to.as_ref();
        let question = all.iter().find(|(m, _)| Some(&m.id) == asked);
        let body = json!({
            "request_id": question.map(|(question, _)| &question.message.request_id),
            "unit": unit,
            "text": sent.message.body,
            "delivery": "undelivered",
            "next": "the task of this worker is finished, and it did not confirm that it read this: for \
                     more work, make a new task",
        });
        let key = format!("unread_at_the_end:{}", sent.id);
        let subject = format!("not read before the task was over: {}", task.task.title);
        let kind = CoordinatorEvent::AnswerUndelivered;
        let body = body.to_string();
        let (_, pointer) =
            store_event_about(&menv, coordinator, Some(unit), &key, kind, &subject, &body)?;
        env.outbox.park(env.now, pointer);
    }
    Ok(())
}

fn tell(
    env: &QueueEnv<'_>,
    coordination: &CoordinationService,
    id: &str,
    message: Option<&NewMessage>,
) -> Result<(), CoordinatorCallError> {
    let stored = coordination.hand_offs.settle(id, message, env.now);
    if let Some(stored) = stored.map_err(internal)? {
        let pointers = pointers_of(&env.message_env(), &[stored])?;
        env.outbox.park(env.now, pointers);
    }
    Ok(())
}

/// The issue of `task`, by its name on GitHub, as it was at the start.
fn issue_of(
    coordination: &CoordinationService,
    task: &str,
) -> Result<Option<ContextIssue>, CoordinatorCallError> {
    let flow = coordination.flows.get(task).map_err(internal)?;
    let context = flow.and_then(|flow| TaskContext::read(&flow.context).ok());
    Ok(context.and_then(|context| context.issue))
}

/// What the coordinator is told of a hand-off that was reported: that the issue is open, or what the report
/// names as left although it is closed. Nothing when neither holds. `Err` says why GitHub did not say.
fn left(
    coordination: &CoordinationService,
    task: &StoredTask,
    issue: Option<&ContextIssue>,
    hand_off: &HandOff,
) -> Result<Option<NewMessage>, String> {
    let is_left = match issue {
        Some(issue) => is_open(coordination, &task.task.project, issue)?,
        None => hand_off.outcome == Some(HandOffOutcome::Left),
    };
    if is_left {
        return Ok(Some(left_open(task, issue, hand_off, None)));
    }
    let remaining = task.handoff.as_ref().map(|g| g.report.remaining.as_slice());
    let remaining = remaining.filter(|left| !left.is_empty());
    Ok(remaining.map(|left| work_left(task, issue, hand_off, left)))
}

fn work_left(
    task: &StoredTask,
    issue: Option<&ContextIssue>,
    hand_off: &HandOff,
    remaining: &[String],
) -> NewMessage {
    let next = "the task stays Done, its issue is closed and its worker is too: see to what is \
                remaining, for more work with a new task";
    let body = json!({
        "task": task.task.id,
        "title": task.task.title,
        "project": task.task.project,
        "issue": named(issue),
        "remaining": remaining,
        "report": hand_off.note,
        "next": next,
    });
    let subject = format!("work left: {}", task.task.title);
    let kind = CoordinatorEvent::WorkLeft;
    said(task, kind, &subject, &body.to_string())
}

/// Whether `issue` is open on GitHub, read with the token of `project` for its repository.
fn is_open(
    coordination: &CoordinationService,
    project: &str,
    issue: &ContextIssue,
) -> Result<bool, String> {
    let url = format!("https://github.com/{}", issue.repository);
    let repo = GithubRepo::from_remote_url(&url).ok_or("its repository has no name on GitHub")?;
    let token = coordination
        .tokens()
        .resolve_for_repository(project, Some(&url));
    let Ok(crate::trackers::tokens::ChosenToken::Token { value, .. }) = token else {
        return Err("there is no GitHub token for its repository".to_owned());
    };
    let path = format!(
        "repos/{}/{}/issues/{}",
        repo.owner(),
        repo.name(),
        issue.number
    );
    match HttpGh::new(&coordination.github_api(), value).send("GET", &path, None) {
        Ok((200, body)) => match body["state"].as_str() {
            Some(state) => Ok(state != "closed"),
            None => Err("GitHub's answer has no state".to_owned()),
        },
        Ok((status, _)) => Err(format!("GitHub answered {status}")),
        Err(_) => Err("GitHub did not answer".to_owned()),
    }
}

fn named(issue: Option<&ContextIssue>) -> Option<String> {
    issue.map(|issue| format!("{}#{}", issue.repository, issue.number))
}

fn left_open(
    task: &StoredTask,
    issue: Option<&ContextIssue>,
    hand_off: &HandOff,
    unknown: Option<&str>,
) -> NewMessage {
    let next =
        "the task stays Done and its worker is closed: see to what is left, for more work with \
                a new task, and close the issue once nothing is";
    let mut body = json!({
        "task": task.task.id,
        "title": task.task.title,
        "project": task.task.project,
        "issue": named(issue),
        "outcome": hand_off.outcome.map(HandOffOutcome::as_str),
        "report": hand_off.note,
        "unknown": unknown,
        "next": next,
    });
    // What the report names as left stands here too: [`work_left`] is not sent beside this.
    let remaining = task.handoff.as_ref().map(|g| g.report.remaining.as_slice());
    if let Some(left) = remaining.filter(|left| !left.is_empty()) {
        body["remaining"] = json!(left);
    }
    let subject = format!("left open: {}", task.task.title);
    said(
        task,
        CoordinatorEvent::IssueLeftOpen,
        &subject,
        &body.to_string(),
    )
}

/// What the preset of the task has its coordinator do after a hand-off of its flow that was given up
/// (#3062 FR-007): the text of `given_up` for the flow that was chosen.
fn preset_next(
    coordination: &CoordinationService,
    task: &str,
) -> Result<Option<String>, CoordinatorCallError> {
    let flow = coordination.flows.get(task).map_err(internal)?;
    let texts = flow
        .and_then(|flow| TaskFlow::read(&flow.bundle).ok())
        .and_then(|flow| flow.given_up);
    let Some(mut texts) = texts else {
        return Ok(None);
    };
    let env = coordination.queue_env();
    let steps = env.queue.steps().last(task).map_err(internal)?;
    let chosen = steps.and_then(|(_, _, view)| view.flow);
    Ok(chosen.and_then(|chosen| texts.remove(&chosen)))
}

fn given_up(
    task: &StoredTask,
    issue: Option<&ContextIssue>,
    hand_off: &HandOff,
    preset: Option<String>,
) -> NewMessage {
    let general = "the task stays Done and its worker is closed: check the acceptance lines on the \
                   default branch yourself, comment them on the issue and close it, or make a new task";
    let next = preset.unwrap_or_else(|| general.to_owned());
    let body = json!({
        "task": task.task.id,
        "title": task.task.title,
        "project": task.task.project,
        "issue": named(issue),
        "reason": hand_off.note,
        "tries": hand_off.tries,
        "next": next,
    });
    let subject = format!("hand-off not finished: {}", task.task.title);
    said(
        task,
        CoordinatorEvent::HandOffGivenUp,
        &subject,
        &body.to_string(),
    )
}

fn said(task: &StoredTask, kind: CoordinatorEvent, subject: &str, body: &str) -> NewMessage {
    let key = format!("{}:{}", kind.as_str(), task.task.id);
    let unit = task.unit.as_deref();
    event(&task.task.coordinator, unit, &key, kind, subject, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prompt_names_the_program_and_the_report_and_only_what_applies() {
        let plain = words(&Words::default());
        for part in [
            "$MICOLD_FLOW_PROGRAM\" at done",
            "report_hand_off(",
            "30 minutes",
        ] {
            assert!(plain.contains(part), "{part}: {plain}");
        }
        assert!(!plain.contains("asked before") && !plain.contains("take over"));
        let all = words(&Words {
            before: Some("the brief"),
            index: Some("| the table |\n"),
            spent: None,
            no_issue: false,
            unread: Some("2 messages"),
            again: true,
        });
        assert!(all.starts_with("the brief\n\n(You take over"), "{all}");
        let ends = "go on where it stopped.\n\n| the table |\n\n2 messages";
        assert!(all.ends_with(ends), "{all}");
    }

    /// FR-023: the tokens by kind and the review rounds, as they go into the comment on the issue.
    #[test]
    fn the_line_of_what_a_task_spent_names_the_kinds_and_the_rounds() {
        let tokens = Figures {
            input: 12,
            written: 340,
            read: 5600,
            output: 78,
            total: 6030,
            ..Figures::default()
        };
        let rounds = [("review-plan", 1), ("review", 3)];
        assert_eq!(
            spent_line(Some((tokens, false)), &rounds),
            "Tokens: input 12, cache write 340, cache read 5600, output 78; review rounds: 4 \
             (review-plan 1, review 3). Before this hand-off."
        );
        let at_least = spent_line(Some((tokens, true)), &[]);
        assert_eq!(
            at_least,
            "Tokens: at least input 12, cache write 340, cache read 5600, output 78; review rounds: 0. \
             Before this hand-off."
        );
        assert_eq!(
            spent_line(None, &[("review", 1)]),
            "Tokens: not recorded; review rounds: 1 (review 1). Before this hand-off."
        );

        let text = words(&Words {
            spent: Some("Tokens: not recorded."),
            ..Words::default()
        });
        let asks = "30 minutes. Put this line into your comment on the issue as it is: \
                    \"Tokens: not recorded.\"";
        assert!(text.ends_with(asks), "{text}");
        assert!(!words(&Words::default()).contains("Put this line"));
        // Without an issue there is no comment to put it into.
        let text = words(&Words {
            spent: Some("Tokens: not recorded."),
            no_issue: true,
            ..Words::default()
        });
        let asks =
            "Put this line into the `body` of your report as it is: \"Tokens: not recorded.\"";
        assert!(text.ends_with(asks), "{text}");
    }
}
