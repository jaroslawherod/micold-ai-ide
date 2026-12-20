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

Refusals: `project_not_assigned` (`next`: ask the user to add the project), `no_capacity`,
`not_found` for a ref that is not one of the coordinator's units, and the built role rows for a
worker caller (`worker_create_session`, `worker_create_worktree`). The selection is read when the
orchestrator handles the call (FR-010).

## Messaging tools (M3)

| Tool | Callers | Args | Result |
|---|---|---|---|
| `ask_coordinator` | worker | `{subject, body, options?, request_id?}` | `{request_id}`; runtime sets id when absent; same id and same input replays |
| `report_done` | worker | `{outcome: succeeded\|failed, pr?, body}` | `{id}` |
| `read_inbox` | worker, coordinator | `{ack?: [ids]}` | answers (worker) or questions, dones (coordinator) not yet acknowledged, oldest first; `ack` clears pointers |
| `answer_question` | coordinator | `{request_id, text? , option?}` | `{answered_by}`; `already_answered` names who answered first and what |
| `escalate_question` | coordinator | `{request_id}` | flags it for the user; the coordinator may still answer it |
| `close_unit` | coordinator | `{session}` | moves the unit to `done` (FR-026); `not_found` for a session not its own |
| `send_parent_input` | worker | built | additionally writes a `message` record (FR-031) |

Role rows: `ask_coordinator`, `report_done` refused for a coordinator; `answer_question`,
`escalate_question`, `close_unit` refused for a worker (new `RoleRow`s in
`crates/micold-core/src/mcp/policy.rs`, `RoleRow::ALL`, with refusal rows).

Pointers: one line typed into the reader's session through the existing `send_parent_input`
delivery, "N messages, call `read_inbox`" (i18n not applicable: agent text).
