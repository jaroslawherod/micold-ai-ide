//! The coordinator message service (#2778 M3, FR-030..FR-039): the messaging tools a worker or a
//! coordinator calls through the orchestrator, the user's answer, and the pointers a stored
//! message types into its reader's session (FR-034, FR-035). Runs over any [`MessageStore`] and
//! [`UnitStore`], so the rules are tested on the in-memory stores; the caller delivers the
//! returned [`Pointer`]s (data-model.md, *Pointer rule*).

use micold_core::coordination::child_state::{
    child_state, on_session_end, ChildFacts, ChildState, LatestDone,
};
use micold_core::coordination::coordinator_pod::PodState;
use micold_core::coordination::message::{clipped, question_status};
use micold_core::coordination::message::{
    inbox, needs_pointer, pointer_text, validate, AnswerRefusal, AnsweredBy, Inbox, Insert,
    MessageError, MessageKind, MessageState, MessageStore, NewMessage, Outcome, PrRef, StatePatch,
    StoredMessage,
};
use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::coordination::wake::{self, CoordinatorEvent};
use micold_core::coordination::worker_pod::{WorkerRecord, WorkerState};
use micold_core::fleet::store::{CoordinatorStore, UnitStore};
use micold_core::platform::client_api::messages::{
    Answerer, ChildPr, ChildRow, QuestionRow, QuestionStatus, CHILDREN_PAGE,
};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};

use super::operations::auto_start::start_tick;
use super::operations::{
    answer_go_ahead, answer_question, ask_coordinator, close_unit, dismiss_question,
    escalate_question, read_inbox, record_parent_input, report_done,
};
use super::queue::QueueEnv;

/// The tools this service answers (contracts/mcp-tools.md, *Messaging tools*).
pub const MESSAGE_TOOLS: &[&str] = &[
    "ask_coordinator",
    "report_done",
    "read_inbox",
    "answer_question",
    "escalate_question",
    "close_unit",
];

/// The `event_type` of the runtime's own question to the user about checks that failed too often
/// (#2814 FR-035): only the user answers it.
pub const BOUNCE_QUESTION: &str = "bounce_limit";

/// The `event_type` of the runtime's own question to the user whether the worker of a held item fixes
/// its failed checks and conflicts (#3072 FR-013): only the user answers it, and only the board closes
/// it.
pub const GO_AHEAD_QUESTION: &str = "go_ahead";

/// The `event_type` of a coordinator's proposal to change how the workers of a project run (#2996
/// FR-008): only the user answers it, and only by `answer_worker_proposal`.
pub const WORKER_SETTING: &str = "worker_setting";

/// The answer the user picks when the worker goes on; free text is an answer too (BUG-2936).
pub const BOUNCE_GO_ON: &str = "Go on";

/// Where the user answers a question that only the user answers (BUG-2936): the runtime hears of no
/// answer that a coordinator got in its own session.
pub const USER_ANSWERS_AT: &str =
    "only the user answers it, on this coordinator's page in the Micold client, under Chat or Needs \
     you: tell the user where. Do not ask it in the chat or with AskUserQuestion, that answer does \
     not reach the runtime";

/// Whether only the user answers `question`.
pub(super) fn user_only(question: &NewMessage) -> bool {
    question.event_type.as_deref() == Some(BOUNCE_QUESTION)
        || is_go_ahead(question)
        || is_proposal(question)
}

/// Whether `question` asks for the user's go-ahead.
pub(super) fn is_go_ahead(question: &NewMessage) -> bool {
    question.event_type.as_deref() == Some(GO_AHEAD_QUESTION)
}

/// Whether `question` is a proposal to change a worker setting.
pub(super) fn is_proposal(question: &NewMessage) -> bool {
    question.event_type.as_deref() == Some(WORKER_SETTING)
}

/// Who calls.
#[derive(Debug, Clone)]
pub enum Caller {
    /// A coordinator's session.
    Coordinator {
        /// The coordinator's id.
        id: String,
        /// Its session.
        session: String,
    },
    /// A worker's session, by its running unit.
    Worker {
        /// The unit the session runs as.
        unit: Box<StoredUnit>,
        /// The session.
        session: String,
    },
}

/// A pointer to type into a reader's session: `session` `None` is the coordinator's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pointer {
    /// The coordinator the message belongs to.
    pub coordinator: String,
    /// The reading worker's session, or `None` for the coordinator's.
    pub session: Option<String>,
    /// The line to type.
    pub text: String,
}

/// What the service runs over.
pub struct MessageEnv<'a> {
    /// Where messages live.
    pub messages: &'a dyn MessageStore,
    /// The units.
    pub units: &'a dyn UnitStore,
    /// Unix seconds now.
    pub now: i64,
}

pub(super) fn refusal(code: &str, message: impl Into<String>) -> CoordinatorCallError {
    CoordinatorCallError::new(code, message)
}

pub(super) fn internal(error: impl std::fmt::Display) -> CoordinatorCallError {
    tracing::warn!(%error, "coordinator message store failed");
    refusal(
        "internal",
        "the orchestrator could not read or write its messages",
    )
}

pub(super) fn not_found(what: &str) -> CoordinatorCallError {
    refusal("not_found", format!("no such {what}"))
}

pub(super) fn message_error(error: MessageError) -> CoordinatorCallError {
    match error {
        MessageError::TooLarge => refusal(
            "too_large",
            "the subject is over 200 bytes or the body over 16 KiB",
        ),
        MessageError::Empty => refusal("invalid_argument", "subject must not be blank"),
        MessageError::InvalidPr => {
            refusal("invalid_argument", "a pull request number is 1 or more")
        }
    }
}

pub(super) fn answer_refusal(refused: AnswerRefusal, answer: Option<&str>) -> CoordinatorCallError {
    match refused {
        AnswerRefusal::AlreadyAnswered(by, _) => refusal(
            "already_answered",
            format!(
                "answered first by {}: {}",
                by.to_text(),
                answer.unwrap_or_default()
            ),
        ),
        AnswerRefusal::Closed => {
            refusal("question_closed", "the asker is gone or it was dismissed")
        }
    }
}

fn str_arg<'a>(args: &'a Value, name: &str) -> Option<&'a str> {
    args.get(name).and_then(Value::as_str)
}

fn required<'a>(args: &'a Value, name: &str) -> Result<&'a str, CoordinatorCallError> {
    str_arg(args, name)
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| {
            refusal(
                "invalid_argument",
                format!("{name} must be one non-empty string"),
            )
        })
}

