# Implementation Plan: position in the wait for IMPLEMENT, and a go-on event that arrives

**Branch**: `task-a7a32059` | **Date**: 2026-12-28 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/2903-implement-wait-position/spec.md`

## Summary

1. **Position.** The core works out each project's line for IMPLEMENT from the order in which it already gives places
   (`room::asks`), and `WaitCause::Phase` carries the position. The board, `list_queue`, the plan answer and `whoami` all take
   it from `queue::waiting`, so they cannot differ.
2. **Worker's view.** `record_plan` answers what holds the task. `whoami` asks the orchestrator for the caller's task.
3. **Going on.** One look, once a second, over the unread go-on events of the current stay in IMPLEMENT. It makes the line that
   an event lacks (given up after 10 minutes, or kept back by an earlier message) and one more when a typed line was not acted
   on. Nothing is stored for it.

No migration, no setting, no new process. The choices are in [research.md](research.md).

## Technical Context

**Language/Version**: Rust (workspace toolchain), TypeScript with React Native for web

**Primary Dependencies**: existing only: tokio, sqlx, serde, schemars; the client's own i18n

**Storage**: the orchestrator's existing tables (PostgreSQL; SQLite in tests), read only by the new query. The existing
`message_state.pointer_pending` is written as today

**Testing**: `cargo test` (core unit, orchestrator integration with both stores through `each`, daemon MCP), client tests

**Target Platform**: Linux daemons and orchestrator; current Chromium, Firefox, Safari

**Project Type**: Rust workspace plus web client

**Performance Goals**: position shown within 5 s, worker in a turn within 60 s, `whoami` within 5 s

**Constraints**: `capacity_changed`, `board_tick` and `emit_capacity_free` in `queue.rs` are not edited. The order of places does
not change (FR-003). One pull request for the feature

**Scale/Scope**: tens of open tasks per project; the look costs one query a second that is mostly empty

## Constitution Check

| Principle | Result |
|---|---|
| I. Test-first | PASS. Each behaviour below starts with a failing test; the three losses of research R1 are reproduced before the look exists. |
| II. Multi-session | PASS. The look is keyed by event and session; `whoami` answers only about the caller's own session. |
| III. Worktree integration | PASS. No worktree or VCS operation changes. |
| IV. Kubernetes runtime, user-owned data | PASS. Runs in the existing orchestrator and daemon pods; state stays in the existing database; nothing leaves the cluster. |
| V. TypeScript client, Rust core | PASS. The rule is in the core; the client reads a generated type. |
| VI. Linux daemons, web reach | PASS. One more word in an existing text; no browser-specific code. |
| VII. Documentation | PASS. User guide in the same pull request (FR-013). |
| VIII. Reusable components | PASS. The existing `Mark` primitive, unchanged. |
| IX. Standard, domain-named layout | PASS. One new file, `coordination/go_on.rs`, named for what it does. |

Re-checked after the design: unchanged. No entry in Complexity Tracking.

## Design

### Position (FR-001 to FR-003)

- `crates/micold-core/src/coordination/board.rs`: `WaitCause::Phase { phase, position: Option<u32> }`. The present body of
  `wait_cause` becomes a private function that leaves `position` at `None`; `wait_cause` fills it in when the phase is
  IMPLEMENT.
- `crates/micold-core/src/coordination/board/room.rs`: new `implement_line(board, project)`, the items in order. It takes
  `asks(board)`, keeps the items of the project whose private wait is `Phase { Implement }`, and for each the ask that makes its
  pending move (`Step::Move`), or `Step::Slot` when it has no pending move. That choice matters for a paused item in PLAN, which
  has an ask for each of the two phases. Blocked, held, TODO and machine-waiting items drop out because their wait is another one.
- `settle` and `admit` are not touched.
- `crates/micold-orchestrator/src/coordination/queue.rs`: `waiting` is unchanged in behaviour; `review_cause` names no position.
  `holds.rs` `room_words` ignores the position.

### Board (FR-004, FR-005)

- `mise run api-types` regenerates `packages/protocol/src/generated/client-api.ts` and the schema. The board vectors
  (`packages/protocol/tests/vectors/board-scenarios.json`) and the mock are changed by hand.
- `apps/client/src/features/coordination/useItemText.ts` picks `board.wait.phasePosition` when `waiting.position` is there, else
  `board.wait.phase`. New key in `i18n/en.json` and `i18n/pl.json`: "Paused: waits for a free place in {phase}, position
  {position}". A position of an older orchestrator is absent, and the text is today's.
- One string in the one `Mark` of `BoardItem.tsx`, so a screen reader reads both together.
- UI rules (`docs/development/ui-design-rules.md`, from `ui-design`): R-TYPE-1/2/4 (`#type-scale-and-roles`), R-CARD-1
  (`#cards`), R-COLOR-3/4 (`#colour-roles`), R-SPACE-1 (`#spacing-scale`), R-STATE-1..3
  (`#empty-loading-and-error-states`). No deviation. The text wraps at `BOARD_COLUMN_MIN_WIDTH` and is not truncated, since the
  position is at its end. The Polish text is checked at the narrow width.
