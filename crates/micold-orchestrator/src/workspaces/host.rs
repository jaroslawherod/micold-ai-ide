//! What the workspace use cases share: the ports for each project's setup command, for the registry
//! and for the work in hand of a project.

use std::future::Future;
use std::sync::Arc;

use micold_core::platform::protocol::messages::ProjectSnapshot;

use crate::fleet::directory::ApiError;

/// One project's setup lock (#2061 M6a2b): held while its command is changed, sent to the daemon or
/// forgotten with the project, so those never interleave.
pub(crate) type SetupLock = Arc<tokio::sync::Mutex<()>>;

/// Keeps each project's setup command, by daemon and project id, so that it outlives a restart of
/// the daemon, which holds it in memory only.
pub(crate) trait SetupKeeper: Sync {
    /// The lock of `project`'s setup command on `daemon`.
    fn setup_lock(&self, daemon: &str, project: &str) -> SetupLock;

    /// The command kept for `project`.
    fn held_setup(
        &self,
        daemon: &str,
        project: &str,
    ) -> impl Future<Output = Result<Option<String>, ApiError>> + Send;

    /// Keep `command` for `project`, or forget it when `None`.
    fn keep_setup(
        &self,
        daemon: &str,
        project: &str,
        command: Option<&str>,
    ) -> impl Future<Output = Result<(), ApiError>> + Send;
}

/// Places projects in the registry (#2277, FR-001).
pub(crate) trait Placements: Sync {
    /// Place the projects of `daemon`'s catalog that `which` picks, once the daemon accepted them.
    /// A store that cannot be written is logged: the next reconcile on connect places them.
    fn place_added(
        &self,
        daemon: &str,
        which: impl Fn(&ProjectSnapshot) -> bool + Send + Sync,
    ) -> impl Future<Output = ()> + Send;
}

/// Reaches the work in hand of a project.
pub(crate) trait WorkInHand: Sync {
    /// The settings of project `identity` (the registry's id) changed, its token mapping among them
    /// (#2614): work in hand there is handed the token the project maps now.
    fn hand_over_again(&self, identity: &str) -> impl Future<Output = ()> + Send;
}
