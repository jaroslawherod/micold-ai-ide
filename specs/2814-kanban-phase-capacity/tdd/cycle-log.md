# Cycle Log: kanban-phase-capacity (#2814)

Append only. Newest last. Commands: `cargo test -p <crate> …` through `scripts/build-lock.sh`, `pnpm --filter
@micold/client test …`. The orchestrator suite runs on SQLite and PostgreSQL.

**What this log can and cannot show for M1.** It was written after the review of M1, not during the cycles. A red run is
quoted only where its output or a commit with the failing test alone exists. For T001 and T006 to T009 neither does: the
tests and the code are in the same commits. For those the entry says so, and *checked afterwards* names the behaviour that
was broken on purpose at `a51c06961` and the test that then failed. That shows that the test can fail; it does not show
that it was written first.

## M1

### Cycle 1: the contract check (T001)

- test: `packages/protocol/tests/vectors/board-scenarios.json` and its three readers, commit `fa67fc067`
- red: no output kept. Seen while it was written: the fake backend left reordered rows in their old order (D18)
- green: readers green in `fa67fc067`. A code changed on one side turns only that side red (D19)

### Cycle 2: the engine's tables (T003), then the engine (T011)

- red: `d99afb5ae`, tests only, bodies are stubs. `cargo test -p micold-core --lib`: `FAILED. 415 passed; 30 failed`; 26 of
  the 30 in `orchestrator::board::tests`, each on a stub
- green: `a8e99ea29`. Now `cargo test -p micold-core --lib`: `ok. 2545 passed; 0 failed`

### Cycle 3: limits, overrides and `[kanban]` (T004), then `kanban.rs` (T012)

- red: the same run at `d99afb5ae`: the other 4 failures, `orchestrator::kanban::tests`
- green: `f7e1f9be1`, the same run as cycle 2. The chart's part is not checked here (no helm)

### Cycle 4: migration 0026 (T005, T014)

- red: `8deba698c`, the test alone, before the migration existed. The output was not kept
- green: `e2b11fdeb`

### Cycle 5: the board service (T006, T015)

- red: no evidence. Tests and code are both in `357bb8fa4`
- green: `357bb8fa4`; orchestrator suite 844 of 844 at `6ed51e360`
- checked afterwards: an open question ignored -> `an_open_question_holds_a_planned_item_and_full_implement_tells_the_worker_later`
  fails; missing checks told at once -> `missing_checks_are_told_once_after_ten_minutes` fails

### Cycle 6: plan, comment and fast path (T007, T016, T017)

- red: no evidence, as cycle 5
- green: `357bb8fa4`
- checked afterwards: the marker not looked for -> `a_plan_is_one_comment_edited_later_and_found_again_after_a_lost_answer`
  fails; the size limit doubled -> `a_plan_is_checked_and_an_issue_needs_a_known_repository` fails; the fast path starting
  in PLAN -> `a_start_into_a_full_phase_names_it_and_the_item_stays_in_todo` fails

### Cycle 7: the client contract (T008, T013, T018)

- red: no evidence. Scenarios, types and the fake backend are in `92069c5d5`, the orchestrator's side in `357bb8fa4`
- green: `92069c5d5`
- checked afterwards: a bad limit accepted -> `the_orchestrator_answers_every_board_scenario_as_written` fails

### Cycle 8: the board and the settings group (T009, T019, T020)

- red: no evidence. Tests and components are both in `131cc9778`
- green: `131cc9778`; now `board.test.tsx` and `projectKanbanGroup.test.tsx`: 32 passed
- checked afterwards: items counted without their slot -> two tests of `board.test.tsx` fail; the project's own label not
  shown -> `saves the project's own values and goes back to the default one field at a time` fails

### Cycle 9: end-to-end (T002, T010, T021, T022, T024)

