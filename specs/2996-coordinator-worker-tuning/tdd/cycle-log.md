# Cycle log: coordinator worker tuning (#2996)

Append only, newest last. Tests and code of a cycle are in one commit; what stands under *red* was seen before the code was written,
or is marked *checked afterwards*: the code was broken on purpose and the named test failed. That shows that the test can fail, not
that it came first.

## M1

### Cycle 1: effective value, limits, reference (T001, T003 to T005)

- red: `cargo test -p micold-core --lib daemon_instance` on stubs: `FAILED. 43 passed; 8 failed`: six of `worker_settings::tests`, the
  refusal of limits and the refusal of a reference on a coordinator
- green: `ok. 51 passed`
- passed at once: the default limits, the object's name, no project value, and the unchanged template hash (it is built from the settings of a role)

### Cycle 2: the CRDs (T002, T006)

- red: `cargo test -p micold-core --test main daemon_instance_crd`: `FAILED. 11 passed; 2 failed`: the committed files, and
  `worker_settings_keep_their_project_and_their_lists_have_unique_keys` (no rule and no list keys in the schema)
- green: `ok. 13 passed`

### Cycle 3: the chart (T007, T008)

- red: `scripts/tests/chart-listener.test.sh`: the listener's right on pods, both Roles on `workersettings`, the default limits, limits
  from the values, and a cluster of 1.29 failed
- green: `all 61 checks passed`

### Cycle 4: the reference and the project's end (T009, T010)

- red: `cargo test -p micold-orchestrator --test orchestrator worker_pods::settings` with the API and its fakes, without behaviour: `FAILED. 0 passed; 2 failed`
- checked afterwards, `--test crd_provisioner`: without the reference in `spec_of` and without the patch, both new tests failed (`left: None, right: Some("project-1")`)
- no red: the three request tests in `kube_adapters.rs`
- green: 20 of `crd_provisioner`, 78 of `worker_pods`

### T011

Compiles and is declared in `scripts/ci/ci-kind-checks.txt`. Unrun: no kind here.

### Cycle 5: findings of review A, round 1 (tests first)

- red: `scripts/tests/chart-listener.test.sh`: 9 of 71 failed: numbers from a values file came out as `1.073741824e+09`, and eight refused
  limits rendered. green: all 71
- red: `--test crd_provisioner a_lost_volume_is_still_told`: after the reference `Present` instead of `Emptied`. green: 21
- red: `--test orchestrator worker_pods::settings`: `a_project_that_goes_by_itself_takes_its_values_along`: nothing within 20 s at the
  first of its two removals. green: 3
- red: `--test main kube_instances_report`: `Ok(())` for a patch whose field the API server dropped. green

## M2

### Cycle 6: hashes, gate, strategy and the listener's table (T012 to T015, the types of T018)

- red: `cargo test -p micold-core --lib -- daemon_instance fleet::provisioning::pod` on stubs: 17 failed: nine of `reconcile::tests` (a row
  of the table each), two of the hashes, three of `workload::tests`, one of `room::tests`, two of `provisioning::pod::tests`
- red, on the way: `the_template_patch_carries_the_strategy`: `no entry found for key` in `merge_patch`, which panicked on a key that the old
  pod template lacks, as every worker's lacks `schedulingGates` at the upgrade
- green: `ok. 81 passed`

### Cycle 7: the listener (T016 to T018)

- red: `cargo test -p micold-orchestrator --test listener_reconcile` with the fake cluster's gate and the executor on constants:
  `FAILED. 33 passed; 12 failed`: the ten new tests and the two older ones of a worker, whose pod stayed at its gate; and
  `--lib listener::executor`: `the_current_pod_is_the_newest`, `a_pod_holds_the_volume_until_it_ended_or_its_time_is_well_over`
- green: 45 and 5
- no red: `a_pod_is_read_with_its_age_its_annotations_and_its_time_to_go`, `kube_store_tells_no_values_from_values_that_are_not_read`
- checked afterwards, one fault at a time: the values in the template hash (4 and 2 tests failed), the gate opened without a look at the
  values (3 and 1), other pods not looked at (0 and 2), a pod that is not placed waits its turn (1 and 1)

### Cycle 8: findings of review A and B, round 1 (tests first)

- red: `--test listener_reconcile`: `FAILED. 44 passed; 2 failed`: `an_ended_pod_is_not_placed` (0 patches of the Deployment for 1: the
  evicted pod counted as placed) and `values_that_cannot_be_read_hold_the_pod_until_they_can` (no status for `Pending`, `Internal`);
  `micold-core --lib daemon_instance::reconcile`: `unreadable_values_make_no_pod_and_replace_and_open_nothing`: `None` for the same.
  Before, the fake cluster counted a pod that had ended as a replica, which a ReplicaSet does not; changed with the tests
- green: 46 and 30
- checked afterwards, the two tests of cycle 7 without a red run: `view_of` without the two times (`left: 0, right: 1798192800`), and
  `KubeStore::worker_settings` with an error taken for "none" (`[Ok(Some("8Gi")), Ok(None), Ok(None), Ok(None)]`): each named test failed

### T019

Compiles and is declared in `scripts/ci/ci-kind-checks.txt`, whose two faults were seeded above. Unrun: no kind here.

### M1, round 2

`a_project_that_a_full_catalog_no_longer_lists_is_told_as_gone` passed at once: the code was right, the test was missing.

## M3

### Cycle 9: the end of a container (T020, T021)

- red: `cargo test -p micold-core --lib -- daemon_instance` on stubs: `63 passed; 10 failed`; `-p micold-orchestrator --test
  listener_reconcile`: `46 passed; 2 failed`
- green: 73 and 48; `--test main daemon_instance_crd` 13, with the CRD generated again

### Cycle 10: what a daemon measures (T022, T023)

- red: `micold-core --lib -- platform::memory fleet::facts protocol::messages`: `42 passed; 4 failed`; `micold-daemon --test sampler`:
  `7 passed; 2 failed`
- green: 46 and 9

### Cycle 11: evidence and its store (T024 to T026)

- red: `--test orchestrator store_migrations`: `37 passed; 1 failed`: `the migration is shipped`
- red: `micold-core --lib -- worker_tuning`: `4 passed; 11 failed`. green: 15
- red: the four tests of `worker_pod_store::evidence`: all failed. green, on SQLite and on PostgreSQL: `worker_pod_store`,
  `store_migrations`, `projects_store`, `project_registry`: 60

### Cycle 12: the coordinator is told (T027, T028)

- red, with the driver's look at evidence switched off: `--test orchestrator worker_tuning`: 5 failed, 2 passed. One of the two is the
  migration's; the other, `a_worker_that_is_away_without_a_known_reason_is_only_unreachable`, passes both ways: it holds the old text
- green: 7
- afterwards `a_worker_that_stays_away_after_a_kill_is_unreachable_with_the_reason` failed when it ran beside others: the played listener's
  next look put `Ready` over the status that the test had written. The test now lets the played listener itself say the status; four runs
  of the seven tests in a row are green

### Merge of main

