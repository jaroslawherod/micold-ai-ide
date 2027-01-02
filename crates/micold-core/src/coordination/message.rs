//! Durable coordinator messages (#2778 M3, FR-030..FR-039): a worker's question and done report, an
//! answer, and a runtime event, kept by the orchestrator so that a resume, `/clear` or restart loses
//! none and delivers none twice. The rules here are pure; [`MessageStore`] is the store they run
//! on (an in-memory one here, the SQL one in the daemon crate; data-model.md, `messages`).

use std::collections::BTreeMap;
use std::sync::Mutex;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::fleet::store::StoreError;

/// The longest subject, in bytes.
pub const MAX_SUBJECT_BYTES: usize = 200;
/// The longest body, in bytes; longer text goes in a file of the state area.
pub const MAX_BODY_BYTES: usize = 16 * 1024;
/// The `from_session` of a runtime event.
pub const RUNTIME_SENDER: &str = "runtime";

/// What a message is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageKind {
    /// A worker asks its coordinator.
    Question,
    /// The answer to a question (from the coordinator or a user).
    Answer,
    /// A worker reports its work finished.
    Done,
    /// The runtime tells a session something happened (M5, M6 produce the types).
    Event,
}

impl MessageKind {
    /// The stored text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Question => "question",
            Self::Answer => "answer",
            Self::Done => "done",
            Self::Event => "event",
        }
    }

    /// The kind `text` names.
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "question" => Self::Question,
            "answer" => Self::Answer,
            "done" => Self::Done,
            "event" => Self::Event,
            _ => return None,
        })
    }
}

/// How a worker's work ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The work is finished.
    Succeeded,
    /// The work could not be finished.
    Failed,
}

impl Outcome {
    /// The stored text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
        }
    }

    /// The outcome `text` names.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "succeeded" => Some(Self::Succeeded),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

/// A pull request a `done` names (FR-030).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct PrRef {
    /// The project's registry identity.
    pub project: String,
    /// The repository's label within the project.
    pub repository: String,
    /// The pull request number (1 or more).
    pub number: u64,
}

/// `text` cut to at most `max` bytes on a character boundary: the record keeps the start of a
/// longer input.
pub fn clipped(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Who answered a question first.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnsweredBy {
    /// The coordinator's session.
    Coordinator,
    /// A user, by id.
    User(String),
}

impl AnsweredBy {
    /// The stored text: `coordinator` or `user:<id>`.
    pub fn to_text(&self) -> String {
        match self {
            Self::Coordinator => "coordinator".to_owned(),
            Self::User(id) => format!("user:{id}"),
        }
    }

    /// The value `text` stores.
    pub fn parse(text: &str) -> Option<Self> {
        if text == "coordinator" {
            return Some(Self::Coordinator);
        }
        text.strip_prefix("user:")
            .map(|id| Self::User(id.to_owned()))
    }
}

/// A message to store. `from_session` is set by the runtime from the caller, never by the agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMessage {
    /// The coordinator it belongs to.
    pub coordinator: String,
    /// Its kind.
    pub kind: MessageKind,
    /// The sending session, `user:<id>` for a user's answer, [`RUNTIME_SENDER`] for an event.
    pub from_session: String,
    /// The reading session; `None` is the coordinator's own session.
    pub to_session: Option<String>,
    /// The asking unit.
    pub unit: Option<String>,
    /// The request id: a question's own, an answer's question's, an event's transition key.
    pub request_id: String,
    /// The message it answers.
    pub reply_to: Option<String>,
    /// At most [`MAX_SUBJECT_BYTES`].
    pub subject: String,
    /// At most [`MAX_BODY_BYTES`].
    pub body: String,
    /// A question's options.
    pub options: Vec<String>,
    /// A done's outcome.
    pub outcome: Option<Outcome>,
    /// A done's pull requests, or an event's one.
    pub prs: Vec<PrRef>,
    /// An event's type.
    pub event_type: Option<String>,
}

