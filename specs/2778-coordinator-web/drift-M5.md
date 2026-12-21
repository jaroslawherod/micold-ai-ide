# M5 drift from plan and tasks

- **Queue tools and roles (T063).** The six queue tools ship as `Operation::Message` (as the M3
  messaging tools, D21/D22); a worker's call is refused by the orchestrator with the refusal row
  `worker_queue` instead of a configurable `RoleRow` (ledger D25).
- **Reorder (T065).** The queue pane moves a task with Up and Down buttons per row instead of drag;
  each press is one `reorder_queue_task`. Reachable by keyboard and screen reader.
- **Capacity watch (T062).** Capacity transitions besides a unit's end (a coordinator turning
  `running`, an online daemon set change, a selection change) are found by the orchestrator's own
  2 s look (`messages::watch_worker_exits`), which compares a fingerprint and bumps the capacity
  version on a change; the coordinator never polls. The first look after a boot counts as a
  transition, so a waiting coordinator hears `capacity_free` after a restart (nothing starts).
- **A worker ended from a window (M4 follow-up).** A running unit whose session is missing from an
  online daemon's snapshot on two looks in a row (10 s apart) is settled as exited
  (`messages::gone_sessions`); a session that the snapshot has not caught up with is never ended.
- **Kind queue e2e coverage (T057).** `coordinator/queue.rs` covers enqueue order and refusals,
  reorder starts nothing, each `start_task` refusal but `no_capacity`, at most one start for two
  calls at once, one `capacity_free` on a unit's end not doubled while unacknowledged, and
  `task_blocked` on a cancelled prerequisite. Gate N with `no_capacity`, the stop/enqueue/start
  again case and restart are covered by the stack spec (gate of one) and the SQL store tests, not
  on kind: setting `per_unit_mib` per kind daemon was not wired. The unreachable-repository cause
  has no case yet.
