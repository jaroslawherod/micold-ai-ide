# Cycle log: free pod place (#2968)

Append only. Newest last.

## M1: not test-first

The tests of the core rules, the driver, the listener and the provisioner were written with or after the code, so there is no
red run from before it. Each was run afterwards with a fault in the production code it is about, which was then taken back.

Commands: `scripts/dev/build-lock.sh cargo test -p micold-core --lib --test main` and
`cargo test -p micold-orchestrator --lib --test orchestrator --test listener_reconcile --test crd_provisioner`, with the names below.

### Core rules (`micold-core`)

| Fault | Failed |
|---|---|
| `kept_from` keeps no place | `places::a_waiting_come_back_goes_before_a_start_and_after_a_first_task_and_a_coordinator`, `places::of_two_started_sessions_the_longer_waiting_goes_and_none_waits_for_the_board` |
| a suspended worker without a pod counts | `daemon_instance::spec` `a_suspended_instance_counts_unless_it_says_that_no_pod_is_left`, `reconcile` `a_suspended_worker_says_whether_a_pod_is_left` |
| `Failed -> Stopping` is refused | `provisioning::state` `exactly_the_listed_transitions_are_allowed` |
| `put_away` does nothing | `worker_place::a_kept_worker_is_read_once_more_and_gives_its_pod_back`, `a_kept_worker_whose_daemon_is_away_or_silent_goes_after_a_minute_with_what_was_read_last`, `a_started_session_keeps_its_pod_for_ten_idle_minutes` |
| a pod that may be left counts as away | `a_pod_is_away_only_once_none_of_it_is_left` |
| a gone instance is not lost | `a_worker_without_a_pod_is_never_unreachable_but_lost_with_its_instance` |
| a wish takes no place | `a_wanted_worker_takes_its_place_and_is_back_once_its_session_runs` |
| a failed attempt is not counted | `three_failed_come_backs_give_up_and_keep_the_files`, `a_come_back_that_hangs_is_a_failed_attempt_and_is_stopped_first`, `a_come_back_in_an_unsupported_version_is_stopped_and_counted` |
| no room is counted | `what_is_not_a_failed_attempt_of_a_come_back_is_not_counted` |
| no bound for a daemon that does not link | `a_come_back_that_hangs_is_a_failed_attempt_and_is_stopped_first` |
| an ended unit goes on with its come-back | `a_unit_that_ends_or_a_wish_that_goes_during_the_come_back_gives_the_pod_back` |
| what was read last is not asked for | `a_close_without_a_pod_goes_by_what_was_read_last` |
| a live session is not one started by hand | `a_kept_worker_with_a_live_session_counts_as_started_by_hand` |
| unread work is not asked for again | `work_that_cannot_be_read_is_asked_for_again_for_a_minute` |
| a session that cannot be told waits for ever | `a_session_that_cannot_be_told_is_ended_and_checked_after_ten_minutes` |
| `received` is not stored | `what_a_worker_received_is_stored_with_its_clone` |
| a discarded row is ruled by its pod | `a_discard_wins_wherever_the_pod_is` |

### Listener and provisioner (`micold-orchestrator`)

| Fault | Failed |
|---|---|
| a suspended worker without a pod counts | `listener_reconcile::a_suspended_worker_counts_until_its_pod_is_gone` (`!status.counts()`) |
| a terminating pod is not "left" | the same (`Some(false)` for `Some(true)`) |
| a come-back at the limit is not held | the same (`Ready` for `Pending`, `TemplateFull`) |
| a changed instance reads no confirmed values | `listener_reconcile::a_worker_comes_back_with_the_size_in_force` |
| a give-up always deletes | `crd_provisioner::a_given_up_worker_keeps_its_volume_unless_it_never_enrolled` |
| a status without a generation is up to date | `executor::a_deployment_that_was_not_looked_at_may_still_make_a_pod` |

`listener_reconcile::a_suspended_coordinator_counts_as_before` guards what did not change; no fault was run for it.

### Store and driver (`micold-orchestrator --test orchestrator`)