pub(super) fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Store `message` and, when it is new and its reader has to be told now, return the pointer (FR-034,
/// FR-035; for a coordinator #3230 FR-006).
pub(super) fn store(
    env: &MessageEnv<'_>,
    message: NewMessage,
) -> Result<(StoredMessage, Option<Pointer>), CoordinatorCallError> {
    validate(&message).map_err(message_error)?;
    let stored = match env.messages.insert(message, env.now).map_err(internal)? {
        Insert::New(stored) => stored,
        Insert::Replay(stored) => return Ok((stored, None)),
        Insert::Mismatch => {
            return Err(refusal(
                "request_mismatch",
                "the request id was used before with other input",
            ))
        }
    };
    let pointer = pointers_of(env, std::slice::from_ref(&stored))?.pop();
    Ok((stored, pointer))
}

/// The pointers that tell of the messages `new`, which one transaction stored: one for each reader,
/// and none for a reader that has one outstanding for an earlier message. A worker's is marked
/// outstanding. A coordinator's is one when a line is due (`wake::first_line`), and nothing is marked
/// before `coordinator_wakes::type_line` typed it.
pub(super) fn pointers_of(
    env: &MessageEnv<'_>,
    new: &[StoredMessage],
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let mut pointers = Vec::new();
    let reader = |m: &StoredMessage| (m.message.coordinator.clone(), m.message.to_session.clone());
    for (n, stored) in new.iter().enumerate() {
        if !new[..n].iter().any(|m| reader(m) == reader(stored)) {
            pointers.extend(pointer_of(env, stored, new)?);
        }
    }
    Ok(pointers)
}

/// The pointer for `stored` and the others of `new` to its reader.
fn pointer_of(
    env: &MessageEnv<'_>,
    stored: &StoredMessage,
    new: &[StoredMessage],
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let coordinator = stored.message.coordinator.clone();
    let reader = stored.message.to_session.clone();
    let all = env.messages.list(&coordinator).map_err(internal)?;
    if reader.is_none() {
        return Ok(wake::first_line(&all, env.now).then(|| Pointer {
            text: pointer_text(inbox(&all, None).len()),
            coordinator,
            session: None,
        }));
    }
    let others: Vec<&MessageState> = all
        .iter()
        .filter(|(m, _)| m.message.to_session == reader && new.iter().all(|n| n.id != m.id))
        .map(|(_, s)| s)
        .collect();
    if !needs_pointer(others) {
        return Ok(None);
    }
    let patch = StatePatch {
        pointer_pending: Some(true),
        ..Default::default()
    };
    env.messages.patch(&stored.id, &patch).map_err(internal)?;
    let count = inbox(&all, reader.as_deref()).len().max(1);
    Ok(Some(Pointer {
        coordinator,
        session: reader,
        text: pointer_text(count),
    }))
}

/// The pointer that the event `stored` before still lacks while it is unread, as when the step that
/// makes it failed after the event was stored.
pub(super) fn pointer_again(
    env: &MessageEnv<'_>,
    (stored, state): &(StoredMessage, MessageState),
) -> Result<Option<Pointer>, CoordinatorCallError> {
    if state.pointer_pending || state.acked_at.is_some() {
        return Ok(None);
    }
    pointer_of(env, stored, std::slice::from_ref(stored))
}

/// Store a runtime event of `event_type` for `coordinator`'s own session under `request_id` (its
/// transition key, so a replay stores nothing twice; #2778 M5, M6), and the pointer to type when it
/// is new and the coordinator has none outstanding.
pub fn store_event(
    env: &MessageEnv<'_>,
    coordinator: &str,
    request_id: &str,
    event_type: CoordinatorEvent,
    subject: &str,
    body: &str,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    Ok(store_event_about(
        env,
        coordinator,
        None,
        request_id,
        event_type,
        subject,
        body,
    )?
    .1)
}

/// [`store_event`] about `unit` (#2778 M6, FR-073): the stored event and its pointer.
pub fn store_event_about(
    env: &MessageEnv<'_>,
    coordinator: &str,
    unit: Option<&str>,
    request_id: &str,
    event_type: CoordinatorEvent,
    subject: &str,
    body: &str,
) -> Result<(StoredMessage, Option<Pointer>), CoordinatorCallError> {
    let event = event(coordinator, unit, request_id, event_type, subject, body);
    store(env, event)
}

/// [`store_event_about`] for the session `to_session` of a worker.
#[allow(clippy::too_many_arguments)]
pub fn store_worker_event(
    env: &MessageEnv<'_>,
    coordinator: &str,
    to_session: &str,
    unit: Option<&str>,
    request_id: &str,
    event_type: &str,
    subject: &str,
    body: &str,
) -> Result<(StoredMessage, Option<Pointer>), CoordinatorCallError> {
    let event = worker_event(
        coordinator,
        Some(to_session),
        unit,
        request_id,
        event_type,
        subject,
        body,
    );
    store(env, event)
}

/// A runtime event for a coordinator's inbox, as [`store_event_about`] stores it.
pub(super) fn event(
    coordinator: &str,
    unit: Option<&str>,
    request_id: &str,
    event_type: CoordinatorEvent,
    subject: &str,
    body: &str,
) -> NewMessage {
    runtime_message(
        coordinator,
        None,
        unit,
        request_id,
        event_type.as_str(),
        subject,
        body,
    )
}

/// A runtime event that is none of a coordinator's inbox, and so has no class: one for a worker's
/// session, or what the question to the user about a worker setting is built on.
pub(super) fn worker_event(
    coordinator: &str,
    to_session: Option<&str>,
    unit: Option<&str>,
    request_id: &str,
    event_type: &str,
    subject: &str,
    body: &str,
) -> NewMessage {
    runtime_message(
        coordinator,
        to_session,
        unit,
        request_id,
        event_type,
        subject,
        body,
    )
}

/// What both forms of a runtime event are built with.
fn runtime_message(
    coordinator: &str,
    to_session: Option<&str>,
    unit: Option<&str>,
    request_id: &str,
    event_type: &str,
    subject: &str,
    body: &str,
) -> NewMessage {
    NewMessage {
        coordinator: coordinator.to_owned(),
        kind: MessageKind::Event,
        from_session: micold_core::coordination::message::RUNTIME_SENDER.to_owned(),
        to_session: to_session.map(str::to_owned),
        unit: unit.map(str::to_owned),
        request_id: request_id.to_owned(),
        reply_to: None,
        subject: clipped(
            subject,
            micold_core::coordination::message::MAX_SUBJECT_BYTES,
        )
        .to_owned(),
        body: clipped(body, micold_core::coordination::message::MAX_BODY_BYTES).to_owned(),
        options: vec![],
        outcome: None,
        prs: vec![],
        event_type: Some(event_type.to_owned()),
    }
}

/// Stores the runtime's question to the user about the failed checks of `unit`'s item (#2814 FR-035)
/// under `request_id`, escalated from the start. The answer goes to `session`, the worker's. The
/// pointer tells the coordinator.
pub(crate) fn ask_bounces(
    env: &MessageEnv<'_>,
    coordinator: &str,
    session: &str,
    unit: &str,
    request_id: &str,
    subject: &str,
    body: &str,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let question = NewMessage {
        coordinator: coordinator.to_owned(),
        kind: MessageKind::Question,
        from_session: session.to_owned(),
        to_session: None,
        unit: Some(unit.to_owned()),
        request_id: request_id.to_owned(),
        reply_to: None,
        subject: clipped(
            subject,
            micold_core::coordination::message::MAX_SUBJECT_BYTES,
        )
        .to_owned(),
        body: clipped(body, micold_core::coordination::message::MAX_BODY_BYTES).to_owned(),
        options: vec![BOUNCE_GO_ON.to_owned()],
        outcome: None,
        prs: vec![],
        event_type: Some(BOUNCE_QUESTION.to_owned()),
    };
    let (stored, pointer) = store(env, question)?;
    // Also when it was stored before: a crash may have left it unescalated.
    let patch = StatePatch {
        escalated_at: Some(env.now),
        ..Default::default()
    };
    env.messages.patch(&stored.id, &patch).map_err(internal)?;
    Ok(pointer)
}

/// The pointer that tells `session`, a worker of `coordinator`, of its unread messages; none when it
/// has none.
pub fn unread_pointer(
    env: &MessageEnv<'_>,
    coordinator: &str,
    session: &str,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let all = env.messages.list(coordinator).map_err(internal)?;
    let count = inbox(&all, Some(session)).len();
    Ok((count > 0).then(|| Pointer {
        coordinator: coordinator.to_owned(),
        session: Some(session.to_owned()),
        text: pointer_text(count),
    }))
}

fn row(message: &StoredMessage) -> Value {
    let m = &message.message;
    json!({
        "id": message.id,
        "kind": m.kind.as_str(),
        "request_id": m.request_id,
        "from": m.from_session,
        "unit": m.unit,
        "subject": m.subject,
        "body": m.body,
        "options": m.options,
        "outcome": m.outcome.map(Outcome::as_str),
        "prs": m.prs,
        "type": m.event_type,
        "created_at": message.created_at,
    })
}

/// The request id an answer row is read under: its question's, the one the asker gave (an answer
/// is stored as `reply:<question id>`, which the asker never saw).
fn asked_request_id<'a>(
    all: &'a [(StoredMessage, MessageState)],
    answer: &'a StoredMessage,
) -> &'a str {
    all.iter()
        .find(|(m, _)| Some(&m.id) == answer.message.reply_to.as_ref())
        .map_or(answer.message.request_id.as_str(), |(q, _)| {
            q.message.request_id.as_str()
        })
}

pub(super) fn inbox_value(
    all: &[(StoredMessage, MessageState)],
    listed: &Inbox,
    coordinator: bool,
) -> Value {
    let rows = |list: &[StoredMessage]| list.iter().map(row).collect::<Vec<_>>();
    let answers = |list: &[StoredMessage]| {
        list.iter()
            .map(|a| {
                let mut value = row(a);
                value["request_id"] = json!(asked_request_id(all, a));
                value
            })
            .collect::<Vec<_>>()
    };
    if !coordinator {
        return json!({ "answers": answers(&listed.answers), "events": rows(&listed.events) });
    }
    let notices: Vec<Value> = listed
        .notices
        .iter()
        .map(|answer| {
            let question = all
                .iter()
                .find(|(m, _)| Some(&m.id) == answer.message.reply_to.as_ref());
            json!({
                "id": answer.id,
                "request_id": asked_request_id(all, answer),
                "question": question.map(|(q, _)| q.message.subject.clone()),
                "answer": answer.message.body,
                "answered_by": question.and_then(|(_, s)| s.answered_by.as_ref().map(AnsweredBy::to_text)),
            })
        })
        .collect();
    let questions: Vec<Value> = listed
        .questions
        .iter()
        .map(|q| {
            let mut value = row(q);
            let escalated = all
                .iter()
                .any(|(m, s)| m.id == q.id && s.escalated_at.is_some());
            value["escalated"] = json!(escalated);
            if user_only(&q.message) {
                value["user_only"] = json!(true);
                value["next"] = json!(USER_ANSWERS_AT);
            }
            value
        })
        .collect();
    json!({
        "questions": questions,
        "dones": rows(&listed.dones),
        "events": rows(&listed.events),
        "notices": notices,
    })
}