- T002, K1: red not seen and green not seen: no kind here. The PR's CI is its first run
- T010: green in Chromium; no red output kept. Firefox and WebKit need CI
- T022: red in CI at `616a1ec0a` in three browsers: `coordinator-journey.spec.ts` expected "ready for review" of a child whose
  item is in CI. The test was wrong, not the code: `child_state` keeps such a child `working` (spec.md, FR-025 as changed).
  It now reads the worker's `done` in the coordinator's inbox. Green in Chromium here: the five coordinator stack specs that
  start a worker, 8 of 8. The kind suites need CI

### Cycles 10 to 17: the findings of review A

- tests: commit `de1528f43`, before the fixes. New parameters and types are there without their behaviour, so the tests
  compile and fail on their assertions
- red: at `de1528f43` `cargo test -p micold-daemon --test orchestrator -- board:: queue:: the_store_follows`:
  `FAILED. 28 passed; 11 failed`. The jest test, run before its fix: `1 failed`, `Expected: true, Received: false`

| Cycle | Finding | Test | Red |
|---|---|---|---|
| 10 | F1 | `an_event_that_cannot_be_stored_fails_no_start_and_is_told_by_a_later_tick` | the start fails with `internal` |
| 11 | F2 | `a_move_inside_another_call_leaves_its_pointer_to_type` | `a start`: no pointer kept |
| 12 | F3 | `every_plan_is_claimed_at_its_own_time` | `[false, true]`: a rival takes the second plan |
| 12 | F3 | `no_request_is_sent_once_its_claim_is_older_than_twenty_seconds` | 2 requests, not 1 |
| 12 | F3 | `a_run_whose_claim_was_taken_over_stores_nothing` | the old run marks the plan posted |
| 12 | F3 | `a_second_run_in_the_process_posts_nothing_while_one_runs` | the second run posts |
| 13 | F4 | `a_failed_start_tells_the_others_that_its_place_is_free_and_not_its_own_coordinator` | version 0, not 1 |
| 14 | F5 | `a_refused_fast_path_start_hears_of_a_place_in_implement` | no `capacity_free` |
| 15 | F6 | `a_watched_pull_request_is_of_the_units_project_and_repositories` | `Ok`, not `not_in_unit` |
| 16 | F7 | `a_done_whose_pull_request_was_not_linked_ends_the_item` | `implement`, not `done` |
| 17 | F8 | `the_store_follows_placements` and jest `keeps a forgotten project that has board limits of its own` | the row is gone |

- green: `fe0d39f98` (F8), `a51c06961` (F1 to F7). The whole orchestrator suite at `a51c06961`: `ok. 855 passed; 0 failed`
- `a_parked_pointer_waits_ten_minutes_and_not_after_its_message_is_read` was green at once: the outbox came complete with
  the test commit
- no test: that `board_tick` does not wait for the plan run, that `watch_pr` calls the check of F6, and that
  `cancel_as_user` and the removal of a coordinator park their pointers. They need a running orchestrator

## M2

### Cycle M2-1: the engine of the CI loop (T027, T028), then T034

- test: `board/returns.rs`, committed with the types and no behaviour before the engine
- red: 31 passed, 20 failed, each for the missing behaviour (`cargo test -p micold-core --lib orchestrator::board`)
- green: the engine commit after it; `orchestrator::` in micold-core green
- checked: without the exchange of FR-009 the five chain and generated-board tests fail, so they do find a lock-up
- changed on purpose: the M1 rows "failed checks move nothing" and "a worker's end is the item's" are gone, as plan.md says

### Cycle M2-2: the PR read (T029), then T035

- red: `afca01fc1`, 6 of 13 failed. `d3156d011`, the two new board tests failed
- green: `8ab665d49`; orchestrator suite 857 of 857

### Cycle M2-3: parked sessions, reports, blocked items (T030, T031, T032), then T036 and T037

- red: `30a127927`, `cargo test -p micold-daemon --test orchestrator -- board`: 29 passed, 15 failed, the 15 new ones. The
  signatures were there as stubs
- green: `00fc42d28`. The agent tools (`eae2768bd`) came after it: their catalog tests were changed with the code, no red kept

### Cycle M2-4: the client contract (T032, T038)

- red: before the code `every_frame_of_the_board_scenarios_prints_back_as_written` failed with
  ``unknown variant `remove_task_dependency` ``. The jest reader was not run red
