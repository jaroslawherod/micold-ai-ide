---
description: "Tasks for #2903: position in the wait for IMPLEMENT, and a go-on event that arrives"
---

# Tasks: position in the wait for IMPLEMENT, and a go-on event that arrives

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md),
[contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: mandatory (Constitution I). Each test task comes before the code it covers and is seen to fail first.

**Do not edit** `capacity_changed`, `board_tick` or `emit_capacity_free` in
`crates/micold-orchestrator/src/coordination/queue.rs`, nor `settle` or `admit` in
`crates/micold-core/src/coordination/board/room.rs` (FR-003). No migration, setting or new process.

## Format: `[ID] [P?] [Story?] Description`

`[P]`: touches other files than its neighbours and waits for no unfinished task.

## Phase 1: Setup

Nothing: existing crates, client and test targets.

## Phase 2: Foundational (the position, used by US2 and US3)

- [X] T001 Write failing tests in `crates/micold-core/src/coordination/board/tests.rs` for the position (FR-001, FR-003): a waiting item has `WaitCause::Phase { phase: Implement, position: Some(n) }`, `n` running 1..k per project without gap or repeat, in the order of `room::asks` (marked first, returns, tasks without a slot, forward moves). Cover: a blocked, held, TODO, dependency-waiting and machine-waiting item has none and is not counted; a returning task goes before one in PLAN; a resumed task; a paused item in PLAN; one also lacking the limit over all projects keeps its position while one behind goes first; a free place kept for a first task leaves the others' positions; a blocked returning task gets no position yet is placed first; two coordinators share one line; two projects have two; a wait for another phase has `position: None`. For each board, freeing one place moves the item at position 1
- [X] T022 Before the code, put `position` by hand on the IMPLEMENT waits of `packages/protocol/tests/vectors/board-scenarios.json` (`api-types` does not write this file) and on the waits that `request_changes` and `resumeTask` make in `packages/protocol/src/mock/index.ts`, and update the exact-JSON assertion in `crates/micold-orchestrator/tests/orchestrator/board.rs` (`{"cause": "phase", "phase": "implement"}`). Checks: `ws_board_contract.rs` (orchestrator, red until T002) and `packages/protocol/tests/mockBoardContract.test.ts`
- [X] T002 In `crates/micold-core/src/coordination/board.rs` add `position: Option<u32>` to `WaitCause::Phase` (left out when serialised as `None`), move the body of `wait_cause` into a private function that leaves `None`, and let `wait_cause` fill it for IMPLEMENT; add `implement_line(board, project)` to `crates/micold-core/src/coordination/board/room.rs`, which takes `asks(board)`, keeps the project's items whose private wait is `Phase { Implement }`, and uses for each the ask of its pending move (`Step::Move`), or `Step::Slot` without one. Fix the other constructors and matches: `review_cause` in `crates/micold-orchestrator/src/coordination/queue.rs` names no position, `room_words` in `crates/micold-orchestrator/src/coordination/holds.rs` ignores it
- [X] T003 Run `mise run api-types` and commit the regenerated `packages/protocol/src/generated/client-api.ts` and schema; check them against [contracts/client-api.md](contracts/client-api.md)

**Checkpoint**: `mise run test-core`, `mise run check` and the board contract tests of T022 pass.

## Phase 3: User Story 1 - The waiting worker goes on by itself (Priority: P1) 🎯 MVP

**Goal**: a place frees and the next waiting worker is in a turn with the go-on event to read, without input.

**Independent Test**: fill IMPLEMENT, record a second worker's plan, end the first task, with each disturbance of the scenarios.

### Tests for User Story 1

- [X] T004 [US1] Create `crates/micold-orchestrator/tests/orchestrator/go_on.rs` (register it in the target's module list; both stores through `each`; fake directory and clock, reusing the helpers of `tests/orchestrator/board_sessions.rs` and the coordinator reminder tests). First the three losses of research R1, each seen to fail before any code: (a) a session unreachable for more than 600 s is typed the line once it is back; (b) a go-on event is typed although an earlier message has its line outstanding; (c) a parked worker that was sent its resume words and rests 60 s with the event unread is sent one more line
- [X] T005 [US1] In the same file add the remaining cases (FR-009 to FR-012, SC-001, SC-004): orchestrator restart after the move and before the line; restart or session restart after a typed line; one more line and no third, also over a line given up after 600 s; an event without a line is acted on only at the second look in a row; a line already parked for the session is shared; in a turn, at a prompt, down or unknown resets the quiet time, and under 30 s of rest sends nothing; a read event, and a task that left IMPLEMENT, is held, is covered by a hold note or is over, get nothing; a task moved at once by `record_plan` gets today's messages only; a place that frees in the same second as the plan, with an earlier line outstanding, is told; a parked worker with an earlier line outstanding gets one line at the resume and at most one more; several places free at once; the worker still in the turn that recorded the plan; a place freed by a raised limit and by an IMPLEMENT task cancelled, held or moved on; one `phase_open` event per move
- [ ] T021 [US1] Write a failing end-to-end test (Constitution I) in `crates/micold-orchestrator/tests/orchestrator/go_on_e2e.rs` (register it; unix only), on the harness of `tests/orchestrator/worker_news.rs`: a real orchestrator, real daemons over sockets, a process per session. Fill IMPLEMENT, record a second worker's plan, read position 1 in the answer, in `whoami` and in the board pushed to a connected window; free the place and see the window's board changed within 5 s, the line typed and the worker in a turn

### Implementation for User Story 1

- [X] T006 [P] [US1] Add `unread_go_ons()` to `crates/micold-orchestrator/src/coordination/board_store.rs`: one query returning `message_id`, `task`, `seq`, `coordinator`, `session`, `line_made` (`pointer_pending`) for the unread (`acked_at` null) `phase_open` events with key `phase_open:{task}:{seq}`, where `seq` is the task's last move with cause `planned`, the task is open in IMPLEMENT and not on hold, no hold note covers `seq`, and its unit runs, is not parked and has the session the event is addressed to
- [X] T007 [P] [US1] In `crates/micold-orchestrator/src/coordination/outbox.rs` add the in-memory set of (task, seq) moved at once; in `record_plan` of `crates/micold-orchestrator/src/coordination/board.rs` add to it when its own change moved the task (research R4)
- [X] T008 [P] [US1] In `crates/micold-orchestrator/src/coordination/coordinator_wakes.rs` make `REMIND_SECS` (30 s) and the test "in no turn and at no prompt" `pub(super)` for reuse, without changing behaviour
- [X] T009 [US1] Create `crates/micold-orchestrator/src/coordination/go_on.rs` with `GoOns` (per `message_id`: `without_line`, `quiet_since`, `reminded`) and `look(coordination, directory, handle)` following the table in [data-model.md](data-model.md): copy the moved-at-once notes before the query, skip noted moves, prune only copied notes and rows no longer listed; park lines in the existing `Outbox`, type nothing itself. Register it in `coordination/mod.rs` and add the `GoOns` field to `CoordinationService` in `service.rs`
- [X] T010 [US1] Call `go_on::look` in `retry_parked` of `crates/micold-orchestrator/src/coordination/queue.rs`, in its blocking step before `deliver_parked`; in `bring_back` of `crates/micold-orchestrator/src/coordination/board_sessions.rs` set `pointer_pending` on the session's unread go-on event after the resume words were sent and before `unpark_unit`

**Checkpoint**: `cargo test -p micold-orchestrator --test orchestrator go_on` passes (T021 once US3 is in); the existing board, message and wake tests are unchanged.

## Phase 4: User Story 2 - The board shows the place in the line (Priority: P1)

**Goal**: every card that waits for IMPLEMENT says so with its position.

**Independent Test**: fill IMPLEMENT, record two more plans, read both cards, end one task and read again.

- [X] T011 [US2] Write failing client tests in `apps/client/tests/features/coordination/board.test.tsx` for the text of `useItemText`: with a position it reads "Paused: waits for a free place in {phase}, position {position}" (and the Polish text), without one it reads as today, other waits are unchanged, and one `Mark` of `BoardItem.tsx` carries the whole string
- [X] T012 [US2] Pick `board.wait.phasePosition` when `waiting.position` is there in `apps/client/src/features/coordination/useItemText.ts` (and `board.ts` where the key is chosen); add the key to `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json`. UI rules: R-TYPE-1, R-TYPE-2, R-TYPE-4, R-CARD-1, R-COLOR-3, R-COLOR-4, R-SPACE-1, R-STATE-1..3 of `docs/development/ui-design-rules.md`; the text wraps at `BOARD_COLUMN_MIN_WIDTH` and is not truncated, in Polish too
- [X] T013 [P] [US2] In `docs/user-guide/coordinators.md` describe what the card shows, what the position means and that it can get worse (FR-013)

**Checkpoint**: client tests pass.

## Phase 5: User Story 3 - The worker sees its own wait (Priority: P1)

**Goal**: the plan answer and `whoami` name what holds the task, with the position the board shows.

**Independent Test**: fill IMPLEMENT, record a plan as a second worker, compare the answer and `whoami` with the board.

### Tests for User Story 3

- [X] T014 [P] [US3] In `crates/micold-orchestrator/tests/orchestrator/board.rs` write failing tests (FR-002, FR-006, FR-007, SC-003) for every row of the `record_plan` table in [contracts/mcp-tools.md](contracts/mcp-tools.md): moved at once; waits at position 2; open question; cancelled dependency; two causes at once; on hold; wait for room. A position is named only when the wait is for IMPLEMENT. Also for `task_state`: the task of a worker's unit, `{"task": null}` for a coordinator, an unknown session and a unit without an open task, an error for a store that cannot be read; row, `list_queue`, plan answer and `task_state` agree on the same boards
- [X] T015 [P] [US3] In `crates/micold-daemon/tests/mcp/mcp_read_tools.rs` (with a fake gateway as in `crates/micold-daemon/tests/mcp/mcp_start_capacity.rs`) write failing tests for `whoami` (FR-007, FR-008): worker gets `task: {id, phase, waiting}`; `{"task": null}` leaves the field out; an error and a silence (paused clock, 3 s) give `task: {"state": "unknown", "note": "the state of your task could not be read; ask again"}`; no gateway gives today's answer; `task_state` is not in the catalogue

### Implementation for User Story 3

- [X] T016 [US3] In `crates/micold-orchestrator/src/coordination/board.rs` let `record_plan` answer `waiting`, `blocks` and `on_hold` from `queue::task_value` and take `next` from a new `plan_next` that follows the contract's table (blocks in the words of the existing `blocked_next`)
- [X] T017 [US3] In `crates/micold-orchestrator/src/coordination/coordinator_calls.rs` serve the internal tool name `task_state` in `answer`: `caller_of`, then the open task of the unit through `queue::task_value`. A coordinator, and the `not_found` that `caller_of` gives for a session without a unit, answer `{"task": null}`; only a store error stays an error
- [X] T018 [US3] In `crates/micold-daemon/src/platform/mcp/tools.rs` let `call` add the task to the answer of `whoami` from `gateway.coordinator_call(.., "task_state", "{}")` under a 3-second timeout; name the task in the description of `whoami` in `crates/micold-core/src/platform/mcp/tools.rs` (`crates/micold-core/prompts/worker.md` stays unchanged, #2894)
- [X] T019 [P] [US3] In `docs/user-guide/agent-tools.md` describe `whoami`, `record_plan`'s answer and when `phase_open` arrives (FR-013)

**Checkpoint**: orchestrator and daemon tests pass, `go_on_e2e` (T021) included.

## Phase 6: Polish

- [ ] T020 Run [quickstart.md](quickstart.md) §A; in `apps/client/e2e/screenshots.spec.ts` add a card with an IMPLEMENT position, wide and narrow, in `en` and in `pl` (`startInLocale`), and check the shots (`mise run client-e2e`, the visual pass of §B); record in the pull request what of §B was left undone

## Dependencies & Execution Order

- Phase 2 first: US2 and US3 need the position. US1 does not.
- US1: T004, T005 and T021 before T006 to T010; T021 passes only after T002, T010 and T016 to T018; T006, T007, T008 before T009; T009 before T010.
- US2: T011 before T012; both need T003.
- US3: T014 and T015 before T016 to T018; T016 and T017 touch other files than T018.
- Polish last.

## Parallel Examples

- US1: T006, T007 and T008 (`board_store.rs`; `outbox.rs` and `board.rs`; `coordinator_wakes.rs`).
- US3: T014 and T015; T019 beside the code.
- One builder runs them in order: one build at a time.

## Implementation Strategy

US1 is the MVP: it removes the failure in which a worker holds a place and does nothing. US2 and US3 then show the wait.
All of it ships in one pull request (decision D1).

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — position in the wait and a go-on event that arrives 🎯 MVP

- **Tasks**: T001–T022
- **Deliverable**: a task that waits for IMPLEMENT shows its position on the board, in the plan answer and in `whoami`, and its worker goes on by itself when a place frees.
- **Satisfies**: US1 acceptance scenarios 1–6; US2 1–4; US3 1–6; FR-001 to FR-013; SC-001 to SC-004
- **Verify**: [quickstart.md](quickstart.md) §A, and `cargo test -p micold-orchestrator --test orchestrator go_on`
- **Depends on**: —
- **Tier**: full
