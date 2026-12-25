---
feature: 2915-worker-pods
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: 256fe9ab9 # plus the strengthened tests of the close
behaviors: 25 # rows of the task tables in cycle-log.md
proven: 2
likely: 0
test_after: 23
no_test: 0
high_smells: 0 # smell pass partial, see "What was not audited"
criteria_total: 9 # SC-001 to SC-009
criteria_covered: 9
mutation_score: unmeasured # 13 deliberate mutants, no tool
mutants_survived: 0 # 2 at first, both caught by tests added at the close
suite: "worker_pod 27/0, unsaved_work 9/0, orchestrator worker_pods + board + queue + merge_gate 250/0; everything else in CI"
---

# TDD verification: each worker runs in its own pod

**Verdict: FAIL.** 23 of 25 behaviours were not tested first (Constitution I, decision D48). Nothing else blocks: no criterion is
without a test, and both mutants that survived are caught now.

The audit was not fully independent. The close unit made it inline, as it had no subagent. It wrote none of the tests of M1 and M2,
and it wrote the fix and the tests of the close, which a fresh reviewer reads.

## Test-first evidence

There is no `test-list.md`; a behaviour is a row of the task tables in [cycle-log.md](cycle-log.md).

| Behaviour | Class | Evidence |
|---|---|---|
| T056 | PROVEN | 3 tests seen red before the code |
| T059 | PROVEN | 4 tests seen red before the code |
| T001 to T046, 19 rows | TEST_AFTER | code and tests together; most were then seen red with a seeded fault, four rows have no red run |
| T048, T049, T050, T051, T052 to T055 | TEST_AFTER | seeded faults, written with or after the code |

Outside the table, the fixes of the reviews came mostly test first: 7 of 8 rows in round 1 of M1, 3 of 4 in round 2 and 3 of 5 in
round 1 of M2 have a red run on the code before the fix.

**Existing tests.** No weakened or skipped test was found in the removed assertions of the two squashes. Three expectations changed
with the spec: the default of `maxInstances` (4 to 10, D8), the list of
causes of a block, and a worker's instance, which the listener refused as unsupported and now makes.

## Findings

| # | Severity | Finding | State |
|---|---|---|---|
| 1 | HIGH | A mutant survived: `check` that runs out of time answers "nothing unsaved" instead of unknown, which would release a pod with its work (FR-018, SC-005). The code was right. `crates/micold-daemon/src/workspaces/unsaved_work.rs` | fixed: `a_check_that_runs_out_of_time_is_unknown_and_never_nothing` |
| 2 | MED | A mutant survived in the tests of `micold-core`: `is_lost` true for a unit that was over. `crates/micold-core/src/coordination/worker_pod.rs` | fixed: asserted in two tests |
| 3 | HIGH | A defect: resuming a held task (#2956) made the unit of a deleted worktree run again, in a kept pod for a moment and without a pod for good (FR-033) | fixed, test first |
| 4 | MED | Sleepy tests: about 20 checks that nothing happened wait a fixed time (up to 25 s) in `worker_pods.rs` and `worker_pods/{away,done,hold,room}.rs`. Two tests of the close do it too. On a slow machine such a check can pass without having looked | open, not filed |

## Mutation results

No `cargo-mutants` in the container. One change at a time, put back after each run.

| Mutant | Caught by |
|---|---|
| `worker_pod.rs`: a fourth attempt | `a_failed_attempt_is_counted_and_the_third_ends_the_start` |
| the clone's bound off by one | `a_clone_under_way_is_waited_for_and_asked_for_when_it_is_not_there` |
| the relink bound off by one | `a_worker_that_stays_away_is_unreachable_once_and_never_lost_for_it` and 2 more |
| the last turn's bound off by one | `a_closed_unit_ends_its_session_after_the_turn_and_only_then_is_checked` |
| the recheck's bound off by one | `a_kept_pod_is_checked_twice_before_it_is_released` |
| a kept pod released while its session is in a turn | the same |
| a release that does not wait for the revocation | `a_release_ends_only_when_the_instance_is_gone_and_revoked` and 2 more |
| a hold that never ends a second attempt | `a_hold_ends_a_next_attempt_without_quiet_time_and_leaves_a_first_one_alone` |
| `is_lost` for a unit that is over | survived, caught since finding 2 |
| `unsaved_work.rs`: no stashes | `each_kind_of_unsaved_work_is_listed` |
| no detached heads | `commits_on_any_branch_a_detached_head_and_a_second_worktree_count` |
| a failed git reads as nothing unsaved | `what_cannot_be_read_is_unknown_and_never_nothing` |
| a timeout reads as nothing unsaved | survived, caught since finding 1 |

## Traceability

The tests for SC-001 to SC-009 are in [cycle-log.md](cycle-log.md), *Success criteria*; W1 to W8 ran green in CI on 4bd490e61.

| Requirement or scenario | Test |
|---|---|
| FR-001, FR-005, FR-007 to FR-009, FR-011 to FR-028, FR-030, FR-032 to FR-035 | named in the doc comments of `worker_pods.rs`, `worker_pods/*.rs`, `worker_pod_store.rs`, `worker_pod.rs` or `crates/micold-e2e/tests/workers/` |
| FR-002 | `a_coordinator_without_a_pod_gets_one_for_its_worker`; W1 |
| FR-003 | `a_worker_gets_a_pod_with_the_worker_limits_and_leaves_nothing`; W1 |
| FR-004 | `a_project_without_a_github_url_starts_no_worker`; W1 for the clone |
| FR-006 | the kind shards without worker pods |
| FR-010 | `a_failed_task_is_announced_only_after_it_was_started_again` |
| FR-029 | `apps/client/tests/i18n/catalog.test.ts` |
| FR-031 | no test: the pages of T046 and T057, read in review |
| US1 to US5, by scenario | the same doc comments, but for US1.4 (W7), US3.2 (W2), US4.4 (`a_clone_that_another_pod_does_not_cure_ends_the_start_at_once`), US4.5 (`a_cancelled_start_leaves_nothing`, `a_start_ends_when_its_coordinator_is_removed`) and US5.5 (W8) |
| US6.1 to US6.4 | `coordinator-workers.spec.ts`, `workerPod.test.tsx`, `a_client_sees_how_far_a_workers_pod_is` |
| US6.5 | `a_workers_daemon_is_not_the_users_to_change` |

## What was not audited

- The smell pass read the removed assertions, the fixed waits, the skips and the tests named here, not each of the test files whole.
- Mutants were set in two files, `worker_pod.rs` and `unsaved_work.rs`. The orchestrator's driver, its store, the listener and the
  client were not sampled again: their seeded faults are in the cycle log.
- Coverage was not measured here.
- The visual pass C was not run.
