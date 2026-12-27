//! The coordinator message service (#2778 M3, FR-030..FR-039): the messaging tools a worker or a
//! coordinator calls through the orchestrator, the user's answer, and the pointers a stored
//! message types into its reader's session (FR-034, FR-035). Runs over any [`MessageStore`] and
//! [`UnitStore`], so the rules are tested on the in-memory stores; the caller delivers the
//! returned [`Pointer`]s (data-model.md, *Pointer rule*).

use micold_core::coordination::child_state::{
    child_state, on_session_end, ChildFacts, ChildState, LatestDone,
};
use micold_core::coordination::message::question_status;
use micold_core::coordination::message::{
    answer_reader, check_answer, inbox, needs_pointer, pointer_text, validate, AnswerRefusal,
    AnsweredBy, Inbox, Insert, MessageError, MessageKind, MessageState, MessageStore, NewMessage,
    Outcome, PrRef, StatePatch, StoredMessage,
};
use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::coordination::worker_pod::WorkerState;
use micold_core::fleet::store::{CoordinatorStore, UnitStore};
use micold_core::platform::client_api::messages::{
    Answerer, ChildPr, ChildRow, QuestionRow, QuestionStatus, CHILDREN_PAGE,
};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};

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
fn user_only(question: &NewMessage) -> bool {
    question.event_type.as_deref() == Some(BOUNCE_QUESTION) || is_proposal(question)
}

