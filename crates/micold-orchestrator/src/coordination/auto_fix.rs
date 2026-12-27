//! Whether workers fix failed checks and conflicts without being asked (#3072): the value of a
//! coordinator and the override of a task. Only a user sets them; agents read them with a task.

use micold_core::coordination::board::AutoFix;
use micold_core::coordination::coordinator::CoordinatorError;
use micold_core::coordination::unit::CoordinatorId;
use micold_core::fleet::store::CoordinatorStore as _;
use micold_core::platform::client_api::messages::{CoordinatorRow, TaskAutoFix, TaskRow};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};

use super::board_store::Loaded;
use super::holds::stored;
use super::messages::Pointer;
use super::operations::Asker;
use super::queue_store::StoredTask;
use crate::coordination::service::CoordinationService;
use crate::trackers::tokens::TokenFailure;

/// The audit action of a changed value of a coordinator.
pub const COORDINATOR_AUTO_FIX_SET: &str = "coordinator.auto_fix_set";
/// The audit action of a changed override of a task.
pub const TASK_AUTO_FIX_SET: &str = "task.auto_fix_set";

fn change_detail(before: AutoFix, after: AutoFix) -> String {
    format!("before={} after={}", before.as_str(), after.as_str())
}

impl Loaded {
    /// The override of `t` and what holds for it.
    pub fn auto_fix_of(&self, t: &StoredTask) -> TaskAutoFix {
        // A coordinator without a row of its own was never set.
        let coordinator = self.auto_fix.get(&t.task.coordinator);
        TaskAutoFix {
            value: t.auto_fix,
            in_force: t.auto_fix.in_force(coordinator.copied().unwrap_or(true)),
        }
    }

    /// Sets the value of `coordinator` for `actor`. The same value changes nothing.
    fn set_coordinator_auto_fix(&mut self, actor: &str, coordinator: &str, on: bool, now: i64) {
        let Some(value) = self.auto_fix.get_mut(coordinator) else {
            return;
        };
        let before = std::mem::replace(value, on);
        if before != on {
            let detail = change_detail(before.into(), on.into());
            self.audit(actor, COORDINATOR_AUTO_FIX_SET, coordinator, &detail, now);
        }
    }

    /// See [`Self::set_coordinator_auto_fix`].
    fn set_task_auto_fix(&mut self, actor: &str, task: &str, value: AutoFix, now: i64) {
        let Some(t) = self.tasks.iter_mut().find(|t| t.task.id == task) else {
            return;
        };
        let before = std::mem::replace(&mut t.auto_fix, value);
        if before != value {
            let detail = change_detail(before, value);
            self.audit(actor, TASK_AUTO_FIX_SET, task, &detail, now);
        }
    }
}

/// What an agent reads of it (contracts/agent-tools-and-events.md).
pub(super) fn auto_fix_value(t: &StoredTask, loaded: &Loaded) -> Value {
    let TaskAutoFix { value, in_force } = loaded.auto_fix_of(t);
    json!({"in_force": AutoFix::from(in_force), "override": value})
}

impl CoordinationService {
    /// A user sets the value of `coordinator` (`set_coordinator_auto_fix`). The board runs with it in
    /// the same transaction, and the feed wakes. **Blocking.**
    pub fn set_coordinator_auto_fix(
        &self,
        actor: &str,
        coordinator: &str,
        on: bool,
    ) -> Result<CoordinatorRow, TokenFailure> {
        let id = CoordinatorId::new(coordinator);
        if id == CoordinatorId::implicit() {
            return Err(CoordinatorError::ReservedName.into());
        }
        if self.coordinators.get(&id)?.is_none() {
            return Err(CoordinatorError::NotFound.into());
        }
        let env = self.queue_env();
        let told = stored(&env, |b| {
            b.set_coordinator_auto_fix(actor, coordinator, on, env.now);
            Ok(())
        });
        self.messages_changed();
        let told = told.map_err(|error| TokenFailure::Store(error.message))?;
        self.outbox.park(self.now(), told);
        self.coordinator_row(&id)
    }

    /// A user sets the override of `task` (`set_task_auto_fix`), as [`Self::set_coordinator_auto_fix`]
    /// does. **Blocking.**
    pub fn set_task_auto_fix(
        &self,
        actor: &str,
        task: &str,
        value: AutoFix,
    ) -> Result<(TaskRow, Option<Pointer>), CoordinatorCallError> {
        let env = self.queue_env();
        let told = stored(&env, |b| {
            Asker::User.open(b.task(task))?;
            b.set_task_auto_fix(actor, task, value, env.now);
            Ok(())
        });
        self.changed_by_user(task, told)
    }
}
