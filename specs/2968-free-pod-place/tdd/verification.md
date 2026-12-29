---
feature: 2968-free-pod-place
verdict: FAIL # test order only: most tests came with or after their code
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: a481046a
independent: partly # a fresh context that wrote none of the feature, but it also fixed findings 1 to 7 and 9
behaviors: not counted # the feature has no tdd/test-list.md
high_smells: 0 # open; those of findings 1 to 7 are fixed
criteria_total: 23 # acceptance scenarios: 5 + 7 + 5 of this spec and 6 of #2956 US5
criteria_untested: 0 # 2 of them in two halves, finding 8
mutants: "21 run, 14 caught at once, 6 after an assertion was added, 1 equivalent" # deliberate, sampled; no mutation tool in this image
suite: "--test orchestrator worker_pods, worker_pod_store and board 369 passed, 2 ignored; micold-core coordination 515 passed"
---

# TDD verification: free the pod place of a held or finished worker

**Verdict: FAIL, for test order alone.** The cycle log itself says that the tests of the rules, the board, the driver, the listener and the
provisioner were written with or after their code, and the rubric fails a feature for one of those. Nothing can repair that now. The
behaviour is covered: every acceptance scenario has a test that runs a real orchestrator and real daemons, and the parts that need a
cluster passed on kind. One claim is proved in two halves only, the certificate that expires during a hold (finding 8).

## Test-first evidence

No `test-list.md` was made, so the classes are by group of tasks. Each PR is one squashed commit on main, so git cannot back the log: the
best class is `LIKELY`.

| Group | Class | Evidence |
|---|---|---|
| T002 to T006, T012 to T017, T021 to T026, T030 (M1: store, rules, listener, provisioner, driver) | TEST_AFTER | the log says so; each was seen to fail on a fault made on purpose, but `a_suspended_coordinator_counts_as_before`, which guards unchanged code |
| T029 (M1, client) | TEST_AFTER | no red run is logged |
| T034 (kind row W3) | TEST_AFTER | needs a cluster; first ran in CI |
| T035 to T047 (M2: rules, board, driver) | TEST_AFTER | as M1; `a_starting_worker_keeps_its_slot_without_a_free_place` guards behaviour from before |
| T054 (M2, client) | LIKELY | a red run is logged |
| Fixes of the review rounds and of red CI | LIKELY | a red run is logged for each, apart from the tests that the log names as written after, as guards, or as compiled only (kind row W2) |

Existing tests: assertions went only where the behaviour changed on purpose (spec, *What changes from earlier specifications*): the pod of a
kept, held or parked worker no longer stays. None was made weaker beside that, and none is skipped.

## Findings