/// The question `request_id` of `coordinator`, with its state.
pub fn find_question(
    env: &MessageEnv<'_>,
    coordinator: &str,
    request_id: &str,
) -> Result<(StoredMessage, MessageState), CoordinatorCallError> {
    env.messages
        .list(coordinator)
        .map_err(internal)?
        .into_iter()
        .find(|(m, _)| {
            m.message.kind == MessageKind::Question && m.message.request_id == request_id
        })
        .ok_or_else(|| not_found("question"))
}

/// The text of the answer to `question`, if one is stored.
pub fn answer_text(all: &[(StoredMessage, MessageState)], question: &str) -> Option<String> {
    all.iter()
        .find(|(m, _)| {
            m.message.kind == MessageKind::Answer && m.message.reply_to.as_deref() == Some(question)
        })
        .map(|(m, _)| m.message.body.clone())
}

/// Close every open question of `coordinator` `asker gone` and move its running units to `done`
/// (FR-036, US7 s2): the coordinator was removed.
pub fn close_coordinator(
    env: &MessageEnv<'_>,
    coordinator: &str,
) -> Result<(), CoordinatorCallError> {
    close_questions(env, coordinator, |_| true)?;
    for unit in env.units.units().map_err(internal)? {
        if unit.record.coordinator.as_str() == coordinator
            && unit.record.state == UnitState::Running
        {
            env.units
                .set_state(&unit.record.id, UnitState::Done)
                .map_err(internal)?;
        }
    }
    Ok(())
}

/// A worker's session ended (FR-026, FR-036): its open questions close `asker gone`, and its unit
/// takes `fallback` unless it already reported done. The state recorded, if any.
pub fn session_ended(
    env: &MessageEnv<'_>,
    unit: &StoredUnit,
    fallback: UnitState,
) -> Result<Option<UnitState>, CoordinatorCallError> {
    let coordinator = unit.record.coordinator.as_str();
    let unit_id = unit.record.id.as_str();
    close_questions_of(env, coordinator, unit_id)?;
    let has_done = env
        .messages
        .list(coordinator)
        .map_err(internal)?
        .iter()
        .any(|(m, _)| {
            m.message.kind == MessageKind::Done && m.message.unit.as_deref() == Some(unit_id)
        });
    let next = on_session_end(unit.record.state, has_done, fallback);
    if let Some(state) = next {
        env.units
            .set_state(&unit.record.id, state)
            .map_err(internal)?;
    }
    Ok(next)
}

/// The sessions `snapshot` shows as not running on a reachable daemon: a worker whose process
/// exited by itself (a session of an offline daemon is unknown, not ended, and one that is being
/// started may still show how its last process ended, #3095). One listing may catch a session
/// between two processes: [`LostWatch::stopped`] confirms it.
pub fn stopped_sessions(
    snapshot: &micold_core::platform::client_api::messages::Snapshot,
) -> Vec<String> {
    use micold_core::platform::client_api::messages::{ProcessState, SessionState};
    snapshot
        .sessions
        .iter()
        .filter(|s| s.reachable && s.state == SessionState::Stopped)
        .filter(|s| s.process != ProcessState::Starting)
        .map(|s| s.id.clone())
        .collect()
}

/// Settle every `running` unit whose session is in `stopped` as [`session_ended`] does (FR-026,
/// FR-036): its questions close `asker gone`, and it goes `stopped` unless it reported done. One of
/// `needed` goes `stopped` in any case: its item came back after that report (#2814 FR-036). The
/// units whose state changed.
pub fn settle_exited(
    env: &MessageEnv<'_>,
    stopped: &[String],
    needed: &std::collections::BTreeSet<String>,
) -> Result<Vec<String>, CoordinatorCallError> {
    let mut changed = Vec::new();
    for unit in env.units.units().map_err(internal)? {
        // A parked session is stopped on purpose (#2814 FR-031).
        let ended = unit.record.state == UnitState::Running
            && !unit.is_parked()
            && unit
                .session_id
                .as_ref()
                .is_some_and(|s| stopped.contains(s));
        if !ended {
            continue;
        }
        let mut settled = session_ended(env, &unit, UnitState::Stopped)?.is_some();
        if !settled && needed.contains(unit.record.id.as_str()) {
            env.units
                .set_state(&unit.record.id, UnitState::Stopped)
                .map_err(internal)?;
            settled = true;
        }
        if settled {
            changed.push(unit.record.id.as_str().to_owned());
        }
    }
    Ok(changed)
}

/// [`settle_exited`] as the exit watch runs it: an end is a capacity transition, whether or not a
/// place in a phase opens (#2958). The units whose state changed.
pub fn settle_ended(
    env: &super::queue::QueueEnv<'_>,
    stopped: &[String],
) -> Result<Vec<String>, CoordinatorCallError> {
    let needed = super::board_sessions::needed_units(env)?;
    let changed = settle_exited(&env.message_env(), stopped, &needed)?;
    if !changed.is_empty() {
        env.queue.bump_capacity().map_err(internal)?;
    }
    Ok(changed)
}

/// How often [`watch_worker_exits`] looks for a capacity change (research R18): a coordinator
/// running again, a daemon coming or going, a selection changing. Within SC-009's 5 s.
const CAPACITY_WATCH: std::time::Duration = std::time::Duration::from_secs(2);

/// How often the pointers that were not typed are tried again, and the coordinators looked at.
const PARKED_RETRY: std::time::Duration = std::time::Duration::from_secs(1);

/// Every how many [`CAPACITY_WATCH`] ticks the exit watch lists the directory, while a worker runs.
const EXIT_EVERY: u32 = 5;

/// How long an offline daemon may stay away before its sessions count as lost: as long as its
/// routes wait for it. A provisioned one too: its pod is made again, with its volume, after a slow
/// pull or a rollout of the whole stack (#2823).
const AWAY_SECS: i64 = micold_core::fleet::resume::RESUME_WINDOW.as_secs() as i64;

/// How long an offline daemon that holds several workers may stay away before their coordinator is
/// told, in seconds (#2995 FR-038): as long as a worker in a pod of its own.
const UNREACHABLE_SECS: i64 = 180;

/// The sessions each daemon that was asked and answered holds, by daemon id.
pub type Answers = std::collections::BTreeMap<String, std::collections::BTreeSet<String>>;

/// What the exit watch remembers between looks to tell a lost session from one it cannot see for
/// a moment (#2823).
#[derive(Debug, Default)]
pub struct LostWatch {
    /// The sessions missing on the previous look.
    missing: std::collections::BTreeSet<String>,
    /// The sessions listed stopped on the previous look (#3095).
    stopped: std::collections::BTreeSet<String>,
    /// Since when each daemon is offline, as this process watched it: a restart starts again.
    away: std::collections::BTreeMap<String, i64>,
    /// The same for one without a record that a worker runs on (#2904).
    gone: std::collections::BTreeMap<String, i64>,
    /// The daemons waited for without a limit while offline (BUG-2829).
    kept: std::collections::BTreeSet<String>,
}

/// The `running` units whose session `snapshot` does not hold on a reachable daemon.
fn unseen<'a>(
    snapshot: &'a micold_core::platform::client_api::messages::Snapshot,
    units: &'a [StoredUnit],
) -> impl Iterator<Item = (&'a str, &'a str)> {
    units
        .iter()
        .filter(|u| u.record.state == UnitState::Running && !u.is_parked())
        .filter_map(|u| Some((u.daemon.as_str(), u.session_id.as_deref()?)))
        .filter(|(_, s)| !snapshot.sessions.iter().any(|x| x.reachable && x.id == *s))
}

impl LostWatch {
    /// From now on `daemons` never count as gone for being offline (BUG-2829: those with an instance,
    /// under `provisioner.crd.onUnlinked: keep`); any other does, past [`AWAY_SECS`].
    pub fn keep(&mut self, daemons: std::collections::BTreeSet<String>) {
        self.kept = daemons;
    }

    /// Those of the `listed` stopped sessions that the look before listed too: a restart stops a
    /// session before its next start is queued, and that is no exit (#3095).
    pub fn stopped(&mut self, listed: Vec<String>) -> Vec<String> {
        let before = std::mem::replace(&mut self.stopped, listed.iter().cloned().collect());
        listed.into_iter().filter(|s| before.contains(s)).collect()
    }

