//! A user answers whether a worker fixes the trouble of its held task (#3072 FR-015 to FR-017): in one
//! board transaction, so that two answers, or an answer and a read that shows the trouble gone, meet at
//! the board's lock and the first wins.

use micold_core::coordination::board::GoAhead;
use micold_core::coordination::message::{check_answer, AnswerRefusal};
use micold_core::platform::client_api::messages::QuestionRow;
use micold_core::platform::protocol::messages::CoordinatorCallError;

use crate::coordination::holds::{stored, takes_messages, Named};
use crate::coordination::messages::{
    answer_refusal, answer_text, current_row, find_question, internal, refusal, Pointer,
};
use crate::coordination::queue::QueueEnv;

const QUESTION_CLOSED: &str = "question_closed";

/// The user, by id and name, answers the go-ahead question `request_id` of `coordinator` with
/// `option`, one of the two it offers: own words decide nothing. The question as stored now, and the
/// pointers due.
pub fn by_user(
    env: &QueueEnv<'_>,
    coordinator: &str,
    request_id: &str,
    user: (&str, &str),
    text: Option<&str>,
    option: Option<&str>,
) -> Result<(QuestionRow, Vec<Pointer>), CoordinatorCallError> {
    let picked = option.filter(|_| text.is_none());
    let answer = GoAhead::ALL
        .into_iter()
        .find(|a| Some(a.label()) == picked)
        .ok_or_else(|| refusal("invalid_answer", "pick `Go on` or `Leave it`"))?;
    let pointers = stored(env, |board| {
        if board.answer_go_ahead(request_id, answer, user, env.now) {
            return Ok(());
        }
        Err(refusal(QUESTION_CLOSED, ""))
    });
    let pointers = match pointers {
        // The message store is read outside the transaction.
        Err(refused) if refused.code == QUESTION_CLOSED => {
            return Err(late(env, coordinator, request_id)?);
        }
        pointers => pointers?,
    };
    let row = current_row(&env.message_env(), coordinator, request_id)?;
    Ok((row, pointers))
}

/// Why the question takes no answer any more.
fn late(
    env: &QueueEnv<'_>,
    coordinator: &str,
    request_id: &str,
) -> Result<CoordinatorCallError, CoordinatorCallError> {
    let queue = env.queue;
    let env = env.message_env();
    let (question, state) = find_question(&env, coordinator, request_id)?;
    let refused = check_answer(&state).err().unwrap_or(AnswerRefusal::Closed);
    if refused == AnswerRefusal::Closed {
        if let Some(unit) = question.message.unit.as_deref() {
            takes_messages(queue, Named::Unit(unit))?;
        }
        return Ok(refusal(
            QUESTION_CLOSED,
            "what it asks about changed or is over",
        ));
    }
    let all = env.messages.list(coordinator).map_err(internal)?;
    Ok(answer_refusal(
        refused,
        answer_text(&all, &question.id).as_deref(),
    ))
}