| Fault | Failed |
|---|---|
| a write does not compare `active_at` | `worker_pod_store::a_write_over_another_place_or_wish_takes_everything_back` |
| a row without a pod is a claim | `worker_pod_store::a_worker_without_a_pod_frees_its_place_and_takes_it_again_in_its_turn` |
| `received` of an old row is not filled | `worker_pod_store::what_a_worker_of_before_received_is_filled_in_once` |
| a pod that is away frees no node | `worker_pods::done::a_pod_given_back_ends_the_quiet_time` |
| `Failed -> Stopping` is refused | `failed_come_back_keeps_the_files`, `a_come_back_without_room_spends_no_attempt` |
| the first task's place is not kept | `the_first_task_goes_before_a_come_back` |
| what was read last is not asked for | `a_unit_that_ends_without_a_pod_removes_a_clean_volume` |
| an unknown `received` is an empty one | `a_received_repository_that_is_gone_is_unknown_work` |
| the project's repositories are asked for, not `received` | `repository_added_later_is_not_unsaved_work` |
| a revoked daemon is not told apart | `a_worker_whose_daemon_was_revoked_says_so_and_is_discarded` (`not_online` for `revoked`) |
| an unsupported version is a failed start | `a_come_back_in_an_unsupported_version_ends_and_frees_its_place` |
| `put_away` does nothing | 17 of the 18 new tests of `worker_pods::done` (not `repository_added_later_*`), among them `kept_worker_gives_its_place_and_lists_its_work`, `clean_done_worker_is_removed_with_its_volume`, `unreadable_work_is_retried_then_put_away_as_unknown`, `workers_kept_before_the_upgrade_give_their_pods_back`, `start_session_brings_the_pod_back_on_the_files`, `start_session_without_a_place_waits_for_room`, `left_unsaved_is_put_away_again_after_ten_idle_minutes`, `discard_needs_no_pod`, `a_task_that_ended_on_hold_has_its_session_started_again` |

## M1, review round 1

New tests `a_come_back_in_an_unsupported_version_*`, `a_worker_whose_daemon_was_revoked_*`, `a_worker_comes_back_with_the_size_in_force`,
`a_deployment_that_was_not_looked_at_*` and the second half of `a_write_over_another_place_or_wish_*`: red with the faults above, which for
A1 to A3 of the review put the code before the fix back.

### A first task overtaken by a come-back

Found by `worker_pods::done::the_first_task_goes_before_a_come_back`, which failed now and then: the come-back took the place that the first
task waited for (FR-007). Two windows:

- red: 1 of 8 runs alone, and 1 of 16 runs four at a time (`its first task runs: nothing within 20s`, the kept worker `Present`)
- a look at the hosts that began before the task was marked took the cluster out of the board again: with `with_cluster`, 2 of 84 runs failed
- a first task that was just started had its phase and no pod's row yet: with the check in `take_place`, 0 of 160 runs failed
- new: `worker_pod_store::a_look_without_the_cluster_does_not_hide_the_first_task`, and the first task in
  `worker_pod_store::a_worker_without_a_pod_frees_its_place_and_takes_it_again_in_its_turn`, written with the fix. Red with the
  look asked once (`Some(1)` for `Some(2)`) and with the check in `take_place` taken out (`Done` for `Waits`)

### An answer of "nothing unsaved" thrown away

Found by three tests of `worker_pods` that ran out of their 20 s when several test processes ran at once. It looked like load and was not:
`main` failed 0 of 24 such runs in 3 to 5 s each, this branch 11 of 24 in 10 to 20 s. A look that began while the daemon was away took its answer
"nothing" for none, and asked again up to 16 times in the same look; here a worker stays in `checking` for the minute, so it is met often.

- red: `worker_place::work_that_cannot_be_read_is_asked_for_again_for_a_minute`, extended before the fix (effects `[Check]` for none)
- green: `checking` waits for the next look; the three tests failed 0 of 30 runs, three processes at a time

Two tests raced with their own clock and were corrected: `a_kept_pod_is_discarded_as_it_was_seen_or_its_session_saves_the_work` leapt before the
first look that saw the daemon away (failed 10 of 33 runs, then 0 of 51), and `the_worker_of_a_deleted_worktree_is_not_revived_by_its_session`
used a daemon that was still silent after a leap (3 of 30, then 0 of 30).

## M1, the red CI run of d12326cf7

Five tests of `worker_pods` failed in "build + test (ubuntu-latest)". Many copies side by side reproduced four of them.

