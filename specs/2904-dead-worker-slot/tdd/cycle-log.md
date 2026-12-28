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
