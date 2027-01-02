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
| `create_worktree` | `{project, branch, parent?}` | `project` is exactly one value (a list is refused by the schema); authorize it against the selection (`project_not_assigned`); placement flow (R5); creates the workspace of one worktree per repository, all or nothing (FR-012, FR-016); returns the ref |
| `create_session` | `{ref, prompt?, model?, ...}` as built | start on the worktree's daemon; records the unit with `session_id` |
| `get_session`, `list_sessions`, `read_session_output`, `send_session_input`, `delete_worktree` | as built, refs project-qualified | forwarded as the unchanged `PeerOp` to the unit's daemon; scope = the coordinator's own units only |
| `neighbourhood` | `{}` | the coordinator reports itself as role coordinator, no project (FR-011); its project facts list each selected project's repositories (label, URL; no daemon, no path; FR-085) |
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
| `report_done` | worker | `{outcome: succeeded\|failed, prs?: [{repository?, number}], body}` | `{id, pr_link?}`; the project is the unit's; `repository` required when the project has several (FR-030) |
| `read_inbox` | worker, coordinator | `{ack?: [ids]}` | answers (each under its question's `request_id`) and `events` (worker) or questions, dones, `events` and `notices` (coordinator) not yet acknowledged, oldest first; a worker's open question stays listed also once acknowledged (#3552); `ack` clears pointers |
| `answer_question` | coordinator | `{request_id, text? , option?}` | `{answered_by, delivery}` (BUG-2899: `typed`, `queued`, `parked`, `outstanding`); `already_answered` names who answered first and what |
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
| `enqueue_task` | `{project, title, brief, after?}` | one project; `{task, position}`; `project_not_assigned`, `empty_brief`, `too_large`, `queue_full`, `unknown_task`, `dependency_cycle` |
| `list_queue` | `{}` | the coordinator's tasks in position order (a priority hint) with state, cause, `after`, project with its repositories (label, URL), unit ref; never another coordinator's |
| `start_task` | `{task}` | `{unit}` (ref, no daemon); `unknown_task`, `task_running`, `task_finished`, `task_blocked`, `task_waiting` (names the task it waits for), `project_not_assigned` (the task becomes `blocked`), `no_capacity` (task stays `queued`; cause names a repository, never a daemon). At most once, also for two calls at once (FR-062) |
| `reorder_task` | `{task, position}` | `{position}`; starts nothing; `not_found`, `task_running`, `task_finished` |
| `set_task_after` | `{task, after?}` | sets or clears the edge of a `queued` or `blocked` task; a `blocked` task whose cause is gone returns to `queued`; `unknown_task`, `dependency_cycle`, `task_running`, `task_finished` |
| `cancel_task` | `{task}` | `queued` or `blocked` only; `task_running`, `task_finished`, `not_found` |

A worker has none of them (new `RoleRow`s with refusal rows). The runtime never starts a task by itself
(FR-062, D13): the coordinator calls `start_task`. It does not poll: a `capacity_free` event tells it
when to try again. `list_queue` is for reading. A task's brief is the worker's first prompt.

## PR tools (M6)

| Tool | Callers | Args | Result and refusals |
|---|---|---|---|
| `report_pr` | worker | `{repository?, number}` | registers or finds the monitor of (the unit's project, `repository`, `number`) and links the unit; `repository` required when the project has several; `{state, ci, review}`; `invalid_pr` (below 1), `unknown_repository`, `not_in_unit` (repository outside the unit's stored set), `pr_watched_elsewhere` |
| `watch_pr` | coordinator | `{project, repository?, number}` | registers or finds a monitor with no linked unit; `project_not_assigned`, `unknown_repository`, `pr_watched_elsewhere` |
| `list_prs` | coordinator | `{}` | the coordinator's monitors: project, repository, number, state, ci with failing names, review, head, linked units, ready to close per unit |
| `get_pr` | coordinator | `{project, repository?, number}` | one record; `unknown_pr` |

These read the runtime's record, never GitHub; no tool reads a PR from GitHub (FR-070). A `report_done`
PR of a project other than the unit's is `not_in_unit`; one another coordinator monitors is stored and
not linked (`pr_link: not_linked`); a done never fails for a PR.

## Events (M3 kind; produced in M5 and M6)

`read_inbox` returns `events`: `{id, type, project, repository?, number?, head?, checks?, reason?, task?, cause?, tasks?}`.
Worker copies: `ci_failed` (the failing check names, the PR number), `review_changes`.
Coordinator copies: those, plus `pr_merged`, `pr_closed`, `pr_unreadable` (`reason` is a class,
never a secret, FR-078), `task_blocked` (M5) and `capacity_free` (M5: `tasks` = `[{id, title, project}]` in queue order; sent once per capacity transition, not again while one is unacknowledged, only to a `running` coordinator with a startable queued task; names no daemon). None names a daemon, pod or node (the scan test covers
events). A copy for a worker whose session has ended is stored `asker gone` (FR-074).

Pointers: one line typed into the reader's session through the existing `send_parent_input`
delivery, "N messages, call `read_inbox`" (i18n not applicable: agent text).