    /// The sessions of `running` units that are lost at `now` (#2823): absent on two looks in a
    /// row from what their online daemon `answered` (ended from a window, or its volume is new) or
    /// with their daemon's record gone, or on a daemon offline for over [`AWAY_SECS`] that is not
    /// [kept](Self::keep). An online
    /// daemon with no answer tells nothing, nor does one briefly offline or waiting for an update.
    pub fn look(
        &mut self,
        snapshot: &micold_core::platform::client_api::messages::Snapshot,
        units: &[StoredUnit],
        answered: &Answers,
        now: i64,
    ) -> std::collections::BTreeSet<String> {
        use micold_core::platform::client_api::messages::DaemonStatus;
        let earlier = std::mem::take(&mut self.away);
        let was_gone = std::mem::take(&mut self.gone);
        let before = std::mem::take(&mut self.missing);
        let mut lost = std::collections::BTreeSet::new();
        let offline = |d: &&micold_core::platform::client_api::messages::Daemon| {
            d.status == DaemonStatus::Offline
        };
        let without_record = units
            .iter()
            .filter(|u| u.record.state == UnitState::Running)
            .map(|u| &u.daemon)
            .filter(|daemon| !snapshot.daemons.iter().any(|d| d.id == **daemon));
        let offline = snapshot.daemons.iter().filter(offline).map(|d| &d.id);
        for daemon in offline {
            let since = *earlier.get(daemon).unwrap_or(&now);
            self.away.insert(daemon.clone(), since);
        }
        for daemon in without_record {
            let since = was_gone.get(daemon).or_else(|| earlier.get(daemon));
            self.gone.insert(daemon.clone(), *since.unwrap_or(&now));
        }
        for (daemon, session) in unseen(snapshot, units) {
            let status = snapshot.daemons.iter().find(|d| d.id == daemon);
            let absent = match status.map(|d| d.status) {
                Some(DaemonStatus::Offline) => {
                    let since = *self.away.get(daemon).unwrap_or(&now);
                    if !self.kept.contains(daemon) && now.saturating_sub(since) > AWAY_SECS {
                        lost.insert(session.to_owned());
                    }
                    false
                }
                Some(DaemonStatus::NeedsUpdate) => false,
                Some(DaemonStatus::Online) => match answered.get(daemon) {
                    Some(held) => !held.contains(session),
                    // Not an answer: what the last look knew stands.
                    None => {
                        if before.contains(session) {
                            self.missing.insert(session.to_owned());
                        }
                        false
                    }
                },
                None => true,
            };
            if absent {
                if before.contains(session) {
                    lost.insert(session.to_owned());
                }
                self.missing.insert(session.to_owned());
            }
        }
        lost
    }

    /// The daemons of `snapshot` as the board reads them at `now`, after the [look](Self::look) at it.
    pub fn daemons(
        &self,
        snapshot: &micold_core::platform::client_api::messages::Snapshot,
        now: i64,
    ) -> super::board_store::DaemonLooks {
        use micold_core::platform::client_api::messages::DaemonStatus;
        let online = snapshot.daemons.iter();
        let online = online.filter(|d| d.status == DaemonStatus::Online);
        super::board_store::DaemonLooks {
            online: online.map(|d| d.id.clone()).collect(),
            away: self
                .away
                .iter()
                .chain(&self.gone)
                .filter(|(_, since)| now.saturating_sub(**since) > UNREACHABLE_SECS)
                .map(|(daemon, _)| daemon.clone())
                .collect(),
        }
    }
}

/// Tells each coordinator of its workers on a daemon that `watch` saw away for over
/// [`UNREACHABLE_SECS`], and of those that are back after they were told of (#2995 FR-038). By the
/// last such message of each unit, so a new process tells nothing twice. `told_elsewhere` are the
/// units that are not told here: those in pods of their own, whose driver tells, and those on their
/// coordinator's own daemon. A unit that cannot be told of is logged and left to the next look. The
/// pointers to deliver. **Blocking.**
pub fn tell_away(
    env: &MessageEnv<'_>,
    watch: &LostWatch,
    snapshot: &micold_core::platform::client_api::messages::Snapshot,
    units: &[StoredUnit],
    told_elsewhere: &dyn Fn(&StoredUnit) -> bool,
    about: &dyn Fn(&StoredUnit) -> Option<super::unit_supervision::About>,
) -> Vec<Pointer> {
    let mut pointers = Vec::new();
    let running = |u: &&StoredUnit| u.record.state == UnitState::Running && !u.is_parked();
    for unit in units.iter().filter(running) {
        let Some(session) = unit.session_id.as_deref() else {
            continue;
        };
        let answers = snapshot
            .sessions
            .iter()
            .any(|s| s.reachable && s.id == session);
        let away = watch
            .away
            .get(&unit.daemon)
            .copied()
            .filter(|since| env.now.saturating_sub(*since) > UNREACHABLE_SECS);
        if (away.is_none() && !answers) || told_elsewhere(unit) {
            continue;
        }
        match tell_away_or_back(env, unit, away, about) {
            Ok(pointer) => pointers.extend(pointer),
            Err(error) => {
                tracing::warn!(unit = %unit.record.id, code = %error.code, "a worker that is away was not told of: {}", error.message);
            }
        }
    }
    pointers
}

/// [`tell_away`] for one `unit`, whose daemon is `away` since then, or answers.
fn tell_away_or_back(
    env: &MessageEnv<'_>,
    unit: &StoredUnit,
    away: Option<i64>,
    about: &dyn Fn(&StoredUnit) -> Option<super::unit_supervision::About>,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let coordinator = unit.record.coordinator.as_str();
    let id = unit.record.id.as_str();
    let all = env.messages.list(coordinator).map_err(internal)?;
    let last = all
        .iter()
        .filter(|(m, _)| m.message.unit.as_deref() == Some(id))
        .rfind(|(m, _)| {
            matches!(
                m.message
                    .event_type
                    .as_deref()
                    .and_then(CoordinatorEvent::parse),
                Some(CoordinatorEvent::WorkerUnreachable | CoordinatorEvent::WorkerBack)
            )
        });
    let last = last.map(|(m, _)| m).filter(|m| {
        m.message.event_type.as_deref() == Some(CoordinatorEvent::WorkerUnreachable.as_str())
    });
    let (key, kind, subject, cause, next) = match (last, away) {
        (None, Some(since)) => (
            format!("{id}:away:{since}"),
            CoordinatorEvent::WorkerUnreachable,
            "a worker cannot be reached",
            "the machine it runs on does not answer",
            "wait: you are told when it is back, or that it stopped. Do not start its work again",
        ),
        (Some(told), None) => (
            format!("{}:back", told.message.request_id),
            CoordinatorEvent::WorkerBack,
            "a worker is back",
            "the machine it runs on answers again",
            "its conversation goes on where it was; you are told when its turn was cut off",
        ),
        _ => return Ok(None),
    };
    // A board that cannot be read is asked again on the next look.
    let Some(about) = about(unit) else {
        return Ok(None);
    };
    let mut body = json!({
        "task": about.task, "ref": about.reference, "cause": cause, "next": next,
    });
    // Its session ran all the time: only its machine was away.
    if kind == CoordinatorEvent::WorkerBack {
        body["resumed"] = json!(true);
    }
    let body = body.to_string();
    let (_, pointer) = store_event_about(env, coordinator, Some(id), &key, kind, subject, &body)?;
    Ok(pointer)
}

/// Whether a question of `unit` waits for its answer.
pub(super) fn asks(all: &[(StoredMessage, MessageState)], unit: &str) -> bool {
    all.iter().any(|(m, s)| {
        m.message.kind == MessageKind::Question
            && m.message.unit.as_deref() == Some(unit)
            && question_status(s) == QuestionStatus::Pending
    })
}

/// Whether nobody saw to the turn of `unit` that ended at `end` (#2901): it has no question open,
/// none of its questions was dropped since, and nothing was sent to its `session` since.
pub(super) fn turn_end_unseen(
    all: &[(StoredMessage, MessageState)],
    unit: &str,
    session: Option<&str>,
    end: i64,
) -> bool {
    let dropped = |m: &StoredMessage, s: &MessageState| {
        let at = [s.dismissed_at, s.asker_gone_at];
        m.message.kind == MessageKind::Question
            && m.message.unit.as_deref() == Some(unit)
            && at.into_iter().flatten().any(|at| at > end)
    };
    let sent = |m: &StoredMessage| {
        session.is_some() && m.message.to_session.as_deref() == session && m.created_at > end
    };
    !asks(all, unit) && !all.iter().any(|(m, s)| dropped(m, s) || sent(m))
}

/// Ask daemons at once, each under `deadline`: what those that answered in time said. One that
/// hangs delays the others by no more than that.
pub async fn ask_each<T>(
    asks: impl IntoIterator<Item = (String, impl std::future::Future<Output = Option<T>>)>,
    deadline: std::time::Duration,
) -> std::collections::BTreeMap<String, T> {
    let asks = asks.into_iter().map(|(daemon, ask)| async move {
        let answer = tokio::time::timeout(deadline, ask).await.ok().flatten()?;
        Some((daemon, answer))
    });
    let answers = futures_util::future::join_all(asks).await;
    answers.into_iter().flatten().collect()
}

