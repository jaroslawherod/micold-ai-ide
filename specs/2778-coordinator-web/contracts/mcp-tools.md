# Contract: agent tools (MCP, `crates/micold-daemon/src/mcp/tools.rs`)

Errors use the existing envelope (`structuredContent.error {category, code, next}`,
`crates/micold-core/src/mcp/errors.rs`); new codes get rows there, with a test that every code in the
table has a row. No result names a daemon, pod or node (FR-013; a scan test over every result of
the e2e runs).

## Coordinator tools, project-qualified (M2)

Ref format: `project / worktree` (project is the registry identity or its display name; resolved
once, unique per tenant). Served by the orchestrator (`CoordinatorCall` over the link, research R4).

| Tool | Args | Behaviour |
|---|---|---|
| `create_worktree` | `{project, branch, parent?}` | authorize project against selection (`project_not_assigned`); placement flow (R5); returns the ref |
| `create_session` | `{ref, prompt?, model?, ...}` as built | start on the worktree's daemon; records the unit with `session_id` |
| `get_session`, `list_sessions`, `read_session_output`, `send_session_input`, `delete_worktree` | as built, refs project-qualified | forwarded as the unchanged `PeerOp` to the unit's daemon; scope = the coordinator's own units only |
| `neighbourhood` | `{}` | the coordinator reports itself as role coordinator, no project (FR-011) |
| `neighbourhood` (worker caller) | `{}` | the worker's `parent` is its coordinator: role `coordinator`, the coordinator's name, the coordinator's session as the parent session, and **no project and no daemon** (FR-011). `send_parent_input` and `read_session_output` on the parent resolve through the same link record. A test covers a worker whose parent is a project-less coordinator |

Refusals: `project_not_assigned` (`next`: ask the user to add the project), `no_capacity`,
`not_found` for a ref that is not one of the coordinator's units, and the built role rows for a
worker caller (`worker_create_session`, `worker_create_worktree`). The selection is read when the
orchestrator handles the call (FR-010).

## Messaging tools (M3)

Agent tools return `event`s through `read_inbox` too (see *Events* below); M3 carries the kind.

| Tool | Callers | Args | Result |
|---|---|---|---|
| `ask_coordinator` | worker | `{subject, body, options?, request_id?}` | `{request_id}`; runtime sets id when absent; same id and same input replays |
| `report_done` | worker | `{outcome: succeeded\|failed, pr?, body}` | `{id}` |
| `read_inbox` | worker, coordinator | `{ack?: [ids]}` | answers and `events` (worker) or questions, dones, `events` and `notices` (coordinator) not yet acknowledged, oldest first; `ack` clears pointers |
| `answer_question` | coordinator | `{request_id, text? , option?}` | `{answered_by}`; `already_answered` names who answered first and what |
| `escalate_question` | coordinator | `{request_id}` | flags it for the user; the coordinator may still answer it |
| `close_unit` | coordinator | `{session}` | moves the unit to `done` (FR-026); `not_found` for a session not its own |
| `send_parent_input` | worker | built | additionally writes a `message` record (FR-031) |

Role rows: `ask_coordinator`, `report_done` refused for a coordinator; `answer_question`,
`escalate_question`, `close_unit` refused for a worker (new `RoleRow`s in
`crates/micold-core/src/mcp/policy.rs`, `RoleRow::ALL`, with refusal rows).

An answer stored after the asking unit's `done` is not pointed at the worker: the coordinator's
`read_inbox` returns it under `notices` (`{request_id, question, answer, answered_by}`) and `ack`
clears it; the worker's `read_inbox` never does (FR-037; rule in data-model.md, *An answer after
`done`*).

## Queue tools (M5, coordinator only)

| Tool | Args | Result and refusals |
|---|---|---|
| `enqueue_task` | `{project, title, brief, after?}` | `{task, position}`; `project_not_assigned`, `empty_brief`, `too_large`, `queue_full`, `unknown_task`, `dependency_cycle` |
| `list_queue` | `{}` | the coordinator's tasks in position order with state, cause, `after`, unit ref (project-qualified, no daemon); never another coordinator's |
| `reorder_task` | `{task, position}` | `{position}`; `not_found`, `task_running`, `task_finished` |
| `set_task_after` | `{task, after?}` | sets or clears the edge of a `queued` or `blocked` task; turns a `blocked` task whose cause is gone back to `queued`; `unknown_task`, `dependency_cycle`, `task_running`, `task_finished` |
| `cancel_task` | `{task}` | `queued` or `blocked` only; `task_running`, `task_finished`, `not_found` |

A worker has none of them (new `RoleRow`s with refusal rows). A task starts without the coordinator
calling anything (FR-062); `list_queue` is for reading, never a way to wait. A task's brief is the
worker's first prompt. When a task becomes `blocked` the coordinator's `read_inbox` returns an
`event` `task_blocked` (task, cause).

## PR tools (M6)

| Tool | Callers | Args | Result and refusals |
|---|---|---|---|
| `report_pr` | worker | `{number}` | registers or finds the monitor of the worker's project and `number` and links the worker's unit (the unit comes from the caller's session); `{state, ci, review}`; `invalid_pr` for a number below 1; `pr_watched_elsewhere` when another coordinator already monitors that PR |
| `watch_pr` | coordinator | `{project, number}` | registers or finds a monitor with no linked unit; `project_not_assigned`, `pr_watched_elsewhere` |
| `list_prs` | coordinator | `{}` | the coordinator's monitors: project, number, state, ci with failing check names, review, head, linked unit refs, ready to close per unit |
| `get_pr` | coordinator | `{project, number}` | one record; `unknown_pr` |

These read the runtime's record, never GitHub, and there is no tool that reads a PR from GitHub (FR-070).
`report_done` with a `pr` registers the same monitor; when another coordinator already monitors that PR the `done` is still stored, no link is made and the result carries `pr_link: not_linked` (a done never fails for a PR). A worker has no PR read tool.

## Events (M3 kind; produced in M5 and M6)

`read_inbox` returns `events`: `{id, type, project, number?, head?, checks?, reason?, task?, cause?}`.
Worker copies: `ci_failed` (the failing check names, the PR number), `review_changes`.
Coordinator copies: those, plus `pr_merged`, `pr_closed`, `pr_unreadable` (`reason` is a class,
never a secret, FR-078), `task_blocked` (M5). None names a daemon, pod or node (the scan test covers
events). A copy for a worker whose session has ended is stored `asker gone` (FR-074).

Pointers: one line typed into the reader's session through the existing `send_parent_input`
delivery, "N messages, call `read_inbox`" (i18n not applicable: agent text).
