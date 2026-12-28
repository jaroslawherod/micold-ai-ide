# Tasks: A dead worker frees its slot and can be restarted in one click

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md) (R1 to R10), [data-model.md](data-model.md),
[contracts/board.md](contracts/board.md), [quickstart.md](quickstart.md)

**Tests**: mandatory (Constitution I). In each phase the test tasks come first and fail before the implementation.

Paths: `core/` is `crates/micold-core/src/coordination/`, `orch/` is `crates/micold-orchestrator/src/coordination/`,
`orch-tests/` is `crates/micold-orchestrator/tests/orchestrator/`, `client/` is `apps/client/`.

There is no setup phase: the plan adds no dependency, crate or tool.

## Phase 1: Foundational (the state and its storage)

- [x] T001 Write failing unit tests in the new module `core/board/dead.rs` (wired as `mod dead;` in `core/board.rs`) for the new state: a `Slot::Released` item counts in no phase limit and not against the global cap, `asks_of` gives it only the move to TODO, `gate` answers `NoSlot`, `take_slots` leaves it alone, and `Item::enter` keeps nothing of it or of `dead_since`.
- [x] T002 Add `Slot::Released`, `Item::dead_since: Option<i64>`, `BlockCause::DEAD: [Self; 4]` (worker failed, worker stopped, workspace lost, unreachable) and `DEAD_SECS = 900` in `core/board.rs`; handle `Released` in `core/board/room.rs` (`asks_of`) and `core/board/decision.rs` (`gate`) and in every other match on `Slot`, so that T001 passes.
- [ ] T003 Write failing store tests in `orch-tests/board.rs`: `dead_since` and `slot_released` survive a store and a restart; the five rows of data-model.md, *Stored*, read as `Taken`, `Paused`, `OnHold`, `AfterHold`, `Released`; "every other combination is an error"; the migration fills `dead_since` with the earliest `since` of the four marks of `task_blocks` and leaves it NULL otherwise (R10).
- [ ] T004 Add `0046_dead_since.sql` in `crates/micold-orchestrator/migrations/sqlite/` and `migrations/postgres/`: `queue_tasks.dead_since BIGINT` (nullable, Unix seconds) and `queue_tasks.slot_released BIGINT NOT NULL DEFAULT 0`, filled per R10; read and write both in `place` and `store_task` in `orch/board_store.rs` and `orch/queue_store.rs`, so that T003 passes.

## Phase 2: User Story 1 - A dead worker does not hold up the board (P1)

**Goal**: 15 minutes after a worker died its item gives the slot up and the board and the coordinator say so.

**Independent test**: a phase of limit 1 with a stopped worker, 15 minutes on a set clock, a waiting item enters.

### Tests

- [ ] T005 [US1] Write failing unit tests in `core/board/dead.rs` for R2, R3 and `absorb`: `dead_since` is set by the first of the four marks and not moved by a change of cause or a moment without a mark; a `Taken` or `Paused` item is `Released` at 900 s and not before, with `Change::Slot { holds: false }`; a released item with a dead worker takes no slot, moves, returns or merges in no way, and still ends or goes to TODO (which clears `dead_since`); an item that only waits for an answer keeps its slot; a hold makes a released item `OnHold`; a released item whose pull request a person merged is DONE.
- [ ] T006 [US1] Extend the random runs of `World` in `core/board/returns.rs` with deaths and time (returns of workers come with T020), checking after each step: no phase over its limit but for the one return of 2814, no released item with a dead worker that gains a slot, no item without a dead worker that loses one (SC-004, SC-005).
- [ ] T007 [US1] Write failing unit tests in `core/board/dead.rs` for R6: `Facts::machine` `Answers`, `Unreachable`, `Away { parked }`, `Unknown`; `blocks` marks `Away` for a running worker that is not parked, or that the item needs (`needs_worker`), or that is marked already; no mark for a parked worker of an item on hold or paused; `Unknown` keeps a mark and adds none.
- [ ] T008 [P] [US1] Write failing tests in `orch-tests/board.rs` on a set clock: the release after 15 minutes for each of the four causes with the waiting item entering (US1 scenarios 1 to 4, 6, 8); *dead since* kept across a restart of the orchestrator and a release at the first look after it; unit, pod row and session calls unchanged (FR-007).
- [ ] T009 [P] [US1] Write failing tests in `orch-tests/messages.rs`: a taken-back slot gives `capacity_free` and the news that a phase is open; a shared daemon offline for more than 180 s marks its item *unreachable* and releases it 15 minutes later, with no message beyond today's `worker_unreachable`, also with a kept daemon (no limit), none for a daemon that waits for an update, none for a parked worker that is not needed (US1 scenarios 9, 10); a daemon offline until its workers count as stopped changes the cause and keeps `dead_since`.
- [ ] T010 [P] [US1] Write failing tests in `orch-tests/queue.rs` for contracts/board.md: `TaskRow.slot_released` is true for a released item and absent otherwise, `holds_slot` is false then; `list_queue` gives `slot_released: true` and `phases.<phase>.released`, which `n` leaves out.
- [ ] T011 [P] [US1] Write failing Jest tests in `client/tests/features/coordination/board.test.tsx`: a released card has the muted `Mark` "Holds no place" after the marks of `blocks`; the column header shows "{n} without a place" only above 0, apart from paused and on hold, and a column with only released items is not empty.