/// The sessions held by each online daemon of an unseen `running` unit in `units`, asked now.
async fn answers(
    shared: &std::sync::Arc<crate::platform::runtime::Shared>,
    snapshot: &micold_core::platform::client_api::messages::Snapshot,
    units: &[StoredUnit],
) -> Answers {
    use crate::fleet::list::{session_ids, Probed, LIST_DEADLINE};
    let asked: std::collections::BTreeSet<&str> =
        unseen(snapshot, units).map(|(daemon, _)| daemon).collect();
    let records = shared.registry().list();
    let asks = records
        .into_iter()
        .filter(|r| r.health == micold_core::fleet::record::Health::Online)
        .filter(|r| asked.contains(r.id.as_str()))
        .map(|r| {
            let id = r.id.to_string();
            let ask = async move {
                let held = session_ids(shared, &r.id, Probed::Every).await.ok()?;
                Some(held.into_iter().collect())
            };
            (id, ask)
        });
    ask_each(asks, LIST_DEADLINE).await
}

/// What the capacity watch compares between ticks: the running coordinators, each coordinator's
/// selection, the online daemons and which have room for a worker (`roomy`). **Blocking.**
fn capacity_fingerprint(
    coordination: &crate::coordination::service::CoordinationService,
    online: &[String],
    roomy: &[&String],
) -> Option<String> {
    let running = super::queue::running_coordinators(coordination).ok()?;
    let selections: Vec<(String, Vec<String>)> = coordination
        .coordinators
        .list()
        .ok()?
        .into_iter()
        .map(|c| (c.id.as_str().to_owned(), c.projects))
        .collect();
    Some(format!("{running:?}|{selections:?}|{online:?}|{roomy:?}"))
}

/// Watch for workers whose session exited by itself or was ended from a window (#2778 M3,
/// FR-036), and for capacity changes (#2778 M5, research R18). Every [`CAPACITY_WATCH`] the
/// running coordinators, selections and online daemons are compared with the last look; a change
/// is a capacity transition. While a `running` unit has a session, every [`EXIT_EVERY`] ticks the
/// directory is listed and the stopped or lost ones ([`LostWatch`]) are [`settle_exited`]; their
/// tasks settle and `capacity_free` goes out. The units of an offline daemon that has an instance in
/// `keeping` are never ended (BUG-2829). Ends when `shared` is dropped, or when the caller aborts
/// it: an orchestrator that stopped must not look again, for a pointer it parks dies with it.
pub(crate) fn watch_worker_exits(
    shared: std::sync::Weak<crate::platform::runtime::Shared>,
    coordination: std::sync::Arc<crate::coordination::service::CoordinationService>,
    keeping: Option<std::sync::Weak<crate::fleet::provisioning::ProvisioningService>>,
) -> tokio::task::JoinHandle<()> {
    let directory = || {
        let typing_from = shared.clone();
        move || {
            let strong = typing_from.upgrade()?;
            let services = strong.services().cloned();
            let directory = crate::fleet::directory::InProcess::new(strong).with_services(services);
            Some(std::sync::Arc::new(directory) as std::sync::Arc<dyn super::daemons::SendPrompt>)
        }
    };
    let retry = super::queue::retry_parked(
        std::sync::Arc::clone(&coordination),
        PARKED_RETRY,
        directory(),
    );
    let supervision = shared
        .upgrade()
        .map(|strong| std::sync::Arc::clone(&strong.unit_supervision))
        .unwrap_or_default();
    let wakes = super::coordinator_wakes::watch(
        std::sync::Arc::clone(&coordination),
        supervision,
        PARKED_RETRY,
        directory(),
    );
    let looks = async move {
        let mut every = tokio::time::interval(CAPACITY_WATCH);
        let mut tick: u32 = 0;
        let mut last: Option<String> = None;
        let mut capacity: Option<crate::coordination::board_store::Capacity> = None;
        let mut watch = LostWatch::default();
        let mut announced = super::announce::Looks::default();
        // The daemons online since this process started (#3230).
        let started = coordination.now();
        let mut linked = std::collections::BTreeSet::new();
        loop {
            every.tick().await;
            tick = tick.wrapping_add(1);
            let Some(strong) = shared.upgrade() else {
                return;
            };
            let online: Vec<String> = {
                let registry = strong.registry();
                let records = registry.list();
                let mut ids: Vec<String> = records
                    .iter()
                    .filter(|d| d.health == micold_core::fleet::record::Health::Online)
                    .map(|d| d.id.as_str().to_owned())
                    .collect();
                ids.sort();
                linked.extend(ids.iter().cloned());
                let waited = records.iter().any(|d| !linked.contains(d.id.as_str()));
                coordination
                    .queue
                    .waits_for_daemons(waited.then_some(started));
                ids
            };
            let services = strong.services().cloned();
            let directory: std::sync::Arc<dyn super::daemons::Daemons> = std::sync::Arc::new(
                crate::fleet::directory::InProcess::new(std::sync::Arc::clone(&strong))
                    .with_services(services),
            );
            let typing: std::sync::Arc<dyn super::daemons::SendPrompt> =
                std::sync::Arc::clone(&directory) as _;
            let handle = tokio::runtime::Handle::current();
            let store = std::sync::Arc::clone(&coordination);
            let dir = std::sync::Arc::clone(&directory);
            let gate = std::sync::Arc::clone(&strong);
            // The load of the daemons that exist says nothing about a pod that is not made yet.
            let own_pods = coordination.worker_service().cloned();
            let by_daemon = own_pods.is_none();
            let (print, any, free, has_first, has_gone) = tokio::task::spawn_blocking(move || {
                // Which daemons have room, not only whether one does: a coordinator hears of room on
                // the hosts that can take its project (#2937).
                let room = |d: &&String| super::placing::room_on(&gate, &store, Some(d));
                let roomy: Vec<&String> = online.iter().filter(|d| by_daemon && room(d)).collect();
                let free = !roomy.is_empty();
                let print = by_daemon
                    .then(|| capacity_fingerprint(&store, &online, &roomy))
                    .flatten();
                let any = store.units.units().is_ok_and(|units| {
                    units
                        .iter()
                        .any(|u| u.record.state == UnitState::Running && u.session_id.is_some())
                });
                let has_first = store.queue.has_first().unwrap_or(false);
                let gone = |row: &WorkerRecord| row.over.is_none() && row.is_without_pod();
                let rows = store.worker_pods.list().unwrap_or_default();
                (print, any, free, has_first, rows.iter().any(gone))
            })
            .await
            .unwrap_or((None, false, false, false, false));
            if print.is_some() && print != last {
                // The first look is a boot: a transition too, so a waiting coordinator hears.
                last = print;
                let store = std::sync::Arc::clone(&coordination);
                let _ = tokio::task::spawn_blocking(move || {
                    super::queue::capacity_changed(&store, &*dir, &handle, true, free);
                })
                .await;
            }
            // The board (#2814): an answer, a changed limit or selection, and what is due by time.
            let store = std::sync::Arc::clone(&coordination);
            let (dir, handle) = (
                std::sync::Arc::clone(&directory),
                tokio::runtime::Handle::current(),
            );
            let seen = capacity.clone();
            // The places for pods decide only about a task that runs first and about a worker that comes
            // back on its files (#2968).
            let cluster = match &own_pods {
                Some(pods) if has_first || has_gone => pods.cluster().await.ok(),
                _ => None,
            };
            let gate = std::sync::Arc::clone(&strong);
            capacity = tokio::task::spawn_blocking(move || {
                let look = super::host_room::Look::at(&gate, &store, !by_daemon, cluster);
                store.queue.saw(look);
                let room = |daemon: &str| super::placing::room_on(&gate, &store, Some(daemon));
                // The restart ladder forgets the failures of the run that ended.
                let came_up = |unit: &str| gate.unit_supervision.on_stable(unit);
                super::queue::board_tick(&store, &*dir, &handle, seen, free, &room, &came_up)
            })
            .await
            .unwrap_or(capacity);
            // First tasks before all others (#2956 FR-016), whether or not their project has auto-start.
            // Auto-start (#2910): every tick, so a changed setting is seen; only while a daemon has
            // room. Where workers get pods of their own it goes before each look, which tells only
            // of what it leaves.
            if has_first && (free || own_pods.is_some()) {
                start_tick(true, &strong, &coordination, &typing).await;
            }
            if free || (own_pods.is_some() && announced.due(coordination.now())) {
                start_tick(false, &strong, &coordination, &typing).await;
            }
            if let Some(pods) = own_pods {
                announced
                    .look(&pods, &coordination, std::sync::Arc::clone(&directory) as _)
                    .await;
            }
            if !any {
                // Old looks would mark a new worker at once.
                coordination.set_daemon_looks(None);
            }
            if !any || !tick.is_multiple_of(EXIT_EVERY) {
                continue;
            }
            let read_pods = || {
                let store = std::sync::Arc::clone(&coordination);
                let read = tokio::task::spawn_blocking(move || store.worker_pods.list().ok());
                async move { read.await.ok().flatten() }
            };
            // Read before the sessions too: a worker that comes back meanwhile is still down in them.
            let before = read_pods().await;
            let snapshot = directory.list().await;
            let mut stopped = stopped_sessions(&snapshot);
            let store = std::sync::Arc::clone(&coordination);
            let units =
                tokio::task::spawn_blocking(move || store.units.units().unwrap_or_default())
                    .await
                    .unwrap_or_default();
            let answered = answers(&strong, &snapshot, &units).await;
            let service = keeping.as_ref().and_then(std::sync::Weak::upgrade);
            let kept = match service {
                Some(service) => service.with_an_instance().await.ok(),
                None => Some(std::collections::BTreeSet::new()),
            };
            // Rows that cannot be read tell nothing: this look is the next one's.
            let (Some(mut kept), Some(before), Some(pods)) = (kept, before, read_pods().await)
            else {
                continue;
            };
            // A worker in a pod of its own is never lost for being away (#2915 FR-034), and what
            // became of it while it was is its driver's to say.
            kept.extend(pods.iter().filter_map(|row| row.instance.clone()));
            watch.keep(kept);
            let away = super::worker_pods::away_sessions(&units, &before, &pods);
            let mut lost = watch.look(&snapshot, &units, &answered, coordination.now());
            stopped.retain(|session| !away.contains(session.as_str()));
            let mut stopped = watch.stopped(stopped);
            lost.retain(|session| !away.contains(session.as_str()));
            stopped.extend(lost.iter().cloned());
            coordination.set_lost(lost);
            coordination.set_daemon_looks(Some(watch.daemons(&snapshot, coordination.now())));
            let store = std::sync::Arc::clone(&coordination);
            let dir = std::sync::Arc::clone(&directory);
            let handle = tokio::runtime::Handle::current();
            let looked = tokio::task::spawn_blocking(move || {
                workers_away(&store, &*dir, &handle, &watch, &snapshot, &units, &pods);
                watch
            });
            // A look that panicked starts the clocks again.
            watch = looked.await.unwrap_or_default();
            if stopped.is_empty() {
                continue;
            }
            let store = std::sync::Arc::clone(&coordination);
            let handle = tokio::runtime::Handle::current();
            let settled = tokio::task::spawn_blocking(move || {
                let done = settle_ended(&store.queue_env(), &stopped);
                if done.as_ref().is_ok_and(|c| !c.is_empty()) {
                    store.messages_changed();
                    super::queue::capacity_changed(&store, &*directory, &handle, false, true);
                }
                done
            })
            .await;
            if let Ok(Err(error)) = settled {
                tracing::warn!(code = %error.code, "settling exited workers failed: {}", error.message);
            }
        }
    };
    // Either ends once `shared` is dropped, and an abort stops both.
    tokio::spawn(async move {
        tokio::select! {
            () = looks => {}
            () = retry => {}
            () = wakes => {}
        }
    })
}

