# Feature Specification: Role policy rows (coordinators M3)

**Feature Branch**: `claude/project-thread-kv8kfq`

**Created**: 2026-12-17

**Status**: Draft

**Input**: Issue #2416, M3 of epic #2286 (`specs/2286-coordinator/plan.md`): "`role` on `Caller`; `decide` rows: a worker cannot `create_session`, `create_worktree`, `delete_*`, `stop_*`, `interrupt_*`; a coordinator cannot write repo files or push; `parent` passed by an agent is refused; each row has a setting that warns for one release, then blocks. Test: table tests in `micold-core`, including a row in warn mode; daemon in-process refusal. Uses the refusal table from M23 when it lands; until then each row carries `code` and `reason` in the existing `OpError`."

## Clarifications

### Session 2026-12-17

- Q: Which tools write repository files or push? → A: None of the tool server's tools do today. The coordinator row is a classification with no wildcard, so a new tool must say whether it writes before it compiles; the row matches nothing yet. _(agent-resolved: `Operation` in `crates/micold-core/src/mcp/tools.rs`)_
- Q: May a worker stop or delete itself? → A: Yes: ending its own task is a worker's job (plan decision 1). The rows cover another session or worktree only (`is_self_targeted`). _(agent-resolved)_
- Q: Which `parent`? → A: `create_worktree`'s explicit `parent`. `list_worktrees`'s `parent` is a read filter and stays. _(agent-resolved)_
- Q: Default mode? → A: `warn` for every row (plan *Rollout*: warn for one release, then block). Every stored role is `worker` today (spec 2414), so blocking by default would stop every agent's create. _(agent-resolved)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A worker is held to its role (Priority: P1)

With a row set to `block`, a worker's `create_session`, `create_worktree`, a delete, stop or interrupt of another session is refused `refused_by_policy` with the row's code and reason; nothing is created or changed.

**Acceptance Scenarios**:

1. **Given** `worker_create_worktree = "block"`, **When** a worker calls `create_worktree`, **Then** it is refused with `worker_create_worktree: …` and no branch or directory exists.
2. **Given** a row in `warn` (the default), **When** the same call is made, **Then** it goes through and the daemon logs the row.
3. **Given** every row blocks, **When** a worker stops or deletes itself, **Then** no role row applies.

### User Story 2 - An agent does not pick a parent (Priority: P1)

With `agent_parent = "block"`, any agent's `create_worktree` with `parent` is refused with `agent_parent: …`.

### User Story 3 - A coordinator does not write the repository (Priority: P2)

A coordinator falls under no worker row; a tool that writes repository files or pushes is refused for it once one exists.

## Requirements *(mandatory)*

- **FR-001**: `Caller` carries the caller's stored role (a session without one is a worker).
- **FR-002**: Seven rows, each with a code and a reason: `worker_create_session`, `worker_create_worktree`, `worker_delete`, `worker_stop`, `worker_interrupt`, `coordinator_write_repo`, `agent_parent`.
- **FR-003**: Each row has a mode under `[session.role_rules]`, `warn` (default) or `block`, read per request. A blocked row refuses before any other policy row; a warning row is logged and the call proceeds.
- **FR-004**: The refusal is `refused_by_policy`, message `<code>: <reason>`, until M23 gives the code a field.
- **FR-005**: The user guide lists the rows and the setting.

## Success Criteria *(mandatory)*

- **SC-001**: Core table tests cover every row in block and warn mode; a daemon in-process test refuses a blocked row and creates nothing.