impl NewMessage {
    /// Whether `stored` carries the same input (a replay, FR-033), ignoring what the runtime sets.
    pub fn same_input(&self, stored: &StoredMessage) -> bool {
        let m = &stored.message;
        self.kind == m.kind
            && self.to_session == m.to_session
            && self.unit == m.unit
            && self.reply_to == m.reply_to
            && self.subject == m.subject
            && self.body == m.body
            && self.options == m.options
            && self.outcome == m.outcome
            && self.prs == m.prs
            && self.event_type == m.event_type
    }
}

/// Why a message was refused before it was stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageError {
    /// The subject or body is over its limit.
    TooLarge,
    /// The subject or body is blank.
    Empty,
    /// A pull request number below 1.
    InvalidPr,
}

/// Check `message`'s sizes (FR-030): the subject at most [`MAX_SUBJECT_BYTES`], the body at most
/// [`MAX_BODY_BYTES`]; a question needs a subject; PR numbers are 1 or more.
pub fn validate(message: &NewMessage) -> Result<(), MessageError> {
    if message.subject.len() > MAX_SUBJECT_BYTES || message.body.len() > MAX_BODY_BYTES {
        return Err(MessageError::TooLarge);
    }
    if message.kind == MessageKind::Question && message.subject.trim().is_empty() {
        return Err(MessageError::Empty);
    }
    if message.prs.iter().any(|p| p.number == 0) {
        return Err(MessageError::InvalidPr);
    }
    Ok(())
}

/// A stored message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredMessage {
    /// The runtime-set id (a UUID).
    pub id: String,
    /// Strictly increasing per tenant.
    pub seq: i64,
    /// Unix seconds.
    pub created_at: i64,
    /// What was stored.
    pub message: NewMessage,
}

/// The mutable facts beside a message (data-model.md, `message_state`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MessageState {
    /// The question was escalated to the user.
    pub escalated_at: Option<i64>,
    /// The first answerer; set once.
    pub answered_by: Option<AnsweredBy>,
    /// The answer message.
    pub answer_id: Option<String>,
    /// An `asker gone` question was dismissed.
    pub dismissed_at: Option<i64>,
    /// The asker's session ended or the coordinator was removed.
    pub asker_gone_at: Option<i64>,
    /// The reader acknowledged it.
    pub acked_at: Option<i64>,
    /// A pointer was typed for it and not acknowledged. In a coordinator's inbox: a line that was
    /// typed told of it (#3230), set on every message that the line counted.
    pub pointer_pending: bool,
    /// When `read_inbox` last returned it to the coordinator (#3230); on a message to a worker, when
    /// that worker was resumed to read it (#3552).
    pub listed_at: Option<i64>,
    /// When it left the coordinator's inbox as out of date (#3230).
    pub withdrawn_at: Option<i64>,
}

/// A change to [`MessageState`]; `None` fields stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatePatch {
    /// Set `escalated_at` when unset.
    pub escalated_at: Option<i64>,
    /// Set `dismissed_at` when unset.
    pub dismissed_at: Option<i64>,
    /// Set `asker_gone_at` when unset.
    pub asker_gone_at: Option<i64>,
    /// Set `acked_at` when unset.
    pub acked_at: Option<i64>,
    /// Set `pointer_pending`.
    pub pointer_pending: Option<bool>,
    /// Set `listed_at`, also when it is set.
    pub listed_at: Option<i64>,
    /// Set `withdrawn_at` when unset.
    pub withdrawn_at: Option<i64>,
}