Main took migration 0037 (#2886), so the one of T024 is `0038_worker_tuning.sql` with the fixtures `v0038.sql`, which are main's `v0037.sql`
and one row per new table. The whole suite `orchestrator` afterwards: 1184 passed, SQLite and PostgreSQL.

### Cycle 13: findings of review A, round 1 (tests first)

- red: `micold-core --lib -- worker_tuning daemon_instance` with the new fields and the old rules: `84 passed; 10 failed`; `micold-orchestrator
  --test listener_reconcile`: `48 passed; 1 failed` (`an_end_that_is_seen_while_the_workload_cannot_be_written_is_told`); `--test orchestrator
  worker_tuning`: `a_failure_found_in_the_first_look_after_a_restart_is_told` (no message), `a_start_does_not_name_the_reason_of_an_earlier_attempt`
  ("ran out of memory" of the attempt before), `two_failures_of_one_look_type_one_pointer` (nothing typed within 20 s)
- green: 94, 49 and, of `--test orchestrator`, every `worker_` test: 147
- `a_start_that_ran_out_of_memory_says_so_in_its_own_message` now has an end for each of its three attempts: before, only the first had one

Main then took migration 0038 (#2811), so T024's is `0039_worker_tuning.sql` with the fixtures `v0039.sql` (main's `v0038.sql` and the
rows of the workers' tables); delivery 2 has `0040`.

### Cycle 14: findings of review A, round 2 (tests first)

- red: `micold-core --lib -- worker_tuning`: `18 passed; 2 failed`: `a_failure_while_it_starts_is_told_by_the_start_or_once_it_runs` (a kill in
  attempt 0 was not told when attempt 1 ran), `every_reason_that_keeps_a_worker_off_is_a_failure` (a crash loop whose container ends with 0)
- red, with the first of the two old rules: `--test orchestrator a_kill_that_ended_an_attempt_is_told_once_the_next_one_runs`: `nothing within 20s`
- green: 20 and, of `--test orchestrator`, every `worker_` test: 157

### Cycle 15: the two tools a coordinator reads its workers with (T029)

- red: `micold-core --test main mcp_tools_catalog`: `71 passed; 2 failed` (`tools_list_names_exactly_the_shipped_tools`,
  `the_worker_tuning_reads_take_one_name`)
- green: 73, and the daemon's `mcp_audit_log`, `mcp_binding_spawn` and `mcp_read_latency`

### Cycle 16: what the answers say (T030 to T032, T034)

- red: `--test orchestrator worker_tuning_diagnostics`: `0 passed; 8 failed`: seven because both tools are `not_found`; the test of the
  masked token on its own set-up (a token's name was taken), so its red says nothing about the mask
- green: 20 tests of `worker_tuning`, among them the end-to-end one of T034, which was written with the code and has no red of its own
- `worker_settings_view.rs` (source, waiting value, mark), the two new tests of `worker_tuning.rs` and the mask were written with their code.
  With the code broken on purpose (no mask, no `cluster`, no waiting value, no `not_in_effect`, no cause, no newer report) their six unit
  tests, `a_known_token_is_masked_in_what_failed` and `a_newer_value_of_the_project_waits_beside_the_one_in_force` fail; restored, green

### Merge of main

Main took migration 0039 (#2992), so T024's is `0040_worker_tuning.sql` with the fixtures `v0040.sql` (main's `v0039.sql` and the rows of
the workers' tables); delivery 2 has `0042` (main took `0041`).

### Cycle 17: findings of reviews A and B of M4, round 1 (tests first)

- red: `micold-core --lib worker_settings_view`: `4 passed; 2 failed` (`a_running_size_names_a_source_only_when_it_is_known`,
  `an_unknown_size_has_only_what_is_allowed`); `micold-orchestrator --lib -- worker_diagnostics worker_state`: `0 passed; 6 failed` (the five
  new ones of `worker_diagnostics` and the start that failed in `the_first_state_that_holds_is_shown`); `--test orchestrator
  worker_tuning_diagnostics`: `10 passed; 3 failed` (`a_start_that_the_repository_refused_is_stopped_with_its_cause`,
  `a_cancelled_start_is_stopped`, both `starting`, and the whole memory setting in `a_coordinator_reads_the_diagnostics_of_its_worker`)
- green: 65 `worker_` tests of core, 17 of the orchestrator's library, and 41 of `--test orchestrator -- worker_tuning worker_pod_store worker_news`
- without a red, since they cover what the code did (review B, F1 to F4): `the_last_failure_is_an_error_with_its_exit_code_or_an_eviction`,
  `a_start_without_room_and_one_that_could_not_start_say_so`, `a_model_that_a_start_named_is_chosen_at_start`, and the plain session in
  `a_worker_of_another_coordinator_is_unknown`

Main then removed the client-side Kubernetes code (#2492) and with it `tests/pod_unreachable.rs`; what is left of that test, `pod_home.rs`, has
the field `worker` that this feature added. No other change of the feature was needed.

### Cycle 18: the checks of a proposal (T035, T036)

- red: `micold-core --lib worker_tuning::proposal`: every test that asks `judge` or `setting_of` fails, both being `todo!`
- green: 79 `worker_` tests of core

### Cycle 19: the store (T037)

- the store and its six tests were written together; `the_proposals_of_a_project_go_with_it` failed first on its own set-up
- green on SQLite and PostgreSQL 16: `--test orchestrator worker_pod_store::` (20)

### Cycle 20: the tools, the question, the answer and the end-to-end case (T038 to T041, T043)

- the tests were written after the code and have no red of their own. With the code broken on purpose (no withdrawal with the coordinator, no
  time of a user's prompt, no message to the other coordinator, free text taken as an answer) four of them fail, one for each:
  `a_proposal_is_withdrawn_by_its_coordinator_or_with_it`, `a_users_word_counts_only_after_a_person_wrote_to_the_coordinator`,
  `a_newer_proposal_replaces_the_open_one_of_any_coordinator`, `a_proposal_is_a_question_to_the_user_and_changes_nothing`
- green on SQLite: `--test orchestrator worker_tuning_` (34)

### Cycle 21: findings of reviews A and B of M5, round 1 (tests first)

- red: `micold-core --lib worker_tuning::proposal`: `14 passed; 2 failed`: `one_record_lifts_the_decline_of_a_raise` (an old kill under 6Gi and a
  newer one under 4Gi lifted the decline), `a_model_that_the_cli_does_not_know_is_refused_by_name` (`gpt-9` was `new`)
- red: `--test orchestrator -- worker_pod_store::proposals worker_tuning_proposals` on SQLite: `6 passed; 6 failed`:
  `nothing_is_proposed_for_a_project_or_a_coordinator_that_went`, `a_proposal_does_not_outlive_what_goes_at_the_same_moment`,
  `the_successor_is_the_last_of_the_chain` (p2, not p3), `nothing_is_proposed_for_a_deleted_project_or_by_a_removed_coordinator` (it was open),
  `a_newer_proposal_replaces_the_open_one_of_any_coordinator` (the middle one was named), `a_proposal_is_refused_at_once_and_says_why` (the model)
- the locks count on PostgreSQL only, since SQLite has one writer. There, without the lock in `propose`, `open_of` or `lock_deletion_in`, each
  taken away alone, `a_proposal_does_not_outlive_what_goes_at_the_same_moment` fails: a proposal is stored for a project just taken from its
  coordinator; the open one is not found; the one of the dropped project stays
- green on SQLite and PostgreSQL 16: `worker_pod_store::`, `worker_tuning_proposals`, `worker_tuning_e2e` (36 with the viewer's test)

### Cycle 22: the behaviours of T037, T038, T040, T041 and T043 that had no red

Their tests were written with or after the code (deviation, in the ledger). For each, the code was broken on purpose, its test run and seen to fail, and the
code restored; the assertion that failed is named.

| Behaviour | Broken | Test, and what it saw |
|---|---|---|
| Decline: told once | no message with the end | `a_declined_proposal_needs_newer_evidence`: 0 answers, not 1 |
| Decline: ends once | `end_in` takes one that is not open | `a_proposal_ends_once`: a second end is stored; the late answer in `a_declined_proposal_…` is `declined`, not `already_answered` |
| `declined_before` | `standing` leaves the declines out | `a_declined_proposal_needs_newer_evidence`: the same one is open again; also `a_users_word_counts_…` |
| Refused `busy` while one is applied | no look for `applying`, and it can be replaced | `a_newer_proposal_waits_for_…`: open, with `replaced` |
| Waits for the one that is applied | a wait of 0 seconds | the same: `busy` at once |
| Removal of the project | the proposals are not deleted | `the_proposals_of_a_project_go_with_it`: p1 is there; also `nothing_is_proposed_for_a_deleted_project_…` |
| One open under calls at one moment | `insert_in` always says stored | `calls_at_the_same_moment_leave_one_open`: 4 stored, not 1 |
| Audit: proposed | no entry | `a_proposal_is_a_question_…`: 0 entries |
| Audit: replaced | no entry | `a_newer_proposal_replaces_…`: 0, not 2 (this assertion is new) |
| Audit: declined | no entry | `a_declined_proposal_…`: `proposed, proposed` |
| Audit: withdrawn | another action | `a_proposal_is_withdrawn_…`: 0, not 3 |
| Audit: above the limit | always `false` | `a_proposal_above_the_limit_says_so` |
| Note of at most 2,000 | nine times that | `a_declined_proposal_…`: a note of 2,001 is taken |
| A viewer is refused | the request is a read | `a_viewer_lists_questions_…`: `refused`, not `forbidden` |
| Mark above the limit | not in the answer; not in the question | `a_proposal_above_the_limit_says_so`: `null`, not `8Gi`, for each |
| Only its own is withdrawn | no look at the coordinator | `a_proposal_is_withdrawn_…`: another one withdrew it |
| A worker is refused | `not_found` | `a_proposal_is_refused_…`: not `worker_queue` |
| Refused when the cluster is silent | another code | the same: not `busy` |
| T043, end to end | no message; closed ones are listed as open | `a_proposal_that_the_user_declines_changes_nothing`: 0 answers; `proposals` is not empty |

Without the look for `applying` alone nothing fails: `end_in` does not end such a one, so the call waits all the same.

## M6: confirmation

### Cycle 23: a proposal is checked again, and the patch of a setting (T045, T046, core)

- red: `micold-core --lib worker_tuning::proposal`: `16 passed; 5 failed`, both functions being `todo!`: `a_proposal_holds_while_nothing_changed`,
  `a_proposal_is_outdated_by_another_old_value`, `a_proposal_is_outdated_by_a_limit_that_leaves_its_value_out`,
  `a_removal_is_outdated_when_the_template_grew`, `a_patch_has_the_setting_and_the_changes_and_nothing_else`
- green: 86 `worker_` tests of core

### Cycle 24: the write, its faults, the confirm path and the end-to-end case (T044, T045, T047, T048; all tests before the code)

- red: `--test orchestrator -- worker_pod_store::changes worker_tuning_write worker_tuning_e2e` on SQLite: `3 passed; 17 failed`: the six of the
  store (`todo!`), the ten of `worker_tuning_write` and `a_proposal_that_the_user_confirms_is_in_the_projects_resource` (`confirm` was refused `not_yet`).
  The three that passed are of M3 to M5
- green on SQLite and PostgreSQL 16: `worker_pod_store worker_tuning store_migrations` (114)
- the tests of the `kube` adapter (the fence, and which status means "nothing was written") were not run before their code; see cycle 25

### Cycle 25: what a `todo!` cannot show

`a_value_that_lands_after_its_project_was_deleted_goes_too` was written after the code that it tests. So for it, for the adapter and for the tests whose
red was only a `todo!`, the code was broken on purpose, the test seen to fail and the code restored:

| Broken | Test, and what it saw |
|---|---|
| no fence before a write is given up | `a_write_with_an_unknown_end_is_settled`: the late write lands (`Ok`) |
| the values that landed after the deletion are left | `a_value_that_lands_after_its_project_was_deleted_goes_too`: still there |
| no look at `GoneProjects` | `nothing_is_confirmed_while_the_values_of_the_removed_project_are_there`: another reason |
| no lock of the board in `begin` (PostgreSQL) | `nothing_is_confirmed_for_a_coordinator_that_lost_the_project`: `Yes` |
| `at` of a change does not rise | `a_later_change_is_the_newest_also_within_a_second`: `z`, not `a` |
| `EMPTY` leaves `worker_changes` out | `a_project_with_changes_stays_until_it_is_deleted`: 1 project went |
| status 429 means "refused" | `kube_worker_settings_tell_absent_from_not_read` |
| a given-up proposal of a removed coordinator is left open | `a_proposal_that_is_given_up_goes_with_its_coordinator` (written after the code): never `withdrawn` |

### Cycle 26: the findings of review A round 1 (tests before the code)

- red: `a_write_that_is_answered_with_a_conflict_is_settled`: `outdated`, "memory is 8Gi now, no longer 6Gi", for a write that landed and was answered 409 (A1);
  `a_project_that_is_gone_again_meanwhile_is_not_done`: `holds` is false (A2); `kube_worker_settings_tell_absent_from_not_read`: `Err(NotFound)` for a create (A3)
- green: `--lib` (`projects_store`, `coordination`, `provisioning`: 151), `--test main` (54), `--test crd_provisioner` (21), `--test orchestrator worker_tuning` (49, SQLite)
- the half of the first test where something else overtakes the write (`Fault::Overtaken`) was not seen red by itself: the old code did that right

## M7: changes, revert, model and effort

### Cycle 27: the choice of a start, the mark in force, the wire and the tools (core; tests before the code)

- red: `micold-core --lib worker_settings`, `choice` being a stub without the confirmed values: `20 passed; 2 failed`:
  `a_start_takes_the_projects_value…` (`haiku`, `low`, not `opus`, `low`), `a_start_that_names_another…` (`Ok`)
- red: `--lib -- worker_ client_api::diff client_api::classify proposal`: `107 passed; 4 failed`: `a_change_stands_while_the_cluster_has_what_it_wrote`,
  `a_value_has_the_form_of_its_setting` (the effort `huge` was `new`), `every_kind_is_classified…`, `a_change_of_the_workers_settings_reaches_a_follower`
  (an empty diff)
- red: `--lib -- worker_ client_api:: proposal mcp::tools`: `220 passed; 1 failed`: `a_confirmed_project_value_is_named_by_the_tools_that_start_a_worker`

### Cycle 28: the list, the revert with its faults, the feed and the start (T049 to T054; tests before the code)

- red: `--test orchestrator -- worker_tuning_changes worker_tuning_choice worker_tuning_write messages` (SQLite): `16 failed`: the viewer's test
  (`not_yet`, not `not_found`), the five of `worker_tuning_changes`, the four of `worker_tuning_choice` (each start was taken) and the six of the
  revert in `worker_tuning_write` (`not_yet`), the faults among them
- red after the code was there: `a_change_in_force_is_reverted_to_the_value_before_it`: the model stayed `opus`, since a revert of one setting within the
  second of a change of another one was listed below it; the time of a change now rises within its project, not within its setting
- green on SQLite: `worker_`, `coordinator`, `queue`, `default_models`, `store_migrations` (386); `worker_pod_store` also on PostgreSQL 16

### Cycle 29: the client keeps the mark (T056), the order and the pages of the store

- red: `@micold/protocol` `queue.test`: `1 failed; 6 passed`: the entity `worker_settings` had no counterpart (`TypeError`); green: 476
- `changes_are_paged_and_a_revert_needs_the_one_it_takes_back` (both databases) was written after its code. The red of its order is that of cycle 28
- the end-to-end case `a_change_is_taken_back_and_a_confirmed_model_binds` (T057) was written after the code; what it goes through was broken below

### Cycle 30: what `not_yet` cannot show, and T055

The red of the tests of cycle 28 was the refusal `not_yet` or a start that was taken, and the code of T055 was there since M2. So the code was broken on purpose, the
test seen to fail and the code restored:

| Broken | Test, and what it saw |
|---|---|
| no audit entry of a revert | `a_change_in_force_is_reverted_to_the_value_before_it`, `a_revert_changes_nothing_that_it_cannot_put_back`, `a_revert_with_an_unknown_end_is_settled` (also when a pass settles it): 0, not 1 |
| no look whether the change is in force | the first two, and `a_change_is_reverted_once`: `reverted`, not `not_in_force` |
| no end of a proposal that no longer holds | `an_open_proposal_that_no_longer_holds_is_outdated`: `open` |
| the word for the feed leaves the cluster out | `another_window_hears_that_the_settings_changed`: nothing in 20 seconds. The first form of the test did not see it and was made stricter |
| the values of a project count as none when they are not read | `no_worker_starts_while_the_projects_values_cannot_be_read`: it starts |
| a terminal session needs them | the same: `no_capacity` |
| `create_session` is not held to them | `a_new_prompt_does_not_change_the_model_past_the_project`: not `project_value` |
| `start_task` leaves them out | `a_confirmed_model_binds_the_starts_of_the_project`: `haiku`, `low` |
| the diagnostics leave the source out | the same: `chosen_at_start` |
| the pod's processor is the template's (T055) | `a_confirmed_cpu_value_reaches_the_next_pod`: `100m` |

Not seen red: the refusal of a revert while the values of a removed project are not deleted (`OF_REMOVED` in `try_revert`). The changes go with the project, so only a removal
within the revert reaches it.

### Cycle 31: round 1 of the reviews of M7 (A1/B1 and A2; tests before the code)

- red: `--test orchestrator -- a_replacement_in_a_pod a_start_reads_no_values what_was_seen_of`: `3 failed`:
  `a_replacement_in_a_pod_keeps_the_picks_of_its_worker` (`haiku` and no effort, not `opus` and `high`),
  `a_start_reads_no_values_of_a_project_that_is_not_there` (three objects were asked for, not one: also those of an unknown project and of an unknown
  task) and `what_was_seen_of_a_removed_project_is_forgotten` (the project that was added again had a mark)
- green: `--test orchestrator -- board_sessions worker_ coordinator_calls queue default_models`: `307 passed`

## M8: resize and room

### Cycle 32: the hold in the daemon, its two messages and the capability (T058, T059; tests before the code)

- red, the messages and the functions being stubs: `-p micold-daemon --test hold_resume`: `1 passed; 5 failed`: `a_daemon_holds_from_its_second_start_in_a_pod_when_its_file_says_so`
  (false), `the_resume_waits_for_the_orchestrator` (the fact was absent), `a_hold_and_a_turn_at_the_same_moment_do_not_both_win` (both won),
  `a_turn_that_runs_is_not_held` (`Held`, not `Busy`), `a_held_daemon_begins_no_turn_until_it_may_go_on` (a turn began)
- `a_client_cannot_hold_a_daemon` was never red: the messages were for the link alone from the stub on. The wire tests of the core were written with the messages
- green: `hold_resume` 6, `auto_resume` 20, `sampler` 9, `structured_input` 21
- not tested: input that is typed into a terminal session while the daemon holds

### Cycle 33: the rules of a held daemon and of a resize (core of T060 to T062; tests before the code)

- red, `answer`, `restarts_for` and the two hooks of `step` being stubs: `-p micold-core --test main worker_resize`: `3 passed; 12 failed`: among them
  `a_held_daemon_goes_on_only_when…` (`Wait(NotRead)`, not `Go`), `a_killed_worker_gets_a_new_pod_and_is_told_as_back` (`none`, not `holding`),
  `a_larger_pod_without_room_waits_for_it_and_is_told_once` (`Unreachable`, not `WaitingForRoom`), `a_revert_ends_the_wait_for_room` (`Unreachable`)
- never red: the words of the steps, the reading of the status (both written with the types) and `a_worker_without_such_a_kill_is_left_alone`
- changed on the way: a pod whose size is unknown is not started again. With the first rule its next pod would have been started again, too, without end
- green: `--test main worker_`: 54

### Cycle 34: the driver, the wait for room and the answer to a held daemon (T060 to T062; tests before the code)

- red, the effects doing nothing and nothing being read for the rules: `--test orchestrator -- worker_pods::resize worker_tuning_resume` (SQLite): `10 failed`: nothing was
  `Suspending`, `Held` or `WaitingForRoom` within 20 s, and the held daemon that may go on was not told so. One of the ten,
  `a_restart_waits_for_the_turn_and_leaves_the_others_alone`, failed of a mistake of its own (a unit in place of a session), so its rule was not seen red here; the
  core's `a_restart_waits_for_the_end_of_the_turn` was, in cycle 33
- red: `-p micold-core --lib board::returns`: `a_worker_that_waits_for_room_blocks_its_item`: no mark
- changed on the way, without a red: the count of `ProposalAffects.restarts` uses the rule of the restart (`restarts_for`); its test has two more cases. The words of
  `worker_state` were written with their test. The three columns read back by `a_row_reads_back_as_it_was_written` were green at once, being plumbing
- red after the code was there: `a_proposal_that_the_user_confirms_is_in_the_projects_resource` (M6) held that no instance changes, and now the killed worker's is suspended;
  it says that now, and that the coordinator's is untouched
- `a_worker_that_is_closed_in_between_is_not_left_suspended` was made stricter after it was green in its first form: its daemon is away when the unit is closed

### Cycle 35: the client (T063; tests before the code)

- red: `workerPod.test` and `board.test`: `3 failed; 47 passed`: the cause had no words, in both languages; typecheck: `waiting_for_room` missing in `BLOCK_KEY`
- green: `tests/features/coordination` 306, `@micold/protocol` 476, both typechecks
- the fields `waiting_for_room`, `resize_*` and `resume_held` of the diagnostics are read by the tests of cycle 34, whose red came before those lines

### Cycle 36: end to end (T064; written after the code)

- `a_daemon_that_starts_a_second_time_in_its_pod_waits_for_the_orchestrator` runs the process of the daemon twice in one played pod (its `TMPDIR`, `daemon.toml` and `worker.toml`),
  so the start in `server.rs` is covered, which no other test does. Broken on purpose with `hold_resume = false`: `it resumed in the old pod` (3 starts, not 2); restored
- not tested: a daemon without `worker-hold/1`, input typed into a terminal session while the daemon holds, and the real listener or kubelet (M10)
- found by the whole crate, not by a red: the two pins of the protocol version (133)

### Cycle 37: the findings of reviews A and B of M8, round 1 (tests before the behaviour)

- red (A1, A4, B3): `-p micold-core --test main worker_resize`: `15 passed; 3 failed`: a starting worker's held daemon got `StartSession` and no `Resume`; a pod larger by the
  template gave `WaitingForRoom`; another failure left the row `Unreachable`. Green: 18
- red (A2, A3, A5, A6): `-p micold-daemon --test hold_terminal --test hold_resume`: 4 failed: input typed while the hold ended was dropped, a submission was typed while the
  daemon held, no warning was logged, and a daemon under an older orchestrator went on holding. Green: 10
- red (A1, A4 in the driver): `-p micold-orchestrator --test orchestrator`: `2 passed; 3 failed`: a kept worker's daemon was not released within 20 s, one of a starting worker still
  held when it ran, and the worker of a pod larger by the template was not `unreachable`. Green with `worker_pods::{resize,hold,away}` and `worker_tuning_resume`: 35
- tests only, green at once (B1, B2): a restart of the orchestrator while a row is `Holding`, and the discard of a worker that waits for room
- a unit that is closed while `Holding` is covered in the core only

## M9

### Cycle 38: the client's requests and the mock (tests before the code)

- red: `@micold/protocol` `workerTuning` and `real/workerTuning`: `8 failed; 489 passed`: `answerWorkerProposal is not a function`. Green: 497

### Cycle 39: `ProposalBody` (T066, T068)

- red: `proposalBody.test`: `22 failed`: the card showed the server's subject and its two options. Green: 22
- red on the way: `catalog.test`: a Polish plural with `=0`, and keys with an underscore; both keys changed. `refusal-reasons.test`: `use_the_proposal` had no words listed
- a proposal that left the feed while its answer was under way was lost from the page (`keeps a closed proposal that has left the feed`): held on the page now
- `questionNotifier.test` (a notification has the user's words) was written after its code, which `proposalBody` drove; the title was broken on purpose with `q.subject`: it failed; restored

### Cycle 40: `WorkerSettingsGroup` (T067, T068)

- red: `workerSettings.test`: `12 failed`: no such group. Green: 12

### Cycle 41: Playwright (T069) and `ui-review` (T070)

- red: `worker-tuning.spec.ts`: `6 passed; 3 failed`: `FoldToggle` had no `aria-expanded` on the web (older than #2996, fixed in the kit); the crossing of an answer and a
  newer proposal could not be played, so the mock got `crossNextAnswer`. Green in Chromium: 9. Firefox and WebKit are not installed here: CI runs them
- `ui-review`: clean, five MINOR. Fixed: a card in a card in the viewer's page. Not changed: `FoldToggle` is 30 px as everywhere, four type roles with the card's title as in the other groups,
  the failure line of a request as in `QuestionCard`, one line for an empty list as the plan has it

### Cycle 42: end to end in the browser (T073; written after the code)

- `a_user_confirms_and_reverts_in_the_browser`: a real orchestrator and daemon, the real export, Chromium: 1 passed. Without the answer of the user (the case not confirming) it cannot pass:
  the test reads the two changes and the values from the orchestrator afterwards

### Cycle 43: the findings of review A, round 1 (A1 to A4)

- red: `proposalBody`, `workerSettings`: `7 failed; 33 passed`: the text of an unclear answer stayed once the proposal was open again, also when the feed was ahead of the answer; the buttons stayed after an
  answer or a revert was taken; the text of an unclear revert promised a result and stayed over a later read. Green: 40
- `workerTuning.test` (the server's fixed reasons in the user's language) was written before `reasonText`, but first run with it. It reads the Rust files, so a reason that is worded anew there fails it
- the whole jest run: 3119 passed

## M10

### Cycle 44: the notices of #2995 (T074; tests before the code)

- red: `-p micold-orchestrator --test orchestrator -- a_kill_ cut_off`: `10 passed; 2 failed`: a kill in a turn was told by `worker_failed` at once (`left: ["worker_failed"]`, `told after 5 s`),
  and `worker_interrupted` came beside it without the reason
- red on the way: the same two after the first code: the unit supervision sees a session every five seconds, and the tests did not wait for it
- green: `worker_` of the suite 250, `--lib coordination::{unit_supervision,worker}` 46, core `coordination::` 341
- the unit tests in the core (`an_end_that_cuts_off_a_turn_waits_for_the_message_of_that_turn`) and of the supervisor (`a_turn_cut_off_by_a_failure_names_it_and_a_later_spell_does_not`) were written with the code

### Cycle 45: cut off by the kill before a resize (T075; test only)

- `a_worker_cut_off_by_a_kill_is_told_as_interrupted_once_it_has_its_larger_pod` was green at once: M8 and #2995 do it together. Broken on purpose (a cut-off turn is no spell): `it is told: nothing within 20s`; restored

### Cycle 46: a known secret (T078; test before the code)

- red: `a_known_secret_is_in_no_diagnostics_message_proposal_audit_entry_or_log`: `in the inbox`: the user's note of a decline reached the coordinator unmasked, and the store. Green once `decline_proposal` masks it
- the reasons were masked already, by the gateway of the coordinator's calls (#2816)

### Cycle 47: the kind tests (T076, T077; written and compiled, not run: no kind here)

- `tuning::t3` to `t6` have no red and no green yet: the first run is that of the PR with the label `run-e2e`. What they prove was seen without a cluster; each twin failed on a seeded fault, and the code was restored:
- t3, `restarts_for` is never true: `it is Suspending: nothing within 20s`, `it is Holding: nothing within 20s`, `the killed worker is suspended: nothing within 20s`
- t4, `effective_memory` leaves the project's value out: `left: "6Gi", Null, "template"`, `right: "12Gi", "above_limit", "project"`; `needs_evidence`; `left: "6Gi", right: "12Gi"`
- t5, a daemon that holds is always told to go on: `assertion failed: stand.holds(&row)`; `not in the old pod: left: 2, right: 1`
- t6, `may_run` does not look at the deletion time: the gate of the next pod is still shut
- the split of the suite: `ci-plan.test.sh` was red with eight shards where nine are, and `e2e-inventory.test.sh` has a new breach for a shard that does not say its part

### Cycle 48: review round 1 of M10 (A1, A2, A3; tests before the code)

- red: `the_message_of_the_cut_off_turn_waits_for_a_reason_that_comes_late` and `a_failure_told_by_a_read_message_is_not_told_again_when_the_clock_of_the_cluster_is_ahead`: `left: ["worker_interrupted"]`, `right: []`: the message went out before the listener told the end
- the first was green once the message waits for that end; the second was then red for its own reason: `worker_failed` came beside the read message. Green once the message has the failure's time and that is compared
- the unit test of the wait (`a_cut_off_turn_waits_for_the_end_of_its_container_to_be_read`) was written with the code
- green: `worker_` and `cut_off` of the suite 254, `--lib coordination::` 133, clippy of orchestrator and e2e. A2 is a bound of `tuning::t6` and was not run

### Cycle 49: M11, the proof of the CLI and what a credential looks like (T080, T081)

- T080 is an experiment, not a test: its results are in research.md R12
- T081: `access/credential_shape.rs` and its five tests were written together, so there is no red run; the first run that compiled was green (5 passed). Each list has names and values that must pass beside those that must be refused

### Cycle 50: a script and variables are proposed (T082)

- the tests were written with the code (`Setting` had to change first for either to compile), so there is no red run of them. `a_known_secret_is_in_no_diagnostics_message_proposal_audit_entry_or_log` got its case before the code was right: the gateway masks a known secret in the arguments, so a script that holds one would have been proposed with `****` in its place
- green: `--lib coordination::worker text_diff credential_shape` 70, `worker_tuning worker_pod_store` 112

### Cycle 51: the values reach the daemon's file (T083)

- the types of the file and its tests came together, so there is no red run; a `worker.toml` with a wrong type was the case that showed that the hold then goes too
- green: `--lib provisioning worker_settings workload` 80, `--test listener_reconcile` 51, daemon `config_load hold_resume` 22

### Cycle 52: the start-up script runs before a session (T084)

- the runner and its five tests were written together, no red run. `a_session_starts_once_the_start_up_script_has_ended` was red once for a reason of the test (two sessions of one location without `allow_additional_session`)
- green: `--test main worker_startup_script` 5, `--test hold_resume` 8, `--test main` start and hold 25

### Cycle 53: a confirmed variable reaches the session (T085)

- the tests were written with the code, no red run: `a_confirmed_variable_reaches_a_session_and_is_reported_where_the_repository_sets_it` and the unit test of `set_by_repository`
- green: daemon `--test session_env` 2, `--test startup_script` 12; core `--lib session_env env_include worker_report` 27; clippy of core and daemon with all targets

### Cycle 54: how the script and the variables went (T086, T087)

- red: the three tests of T086 in `worker_tuning_script.rs` failed before the orchestrator read the report (nothing told). The test of T087 was written with the code, no red run
- `a_failed_script_...` and `the_newest_report_...` failed once each for a race of the test: which of two workers is looked at first, and two reads around one change
- green: `worker_tuning_script` 4, three times

### Cycle 55: from the confirmation to the session (T088)

- the parts were there, so the test had no red run for the product; it failed once on a process of the pod before
- green: `worker_tuning_e2e` 7

### Cycle 56: review round 1 of M11, what a script prints (F1, F2; tests before the code)

- red: `no_cut_leaves_a_part_of_a_word` (`left: "éé…"`, `right: ""`), `a_known_secret_across_a_cut_leaves_no_part` (the end of the secret in the tail), `a_printed_private_key_is_not_in_the_output` (the body in the tail)
- green: both cuts drop the word they fall in; the output is scrubbed per stream with a memory of the open block, and an end without its begin clears what came before it. `worker_startup_script` 7

### Cycle 57: review round 1 of M11, a credential with a sign of a reference in it (F4; tests before the code)

- red: `a_text_is_refused_for_what_it_holds_and_not_for_what_it_refers_to`, at the first new text that has to be refused (`DB_PASSWORD=hunter/22`)
- green: only an expansion, a path from its begin or an address refers; what a value has beside an expansion is judged by itself; after `word: value` a value has to look made up. `access::` and `worker_report` 204

### Cycle 58: review round 1 of M11, the two holds and a start that waits (F3, F5, F7; tests before the code)

- red: `an_answer_without_a_hold_does_not_end_the_wait_for_the_script` (`assertion failed: state.script_runs()`), `a_hold_taken_as_the_script_ends_stays` (`left: 1, right: 0`: one hold of 20,000 was answered and lost), `a_start_that_waits_for_the_script_is_not_held` (`left: Held, right: Busy`), `a_stop_ends_a_start_that_waits_for_the_script` (`the stop does not wait`), `a_session_restored_while_the_start_up_script_runs_shows_as_starting` (`InterruptedResumable`)
- green: each hold ends by itself, in one lock section; a start that waits has a number, which a hold sees and a stop, a delete or a removal takes away; what resumes after the script is a set of its own, shown as starting while something holds. `hold_resume` 12, `hold_terminal` 3, `session_records_restore` 20, `main` 117

### Cycle 59: review round 1 of M11, what the repository sets (F6, F9; tests before the code)

- red: `a_repositorys_settings_are_reported_for_claude_code_only` (`left: Some([NotInEffect { … }])`, `right: Some([])`), `a_confirmed_variable_reaches_a_session_and_is_reported_where_the_repository_sets_it` (`left: Some([])` once a session began elsewhere)
- green: `session_env` 3

### Cycle 60: review round 1 of M11, the size of a coordinator's list, and a revert (F8, F10)

- red: `a_coordinators_list_of_changes_names_a_script_and_does_not_repeat_it` (`left: "echo first\nexit 0"`, `right: "a script of 2 lines"`)
- green: `worker_tuning` 88. The case of the revert in `a_failed_script_is_told_once_per_change_of_the_script` is of behaviour that was there; its fault is in cycle 61

### Cycle 61: review round 1 of M11, the red runs that were not recorded (T081 to T085, T087, T088, and the test-with-code of F7, F10)

These tests were written with or after their code, so what follows proves that each can fail, not that it was first. As in cycle 22, the code was broken on purpose, the test failed for that reason, and the code was restored.

- T081 `the_name_of_a_credential_…` (`PAT` left out): `GH_PAT`. `a_variable_that_the_product_sets_…` (no `_BASE_URL`): `SOME_BASE_URL`, `left: None`. `a_value_with_the_form_…` (nothing is random): `left: None, right: Some(SecretValue)`. `a_plain_variable_passes` (capitals are not asked for): `BUILD_REV`, `left: Some(SecretValue)`. `a_text_is_refused_…` has its red in cycle 57
- T082 `a_text_that_cannot_be_stored_…` (the limit is nine times as large; then: no variable is judged): `left: "new"`, `right: "too_large"`, `"secret_refused"`. `a_refused_value_of_the_cluster_…`: `env:PATH`, `left: "/evil"`. `a_text_is_named_by_its_size_…` (its text is named): `right: "a script of 2 lines"`. `a_patch_of_a_text_…` (another field): `left: … "script"`. `a_text_is_outdated_by_another_old_one` (the value of before is not compared): `Ok(None)`; it stayed green while only the script's own branch was off, since the general one says `outdated` too. `a_change_has_three_lines_around_it_…` (two). `a_script_is_shown_whole_…` (no difference is made): `None` for its lines
- T083 `a_script_and_variables_survive_the_file_…` (no variables): `no entry found for key`. `a_value_of_the_cluster_that_no_worker_can_have_…` (it is not judged): `left: Some("export T=ghp_…")`. `keys_of_a_later_release_…` (the whole error): the text is in it. `a_workers_daemon_reads_the_values_…` (another file name): the default. `a_script_and_variables_reach_the_daemon_with_the_next_pod` (the Secret gets no script): `left: None, right: Some("first\n")`
- T084 `a_script_runs_in_the_home_…` (it runs in `/`): no file `at`. `the_first_line_…` (always `sh`): `Illegal option -o pipefail`. `a_failure_has_its_code_…` (another code): `Some(8)`. `a_script_over_its_time_…` (thirty times the limit): `began.elapsed() < LIMIT`. `the_hold_of_the_script_…` and `a_session_starts_once_…` (nothing waits for the script): `state.script_runs()`, and the message is taken
- T085 `a_confirmed_variable_that_the_repository_sets_…` (another key): `left: [], right: ["env:B"]`. `a_confirmed_variable_reaches_a_session_…` (no session gets it): it is not in the environment
- T086 `a_script_that_failed_is_counted_once_a_run_…` (the last run is not remembered): `left: ([ScriptFailed], [])`. `a_failed_script_is_told_once_per_change_…` (a change forgets nothing) and `a_script_that_was_changed_in_the_cluster_…`: `it is told again: nothing within 20s`. `a_known_secret_…` (the report is not masked): the secret is in the answers
- T087 `the_newest_report_…` (no setting is marked): the mark never comes; the test ends by the rate limit of its own reads, not by its deadline
- T088 `a_confirmed_script_and_variable_reach_…` (no session gets the variables): its process has none. The Secret of the pod is not in this test: `listener_reconcile` has it (T083)
- F7 `a_delete_does_not_wait_for_the_start_up_script` (the delete calls no start off): `it does not wait for the script`
- not broken: `text_diff`'s other four, `a_declined_script_needs_a_newer_failure`, `a_script_and_a_variable_are_proposed_as_they_are`, `the_script_and_each_variable_are_settings_of_their_own`, `a_report_is_optional_on_the_wire_…`, `a_project_without_values_…` and the migration test

### Cycle 62: a start after a stop, both while the script runs (found on the way in F7)

- red: `a_stop_ends_a_start_that_waits_for_the_script`: the session is not `Starting` once the first start was called off, though the second one waits. Green: `hold_resume` 12

## M12

### Cycle 63: review round 2 of M11 (N1 to N3; tests before the code)

- red: `a_restored_session_that_is_stopped_while_the_script_runs_is_not_starting` (`lifecycle: Starting` after the stop); `a_text_is_refused_for_what_it_holds_and_not_for_what_it_refers_to` (`DB_PASSWORD: correcthorse` passed)
- green: who calls a start off also takes the session from those that resume after the script; a colon is prose only after a word before the name; an expansion and `/` begin a path. `session_records_restore` 21, `credential_shape` 5

### Cycle 64: what an addition can hold, and what an added hook may say (T089, T091, T092; tests first, the functions as stubs)

- red: `core/sessions/additions.rs`, 5 of 8: a hook with a good form is `Form(Hook)`; `allowed-tools: Bash` in a skill's header is `None`, not `Permission`; an escaped token in a hook is not `Secret`; `{"decision":"approve"}` passes; half a decision passes
- green: a skill's header is read by a stricter rule than YAML's; a hook and a server are parsed with no unknown key; the output of a hook is built anew from a block, a request to ask and texts. 8

### Cycle 65: the plugin directory and the guard (T089, T091; tests first, the functions as stubs)

- red: `tests/additions.rs`, 6 of 6: no instructions, nothing `not_in_effect` (`left: []`), the guard ends with 0 where the hook ended with 7 or 2
- green: 6. With the pinned CLI 2.1.358 and the directory in that form (by hand, no model): the answer to `initialize` lists `project-additions:tests`, the MCP server and, through `hook-guard`, the `SessionStart` hook wrote their markers, all without a turn

### Cycle 66: a launch gets them (T089, T090; tests first)

- red: `added_instructions_follow_the_role_and_give_way_to_every_other` (the text without them), `each_launch_gets_the_additions_and_the_worktree_stays_clean` (no `--plugin-dir`, the role's text alone)
- green: `structured_args_tests` 9, `mcp_binding_spawn` 24

### Cycle 67: an addition is proposed, stored and given to the worker (T092; tests before the code)

- red, `micold-core`, 5: `only_a_setting_of_the_workers_can_be_changed`, `an_addition_is_proposed_as_it_is_and_gives_no_permission` and `a_patch_of_an_addition_has_the_list_of_its_kind` (`not_supported_yet`), `each_addition_is_a_setting_of_its_own` and `additions_survive_the_file_as_they_are` (`left: []`)
- red, `micold-orchestrator`: `a_confirmed_addition_reaches_the_worker_and_shows_when_it_is_not_in_effect` (`left: "Run them.\nAll of them.\n"`, `right: "a text of 2 lines"`)
- green: `worker_tuning` 89, `listener_reconcile` 52. `the_additions_reach_the_daemon_with_the_next_pod` was written with the code of `WorkerFile::of` in place, whose red is above
- `not_supported_yet` is gone: every setting of FR-006 can be proposed now

### Cycle 68: the end-to-end case of the additions (T093; compiled, not run: no kind here)

- `workers::additions::a1_a_worker_has_each_confirmed_addition` skips without a cluster, so it has no red and no green run yet. What it reads was seen by hand with the pinned CLI (cycle 65): the skill in the answer to `initialize`, and the markers of the hook and the server without a turn

### Cycle 69: the scoped gate of M12

- red: `documentation_is_not_read` (a test literal that is the path of a document), `image_binaries` (`/bin/sh` is not in the image's list, `sh` is); green after both were changed

### Cycle 70: review round 1 of M12, what a credential is in a header, in prose and behind a name (F2, F3, F7; tests first)

- red: `a_text_is_refused_for_what_it_holds_…` (`curl -H 'Authorization: Basic dXNlcjpwYXNz'` passes). The loop stops at its first text, so the new texts ran against the code of before with the check only printed: eight pass that hold a credential (five headers, `${X:-/hunter22x}`, `$HOME/${X:-hunter22}`, `'$ecret/hunter22'`), five are refused that hold none (`Authorization: Bearer ${TOKEN}` and the four texts of F3). The other new texts were judged right before and guard the change
- green: `credential_shape` 5. After a scheme the next word is judged; at the begin of a line a value with a sentence after it, or in a `##` heading, has to look made up; only a plain `$NAME/`, `${NAME}/` or `$(…)/` begins a path

### Cycle 71: review round 1 of M12, additions that are taken or refused (F1, F3, F5; tests first)

- red, 4: `additions_that_name_permission_rules_are_refused` (`"timeout": 0`, `left: None`), `additions_that_change_no_permission_are_taken` (`--header "Authorization: Bearer ${TOKEN}"`, `left: Some(Secret)`), `additions_that_hold_a_credential_are_refused` (`Basic dXNlcjpwYXNz` in an argument, `left: None`), `text_passes_and_what_is_no_whole_decision_does_not` (a mark U+FEFF before the `{` of a later line)
- green: `sessions::additions` 10 with cycle 70

### Cycle 72: review round 1 of M12, the guard and the names of a repository (F1, F4, F6, F8; tests first)

- red, 4: `a_hook_cannot_write_to_the_output_of_the_guard` (the allow is in stdout and stderr; the test takes CAP_SYS_PTRACE from root, the worker's 65532 has none), `a_block_does_not_wait_for_what_the_hook_left_running` (20 s), `a_script_that_cannot_be_read_blocks_nothing` (`left: Some(2)`, `right: Some(1)`), `what_a_repository_has_by_the_name_…` (`skill:bench` and `skill:fmt` are left out)
- green: `additions::` 9
- F4 needs the errors of the hook in a pipe of the guard's too: what it leaves running had the CLI's open

## M13

### Cycle 73: review round 2 of M12, the forms of a header and of a path (N1 to N3; tests first)

- red: `a_text_is_refused_for_what_it_holds_and_not_for_what_it_refers_to`, with the check only printed so that each text ran. Passed, though it holds a credential: `$HOME/${X-hunter22}`, `ApiKey`, `SSWS` and `Splunk` with `a1b2c3d4e5`. Refused, though it holds none: `Bearer <yourApiToken2>`, `Bearer {apiToken2}`, `Basic {{apiToken2}}`, the same in a sentence, `$HOME/${PROFILE}/id_ed25519`. The other new texts guard the change: a mark with a key in it, or with more written on after it, is no placeholder
- green: `credential_shape` 5, `sessions::additions` 8

### Cycle 74: a text is shown whole and as a difference, and the settings say what is in effect (T094; tests first)

- `ui-design` before the code, by its rules (this unit cannot fork a skill): the plan's anchors (plan.md, *7. Client*) hold. New: `FoldToggle` for each long part, `PlainText` on `surfaceContainer` with `shape.small` and `spacing.sm` (R-SHAPE-1, R-SPACE-2, R-TYPE-3), the result of the script in words and in the `danger` tone (R-COLOR-4); no nested card (R-CARD-1), no new state
- red, 14: `names the texts, …` (`startup_script` has its own name), `says why a text or a variable is not used, …` (the server's words), the five of `proposalBody` (no part `The change`), the six of `workerSettings` (`set -e` as the value), and of the mock `gives a project a text that it had none of, …` (`Cannot read properties of undefined (reading 'source')`)
- green: client 3251, protocol 498. The type check then showed that a proposal's `diff` has the wire's keys (`old_start`), not those `DiffView` reads; the tests had used the others. They now have the wire's, and `diffFromWire` is shared

### Cycle 75: the texts in a browser (T095)

- written after the code of T094, whose red is cycle 74. On the export of the release before, none of the six new cases can pass: it names a script `startup_script`
- green: Chromium 15 of 15, the case against a real orchestrator is skipped here. Playwright on main asks for a newer Chromium than the installed one, so a config outside the repository names the installed one. Firefox and WebKit run in CI with `run-e2e`
- `ui-review` by its steps (no fork here): lint clean; the proposal and the settings looked at wide and on a phone, light and dark; no finding. The difference wraps in the 340 px column and does not widen the page

### Cycle 76: what a coordinator is told, and the guide (T096)

- `.claude/skills/coordinator/` is not on main any more (#3086): FR-036's skill is the role prompt `crates/micold-core/prompts/coordinator.md`
- red: `the_coordinator_prompt_names_every_setting_it_can_propose`, with the prompt of before: `the prompt does not name `memory``. Green: 6
- documents: `documentation-set`, `agent-tools-parent-docs` and `check-doc-set-complete` pass

### Cycle 77: the proof of delivery 2 (T097; compiled, not run: no kind here)

- `workers::additions::a1` is the whole of *Delivery 2* now, so it needs no second coordinator and no second rig. It skips without a cluster, so it has no red and no green run yet; the first run is that of the pull request, with `run-e2e`
- seen by hand: the start-up script of the test writes `first` in a process namespace without a CLI and `late` in one with a process that has `--mcp-config`; the commit of what a repository has works in `sh`; the pinned CLI, signed out, names the repository's `own` and `shared` beside `project-additions:run-tests` in the answer to `initialize`
- the repository's own things are a commit in the worker's worktree before its container starts again: a push to the stand's repository would be there for every later test

### Cycle 78: review round 1 of M13, the Rust part (A1, A2, B1 to B3; tests first)

- A1, A2 red, with the check only printed so that each text ran: 14 texts passed though they hold a credential, among them `Bearer {id}_a1b2c3d4e5f6`, `Basic {user}:hunter22pass`, `Bearer {id}.wJalr…`, `${KEYS[0]:-hunter22x}`, `${!NAME:-hunter22x}` and `$HOME/${!X:-hunter22}`; found beside them, of the same cause: `Bearer <id>a1b2c3d4e5` outside a header and `${NAME:+hunter22x}`. Green: `credential_shape` and `sessions::additions` 15
- B2 red: `the_coordinator_prompt_tells_of_the_list_of_changes` (`newest first` is missing). Green: 7
- B3 red: `a_session_that_waits_for_the_script_in_a_removed_worktree_counts_for_nothing` (`left: (2, 0)`, `right: (1, 0)`). Green: `live_session_counts` 3
- B1: `workers::additions::a1` cannot run here. What it commits was made by its own command and given to the pinned CLI (2.1.358), signed out, in a worktree beside a plugin with a hook and a server: a fresh and a resumed session each leave `added-hook`, `added-server`, `own-hook`, `own-server` and `own-instructions` without a turn; the CLI tells an `InstructionsLoaded` hook that it read `CLAUDE.md`

### Cycle 79: review round 1 of M13, the client part (A3 to A6; tests first)

- `ui-design` by its rules (no fork here): no new component; the text of now is one more `Folded` with `PlainText` as the others (R-CARD-1, R-SHAPE-1, R-TYPE-3), its words in both languages
- red, 6: `shows the whole of a long value that a short one or none takes the place of` and `shows the text of now too when there is no difference to show` (no fold by that name), `makes a character that shows nothing or turns the text visible, …` (U+202E in the text as it is), `tells an empty value from none, …` (an empty line), the two of `workerTuning` (`env:MODE is  now, no longer a` stays as it came)
- red of the server: `a_replaced_removal_is_told_from_the_value_default` (`replaces_removal`: `left: Null`, `right: true`)
- green: client 3255, protocol 498, orchestrator `worker_tuning` 90

### Cycle 80: the first run of `workers::additions::a1` on kind (PR 3103)

- red: `the skill project-additions:run-tests on prov-… did not happen within 60s`. The test asked `open_transcript` with the project's identity; the client API's id of a project is `<daemon>:<identity>`, so each reply was `not_found`, which the wait dropped. The product is right
- seen here with a real orchestrator and a worker's daemon (a probe in `worker_tuning_e2e.rs`, not kept): the identity gives `not_found`, `<daemon>:<identity>` the list of commands. The pinned CLI, signed out, names `own`, `lint` and `project-additions:run-tests` and leaves each mark of the test
- the test asks with the right id, and when it gives up it now shows the last reply and the log of the worker's daemon. No kind here: the next run of the pull request is its proof
- the shard `workers` took 27 min with A1 cut short: the job's limit goes from 35 to 40 min

### Cycle 81: close (tdd-verify)

- `workers::additions::a1` passed on kind in the CI of PR #3103, as did `workers::tuning` t1 to t6
- 13 deliberate mutants, 2 survived: evidence of the same second as a decline, and a kill under more memory than is in force. An assertion for each is in `a_declined_change_needs_something_new` and `only_a_kill_under_less_than_the_value_in_force_starts_a_worker_again`; both are green. The two mutants were not run again
