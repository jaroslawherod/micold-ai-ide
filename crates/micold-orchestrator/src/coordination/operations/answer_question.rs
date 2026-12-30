//! Answer a worker's question (FR-033, FR-037): its coordinator or a user, the first answer wins, and
//! whoever is late reads the same refusal.

use micold_core::coordination::message::{
    answer_reader, check_answer, AnswerRefusal, AnsweredBy, MessageKind, NewMessage,
};
use micold_core::platform::client_api::messages::QuestionRow;
use micold_core::platform::protocol::messages::CoordinatorCallError;

use crate::coordination::holds::{guard, takes_messages, waits_code, Named};
use crate::coordination::messages::{
    answer_refusal, answer_text, current_row, find_question, internal, is_go_ahead, is_proposal,
    not_found, refusal, store, user_only, MessageEnv, Pointer, USER_ANSWERS_AT,
};
use crate::coordination::queue::QueueEnv;
use crate::coordination::queue_store::SqlQueueStore;

/// The coordinator `id`, whose session is `session`, answers question `request_id` with `text`. How
/// the task of its asker waits, when it is on hold or waits for room after it: the worker reads the
/// answer when it goes on (#2956). And the pointer of the reader, if one is due.
pub fn by_coordinator(
    env: &QueueEnv<'_>,
    id: &str,
    session: &str,
    request_id: &str,
    text: &str,
) -> Result<(Option<&'static str>, Option<Pointer>), CoordinatorCallError> {
    let messages = env.message_env();
    let (question, _) = find_question(&messages, id, request_id)?;
    let later = match question.message.unit.as_deref() {
        Some(unit) => match guard(env.queue, env.units, Named::Unit(unit)) {
            Ok(()) => None,
            Err(refused) => Some(waits_code(&refused).ok_or(refused)?),
        },
        None => None,
    };
    if user_only(&question.message) {
        let what = if is_proposal(&question.message) {
            "whether your proposal is confirmed"
        } else if is_go_ahead(&question.message) {
            "whether a worker fixes the failed checks or the conflict"
        } else {
            "whether a worker goes on after its checks failed this often"
        };
        return Err(refusal(
            "user_only",
            format!("{what} is the user's question: {USER_ANSWERS_AT}"),
        ));
    }
    let by = AnsweredBy::Coordinator;
    let pointer = answer(env.queue, &messages, id, request_id, &by, session, text)?;
    Ok((later, pointer))
}

/// The user `user` answers question `request_id` (FR-033, contracts/client-api.md): exactly one
/// of `text` and `option`, refused `invalid_answer` otherwise or when blank. The question as stored
/// now and the pointer due to its reader.
pub fn by_user(
    queue: &SqlQueueStore,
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
        queue,
        env,
        &coordinator,
        request_id,
        &AnsweredBy::User(user.to_owned()),
        &format!("user:{user}"),
        text,
    )?;
    Ok((current_row(env, &coordinator, request_id)?, pointer))
}

/// Answer question `request_id` of `coordinator` as `by` with `text` (FR-033, FR-037): the first
/// answer wins by the store's conditional update; an answer after the asker's done goes to the
/// coordinator as a notice, but to a worker that has the hand-off of its finished task to do. After that
/// nobody would read it, and it is refused (#3060 FR-034). The pointer for the answer's reader, if one is due.
fn answer(
    queue: &SqlQueueStore,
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
    let checked = check_answer(&state);
    let asker = question.message.unit.as_deref();
    let handing_off = match (&checked, asker) {
        (Err(AnswerRefusal::AlreadyAnswered(..)), _) | (_, None) => false,
        (_, Some(unit)) => takes_messages(queue, Named::Unit(unit))?,
    };
    if let Err(refused) = checked {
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
        .max()
        .filter(|_| !handing_off);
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

/// Which of `coordinators` holds question `request_id`.
pub(in crate::coordination) fn locate_question(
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::{ask, Board};

    #[test]
    fn the_first_answer_wins_and_the_late_one_is_refused_alike_to_a_user_and_a_coordinator() {
        let all = ["c1".to_owned()];
        for user_first in [true, false] {
            let board = Board::new();
            board.worker("one", "s1");
            ask(&board, "s1", "r1").unwrap();
            let env = board.coordination.queue_env();
            let messages = env.message_env();
            let user =
                || by_user(env.queue, &messages, &all, "r1", "ann", Some("yes"), None).map(drop);
            let coordinator = || by_coordinator(&env, "c1", "cs", "r1", "yes").map(drop);
            if user_first { user() } else { coordinator() }.unwrap();
            let late = [user().unwrap_err(), coordinator().unwrap_err()];
            assert_eq!(late[0].code, "already_answered");
            assert_eq!(late[0], late[1]);
        }
    }

    #[test]
    fn an_answer_to_a_worker_on_hold_is_kept_until_its_task_goes_on() {
        use crate::coordination::operations::{fixtures::askers, hold_task};
        let board = Board::new();
        let (task, _) = board.worker("one", "s1");
        ask(&board, "s1", "r1").unwrap();
        let env = board.coordination.queue_env();
        hold_task::run(&env, &askers()[0], &task).unwrap();
        let (later, _) = by_coordinator(&env, "c1", "cs", "r1", "yes").unwrap();
        assert_eq!(later, Some("on_hold"));
    }
}
