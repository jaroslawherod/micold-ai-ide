# Contract: orchestrator to daemon

`WorkOrder.auto_fix: Option<bool>` and `WorkspaceAccess.auto_fix: Option<bool>` (`crates/micold-core/src/coordination/work_order.rs`): `serde(default, skip_serializing_if = "Option::is_none")`. No capability.

| Case | Behaviour |
|---|---|
| location or workspace of a task's worker | the value in force when the order is built |
| its first start, before the unit is recorded | the same, of the task the start names |
| any other location, clone and worktree orders | absent |
| older daemon | ignores it; its workers have the instructions it was built with |
| older orchestrator | absent; the daemon renders ON |
| order with nothing else in it | booked and held, no socket for git |
| a later order for the same task | replaces the value; absent removes it |
| value changed while a worker runs | order sent again (`Hold::Change`), best effort; the session is not touched |
| daemon restarted | the orders that are sent again carry the value of then |

The daemon holds it in memory by `TaskId`, dropped by `end_task`, never on disk.