- green: `c75f62983`

### Cycle M2-5: the board (T033), then T039

- red: at `c75f62983` `board.test.tsx`: 5 failed, 25 passed. The Playwright spec was not run
  before the code. Run later, with `BoardItem.tsx` as before `0885728f9` and the rest of the branch: 3 of 5 failed, on
  "Its worker is parked", "Returning" and the missing **Remove dependency**; 5 of 5 pass with it
- green: `0885728f9`; 2321 jest, Chromium 36 of 36
- found by a spec: the new button pushed Cancel to a second line, so `rtl.spec.ts` failed; the button is last now

### Cycle M2-6: end-to-end (T026, T041)

- K2: red not seen and green not seen: no kind here
- `coordinator-journey.spec.ts` had to change: its worker asked after `report_pr`, and a worker in CI is parked now (D44). Green
  in Chromium with the worker shown as parked; the coordinator stack specs: 8 of 8

### Cycle M2-7: M1 re-review F2, F3, F5

- F2: covered by the test of T032 that a cause is told once
- F3: red, `a_restart_types_the_pointers_that_are_outstanding_once_for_each_reader` and
  `a_parked_pointer_waits_ten_minutes_and_is_then_no_longer_outstanding`; green at `1539f5c36`, suite 874 of 874
- F5: no test, one read of the directory in place of one per pointer
- F1 and F4: not done, follow-ups in the ledger

### Cycle M2-8: the findings of review A

- F6, F8 and a head reset to a failed commit: red `3edbf697b`, 4 of 488 failed; green `f6bdc7fc4`
- F1 to F5, F7 and the place that a move from IMPLEMENT to PLAN frees: red `b229eaff5`, 13 of 75 failed with the
  signatures there as stubs. One of the 13, the returned worker that exits, failed on a wrong argument of the test itself;
  corrected, it fails when `needed_units` gives nothing. Green `514b058b0`; orchestrator suite 880 of 880;
  after the merge of origin/main 879, see the flaky test in the ledger's follow-ups
- `report_done` that is refused after its `done` was stored now wakes the pull request poller: no test, `serve_messages`
  has no fixture (as M1 re-review F4)

### Cycle M2-9: the first kind run of K2 (run 51036460029, head fe7dc8cc1)

- K2 and `the_coordinator_starts_queued_tasks_and_hears_when_capacity_frees` failed, both on the test's side (D52, D53).
  SC-005: parked after 4.1 s, 4.2 s, 19.7 s and 17.2 s; SC-003: back after 1.0 s, 1.0 s and 3.0 s
- `close_unit` by the unit of `list_queue`: red, `not_found`, in
  `an_item_whose_worker_was_stopped_ends_when_its_coordinator_closes_the_listed_unit`; green with the change of `messages.rs`
- Not seen yet: K2 past the question, and the changed queue test. The next kind run shows both
- `failed_checks_return_an_item_once_and_the_third_time_block_it` failed once here (`checks_still_failed`): the tests took
  a report's time 1 ms back, so a read just before it counted as made for it. The report's time is now after it (`report_ms`)

## Milestone M3

### Cycle M3-1: the approval gate as pure rules (T043, T048)

- Red with the types there and the rules as stubs: 14 of 67 board tests failed, all in `board/approval.rs`. Not seen red: the move to TODO of a BLOCKED item, and the generated boards, which got approvals, items
  sent back to TODO, required reviews and projects with the approval off together with the code
- Green: `micold-core --lib orchestrator::` 503 of 503

## M3, T049: decisions in the store (first part of T044)

- Tests: `tests/orchestrator/merge_gate.rs`, 7 tests of the decisions, the void, the hold, the reminder and the mark, and the v0028 fixtures.
- Red: not test-first. They were written after `db/decisions.rs`; their first run failed only for a column missing in the board's
  query, which is no red of the behaviour.
- Green: orchestrator suite 887 of 888 (the missing fixture), then store_, merge_gate and board 331 of 331, on both dialects.

## M3, T044 to T046, T050 to T052: the merge gate and the client API