impl MessageState {
    /// Apply `patch`: a time already set is kept, but `listed_at` is the last one.
    pub fn apply(&mut self, patch: &StatePatch) {
        self.escalated_at = self.escalated_at.or(patch.escalated_at);
        self.dismissed_at = self.dismissed_at.or(patch.dismissed_at);
        self.asker_gone_at = self.asker_gone_at.or(patch.asker_gone_at);
        self.acked_at = self.acked_at.or(patch.acked_at);
        if let Some(p) = patch.pointer_pending {
            self.pointer_pending = p;
        }
        self.listed_at = patch.listed_at.or(self.listed_at);
        self.withdrawn_at = self.withdrawn_at.or(patch.withdrawn_at);
    }
}

/// A question's status as the user sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QuestionStatus {
    /// Open.
    Pending,
    /// Answered (by the coordinator or a user).
    Answered,
    /// The asker's session ended before an answer.
    AskerGone,
    /// An `asker gone` question was dismissed.
    Dismissed,
}

/// The status of a question with `state`.
pub fn question_status(state: &MessageState) -> QuestionStatus {
    if state.answered_by.is_some() {
        QuestionStatus::Answered
    } else if state.dismissed_at.is_some() {
        QuestionStatus::Dismissed
    } else if state.asker_gone_at.is_some() {
        QuestionStatus::AskerGone
    } else {
        QuestionStatus::Pending
    }
}

/// Why an answer was not recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnswerRefusal {
    /// Someone answered first: who, and the answer's id.
    AlreadyAnswered(AnsweredBy, Option<String>),
    /// The asker is gone or the question was dismissed.
    Closed,
}

/// Whether a question in `state` takes an answer (FR-033): the first answer wins, a closed one
/// takes none.
pub fn check_answer(state: &MessageState) -> Result<(), AnswerRefusal> {
    if let Some(by) = &state.answered_by {
        return Err(AnswerRefusal::AlreadyAnswered(
            by.clone(),
            state.answer_id.clone(),
        ));
    }
    if state.dismissed_at.is_some() || state.asker_gone_at.is_some() {
        return Err(AnswerRefusal::Closed);
    }
    Ok(())
}

/// The reader of an answer to a question with `question_seq` asked by `asker` (FR-037): the asker,
/// unless the asking unit already reported done after the question; then the coordinator
/// (`None`), which lists it as a notice.
pub fn answer_reader(
    asker: &str,
    question_seq: i64,
    latest_done_seq: Option<i64>,
) -> Option<String> {
    match latest_done_seq {
        Some(done) if done > question_seq => None,
        _ => Some(asker.to_owned()),
    }
}

/// Whether a new message for a reader needs a pointer typed (FR-034, FR-035): only when none of
/// the reader's unacknowledged messages has one outstanding. Edge triggered; no timer.
pub fn needs_pointer<'a>(reader_states: impl IntoIterator<Item = &'a MessageState>) -> bool {
    !reader_states
        .into_iter()
        .any(|s| s.pointer_pending && s.acked_at.is_none())
}

/// The pointer line typed into a reader's session.
pub fn pointer_text(count: usize) -> String {
    let noun = if count == 1 { "message" } else { "messages" };
    format!("{count} {noun}, call `read_inbox`")
}

/// One reader's inbox, oldest first (FR-034).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inbox {
    /// Open questions (coordinator), acknowledged ones too.
    pub questions: Vec<StoredMessage>,
    /// Unacknowledged done reports (coordinator).
    pub dones: Vec<StoredMessage>,
    /// Unacknowledged answers (worker).
    pub answers: Vec<StoredMessage>,
    /// Unacknowledged events.
    pub events: Vec<StoredMessage>,
    /// Unacknowledged answers given after their asker's done (coordinator, FR-037).
    pub notices: Vec<StoredMessage>,
}

impl Inbox {
    /// Every message listed.
    pub fn len(&self) -> usize {
        self.questions.len()
            + self.dones.len()
            + self.answers.len()
            + self.events.len()
            + self.notices.len()
    }