/// [`tell_away`] over the stores, its pointers typed or parked. **Blocking.**
fn workers_away(
    coordination: &crate::coordination::service::CoordinationService,
    directory: &dyn super::daemons::SendPrompt,
    handle: &tokio::runtime::Handle,
    watch: &LostWatch,
    snapshot: &micold_core::platform::client_api::messages::Snapshot,
    units: &[StoredUnit],
    pods: &[WorkerRecord],
) {
    let env = MessageEnv {
        messages: &*coordination.messages,
        units: &*coordination.units,
        now: coordination.now(),
    };
    let own_pod = |u: &StoredUnit| pods.iter().any(|row| row.unit == u.record.id.as_str());
    // Where the coordinator runs is its row's `instance`, not where a state area of it is: a failed first
    // start leaves one elsewhere. A row that is not read tells nothing.
    let with_its_coordinator = |u: &StoredUnit| {
        let row = coordination
            .coordinator_runtime
            .get(u.record.coordinator.as_str());
        row.map_or(true, |row| {
            row.and_then(|row| row.instance)
                .is_some_and(|instance| instance == u.daemon)
        })
    };
    let elsewhere = |u: &StoredUnit| own_pod(u) || with_its_coordinator(u);
    let about = |u: &StoredUnit| super::queue::about(coordination, u, None);
    let pointers = tell_away(&env, watch, snapshot, units, &elsewhere, &about);
    if !pointers.is_empty() {
        coordination.messages_changed();
        super::coordinator_calls::deliver_or_park(coordination, directory, handle, &pointers);
    }
}

/// Close every open question of `unit`, whose worker is gone. One about the go-ahead waits for the user
/// all the same.
pub(super) fn close_questions_of(
    env: &MessageEnv<'_>,
    coordinator: &str,
    unit: &str,
) -> Result<(), CoordinatorCallError> {
    let mine =
        |m: &StoredMessage| m.message.unit.as_deref() == Some(unit) && !is_go_ahead(&m.message);
    close_questions(env, coordinator, mine)
}

fn close_questions(
    env: &MessageEnv<'_>,
    coordinator: &str,
    mine: impl Fn(&StoredMessage) -> bool,
) -> Result<(), CoordinatorCallError> {
    let patch = StatePatch {
        asker_gone_at: Some(env.now),
        ..Default::default()
    };
    for (m, s) in env.messages.list(coordinator).map_err(internal)? {
        if m.message.kind == MessageKind::Question && s.answered_by.is_none() && mine(&m) {
            env.messages.patch(&m.id, &patch).map_err(internal)?;
        }
    }
    Ok(())
}

/// The tool a worker's daemon reports after `send_parent_input` typed `text` into the
/// coordinator's session (FR-031): recorded, never a pointer (the text is already there).
pub const PARENT_INPUT: &str = "send_parent_input";

/// The `event` type of a [`PARENT_INPUT`] record.
pub const PARENT_INPUT_EVENT: &str = "parent_input";

/// The pull requests that a `report_done` with `args` names, once the rest of it can be read too.
pub(super) fn done_prs(
    unit: &StoredUnit,
    args: &str,
) -> Result<(Outcome, Vec<PrRef>), CoordinatorCallError> {
    let args: Value =
        serde_json::from_str(args).map_err(|e| refusal("invalid_argument", e.to_string()))?;
    Ok((outcome_of(&args)?, prs_of(unit, &args)?))
}

/// The outcome that a `report_done` names.
fn outcome_of(args: &Value) -> Result<Outcome, CoordinatorCallError> {
    Outcome::parse(required(args, "outcome")?)
        .ok_or_else(|| refusal("invalid_argument", "outcome must be succeeded or failed"))
}

fn prs_of(unit: &StoredUnit, args: &Value) -> Result<Vec<PrRef>, CoordinatorCallError> {
    let Some(list) = args.get("prs") else {
        return Ok(vec![]);
    };
    let list = list
        .as_array()
        .ok_or_else(|| refusal("invalid_argument", "prs must be a list"))?;
    let labels = workspace_labels(unit);
    list.iter()
        .map(|pr| {
            let number = pr
                .get("number")
                .and_then(Value::as_u64)
                .filter(|n| *n >= 1)
                .ok_or_else(|| refusal("invalid_argument", "a pull request number is 1 or more"))?;
            let repository = match str_arg(pr, "repository") {
                Some(label) if labels.iter().any(|l| l == label) => label.to_owned(),
                Some(label) => {
                    return Err(refusal(
                        "invalid_argument",
                        format!("{label} is not a repository of this unit"),
                    ))
                }
                None if labels.len() == 1 => labels[0].clone(),
                None => {
                    return Err(refusal(
                        "invalid_argument",
                        "repository is required: the project has several",
                    ))
                }
            };
            Ok(PrRef {
                project: unit.record.project.clone(),
                repository,
                number,
            })
        })
        .collect()
}