/// Whether `question` is a proposal to change a worker setting.
fn is_proposal(question: &NewMessage) -> bool {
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

fn refusal(code: &str, message: impl Into<String>) -> CoordinatorCallError {
    CoordinatorCallError::new(code, message)
}

fn internal(error: impl std::fmt::Display) -> CoordinatorCallError {
    tracing::warn!(%error, "coordinator message store failed");
    refusal(
        "internal",
        "the orchestrator could not read or write its messages",
    )
}

fn not_found(what: &str) -> CoordinatorCallError {
    refusal("not_found", format!("no such {what}"))
}

fn message_error(error: MessageError) -> CoordinatorCallError {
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

fn answer_refusal(refused: AnswerRefusal, answer: Option<&str>) -> CoordinatorCallError {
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

fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Store `message` and, when it is new and its reader has no pointer outstanding, mark it pointed
/// and return the pointer (FR-034, FR-035).
fn store(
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

/// Stores `event`, which asks for no reaction: it is in the inbox, and no pointer tells of it.
pub(super) fn store_quiet(
    env: &MessageEnv<'_>,
    event: NewMessage,
) -> Result<(), CoordinatorCallError> {
    validate(&event).map_err(message_error)?;
    env.messages.insert(event, env.now).map_err(internal)?;
    Ok(())
}

/// The pointers that tell of the messages `new`, which one transaction stored: one for each reader,
/// marked outstanding, and none for a reader that has one outstanding for an earlier message.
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

/// Store a runtime `event` of `event_type` for `coordinator`'s own session under `request_id` (its
/// transition key, so a replay stores nothing twice; #2778 M5, M6), and the pointer to type when it
/// is new and the coordinator has none outstanding.
pub fn store_event(
    env: &MessageEnv<'_>,
    coordinator: &str,
    request_id: &str,
    event_type: &str,
    subject: &str,
    body: &str,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    Ok(store_event_for(
        env,
        coordinator,
        None,
        None,
        request_id,
        event_type,
        subject,
        body,
    )?
    .1)
}

/// [`store_event`] for reader `to_session` (a worker's; `None` the coordinator's) about `unit`
/// (#2778 M6, FR-073): the stored event and its pointer.
#[allow(clippy::too_many_arguments)]
pub fn store_event_for(
    env: &MessageEnv<'_>,
    coordinator: &str,
    to_session: Option<&str>,
    unit: Option<&str>,
    request_id: &str,
    event_type: &str,
    subject: &str,
    body: &str,
) -> Result<(StoredMessage, Option<Pointer>), CoordinatorCallError> {
    let event = event(
        coordinator,
        to_session,
        unit,
        request_id,
        event_type,
        subject,
        body,
    );
    store(env, event)
}

/// A runtime event, as [`store_event_for`] stores it.
pub(super) fn event(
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

fn inbox_value(all: &[(StoredMessage, MessageState)], listed: &Inbox, coordinator: bool) -> Value {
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

/// Answer question `request_id` of `coordinator` as `by` with `text` (FR-033, FR-037): the first
/// answer wins by the store's conditional update; an answer after the asker's done goes to the
/// coordinator as a notice. The pointer for the answer's reader, if one is due.
pub fn answer(
    env: &MessageEnv<'_>,
    coordinator: &str,
    request_id: &str,
    by: &AnsweredBy,
    from_session: &str,
    text: &str,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    if text.trim().is_empty() {
        return Err(refusal("invalid_argument", "the answer must not be blank"));
    }
    let (question, state) = find_question(env, coordinator, request_id)?;
    let all = env.messages.list(coordinator).map_err(internal)?;
    if let Err(refused) = check_answer(&state) {
        return Err(answer_refusal(
            refused,
            answer_text(&all, &question.id).as_deref(),
        ));
    }
    let reply_id = format!("reply:{}", question.id);
    if !env
        .messages
        .claim_answer(&question.id, by, &reply_id)
        .map_err(internal)?
    {
        let all = env.messages.list(coordinator).map_err(internal)?;
        let (_, state) = find_question(env, coordinator, request_id)?;
        let refused = check_answer(&state).err().unwrap_or(AnswerRefusal::Closed);
        return Err(answer_refusal(
            refused,
            answer_text(&all, &question.id).as_deref(),
        ));
    }
    let latest_done = all
        .iter()
        .filter(|(m, _)| {
            m.message.kind == MessageKind::Done && m.message.unit == question.message.unit
        })
        .map(|(m, _)| m.seq)
        .max();
    let reader = answer_reader(&question.message.from_session, question.seq, latest_done);
    let reply = NewMessage {
        coordinator: coordinator.to_owned(),
        kind: MessageKind::Answer,
        from_session: from_session.to_owned(),
        to_session: reader,
        unit: question.message.unit.clone(),
        request_id: reply_id.clone(),
        reply_to: Some(question.id.clone()),
        subject: String::new(),
        body: text.to_owned(),
        options: vec![],
        outcome: None,
        prs: vec![],
        event_type: None,
    };
    match store(env, reply) {
        Ok((_, pointer)) => Ok(pointer),
        Err(error) => {
            // The answer row is not stored: give the question back so it can be answered again.
            env.messages
                .release_answer(&question.id, &reply_id)
                .map_err(internal)?;
            Err(error)
        }
    }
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
/// exited by itself (a session of an offline daemon is unknown, not ended).
pub fn stopped_sessions(
    snapshot: &micold_core::platform::client_api::messages::Snapshot,
) -> Vec<String> {
    use micold_core::platform::client_api::messages::SessionState;
    snapshot
        .sessions
        .iter()
        .filter(|s| s.reachable && s.state == SessionState::Stopped)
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

/// How often [`watch_worker_exits`] looks for a capacity change (research R18): a coordinator
/// running again, a daemon coming or going, a selection changing. Within SC-009's 5 s.
const CAPACITY_WATCH: std::time::Duration = std::time::Duration::from_secs(2);

/// Every how many [`CAPACITY_WATCH`] ticks the exit watch lists the directory, while a worker runs.
const EXIT_EVERY: u32 = 5;

/// How long an offline daemon may stay away before its sessions count as lost: as long as its
/// routes wait for it. A provisioned one too: its pod is made again, with its volume, after a slow
/// pull or a rollout of the whole stack (#2823).
const AWAY_SECS: i64 = micold_core::fleet::resume::RESUME_WINDOW.as_secs() as i64;

/// How long an offline daemon that holds several workers may stay away before their coordinator is
/// told, in seconds (#2995 FR-038): as long as a worker in a pod of its own.
const UNREACHABLE_SECS: i64 = 180;

/// For how long after such a message its pointer is made again when that failed, in seconds.
const POINT_AGAIN_SECS: i64 = 60;

/// The sessions each daemon that was asked and answered holds, by daemon id.
pub type Answers = std::collections::BTreeMap<String, std::collections::BTreeSet<String>>;

/// What the exit watch remembers between looks to tell a lost session from one it cannot see for
/// a moment (#2823).
#[derive(Debug, Default)]
pub struct LostWatch {
    /// The sessions missing on the previous look.
    missing: std::collections::BTreeSet<String>,
    /// Since when each daemon is offline, as this process watched it: a restart starts again.
    away: std::collections::BTreeMap<String, i64>,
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
        let before = std::mem::take(&mut self.missing);
        let mut lost = std::collections::BTreeSet::new();
        for (daemon, session) in unseen(snapshot, units) {
            let status = snapshot.daemons.iter().find(|d| d.id == daemon);
            let absent = match status.map(|d| d.status) {
                Some(DaemonStatus::Offline) => {
                    let since = *earlier.get(daemon).unwrap_or(&now);
                    self.away.insert(daemon.to_owned(), since);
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
    use super::worker_pods::{BACK_EVENT, UNREACHABLE_EVENT};
    let coordinator = unit.record.coordinator.as_str();
    let id = unit.record.id.as_str();
    let all = env.messages.list(coordinator).map_err(internal)?;
    let last = all
        .iter()
        .filter(|(m, _)| m.message.unit.as_deref() == Some(id))
        .rfind(|(m, _)| {
            matches!(
                m.message.event_type.as_deref(),
                Some(UNREACHABLE_EVENT | BACK_EVENT)
            )
        });
    if let Some(told) =
        last.filter(|(m, _)| env.now.saturating_sub(m.created_at) < POINT_AGAIN_SECS)
    {
        if let Some(pointer) = pointer_again(env, told)? {
            return Ok(Some(pointer));
        }
    }
    let last = last
        .map(|(m, _)| m)
        .filter(|m| m.message.event_type.as_deref() == Some(UNREACHABLE_EVENT));
    let (key, kind, subject, cause, next) = match (last, away) {
        (None, Some(since)) => (
            format!("{id}:away:{since}"),
            UNREACHABLE_EVENT,
            "a worker cannot be reached",
            "the machine it runs on does not answer",
            "wait: you are told when it is back, or that it stopped. Do not start its work again",
        ),
        (Some(told), None) => (
            format!("{}:back", told.message.request_id),
            BACK_EVENT,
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
    let body = json!({
        "task": about.task, "ref": about.reference, "cause": cause, "next": next,
    });
    let body = body.to_string();
    let (_, pointer) =
        store_event_for(env, coordinator, None, Some(id), &key, kind, subject, &body)?;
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
    tokio::spawn(async move {
        let mut every = tokio::time::interval(CAPACITY_WATCH);
        let mut tick: u32 = 0;
        let mut last: Option<String> = None;
        let mut capacity: Option<crate::coordination::board_store::Capacity> = None;
        let mut watch = LostWatch::default();
        let mut announced = super::announce::Looks::default();
        loop {
            every.tick().await;
            tick = tick.wrapping_add(1);
            let Some(strong) = shared.upgrade() else {
                return;
            };
            let online: Vec<String> = {
                let registry = strong.registry();
                let mut ids: Vec<String> = registry
                    .list()
                    .into_iter()
                    .filter(|d| d.health == micold_core::fleet::record::Health::Online)
                    .map(|d| d.id.as_str().to_owned())
                    .collect();
                ids.sort();
                ids
            };
            let services = strong.services().cloned();
            let directory: std::sync::Arc<dyn crate::fleet::directory::LinkDirectory> =
                std::sync::Arc::new(
                    crate::fleet::directory::InProcess::new(std::sync::Arc::clone(&strong))
                        .with_services(services),
                );
            let handle = tokio::runtime::Handle::current();
            let store = std::sync::Arc::clone(&coordination);
            let dir = std::sync::Arc::clone(&directory);
            let gate = std::sync::Arc::clone(&strong);
            // The load of the daemons that exist says nothing about a pod that is not made yet.
            let own_pods = coordination.worker_service().cloned();
            let by_daemon = own_pods.is_none();
            let (print, any, free, has_first) = tokio::task::spawn_blocking(move || {
                // Which daemons have room, not only whether one does: a coordinator hears of room on
                // the hosts that can take its project (#2937).
                let room = |d: &&String| super::coordinator_calls::room_on(&gate, &store, Some(d));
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
                (print, any, free, has_first)
            })
            .await
            .unwrap_or((None, false, false, false));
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
            // The places for pods decide only about a task that runs first.
            let cluster = match &own_pods {
                Some(pods) if has_first => pods.cluster().await.ok(),
                _ => None,
            };
            let gate = std::sync::Arc::clone(&strong);
            capacity = tokio::task::spawn_blocking(move || {
                let look = super::host_room::Look::at(&gate, &store, !by_daemon, cluster);
                store.queue.saw(look);
                let room =
                    |daemon: &str| super::coordinator_calls::room_on(&gate, &store, Some(daemon));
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
                super::coordinator_calls::start_tick(true, &strong, &coordination, &directory)
                    .await;
            }
            if free || (own_pods.is_some() && announced.due(coordination.now())) {
                super::coordinator_calls::start_tick(false, &strong, &coordination, &directory)
                    .await;
            }
            if let Some(pods) = own_pods {
                announced.look(&pods, &coordination, &directory).await;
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
            lost.retain(|session| !away.contains(session.as_str()));
            stopped.extend(lost.iter().cloned());
            coordination.set_lost(lost);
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
                let env = MessageEnv {
                    messages: &*store.messages,
                    units: &*store.units,
                    now: store.now(),
                };
                let done = super::board_sessions::needed_units(&store.queue_env())
                    .and_then(|needed| settle_exited(&env, &stopped, &needed));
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
    })
}

/// [`tell_away`] over the stores, its pointers typed or parked. **Blocking.**
fn workers_away(
    coordination: &crate::coordination::service::CoordinationService,
    directory: &dyn crate::fleet::directory::LinkDirectory,
    handle: &tokio::runtime::Handle,
    watch: &LostWatch,
    snapshot: &micold_core::platform::client_api::messages::Snapshot,
    units: &[StoredUnit],
    pods: &[micold_core::coordination::worker_pod::WorkerRecord],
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

/// Close every open question of `unit`, whose worker is gone.
pub(super) fn close_questions_of(
    env: &MessageEnv<'_>,
    coordinator: &str,
    unit: &str,
) -> Result<(), CoordinatorCallError> {
    let mine = |m: &StoredMessage| m.message.unit.as_deref() == Some(unit);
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

/// The tool a worker's daemon reports after `send_parent_input` typed `text` into the
/// coordinator's session (FR-031): recorded, never a pointer (the text is already there).
pub const PARENT_INPUT: &str = "send_parent_input";

/// The `event` type of a [`PARENT_INPUT`] record.
pub const PARENT_INPUT_EVENT: &str = "parent_input";

/// Record a worker's `send_parent_input` of `text` (FR-031): one `event` to its coordinator,
/// stored already acknowledged, so it is history and never an inbox item or a pointer.
pub fn record_parent_input(
    env: &MessageEnv<'_>,
    unit: &StoredUnit,
    session: &str,
    text: &str,
) -> Result<StoredMessage, CoordinatorCallError> {
    let event = NewMessage {
        coordinator: unit.record.coordinator.as_str().to_owned(),
        kind: MessageKind::Event,
        from_session: session.to_owned(),
        to_session: None,
        unit: Some(unit.record.id.as_str().to_owned()),
        request_id: new_id(),
        reply_to: None,
        subject: PARENT_INPUT_EVENT.to_owned(),
        body: clipped(text, micold_core::coordination::message::MAX_BODY_BYTES).to_owned(),
        options: vec![],
        outcome: None,
        prs: vec![],
        event_type: Some(PARENT_INPUT_EVENT.to_owned()),
    };
    validate(&event).map_err(message_error)?;
    let stored = match env.messages.insert(event, env.now).map_err(internal)? {
        Insert::New(stored) | Insert::Replay(stored) => stored,
        Insert::Mismatch => return Err(refusal("internal", "a fresh request id clashed")),
    };
    let patch = StatePatch {
        acked_at: Some(env.now),
        ..Default::default()
    };
    env.messages.patch(&stored.id, &patch).map_err(internal)?;
    Ok(stored)
}

/// `text` cut to at most `max` bytes on a character boundary: the record keeps the start of a
/// longer input.
pub(crate) fn clipped(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Serve messaging `tool` for `caller` with JSON `args`: the result and the pointers to deliver.
pub fn serve(
    env: &MessageEnv<'_>,
    caller: &Caller,
    tool: &str,
    args: &str,
) -> Result<(Value, Vec<Pointer>), CoordinatorCallError> {
    let args: Value =
        serde_json::from_str(args).map_err(|e| refusal("invalid_argument", e.to_string()))?;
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
            let request_id = str_arg(&args, "request_id")
                .filter(|v| !v.trim().is_empty())
                .map_or_else(new_id, str::to_owned);
            let question = NewMessage {
                coordinator: unit.record.coordinator.as_str().to_owned(),
                kind: MessageKind::Question,
                from_session: session.clone(),
                to_session: None,
                unit: Some(unit.record.id.as_str().to_owned()),
                request_id: request_id.clone(),
                reply_to: None,
                subject: required(&args, "subject")?.to_owned(),
                body: str_arg(&args, "body").unwrap_or_default().to_owned(),
                options,
                outcome: None,
                prs: vec![],
                event_type: None,
            };
            // Questions are answered by request id, so it names one asker per coordinator.
            let taken = env
                .messages
                .list(&question.coordinator)
                .map_err(internal)?
                .into_iter()
                .any(|(m, _)| {
                    m.message.kind == MessageKind::Question
                        && m.message.request_id == request_id
                        && m.message.from_session != *session
                });
            if taken {
                return Err(refusal(
                    "request_mismatch",
                    "another worker's question uses this request id",
                ));
            }
            let (_, pointer) = store(env, question)?;
            Ok((
                json!({ "request_id": request_id }),
                pointer.into_iter().collect(),
            ))
        }
        ("report_done", Caller::Worker { unit, session }) => {
            let outcome = Outcome::parse(required(&args, "outcome")?).ok_or_else(|| {
                refusal("invalid_argument", "outcome must be succeeded or failed")
            })?;
            let request_id = str_arg(&args, "request_id")
                .filter(|v| !v.trim().is_empty())
                .map_or_else(new_id, str::to_owned);
            let done = NewMessage {
                coordinator: unit.record.coordinator.as_str().to_owned(),
                kind: MessageKind::Done,
                from_session: session.clone(),
                to_session: None,
                unit: Some(unit.record.id.as_str().to_owned()),
                request_id,
                reply_to: None,
                subject: format!("done: {}", outcome.as_str()),
                body: str_arg(&args, "body").unwrap_or_default().to_owned(),
                options: vec![],
                outcome: Some(outcome),
                prs: prs_of(unit, &args)?,
                event_type: None,
            };
            let (stored, pointer) = store(env, done)?;
            Ok((json!({ "id": stored.id }), pointer.into_iter().collect()))
        }
        (PARENT_INPUT, Caller::Worker { unit, session }) => {
            let stored = record_parent_input(env, unit, session, required(&args, "text")?)?;
            Ok((json!({ "id": stored.id }), vec![]))
        }
        (PARENT_INPUT, Caller::Coordinator { .. }) => Err(refusal(
            "not_found",
            "a coordinator has no parent to record input for",
        )),
        ("read_inbox", _) => {
            let (coordinator, reader) = match caller {
                Caller::Coordinator { id, .. } => (id.clone(), None),
                Caller::Worker { unit, session } => (
                    unit.record.coordinator.as_str().to_owned(),
                    Some(session.clone()),
                ),
            };
            let acks: Vec<String> = match args.get("ack") {
                None | Some(Value::Null) => vec![],
                Some(v) => serde_json::from_value(v.clone())
                    .map_err(|_| refusal("invalid_argument", "ack must be a list of ids"))?,
            };
            let all = env.messages.list(&coordinator).map_err(internal)?;
            for id in &acks {
                let Some((m, _)) = all.iter().find(|(m, _)| &m.id == id) else {
                    continue;
                };
                if m.message.to_session != reader {
                    continue;
                }
                let patch = StatePatch {
                    acked_at: Some(env.now),
                    pointer_pending: Some(false),
                    ..Default::default()
                };
                env.messages.patch(id, &patch).map_err(internal)?;
            }
            let all = env.messages.list(&coordinator).map_err(internal)?;
            let listed = inbox(&all, reader.as_deref());
            Ok((inbox_value(&all, &listed, reader.is_none()), vec![]))
        }
        ("answer_question", Caller::Coordinator { id, session }) => {
            let request_id = required(&args, "request_id")?;
            let text = match (str_arg(&args, "text"), str_arg(&args, "option")) {
                (Some(text), None) => text.to_owned(),
                (None, Some(option)) => option.to_owned(),
                _ => {
                    return Err(refusal(
                        "invalid_argument",
                        "give exactly one of text and option",
                    ))
                }
            };
            let (question, _) = find_question(env, id, request_id)?;
            if user_only(&question.message) {
                let what = if is_proposal(&question.message) {
                    "whether your proposal is confirmed"
                } else {
                    "whether a worker goes on after its checks failed this often"
                };
                return Err(refusal(
                    "user_only",
                    format!("{what} is the user's question: {USER_ANSWERS_AT}"),
                ));
            }
            let pointer = answer(
                env,
                id,
                request_id,
                &AnsweredBy::Coordinator,
                session,
                &text,
            )?;
            Ok((
                json!({ "answered_by": "coordinator" }),
                pointer.into_iter().collect(),
            ))
        }
        ("escalate_question", Caller::Coordinator { id, .. }) => {
            let (question, state) = find_question(env, id, required(&args, "request_id")?)?;
            if let Err(refused) = check_answer(&state) {
                let all = env.messages.list(id).map_err(internal)?;
                return Err(answer_refusal(
                    refused,
                    answer_text(&all, &question.id).as_deref(),
                ));
            }
            let patch = StatePatch {
                escalated_at: Some(env.now),
                ..Default::default()
            };
            env.messages.patch(&question.id, &patch).map_err(internal)?;
            let mut value = json!({ "escalated": true });
            if user_only(&question.message) {
                value["user_only"] = json!(true);
                value["next"] = json!(USER_ANSWERS_AT);
            }
            Ok((value, vec![]))
        }
        ("close_unit", Caller::Coordinator { id, .. }) => {
            // The unit's id is all that `list_queue` and `item_blocked` name of a worker that stopped,
            // and closing it is how its item ends (#2814 FR-036).
            let session = required(&args, "session")?;
            let unit = env
                .units
                .units()
                .map_err(internal)?
                .into_iter()
                .find(|u| {
                    u.record.coordinator.as_str() == id
                        && (u.session_id.as_deref() == Some(session)
                            || u.record.id.as_str() == session)
                })
                .ok_or_else(|| not_found("unit of this coordinator"))?;
            env.units
                .set_state(&unit.record.id, UnitState::Done)
                .map_err(internal)?;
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

/// Which of `coordinators` holds question `request_id`.
pub fn locate_question(
    env: &MessageEnv<'_>,
    coordinators: &[String],
    request_id: &str,
) -> Result<String, CoordinatorCallError> {
    for coordinator in coordinators {
        if find_question(env, coordinator, request_id).is_ok() {
            return Ok(coordinator.clone());
        }
    }
    Err(not_found("question"))
}

/// The user `user` answers question `request_id` (FR-033, contracts/client-api.md): exactly one
/// of `text` and `option`, refused `invalid_answer` otherwise or when blank. The question as stored
/// now and the pointer due to its reader.
pub fn user_answer(
    env: &MessageEnv<'_>,
    coordinators: &[String],
    request_id: &str,
    user: &str,
    text: Option<&str>,
    option: Option<&str>,
) -> Result<(QuestionRow, Option<Pointer>), CoordinatorCallError> {
    let invalid = || {
        refusal(
            "invalid_answer",
            "give exactly one non-blank text or option",
        )
    };
    let text = match (text, option) {
        (Some(t), None) | (None, Some(t)) if !t.trim().is_empty() => t,
        _ => return Err(invalid()),
    };
    let coordinator = locate_question(env, coordinators, request_id)?;
    if is_proposal(&find_question(env, &coordinator, request_id)?.0.message) {
        return Err(refusal(
            "use_the_proposal",
            "a proposal is confirmed or declined with its own buttons; nothing was answered",
        ));
    }
    let pointer = answer(
        env,
        &coordinator,
        request_id,
        &AnsweredBy::User(user.to_owned()),
        &format!("user:{user}"),
        text,
    )?;
    Ok((current_row(env, &coordinator, request_id)?, pointer))
}

/// Dismiss question `request_id` (FR-036): only an `asker gone` question is dismissed; any other
/// is refused `question_closed` (an open one is answered, not dismissed).
pub fn dismiss(
    env: &MessageEnv<'_>,
    coordinators: &[String],
    request_id: &str,
) -> Result<QuestionRow, CoordinatorCallError> {
    let coordinator = locate_question(env, coordinators, request_id)?;
    let (question, state) = find_question(env, &coordinator, request_id)?;
    if question_status(&state) != QuestionStatus::AskerGone {
        return Err(refusal(
            "question_closed",
            "only a question whose asker is gone is dismissed",
        ));
    }
    let patch = StatePatch {
        dismissed_at: Some(env.now),
        ..Default::default()
    };
    env.messages.patch(&question.id, &patch).map_err(internal)?;
    current_row(env, &coordinator, request_id)
}

fn current_row(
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
    pub(crate) fn coordinator_ids(&self) -> Result<Vec<String>, CoordinatorCallError> {
        use micold_core::fleet::store::CoordinatorStore;
        Ok(self
            .coordinators
            .list()
            .map_err(internal)?
            .into_iter()
            .map(|c| c.id.to_string())
            .collect())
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
        Ok(rows)
    }

    /// The sessions of `running` units the exit watch found lost on its last look (#2823).
    pub(crate) fn lost(&self) -> std::collections::BTreeSet<String> {
        self.lost
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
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
        user: &str,
        request_id: &str,
        text: Option<&str>,
        option: Option<&str>,
        now: i64,
    ) -> Result<(QuestionRow, Option<Pointer>), CoordinatorCallError> {
        let ids = self.coordinator_ids()?;
        let done = user_answer(&self.message_env(now), &ids, request_id, user, text, option);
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
        let done = dismiss(&self.message_env(now), &ids, request_id);
        self.messages_changed();
        done
    }

    /// A message was stored or changed: the feed lists again (contracts/client-api.md, *Feed*:
    /// a `Question` upsert on store, escalate, answer, ack, asker-gone, dismiss).
    pub fn messages_changed(&self) {
        self.coordinator_runtime.changes().notify_waiters();
    }
}