    /// Nothing listed.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Whether the message `m` in state `s` is in the inbox of `reader` (`None` = the coordinator's
/// session), as [`inbox`] lists it.
pub fn listed(m: &StoredMessage, s: &MessageState, reader: Option<&str>) -> bool {
    m.message.to_session.as_deref() == reader
        && s.asker_gone_at.is_none()
        && s.withdrawn_at.is_none()
        && match m.message.kind {
            // A worker's open question blocks its task, acknowledged or not (#3552). One of the
            // runtime, which has a type, is the user's: it is stored acknowledged to keep it out.
            MessageKind::Question => {
                reader.is_none()
                    && question_status(s) == QuestionStatus::Pending
                    && (m.message.event_type.is_none() || s.acked_at.is_none())
            }
            _ => s.acked_at.is_none(),
        }
}

/// The inbox of `reader` (`None` = the coordinator's session) over one coordinator's `messages`.
/// A worker's question is listed while it is open, also once acknowledged; every other kind is listed until
/// acknowledged (contracts/mcp-tools.md, `read_inbox`). A message whose `asker_gone_at` is set is not
/// delivered, and neither is a withdrawn one (#3230).
pub fn inbox(messages: &[(StoredMessage, MessageState)], reader: Option<&str>) -> Inbox {
    let mut out = Inbox::default();
    let mut sorted: Vec<&(StoredMessage, MessageState)> = messages.iter().collect();
    sorted.sort_by_key(|(m, _)| m.seq);
    for (m, s) in sorted {
        if !listed(m, s, reader) {
            continue;
        }
        let item = m.clone();
        match m.message.kind {
            MessageKind::Question => out.questions.push(item),
            MessageKind::Done => out.dones.push(item),
            MessageKind::Event => out.events.push(item),
            MessageKind::Answer if reader.is_none() => out.notices.push(item),
            MessageKind::Answer => out.answers.push(item),
        }
    }
    out
}

/// What [`MessageStore::insert`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Insert {
    /// Stored now.
    New(StoredMessage),
    /// The same request with the same input was stored before (FR-033).
    Replay(StoredMessage),
    /// The same request with other input was stored before: `request_mismatch`.
    Mismatch,
}

/// Where messages live.
pub trait MessageStore: Send + Sync {
    /// Store `message` at `now` with an empty state, or find its earlier copy by
    /// (coordinator, from_session, request_id, kind).
    fn insert(&self, message: NewMessage, now: i64) -> Result<Insert, StoreError>;
    /// Every message of `coordinator` with its state, oldest first.
    fn list(&self, coordinator: &str) -> Result<Vec<(StoredMessage, MessageState)>, StoreError>;
    /// The messages of every coordinator with their state, oldest first.
    fn list_all(&self) -> Result<Vec<(StoredMessage, MessageState)>, StoreError>;
    /// Apply `patch` to message `id`; false when there is none.
    fn patch(&self, id: &str, patch: &StatePatch) -> Result<bool, StoreError>;
    /// Apply `patch` to every message of `ids`, to all or to none. An id that is not there is passed
    /// over.
    fn mark(&self, ids: &[String], patch: &StatePatch) -> Result<(), StoreError>;
    /// Record `by` and `answer_id` on question `id` when nobody answered it yet (the conditional
    /// update of FR-033); false when someone did.
    fn claim_answer(&self, id: &str, by: &AnsweredBy, answer_id: &str) -> Result<bool, StoreError>;
    /// Undo the claim `answer_id` on question `id` (its answer row could not be stored); false when
    /// the question holds another claim or none.
    fn release_answer(&self, id: &str, answer_id: &str) -> Result<bool, StoreError>;
}

/// An in-memory [`MessageStore`] (tests and the file backend).
#[derive(Default)]
pub struct MemoryMessageStore {
    inner: Mutex<MemoryInner>,
}

#[derive(Default)]
struct MemoryInner {
    seq: i64,
    rows: BTreeMap<String, (StoredMessage, MessageState)>,
}

