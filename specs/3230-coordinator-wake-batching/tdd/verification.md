---
feature: 3230-coordinator-wake-batching
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: 5e4ef217c
behaviors: 24 # tasks T001-T026 without T003 (refactoring) and T026 (docs)
proven: 0
likely: 2
test_after: 22
no_test: 0
high_smells: 0
high_findings: 3
criteria_covered: not counted one by one (checked per story)
mutation_score: null # 8 hand mutants, 5 caught, 3 survived
suite: targeted only; 40 + 11 + 87 + 7 passed, 0 failed
---

# TDD Verification: coordinator wake batching

**Verdict: FAIL.** Test-first cannot be shown for 22 of 24 behaviours, and three hand mutants survive in behaviours marked done.

Audited: `c8af68176^..c8af68176` and `5e4ef217c^..5e4ef217c`, from a context that wrote neither.

## Test-first evidence

No `tdd/test-list.md` and no `tdd/cycle-log.md`; history is squashed. The only record is ledger decision D10 and the PR texts.

| Behaviour | Class | Evidence |
| --- | --- | --- |
| T001, T002 | LIKELY | D10: red seen before the code |
| T004 | TEST_AFTER | D10: store tests never shown red |
| T005-T015 | TEST_AFTER | D10: written or shown red after the code; some never red |
| T016 | TEST_AFTER | D10: briefing test never red |
| T017-T025 | TEST_AFTER | PR #3312: "Tests were not all seen failing"; no per-test record |
| T003, T026 | NOT_APPLICABLE | refactoring, docs |

## Findings

Paths: `O/` = `crates/micold-orchestrator/src/coordination/`, `T/` = `crates/micold-orchestrator/tests/orchestrator/`.

| # | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| F1 | HIGH | Withdrawal of a parked worker's `stuck` (FR-014) is untested: `parked: false` survives. | `O/coordinator_wakes.rs:375` |
| F2 | HIGH | Withdrawal for a unit that no longer runs or is closed (FR-014) is untested: `runs: true` survives. | `O/coordinator_wakes.rs:374` |
| F3 | HIGH | `a_silence_whose_start_moved_back_is_not_told_again` passes with `since >= last` changed to `since == last`, the case it names. Why it passes was not determined. | `O/unit_supervision.rs:988`, test near :1470 |
| F4 | MEDIUM | `a_pointer_that_could_not_be_noted_is_made_in_the_next_cycle` was removed; PR #3258 names only one removed test. The design change explains it, and the nearest replacement is `a_line_whose_mark_is_not_stored_is_typed_again_by_a_new_process_alone`. | `T/main_ci.rs` (c8af68176) |
| F5 | MEDIUM | The `stuck` end-to-end case inserts the message itself (`{unit}:stuck:0`), so no end-to-end test goes from stuck detection to withdrawal or no-repeat (US4.1-4.3). | `T/coordinator_wake.rs:237-245` |
| F6 | MEDIUM | Absence is asserted after fixed real sleeps (5 s). | `T/coordinator_wake.rs:11,101`; `T/worker_tuning_evidence.rs` (`two_failures_of_one_look_type_one_pointer`) |
| F7 | LOW | An existing assertion changed (`forgotten` was `["t0"]` in a quiet time, now empty) and the test name still says "quiet or not". The change follows research R10. | `crates/micold-core/tests/capacity_look.rs` (`a_told_task_without_room_is_forgotten_quiet_or_not`) |

Other changed existing tests were read in the `tests/` diffs of both commits; they follow the new timing, and no skip or exclusion was added.

## Mutation results

Hand mutants, one at a time, each restored with `git checkout`.

| Mutant | Rule | Result |
| --- | --- | --- |
| `wake.rs` `age > GROUPED_SECS` to `>=` | window | caught (3 tests) |
| `wake.rs` `age > QUIET_SECS` to `>=` | max age | caught (1) |
| `wake.rs` `first_line` `any` to `all` | grouping anchored on the oldest | caught (5) |
| `queue.rs` `covered` without `row.held` | no repeat of `capacity_free` | caught (1) |
| `coordinator_calls.rs` `start_task` keeps the offers | offer is news again | caught (2 e2e) |
| `coordinator_wakes.rs` `parked: false` | withdraw `stuck` | survived (83 passed) |
| `coordinator_wakes.rs` `runs: true` | withdraw `stuck` | survived (83 passed) |
| `unit_supervision.rs` `>=` to `==` | no repeat of `stuck` | survived (62 passed) |

No class mutant was run; the class table is pinned by `each_event_has_the_class_the_spec_gives_it` (read, not mutated). Survivors were run against the `coordinator_wakes::` and `unit_supervision::` library tests only (the third against `unit_supervision::` only), not the integration tests.

## Traceability

| Story | Tests | End to end |
| --- | --- | --- |
| US1 | `wake.rs`, `coordinator_wakes.rs`, `read_inbox.rs` | 1.1, 1.2; 1.3-1.5 unit only |
| US2 | `coordinator_wakes.rs`, `T/coordinator_wake.rs` | 2.1, 2.2, 2.4, 2.5 |
| US3 | the same | 3.1, 3.2, 3.4-3.6, 3.9 |
| US4 | `unit_supervision.rs`, `capacity_look.rs`, `T/queue.rs`, `T/worker_pods/room.rs` | `capacity_free` yes; `stuck` partial (F5) |
| US5 | `coordinator_event_guide.rs`, `briefing.rs` | guide table |

## What was not audited

- Workspace and whole-crate suites, PostgreSQL, the kind stack, quickstart B, clippy, fmt.
- `cargo mutants` and coverage.
- Ran by filter only: core `wake::`, `unit_ladder::`, `briefing::`, `coordinator_event_guide`, `capacity_look::`; orchestrator lib `coordinator_wakes::`, `read_inbox::`, `unit_supervision::`, `messages::`, `announce::`; e2e `coordinator_wake`. The `T/queue.rs`, `T/worker_pods/room.rs` (but for the two of the `start_task` mutant) and `store_suite.rs` tests were not run.
- The smell pass was not exhaustive: `store_suite.rs`, `store_migrations.rs`, `announce.rs`, `briefing.rs`, `coordinator_event_guide.rs` and `unit_ladder.rs` tests were not read line by line.
- FR and SC were not mapped one by one.

## Close follow-up (2026-12-31)

The verdict above is of the audit, before these changes.

- F1, F2: fixed by `a_stuck_of_a_parked_worker_is_withdrawn` and `a_stuck_of_a_worker_that_does_not_run_is_withdrawn`; each was red under its mutant.
- F3: fixed. The id of a `stuck` carries the reported last activity, not the time of an unpark, so the old test never moved the start back. It now does, and is red under `==`. A comment and research R8 that said otherwise are corrected.
- F7: the test is renamed.
- F4, F5, F6 and the test-first grade: declined or recorded, see the ledger (`declined`, D10).
