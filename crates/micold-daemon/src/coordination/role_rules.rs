//! The permission rules a session's role gives it, in the `--settings` file of each launch.

use std::path::Path;

use micold_core::coordination::coordinator_permissions;
use micold_core::sessions::session::SessionId;
use micold_core::workspaces::depth::Role;

use crate::platform::state::DaemonState;
use crate::sessions::hooks::HookReceiver;

impl DaemonState {
    /// Give `receiver` the rules of `id`, which is about to launch in `cwd`.
    pub(crate) fn give_role_rules(&self, receiver: &HookReceiver, id: SessionId, cwd: &Path) {
        match self.role_of_launch(id, cwd) {
            // A coordinator's rules are held in memory only, so one resumed by a new daemon has
            // none (#3180): without them its settings file would let every tool run unasked.
            Some(Role::Coordinator) if !receiver.holds_role_rules(id) => {
                receiver.set_role_rules(id, self.coordinator_config().rules(cwd));
            }
            // Only where the branch is the worker's own: in the project's checkout `HEAD` may be
            // the default branch (#3360).
            Some(Role::Worker) if self.on_own_branch(id) => {
                receiver.set_role_rules(id, coordinator_permissions::worker());
            }
            _ => {}
        }
    }
}