- Product, `checking`: a look that began while the daemon was away (after a restart of the orchestrator) took its answer "left" at once, so
  the session was not ended. It then counted as one that a user had started, and the pod stayed ten idle minutes. Red:
  `a_close_goes_on_after_a_restart_and_a_failed_deletion` stuck in 9 of 40 runs, and `worker_place::work_that_cannot_be_read_is_asked_for_again_for_a_minute`,
  extended. Green: 0 of 48. `worker_pod::a_deleted_worktree_*` said "left" for an offline daemon; it says "unknown" now, as one does since FR-002.
- Product, placements: the catalog of a daemon that just linked was stored after the placements of its removed instance were dropped. Red:
  5 of 48 runs (`nothing_left`, a second daemon still placed). Green: `projects_store::a_removed_provisioned_daemon_places_nothing`.
- Harness: a volume was deleted once, while its daemon still wrote to it, so `data/` was left (`clean_done_worker_*`, 10 of 48 runs, then 0 of 60).
- Tests older than FR-001: the close test and `a_worker_that_is_over_is_read_until_its_pod_is_released` needed the pod of a finished worker
  that is now given back at once; they start its session first.
- `start_session_brings_the_pod_back_on_the_files` read the `argv-record` of the first start, which is on the volume. The record is deleted
  before the come-back now, and 0 of 40 runs came back without `--resume`: no conversation is lost.
- Two more raced with their clock: `left_unsaved_is_put_away_*` (15 of 130 runs) and `workers_kept_before_the_upgrade_*` (1 of 12) leapt
  before the session was seen idle.
- `the_first_task_goes_before_a_come_back` did not fail in about 1900 runs, also with random delays between the steps. Not explained. It
  prints the rows and the messages when it fails now.

### A healthy pod replaced after its clock leapt

Found while the fixes above were checked: `worker_pods::room::a_start_without_room_in_the_cluster_goes_back_*` failed now and then (`the
coordinators are online: nothing within 20s`), 18 of 384 runs here; on `main` the same test failed 4 of 212 runs, at other waits. The
drivers of the coordinators and of the workers read the time before the link. When the clock leapt between the two, the daemon was stored as
unlinked since before the leap, and the next look replaced it.

- traced: in 3 of 3 failed runs the look had `now` from before the leap and `linked` false from after it. Two earlier guesses (a silent
  daemon that is asked no more, an old `unlinked_since`) were tried and did not stop the failures
- red: `coordinator_pods::an_unlinked_daemon_is_unlinked_since_its_link_was_seen` (`Some(200)` for `Some(3800)`)
- green: both drivers date a look by its link; 0 of 236 runs failed. The same line in `worker_pods.rs` has no test of its own
- it may also be what `the_first_task_goes_before_a_come_back` met in CI; that is not shown

## M1, the red CI run of 22f648347

`the_first_task_goes_before_a_come_back` failed a second time, and printed its rows: the worker that comes back has the place
(`kept`, `present`, by hand, no failed attempt), the first task has no row and nothing was told of a failed start. A product fault
against FR-007, not a slow test.

- Cause: `SqlQueueStore::with_cluster` puts the cluster just read into the shared look and asks whom the place is kept for. The tick of
  the capacity watch could store its own look meanwhile, with a cluster read while the closed worker's instance was still there. All
  places were then taken, by nothing on the board, so the first task kept none, and the come-back took the place that its own, newer
  read showed free. The board was asked again only when that look had no cluster at all
- red: `board::a_look_from_before_a_pod_went_does_not_hide_the_first_task` (`None` for `Some("First")`)
- green: the board is asked again unless the look still has the caller's cluster; the start of any worker in a pod uses the same answer
- the race itself, with temporary delays of 400 ms before the tick stores its look and 60 ms before the board is asked: 5 of 204 runs
  failed with the rows of CI without the fix, 0 of 204 with it
- so the leap of the clock (above) was not what this test met

## M2: held, paused and waiting workers

Test-first for the client only. The tests of the rules, the board and the driver were written with or after the code; each was then run with a
fault in the production code it is about (`none` passes all).

Commands: `cargo test -p micold-core --lib --test main -- worker_place board` and `cargo test -p micold-orchestrator --test orchestrator --
worker_pods::hold worker_pods::merged a_merge_on_github`.

