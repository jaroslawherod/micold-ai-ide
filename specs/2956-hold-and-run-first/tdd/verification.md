---
feature: 2956-hold-and-run-first
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: cf8037a
behaviors: 23
proven: 0
likely: 0
test_after: 23
no_test: 0
high_smells: 0 # sampled, see "What was not audited"
criteria_total: 41 # FR-001..027, FR-031..035, SC-001..007, SC-009, SC-010
criteria_covered: 41 # two of them only partly (findings 5, 6)
mutation_score: unmeasured # 15 deliberate mutants, cargo-mutants not installed
mutants_survived: 3
suite: "partial: core --lib board 118 passed; orchestrator + hold_and_first 1146 passed, 1 env failure; client board/i18n passed; protocol 458 passed"
---

# TDD Verification: Put tasks on hold and run one task first

**Verdict: FAIL.** Three deliberate mutants in behaviours ticked done survive every orchestrator test, and no
behaviour has a recorded test-first red.

The audit ran in a fresh context that did not write the feature. There is no `tdd/test-list.md` or
`cycle-log.md`: each test task of `tasks.md` is one behaviour.

## Test-first evidence

History is `b0f03d7..0697930`. No commit message records a red. D41 records faults seeded after the code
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

Existing tests: no removed or loosened assertion found that the specification does not explain
(`coordinator-board.spec.ts` p8 text, `board.test.tsx` `onHold: 0`, the quiet-time test of
`worker_pod_store.rs` now keyed on `on_node`, FR-016). No new skip or `only`.

## Findings

| # | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| 1 | HIGH | A hold given again before the worker was told of the first keeps `cut_off`; dropping that survives. Assert it: hold mid-turn, resume, hold again before `resumed`, resume, `cut_off == true` (FR-012) | `crates/micold-orchestrator/src/coordination/holds.rs:196` |
| 2 | HIGH | `on_its_way` excluding a task with `machine_wait` is unpinned. Assert that a resumed task whose machine filled asks for room again and is not counted as holding a place (FR-011) | `crates/micold-orchestrator/src/coordination/host_room.rs:348` |
| 3 | HIGH | A held task's pod that is still starting counting as `leaving` is unpinned. Assert that a first task keeps room while that place is being given back (FR-018, FR-031) | `crates/micold-orchestrator/src/coordination/host_room.rs:320` |
| 4 | process | 23 behaviours are TEST_AFTER; T013 and T025 are ticked "red" and history shows otherwise. Not repairable afterwards, so no task | table above |
| 5 | MED | No test asserts the audit entry `task.first_removed` (FR-024) | `crates/micold-orchestrator/src/coordination/holds.rs:401` |
| 6 | MED | `orders_paragraph` has a unit test; no test reads a coordinator's briefing with a held or first task (FR-022) | `crates/micold-orchestrator/src/coordination/coordinator_runtime.rs:242` |
| 7 | MED | Fixed 12 s sleeps stand for "nothing starts it" | `crates/micold-orchestrator/tests/hold_and_first.rs:439,522,640,707` |
| 8 | MED | E4 requires both `kept_for_first` and `no_capacity` to have been seen, which depends on timing | `crates/micold-orchestrator/tests/hold_and_first.rs:610` |

The known follow-up (`link_unit` stores no `hold_note` for a task resumed before its link) is not repeated.

## Mutation results

One mutant at a time, file restored and `git status` checked clean after each.

| Mutant | Survived | Caught by |
| --- | --- | --- |
| `board.rs` hold keeps the first mark | No | `board::holds` |
| `board.rs` resume takes the slot at once | No | `board::holds` |
| `room.rs` `keeps` ignores room held only outside | No | `board::room::tests` |
| `room.rs` `waited_for` empty | No | `board::room::tests` |
| `room.rs` a running worker's pod is given back | No | `board::room::tests` |
| `room.rs` the task it comes after can be picked | No | `board::room::tests` |
| `holds.rs` no `held_dependency` refusal | No | `board`, `ws_board_contract` |
| `holds.rs` limit of 200 shifted by one | No | `board` |
| `holds.rs` own coordinator is told its own order | No | `board` |
| `holds.rs:196` `cut_off` not carried over | **Yes** | none |
| `host_room.rs` a held running worker is not leaving | No | `board` |
| `host_room.rs:348` `machine_wait` ignored | **Yes** | none |
| `host_room.rs:320` held starting pod not leaving | **Yes** | none |
| `merge_gate.rs` retry of a held task not refused | No | `merge_gate`, `ws_board_contract` |
| `holds.rs` guard lets a held worker through | No | `board_sessions` |

The three survivors were rerun against the whole `orchestrator` target (1140 tests) and `hold_and_first` (7):
the only failure was `store_slow::a_save_lost_with_the_database_is_reported_on_stderr_without_the_password`,
which needs a password in the test URL and the audit's server used `trust`.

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

- No `cargo test --workspace`. Core ran only `--lib board`; the daemon, sandbox and shell-script suites did not run.
- The 15 mutants are a sample, not mutation testing. None in the client, the protocol package, `queue.rs`,
  `board_sessions.rs` or `worker_pods.rs`.
- The smell pass read `hold_and_first.rs` in full and other test files only in parts; no separate reviewer ran.
  `high_smells: 0` is for what was read.
- The Playwright specs were not run. Client and protocol tests ran in the copy under `/tmp/ui-review-2956/src`,
  whose `src` and `tests` match the worktree.
- Coverage was not run.
- Traceability is by test names and targeted reading, not an assertion-by-assertion check of each criterion.
