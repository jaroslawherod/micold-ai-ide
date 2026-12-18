# Feature Specification: Refusal-code table, minimal codes (coordinators M23)

**Feature Branch**: `claude/project-thread-46bgfn`

**Created**: 2026-12-17

**Status**: Draft

**Input**: Issue #2448, M23 of epic #2286: one shared table of refusal codes (`code`, `reason`, `next`) in core `mcp/errors.rs`, carried by every tool refusal. Minimum rows: the M3 role rows, `depth_limit`, `no_capacity`, `project_not_assigned`.

## Clarifications

### Session 2026-12-17

- Q: Which code does a failure carry when no specific code applies? → A: Its category's own row, whose code is the category name; so every category has a row and every failure has a code. _(agent-resolved)_
- Q: `no_capacity`, `project_not_assigned` have no emitter yet? → A: Rows only; their milestones use them. _(agent-resolved: no such refusal in the code today)_

## User Stories

### US1 - An agent reads what to do next (P1)

Every failed tool call's `structuredContent.error` has `code` and `next` beside `category` and `message`.

## Requirements

- **FR-001**: `REFUSALS` rows `code`, `category`, `reason`, `next`; one row per `ErrorCategory`, the seven role rows, `no_capacity`, `project_not_assigned`.
- **FR-002**: `OpError` may name a code; role refusals do. `tool_failure` writes the row's `code` and `next`.
- **FR-003**: A test fails when a category has no row.
- **FR-004**: `docs/user-guide/agent-tools.md` lists the codes.

## Success Criteria

- **SC-001**: Core tests cover FR-001 to FR-003; daemon in-process tests (role rule, depth limit) and the kind `tokens::mcp_depth` assert `code` and `next`.