| Fault | Failed |
|---|---|
| a held worker keeps its pod | core: `a_held_and_a_parked_worker_give_their_pod_back_once_no_turn_runs`, `a_worker_without_work_that_is_away_goes_after_the_bound`; end to end: `held_worker_gives_its_place_and_resumes_on_its_files`, `closed_on_hold_keeps_and_reports_the_work`, `held_and_parked_workers_of_before_give_their_pods_back`, `resume_without_a_place_waits_and_spends_no_attempt`, `two_orders_in_quick_succession_never_give_two_pods`, `unreachable_held_worker_is_put_away_after_the_bound`, `third_failed_come_back_holds_neither_slot_nor_place` |
| a parked worker keeps its pod | core: the same two; end to end: `a_merge_on_github_removes_the_files_of_a_worker_without_a_pod`, `failed_checks_bring_it_back_before_a_new_start`, `green_checks_take_a_review_slot_without_a_pod`, `paused_task_gives_its_place_and_returns_with_its_conversation`, `held_and_parked_workers_of_before_give_their_pods_back` |
| a session started by hand has no ten idle minutes | core: `a_parked_workers_session_started_by_hand_keeps_its_pod_for_ten_idle_minutes`; end to end: `start_session_on_a_parked_task_runs_then_goes_idle` |
| the board stops the session started by hand | `start_session_on_a_parked_task_runs_then_goes_idle` |
| the coordinator is not told that a worker was put away | core: `a_worker_without_work_that_is_away_goes_after_the_bound`; end to end: `unreachable_held_worker_is_put_away_after_the_bound` |
| the third failure does not mark the unit | `third_failed_come_back_holds_neither_slot_nor_place` |
| the board does not know that a pod is gone | eight end-to-end tests, `resume_without_a_place_waits_and_spends_no_attempt` and `paused_task_gives_its_place_and_returns_with_its_conversation` among them |
| the wish for a place is not stored | `resume_without_a_place_waits_and_spends_no_attempt`, `failed_checks_bring_it_back_before_a_new_start`, `green_checks_take_a_review_slot_without_a_pod`, `paused_task_gives_its_place_and_returns_with_its_conversation` |
| a worker that waits for an answer counts as parked | `unanswered_question_keeps_the_pod` |
| a slot without a pod is kept | core only: `board::room::tests::a_slot_without_a_pod_is_given_up` |
| one that starts needs a place | `board::the_places_for_pods_are_counted_from_the_rows_of_the_transaction` (its line was added after no test failed with this fault) |

`a_starting_worker_keeps_its_slot_without_a_free_place` guards behaviour from before and fails with none of these faults.

### A pod brought back and given back without end

Found by `third_failed_come_back_holds_neither_slot_nor_place` (`it does not go on`, 90 s): the row went from `resuming` to `present` and back at
every look. The board asked for the room of the daemon that had just come back, which had not reported yet, took the silence for "no room", and
gave slot and place up again.

- red: that test and `held_worker_gives_its_place_and_resumes_on_its_files`, also later with the question put back in on purpose
- green: a worker with a pod of its own is resumed without that question (`bring_back` in `board_sessions.rs`)

### Client

- red: `shows the worker of an open task without a pod in the user's group, ...` and `leaves a task its own text on the board while its worker
  rests, ...` in `workerPod.test.tsx`: 2 failed, 67 passed
- green: 693 tests of coordination and i18n

### An answer to a worker without a pod (merge of #3126)

- fault: the board does not ask for the pod (`pod_for_answer` returns at once): `an_answer_brings_a_parked_worker_back_for_its_turn` fails
- green with it

## Review round 1 (2026-12-29): fixes

Red first: both tests of A F1, both of A F2, and `workerList.test.tsx` and `board.test.tsx` of A F3 and F5. Written after the fix and red with the
old code put back: `derive.test.ts` and the caption in `workerPod.test.tsx`. Guards that passed at once: those of B F4 and B F5. Compiled only: kind
row W2.

### Client: a worker without a pod is not "waiting on you" (review A F3), and what a BLOCKED task says (A F5)

- red: `desk/workerList.test.tsx` `shows a worker of an open task without a pod by what it does, ...` (it said "waiting on you") and
  `board.test.tsx` `shows who put a task on hold and why it waits, ...` (it said "Resumed: ..." of a task that nobody resumed): 2 failed, 55 passed
- red with the old code put back: `desk/derive.test.ts` `counts a worker of an open task without a pod by what it does`, and the caption of a held
  worker in `workerPod.test.tsx` (UI review F1): 3 failed, 209 passed with the one above
- green: 711 tests of coordination and i18n

### A worker that gets work while its unsaved work is read (review A F1)

The read is held back by a FIFO in the place of `info/exclude`, which `git status` opens.

