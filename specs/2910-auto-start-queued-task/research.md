# Research: auto-start (#2910)

**R1. Where the rules live.** Decision: `Limits` and `KanbanRulesOverride` (kanban.rs), the existing per-project override. Rejected: a separate settings struct (second resolve path, no override-or-default reuse).

**R2. Where the pick is made.** Decision: pure selector in core queue.rs next to `capacity_free_for`, reusing `start_check`. Rejected: the daemon deciding alone (untestable without the daemon) and a new board rule type (heavier, touches `Board` invariants).

**R3. Not retrying a failed start.** Decision: boolean column `auto_start_held` on the task row, set by the auto-start step on a real start failure, cleared by `start_task` and `reorder_task` ("re-queue" in the spec). A no-room refusal and `boot`'s unclaim do not set it. Rejected: deriving it from the latest `StartFailed` move (reorder writes no move row, and no-room failures also record `StartFailed`, so the task would stay stuck); an in-memory set (lost on restart, so a failing task loops after a reboot).

**R4. Where it runs.** Decision: from the async watcher in messages.rs after `capacity_changed` and `board_tick` (only it holds `Shared` and the rows that the start needs), after them. `emit_capacity_free` stays inside those calls and unchanged (FR-011), so a coordinator may see `capacity_free` then `auto_started` for one task; `start_task` is then refused `task_running`. It runs every tick, not only on a capacity version change, so a settings change is seen (FR-007). Rejected: a new watcher (a second loop to keep consistent).

**R5. Sharing the start.** Decision: extract the second half of `serve_queue` into a helper both paths call. Rejected: copying it (duplication budget; drift between `start_task` and auto-start, FR-004 "same effects").

**R6. Wait cap definition.** Decision: count open PLAN items whose `want` targets IMPLEMENT (`WaitCause::Phase` on IMPLEMENT). Rejected: counting all PLAN items (would block the second task while the first still plans, against US1).

**R7. Cap range.** 1..=100, no off value; "off" is `auto_start` (clarification).