/// Serve messaging `tool` for `caller` with JSON `args`: the result and the pointers to deliver.
pub fn serve(
    queue: &QueueEnv<'_>,
    caller: &Caller,
    tool: &str,
    args: &str,
) -> Result<(Value, Vec<Pointer>), CoordinatorCallError> {
    let args: Value =
        serde_json::from_str(args).map_err(|e| refusal("invalid_argument", e.to_string()))?;
    let env = &queue.message_env();
    let request_id = || {
        let given = str_arg(&args, "request_id").filter(|v| !v.trim().is_empty());
        given.map_or_else(new_id, str::to_owned)
    };
    match (tool, caller) {
        ("ask_coordinator" | "report_done", Caller::Coordinator { .. }) => Err(refusal(
            "coordinator_ask",
            "a coordinator does not ask itself or report done",
        )),
        ("answer_question" | "escalate_question" | "close_unit", Caller::Worker { .. }) => {
            Err(refusal(
                "worker_answer",
                "only a coordinator answers questions or closes units",
            ))
        }
        ("ask_coordinator", Caller::Worker { unit, session }) => {
            let options = match args.get("options") {
                None | Some(Value::Null) => vec![],
                Some(v) => serde_json::from_value::<Vec<String>>(v.clone()).map_err(|_| {
                    refusal("invalid_argument", "options must be a list of strings")
                })?,
            };
            let question = ask_coordinator::Question {
                request_id: request_id(),
                subject: required(&args, "subject")?,
                body: str_arg(&args, "body").unwrap_or_default(),
                options,
            };
            let request_id = question.request_id.clone();
            let pointer = ask_coordinator::run(queue, unit, session, question)?;
            let pointers = pointer.into_iter().collect();
            Ok((json!({ "request_id": request_id }), pointers))
        }
        ("report_done", Caller::Worker { unit, session }) => {
            let outcome = outcome_of(&args)?;
            let report = report_done::Report {
                request_id: request_id(),
                outcome,
                body: str_arg(&args, "body").unwrap_or_default(),
                prs: prs_of(unit, &args)?,
            };
            let (stored, pointer) = report_done::run(queue, unit, session, report)?;
            Ok((json!({ "id": stored.id }), pointer.into_iter().collect()))
        }
        (PARENT_INPUT, Caller::Worker { unit, session }) => {
            let text = required(&args, "text")?;
            let stored = record_parent_input::run(env, unit, session, text)?;
            Ok((json!({ "id": stored.id }), vec![]))
        }
        (PARENT_INPUT, Caller::Coordinator { .. }) => Err(refusal(
            "not_found",
            "a coordinator has no parent to record input for",
        )),
        ("read_inbox", _) => {
            let acks: Vec<String> = match args.get("ack") {
                None | Some(Value::Null) => vec![],
                Some(v) => serde_json::from_value(v.clone())
                    .map_err(|_| refusal("invalid_argument", "ack must be a list of ids"))?,
            };
            Ok((read_inbox::run(env, caller, &acks)?, vec![]))
        }
        ("answer_question", Caller::Coordinator { id, session }) => {
            let request_id = required(&args, "request_id")?;
            let text = match (str_arg(&args, "text"), str_arg(&args, "option")) {
                (Some(text), None) => text,
                (None, Some(option)) => option,
                _ => {
                    return Err(refusal(
                        "invalid_argument",
                        "give exactly one of text and option",
                    ))
                }
            };
            let (later, pointer) =
                answer_question::by_coordinator(queue, id, session, request_id, text)?;
            let mut value = json!({ "answered_by": "coordinator" });
            if let Some(code) = later {
                super::holds::read_later(&mut value, code);
            }
            Ok((value, pointer.into_iter().collect()))
        }
        ("escalate_question", Caller::Coordinator { id, .. }) => {
            let only_user = escalate_question::run(env, id, required(&args, "request_id")?)?;
            let mut value = json!({ "escalated": true });
            if only_user {
                value["user_only"] = json!(true);
                value["next"] = json!(USER_ANSWERS_AT);
            }
            Ok((value, vec![]))
        }
        ("close_unit", Caller::Coordinator { id, .. }) => {
            let session = required(&args, "session")?;
            close_unit::run(env, id, session)?;
            // Its session ends now, whether or not a place in a phase opens (#2958).
            queue.queue.bump_capacity().map_err(internal)?;
            Ok((json!({ "session": session, "state": "done" }), vec![]))
        }
        _ => Err(not_found("tool")),
    }
}

/// `question` with `state` as the client sees it (#2778 M3, FR-032).
pub fn question_row(
    all: &[(StoredMessage, MessageState)],
    question: &StoredMessage,
    state: &MessageState,
) -> QuestionRow {
    let m = &question.message;
    QuestionRow {
        request_id: m.request_id.clone(),
        coordinator: m.coordinator.clone(),
        asker_session: m.from_session.clone(),
        asker_unit: m.unit.clone(),
        subject: m.subject.clone(),
        body: m.body.clone(),
        options: m.options.clone(),
        created_at: question.created_at,
        escalated: state.escalated_at.is_some(),
        user_only: user_only(m),
        status: question_status(state),
        answered_by: state.answered_by.as_ref().map(|by| match by {
            AnsweredBy::Coordinator => Answerer {
                kind: "coordinator".to_owned(),
                name: None,
            },
            AnsweredBy::User(name) => Answerer {
                kind: "user".to_owned(),
                name: Some(name.clone()),
            },
        }),
        answer: answer_text(all, &question.id),
        // `with_proposals` adds it.
        proposal: None,
        // `with_go_ahead` adds it.
        go_ahead: None,
    }
}

/// The questions of each of `coordinators`, in their order and oldest first within one; only
/// those in `status` when it is given.
pub fn question_rows(
    env: &MessageEnv<'_>,
    coordinators: &[String],
    status: Option<QuestionStatus>,
) -> Result<Vec<QuestionRow>, CoordinatorCallError> {
    let mut out = Vec::new();
    for coordinator in coordinators {
        let all = env.messages.list(coordinator).map_err(internal)?;
        out.extend(
            all.iter()
                .filter(|(m, _)| m.message.kind == MessageKind::Question)
                .map(|(m, s)| question_row(&all, m, s))
                .filter(|row| status.is_none_or(|want| row.status == want)),
        );
    }
    Ok(out)
}

/// `unit` as the coordinator page shows it (#2778 M4, FR-020, FR-025), from the messages of its
/// coordinator, `all`.
pub fn child_row(
    all: &[(StoredMessage, MessageState)],
    unit: &StoredUnit,
    phase: Option<micold_core::coordination::board::Phase>,
) -> ChildRow {
    let id = unit.record.id.as_str();
    let mine: Vec<&(StoredMessage, MessageState)> = all
        .iter()
        .filter(|(m, _)| m.message.unit.as_deref() == Some(id))
        .collect();
    let latest_done = mine
        .iter()
        .rev()
        .find(|(m, _)| m.message.kind == MessageKind::Done)
        .map(|(m, _)| &m.message);
    let pending: Vec<&(StoredMessage, MessageState)> = mine
        .iter()
        .copied()
        .filter(|(m, s)| {
            m.message.kind == MessageKind::Question && question_status(s) == QuestionStatus::Pending
        })
        .collect();
    let escalated = pending.iter().find(|(_, s)| s.escalated_at.is_some());
    let question = escalated
        .or_else(|| pending.first())
        .map(|(m, _)| m.message.request_id.clone());
    let state = child_state(ChildFacts {
        unit: unit.record.state,
        permission_prompt: false,
        escalated_question: escalated.is_some(),
        latest_done: latest_done.and_then(|d| {
            d.outcome.map(|outcome| LatestDone {
                outcome,
                has_pr: !d.prs.is_empty(),
            })
        }),
        phase,
    });
    let mut prs: Vec<ChildPr> = latest_done
        .map(|d| {
            d.prs
                .iter()
                .map(|p| ChildPr {
                    repository: p.repository.clone(),
                    number: p.number,
                })
                .collect()
        })
        .unwrap_or_default();
    if prs.is_empty() {
        if let Some(number) = unit.record.pr {
            prs.push(ChildPr {
                repository: workspace_labels(unit)
                    .into_iter()
                    .next()
                    .unwrap_or_default(),
                number,
            });
        }
    }
    ChildRow {
        unit: id.to_owned(),
        coordinator: unit.record.coordinator.as_str().to_owned(),
        session: unit.session_id.clone(),
        project: unit.record.project.clone(),
        workspace: workspace_labels(unit),
        state,
        last_activity: mine.iter().map(|(m, _)| m.created_at).max().unwrap_or(0),
        prs,
        ready_to_close: false,
        question,
        pod: None,
    }
}

fn workspace_labels(unit: &StoredUnit) -> Vec<String> {
    match &unit.workspace {
        Some(w) => w.repositories.clone(),
        None => vec![micold_core::workspaces::repository::identity_label(
            &unit.record.project,
        )],
    }
}

/// The children of each of `coordinators`, in the unit store's order. `phases` holds the phase of
/// each unit's open item (#2814).
pub fn child_rows(
    env: &MessageEnv<'_>,
    coordinators: &[String],
    phases: &std::collections::BTreeMap<String, micold_core::coordination::board::Phase>,
) -> Result<Vec<ChildRow>, CoordinatorCallError> {
    let units = env.units.units().map_err(internal)?;
    let mut out = Vec::new();
    for coordinator in coordinators {
        let all = env.messages.list(coordinator).map_err(internal)?;
        out.extend(
            units
                .iter()
                .filter(|u| u.record.coordinator.as_str() == coordinator)
                .map(|u| child_row(&all, u, phases.get(u.record.id.as_str()).copied())),
        );
    }
    Ok(out)
}

