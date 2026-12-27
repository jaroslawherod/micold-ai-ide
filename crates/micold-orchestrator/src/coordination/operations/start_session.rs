//! Start a worker's session again in its conversation (`start_session`): one interrupted by a
//! restart of its machine. One that runs is left as it is, and one that ended is not brought back
//! (#2823).

use micold_core::coordination::unit::CoordinatorId;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use tokio::runtime::Handle;

use super::workers::{running, session_place, session_refusal, Workers};
use crate::coordination::daemons::StartSession;

/// Start the worker of `id` that `target` names: the lifecycle it is in. **Blocking.**
pub fn run(
    host: &dyn StartSession,
    handle: &Handle,
    workers: Workers<'_>,
    id: &CoordinatorId,
    target: &str,
) -> Result<&'static str, CoordinatorCallError> {
    let unit = running(workers.named(id, target)?)?;
    workers.awake(&unit)?;
    let snapshot = handle.block_on(host.list());
    let (session, _, _) = session_place(&snapshot, &unit, workers.lost)?;
    handle
        .block_on(host.start_session(&unit.daemon, &session))
        .map_err(session_refusal)
}

#[cfg(test)]
mod tests {
    use futures_util::future::{BoxFuture, FutureExt};
    use micold_core::platform::client_api::messages::Snapshot;

    use super::*;
    use crate::coordination::daemons::{Answer, ListSessions};
    use crate::coordination::operations::fixtures::{askers, listed, Board};
    use crate::coordination::operations::{close_unit, hold_task, resume_task};

    struct Host;

    impl ListSessions for Host {
        fn list(&self) -> BoxFuture<'_, Snapshot> {
            async { listed("s1") }.boxed()
        }
    }

    impl StartSession for Host {
        fn start_session<'a>(&'a self, _: &'a str, _: &'a str) -> Answer<'a, &'static str> {
            async { Ok("running") }.boxed()
        }
    }

    #[test]
    fn a_worker_starts_unless_its_task_is_on_hold_or_it_ended() {
        let board = Board::new();
        let (task, _) = board.worker("one", "s1");
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let id = CoordinatorId::new("c1");
        let start = || board.workers(|w| run(&Host, runtime.handle(), w, &id, "s1"));
        let env = board.coordination.queue_env();
        assert_eq!(start().unwrap(), "running");
        let [_, by] = askers();
        hold_task::run(&env, &by, &task).unwrap();
        assert_eq!(start().unwrap_err().code, "on_hold");
        resume_task::run(&env, &by, &task).unwrap();
        close_unit::run(&env.message_env(), "c1", "s1").unwrap();
        assert_eq!(start().unwrap_err().code, "unit_ended");
    }
}
