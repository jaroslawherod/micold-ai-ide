# TDD cycle log (#3062)

Each row: the test seen failing for the right reason (red), then green.

| Tasks | Red | Green |
|---|---|---|
| T001 | characterisation: recorded from the framework before the change, passes by design; `light` answers compared byte for byte | `tests.test_presets.Light` |
| T004, T005 | without the implementation (`git stash` of `flow/micold_flow`): `tests.test_presets` 5 failures, 21 errors | 228 tests of `flow/tests` |
| T006, T007 | `tests.runner.test_named` before `runner.py` and `cli.py` changed: 23 failures, 1 error | 248 tests of `flow/tests` |
| T008, T009 | shown at review of S1 (no red recorded when written; tests and code share a commit): with `BUNDLE_FORMAT` set back to 1, no step left out for another flow, `carry_rounds` and `for_client` emptied and `flows` not passed to the settings, 6 of `task_steps` tests, `task_flow::a_bundle_of_format_2_keeps_its_flows_and_texts` and `project_flow::…the_preset_its_names` fail | `micold-core` `task_steps`, `project_flow`, `task_flow` |
| T010 | shown at review: with `record_steps.rs` not carrying the rounds, `forget_in` dropping them and `flows` not passed on, `task_steps_store::the_review_rounds_are_kept_over_journals_and_starts` and `project_flow::the_settings_show_what_the_command_shows_of_the_same_files` (`left: Null`) fail | `task_steps_store`, `project_flow` |
| T011 | written after the preset's code. Shown at review: without `presets/spec-kit.toml`, all 13 tests of `flow_named` fail (`flow_unreadable`) | 13 tests of `flow_named` |
| T012, T013 | same commit as the preset, order not recorded. Shown at review: without `presets/spec-kit.toml`, `test_presets` and `test_general` give 28 errors; with a line of the FR-003 table taken out of `choose-flow` and a name of this repository put into `fix`, the two tests of them fail. `no text tells to merge` and the size limit were not shown red | `tests.test_presets`, `tests.test_general` |
| T014 | shown at review: without `patch-spec` and `review-patch`, the 5 `bug.md` points of the rubric test, the `bugfix` order and the needed skills fail (11 failures, 11 errors) | the same |
| T015 | same commit as the card, order not recorded. Shown at review: with `TaskSteps.tsx`, `stepTexts.tsx` and `i18n` of the task taken out, 5 tests of `named-flow.spec.ts` fail in Chromium (card and dialog, wide and phone, and Polish); `a preset without named flows looks as before` passes by design; `task-steps.spec.ts` got no new case, only its helpers moved | `named-flow.spec.ts`, `task-steps.spec.ts`, Chromium only |
| T016 | written after the card. Shown at review: with the card taken out, `a_labelled_bug_shows_its_flow_from_start_to_merge_in_the_browser` fails: the card says `Steps: 9 of 10 passed`, not `Flow bug: …`. The assertion of the project's check command (T017) was added to it after the code and has no red of its own | `flow_named_e2e` in Chromium |
| T017, T018 | same commit, order not recorded. Shown at review: without `needs` (`combine.py`, `runner.py`, `flow_program.rs`, `flow_source.rs`), 7 cases of `test_presets` `Needs` and `flow_named::a_project_without_spec_kit_is_refused_its_start_naming_every_skill` fail (the start is accepted). The case of one entry for `flow = "bug"` (US3.3) does not depend on `needs`; it failed only without the preset (T011) | `tests.test_presets`, `flow_named`, `project_flow` |
| T019 | shown at review: without the settings group's change and its texts, 3 new tests of `project-flow.spec.ts` fail in Chromium (wide, phone, Polish). `projectFlow.test.tsx` got data only and passes without it (8 of 8) | `project-flow.spec.ts`, Chromium only |
| T020, T021 | `tests.test_rerun` before `github.py` and `rerun.py`: the module does not import, 1 error | 19 tests of `tests.test_rerun` |
| T022, T023 | story 7 in `flow_named.rs` before the step `triage-red`: 4 of 13 tests failed | 13 tests of `flow_named`; `flow_named_e2e` in Chromium |
| T024 | with the line left out of the prompt, both `flow_named::a_labelled…` tests fail | `hand_offs` unit tests; `flow_named` |
| T025 | documentation, no test; its examples run by `micold-flow check`, `show` and `copy` on a scratch project | |
| review S1: A1 | `test_the_printed_entry_of_a_step_of_build_keeps_the_rest_of_the_flow`: the 3 `bugfix` cases give the copy alone | `tests.test_presets` |
| review S1: A3 | `test_choose_flow_is_not_skipped_where_flows_have_names`: no mistake was named | `tests.test_presets` |
| review S1: A4 | `test_a_stranger_uses_up_no_repeat_and_starts_none_anew` failed; the three tests of what still counts passed before, by design | `tests.test_rerun` |
| review S1: B4 | with the line for a task without issue switched off, `hand_offs` unit test fails | `hand_offs` unit tests |
| T026, T027: `of` | `tests.runner.test_documents` before `runner.py` changed: 6 failures and 1 error of 12 (no unchanged step passed over, no commit asked for, uncommitted files not named); the other 5 state behaviour that is there without the change | 12 tests of `tests.runner.test_documents` |
| T026, T027: `milestones` | the module was written before `tests.test_milestones`, so no true red: shown afterwards, without the module the suite does not import (1 error), and with a part-ticked milestone counted as merged `test_some_tasks_ticked_is_part` fails | 11 tests of `tests.test_milestones` |
| T028 | `flow_feature` before the steps of `design` and `milestone`: all 4 tests fail, `micold-flow: there is no flow "design"` | green with T031 (row below) |
