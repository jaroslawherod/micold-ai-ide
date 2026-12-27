//! A worker asks its coordinator (`ask_coordinator`, FR-030).

use micold_core::coordination::message::{MessageKind, NewMessage};
use micold_core::coordination::unit::StoredUnit;
use micold_core::platform::protocol::messages::CoordinatorCallError;

use crate::coordination::holds::worker_may_act;
use crate::coordination::messages::{internal, refusal, store, Pointer};
use crate::coordination::queue::QueueEnv;

/// What is asked.
pub struct Question<'a> {
    pub request_id: String,
    pub subject: &'a str,
    pub body: &'a str,
    pub options: Vec<String>,
}

/// Store `question` of the worker `unit`, whose session is `session`: the pointer of its reader. The
/// same one again changes nothing.
pub fn run(
    env: &QueueEnv<'_>,
    unit: &StoredUnit,
    session: &str,
    question: Question<'_>,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    worker_may_act(env.queue, unit.record.id.as_str())?;
    let question = NewMessage {
        coordinator: unit.record.coordinator.as_str().to_owned(),
        kind: MessageKind::Question,
        from_session: session.to_owned(),
        to_session: None,
        unit: Some(unit.record.id.as_str().to_owned()),
        request_id: question.request_id,
        reply_to: None,
        subject: question.subject.to_owned(),
        body: question.body.to_owned(),
        options: question.options,
        outcome: None,
        prs: vec![],
        event_type: None,
    };
    // Questions are answered by request id, so it names one asker per coordinator.
    let mut all = env
        .messages
        .list(&question.coordinator)
        .map_err(internal)?
        .into_iter();
    let taken = all.any(|(m, _)| {
        m.message.kind == MessageKind::Question
            && m.message.request_id == question.request_id
            && m.message.from_session != session
    });
    if taken {
        return Err(refusal(
            "request_mismatch",
            "another worker's question uses this request id",
        ));
    }
    store(&env.message_env(), question).map(|(_, pointer)| pointer)
}

#[cfg(test)]
mod tests {
    use crate::coordination::operations::fixtures::{ask, Board};

    #[test]
    fn a_request_id_names_one_asker_of_a_coordinator() {
        let board = Board::new();
        board.worker("one", "s1");
        board.worker("two", "s2");
        ask(&board, "s1", "r1").unwrap();
        ask(&board, "s1", "r1").expect("the same one again");
        assert_eq!(
            ask(&board, "s2", "r1").unwrap_err().code,
            "request_mismatch"
        );
    }

    #[test]
    fn a_worker_asks_nothing_while_its_task_is_on_hold() {
        use crate::coordination::operations::{fixtures::askers, hold_task};
        let board = Board::new();
        let (task, _) = board.worker("one", "s1");
        hold_task::run(&board.coordination.queue_env(), &askers()[0], &task).unwrap();
        assert_eq!(ask(&board, "s1", "r1").unwrap_err().code, "on_hold");
    }
}
