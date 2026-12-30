# Cycle Log: a dead worker frees its slot

Append only. Newest last.

## Baseline

- suite: not run whole; the workspace suite is left to CI (CLAUDE.md)
- core: `cargo test -p micold-core --lib coordination::board`: 149 passed, 1 failed, `a_large_board_settles_in_time` (500 ms against its
  limit), a time limit missed on the loaded pod by a debug build with one job

## B1: the state of a released item (T001, T002)

- test: `crates/micold-core/src/coordination/board/dead.rs`, 7 tests
- red: **not observed**. An earlier unit was cut off by a restart and left test and code together in 4d2c9ed78. Recorded as test-after
- green: `cargo test -p micold-core --lib coordination::board`: all of `dead.rs` passes

## B2: the stored release (T003, T004)

- test: `board.rs` (2) and `store_migrations.rs` (1) in `crates/micold-orchestrator/tests/orchestrator/`, written by the unit before
- red: `cargo test -p micold-orchestrator --test orchestrator -- dead_and_the_release_outlive one_of_five_and_every dead_since_migration`:
  `0 passed; 3 failed`: `left: (Paused, None)`, `no such column: slot_released`, `the migration is shipped`
- green: the filters `board::`, `store_migrations::` and `queue::`: 146 passed, 1 failed for a missing seed of version 46; with
  `v0046.sql` added, `every_shipped_version` passes too
- notes: sqlite only; the pod has no Postgres, so its half runs in CI

## B3 and B7: the release and the return in the core (T005 to T007, T012, T013, T019, T020, T025)

- test: `board/dead.rs` and `a_dead_worker_keeps_no_board_from_its_end` in `board/returns.rs`, both batches in one cycle, since a board
  with deaths and no returns never ends. The rule for an item that waits for room (T022, T028) is in it too
- red: with the new types and no behavior: `155 passed; 13 failed`, e.g. `left: (Taken, None) right: (Taken, Some(100))`
- green: `cargo test -p micold-core --lib coordination::board`: 167 passed, 1 failed, `a_large_board_settles_in_time`
- strength: with the release 600 s late, the tests of the release and the random runs fail
- `a_large_board_settles_in_time`: 104 to 139 ms alone (limit 500 ms). It fails only in the parallel run: the pod has one CPU, and
  its quota stops all test threads at once. `settle` is not changed by this feature

## B4, B5 (Rust part) and B8: the release and the return in the orchestrator (T008 to T010, T014, T015, T021, T022, T026 to T028)

- test: `board.rs`, `board_sessions.rs` and `messages.rs` in `crates/micold-orchestrator/tests/orchestrator/`
- red: **not observed**. The unit that wrote the tests was cut off and left them uncompiled over stubs; the code was written before
  their first run. Recorded as test-after
- first run: 22 of 26 new tests passed. The other four gave the board no look at the host, without which no waiting item gets a place;
  the tests were wrong and give one now, as the older tests of a hold do
- found by the older tests: a daemon whose record was gone counted as offline since then once its record was back
  (`a_kept_daemon_offline_for_good_ends_no_unit`). It has a clock of its own now
- `a_resumed_task_takes_its_slot_and_its_place_together_in_the_tick_alone` was changed: its unit stayed failed after the resume, as the
  unit store of that file does not see what the resume writes, and such an item is released now (R3)
- green: the filters `board::`, `board_sessions::` and `messages::`: 176 passed, 0 failed
- notes: sqlite only; the Postgres half runs in CI

## B5 (types), B6 and B10: the released card and the restart from the card (T011, T015, T016, T023, T030, T032, T033)

- test: `apps/client/tests/features/coordination/board.test.tsx`, both batches in one cycle, since they change the same files
- red: with the tests and without the code: `7 failed, 42 passed`: the count of released items, the mark, the offer, the restart, the refusal and the
  role. The T023 test passed before the code, as the plan said it may
- green: `npx jest -i board.test.tsx workerPod.test.tsx tests/i18n`: 267 passed; `tsc` and `eslint` clean
- the fake backend refused `start_worker_session` for a worker without a pod; the orchestrator starts one on a shared daemon, so the fake does too
- the Playwright test (T032) has not run: the pod has no browser. It runs in CI
- also run: the lib filters `seen_down` and `are_watched`: 2 passed

## After the merge of #2968, and the findings of review A

- `a_worker_whose_pod_was_given_back_is_dead_only_while_a_mark_says_so`: written for the merge with #2968. Its first run failed for its own
  setup (no project was registered); green after that. The red that led to the code is the older
  `third_failed_come_back_holds_neither_slot_nor_place`, which failed after the merge
- `a_released_worker_that_is_down_after_its_machine_came_back_is_parked_or_marked` and
  `a_parked_worker_whose_report_was_not_read_is_not_marked_for_its_machine`: written with the fixes
- red of both, over the sources before the fixes (975fe6b74): the first failed at its `needed_units` assertion, the second with
  `left: true right: false: Unread`

## B9 (T024) and B11 (T031): the way back end to end, and restarts that fail

- test: `dead_worker_e2e.rs` and `a_restart_that_fails_or_is_refused_leaves_the_worker_dead` in `board_sessions.rs`
- red: **not observed**, or not recorded by the unit that wrote them (0d90a8d30). Recorded as test-after

## The findings of review A round 2, review B and the TDD audit

- `a_released_worker_whose_workspace_or_pod_is_back_gets_its_place_back`, `a_move_of_a_worker_that_waits_for_its_place_takes_its_go_on_back`:
  added after the code, for gaps review B found
- a session its daemon forgot, in `a_released_worker_that_is_down_after_its_machine_came_back_is_parked_or_marked`: red **not observed**
- the Playwright test is refused once before each restart, so a press that does nothing leaves the reason on the card
- `a_restart_that_fails_or_is_refused_leaves_the_worker_dead` now has a worker that is marked as failed while its session is live
  (finding 3 of the audit): it passed on its first run, red **not observed**
