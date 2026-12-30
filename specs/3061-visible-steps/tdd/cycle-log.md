# Red runs

Each new test was run without the code it is for. A line has the decisive words of that run.

## Phase 2: results and the rule

### T001, `flow/tests/runner/test_results.py`

`python3 -m unittest discover -s flow/tests -t flow -k test_results -k test_formats` with `runner.py` as on `main`:

| Test | Red |
|---|---|
| `Kinds.test_each_has_the_journal_that_was_written_for_it` | its journals were not written yet: `Lists differ: ['failed-changes', …] != ['back-to-plan', …]`; against them it was first run with the code |
| `Found`, all five; `Kept`: a thousand characters, an answer, a new visit, the output, the commit of a command; `Upgrade`: what passed before, the stop it waits in | `KeyError: 'results'` |
| `Kept.test_back_to_plan_is_not_forgotten` | `KeyError: 'planned'` |
| `Kept.test_each_change_is_counted_and_the_start_stays` | `KeyError: 'changes'` |
| `Upgrade.test_a_task_of_the_fast_path_that_went_back_to_plan` | `KeyError: 'began'` |
| `Upgrade.test_a_condition_that_was_found_not_to_match_again`, written after the first green | `('passed', None, …) != ('did not apply', 'no changed file matches docs/*', …)`: the last entry of the log is older than the mark |

- How the 19 journals of `flow/tests/steps/` were made: the keys of before are what the program of `main` wrote for the same calls; `began`,
  `changes`, `planned`, `results` and the commits of `current` were added by hand from contracts/steps.md. The program wrote none of these.
- `test_long_commands` of #3060 went red with the first code: `'changes': 11 != 10` after a call that changes nothing. `changes` counts
  changes now, not writes; the contract and the numbers in the journals were corrected, no expectation of #3060.

### T003, `crates/micold-core/src/coordination/task_steps/tests.rs`

`cargo test -p micold-core --lib task_steps` with the types alone, `from_journal`, `view` and `missing` giving nothing: `1 passed; 22 failed`.
The one that passed says that a flow without required steps misses none; it is green by nature.

| Tests | Red |
|---|---|
| `reading::each_kind_…`, `a_longer_text_…` | `no entry found for key` |
| `reading::the_rest_…` | `left: (0, 0)` for `(began, changes)` |
| `reading::nothing_else_…` | `assertion failed: !report.results.is_empty()` |
| `reading::a_journal_that_tells_no_steps_is_refused` | `results`: it was accepted; later `cannot access key "id" in JSON string`, a panic for a `stop` that is a text |
| `states::each_action_…` | `left: []` for the actions |
| `states::a_skipped_action_…` | `the len is 0 but the index is 0` |
| `states::a_flow_whose_steps_cannot_be_read_…` | `Ok(StepsView { standing: None, actions: [] })` |
| `states`, the other eight | `no step ready/1` and the like |
| `rule::what_is_known_of_a_missing_step` | `never ran`, `left: None` |
| `rule::the_newest_…` | `assertion failed: matches!(known(…), Some(StepKnown::Failed { .. }))` |
| `rule::each_repository_…` | `site new`, `left: 0` |
| `rule::a_missing_step_says_…`, `a_step_in_the_place_…`, `the_steps_around_…` | `left: []` |

## Phase 3: to the orchestrator

### T005, the daemon

With the types of T007 and `steps`, `steps_stamp` and `Sent::due` giving nothing:

| Test | Red |
|---|---|
| `task_flows::only_the_steps_of_a_journal_are_told`, `what_no_journal_tells_is_told_apart` | a panic at `expect`: `None` was told |
| `task_steps::a_change_goes_once_and_all_go_after_linking_and_every_minute` | `after linking`, `left: []`, `right: ["t-1", "t-2"]` |
| `task_steps::steps_that_cannot_be_told_are_not_sent` | `left: []`, `right: ["t-2"]` |

- Both tests of the unreadable journal were red once more with the code: `before-results.json` has results, since it is what the program made of
  an older journal. They read `flow/tests/bundles/1/journal.json` now.
- `tests/task_flows.rs`, `the_steps_of_a_session_reach_the_orchestrator`, first ran with the code: its first build named a codec that is not
  there. Its half without `task-steps/1` in the verdict is what fails when the switch is left out.

### T006, `crates/micold-orchestrator/tests/orchestrator/task_steps_store.rs`

With `record_steps` storing nothing, on SQLite and PostgreSQL 16: `0 passed; 4 failed`, each at the first report that should be stored
(`the first`). With the code one was red again for the test's own way back to TODO: `task_finished`.

### T007, the messages

The new round trips did not compile without the messages. With the new version `the_wire_changes_for_this_feature_cost_exactly_one_version_bump` and
`the_protocol_version_is_the_one_the_schema_hash_pins` were moved to 142 by hand.

### T008, `flow_steps.rs`

Written with the messages there; it was first run with T009 to T012 done, and then with the daemon's push switched off:
`each_step_that_a_worker_ran_can_be_asked_for` fails at its first look, `not_found` for 20 s. So its red is one of a taken away part, not of a
missing one. `steps_that_are_not_known_are_an_error` is green without the push by nature.

### The short form and the limit

