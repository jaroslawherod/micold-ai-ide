//! A user puts a question away that nobody waits for any more (`dismiss_question`, FR-036).

use micold_core::coordination::message::{question_status, StatePatch};
use micold_core::platform::client_api::messages::{QuestionRow, QuestionStatus};
use micold_core::platform::protocol::messages::CoordinatorCallError;

use super::answer_question::locate_question;
use crate::coordination::messages::{current_row, find_question, internal, refusal, MessageEnv};

/// Dismiss question `request_id` (FR-036): only an `asker gone` question is dismissed; any other
/// is refused `question_closed` (an open one is answered, not dismissed).
pub fn run(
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::close_unit;
    use crate::coordination::operations::fixtures::{ask, Board};

    #[test]
    fn only_a_question_whose_asker_is_gone_is_dismissed() {
        let board = Board::new();
        let (_, unit) = board.worker("one", "s1");
        ask(&board, "s1", "r1").unwrap();
        let queue = board.coordination.queue_env();
        let env = queue.message_env();
        let all = ["c1".to_owned()];
        assert_eq!(run(&env, &all, "r1").unwrap_err().code, "question_closed");
        close_unit::run(&env, "c1", "s1").unwrap();
        crate::coordination::messages::close_questions_of(&env, "c1", &unit).unwrap();
        run(&env, &all, "r1").unwrap();
        assert_eq!(run(&env, &all, "none").unwrap_err().code, "not_found");
    }
}