/// Marks `waiting_on_user` each row whose session waits for the user, a permission prompt
/// (#2778 M4, FR-025): `prompting` answers for a session id. That state wins over every other
/// (`child_state`), so setting it after the fact equals deriving it with the prompt.
pub fn mark_prompting(rows: &mut [ChildRow], prompting: impl Fn(&str) -> bool) {
    for row in rows {
        if row.session.as_deref().is_some_and(&prompting) {
            row.state = ChildState::WaitingOnUser;
        }
    }
}

/// Marks `stopped` each row that would show `working` although its session is `lost` (#2823): a unit
/// that reported done without a pull request stays `running` for `close_unit` (FR-026), but nothing
/// works on it any more.
pub fn mark_lost(rows: &mut [ChildRow], lost: impl Fn(&str) -> bool) {
    for row in rows {
        if row.state == ChildState::Working && row.session.as_deref().is_some_and(&lost) {
            row.state = ChildState::Stopped;
        }
    }
}

/// The ids of the sessions in `projects` stopped mid-turn on a permission prompt or a question
/// for the user (`paused_on_user`); a session merely idle after its turn is not one.
pub fn prompting_sessions(
    projects: &[micold_core::platform::protocol::messages::ProjectSnapshot],
) -> std::collections::HashSet<String> {
    projects
        .iter()
        .flat_map(|p| &p.sessions)
        .filter(|s| s.paused_on_user)
        .map(|s| s.id.to_string())
        .collect()
}

/// One page of `rows` after `cursor` (a unit id), and the next page's cursor.
pub fn child_page(rows: Vec<ChildRow>, cursor: Option<&str>) -> (Vec<ChildRow>, Option<String>) {
    // An unknown cursor (the unit was closed meanwhile) ends the listing: restarting at 0 would
    // repeat rows already shown.
    let start = match cursor {
        None => 0,
        Some(c) => match rows.iter().position(|r| r.unit == c) {
            Some(at) => at + 1,
            None => return (Vec::new(), None),
        },
    };
    let page: Vec<ChildRow> = rows
        .into_iter()
        .skip(start)
        .take(CHILDREN_PAGE + 1)
        .collect();
    if page.len() > CHILDREN_PAGE {
        let mut page = page;
        page.truncate(CHILDREN_PAGE);
        let next = page.last().map(|r| r.unit.clone());
        (page, next)
    } else {
        (page, None)
    }
}

pub(super) fn current_row(
    env: &MessageEnv<'_>,
    coordinator: &str,
    request_id: &str,
) -> Result<QuestionRow, CoordinatorCallError> {
    let all = env.messages.list(coordinator).map_err(internal)?;
    let (question, state) = find_question(env, coordinator, request_id)?;
    Ok(question_row(&all, &question, &state))
}

impl crate::coordination::service::CoordinationService {
    /// Every coordinator's id, `implicit` included, in the store's order.
    /// The ids of the coordinators that were not removed: what a removed one had does not reach
    /// a client (contracts/client-api.md, *Feed*).
    pub(crate) fn coordinator_ids(&self) -> Result<Vec<String>, CoordinatorCallError> {
        use micold_core::fleet::store::CoordinatorStore;
        let mut ids = Vec::new();
        for record in self.coordinators.list().map_err(internal)? {
            let id = record.id.to_string();
            let row = self.coordinator_runtime.get(&id).map_err(internal)?;
            if row.is_none_or(|r| r.state != PodState::Removed) {
                ids.push(id);
            }
        }
        Ok(ids)
    }

    fn message_env(&self, now: i64) -> MessageEnv<'_> {
        MessageEnv {
            messages: &*self.messages,
            units: &*self.units,
            now,
        }
    }

    /// The questions of `coordinator`, or of every coordinator, in `status` when given (#2778
    /// M3, `list_questions`, the feed's `questions`). **Blocking.**
    pub fn question_views(
        &self,
        coordinator: Option<&str>,
        status: Option<QuestionStatus>,
    ) -> Result<Vec<QuestionRow>, CoordinatorCallError> {
        let mut ids = self.coordinator_ids()?;
        if let Some(only) = coordinator {
            if !ids.iter().any(|id| id == only) {
                return Err(not_found("coordinator"));
            }
            ids = vec![only.to_owned()];
        }
        let mut rows = question_rows(&self.message_env(0), &ids, status)?;
        self.with_proposals(&mut rows)?;
        let tasks = self.queue.list(coordinator).map_err(internal)?;
        super::auto_fix::with_go_ahead(&mut rows, &tasks);
        Ok(rows)
    }

    /// The sessions of `running` units the exit watch found lost on its last look (#2823).
    pub(crate) fn lost(&self) -> std::collections::BTreeSet<String> {
        self.lost
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// The daemons as the exit watch last saw them (#2904).
    pub(crate) fn daemon_looks(&self) -> Option<super::board_store::DaemonLooks> {
        let held = self.daemon_looks.lock();
        held.unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn set_daemon_looks(&self, looks: Option<super::board_store::DaemonLooks>) {
        let mut held = self
            .daemon_looks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *held = looks;
    }

    /// Record the exit watch's last look; wakes the feed when it differs.
    fn set_lost(&self, lost: std::collections::BTreeSet<String>) {
        let mut held = self
            .lost
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *held != lost {
            *held = lost;
            drop(held);
            self.messages_changed();
        }
    }

    /// The children of `coordinator`, or of every coordinator (#2778 M4, `list_children`, the
    /// feed's `children`). **Blocking.**
    pub fn child_views(
        &self,
        coordinator: Option<&str>,
    ) -> Result<Vec<ChildRow>, CoordinatorCallError> {
        let mut ids = self.coordinator_ids()?;
        if let Some(only) = coordinator {
            if !ids.iter().any(|id| id == only) {
                return Err(not_found("coordinator"));
            }
            ids = vec![only.to_owned()];
        }
        let phases = self.unit_phases()?;
        let mut rows = child_rows(&self.message_env(0), &ids, &phases)?;
        self.mark_prs(&mut rows)?;
        for pod in self.worker_pods.list().map_err(internal)? {
            match rows.iter_mut().find(|row| row.unit == pod.unit) {
                Some(row) => row.pod = Some(super::worker_calls::pod_view(&pod)),
                // Its worker has no unit yet.
                None if pod.state == WorkerState::Starting && ids.contains(&pod.coordinator) => {
                    rows.push(super::worker_calls::starting_child(&pod));
                }
                None => {}
            }
        }
        let lost = self.lost();
        mark_lost(&mut rows, |s| lost.contains(s));
        Ok(rows)
    }

    /// The user's answer (`answer_question`, FR-033); wakes the feed. **Blocking.**
    pub fn answer_as_user(
        &self,
        (id, name): (&str, &str),
        request_id: &str,
        text: Option<&str>,
        option: Option<&str>,
        now: i64,
    ) -> Result<(QuestionRow, Option<Pointer>), CoordinatorCallError> {
        let ids = self.coordinator_ids()?;
        let env = self.message_env(now);
        let coordinator = answer_question::locate_question(&env, &ids, request_id)?;
        let (question, _) = find_question(&env, &coordinator, request_id)?;
        let done = if is_go_ahead(&question.message) {
            let env = self.queue_env();
            let user = (id, name);
            answer_go_ahead::by_user(&env, &coordinator, request_id, user, text, option).map(
                |(row, mut pointers)| {
                    let first = pointers.pop();
                    self.outbox.park(self.now(), pointers);
                    (row, first)
                },
            )
        } else {
            answer_question::by_user(&self.queue, &env, &ids, request_id, name, text, option)
        };
        self.messages_changed();
        done
    }

    /// Dismiss an `asker gone` question (`dismiss_question`, FR-036); wakes the feed.
    /// **Blocking.**
    pub fn dismiss_question(
        &self,
        request_id: &str,
        now: i64,
    ) -> Result<QuestionRow, CoordinatorCallError> {
        let ids = self.coordinator_ids()?;
        let done = dismiss_question::run(&self.message_env(now), &ids, request_id);
        self.messages_changed();
        done
    }

    /// A message was stored or changed: the feed lists again (contracts/client-api.md, *Feed*:
    /// a `Question` upsert on store, escalate, answer, ack, asker-gone, dismiss).
    pub fn messages_changed(&self) {
        self.coordinator_runtime.changes().notify_waiters();
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    /// An event built by hand would reach a coordinator without a class (#3230 FR-021).
    #[test]
    fn a_runtime_event_is_built_here_alone() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/coordination");
        let mut files = Vec::new();
        sources(&root, &mut files);
        assert!(files.len() > 50, "the sources are found");
        let by_hand = concat!("kind: MessageKind", "::Event");
        let mut built: Vec<PathBuf> = files
            .into_iter()
            .filter(|path| std::fs::read_to_string(path).unwrap().contains(by_hand))
            .map(|path| path.strip_prefix(&root).unwrap().to_owned())
            .collect();
        built.sort();
        // `parent_input` is history: it has no class.
        let here = ["messages.rs", "operations/record_parent_input.rs"];
        assert_eq!(built, here.map(PathBuf::from));
    }
}