- red: `a_worker_resumed_while_its_work_is_read_keeps_its_pod` (hold, resume) and `checks_that_fail_while_its_work_is_read_keep_its_pod`
  (parked in CI, failed checks): both `left: Suspending, right: Present`
- green: what the task asks for and what the session does are read again after the check, and the transaction that starts the giving back is refused
  when the task is not on hold and asks for a session, or its unit is not parked (`rests_in`)
- `checks_that_fail_while_its_pod_goes_bring_it_back_after_that` (review B F4) passed at once: it guards what was there

### A held worker with a second idle session (review A F2)

- red: core `a_session_left_idle_beside_that_of_a_held_worker_is_ended_first` (no effect instead of `EndSession`), end to end
  `a_held_worker_with_a_second_idle_session_gives_its_pod_back` (`its pod is given back: nothing within 20s`)
- green: an idle session of a held worker is ended

### Requested changes (review B F5)

`an_item_without_a_pod_gets_slot_and_place_together` has the return for requested changes beside that for a conflict; it passed at once.

### Kind row W2 (review A F4)

The assertion that the pod stays in REVIEW/SHIP was wrong since M2. Compiled only: no cluster here, CI's full set runs it.

## Review round 2 (2026-12-29): fixes

### A returned worker whose new report is not read yet (review A F1)

- red: `a_returned_worker_whose_report_is_not_read_yet_gives_its_pod_back` (`its pod is given back: nothing within 20s`)
- green: `rests_in` judges the report as the driver's look does (`wants_session_as_read` in `board_store.rs`, which `wants_session_in` uses too)

### A session that is ended after its task was resumed (review A F2)

- red: core `a_session_of_a_worker_that_was_resumed_meanwhile_is_not_ended`, with a rule that always says yes, which is what the driver did
- green: task and sessions are read again before `EndSession` of a held worker (`still_quiet_on_hold`). The window between the look and the order
  has no end-to-end test: nothing in the stand can hold it open

### Tests that raced the bound of the read (review B F1)

The bound of 7 and 8 seconds ran while the test waited, and a test that was late found no read any more. `SlowRead` now waits until the read is
under way (`git status` stops at two files, one after the other), and in the stand nothing gives up on a read (`UNSAVED_WAIT`). `github_says` now
also ends the runtime's own reads of the pull request: every 20 seconds of real time they wrote over what the test says, and in a slow full run
`failed_checks_bring_it_back_before_a_new_start` and `green_checks_take_a_review_slot_without_a_pod` failed with it (`its pod is back: nothing
within 20s`).

- red with a bound of 100 ms put back: both `..._is_read_...` tests (`what is unsaved is read: nothing within 20s`)
- red with the code of before round 1 (nothing read again, `rests_in` always yes): both (`left: Suspending, right: Present`)
- a first form of the helper let the read go on when it looked whether it had begun; `checks_that_fail_while_its_work_is_read_keep_its_pod` failed
  with it in 9 of 10 runs, also in a full run, and was right: the pod had gone before the checks failed
- green: the full `worker_pods::` run twice in a row, 256 passed each

### A held worker is not "working" (review B F4)

- red: `workerList.test.tsx` `shows a held worker without a pod as on hold, ...`, `workerPod.test.tsx` `shows the worker of an open task without a pod
  in the user's group, ...` and `derive.test.ts` `counts a worker of an open task without a pod by what it does`: 3 failed, 35 passed
- green: 38 passed

## Close (2026-12-29): tests only

- A read of unsaved work whose pod goes ends by its bound alone, and the stand gave every test 600 s since review round 2 of M2. Red:
  `a_kept_pod_is_discarded_as_it_was_seen_or_its_session_saves_the_work` in 14 of 29 runs (`a server message arrives: nothing within 20s`, at the
  first **Discard**), `a_kept_pod_whose_volume_is_gone_is_released_in_silence` once. Green: the bounds in use, but for the two tests that
  hold a read back; 0 of 19 runs failed, and 5 of them took the 8 s longer.
- `failed_checks_bring_it_back_before_a_new_start` passed when a new start left no place to a come-back; it asks for that start until the worker
  has its place now, and fails then (`Ok(... "starting")` for `Err("no_capacity")`), 2 of 2 runs.
- Six assertions in `worker_place.rs`, `places.rs` and `board/room/tests.rs` for faults that no test met: `verification.md`, findings 2 to 7.