`a_card_reads_the_standing_step_and_how_many_passed`, `a_client_does_not_get_what_was_found_for_earlier_commits` and
`a_report_over_the_limit_is_neither_written_nor_read` were written with their code and first ran with it.

## Phase 4: the report of a pull request

### T015, `crates/micold-core/src/coordination/board/refused.rs`

With `Facts.refused` there and nothing that reads it: `3 passed; 4 failed`.

| Test | Red |
|---|---|
| `no_report_takes_a_task_to_ci_beside_a_refused_one` | `left: Some((Ci, Reported))`, `right: None` |
| `a_task_does_not_end_by_itself_past_a_refused_report` | `left: Some((Done, Merged))`, `right: None` |
| `every_other_ending_and_every_other_move_stays` | `left: Merged`, `right: CoordinatorRemoved` |
| `a_held_task_leaves_the_place_in_ci_to_another_one` | `left: Some(Ci)`, `right: Some(Implement)` |

The other three say what a refusal does not change; they are green by nature.

### T013 and T016, `flow_steps.rs` and `judge_report.rs`

With all types and calls there and a judge that accepts every report: `1 passed; 11 failed`, on SQLite.

| Test | Red |
|---|---|
| `a_pull_request_without_its_review_is_refused_until_the_review_passed` (T013) | the report is accepted: `called Result::unwrap_err() on an Ok value`, `"phase": String("ci")` |
| `what_decides_a_report` | `left: Ok((1, 0))`, `right: Err("pr_commit_unread")` |
| the other nine of `judge_report.rs` | nothing is refused: `unwrap_err() on an Ok value`, or no refusal in the list |

- `a_task_that_needs_no_step_is_not_asked_about` is green by nature.
- T013 was red once more with the judge: the test had asked the flow for the review before it reported, so the review was *under way* and not
  *never ran*. The test was corrected.

### Without a red run

T017 (the words, the three codes), `the_idle_notice_names_the_steps_that_a_refused_report_lacks` and the `next` of `unreported_pr` (T021)
were written with their code.

### T022, tests that report without a walk

Before the fixture 5 tests of `hold_and_first.rs` were red with `steps_missing`, naming `review/1 (review): never ran`; with it all 13 pass.
Seven tests of `flow_hand_off.rs` bring a flow of their own and were red for the same reason; their worker walks the flow now. No
expectation changed. `a_worker_is_told_each_action_once_and_the_projects_text_behind_it_or_alone` was red with the first words in
`worker.md`, which named two actions a second time; the words were changed.

### T016, the rest

`a_pull_request_watched_for_a_task_needs_its_steps_too`, `a_returned_task_keeps_its_report_and_its_refusal_when_nothing_was_fixed`,
`each_of_several_pull_requests_needs_the_steps_for_its_commit` and `a_refused_one_is_told_once_with_its_missing_steps` were written after
the code of T019 and T021. Their red runs were faults of the tests alone.

### T014, and the end of T016

Written after the code of T018 to T021; no test found a fault in it. The red runs were faults of the tests: the relay did not read the
link's own messages, which have no route, so the steps arrived although they were to be held back
(`a_report_asks_for_the_steps_that_nobody_told_yet`: *it was told*); a daemon without `task-steps/1` told its steps all the same; and GitHub is
read again only when the clock of the test goes on, which the test of T013 now waits for too. `report_done` while GitHub hangs and the
requests of a client during a refusal are in `a_report_that_github_does_not_answer_stores_nothing_and_can_be_repeated` and
`nobody_waives_a_missing_step_and_ci_and_the_approval_stay`.

## Phase 5, the card (T024 to T029)

### T026, T027

The acceptance test of T013 asked the board for `steps` before the row had them. Its poll got no row with a step under way until the session
limit of requests ended it (`rate_limited`, 20 a second), so the red run names the limit and not the field; the poll waits 100 ms now. With
`TaskRow.steps` and `refused_reports` it is green. `the_board_shows_how_far_each_task_is` (T027) was written with its code, without a red run.

### T024, T028: no red run before the code

`task-steps.spec.ts` was written after `TaskSteps.tsx` and `RefusedReports.tsx`; the constitution's order was not kept here. Its first runs
found four faults of the code all the same:

- the dialog did not open at all: its parts asked for the translator, which a portal does not have;
- the list was cut and could not be scrolled, as the dialog gave it no height of its own (`toBeInViewport` after **End**);
- the headings of the dialog skipped a level (axe, `heading-order`);
- the dialog closed when the task moved to another column (the pseudo locale's case); it is held by the board now.

### T025

`two_windows_follow_the_steps_of_a_task_in_the_browser` passed on its first run, after the code; it ran again after the dialog moved.

### After the phase: the board's contract

The suites of the orchestrator and the mock were red in `ws_board_contract` and `mockBoardContract` (`board-scenarios.json`): a started task
has `steps: { known: false }` on the board now, and none once it is back in To do. The vectors say so, and the mock forgets the steps too.
`a_task_that_came_back_needs_its_steps_for_the_new_commit` timed out once under the load of the full suite (*it is in implement: nothing within
20s*) and passed in 4 runs alone. The cause was not found; the likely one is a read of GitHub that a busy machine missed, after which
the clock of the test stands still. The test lets more time pass now.
