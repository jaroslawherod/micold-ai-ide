# Contract: agents' tools and messages

## New tools of a coordinator (`crates/micold-core/src/platform/mcp/tools.rs`)

They are added to `QUEUE_TOOLS` (orch `queue.rs`), to the daemon's list of queue tools (`micold-daemon/src/platform/mcp/tools.rs`) and to the
coordinator's permissions (`coordinator_permissions.rs`). A worker that calls one is refused, as for every queue tool.

| Tool | Input | Answer | Refused |
|---|---|---|---|
| `hold_task` | `task` | the task as `list_queue` shows it | `unknown_task` (also another coordinator's), `task_finished` |
| `resume_task` | `task` | the same | the same |
| `run_task_first` | `task`, `hold?: [task]` | `{ task, room }`; `room` is what is full and which tasks have it | the same; `held_dependency`; `unknown_task` for an id in `hold` of another coordinator |
| `clear_task_first` | `task` | the task | the same |

`run_task_first` without `hold` and without room changes nothing and answers `needs_choice: true` with `room`, so that the coordinator can
ask the user; with `hold: []` it marks the task. Tasks of other coordinators are in `room` as a count per phase, without title.
Each description says: only when the user asked for it; ask the user which tasks to hold.

## Changed

- `list_queue`: a task has `on_hold: { since, by, for }`, `waits_for_room`, `first: { place, lacks }` (`lacks` for room names what is full and the holders, other coordinators' as counts); a phase has `on_hold` beside `paused`.
- `start_task`, refused `on_hold` ("the user put this task on hold: only `resume_task`, on the user's request, takes that away") and
  `kept_for_first` ("this room is kept for \"<title>\", which runs first"). Both are no failed start and count as "no room" for auto-start.
- `create_worktree` and `start_capacity` of a coordinator: `kept_for_first` when a first task keeps the host room (FR-017).
- `send_session_input` to a worker whose task is on hold, or waits for room after it: stored, and the answer has `on_hold: true` or
  `waits_for_room: true` with "it reads it when the task goes on". The same for an answer to its question.
- `start_session` of the unit of such a task: refused `on_hold` or `waits_for_room`. `stop_session`, `interrupt_session`, `close_unit` and
  `delete_worktree` work as today.
- A worker's `record_plan`, `report_plan_invalid`, `report_pr`, `ask_coordinator`, `report_done` while its task is on hold: refused `on_hold` ("your task was put on hold: stop now, you
  are told when it goes on"). What was accepted before counts.
- `item_blocked`, `no_checks`, `review_waiting`, `merged_without_approval`, `item_decided` for a void, `capacity_free` and the pull request events
  of `pr_watch.rs` are not stored for a task on hold (the monitor's state is, so the board shows it). An end is told as today.

## Messages

`resumed`, to the worker, once per hold:

```json
{ "task": "…", "cause": "checks_failed | checks_still_failed | changes_requested | conflict | behind | planned | goes_on",
  "held": { "since": 1700000000, "until": 1700003600, "by": "user" }, "cut_off": true,
  "phase": "implement", "prs": [ … as in returned … ], "reason": null, "note": null, "bounces": 1, "max_ci_bounces": 3,
  "next": "your task was on hold; the turn that ran then was cut off, so what it ran did not finish: look at the workspace first. fix what failed, push, then call report_pr again" }
```

`task_on_hold`, `task_resumed`, `task_first`, `task_first_removed`, to the coordinator: `{ task, title, by, held: [{task, title}], next }`; `next` of
the first says "it is not dead: do not restart, replace or close it, and do not start its work elsewhere".
`still_on_hold`, to the coordinator: `{ first, tasks: [{task, title, phase, since}], next: "ask the user whether they go on; resume_task takes the hold away" }`.

## Prompts

- `crates/micold-core/prompts/coordinator.md` and the coordinator skill: the four tools, only on the user's words; ask which tasks to hold; a
  held task is not dead; `kept_for_first` is no error to work around.
- `crates/micold-core/prompts/worker.md`: what `resumed` says, and to stop when a call answers `on_hold`.
- `briefing.rs`: the tasks on hold with since when and by whom, and the first tasks, for every new session of the coordinator (FR-022).
