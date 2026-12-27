# Red and green runs, M1

This log was written after the work, from the gates of [the ledger](../autopilot.yml), the commits and the runs of the review
fixes. It holds only what was seen. Where a test was not seen failing before its code, it says so.

Test-first was not followed as written for most of M1: code and tests were made together and committed together. What the
ledger calls *red* there is mostly a **seeded fault**: the finished code was broken on purpose and the test failed. That shows
that the test can fail, not that it came first.

## The milestone's tasks

| Tests | What was seen red | Kind | Green |
|---|---|---|---|
| T001 | nothing recorded for its own test; 5 other migration tests failed until migration 0030 (#2880) was there | no red run | the new test and the chain test pass on SQLite and PostgreSQL |
| T002 | nothing recorded | no red run | `played_listener` 1 passes |
| T003, T004 | 4 tests | seeded faults | 17 pass |
| T005 | 4 tests | seeded faults | 5 pass |
| T006, T007 | 2 and 1 tests | seeded faults | 39, 18 and 34 pass |
| T008 | nothing recorded; helm was not in the container | no red run | `daemon_instance_crd` 9 pass |
| T010, T011 | 1, 5 and 1 tests: no board lock, no forced commit, no state in the condition | seeded faults | 9 pass |
| T013 | 1 test | seeded fault | 29, 152 and 9 pass |
| T015, T016, T018 to T020 | two defects on the way: a session of a cut-off start was counted as a failed attempt, and a start hung when its daemon linked before it was resumed | failures while the code was written | 9 of `worker_pods` pass |
| T015, US1.5 | **no test until review round 1 (B-F1), though the task was ticked.** The test that was added then passed at its first complete run: what it covers was built already. Its earlier failure was an argument of its own (`body` for `text`) | no red run | see *Review round 1* |
| T017, T021 to T024 | 1 test, with the placements of a revoked daemon left in place | seeded fault | 16 and 2 pass |
| T026 to T028 | 1 test, with the saved refs left out | seeded fault | 8, 93 and 1 pass |
| T029 to T032, T034 | 1 test, with the seen pull request heads left out | seeded fault | 26 pass |
| T033, T035, T036, T041, T042 | 3 tests, with the judgement of a loss switched off | seeded fault | 592 pass with the related filters |
| T038 | 2 tests, with every place granted | seeded fault | 37, 19 and 3 pass |
| T039, T040 | 1 test, with the quiet time ignored | seeded fault | 120 pass |
| T044, T045 | 3 tests: the list in the dialog had no translator | a failure while the code was written | 2539 pass |
| T043 | one defect: a button's name lacked its visible text (axe) | **not test-first**, see below | 6 pass in Chromium |
| T014, T025, T037 (kind) | each row's twin failed on its seeded fault, as the ledger says of the suite; no row was run on kind here | not run against a cluster | CI |
| T046 | `no_repository_url` had no row in the table of refusals | a check while the page was written | the links resolve |

T009 and T012 have no test of their own: a CI step, and a refactoring under the existing suites.

**T043** asks for tests that are written and seen failing before T044 and T045. They were not: the client's code was committed
first (30cd213a0, 06:13) and the browser tests after it (d80067c79, 06:18). No run of them without the client's code is
recorded.

## Review round 1

These tests were written before the fix, and run on the code as it was reviewed.

| Finding | Test | Seen red | Green |
|---|---|---|---|
| A-F1 | `work_in_a_repository_without_a_remote_keeps_a_worker_daemon_without_a_worker` | the pod with the untracked file was deleted | yes |
| A-F1, A-F7 | `a_worker_daemon_that_lists_nothing_is_kept` | the daemon was deleted | yes |
| A-F2 | `room_announced_before_the_daemon_links_is_typed_when_it_does` | nothing was typed within 20 s. The first form of the test looked in the wrong folder and was red for that too; the final form was run again with the fix taken out, and failed | yes |
| A-F3 | `a_cluster_that_does_not_answer_holds_up_no_start` | the call was not answered within 9 s | yes |
| A-F4 | `the_worker_of_a_deleted_worktree_is_not_revived_by_its_session` | the worker was revived 3 times. The first form passed without the fix and was replaced | yes |
| A-F5 | `a_link_after_a_listener_not_running_failure_is_the_next_starts` | run again in round 2 with the change of `begin_start` taken out: `assertion left == right failed: ListenerNotRunning, left: false, right: true` (`provisioning_supervisor.rs:294`). The run of round 1 left no record | yes |
| A-F6 | `a_claim_that_could_not_be_undone_is_undone_later` | the call answered `internal`, and nothing tried again | yes |
| B-F1 | `a_worker_in_its_own_pod_pushes_asks_and_reports_with_its_own_projects_access_only` | not red: it covers what was built | yes |

Not tested alone: the parked pointers of `coordinator_calls.rs` (A-F2), which take the same way as those of the look; an orphan
whose sessions cannot be told while it lists a project (A-F7); the refusal when a start waits too long for another's place (A-F3).

## Review round 2

| Finding | Test | Seen red | Green |
|---|---|---|---|
| undo beside an old row | `a_restart_without_a_place_goes_back_while_the_old_pod_is_still_there` | the task stayed in `plan` | yes |
| bounds of a start | `a_start_that_waited_for_another_still_has_time_to_read_the_places` | the second start was refused `no_capacity`, "could not be read" | yes |
| bounds of a start | `the_waits_of_a_start_end_within_its_bound` (unit) | not red: written with the type it tests | yes |
| `passes` carries on without an answer | `a_turn_that_does_not_end_is_stopped_after_ten_minutes` | on the reviewed code in a run of all of `worker_pods`: the pod was `Kept`, not `Checking` | yes |

Not tested alone: a whole call whose template, GitHub, place and cluster are all slow.

## Red CI, first run on kind (run 51555160601)

| Row | Red | Cause | Changed |
|---|---|---|---|
| listener A5, W1 | the worker's pod had no CPU limit | the pod: the shared builder only requests the processor, and FR-003 wants the template's limit | the listener sets it for a worker; `a_worker_gets_a_pod_with_the_worker_limits_and_leaves_nothing` asserts it |
| W2 | git asked for a user name for github.com | the row: `kubectl exec` has none of the session's environment | the row rewrites `https://github.com/` |
| W3 | `close_unit` answered `not_found` | the tool: it took the `unit` of `start_task` only while the worker was starting | it takes it later too; `a_closed_worker_with_nothing_unsaved_gives_its_pod_back` closes that way |
| W4 | the third start found all places taken | the driver: a daemon that never enrolled could not be revoked, so the row of a start without room stayed `releasing` with its place. Read from the code and the times of the calls: the logs of the run were not reachable | `a_daemon_that_never_enrolled_has_nothing_to_revoke` |

The new assertions were not run on the code before the change; W1 to W4 and A5 on kind were the red run.

Second run (51576310183): A5, W1, W3 and W4 passed. W2 was red at its last start: it took the announcement made when the tasks
were queued for the one after the release, and started before the place was free. The row now acknowledges the first one, which
is also what lets the second be sent (research.md R7).

# Red and green runs, M2

As in M1, *seeded fault* means that the finished code was broken on purpose and the test failed: it shows that the test can fail,
not that it came first. The tasks T050 to T055 ask for failing tests first. The tests of T050 and T051 in `micold-core` were written
with the transitions and seen red with those switched off; those of T052 were written after the driver (T053 to T055). Only the
client's tests (T056) were written and seen red before the code.

| Tests | What was seen red | Kind | Green |
|---|---|---|---|
| T050 | 9 of 26 `worker_pod` tests, with the new transitions off | seeded fault | 26 pass |
| T051 | `a_worker_is_made_again_on_its_claim_and_never_on_an_empty_one` with the rule off: `Ready`, expected `Failed (IdentityMissing)` | seeded fault | 35 of `listener_reconcile` pass |
| T052 to T055, fault A: the exit watch does not keep absent workers, a loss's mark is not kept, the briefing names no running unit | 4 of 7: the briefing, the crash, the gone volume, the pod held back | seeded fault | 8 of `worker_pods::away` pass |
| the same, fault B: the board tells the marks too, the first look after a restart is like any other | 3 of 7: the discard, the gone volume, the crash | seeded fault | as above |
| the same, fault C: a loss is not told when the rows end, an emptied volume is not looked for | 4 of 7: the silent release, the discard, the gone volume, the crash | seeded fault | as above |
| the same, fault D: `onUnlinked: replace` applied to workers | 3 of 7: the pod held back, the discard, the crash | seeded fault | as above |
| the same, fault E: a worker whose daemon is not linked is lost | `a_restarted_pod_goes_on_with_its_files_and_its_conversation` | seeded fault | as above |
| the same, fault F: a session that is not back with its pod is its end at once | **no test at first**: all 7 passed. `a_session_that_does_not_come_back_with_its_pod_ends_after_a_minute` was added for it and is red with the fault | seeded fault | as above |
| T056 | 3 tests of `workerPod` and `board` | before the code | 2585 of the client pass; 7 of `coordinator-workers` in Chromium |
| T048, T049 (kind) | the twins of each row, with the faults `scripts/ci/ci-kind-checks.txt` names: W5 E and F, W6 the rule off and C, W7 the coordinator's limits used for a worker (`listener_reconcile`), W8 A and D | seeded fault; no row was run on kind here | CI |

The fault that tasks.md names for W5, the claim deleted with the pod, has no twin that can fail: the played listener has no pod
without a claim. The row on kind would show it, since it reads a file in no commit. The fault that tasks.md names for W8,
`onUnlinked: replace` applied to workers, has a twin and no row that can fail: `relinkSeconds` of the kind release is 900, and no
worker is away that long there. That fault, and unreachable and back as a whole, are covered by `worker_pods/away.rs` only.

## Review round 1 and T059

| Tests | What was seen red | Kind | Green |
|---|---|---|---|
| T059 `the_unit_of_every_item_that_is_done_is_closed`, `worker_pods/done.rs` (3) | the unit stayed `running`; the pod was still there after 20 s | before the code | yes |
| A F1 `a_worker_that_is_back_is_told_of_the_answer_it_waits_for` | nothing was typed in 20 s | before the code | yes |
| A F2 `a_worker_that_was_away_before_or_after_the_sessions_were_listed_is_left_alone` (unit) | the rows read before the list left out | seeded fault | yes |
| A F3 `a_workers_claim_that_is_gone_or_going_fails_the_instance_for_good` | no second `DeleteWorkload` | before the code | yes |
| A F4 `a_release_after_a_loss_says_that_the_work_is_lost` (unit) | not red: written with the function it tests | — | yes |
| A F5 `a_worker_back_without_its_session_is_told_so` | the message said that its conversation goes on | before the code | yes |

The twin of the end of W2 is `worker_pods/done.rs`: the played stand has no GitHub, so its test writes what the poller would have
read. The row on kind reads it from the fake GitHub. It uses the pod that W2 has at its end, about 90 s more and no pod more.

## Success criteria (T058)

| Criterion | Test |
|---|---|
| SC-001 | W1: both workers run within 180 s |
| SC-002 | W1: one session on each worker's daemon and on the coordinator's |
| SC-003 | W7, by a stand-in: `list_sessions` and `read_session_output` of the second worker are answered within 30 s. No message is sent, since the CLI is signed out on kind and answers none |
| SC-004 | W2 (close), W3 (discard), W4 (failed start), W6 (loss), each within 60 s; the removal of a coordinator after every row, with a bound of 120 s that includes the coordinator's own pod, and `worker_pods.rs` on its workers alone |
| SC-005 | `worker_pods.rs` and the daemon's `unsaved_work` tests; W2, W3 |
| SC-006 | W4 |
| SC-007 | W2: 240 s; the limit of places in `worker_pod_store.rs` and W1 |
| SC-008 | W5: 240 s; held back: `a_pod_that_is_held_back_is_unreachable_once_and_back_once` (the clock leaps over 17 minutes); both deleted: W6, 300 s and exactly one message |
| SC-009 | the shards without worker pods, in CI |

# Red and green runs, close

| Tests | What was seen red | Kind | Green |
|---|---|---|---|
| FR-033 `a_held_worker_of_a_deleted_worktree_stays_stopped_after_the_resume` | the stopped unit ran again once (`left: 1, right: 0`). A first form looked at the unit's state only and passed, since the pod's driver stops the unit again; the final form counts in the store | before the code | yes |
| FR-033 `a_held_worker_whose_pod_was_deleted_stays_stopped_after_the_resume` | the unit was `Running`, expected `Stopped` | before the code | yes |
| `is_lost` in two tests of `worker_pod` | the mutant of `verification.md` finding 2 | seeded fault | yes |
| `a_check_that_runs_out_of_time_is_unknown_and_never_nothing` | the mutant of `verification.md` finding 1 | seeded fault | yes |

The kind rows W1 to W8 and the shards without worker pods ran green in CI on the head of #2975 (4bd490e61).