- The 5 seconds hold because each cause of a new position (a plan, a move, a mark, a reorder, a hold) already ends in
  `messages_changed`, which refreshes every window.

### Plan answer (FR-006)

`crates/micold-orchestrator/src/coordination/board.rs` `record_plan`: the answer adds `waiting`, `blocks` and `on_hold` from
`queue::task_value`, and `next` comes from a new `plan_next`. Contract: [contracts/mcp-tools.md](contracts/mcp-tools.md). Blocks
use the existing `blocked_next`.

### `whoami` (FR-007, FR-008)

- Orchestrator: `coordinator_calls::answer` serves one internal tool name, `task_state`: `caller_of`, then the open task of the
  unit through `queue::task_value`. `{"task": null}` for a coordinator, an unknown session or a unit without an open task; a store
  error stays an error, so it is never read as "no worker".
- Daemon: `crates/micold-daemon/src/platform/mcp/tools.rs` `call` answers `whoami` as today and, when a gateway is there, adds
  the task from `gateway.coordinator_call(.., "task_state", "{}")` under a 3-second timeout. An error or a timeout gives
  `task: {"state": "unknown", ..}`. No gateway means no worker, so the answer is today's.
- `task_state` is not in the MCP catalogue: an agent cannot call it.

### Going on (FR-009 to FR-012)

- `board_store.rs`: new `unread_go_ons()`: one query for the unread `phase_open` events whose `request_id` is that of the last
  move (`cause` `planned`) of a task that is in IMPLEMENT, and whose reader is the session its running, unparked unit has now. Each row: message id, task, seq, coordinator, session, `pointer_pending`.
- New `crates/micold-orchestrator/src/coordination/go_on.rs`: `GoOns`, a field of `CoordinationService` beside `wakes`, holding
  per event what the looks saw, and `look(coordination, directory, handle)`. The table of what it does is in
  [data-model.md](data-model.md). It parks lines in the existing `Outbox`; it types nothing itself.
- `outbox.rs`: a set of (task, seq) moved at once. `board.rs` `record_plan` adds to it when its own change moved the task; the look
  skips and prunes it (research R4).
- `board_sessions.rs` `bring_back`: after the resume words were sent and before `unpark_unit`, `pointer_pending` is set on the
  session's unread go-on event, so the look reads them as its line.
- `queue.rs` `retry_parked` calls `go_on::look` before `deliver_parked` in its blocking step. That loop runs each second and does
  not wait for worker starts, which the board's tick does. `board_tick` is not edited.
- `coordinator_wakes.rs`: `REMIND_SECS` (30 s) and the test for "in no turn and at no prompt" become `pub(super)` and are shared.
- A task on hold, or one whose hold note covers the move, is left out: its resume tells it.
- `tell_phase_open`, the parking and giving up of `Outbox`, and `needs_pointer` stay as they are, so other messages behave as today.

