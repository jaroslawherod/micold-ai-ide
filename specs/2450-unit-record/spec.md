# Feature Specification: Unit record in the orchestrator store, minimal (coordinators M5 cut)

**Feature Branch**: `feat/2450_m5-unit-record-in-the-orchestrator-store-minimal`

**Created**: 2026-12-18

**Status**: Closed 2026-12-18 — shipped in PRs #2711, #2712 and the close PR

**Input**: Issue #2450, the minimal cut of M5 of epic #2286 (`specs/2286-coordinator/plan.md`, `mvp.md` D3): orchestrator store rows for one implicit coordinator and for units (project, worktree, coordinator, attempt, state, PR, and the daemon the unit runs on). Core `orchestrator/store.rs` and a new `orchestrator/unit.rs`; orchestrator `db/mod.rs` and a new `db/units.rs`. With no queue, a start without capacity is refused with `no_capacity`.

## Clarifications

### Session 2026-12-18

- Q: What is a unit? → A: One task on one worktree of one project, owned by a coordinator (plan.md: "one task of an epic: project, worktree, attempt number, state, PR"). A follow-up start on the same worktree is a new unit row (plan Q1), so a worktree may carry several rows over time, one live at most. _(agent-resolved from plan.md)_
- Q: What is `attempt`? → A: One run of the unit on one daemon (plan.md); a restart after a lost daemon raises it. M5 stores it, starts it at 1 and offers a store operation to raise it; the restart ladder (M9) and resume (M19) call that operation. A start never raises it. _(agent-resolved from plan.md)_
- Q: Where does a unit row get created? → A: At the orchestrator's own session start (the `CreateSession` path of the orchestrator directory, which sends `SessionCreate` to a daemon), once the daemon accepted it. An agent's `create_session` runs on its own daemon and never reaches the orchestrator; a daemon-to-orchestrator report of such a start is a later milestone (M7/M18 own the link) and is recorded as a follow-up. _(agent-resolved: code check, `mcp/tools.rs` gate callers vs `orchestrator/directory.rs` `SessionCreate`)_
- Q: Where is `no_capacity` raised? → A: On the daemon (M4, #2449). When the daemon refuses a start for any reason, including `no_capacity`, the orchestrator passes the refusal on and creates no row. The orchestrator path itself adds no gate and no queue. _(agent-resolved)_
- Q: Where does the coordinator come from before M12a? → A: One implicit coordinator row per tenant, created on first use; M12a backfills it. _(agent-resolved: plan.md M5)_
- Q: Is the daemon shown to agents? → A: No. The record type has no serialized form that an agent-facing tool result, message or event could return. _(agent-resolved: issue text)_
- Q: Which states? → A: `running`, `stopped`, `done`, `failed`. A row is created `running`; transitions beyond that belong to M7 and M9, so only the set and a store update are fixed here. _(agent-resolved)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A started worker has a unit row that outlives the orchestrator (Priority: P1)

The orchestrator records every structured (AI CLI) session it starts as a unit's worker as a unit row, so that placement and, later, restart and cleanup know what runs where.

**Why this priority**: it is the whole milestone; M9, M10, M12a and M18 read this record.

**Independent Test**: in-process orchestrator test on the default SQLite store: start a worker, read the row, restart the orchestrator, read it again.

**Acceptance Scenarios**:

1. **Given** a project and no coordinator rows, **When** a worker starts, **Then** one implicit coordinator row and one unit row exist, the unit naming project, worktree, coordinator, `attempt` 1, state `running`, no PR, and the daemon it runs on.
2. **Given** a unit row with `attempt` 2, state `running` and a PR number, **When** the orchestrator restarts on the same SQLite file, **Then** the row reads back with the same attempt, state and PR.
3. **Given** a unit whose state was set to `done` on a worktree, **When** a worker starts again on that worktree, **Then** a new unit row exists with `attempt` 1 and the ended row is unchanged.
4. **Given** a terminal session started, or a structured session started beside a live unit, **When** the daemon accepts it, **Then** no unit row is created.
5. **Given** a start the daemon refuses (for example with `no_capacity`), **When** the orchestrator receives the refusal, **Then** no unit row is created and the refusal reaches the caller unchanged.
6. **Given** a unit row, **When** its attempt is raised, **Then** it reads back one higher and keeps its state and PR.

### User Story 2 - The daemon stays hidden from agents (Priority: P2)

**Why this priority**: placement (M18) needs the daemon recorded, and agents must never learn it.

**Independent Test**: serialize the unit record and read every result the orchestrator's start path returns; find no daemon id or name.

**Acceptance Scenarios**:

1. **Given** a unit row naming a daemon, **When** the record is serialized for any wire or tool output, **Then** it carries project, worktree, coordinator, attempt, state and PR, and no daemon field.
2. **Given** a worker started through the orchestrator, **When** the start's result and the events it produces are read, **Then** none names the daemon the unit runs on.

### Edge Cases

- Two workers started for the same worktree at once (multi-session, Principle II): at most one live unit row per worktree; the store refuses a second live insert and the start path creates none, so the second session starts without a row. Two concurrent attempt raises on one unit both count.
- An empty project or worktree name, or a PR number below 1, is refused (FR-010) by the store; no row is written or changed.
- A start for a project the store does not know: refused as before; no row.
- The daemon that holds a unit is removed from the registry: the row stays, with its daemon kept as the last known placement, for M9 to act on (FR-007).
- A store row with a state name this build does not know: the row is skipped and logged, the others load and the orchestrator still starts (FR-008).
- PostgreSQL store: the same rows and migration exist in the PostgreSQL dialect.
- Browser differences (Principle VI): none, no UI.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The store keeps one implicit coordinator row per tenant, created on first use and never duplicated.
- **FR-002**: The store keeps a unit row per tenant with: project, worktree, coordinator, `attempt` (starts at 1), state, PR (none until known) and the daemon it runs on.
- **FR-003**: A unit row is created when the orchestrator starts a structured (AI CLI) session through its own start path and the worktree has no live unit row, after the daemon accepted the start, in state `running` with `attempt` 1. A terminal (shell) session creates no row. A refused start leaves no row.
- **FR-004**: A worktree has at most one live unit row (`running`). The store refuses to insert a second one. A further session started beside a live unit (the start path allows it) is a session of that unit, not a unit: it creates no row and is not refused. A start after the unit ended (state other than `running`, set through the store's update, which M7 and M9 drive) creates a new row. Setting a unit back to `running` while its worktree has another live unit is refused the same way.
- **FR-005**: The unit's state and PR can be updated, and its attempt raised by one, through the store; the raise is atomic against a concurrent raise; any of these on a unit that does not exist is an error.
- **FR-006**: Rows survive an orchestrator restart on the SQLite store and on PostgreSQL (migration in both dialects; the PostgreSQL migration chain is tested, the store's SQL is the shared `Any` dialect).
- **FR-007**: A unit row keeps its daemon when that daemon leaves the registry.
- **FR-008**: A stored row with an unknown state is skipped and logged; the others load.
- **FR-009**: The unit record has no serialized form carrying the daemon, and no start result or event names it.
- **FR-010**: The store refuses an empty project or worktree and a PR number below 1.

### Out of scope

A daemon-to-orchestrator report of a start an agent made on its own daemon, and any agent-facing read tool for units (follow-ups for M7, M9 and M18); gating the orchestrator's own start path; queue order and `queued N`, the `Touches:` overlap hold, user-only reorder, `deps` edges and decision gates (the rest of M5); the coordinator record, `create_coordinator` and project selection (M12a); events, restarts and cleanup that read the rows (M7, M9, M10); placement itself (M18).

### Key Entities

- **Coordinator row**: id, tenant; the implicit one until M12a.
- **Unit row**: project, worktree, coordinator, attempt, state, PR, daemon (placement fact).

## Success Criteria *(mandatory)*

- **SC-001**: After a worker is started through the orchestrator, its unit row (project, worktree, coordinator, attempt 1, state, daemon) is readable, and still readable with the same attempt, state and PR after the orchestrator restarts on its default store.
- **SC-002**: A refused start, a second live start on one worktree, an unknown stored state, an empty name or PR below 1, and two concurrent attempt raises each leave the stated rows, shown by tests.
- **SC-003**: No serialized unit record, start result or event in the tests contains the daemon's id.
