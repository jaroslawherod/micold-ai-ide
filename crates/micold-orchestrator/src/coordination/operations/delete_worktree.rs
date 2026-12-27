//! Remove a worker of a coordinator with its session and its worktrees (`delete_worktree`), where
//! its daemon runs others too. One in a pod of its own goes with the pod (`worker_calls::delete`).

use micold_core::coordination::unit::{CoordinatorId, UnitState};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};
use tokio::runtime::Handle;

use super::workers::{api, session_place, session_refusal, unit_ref, Workers};
use crate::coordination::coordinator_calls::internal;
use crate::coordination::daemons::{EndSession, ListSessions, RemoveWorktree};
use crate::coordination::messages::{session_ended, MessageEnv};

/// Delete the worker of `id` that `target` names. `messages` closes its questions `asker gone`
/// (FR-036). **Blocking.**
pub fn run(
    host: &(impl ListSessions + EndSession + RemoveWorktree + ?Sized),
    handle: &Handle,
    workers: Workers<'_>,
    messages: Option<&MessageEnv<'_>>,
    id: &CoordinatorId,
    target: &str,
) -> Result<Value, CoordinatorCallError> {
    // Only a live one: the worktree of one that ended may be another unit's by now.
    let unit = workers.live(id, target)?;
    let snapshot = handle.block_on(host.list());
    let (session, project, location) = session_place(&snapshot, &unit, workers.lost)?;
    handle
        .block_on(host.end_session(&unit.daemon, &session))
        .map_err(session_refusal)?;
    let locations = match &unit.workspace {
        None => vec![(project, location)],
        Some(workspace) => {
            let at = |path: &String| {
                let found = snapshot.locations.iter().find(|l| &l.id == path);
                found.map(|l| (l.project_id.clone(), l.id.clone()))
            };
            let sources = workspace.sources.iter();
            sources.filter_map(|(_, path)| at(path)).collect()
        }
    };
    for (project, location) in locations {
        handle
            .block_on(host.remove_worktree(&unit.daemon, &project, &location))
            .map_err(api)?;
    }
    match messages {
        // A unit that reported done stays `running` for `close_unit` (FR-026).
        Some(env) => session_ended(env, &unit, UnitState::Stopped).map(drop)?,
        None => workers
            .units
            .set_state(&unit.record.id, UnitState::Stopped)
            .map_err(internal)?,
    }
    Ok(json!({ "ref": unit_ref(workers.projects, &unit), "deleted": true }))
}

#[cfg(test)]
mod tests {
    use futures_util::future::{BoxFuture, FutureExt};
    use micold_core::platform::client_api::messages::Snapshot;

    use super::*;
    use crate::coordination::daemons::Answer;
    use crate::coordination::operations::fixtures::{listed, Board};
    use crate::fleet::directory::ApiError;

    struct Host {
        refuses: bool,
        asked: std::sync::Mutex<Vec<String>>,
    }

    impl ListSessions for Host {
        fn list(&self) -> BoxFuture<'_, Snapshot> {
            async { listed("s1") }.boxed()
        }
    }

    impl EndSession for Host {
        fn end_session<'a>(&'a self, _: &'a str, session: &'a str) -> Answer<'a, ()> {
            self.asked.lock().unwrap().push(format!("end {session}"));
            let ended = match self.refuses {
                true => Err(ApiError::refused("turn_in_progress", "it still answers")),
                false => Ok(()),
            };
            async { ended }.boxed()
        }
    }

    impl RemoveWorktree for Host {
        fn remove_worktree<'a>(&'a self, _: &'a str, _: &'a str, at: &'a str) -> Answer<'a, ()> {
            self.asked.lock().unwrap().push(format!("remove {at}"));
            async { Ok(()) }.boxed()
        }
    }

    #[test]
    fn a_worktree_goes_after_its_session_and_stays_when_that_is_refused() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        for (refuses, want) in [(true, vec!["end s1"]), (false, vec!["end s1", "remove l1"])] {
            let board = Board::new();
            board.worker("one", "s1");
            let host = Host {
                refuses,
                asked: Default::default(),
            };
            let (queue, id) = (board.coordination.queue_env(), CoordinatorId::new("c1"));
            let env = queue.message_env();
            let deleted = board.workers(|w| run(&host, runtime.handle(), w, Some(&env), &id, "s1"));
            assert_eq!(*host.asked.lock().unwrap(), want);
            match deleted {
                Err(refused) => assert_eq!(refused.code, "turn_in_progress"),
                Ok(answer) => assert_eq!(answer["deleted"], true),
            }
            let state = &env.units.units().unwrap()[0].record.state;
            assert_eq!(*state == UnitState::Stopped, !refuses);
        }
    }
}
