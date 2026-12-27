//! Remove a project from its daemon's list (#2061 M4a); no file is touched.
//!
//! Its setup command goes first: adding it again never runs one nobody saved for it, and a store
//! that cannot forget it refuses the whole forget, which the user can try again. A lost answer to
//! the removal follows the user's intent: the command is not put back, as the daemon may have
//! removed the project (#2061 D18).

use std::future::Future;

use micold_core::platform::protocol::messages::ClientMsg;

use super::host::SetupKeeper;
use crate::fleet::ask::DaemonAsk;
use crate::fleet::directory::{find_project, placement_path, ApiError, REQ};
use crate::fleet::list::LIST_DEADLINE;

/// What forgetting a project asks beside the daemon and the kept commands.
pub(crate) trait ForgetHost: DaemonAsk + SetupKeeper {
    /// Drop the setup lock of a forgotten project: the next use makes a new one.
    fn drop_setup_lock(&self, daemon: &str, project: &str);

    /// Drop the registry's placement of project `identity` at `path` on `daemon`, committed when
    /// this returns. A store that fails is logged; the next full reconcile drops it.
    fn drop_placement(
        &self,
        daemon: &str,
        identity: &str,
        path: &str,
    ) -> impl Future<Output = ()> + Send;
}

/// Forget `project` on `daemon`.
pub(crate) async fn run<H: ForgetHost>(
    host: &H,
    daemon: &str,
    project: &str,
) -> Result<(), ApiError> {
    let lock = host.setup_lock(daemon, project);
    let _one_at_a_time = lock.lock().await;
    let (mut link, catalog) = host.open(daemon).await?;
    let found = find_project(&catalog, project)?;
    host.keep_setup(daemon, project, None).await?;
    let remove = ClientMsg::ProjectRemove {
        req: REQ,
        path: found.path.clone(),
    };
    host.ask(&mut link, &remove, LIST_DEADLINE).await?;
    host.drop_setup_lock(daemon, project);
    // #2277 (FR-002, data-model.md *Commit before ack*): committed before the forget is answered,
    // so a relink at once does not list the project again.
    host.drop_placement(daemon, found.identity.as_str(), &placement_path(found))
        .await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::PROJECT;
    use crate::workspaces::fixtures::Keeping;
    use micold_core::platform::client_api::messages::ErrorCode;
    use micold_core::platform::protocol::messages::OperationResult;

    impl ForgetHost for Keeping {
        fn drop_setup_lock(&self, _: &str, _: &str) {
            self.note("unlock");
        }

        async fn drop_placement(&self, _: &str, identity: &str, path: &str) {
            self.note(format!("unplace {identity} {path}"));
        }
    }

    #[tokio::test]
    async fn the_command_goes_before_the_project_and_the_placement_after_it() {
        let host = Keeping::new(Some("make"), |_| Ok(OperationResult::Ack));
        run(&host, "d", PROJECT).await.unwrap();
        let unplaced = "unplace remote:github.com/o/shop /srv/shop";
        assert_eq!(host.notes(), ["keep -", "ask", "unlock", unplaced]);
    }

    #[tokio::test]
    async fn a_refused_removal_keeps_the_placement_and_a_failed_store_asks_nothing() {
        let host = Keeping::new(None, |_| Err(ApiError::refused("busy", "no")));
        assert!(run(&host, "d", PROJECT).await.is_err());
        assert_eq!(host.notes(), ["keep -", "ask"]);
        let mut host = Keeping::new(None, |_| Ok(OperationResult::Ack));
        host.fails = true;
        assert!(run(&host, "d", PROJECT).await.is_err());
        assert_eq!(host.notes(), ["keep -"]);
        let unknown = run(&host, "d", "nope").await.unwrap_err();
        assert_eq!(unknown.code, ErrorCode::NotFound);
    }
}
