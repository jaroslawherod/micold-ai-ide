//! The coordinator message service (#2778 M3, FR-030..FR-039): the messaging tools a worker or a
//! coordinator calls through the orchestrator, the user's answer, and the pointers a stored
//! message types into its reader's session (FR-034, FR-035). Runs over any [`MessageStore`] and
//! [`UnitStore`], so the rules are tested on the in-memory stores; the caller delivers the
//! returned [`Pointer`]s (data-model.md, *Pointer rule*).

use micold_core::client_api::messages::{Answerer, QuestionRow, QuestionStatus};
use micold_core::orchestrator::child_state::on_session_end;
use micold_core::orchestrator::message::question_status;
use micold_core::orchestrator::message::{
    answer_reader, check_answer, inbox, needs_pointer, pointer_text, validate, AnswerRefusal,
    AnsweredBy, Inbox, Insert, MessageError, MessageKind, MessageState, MessageStore, NewMessage,
    Outcome, PrRef, StatePatch, StoredMessage,
};
use micold_core::orchestrator::{StoredUnit, UnitState, UnitStore};
use micold_core::protocol::messages::CoordinatorCallError;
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
    CoordinatorCallError {
        code: code.to_owned(),
        message: message.into(),
    }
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
    let coordinator = stored.message.coordinator.clone();
    let reader = stored.message.to_session.clone();
    let all = env.messages.list(&coordinator).map_err(internal)?;
    let others: Vec<&MessageState> = all
        .iter()
        .filter(|(m, _)| m.id != stored.id && m.message.to_session == reader)
        .map(|(_, s)| s)
        .collect();
    if !needs_pointer(others) {
        return Ok((stored, None));
    }
    let patch = StatePatch {
        pointer_pending: Some(true),
        ..Default::default()
    };
    env.messages.patch(&stored.id, &patch).map_err(internal)?;
    let count = inbox(&all, reader.as_deref()).len().max(1);
    Ok((
        stored,
        Some(Pointer {
            coordinator,
            session: reader,
            text: pointer_text(count),
        }),
    ))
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

fn inbox_value(all: &[(StoredMessage, MessageState)], listed: &Inbox, coordinator: bool) -> Value {
    let rows = |list: &[StoredMessage]| list.iter().map(row).collect::<Vec<_>>();
    if !coordinator {
        return json!({ "answers": rows(&listed.answers), "events": rows(&listed.events) });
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
                "request_id": answer.message.request_id,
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
    if !env
        .messages
        .claim_answer(&question.id, by, &format!("reply:{}", question.id))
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
        request_id: request_id.to_owned(),
        reply_to: Some(question.id.clone()),
        subject: String::new(),
        body: text.to_owned(),
        options: vec![],
        outcome: None,
        prs: vec![],
        event_type: None,
    };
    let (_, pointer) = store(env, reply)?;
    Ok(pointer)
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
    close_questions(env, coordinator, |m| {
        m.message.unit.as_deref() == Some(unit_id)
    })?;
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
    let labels: Vec<String> = match &unit.workspace {
        Some(w) => w.repositories.clone(),
        None => vec![micold_core::orchestrator::repository::identity_label(
            &unit.record.project,
        )],
    };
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
                    acked_at: (m.message.kind != MessageKind::Question).then_some(env.now),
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
            Ok((json!({ "escalated": true }), vec![]))
        }
        ("close_unit", Caller::Coordinator { id, .. }) => {
            let session = required(&args, "session")?;
            let unit = env
                .units
                .units()
                .map_err(internal)?
                .into_iter()
                .find(|u| {
                    u.record.coordinator.as_str() == id && u.session_id.as_deref() == Some(session)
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

impl super::tokens::TokenService {
    /// Every coordinator's id, `implicit` included, in the store's order.
    fn coordinator_ids(&self) -> Result<Vec<String>, CoordinatorCallError> {
        use micold_core::orchestrator::CoordinatorStore;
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
        question_rows(&self.message_env(0), &ids, status)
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
