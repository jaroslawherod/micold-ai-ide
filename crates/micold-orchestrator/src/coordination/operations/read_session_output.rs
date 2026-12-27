//! The last entries of what a worker's session wrote (`read_session_output`).

use micold_core::coordination::unit::CoordinatorId;
use micold_core::platform::client_api::messages::ContentEntry;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use tokio::runtime::Handle;

use super::workers::{api, session_place, Workers};
use crate::coordination::daemons::ReadSession;

/// The last `lines` entries of the worker of `id` that `target` names. **Blocking.**
pub fn run(
    host: &dyn ReadSession,
    handle: &Handle,
    workers: Workers<'_>,
    id: &CoordinatorId,
    target: &str,
    lines: usize,
) -> Result<Vec<ContentEntry>, CoordinatorCallError> {
    let unit = workers.named(id, target)?;
    let snapshot = handle.block_on(host.list());
    let (session, project, _) = session_place(&snapshot, &unit, workers.lost)?;
    let read = host.read_session(&unit.daemon, &project, &session);
    let mut entries = handle.block_on(read).map_err(api)?;
    Ok(entries.split_off(entries.len().saturating_sub(lines)))
}

#[cfg(test)]
mod tests {
    use futures_util::future::{BoxFuture, FutureExt};
    use micold_core::platform::client_api::messages::Snapshot;
    use serde_json::json;

    use super::*;
    use crate::coordination::daemons::{Answer, ListSessions};
    use crate::coordination::operations::fixtures::{listed, Board};

    struct Host;

    impl ListSessions for Host {
        fn list(&self) -> BoxFuture<'_, Snapshot> {
            async { listed("s1") }.boxed()
        }
    }

    impl ReadSession for Host {
        fn read_session<'a>(
            &'a self,
            _: &'a str,
            _: &'a str,
            _: &'a str,
        ) -> Answer<'a, Vec<ContentEntry>> {
            let said = |n: u32| {
                let entry = json!({ "seq": n, "role": "assistant", "kind": "text", "text": "x" });
                serde_json::from_value(entry).unwrap()
            };
            async move { Ok((1..=3).map(said).collect()) }.boxed()
        }
    }

    #[test]
    fn the_last_entries_are_read_and_only_of_a_worker_of_the_coordinator() {
        let board = Board::new();
        board.worker("one", "s1");
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let read = |id: &str, lines| {
            let id = CoordinatorId::new(id);
            board.workers(|w| run(&Host, runtime.handle(), w, &id, "s1", lines))
        };
        assert_eq!(read("c1", 2).unwrap().len(), 2);
        assert_eq!(read("c1", 9).unwrap().len(), 3);
        assert_eq!(read("c2", 9).unwrap_err().code, "not_found");
    }
}
