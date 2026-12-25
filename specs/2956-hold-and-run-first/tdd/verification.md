---
feature: 2956-hold-and-run-first
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: 5616c3c
behaviors: 23
proven: 0
likely: 0
test_after: 23
no_test: 0
high_smells: 0 # sampled, see "What was not audited"
criteria_total: 41 # FR-001..027, FR-031..035, SC-001..007, SC-009, SC-010
criteria_covered: 41 # two of them only partly (findings 5, 6)
mutation_score: unmeasured # deliberate mutants only: 15 at cf8037a, the 3 survivors and 1 client mutant at 5616c3c
mutants_survived: 0
suite: "partial: orchestrator --test orchestrator 1166 passed, 1 env failure; hold_and_first 7 passed; client jest board 38 passed"
---

# TDD Verification: Put tasks on hold and run one task first

**Verdict: FAIL.** No behaviour has a recorded test-first red (23 `TEST_AFTER`), which history cannot repair. The
three surviving mutants (findings 1 to 3) are now killed by T043 to T045. No open finding is `HIGH`; 5 to 8 are
`MED` and tracked as follow-ups.

This is a re-run of the audit of `cf8037a`, in a fresh context that did not write the feature. There is no
`tdd/test-list.md` or `cycle-log.md`: each test task of `tasks.md` is one behaviour.

## Test-first evidence

The table is carried over from the audit of `cf8037a` and was not re-derived; its history is `b0f03d7..0697930`. No commit message records a red. D41 records faults seeded after the code
existed (T041), which shows strength, not order. D42 records tests seen red for the ten review fixes, which
covers those fixes, not the behaviours as first built.

| Behaviour (task) | Class | Evidence |
| --- | --- | --- |
| T003, T004, T006, T007, T009 | TEST_AFTER | test and source in one commit (`6501d66`), no red recorded |
| T011 | TEST_AFTER | one commit (`6df9cb0`) |
| T013 | TEST_AFTER | `hold_and_first.rs` first appears in `00cfe7d`, after T015's source in `551a7ea`, though ticked "red" |
| T014 | TEST_AFTER | one commit (`551a7ea`) |
| T016, T018 | TEST_AFTER | one commit (`00cfe7d`) |
| T020 | TEST_AFTER | one commit (`6574dab`) |
| T022, T023 | TEST_AFTER | one commit (`314c0c1`) |
| T025 | TEST_AFTER | run-first E1, E3, E4 land in `d8ca39c`, after T027's source in `14b66e3` |
| T026 | TEST_AFTER | one commit (`14b66e3`) |
| T028, T030, T032 | TEST_AFTER | one commit (`d8ca39c`) |
| T033 | TEST_AFTER | one commit (`e01e143`) |
| T035 | TEST_AFTER | test in `7ec9291`, after the source |
| T037, T038 | TEST_AFTER | one commit (`fa7f1b8`) |
| T039 | TEST_AFTER | spec in `97a8dd9`, after the UI in `fa7f1b8` |

Since `cf8037a`, the feature's own commits are `8123162` (dialog on a short window, T043 to T045) and `b8b3fe7`
(failed read stays in view). Each has its test and source in one commit. `8123162` records T043 to T045 seen red
with their mutants; no commit message records a red for the two dialog fixes; the ledger does (M2 gates and reviews). Both merges of `origin/main` (`a22faa0`,
`4e98fd6`) have no conflict hunks, and the two feature commits only add assertions.

Existing tests (at `cf8037a`): no removed or loosened assertion found that the specification does not explain
(`coordinator-board.spec.ts` p8 text, `board.test.tsx` `onHold: 0`, the quiet-time test of
`worker_pod_store.rs` now keyed on `on_node`, FR-016). No new skip or `only`.

## Findings

| # | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| 4 | process | 23 behaviours are TEST_AFTER; T013 and T025 are ticked "red" and history shows otherwise. Not repairable afterwards, so no task | table above |
| 5 | MED | No test asserts the audit entry `task.first_removed` (FR-024); `board.rs:2712` asserts the coordinator message `task_first_removed` only | `crates/micold-orchestrator/src/coordination/holds.rs:401` |
| 6 | MED | `orders_paragraph` has a unit test; no test reads a coordinator's briefing with a held or first task (FR-022) | `crates/micold-orchestrator/src/coordination/coordinator_runtime.rs:242` |
| 7 | MED | Fixed 12 s sleeps stand for "nothing starts it" | `crates/micold-orchestrator/tests/hold_and_first.rs:439,522,640,707` |
| 8 | MED | E4 requires both `kept_for_first` and `no_capacity` to have been seen, which depends on timing | `crates/micold-orchestrator/tests/hold_and_first.rs:610` |

Cleared since `cf8037a`: 1 (`cut_off` kept on a second hold), 2 (`machine_wait` honoured by `on_its_way`), 3 (a held
task's starting pod counts as `leaving`). The three new tests assert stored state and computed room, with no smell
found.

The known follow-up (`link_unit` stores no `hold_note` for a task resumed before its link) is not repeated.

## Mutation results

One mutant at a time, file restored after each; `git status` clean. At `5616c3c`, each run was
`--test orchestrator board` (124 tests), green again (124 passed) after the last restore.

| Mutant | Survived | Caught by |
| --- | --- | --- |
| `holds.rs:196` `cut_off` not carried over | No | `board_sessions::a_hold_given_again_before_the_worker_was_told_keeps_that_it_was_cut_off` |
| `host_room.rs:349` `machine_wait` ignored | No | `board_sessions::a_resumed_task_whose_machine_was_full_asks_for_room_again_and_holds_no_place` |
| `host_room.rs:321` held starting pod not leaving | No | `board::the_place_of_a_held_task_whose_pod_still_starts_is_kept_for_a_first_task` |
| `RunFirstDialog.tsx` failed-read banner inside the scrolling list | No | `board.test.tsx` "shows a failed read with a retry" (run on a copy of the tree) |

The other 12 mutants were caught at `cf8037a` and were not rerun: `board.rs` hold and resume; four in `room.rs`;
three in `holds.rs` (dependency refusal, limit of 200, own coordinator told) and its session guard;
`host_room.rs` held running worker; `merge_gate.rs` retry.

## Traceability

| Criteria | Tests | End to end |
| --- | --- | --- |
| FR-001 to FR-012, FR-035, SC-001, SC-002, SC-005 | `board::holds`, `board_sessions`, `merge_gate`, `messages` | `hold_and_first` E1, E2, E5 |
| FR-013 to FR-020, SC-003, SC-004, SC-006 | `board::room::tests`, `board`, `worker_pods` | E1, E3, E4 |
| FR-021 to FR-024 | `board`, `role_prompt_contract`, briefing unit test | partly (findings 5, 6) |
| FR-025 to FR-027, FR-033, SC-007, SC-009 | `board.test.tsx`, scenarios, `coordinator-hold.spec.ts` | yes, against the fake backend |
| FR-031, FR-032, FR-034, SC-010 | `worker_pods/hold.rs`, `hold_and_first`, existing suites | yes |

Out of scope, moved to #2968 by the user (D33): FR-028, FR-029, FR-030, SC-008.

## What was not audited

- No `cargo test --workspace`. Besides the client board jest suite, only the `micold-orchestrator` targets `orchestrator` and `hold_and_first` ran, on
  SQLite and PostgreSQL. The one failure, `store_slow::a_save_lost_with_the_database_is_reported_on_stderr_without_the_password`,
  needs a password in the test URL and the audit's server used `trust`. Core, daemon, protocol and shell suites did
  not run.
- Test-first classes, traceability and the 12 earlier mutants were carried over from `cf8037a`, not redone.
- The mutants are a sample, not mutation testing.
- The smell pass covered the tests added by the two feature commits; no separate reviewer ran.
- The Playwright specs, including the new short-window case, were not run.
- What `origin/main` brought in since `cf8037a` (#2915 M2 and others) was not audited, including its `Unreachable`
  arms in `host_room.rs`.
- Coverage was not run.
