//! The running workers of a coordinator (`list_sessions`).

use std::time::Duration;

use futures_util::future::join_all;
use micold_core::coordination::message::{MessageKind, MessageStore};
use micold_core::coordination::unit::{CoordinatorId, StoredUnit, UnitState};
use micold_core::platform::client_api::messages::{
    ContentEntry, EntryKind, Role, SessionState, Snapshot,
};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::Value;
use tokio::runtime::Handle;

use super::workers::{session_place, unit_row, Workers};
use crate::coordination::coordinator_calls::{internal, store_error};
use crate::coordination::daemons::ReadSession;

/// The most characters of a session's last text in its row.
const LAST_TEXT_CHARS: usize = 200;

/// How long one row waits for its session's transcript; the list does not fail for it.
const LAST_TEXT_DEADLINE: Duration = Duration::from_secs(3);

/// A row for each running worker of `id`, with its session as `snapshot` has it, the last thing it
/// said and whether a question is open (#2902). **Blocking.**
pub fn run(
    host: &dyn ReadSession,
    handle: &Handle,
    workers: Workers<'_>,
    messages: Option<&dyn MessageStore>,
    snapshot: &Snapshot,
    id: &CoordinatorId,
) -> Result<Vec<Value>, CoordinatorCallError> {
    let units = workers.units.units().map_err(internal)?;
    let running: Vec<&StoredUnit> = units
        .iter()
        .filter(|u| &u.record.coordinator == id && u.record.state == UnitState::Running)
        .collect();
    let asked = match messages {
        Some(store) => store.list(id.as_str()).map_err(store_error)?,
        None => Vec::new(),
    };
    let texts = handle.block_on(join_all(
        running
            .iter()
            .map(|unit| last_text(host, snapshot, workers, unit)),
    ));
    let rows = running.into_iter().zip(texts).map(|(unit, text)| {
        let waits = snapshot
            .sessions
            .iter()
            .any(|s| Some(&s.id) == unit.session_id.as_ref() && s.state == SessionState::Waiting);
        let unanswered = asked.iter().any(|(m, state)| {
            m.message.kind == MessageKind::Question
                && m.message.event_type.is_none()
                && m.message.unit.as_deref() == Some(unit.record.id.as_str())
                && state.answered_by.is_none()
                && state.dismissed_at.is_none()
                && state.asker_gone_at.is_none()
        });
        let mut row = unit_row(snapshot, workers.projects, unit);
        row["last_text"] = text.into();
        row["question_open"] = (waits || unanswered).into();
        row
    });
    Ok(rows.collect())
}

/// The last thing the session of `unit` said; `None` when it said nothing or cannot be read now.
async fn last_text(
    host: &dyn ReadSession,
    snapshot: &Snapshot,
    workers: Workers<'_>,
    unit: &StoredUnit,
) -> Option<String> {
    let (session, project, _) = session_place(snapshot, unit, workers.lost).ok()?;
    let read = host.read_session(&unit.daemon, &project, &session);
    let entries = tokio::time::timeout(LAST_TEXT_DEADLINE, read).await;
    short(&entries.ok()?.ok()?)
}

/// The last text of the session's own agent among `entries`, on one line, cut to
/// [`LAST_TEXT_CHARS`].
fn short(entries: &[ContentEntry]) -> Option<String> {
    let said = entries.iter().rev().find(|e| {
        e.role == Role::Assistant && e.kind == EntryKind::Text && e.parent_tool_use_id.is_none()
    })?;
    let words = said.text.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.chars().count() <= LAST_TEXT_CHARS {
        return (!words.is_empty()).then_some(words);
    }
    let head: String = words.chars().take(LAST_TEXT_CHARS - 1).collect();
    Some(head + "…")
}

#[cfg(test)]
mod tests {
    use futures_util::future::{BoxFuture, FutureExt};

    use super::*;
    use crate::coordination::daemons::{Answer, ListSessions};
    use crate::coordination::operations::fixtures::{ask, listed, Board};

    /// A daemon whose session has written nothing.
    struct Silent;

    impl ListSessions for Silent {
        fn list(&self) -> BoxFuture<'_, Snapshot> {
            async { listed("s1") }.boxed()
        }
    }

    impl ReadSession for Silent {
        fn read_session<'a>(
            &'a self,
            _: &'a str,
            _: &'a str,
            _: &'a str,
        ) -> Answer<'a, Vec<ContentEntry>> {
            async { Ok(Vec::new()) }.boxed()
        }
    }

    #[test]
    fn a_coordinator_lists_its_own_running_workers_alone_and_their_open_questions() {
        let board = Board::new();
        board.worker("one", "s1");
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let of = |id: &str| {
            let id = CoordinatorId::new(id);
            let messages: &dyn MessageStore = &*board.coordination.messages;
            board.workers(|workers| {
                let snapshot = listed("s1");
                run(
                    &Silent,
                    runtime.handle(),
                    workers,
                    Some(messages),
                    &snapshot,
                    &id,
                )
                .unwrap()
            })
        };
        assert_eq!(of("c1")[0]["ref"], "Shop / one");
        assert_eq!(of("c1")[0]["running"], true);
        assert_eq!(of("c1")[0]["last_text"], Value::Null);
        assert_eq!(of("c1")[0]["question_open"], false);
        assert!(of("c2").is_empty());

        ask(&board, "s1", "r1").unwrap();
        assert_eq!(of("c1")[0]["question_open"], true);
    }
}
