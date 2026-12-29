# Cycle Log: CI on main

Append only. Newest last. Commands run through `scripts/dev/build-lock.sh`.

## Cycle 1: U1 (T002, T003, T004)

- test: `crates/micold-orchestrator/tests/orchestrator/main_ci.rs`, 3 tests
- red: `cargo test -p micold-orchestrator --test orchestrator main_ci::`, before the migration was there: `0 passed; 3 failed`, `no such table: main_ci`
- green: STORE_GREEN
- notes: PostgreSQL is skipped here (`MICOLD_TEST_POSTGRES_URL` not set); CI runs it

## Cycle 2: U2 (T006)

- test: `crates/micold-e2e/src/trackers/fake_github_runs.rs` and `fake_github.rs`, 3 tests
- red: none recorded: the tests and the fake were written together
- green: FAKE_GREEN

## Cycle 3: U3 (T007, T008)

- test: `crates/micold-core/src/coordination/main_ci.rs`, module `tests`, 20 tests
- red: `cargo test -p micold-core --lib coordination::main_ci`, with a `next` that asks nothing: `1 passed; 19 failed`; the one that passed is about the request paths
- green: the same command, `20 passed; 0 failed`; on the way it found that the first read forgot the other candidates for the newest run while it asked about a workflow

## Cycle 4: U4, U5 (T009, T010, T011)

- test: `crates/micold-orchestrator/tests/orchestrator/main_ci.rs`, 14 tests over a scripted `GhRunner`
- red: `cargo test -p micold-orchestrator --test orchestrator main_ci::`, with a `cycle_once` that reads nothing: `3 passed; 14 failed`, the 3 are the store's
- green: the same command, `17 passed; 0 failed`
- notes: on the way three tests failed for a reason of their own: their runs had one creation time, so the list went on to further pages, and the look at an old run was counted as one of the 55. `watch` has no test here; T012 covers it
