---
feature: 2996-coordinator-worker-tuning
verdict: FAIL # test order only: some tests came with or after their code
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: f4a26938f
independent: partly # a fresh context that wrote none of the feature, but it also fixed findings 1 and 2
behaviors: not counted # the feature has no tdd/test-list.md
high_smells: 0 # in the files that were sampled
criteria_total: 35 # acceptance scenarios
criteria_untested: 0
mutants: 13 run, 11 caught, 2 survived # deliberate, sampled; no mutation tool in this image
suite: "orchestrator worker_tuning 90 passed, 1 ignored; CI of PR 3103 green with run-e2e"
---

# TDD verification: a coordinator diagnoses and tunes its workers

**Verdict: FAIL, for test order alone.** The cycle log itself says that a number of tests were written with or after their code,
and the rubric fails a feature for one of those. Nothing can repair that now. The behaviour is covered: every acceptance scenario
has a test, and the end-to-end tests of both deliveries passed on kind.

## Test-first evidence

No `test-list.md` was made, so the classes are by group of tasks. Each PR is one squashed commit on main, so the order in git cannot
back the log: the best class is `LIKELY`.

| Group | Class | Evidence |
|---|---|---|
| M1 to M4, M6 to M10, M12, M13 | LIKELY | a red run is logged, apart from the tests named in the rows below |
| T037, T038, T040, T041, T043 | TEST_AFTER | cycle 22: each was seen to fail on a fault made on purpose |
| T081 to T085, T087, T088 | TEST_AFTER | cycle 61: the same for most; it names those that were not broken |
| T057, T064, T073, T095 | TEST_AFTER | cycles 29, 36, 42 and 75 |
| Tests written without a red run | TEST_AFTER | cycles 7, 16, 17, 25, 26, 32, 33, 34, 39, 44 and 48, listed below |
| `workers::tuning` t1 to t6, `workers::additions` a1 | LIKELY | they need kind; first runs in CI. A1 was red once for a fault of the test (cycle 80) |

Written without a red run, or never seen red, as the cycle log records:

| Cycle | Tests |
|---|---|
| 7 | `a_pod_is_read_with_its_age_its_annotations_and_its_time_to_go`, `kube_store_tells_no_values_from_values_that_are_not_read` (each seen to fail afterwards, cycle 8) |
| 16 | `a_coordinator_reads_what_the_workers_daemon_measured` (T034); the six unit tests of `worker_settings_view`, the two new ones of `coordination/worker_tuning.rs`, `a_known_token_is_masked_in_what_failed`, `a_newer_value_of_the_project_waits_beside_the_one_in_force` (seen to fail afterwards) |
| 17 | `the_last_failure_is_an_error_with_its_exit_code_or_an_eviction`, `a_start_without_room_and_one_that_could_not_start_say_so`, `a_model_that_a_start_named_is_chosen_at_start`, the plain session in `a_worker_of_another_coordinator_is_unknown` |
| 25 | `a_value_that_lands_after_its_project_was_deleted_goes_too`, `a_proposal_that_is_given_up_goes_with_its_coordinator` (seen to fail on a fault made on purpose) |
| 26 | the overtaken-write half of `a_write_that_is_answered_with_a_conflict_is_settled` |
| 32 | `a_client_cannot_hold_a_daemon`, the wire tests of the two messages in the core |
| 33 | `a_worker_without_such_a_kill_is_left_alone`; the tests of the words of the steps and of the reading of the status |
| 34 | the tests of the words of `worker_state`, the two new cases of `ProposalAffects.restarts`, the three columns in `a_row_reads_back_as_it_was_written`; `a_restart_waits_for_the_turn_and_leaves_the_others_alone` failed there for a fault of its own (its core twin was red in cycle 33) |
| 39 | `questionNotifier.test`: a notification has the user's words (seen to fail on a fault made on purpose) |
| 44 | `an_end_that_cuts_off_a_turn_waits_for_the_message_of_that_turn`, `a_turn_cut_off_by_a_failure_names_it_and_a_later_spell_does_not` |
| 48 | `a_cut_off_turn_waits_for_the_end_of_its_container_to_be_read` |

