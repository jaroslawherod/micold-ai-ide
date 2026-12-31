# M1: red before green (review B, B-F2)

The tests were written before this record, so the red was shown afterwards: one fault seeded per behaviour, the
targeted tests run, the first failing line recorded, the fault removed. `orch` is
`crates/micold-orchestrator/tests/orchestrator/worker_pods/last_size.rs`.

| Tasks | Seeded fault | Failing test | First failing line |
|---|---|---|---|
| T001, T003 | the listener ignores `keepLastSize` | `reconcile.rs::a_kept_pod_has_the_last_sizes_and_all_else_of_the_values_in_force` (and 2 more) | `left: (10737418240, 8589934592, 2000, 2000)`, `right: (4294967296, 2147483648, 1000, 1000)` |
| T002, T003 | the listener ignores `keepLastSize` | `listener_reconcile.rs::a_kept_worker_gets_a_pod_of_its_last_size_until_the_flag_is_dropped` | `left: 8589934592`, `right: 2147483648` |
| T002, T003 | the CRD default is `true` | `daemon_instance_crd.rs::keep_last_size_is_a_boolean_that_is_off_unless_set` | `left: Bool(true)`, `right: false` |
| T004, T005 | a dropped field is not a refusal | `kube_adapters.rs::a_keep_last_size_that_an_old_crd_dropped_is_a_refusal` | `panicked at kube_adapters.rs:548: Ok(())` |
| T008, T009 | the store does not read `last_size` back | `orch::a_larger_pod_that_has_room_meanwhile_stays` (and others) | `left: None`, `right: Some(HadRoom)` |
| T010, T011 | the choice is classified as a read | `classify.rs::every_kind_is_classified_and_only_the_session_drivers_write` | `continue_at_last_size`, `left: Read`, `right: Write` |
| T010, T011 | the view always offers the choice | `worker_resize.rs::the_view_offers_the_choice_in_the_wait_and_shows_it_until_it_is_back` | `left: (None, true)`, `right: (None, false)` |
| T010, T011 | the real client sends another unit | jest `sends the choice of the last size and passes on each refusal (#3079)` | `- Expected - 1`, `+ Received + 1` |
| T010, T011 | the mock lets a viewer choose | jest `lets a waiting worker go on at its last size, and refuses otherwise (#3079)` | `Received promise resolved instead of rejected` |
| T013, T014 | a second choice is not found | `orch::a_second_users_choice_leaves_the_first_ones` | `left: String("error")`, `right: "ok"` |
| T013, T014 | a value that asks for no more is accepted | `orch::a_value_in_force_that_asks_for_no_more_is_refused` | `left: Null`, `right: "not_waiting_for_room"` |
| T015, T016 | the orchestrator never sets the flag | `orch::the_choice_brings_the_worker_back_once_and_says_so` (and 7 more) | `the instance is as the row says: nothing within 20s` |
| T015, T016 | a worker that is back is not told | `orch::the_choice_brings_the_worker_back_once_and_says_so` | `its workspace is up again, with the size it has now` |
| T007 (steps) | a choice does not end the wait | `worker_resize.rs::a_choice_asks_for_the_flag_and_is_unreachable_until_the_session_is_up` | `left: Some(WaitingForRoom)`, `right: Some(Unreachable)` |
| T019, T020 | `spares` spares nothing | `worker_resize.rs::a_kill_from_before_the_choice_starts_nothing_until_the_limit_is_raised_above_it` | `left: Holding`, `right: None` |
| T021, T022 | a proposal ignores `spares` | `orch::an_earlier_kill_counts_only_above_the_limit_of_the_choice` | `left: Number(1)`, `right: 0` |
| B-F3 | the choice does not ask whether the worker waits | `orch::a_worker_brought_back_gets_no_choice` | `left: Null`, `right: "not_waiting_for_room"` |
| B-F3 | a second choice is not found | `orch::a_second_users_choice_leaves_the_first_ones` | `left: String("error")`, `right: "ok"` |
| B-F3 | the flag of a kept worker is not dropped | `orch::a_refused_drop_is_asked_again_for_a_kept_worker` | `the instance is as the row says: nothing within 20s` |

Two seeded faults left every targeted test green, so no test shows them:

- the pod-present condition of the choice removed, alone: a worker that waits for room has its pod, so the
  condition is a second guard behind the wait.
- `look()` resting while the flag may be set: resting only slows the look from 1 to 15 polls, it does not stop it.

# M2: red before green

The jest cases and the `next` assertion were run before the code that satisfies them. The Playwright cases were
written after it, so their red was shown with one fault seeded and then removed. Chromium only; CI runs the three
engines.

| Tasks | Run against | Failing test | First failing line |
|---|---|---|---|
| T026, T028 | the client without the change | jest `shows both sizes of a worker that waits for room, what going on does, and offers it (#3079)` and 7 more of `workerPod.test.tsx` | `expect(instance).toHaveTextContent()` |
| T026, T028 (review A) | the client that said limits only | jest `shows the requests when the limits of both sizes are the same (#3079)` | `expect(instance).toHaveTextContent()` |
| T026, T028 (review A) | seeded: the choice's mark covers an unreachable worker too | jest `says of a chosen worker that cannot be reached that it cannot (#3079)` | `expect(instance).toHaveTextContent()` |
| T027, T028 | seeded: the button is never offered | Playwright `a worker that waits for room goes on at its last size by keyboard` | `locator.focus: Test timeout of 30000ms exceeded.` |
| T027, T028 | seeded: the button is never offered | Playwright `on a phone the list of workers is two actions from going on at the last size (SC-001)`, `a second window shows the choice without a reload` | `expect(locator).toBeVisible() failed` |
| T029, T030 | the orchestrator without the change | `orch::the_choice_brings_the_worker_back_once_and_says_so` | `panicked at .../worker_pods/last_size.rs:101:5` |

## M3: room at the confirmation

| Tasks | Red | Green |
|---|---|---|
| T032, T033 | table tests of `lacked_everywhere` and `cluster_room`: 4 failed | 11 passed |
| T034, T035 orchestrator | `a_proposal_for_a_larger_size_says_whether_there_is_room` refused `not_built` | `last_size` 16 passed |
| T034 client package | `proposalRoom is not a function`: 2 failed, 549 passed | 551 passed |
| T036, T038 | `proposalBody.test.tsx`: 8 failed, 45 passed | 53 passed; full client jest 3793 passed |
| T037 | `<ProposalRoom>` removed from `ProposalBody.tsx`, Chromium: both `#3079` cases failed, `expect(locator).toContainText(expected) failed` (`getByTestId('proposal-room-p1')`: element(s) not found) | restored: `coordinator-workers` 14 passed |
| T034, T035 (review) | the `is_larger` early return removed from `proposal_room.rs`: `a_proposal_for_a_larger_size_says_whether_there_is_room` failed, a not-larger size answered `"answer":"unknown"` where the refusal was expected (`left: Null`) | restored: 1 passed, `last_size` 16 passed |
| T036, T038 (review) | `proposalBody.test.tsx`, no room without a restart and for a viewer: 5 failed, 50 passed | 55 passed |