- Tests: 21 more in `tests/orchestrator/merge_gate.rs` over a fake GitHub that can act between two steps, `ws_viewer.rs`
  (an operator), one scenario of 18 steps and a push of the new causes in `board-scenarios.json`, the enumeration test.
- Red: not test-first. `merge_gate.rs` and its tests were written together, the code first; every test of the run passed at its
  first run. Reds seen: the scenario, `unknown_type` for `decide_task` before `classify.rs` knew it, and then a real fault: the feed
  read an item and its decision at two moments, so a client saw a rejected item still in REVIEW/SHIP. `board()` reads in one
  transaction now. `a_users_decision_takes_the_place_of_an_automatic_one_without_a_claim` failed once the runtime's own decision
  ended with the setting on; it switches the approval off now, as that decision exists only there.
- Green: orchestrator suite 909 of 909 on both dialects; client and protocol jest green; clippy for the workspace clean.

## M3, T042: K3

- Not a cycle: written after the code it tests. Compiles; the fake GitHub's merge, close and ready answers have a unit test. Neither a red nor a green run on kind was seen.

## M3: what was test-first and what was not

- Test-first: the rules of T043 (stubs, then code), except the two named there; the fixes below.
- Not test-first: T042, T044, T045 and most of T046. The tests of these passed at their first run, so they prove what the code
  does, not that they can fail. The review found ten faults that they did not show.

## M3: the fixes of review A

- Tests first, commit 4033ace73: 14 new tests in `merge_gate.rs`, four rows in `board/approval.rs`, the audit row in
  `ws_viewer.rs`; the clock of three existing tests changed, as a failed request is repeated later now.
- Red on the unfixed code: 13 of the new tests, the audit row and `each_condition_holds_the_merge_with_the_setting_on_and_off`.
  Causes as reviewed: a merge sent at `UNKNOWN`, a claim cleared without a read, a claim that never ends, a request every
  2 s, a draft never ready, `heads_changed` without an open pull request, `prs` empty for `behind`, `client:owner` in the audit log,
  and event text that is no JSON. `a_note_is_not_told_again_with_a_later_review` was split off after that run and seen red
  before its fix. The mock's three cases failed before its fix.
- Not seen red: the state `DRAFT` of a pull request that is no draft any more, and the core test of the waits (`Tries` was new).
- The red run found two faults of the fix itself: the count of failures of a draft was reset by each failure, and a missing token
  was noted on a rejected item.
- Green: orchestrator suite 923 of 923 on both dialects, before the `DRAFT` state; after it merge_gate, board, ws_viewer and
  pr_monitors 112 of 112; `micold-core --lib orchestrator::` 504 of 504; protocol jest 425 of 425; clippy of the three crates clean.
- `ws_board_contract` failed in 2 of 11 runs under load, one of them read: `remove_task_dependency` (M2) writes the edge and the
  mark in two steps and the feed can see the row between them. Not of these fixes.

## M3: the red kind run of K3 (D70)

- Red: `the_worker_of_an_item_that_was_decided_before_it_was_parked_is_stopped_once`, no stop where one was expected, for the approval;
  the loop ended there, so the two rejections were not seen red.
- Green: orchestrator suite 924 of 924 on both dialects; clippy of micold-daemon and micold-e2e clean. K3 compiles; its kind run is CI's.

## M4 UI: the gate in the web client (T047, T053)

- Red, commit e269170e5: 19 of 24 jest tests failed, each for an element that did not exist yet (`task-approve-a`,
  `approval-switch-…`); the 5 older ones of `projectKanbanGroup.test.tsx` passed. The Playwright spec was written before the code too;
  its red run was made only after the reviews, with the spec of 73dd1baf7 against the client and fake backend of e269170e5: 13 of 14
  failed, each at an element that M4 adds. The one that passed, the full column (s2), needs nothing of M4.
- Green: jest of client and protocol 2351 of 2351. Chromium: `coordinator-approval` 13 of 13, and the board, CI loop, pseudo, rtl and
  screenshots specs. One assertion of the new spec was wrong at its first run: the drawer's badge does not show on a coordinator's page.
