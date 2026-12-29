# Cycle Log: CI on main

Append only. Newest last. Commands run through `scripts/dev/build-lock.sh`.

## Cycle 1: U1 (T002, T003, T004)

- test: `crates/micold-orchestrator/tests/orchestrator/main_ci.rs`, 3 tests
- red: `cargo test -p micold-orchestrator --test orchestrator main_ci::`, before the migration was there: `0 passed; 3 failed`, `no such table: main_ci`
- green: the same command after the migration and the store, `3 passed`; repeated in cycle 6
- notes: PostgreSQL is skipped here (`MICOLD_TEST_POSTGRES_URL` not set); CI runs it

## Cycle 2: U2 (T006)

- test: `crates/micold-e2e/src/trackers/fake_github_runs.rs` and `fake_github.rs`, 3 tests
- red: none before the code: the tests and the fake were written together. Checked afterwards with the two routes of the fake unwired: `cargo test -p micold-e2e --lib fake_github`, `14 passed; 1 failed` (`scripted_runs_are_read_over_rest`)
- green: the same command with the routes back, in the final gate, `15 passed; 0 failed`

## Cycle 3: U3 (T007, T008)

- test: `crates/micold-core/src/coordination/main_ci.rs`, module `tests`, 20 tests
- red: `cargo test -p micold-core --lib coordination::main_ci`, with a `next` that asks nothing: `1 passed; 19 failed`; the one that passed is about the request paths
- green: the same command, `20 passed; 0 failed`; on the way it found that the first read forgot the other candidates for the newest run while it asked about a workflow

## Cycle 4: U4, U5 (T009, T010, T011)

- test: `crates/micold-orchestrator/tests/orchestrator/main_ci.rs`, 14 tests over a scripted `GhRunner`
- red: `cargo test -p micold-orchestrator --test orchestrator main_ci::`, with a `cycle_once` that reads nothing: `3 passed; 14 failed`, the 3 are the store's
- green: the same command, `17 passed; 0 failed`
- notes: on the way three tests failed for a reason of their own: their runs had one creation time, so the list went on to further pages, and the look at an old run was counted as one of the 55. `watch` has no test here; T012 covers it

## Cycle 5: A1 (T012, T013)

- test: `crates/micold-orchestrator/tests/main_ci.rs`, 1 test over the real sockets
- red: `cargo test -p micold-orchestrator --test main_ci`, with `watch` not started: `not in 60 s: the coordinator is told`
- green: with `watch` started, the same test passes the assertions of T012 and stops at those of T016 (cycle 6)

## Cycle 6: A2, A3, U6, U7, U8 (T014 to T020)

- test: 11 new tests in `core/main_ci.rs`, 5 in `tests/orchestrator/main_ci.rs`, and the rest of the end-to-end test
- red: `cargo test -p micold-core --lib coordination::main_ci`, while `tell` took every broken job for new: `21 passed; 10 failed`. `failed_runs_between_two_reads_give_one_event` passed from the start: T008 already gave it
- red: `cargo test -p micold-orchestrator --test main_ci --test orchestrator -- main_ci:: on_main`: `17 passed; 5 failed`, and the end-to-end test: `the same failure`, 2 events instead of 1
- green: core `31 passed; 0 failed`; orchestrator `22 passed; 0 failed` and `1 passed; 0 failed`
- notes: `a_run_that_left_both_lists_is_read_by_its_id` expected the same failure to be told twice, as T008 did it; it now expects no second event

## Cycle 7: a MINOR of review A, round 2

- test: `a_workflow_whose_runs_have_titles_of_their_own_is_named_by_itself` now has a `path` with a ref behind it
- red: `cargo test -p micold-core --lib coordination::main_ci`: `31 passed; 1 failed`, `left: "main"`, `right: "deploy.yml"`
- green: `cargo test -p micold-core --lib coordination::`: `441 passed; 0 failed`

## Cycle 8: findings 2 and 4 of the audit

- test: `a_new_default_branch_begins_anew` and `a_clock_that_was_set_back_does_not_stop_the_reading` in `tests/orchestrator/main_ci.rs`; the code was there before them
- red: by mutants. `due` without `last > now`: `23 passed; 1 failed` (the clock). `read_branch` that keeps the old state: the first form of the branch test passed all the same, since its new run also passed the job that was broken before; with a run that has only `lint`, `23 passed; 1 failed` (the event on `trunk` still names `e2e`, the job that was broken on the old branch)
- green: `cargo test -p micold-orchestrator --test orchestrator main_ci::`: `24 passed; 0 failed`

## Cycle 9: cancelled runs, core (T023, T024)

- test: 5 new tests in `core/main_ci.rs`; two older ones no longer give a cancelled run a failed job
- red: `cargo test -p micold-core --lib coordination::main_ci`, before `Outcome`: `32 passed; 5 failed`, the 5 new ones, as no jobs of a cancelled run were read
- green: the same command, `37 passed; 0 failed`

## Cycle 10: cancelled runs over the store (T025)

- test: `a_cancelled_run_with_a_failed_job_is_told_in_one_cycle` and `a_replaced_run_costs_one_request_once_and_hides_no_failure` in `tests/orchestrator/main_ci.rs`, and cancelled runs in `at_most_300_requests_are_sent_in_any_hour_also_over_a_restart`; the code was there before them (cycle 9)
- red: by mutants, `cargo test -p micold-orchestrator --test orchestrator main_ci::`. A cancelled run that has no `Outcome`: `23 passed; 3 failed`, these three. A cancelled run that is not noted in `seen`: `25 passed; 1 failed`, `none is read again`
- green: the same command, `26 passed; 0 failed`

## Cycle 11: finding 1 of review A, round 3

- test: `nothing_is_told_while_a_cancelled_run_is_not_read` in `core/main_ci.rs` now has a cancelled run that is older than a failed one whose jobs are read; before, it passed also without the behaviour. Its old form is `a_cancelled_run_that_broke_other_jobs_is_no_recovery`
- red: by a mutant, `urgent` only for a failed run: `cargo test -p micold-core --lib coordination::main_ci`, `37 passed; 1 failed`, the event names `lint` alone
- green: the same command, `38 passed; 0 failed`