impl MemoryMessageStore {
    fn lock(&self) -> std::sync::MutexGuard<'_, MemoryInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl MessageStore for MemoryMessageStore {
    fn insert(&self, message: NewMessage, now: i64) -> Result<Insert, StoreError> {
        let mut inner = self.lock();
        let earlier = inner.rows.values().find(|(m, _)| {
            m.message.coordinator == message.coordinator
                && m.message.from_session == message.from_session
                && m.message.request_id == message.request_id
                && m.message.kind == message.kind
        });
        if let Some((m, _)) = earlier {
            return Ok(if message.same_input(m) {
                Insert::Replay(m.clone())
            } else {
                Insert::Mismatch
            });
        }
        inner.seq += 1;
        let stored = StoredMessage {
            id: uuid::Uuid::new_v4().to_string(),
            seq: inner.seq,
            created_at: now,
            message,
        };
        inner
            .rows
            .insert(stored.id.clone(), (stored.clone(), MessageState::default()));
        Ok(Insert::New(stored))
    }

    fn list(&self, coordinator: &str) -> Result<Vec<(StoredMessage, MessageState)>, StoreError> {
        Ok(self
            .list_all()?
            .into_iter()
            .filter(|(m, _)| m.message.coordinator == coordinator)
            .collect())
    }

    fn list_all(&self) -> Result<Vec<(StoredMessage, MessageState)>, StoreError> {
        let mut all: Vec<_> = self.lock().rows.values().cloned().collect();
        all.sort_by_key(|(m, _)| m.seq);
        Ok(all)
    }

    fn patch(&self, id: &str, patch: &StatePatch) -> Result<bool, StoreError> {
        Ok(match self.lock().rows.get_mut(id) {
            Some((_, state)) => {
                state.apply(patch);
                true
            }
            None => false,
        })
    }

    fn mark(&self, ids: &[String], patch: &StatePatch) -> Result<(), StoreError> {
        let mut inner = self.lock();
        for id in ids {
            if let Some((_, state)) = inner.rows.get_mut(id) {
                state.apply(patch);
            }
        }
        Ok(())
    }

    fn claim_answer(&self, id: &str, by: &AnsweredBy, answer_id: &str) -> Result<bool, StoreError> {
        let mut inner = self.lock();
        let Some((_, state)) = inner.rows.get_mut(id) else {
            return Ok(false);
        };
        if state.answered_by.is_some()
            || state.asker_gone_at.is_some()
            || state.dismissed_at.is_some()
        {
            return Ok(false);
        }
        state.answered_by = Some(by.clone());
        state.answer_id = Some(answer_id.to_owned());
        Ok(true)
    }