### Implementation

- [ ] T012 [US1] Implement the release in `absorb` and the board step in `core/board.rs` (R3): set and keep `dead_since`, release at `DEAD_SECS`, `Paused` included; make T005 and T006 pass.
- [ ] T013 [US1] Replace `Facts::unreachable` with `Facts::machine` and add `needs_worker(item, judged)` in `core/board.rs` (R6), using it also in `Loaded::wants_session_again`, which still asks for the slot; make T007 pass.
- [ ] T014 [US1] In `orch/board_store.rs` and `orch/queue_store.rs` build the new facts and count a taken-back slot as a freed one in `change_beside` (FR-004); in `orch/messages.rs` keep `LostWatch::away` for every offline daemon of the snapshot and for a running unit whose record is gone, store it as `CoordinationService::daemon_looks` in `orch/service.rs`, hand it to the board through `Projects::read` in `orch/board.rs`, and tell nothing from `tell_mark` for `Unreachable`; make T008 and T009 pass.
- [ ] T015 [US1] Add `TaskRow.slot_released` (absent when false) in `crates/micold-core/src/platform/client_api/messages.rs` and `phases.<phase>.released` and `slot_released` to `list_queue` in `orch/queue.rs`; regenerate the types and vectors with `mise run api-types`; make T010 pass.
- [ ] T016 [US1] Count `released` apart from `paused` in `boardOf` in `client/src/features/coordination/board.ts`, show the header count in `BoardColumn.tsx` (also in its empty check) and the muted `Mark` in `BoardItem.tsx`, with the texts in `client/src/i18n/en.json` and `pl.json` (Polish count: `one`, `few`, `many`, `other`), following the rules that contracts/board.md, *The card*, lists; make T011 pass.
- [ ] T017 [P] [US1] Describe the release, the released card, the column count and the mark of a shared daemon in `docs/user-guide/coordinators.md` (*Board*) and `phases.<phase>.released` and `slot_released` in `docs/user-guide/agent-tools.md` (*The coordinator's task queue*).
- [ ] T018 [P] [US1] Amend the earlier specifications as the table of spec.md, *What changes from earlier specifications*, says: `specs/2814-kanban-phase-capacity/spec.md` (Q6, FR-010, FR-014, FR-036, FR-046) and `specs/2956-hold-and-run-first/spec.md` (FR-013), and in the spec.md of `specs/2915-*` a note at FR-034 that shared daemons get the mark too (2904 FR-018).

## Phase 3: User Story 2 - A worker that runs again loses its stale marks (P1)

**Goal**: any way back removes the worker's marks, and a released item gets its slot again when there is room.

**Independent test**: for each cause and each way back, make the session run and see the mark go with no other action.

### Tests

- [ ] T019 [US2] Write failing unit tests in `core/board/dead.rs` for R4 and R1: `Observation::back` with none of the four marks clears `dead_since`; `Released` becomes `AfterHold { since: now }` and takes a slot only with room under the limit and, in PLAN and IMPLEMENT, the global cap, before new items; a due return follows the rules for returns; a mark in the same step wins; a failed worker that was never seen down stays failed; a released approved item in REVIEW/SHIP keeps its approval; as guard tests (`ReviewClock` and `ready` already read `holds_slot`), it gets no review reminder for that time and is not ready for the items that come after it (2814 FR-019).
- [ ] T020 [US2] Extend the random runs in `core/board/returns.rs` with returns of workers, so that no item takes its slot back past the cap, and a worker that dies in the look after its return gets a new `dead_since`.
- [ ] T021 [P] [US2] Write failing tests in `orch-tests/board_sessions.rs`: a unit runs again after two looks that find it live, or parked with its daemon answering and its workspace there; a `Released` item is not parked by `leave` before the board step, and is parked after its turn when it gets no slot (FR-012, US2 scenarios 4, 5, 8, 9); with a free slot no session is stopped; a failed worker restarted unseen is taken back after a `Starting` look, after a pushed summary other than `Running`, and after its daemon linked with a new `boot_id` with the unit live in the first summary (US2 scenario 2); `go_on_due` is kept while the item has `waits_since`, sent once, not sent to a parked worker, and cleared by a move and by `unpark_unit`.
- [ ] T022 [US2] Write failing tests in `orch-tests/messages.rs` and `orch-tests/board.rs`: one `item_unblocked` per worker that runs again after a stop or failure, naming the gone cause and in `still_blocked` the ones left (US2 scenarios 1, 7); in `core/board/dead.rs` and `orch-tests/board.rs`, an `AfterHold` item whose worker is stopped or failed is `Released` at once (R3), and resuming such a task does not release it in the same step; resume of a released item on hold with a stopped or failed worker removes the mark, waits for room and starts the worker (scenario 6), while *unreachable* and *workspace lost* stay; the four causes by each way back leave no mark after one look (SC-002, US2 scenario 3); two dead items free two slots and a return at the moment of the timeout puts no phase over its limit.
- [ ] T023 [P] [US2] Add a guard Jest test (T016 may already satisfy it) in `client/tests/features/coordination/board.test.tsx`: a released item whose worker runs again shows that it waits for a free place (`waits_since`, `waiting.cause` "phase") and no longer the released mark.

- [ ] T024 [P] [US2] Write failing end-to-end tests in the new `crates/micold-orchestrator/tests/orchestrator/dead_worker_e2e.rs`, a real orchestrator and the worker's real `micold-daemon` over their real link as in `worker_tuning_e2e.rs` (wired by `#[path]` in `tests/orchestrator/worker_pods.rs`, where `Stand` is private, with `daemon_process` of `worker_tuning_e2e.rs` made `pub(super)`): a stopped worker's item is marked and released on an advanced clock; `start_worker_session` brings it back and the mark goes; a failed worker restarted through the daemon's own session tools, unseen by any look, loses its mark; so does one whose daemon restarted, as a new process started with `daemon_process` and so with a new `boot_id`, and resumed it before the link came up (R5).

### Implementation

- [ ] T025 [US2] Add `Facts::back` and `Observation::back` and the transitions of data-model.md in `absorb` in `core/board.rs`; make T019 and T020 pass.
- [ ] T026 [US2] In `orch/board_sessions.rs` collect the units that run again (`Looks::back`, `started_again`) and pass them as `Projects::back` through `orch/board.rs` to `advance`, skip `leave` for a `Released` item, and keep and send the note of `go_on_due` per R8; set `units.go_on_due` on `Released` to `AfterHold` in `orch/board_store.rs`; clear it in `unpark_unit` in `orch/board_sessions_store.rs`.
- [ ] T027 [US2] Set `units.seen_down` per R5: for a failed unit whose session is `Starting` in `orch/board_sessions.rs`, from a pushed summary in `UnitSupervision::observe` in `orch/unit_supervision.rs`, by the new `note_daemon_restarted` in `orch/board_sessions_store.rs` called from `crates/micold-orchestrator/src/fleet/link.rs`; keep a watch on the daemon of a failed unit in `watched_daemons` in `crates/micold-orchestrator/src/fleet/directory.rs`; make T021 pass and the unseen-restart and daemon-restart cases of T024.
- [ ] T028 [US2] Release an `AfterHold` item with a stopped or failed worker at once in `absorb` in `core/board.rs` (R3) and, in the same change, in `Loaded::resume` in `orch/holds.rs` clear `dead_since` and read a stopped or failed worker as running (R7), and add `still_blocked` to `item_unblocked` in `tell_unblocked` in `orch/board.rs`; make T022 pass, T023 stays green and T024 passes.
- [ ] T029 [US2] Describe the way back (the mark that goes, waiting for a place, the parked worker, resume after a hold) in `docs/user-guide/coordinators.md` (*Board*) and `still_blocked` of `item_unblocked` in `docs/user-guide/agent-tools.md` (*Messages between a coordinator and its workers*).

## Phase 4: User Story 3 - Restart a dead worker from its card (P2)

**Goal**: an owner or operator restarts a stopped or failed worker with two choices.

**Independent test**: on a board with one stopped worker, choose **Restart worker** and see the mark go.

### Tests

- [ ] T030 [P] [US3] Write failing Jest tests in `client/tests/features/coordination/board.test.tsx`: the menu has **Restart worker** after *Open worker* only for an owner or operator, an open item not on hold, with `worker_failed` or `worker_stopped`, also for another coordinator's task, and not for a viewer or for *unreachable* or *workspace gone* alone; it sends `start_worker_session { unit }` with no dialog; while on its way the card shows "Restarting the worker…" and the entry is disabled, also after the card is unmounted by a change of phase; a refusal shows as an alert until the next try or until the mark is gone.
- [ ] T031 [P] [US3] Write failing tests in `orch-tests/board_sessions.rs`: `start_worker_session` on a failed worker whose session is live ends and starts it; a failed or refused restart (`on_hold`, `waits_for_room`, gone session or workspace) leaves the item BLOCKED with the same cause and `dead_since` unchanged, also when the live session was ended; two users restarting at once leave one session running.
- [ ] T032 [P] [US3] Write a failing Playwright test in `client/e2e/coordinator-board.spec.ts`: the menu at phone and desktop width, by pointer and by keyboard, restarts a stopped worker and the mark goes.

### Implementation

- [ ] T033 [US3] Add **Restart worker** to the `OverflowMenu` of `client/src/features/coordination/BoardItem.tsx` with its own `useRequest`, keeping its state above `BoardItem` by task in `BoardColumn.tsx` or `BoardPane.tsx`, with `AppLoading` and `AppText role="caption" tone="danger" accessibilityRole="alert"`, and the texts in `client/src/i18n/en.json` and `pl.json`; change the orchestrator only where T031 fails; make T030 to T032 pass.
- [ ] T034 [US3] Describe **Restart worker** in `docs/user-guide/coordinators.md` (*Board*).

## Phase 5: Polish

- [ ] T035 Check the card and the header by hand as [quickstart.md](quickstart.md) B says (wide and narrow, light and dark, as a viewer), run `ui-review` on the client diff, and fix what they find.

## Dependencies & Execution Order

- Phase 1 blocks every story. US1 blocks US2 (a released item must exist) and US3 (both edit the card).
- In a phase the tests come first. Core before store, store before looks, looks before API, API before client.
- `[P]` marks tasks that share no file with another open task of the phase.

Parallel examples: US1 T008 to T011 touch separate test files; US2 T021, T023 and T024;
US3 T030 to T032.

## Implementation Strategy

US1 alone ends the harm the issue reports, but a released item whose worker runs again would keep its stale mark, so US1 is not
shipped alone: the three stories reach `main` in one pull request (ledger D1, issue #2904).

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot). This feature has one, which also carries the
design documents (ledger D1).

### M1 — Release, return and restart of a dead worker 🎯 MVP

- **Tasks**: T001–T035
- **Deliverable**: a stopped, failed, unreachable or workspace-less worker frees its slot after 15 minutes, loses its marks when it runs again, and a stopped or failed one is restarted from its card.
- **Satisfies**: US1 acceptance scenarios 1–10; US2 1–9; US3 1–6; FR-001 to FR-018; SC-001 to SC-005
- **Verify**: quickstart.md §A (`mise run test-core`, `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator <filter>` with the filters `board`, `dead_worker`, `messages::` and `queue::`, `npm test -- board`, `npm run e2e -- coordinator-board`) and §B
- **Depends on**: —
- **Tier**: full