- Firefox and WebKit are not installed here, and the CI of a pull request runs them only with the label `full-ci` or `run-e2e`
  (#2826). Not run for M4 yet.

## M4 UI: the findings of review A

- Red, commit 73dd1baf7: 8 tests, each for its finding: the new contract scenario against the fake backend (1, 3), six of
  `decisionDialog.test.tsx` (1 twice, 3, 4, 5, 6) and one of `projectKanbanGroup.test.tsx` (2). Finding 7 is text.
- The same scenario passed against the orchestrator as it was: the fake backend was wrong, not the server. `ws_board_contract` ran
  7 times; the first run failed in the older scenario of `remove_task_dependency`, the flake noted under M3.
- Green, commit b996933e8: jest of client and protocol 2359 of 2359; Chromium 71 of 71, with a new test for changes that wait.

## Close-out: the follow-ups of the reviews

- Red, commit 304c41909, on the code of b7aea4568: five service tests and one core row failed, each for its finding:
  `a_dependency_goes_together_with_the_mark_it_made` (the edge gone, the mark still there; on PostgreSQL),
  `a_worker_started_again_in_ci_is_told_nothing_and_parked`, `the_daemons_are_not_asked_every_second_…` (20 looks, not 4),
  `the_worker_of_an_item_that_was_merged_on_github_…` (no stop), `an_accepted_merge_forgets_the_failures_before_it` (4, not 1),
  two assertions of `a_request_older_than_twenty_seconds_…` (`unavailable`), and `Tries::is_due` after a clock went back.
- Passed at its first run, as it is a check that nothing else is stopped: `only_the_worker_of_an_item_that_is_over_is_stopped`.
- Green: orchestrator suite 941 of 941 on both dialects; clippy of micold-core and micold-daemon clean. The first green run
  failed in the test of the worker in CI: without a message to type, the mark of the item stayed. Fixed before the commit.

## Close-out: the findings of tdd-verify

- Tests alone, no code changed; both passed at their first run and were shown to be able to fail by a mutant, restored after:
  `a_merge_of_another_commit_under_the_claim_is_not_the_approved_one` (the check for the head taken out: `item.merged` in the audit
  log), and the rows of `board_moves` in `an_item_goes_through_every_phase_to_done_and_each_move_is_kept` (the time off by one).
- `a_dependency_goes_together_…` starts its reader and its writer together now. It still gives the writer 500 ms, so a very slow
  machine could pass it with the fault in place; it cannot fail without one.

## Close-out: the findings of its review

- Red, commit 79c8151a4, on the code of 953e285cc: seven tests failed, each for its finding:
  `a_worker_whose_unit_was_closed_during_its_last_turn_is_stopped_once` and the closed unit in
  `only_the_worker_of_an_item_that_is_over_is_stopped` (F1, no stop),
  `a_worker_started_again_after_its_workspace_came_back_is_told_to_go_on` (F2, nothing typed),
  `the_unit_of_a_finished_item_is_parked_before_its_session_is_stopped` (F3, not parked at the stop),
  `a_stop_of_a_finished_items_worker_that_fails_is_made_again` (its half with a closed unit, by F1),
  `a_slow_github_does_not_use_up_the_claim` (F5, no merge), `two_edges_set_at_once_never_make_a_cycle` (F6, both edges stored).
- `only_the_worker_…` had asserted the leak of F1: that a unit closed by its coordinator is left running. It asserts the stop now.
- Passed at its first run: the half of the failed stop with an open unit, which was right before and had no test.
- `a_request_older_than_twenty_seconds_…` was changed, as no read of GitHub lies between the claim and the request any more: the
  process stands still there now. It passed on the old code too; with the limit of 20 s taken out it fails (a merge went out).
- `two_edges_set_at_once_…` gives the second call 500 ms to read the queue, so a very slow machine could pass it with the fault
  in place; it cannot fail without one.
- Green: orchestrator suite 948 of 948 on both dialects; clippy of micold-core and micold-daemon clean.
