---
feature: 2904-dead-worker-slot
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: 12b0512c7
behaviors: 11 # batches of test-list.md
proven: 5
likely: 0
test_after: 6
no_test: 0
high_smells: 1
criteria_total: 25 # acceptance scenarios
criteria_covered: 25 # FR clauses with gaps: findings 3, 5
mutation_score: unmeasured # left to CI, job "mutants on the diff"
mutants_survived: unmeasured
suite: not run # another build holds the machine; left to CI on PR 3165
---

# TDD Verification: a dead worker frees its slot

**Verdict: FAIL.** Six of eleven batches (B1, B4, B5 Rust, B8, B9, B11) have no observed red phase.

## Test-first evidence

| Behavior | Class | Evidence |
| --- | --- | --- |
| B1 core state | TEST_AFTER | log: red not observed; test and code together in `4d2c9ed78` |
| B2 store | PROVEN | red recorded (`0 passed; 3 failed`); tests in `4d2c9ed78`, migration later in `692d4cfd9` |
| B3 release, core | PROVEN | red recorded (13 failed); test and source in `c1521b569` |
| B4 release, orchestrator | TEST_AFTER | log: red not observed |
| B5 client API and tools (Rust) | TEST_AFTER | log: red not observed (the TypeScript part has a red) |
| B6 released card | PROVEN | red recorded; `0838f79a1` (test) precedes `5e41c87e0` (source) |
| B7 return, core | PROVEN | red recorded with B3; `c1521b569` |
| B8 return, orchestrator | TEST_AFTER | log: red not observed |
| B9 end to end (T024) | TEST_AFTER | no log entry; `0d90a8d30` lands after `0487bbfcb` |
| B10 restart from card, client | PROVEN for Jest (T023 is a guard); TEST_AFTER for T032 | Jest red recorded. Playwright never run; `c056847a0` after `5e41c87e0` |
| B11 restart, orchestrator (T031) | TEST_AFTER | no log entry; `0d90a8d30` lands after the source |

The log records no red for the fixes of review A (`3381695d6`), the restart note (`594f62389`) or the tests of `12b0512c7`.
The log names migration 0046; the tree has 0048 (renumbered).

## Existing tests changed

No assertion was removed, loosened or skipped. The expected values in `board.test.tsx` and `board.rs` gained `released: 0`.
`a_resumed_task_takes_its_slot_and_its_place_together_in_the_tick_alone` changed its path (finding 4).

## Findings

| # | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| 1 | HIGH | The Playwright test cannot fail for a restart that does nothing: after the press it only expects "restarting" and "failure" to be absent, then pushes the unblocked row itself. It should observe the request's effect (a fake state change, or the recorded call) before it pushes the row | `apps/client/e2e/coordinator-board.spec.ts:110-133` |
| 2 | HIGH | T032 is ticked and says "make T030 to T032 pass"; the Playwright test has never run. CI's three e2e jobs were pending | `tasks.md` T032, T033; `tdd/cycle-log.md` B5/B6/B10 |
| 3 | HIGH | No test for FR-015 / T031 "a failed restart leaves the item BLOCKED also when a live session was already ended". The doc comment claims it, but `die` leaves the session `Stopped`, and the test calls a precheck and the fake's `restart_session`, not `start_worker_session` | `crates/micold-orchestrator/tests/orchestrator/board_sessions.rs:2545`, `:2874-2895` |
| 4 | MED | An existing test now calls `queue.change` with units forced to `Running` in memory, not `advance`: the resume-with-room path is checked one layer lower | `crates/micold-orchestrator/tests/orchestrator/board.rs:2282`, `:2717` |
| 5 | MED | FR-007 (release touches no session, pod or place) is asserted for unit records only; `die` discards the fake's calls unchecked. T008 asked for session calls and pod row | `board.rs:3283`, `board_sessions.rs:2545` |
| 6 | MED | US2 scenario 3: the mark turns into "stopped" but "dead since unchanged" is not asserted on that way | `board_sessions.rs:2754` |
| 7 | LOW | `assert_ne!(slot, Released)` where the exact slot is known | `board.rs:3466` |

## Mutation results

Unmeasured here: no build or test command was allowed. Left to CI ("mutants on the diff", 4 shards, pending at audit time).
No deliberate mutants.

## Traceability

| Criterion | Tests | End to end |
| --- | --- | --- |
| US1 1-4, 6, 8 | `board.rs` dead-worker tests, `board/dead.rs` | yes (`dead_worker_e2e.rs`, scenario 1) |
| US1 5, 7 | `board/dead.rs` | core only |
| US1 9, 10 | `board.rs` daemon tests, `messages.rs`, `dead.rs` | orchestrator |
| US2 1, 2 | `board_sessions.rs`, `dead_worker_e2e.rs` | yes |
| US2 3-9 | `board_sessions.rs`, `board.rs`, `dead.rs`, `board.test.tsx` | orchestrator |
| US3 1, 4-6 | `board.test.tsx` | client against the fake; the operator role is not exercised |
| US3 2 | `dead_worker_e2e.rs`, `board.test.tsx` (Playwright: finding 1) | yes |
| US3 3 | `board.test.tsx`, `board_sessions.rs` (finding 3) | partial |

Untested scenarios: none. Tests tracing to nothing: none.

## What was not audited

- No suite, coverage or mutation run; no test was seen to pass by this audit.
- CI runs on PR head `7b05d55b2`; `12b0512c7` (tests only) was not pushed at audit time.
- The Postgres half of the store tests; performance; the manual check of T035 (still open).
- `worker_pods.rs`, `auto_fix.rs`, `merge_gate.rs`, `worker_pod_store.rs` changes (new struct fields per `drift-M1.md`) were not re-read.