Existing tests: no assertion was removed or made weaker in the three merged diffs, and no test was skipped. Two exact comparisons
changed with the behaviour (`daemon_instance_crd.rs`: one rule more; `listener_reconcile.rs`: the worker's file has more fields).
One new test is ignored in a plain run on purpose, `a_user_confirms_and_reverts_in_the_browser`: `mise run client-e2e-real` runs it.

## Findings

| # | Severity | Finding | State |
|---|---|---|---|
| 1 | HIGH | `a_declined_change_needs_something_new` passed when evidence of the same second as a decline lifted it (FR-012: after the decline) | assertion added; the mutant was not run again |
| 2 | HIGH | `only_a_kill_under_less_than_the_value_in_force_…` had no case of a kill under more memory than is in force now (FR-028) | assertion added; the mutant was not run again |
| 3 | MED | Several orchestrator tests sleep for a fixed number of looks to show that nothing happens (`worker_tuning_changes.rs:206`, `worker_tuning_e2e.rs:40`, `worker_tuning_evidence.rs:174`) | kept: an absence has no condition to wait for |
| 4 | MED | `a1` and `a_proposal_is_a_question_…` each prove several behaviours | kept: a second kind rig costs minutes |

## Deliberate mutants

Each was made alone and taken back; the tests of its area ran.

| Mutant | Rule | Caught |
|---|---|---|
| a decline's note is not masked | SC-007 | yes |
| a revert does not look whether the change is in force | FR-032 | yes |
| a revert loses the mark of an above-limit value | FR-032 | yes |
| three times the value in force is allowed | FR-018 | yes |
| the largest limit itself counts as above it | FR-018 | yes |
| a user's word counts in the second it was used | FR-014 | yes |
| evidence in the second of a decline lifts it | FR-012 | **no** (finding 1) |
| evidence under another value supports a raise | FR-013 | yes |
| a reason may hold a credential | SC-007 | yes |
| a lowered limit does not outdate a proposal | FR-016 | yes |
| an above-limit value stays under a lower limit | FR-019 | yes |
| the memory a worker was killed under is not looked at | FR-028 | **no** (finding 2) |
| a kill of this start is taken for an older one | FR-028 | yes |

## Traceability

`orch` is `crates/micold-orchestrator/tests/orchestrator`; *kind* is `crates/micold-e2e/tests/workers`.

| Requirement | Tests | Through the real entry point |
|---|---|---|
| FR-001 to FR-005, FR-040, SC-001 (US1) | `orch/worker_tuning_{diagnostics,evidence}`, `worker_pod_store` | kind t3 |
| FR-006 to FR-016, SC-003, SC-006, SC-010 (US3) | `proposal.rs`, `orch/worker_tuning_{proposals,write}`, `proposalBody.test.tsx` | `worker-tuning.spec.ts` in three browsers; kind t3, t4 |
| FR-017 to FR-019 | `worker_settings.rs`, `chart-listener.test.sh`, `a_value_above_the_limit_…` | kind t4 |
| FR-020 (US4) | `orch/worker_tuning_choice` | `a_change_is_taken_back_and_a_confirmed_model_binds` |
| FR-021, FR-022 (US5) | `worker_startup_script`, `session_env`, `orch/worker_tuning_script`, `credential_shape` | kind a1 |
| FR-023 to FR-025 (US6) | `additions` in core and daemon, `only_a_setting_of_the_workers_can_be_changed` | kind a1 |
| FR-026 to FR-030, FR-037 to FR-039, SC-002, SC-004, SC-005, SC-009 (US2) | `listener_reconcile`, `worker_resize`, `orch/worker_pods/{resize,settings}`, `orch/worker_tuning_resume` | kind t1 to t6 |
| FR-031 to FR-033, SC-008 | `orch/worker_tuning_{changes,write}`, `workerSettings.test.tsx` | kind t4; `worker-tuning.spec.ts` |
| FR-034 to FR-036, SC-007 | catalogue tests, `role_prompt_contract`, `orch/worker_tuning_secrecy` | kind t3, a1 |

FR-036 names the coordinator skill. #3021 has since removed that skill; the prompt of the coordinator
(`crates/micold-core/prompts/coordinator.md`) has the text, held by `role_prompt_contract`.

## Acceptance scenarios

Each of the 35 scenarios of `spec.md` has at least one test. This maps them by the tests' names and assertions; the tests of kind and of the browsers ran in CI only.

| Scenario | Test |
|---|---|
| US1.1 | `a_worker_killed_for_want_of_memory_is_told_once_and_kept_as_evidence`, `a_kill_in_a_turn_is_told_within_a_minute_when_the_worker_is_not_back` |
| US1.2 | `the_last_failure_is_an_error_with_its_exit_code_or_an_eviction`, `a_start_without_room_and_one_that_could_not_start_say_so`; restarts in `a_coordinator_reads_the_diagnostics_of_its_worker` |
| US1.3 | `a_coordinator_reads_the_diagnostics_of_its_worker`; the script's result in `worker_tuning_script.rs` |
| US1.4 | `a_known_secret_in_the_output_of_the_script_is_nowhere`, `a_failure_has_its_code_and_the_masked_end_of_its_output` |
| US1.5 | `a_worker_of_another_coordinator_is_unknown` |
| US2.1 | `a_proposal_is_a_question_to_the_user_and_changes_nothing` |
| US2.2 | `a_killed_worker_gets_a_new_pod_also_over_a_restart_at_each_step`, kind `t3` |
| US2.3 | `a_restart_waits_for_the_turn_and_leaves_the_others_alone` |
| US2.4 | `the_cluster_alone_says_the_value_also_after_a_restart`, kind `t4` |
| US2.5 | `a_proposal_is_refused_at_once_and_says_why`, `a_size_has_a_range_and_the_largest_limit_only_marks_it` |
| US2.6 | `a_raise_needs_evidence_under_the_value_in_force` |
| US2.7 | `a_killed_worker_gets_a_new_pod_also_over_a_restart_at_each_step`, `a_held_worker_that_ran_out_of_memory_gets_a_new_pod` |
| US2.8 | `a_proposal_above_the_limit_says_so`, `a_value_above_the_limit_keeps_the_limit_it_was_confirmed_against` |
| US3.1 | `a_proposal_is_a_question_…` (over a restart; no test moves the clock by days) |
| US3.2 | `a_newer_proposal_replaces_the_open_one_of_any_coordinator` |
| US3.3 | `a_declined_proposal_needs_newer_evidence` |
| US3.4 | `a_projects_settings_and_changes_are_listed`, `workerSettings.test.tsx` |
| US3.5 | `a_change_in_force_is_reverted_to_the_value_before_it` |
| US3.6 | `worker-tuning.spec.ts`: a viewer reads and has no buttons (s6) |
| US3.7 | `the_worker_proposal_tools_take_their_arguments` (no tool confirms), `a_proposal_is_a_question_…` |
| US3.8 | `worker-tuning.spec.ts`: read and confirmed in place (s8), wide and phone |
| US3.9 | `a_confirmation_of_a_replaced_proposal_changes_nothing`, `worker-tuning.spec.ts` (s9) |
| US4.1 | `a_confirmed_cpu_value_reaches_the_next_pod` |
| US4.2 | `a_confirmed_model_binds_the_starts_of_the_project` |
| US4.3 | `a_model_that_the_cli_does_not_know_is_refused_by_name` |
| US4.4 | `a_confirmed_model_binds_the_starts_of_the_project` (what runs keeps its model) |
| US4.5 | `a_confirmed_model_binds_the_starts_of_the_project`, `a_new_prompt_does_not_change_the_model_past_the_project` |
| US5.1 | `a_script_is_shown_whole_with_its_difference_and_a_variable_beside_it`, `worker-tuning.spec.ts` (US5 s1) |
| US5.2 | `a_session_starts_once_the_start_up_script_has_ended`, `a_confirmed_script_and_variable_reach_the_worker_and_its_session`, kind `a1` |
| US5.3 | `a_script_over_its_time_is_ended_with_what_it_started`, `a_failed_script_is_told_once_per_change_of_the_script`, kind `a1` |
| US5.4 | `a_text_that_cannot_be_stored_is_refused_and_not_repeated`, `a_proposal_is_refused_at_once_and_says_why` |
| US5.5 | `a_confirmed_variable_reaches_a_session_and_is_reported_where_the_repository_sets_it` |
| US6.1 | `each_launch_gets_the_additions_and_the_worktree_stays_clean`, kind `a1` |
| US6.2 | `what_a_repository_has_by_the_name_is_left_out_and_reported`, `a_confirmed_addition_reaches_the_worker_and_shows_when_it_is_not_in_effect` |
| US6.3 | `additions_that_name_permission_rules_are_refused`, `additions_that_hold_a_credential_are_refused` |

## What was not audited

- Mutants were a sample of 13 in five files of `micold-core` and `micold-orchestrator`. None was made in the daemon, the listener's
  reconcile rules, the client or the chart.
- The two mutants that survived were not run again after the assertions were added; both tests pass on the right code.
- Smells were looked for in a sample: the proposal, script, secrecy and `a1` tests, and a search for sleeps and skips in the others.
- No coverage run; no load or performance check. PostgreSQL ran in CI only.
- A daemon without the capability `worker-hold/1` has no test (D74).
