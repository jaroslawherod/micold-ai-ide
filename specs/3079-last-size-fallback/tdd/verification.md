---
feature: 3079-last-size-fallback
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: 362f42499
behaviors: 18 # test tasks of tasks.md; there is no tdd/test-list.md
proven: 0
likely: 5
test_after: 13
no_test: 0
high_smells: 0
criteria_total: 16 # acceptance scenarios US1-US3
criteria_covered: 16
mutation_score: unmeasured # 4 hand-seeded faults: 1 caught (control), 3 survived
mutants_survived: 3
suite: targeted only; 244 core lib, 39 worker_resize, 14 crd, 16 last_size, 37 worker_pod_store, 1 listener_reconcile; 0 failed
---

# TDD Verification: a worker waiting for room can go on at its last size

**Verdict: FAIL.** 13 of 18 behaviors have no record of a red before the code, and three seeded faults survived in
behaviors that are marked done (F1, F2, F3). No weakened existing test and no HIGH smell was found. The ordering gap is
history and cannot be repaired by a task; F1 to F3 can.

The audit ran from a fresh context. M1, M2, M3 are ce79aa973 (#3310), 883fbb4c7 (#3328), 99328fe4f (#3347).

## Test-first evidence

There is no `tdd/test-list.md` or `tdd/cycle-log.md`. Behaviors are the test tasks; reds are from `tdd-evidence.md`;
order is from the PR commits.

| Behaviors | Class | Evidence |
| --- | --- | --- |
| T001, T002, T004, T006, T008, T010, T013, T015, T019 | TEST_AFTER | `tdd-evidence.md` says M1's tests were written before the record and the red was shown afterwards by seeded faults; no red-first record. Tests and source share a commit (`1ec5b17fc`, `2ae24cd90`, `623f3ea52`, `364bdae07`); the refusal cases of T013 came later (`885a7712b`) |
| T012 (with T018) | TEST_AFTER | `b7719525f` adds t10 after the source; red shown by its twins only |
| T021 | TEST_AFTER | source in `364bdae07`, test in `dc719f870` |
| T027, T037 | TEST_AFTER | Playwright cases written after the code, red by removal |
| T026, T029, T032, T034, T036 | LIKELY | red against the unchanged code recorded; no cycle log |

Existing tests: none weakened. `daemon_instance_crd.rs` excludes `keepLastSize` from the immutability rule, which is the
new behavior; `flow_steps.rs` moves a read earlier (flaky fix). `ci.yml` raises the kind job limit from 40 to 50 min.

Tasks: all ticked. T039 names `docs/user-guide/projects.md`, which does not exist; the text is in `coordinators.md`.

## Findings

| # | Severity | Finding | Evidence, and what should be asserted | Command that must pass |
| --- | --- | --- | --- | --- |
| F1 | HIGH | The audit entry's sizes are not asserted (FR-017, T013): with both sizes emptied, 16/16 pass | `crates/micold-orchestrator/tests/orchestrator/worker_pods/last_size.rs:88` counts entries only; assert user, unit, project, last size and size in force | `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator last_size` |
| F2 | HIGH | "Ran out of memory at its last size" has no negative case (FR-002): with the comparison always true, 39/39 and 16/16 pass | `crates/micold-core/tests/worker_resize.rs:1129` (test starting there); assert `out_of_memory` false with no kill and with a kill under a limit above the last size | `scripts/dev/build-lock.sh cargo test -p micold-core --test main worker_resize::` |
| F3 | MED | A suspended instance's pod is not to count as a lack (SC-007): with the filter removed, 16/16 pass | `worker_pods/last_size.rs:443`; add a suspended instance with an unschedulable status and expect `unknown` | as F1 |
| F4 | MED | No test that hold or park after the choice, before the worker is back, ends it (FR-009) | `worker_resize.rs:1210` covers Closed and Discarded only; add the held and parked cases, expect `Stage::Over` and `DropLastSize` | as F2 |
| F5 | LOW | A `memory_request` proposal is never checked for the room line (FR-018); by reading, not seeded | `apps/client/tests/features/coordination/proposalBody.test.tsx`, room cases use `memory` and `cpu` only | `npx jest proposalBody` in `apps/client` |
| F6 | LOW | "A second window shows the choice" pushes the new state into that window itself (FR-016); no orchestrator test reads the pushed change | `apps/client/e2e/coordinator-workers.spec.ts`, case `a second window shows the choice without a reload`; assert a subscribed second socket gets `stage: starting` | as F1 |

## Mutation results

Hand-seeded, one at a time, each restored with `git checkout`; suites green afterwards.

| Mutant | Survived | Judgment |
| --- | --- | --- |
| `core/coordination/last_size.rs` `waits()`: kill always counts as at the last size | yes | F2 |
| `orch/coordination/last_size.rs` `detail()`: no sizes | yes | F1 |
| `orch/coordination/proposal_room.rs`: suspended instances counted | yes | F3 |
| `core/coordination/last_size.rs` `spares()`: `<=` to `<` (control) | no | boundary pinned |

## Traceability

| Criterion | Tests | End to end |
| --- | --- | --- |
| US1 1, 2, 7 | jest `workerPod.test.tsx`, Playwright, `last_size.rs`, t10 | yes (t10 in CI) |
| US1 3 to 6 | `last_size.rs` (value unchanged, one `worker_back`, one worker only in core), `worker_resize.rs` (no clock chooses) | yes; 4 at step level only |
| US2 1 to 3 | `worker_resize.rs`, `an_earlier_kill_counts_only_above_the_limit_of_the_choice`, t10 | yes |
| US2 4 | `worker_resize.rs::a_kill_from_before_the_choice_...` | no, step level only |
| US3 1 to 5 | `cluster_room` table tests, `a_proposal_for_a_larger_size_says_whether_there_is_room`, `proposalBody.test.tsx` | yes; 1 on the mock only (FR-021) |

## What was not audited

- Jest, Playwright, protocol package tests: not run (no `node_modules` in the worktree); read only.
- `kube_adapters.rs`: not run (the target name used does not exist).
- t10 and the kind checks: not run.
- No workspace suite, no `cargo mutants`, no coverage.
- The unit tests of `reconcile.rs`, `spec.rs` and `room.rs` were run and sampled, not graded line by line.
- No remediation tasks were appended to `tasks.md`: only this file was to change.

## Remediation (close, after the audit)

The verdict above is the audit's. The close then added tests, with no source change:

| Finding | Test added | Checked against |
| --- | --- | --- |
| F1 | the choice test asserts the audit entry's user, action, unit and both sizes | sizes removed: fails |
| F2 | `a_wait_says_out_of_memory_only_after_a_kill_at_no_more_than_the_last_size` | comparison always true: fails |
| F3 | a suspended instance, left alone by the played listener, with a lacking status | filter removed: fails |
| F4 | `a_hold_or_a_park_before_the_worker_is_back_ends_the_choice` | passes; no fault seeded |
| F5 | jest: `asks about room for a larger memory request too` | `memory_request` removed: fails |
| F6 | a second, subscribed connection is pushed `stage: starting` | passes; no fault seeded |

The 13 behaviors without a red-first record stay as history.