| # | Severity | Finding | State |
|---|---|---|---|
| 1 | HIGH | `a_kept_pod_is_discarded_as_it_was_seen_…` failed in 14 of 29 runs here, and once `a_kept_pod_whose_volume_is_gone_…`. M2 gave the whole stand 600 s to read unsaved work, for two tests that hold a read back; a read whose pod went meanwhile then hung longer than any test waits | fixed: only those two tests have the long bound (`Stand::with_slow_reads`). 0 of 19 runs failed; in 5 of them that read ended by the 8 s in use |
| 2 | HIGH | Nothing failed when an open worker that is back still showed what was unsaved before it went | assertion added, mutant 3 caught |
| 3 | HIGH | Nothing failed when "nothing unsaved" of a daemon that is not linked was believed, for an open worker | assertion added, mutant 5 caught |
| 4 | HIGH | The same for a finished worker, whose files are removed on that | assertion added, mutant 6 caught |
| 5 | HIGH | Nothing failed when a user's **Start session** counted as done with its session ended | assertion added, mutant 11 caught |
| 6 | HIGH | Nothing failed when a waiting coordinator had to leave places for come-backs (#2956 US5.7) | assertion added, mutant 13 caught |
| 7 | HIGH | Nothing failed when a paused item whose next column is full asked for a pod, although its work is done | case added, mutant 15 caught |
| 8 | MED | FR-014 asks for one end-to-end test of a hold during which the certificate expires. `held_worker_…` and `start_session_brings_…` move the clock by 40 days, but the links of their stand are Unix sockets without TLS, so no certificate is checked. That a provisioned daemon with an expired one links again over TLS is in `orchestrator_tls/returning.rs` (#3064), without a hold. No test does both, on kind neither | open, in the ledger's follow-ups; the comments of both tests say so now |
| 9 | LOW | `failed_checks_…` and `start_session_without_a_place_…` ask for the other start while the pod still ends, when the place is taken anyway: so mutant 21 passed both | fixed: the other start is asked for until the worker has the place (`Stand::goes_before`). `failed_checks_…` fails with mutant 21 now; in the other test the board's reserve refuses that start too |

## Deliberate mutants

Each was made alone and taken back. 1 to 20 ran against the unit tests of the core (`coordination`, `worker_place`, `worker_pod`, `places`,
`board`, `worker_resize`); those that survived ran again after the assertions were added.

| # | Mutant | Rule | Caught |
|---|---|---|---|
| 1 | **Start session** keeps the failed attempts | FR-009 | yes |
| 2 | work that was never read counts as nothing unsaved | FR-011 | yes |
| 3 | what was read before the pod went stays on an open worker | FR-012 | **no**, then yes (finding 2) |
| 4 | a hold leaves a user's wish | FR-004 | yes |
| 5 | "nothing" of an unlinked open worker is believed | FR-004 | **no**, then yes (finding 3) |
| 6 | "nothing" of an unlinked finished worker is believed | FR-002 | **no**, then yes (finding 4) |
| 7 | an unknown read replaces a known one | FR-002 | yes |
| 8 | a fourth attempt | FR-009 | yes |
| 9 | a turn does not renew the ten minutes | FR-010 | yes |
| 10 | a resize goes on after the pod went | spec, *Concurrency* | yes |
| 11 | a come-back by hand is over with an ended session | FR-009 | **no**, then yes (finding 5) |
| 12 | the board brings back with the old attempts | FR-009 | yes |
| 13 | a coordinator leaves places for come-backs | FR-007 | **no**, then yes (finding 6) |
| 14 | the board's own come-backs count as reserved | FR-007 | yes |
| 15 | an item whose work is done asks for a pod | FR-016 | **no**, then yes (finding 7) |
| 16 | a BLOCKED item gives its slot up | plan, *Slot without a pod* | yes |
| 17 | the slot stays after the third failure | FR-009 | yes |
| 18 | a return asks for no place | FR-007 | yes |
| 19 | the ask for a pod alone is no return | none | no: equivalent, the flag only sets the bound of a column and this ask names none |
| 20 | a paused item asks for no place | FR-004 | yes |
| 21 | a new start leaves no place for come-backs, against the end-to-end tests | FR-007 | yes: `resume_without_a_place_…`, and `failed_checks_…` since finding 9 |

## Traceability

`orch` is `crates/micold-orchestrator/tests/orchestrator/worker_pods`, end to end: a real orchestrator and a real daemon for each pod, with the
cluster and GitHub played. *kind* is `crates/micold-e2e/tests/workers/rows.rs`. `spec.ts` is `apps/client/e2e/coordinator-workers.spec.ts`.

| Scenario | End-to-end test |
|---|---|
| US1.1 | `kept_worker_gives_its_place_and_lists_its_work`; kind W3 |
| US1.2 | `clean_done_worker_is_removed_with_its_volume` |
| US1.3 | `unreadable_work_is_retried_then_put_away_as_unknown`, `a_received_repository_that_is_gone_is_unknown_work` |
| US1.4 | `repository_added_later_is_not_unsaved_work` |
| US1.5 | `workers_kept_before_the_upgrade_give_their_pods_back` |
| US2.1, #2956 US5.1, 5.2 | `held_worker_gives_its_place_and_resumes_on_its_files`; expiry: finding 8 |
| US2.2 | `unreachable_held_worker_is_put_away_after_the_bound` |
| US2.3 | `paused_task_gives_its_place_and_returns_with_its_conversation` |
| US2.4, US2.5 | `failed_checks_bring_it_back_before_a_new_start` |
| US2.6 | `green_checks_take_a_review_slot_without_a_pod` (a conflict); requested changes in the core only: `an_item_without_a_pod_gets_slot_and_place_together`; kind W2: the pod goes in **Review and ship** and the claim stays |
| US2.7 | `unanswered_question_keeps_the_pod` |
| US3.1, US3.3 | `start_session_brings_the_pod_back_on_the_files`; expiry: finding 8 |
| US3.2 | `start_session_without_a_place_waits_for_room`, `the_first_task_goes_before_a_come_back`; kind W3 |
| US3.4 | `left_unsaved_is_put_away_again_after_ten_idle_minutes` |
| US3.5 | `discard_needs_no_pod`; kind W3 |
| #2956 US5.3, 5.7 | `resume_without_a_place_waits_and_spends_no_attempt` |
| #2956 US5.5, 5.6 | `closed_on_hold_keeps_and_reports_the_work`, `a_task_that_ended_on_hold_has_its_session_started_again`, `a_held_worker_goes_with_its_coordinator_after_its_loss_is_shown` (coordinator removed), `a_held_worker_of_a_deleted_worktree_stays_stopped_after_the_resume` (worktree deleted) |
| FR-009 | `failed_come_back_keeps_the_files`, `third_failed_come_back_holds_neither_slot_nor_place`, `a_come_back_without_room_spends_no_attempt` |
| FR-012, FR-013 | `workerPod.test.tsx`, `workerList.test.tsx`, `board.test.tsx`; `spec.ts` in three browsers |

On main at 6542bfd09, the merge of M2, CI ran all shards of kind and the web client in Chromium, Firefox and WebKit: green, but shard
`local-d` of the production path, which was cancelled after 25 minutes, as on main before (ledger, follow-ups).

## What was not audited

- On kind only a finished worker comes back (W3). A hold, a pause and failed checks were never run on a cluster: there the pod is seen to
  go while a task waits for its review (W2), not to come back.
- Mutants were a sample in `worker_place.rs`, `places.rs` and `board/room.rs`; none in the driver, the listener or the client.
- PostgreSQL was not run here, nor any browser. No coverage run, no load or performance check.
