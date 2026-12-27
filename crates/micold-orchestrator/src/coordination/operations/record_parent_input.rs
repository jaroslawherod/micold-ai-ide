//! Keep what a user typed into a worker's own session, for its coordinator's history
//! (`send_parent_input`, FR-031).

use micold_core::coordination::message::{
    validate, Insert, MessageKind, NewMessage, StatePatch, StoredMessage,
};
use micold_core::coordination::unit::StoredUnit;
use micold_core::platform::protocol::messages::CoordinatorCallError;

use crate::coordination::messages::{
    clipped, internal, message_error, new_id, refusal, MessageEnv, PARENT_INPUT_EVENT,
};

/// Record a worker's `send_parent_input` of `text` (FR-031): one `event` to its coordinator,
/// stored already acknowledged, so it is history and never an inbox item or a pointer.
pub fn run(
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::Board;

    #[test]
    fn what_a_user_typed_is_history_and_waits_for_nobody() {
        let board = Board::new();
        board.worker("one", "s1");
        let queue = board.coordination.queue_env();
        let env = queue.message_env();
        let stored = run(&env, &board.unit("s1"), "s1", "stop that").unwrap();
        let all = env.messages.list("c1").unwrap();
        let (kept, state) = all.iter().find(|(m, _)| m.id == stored.id).unwrap();
        assert_eq!(kept.message.body, "stop that");
        assert!(state.acked_at.is_some());
    }
}