### Documentation (FR-013)

`docs/user-guide/coordinators.md` (what the card shows, what the position means, that it can get worse) and
`docs/user-guide/agent-tools.md` (`whoami`, `record_plan`, `phase_open`). The description of `whoami` in
`crates/micold-core/src/platform/mcp/tools.rs` names the task. `crates/micold-core/prompts/worker.md` is not changed (#2894).

## Requirements and tests

| Requirement | Design | Test layer |
|---|---|---|
| FR-001, FR-003 | `implement_line` | core unit: gaps, returns, marks, holds, resumed, paused in PLAN, two coordinators, two projects; for each board, freeing a place moves the item at position 1 |
| FR-002, SC-003 | one source, `queue::waiting` | orchestrator integration: row, `list_queue`, plan answer and `task_state` compared on the same boards |
| FR-004, FR-005 | `useItemText`, i18n | client test with and without a position, both languages; quickstart §B visual pass |
| FR-006 | `plan_next` | orchestrator integration: full, question, cancelled dependency, hold, room |
| FR-007, FR-008 | `task_state`, daemon merge | orchestrator integration for the answer; daemon MCP test with a fake gateway: task, null, error, silence (paused clock), no gateway |
| FR-009, FR-010, FR-011, FR-012, SC-001, SC-004 | `go_on.rs` | orchestrator integration with a fake directory and clock: unreachable for over 10 minutes; earlier message outstanding; restart; one more line and no third; read; left, held, over; at once; a place that frees in the second of the plan with an earlier line outstanding; parked worker with an earlier line outstanding: one line at the resume, at most one more |
| FR-004, FR-009 (end to end) | the whole path | real orchestrator and daemons over sockets (`go_on_e2e.rs`): position in the answer, `whoami` and the pushed board; line typed and worker in a turn once a place frees |
| FR-013 | user guide | docs build in CI |

First tests, all expected to fail on `main`: a line parked for over 600 seconds is typed once the session is back; a go-on event
is typed although an earlier message has its line outstanding; a
parked worker that was sent its resume words and then rests for 60 seconds with the event unread is sent one more line.

## Project Structure

### Documentation (this feature)

```text
specs/2903-implement-wait-position/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/mcp-tools.md
├── contracts/client-api.md
└── tasks.md              # by the tasks unit
```

### Source Code (repository root)

```text
crates/micold-core/src/coordination/board.rs              # WaitCause, wait_cause
crates/micold-core/src/coordination/board/room.rs         # implement_line
crates/micold-core/src/platform/mcp/tools.rs              # description of whoami
crates/micold-orchestrator/src/coordination/go_on.rs      # new: the look
crates/micold-orchestrator/src/coordination/board_store.rs # unread_go_ons
crates/micold-orchestrator/src/coordination/board_sessions.rs # bring_back marks the event
crates/micold-orchestrator/src/coordination/outbox.rs     # moves made at once
crates/micold-orchestrator/src/coordination/board.rs      # record_plan, plan_next
crates/micold-orchestrator/src/coordination/queue.rs      # retry_parked calls the look
crates/micold-orchestrator/src/coordination/coordinator_calls.rs # task_state
crates/micold-orchestrator/src/coordination/coordinator_wakes.rs # shared bound and test
crates/micold-orchestrator/src/coordination/service.rs    # the GoOns field
crates/micold-daemon/src/platform/mcp/tools.rs            # whoami
packages/protocol/src/generated/client-api.ts             # generated
apps/client/src/features/coordination/useItemText.ts
apps/client/src/i18n/{en,pl}.json
docs/user-guide/{coordinators,agent-tools}.md
```

**Structure Decision**: existing crates and modules; one new file, `go_on.rs`, registered in `coordination/mod.rs`.

## Complexity Tracking

None.
