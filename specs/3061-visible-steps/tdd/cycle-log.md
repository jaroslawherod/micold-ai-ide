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
