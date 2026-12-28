//! A coordinator hands a question over to the user (`escalate_question`, FR-033).

use micold_core::coordination::message::{check_answer, StatePatch};
use micold_core::platform::protocol::messages::CoordinatorCallError;

use crate::coordination::messages::{
    answer_refusal, answer_text, find_question, internal, is_go_ahead, refusal, user_only,
    MessageEnv, USER_ANSWERS_AT,
};

/// Escalate question `request_id` of coordinator `id`; one that is closed is refused. Whether only
/// the user may answer it at all.
pub fn run(env: &MessageEnv<'_>, id: &str, request_id: &str) -> Result<bool, CoordinatorCallError> {
    let (question, state) = find_question(env, id, request_id)?;
    if is_go_ahead(&question.message) {
        return Err(refusal(
            "user_only",
            format!("it is before the user already: {USER_ANSWERS_AT}"),
        ));
    }
    if let Err(refused) = check_answer(&state) {
        let all = env.messages.list(id).map_err(internal)?;
        let answer = answer_text(&all, &question.id);
        return Err(answer_refusal(refused, answer.as_deref()));
    }
    let patch = StatePatch {
        escalated_at: Some(env.now),
        ..Default::default()
    };
    env.messages.patch(&question.id, &patch).map_err(internal)?;
    Ok(user_only(&question.message))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::answer_question::by_coordinator;
    use crate::coordination::operations::fixtures::{ask, Board};

    #[test]
    fn an_open_question_is_escalated_and_an_answered_one_is_not() {
        let board = Board::new();
        board.worker("one", "s1");
        ask(&board, "s1", "r1").unwrap();
        let queue = board.coordination.queue_env();
        let env = queue.message_env();
        assert!(
            !run(&env, "c1", "r1").unwrap(),
            "the coordinator may answer it too"
        );
        by_coordinator(&queue, "c1", "cs", "r1", "yes").unwrap();
        assert_eq!(run(&env, "c1", "r1").unwrap_err().code, "already_answered");
    }
}