    fn release_answer(&self, id: &str, answer_id: &str) -> Result<bool, StoreError> {
        let mut inner = self.lock();
        let Some((_, state)) = inner.rows.get_mut(id) else {
            return Ok(false);
        };
        if state.answer_id.as_deref() != Some(answer_id) {
            return Ok(false);
        }
        state.answered_by = None;
        state.answer_id = None;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(from: &str, request: &str) -> NewMessage {
        NewMessage {
            coordinator: "c1".into(),
            kind: MessageKind::Question,
            from_session: from.into(),
            to_session: None,
            unit: Some("u1".into()),
            request_id: request.into(),
            reply_to: None,
            subject: "Which base?".into(),
            body: "main or next".into(),
            options: vec!["main".into(), "next".into()],
            outcome: None,
            prs: vec![],
            event_type: None,
        }
    }

    fn answer(to: Option<&str>, request: &str) -> NewMessage {
        NewMessage {
            kind: MessageKind::Answer,
            from_session: "coord".into(),
            to_session: to.map(str::to_owned),
            options: vec![],
            subject: String::new(),
            body: "main".into(),
            ..question("coord", request)
        }
    }

    fn done(from: &str, prs: Vec<PrRef>) -> NewMessage {
        NewMessage {
            kind: MessageKind::Done,
            outcome: Some(Outcome::Succeeded),
            prs,
            subject: String::new(),
            options: vec![],
            ..question(from, "done-1")
        }
    }

    fn new(insert: Insert) -> StoredMessage {
        match insert {
            Insert::New(m) => m,
            other => panic!("not new: {other:?}"),
        }
    }

    #[test]
    fn ids_are_unique_and_seq_increases() {
        let store = MemoryMessageStore::default();
        let a = new(store.insert(question("w1", "r1"), 1).unwrap());
        let b = new(store.insert(question("w1", "r2"), 2).unwrap());
        assert_ne!(a.id, b.id);
        assert!(b.seq > a.seq);
    }

    #[test]
    fn a_replay_with_the_same_input_finds_the_row_and_other_input_is_a_mismatch() {
        let store = MemoryMessageStore::default();
        let first = new(store.insert(question("w1", "r1"), 1).unwrap());
        assert_eq!(
            store.insert(question("w1", "r1"), 5).unwrap(),
            Insert::Replay(first)
        );
        let mut other = question("w1", "r1");
        other.body = "something else".into();
        assert_eq!(store.insert(other, 6).unwrap(), Insert::Mismatch);
        // Another asker may reuse the id.
        assert!(matches!(
            store.insert(question("w2", "r1"), 7).unwrap(),
            Insert::New(_)
        ));
    }

    #[test]
    fn the_first_answer_wins() {
        let store = MemoryMessageStore::default();
        let q = new(store.insert(question("w1", "r1"), 1).unwrap());
        assert!(store
            .claim_answer(&q.id, &AnsweredBy::User("u7".into()), "a1")
            .unwrap());
        assert!(!store
            .claim_answer(&q.id, &AnsweredBy::Coordinator, "a2")
            .unwrap());
        let (_, state) = store.list("c1").unwrap().remove(0);
        assert_eq!(
            check_answer(&state),
            Err(AnswerRefusal::AlreadyAnswered(
                AnsweredBy::User("u7".into()),
                Some("a1".into())
            ))
        );
        assert_eq!(question_status(&state), QuestionStatus::Answered);
    }

    #[test]
    fn a_closed_question_takes_no_answer() {
        let gone = MessageState {
            asker_gone_at: Some(3),
            ..Default::default()
        };
        assert_eq!(check_answer(&gone), Err(AnswerRefusal::Closed));
        assert_eq!(question_status(&gone), QuestionStatus::AskerGone);
        let dismissed = MessageState {
            dismissed_at: Some(4),
            ..gone
        };
        assert_eq!(question_status(&dismissed), QuestionStatus::Dismissed);
        assert_eq!(check_answer(&MessageState::default()), Ok(()));
    }

    #[test]
    fn one_pointer_per_batch_and_none_while_one_is_outstanding() {
        let none: Vec<MessageState> = vec![];
        assert!(needs_pointer(&none));
        let outstanding = vec![MessageState {
            pointer_pending: true,
            ..Default::default()
        }];
        assert!(!needs_pointer(&outstanding));
        let acked = vec![MessageState {
            pointer_pending: true,
            acked_at: Some(2),
            ..Default::default()
        }];
        assert!(needs_pointer(&acked));
        assert_eq!(pointer_text(1), "1 message, call `read_inbox`");
        assert_eq!(pointer_text(3), "3 messages, call `read_inbox`");
    }

    #[test]
    fn an_answer_after_done_reaches_the_coordinator_as_a_notice() {
        assert_eq!(answer_reader("w1", 4, None), Some("w1".into()));
        assert_eq!(answer_reader("w1", 4, Some(2)), Some("w1".into()));
        assert_eq!(answer_reader("w1", 4, Some(9)), None);

        let store = MemoryMessageStore::default();
        store.insert(answer(None, "r1"), 1).unwrap();
        store.insert(answer(Some("w1"), "r2"), 2).unwrap();
        let all = store.list("c1").unwrap();
        let coordinator = inbox(&all, None);
        assert_eq!(coordinator.notices.len(), 1);
        assert!(coordinator.answers.is_empty());
        let worker = inbox(&all, Some("w1"));
        assert_eq!(worker.answers.len(), 1);
        assert!(worker.notices.is_empty());
    }

    #[test]
    fn done_is_delivered_once() {
        let store = MemoryMessageStore::default();
        let d = new(store.insert(done("w1", vec![]), 1).unwrap());
        assert_eq!(inbox(&store.list("c1").unwrap(), None).dones.len(), 1);
        store
            .patch(
                &d.id,
                &StatePatch {
                    acked_at: Some(2),
                    pointer_pending: Some(false),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(inbox(&store.list("c1").unwrap(), None).is_empty());
    }

    #[test]
    fn an_open_question_is_listed_until_answered_or_closed_also_once_acknowledged() {
        let store = MemoryMessageStore::default();
        let q = new(store.insert(question("w1", "r1"), 1).unwrap());
        let r = new(store.insert(question("w1", "r2"), 1).unwrap());
        // #3552: it still blocks its task, so the one who can answer it has to find it again.
        let acked = StatePatch {
            acked_at: Some(2),
            ..Default::default()
        };
        store.patch(&q.id, &acked).unwrap();
        let open = || {
            let listed = inbox(&store.list("c1").unwrap(), None).questions;
            listed.into_iter().map(|m| m.id).collect::<Vec<_>>()
        };
        assert_eq!(open(), [q.id.clone(), r.id.clone()]);
        store
            .claim_answer(&r.id, &AnsweredBy::Coordinator, "a")
            .unwrap();
        assert_eq!(open(), std::slice::from_ref(&q.id));
        let gone = StatePatch {
            asker_gone_at: Some(3),
            ..Default::default()
        };
        store.patch(&q.id, &gone).unwrap();
        assert!(open().is_empty());

        let mut users = question("w1", "r3");
        users.event_type = Some("worker_setting".to_owned());
        let users = new(store.insert(users, 4).unwrap());
        store.patch(&users.id, &acked).unwrap();
        assert!(open().is_empty(), "the user's alone");
    }

    #[test]
    fn done_pr_list_names_project_repository_and_number() {
        let pr = PrRef {
            project: "octo/app".into(),
            repository: "api".into(),
            number: 12,
        };
        let text = serde_json::to_string(&pr).unwrap();
        assert_eq!(
            text,
            r#"{"project":"octo/app","repository":"api","number":12}"#
        );
        let mut bad = done("w1", vec![PrRef { number: 0, ..pr }]);
        assert_eq!(validate(&bad), Err(MessageError::InvalidPr));
        bad.prs.clear();
        assert_eq!(validate(&bad), Ok(()));
    }

    #[test]
    fn sizes_are_bounded() {
        let mut q = question("w1", "r1");
        q.subject = "x".repeat(MAX_SUBJECT_BYTES + 1);
        assert_eq!(validate(&q), Err(MessageError::TooLarge));
        q.subject = "s".into();
        q.body = "x".repeat(MAX_BODY_BYTES + 1);
        assert_eq!(validate(&q), Err(MessageError::TooLarge));
        q.body.clear();
        q.subject = " ".into();
        assert_eq!(validate(&q), Err(MessageError::Empty));
    }

    #[test]
    fn stored_texts_round_trip() {
        for k in [
            MessageKind::Question,
            MessageKind::Answer,
            MessageKind::Done,
            MessageKind::Event,
        ] {
            assert_eq!(MessageKind::parse(k.as_str()), Some(k));
        }
        for by in [AnsweredBy::Coordinator, AnsweredBy::User("u1".into())] {
            assert_eq!(AnsweredBy::parse(&by.to_text()), Some(by));
        }
        assert_eq!(Outcome::parse("failed"), Some(Outcome::Failed));
    }
}
