# Cycle log: memory request apart from the limit (#3110)

Append only, newest last. What stands under *red* was seen before the code was written.

## M1, part A

### Cycle 1: the hashes of today (T001), a characterization

- on the code of before, with no value in the tests: each printed its hash; with those values `cargo test -p micold-core --lib
  an_earlier_release`: `ok. 2 passed`, and `cargo test -p micold-orchestrator --test listener_reconcile unchanged_values`: `ok. 1 passed`

### Cycle 2: two numbers, the setting, the end of a pod, room (T002 to T011)

One red run for all of them: the new fields and functions were there as stubs that behaved as before.

- red: `cargo test -p micold-core --no-fail-fast --lib --test main -- fleet:: worker_resize coordination::`: `FAILED. 703 passed; 14 failed` and
  `FAILED. 19 passed; 2 failed`:
  - T002: `a_memory_limit_above_the_request_reaches_the_settings_of_its_role` (`left: Some("roles.coordinator.memory.limits must equal requests")
    right: None`), `a_memory_limit_below_the_request_is_refused_for_its_role`, `the_pod_has_both_memory_values`,
    `the_hash_follows_image_resources_and_env_but_not_storage`
  - T004: `the_request_in_force_is_the_projects_the_templates_or_the_limit`, `a_memory_request_that_is_no_quantity_is_ignored_with_that_reason`,
    `a_memory_request_changes_the_hash_only_when_it_is_not_the_limit`, `a_patch_has_the_setting_and_the_changes_and_nothing_else`
  - T006: `a_workload_is_made_with_both_memory_values`, `a_changed_memory_request_reaches_only_a_pod_that_is_not_placed`,
    `both_memory_values_are_read_back_from_a_pod`
  - T008: `only_an_eviction_for_want_of_memory_is_told_as_one`, `the_request_of_the_pod_that_ended_is_kept_when_it_is_not_the_limit`
  - T010: `only_a_quota_that_lacks_room_for_the_limit_counts_it`, `a_pod_asks_for_more_by_its_request_and_its_processor`,
    `the_request_and_the_quota_are_read_from_the_status`
- no red, they hold what stays or came with the types: `a_memory_limit_is_written_only_when_it_is_there_and_never_read`,
  `an_object_without_a_memory_request_reads_as_before`, `a_restart_goes_by_the_limit_alone`, the new mark in `a_mark_says_how_the_projects_value_is_used`
- not seen red: `both_memory_values_reach_the_next_pod` (`listener_reconcile.rs`), first run with the code
- unrun: the new case of `chart-listener.test.sh`; helm is not here and its host is not allowed, so CI is its first run. The template
  passes `memory` on as it is, so it is expected to pass without a change
- changed on purpose: `a_template_refuses_out_of_bound_values_and_duplicates` expected the old refusal of a memory limit above the request
- green: `--lib`: `ok. 2175 passed`; `--test main -- daemon_instance_crd worker_resize`: `ok. 34 passed`; `--test listener_reconcile`: `ok. 54 passed`;
  `--test orchestrator -- worker_`: `ok. 264 passed`

## M1, part B

### Cycle 3: the rules, the evidence and the wait, pure (T013, T014, part of T015 to T021)

The new fields and `memory_change` were there as stubs that behaved as before.

- red: `cargo test -p micold-core --no-fail-fast --lib --test main -- coordination:: worker_resize`: `FAILED. 354 passed; 14 failed` and
  `FAILED. 21 passed; 1 failed`: the twelve new tests of a memory request in `proposal.rs` (`left: "busy" right: "out_of_range"` and the like),
  `what_the_daemon_measures_is_kept_with_the_request_of_its_pod` (`left: None right: Some("unknown")`),
  `an_end_names_the_request_and_what_it_was_evicted_for`, `a_wait_for_room_names_what_found_none`
- not seen red: `a_memory_request_says_what_it_follows` (`worker_settings_view.rs`), first run with the code
- green: `ok. 460 passed`, `ok. 35 passed`

### Cycle 4: stores, writes, diagnostics (T015 to T021, T023)

- red: `cargo test -p micold-orchestrator --no-fail-fast --test orchestrator -- worker_ store_migrations kube_`, SQLite and PostgreSQL 16:
  `FAILED. 298 passed; 13 failed`. Twelve are of the behavior: `a_record_is_kept_for_each_memory_request` (`[(None, 4)]`),
  `a_proposal_keeps_what_its_old_request_comes_from`, `a_wait_for_room_names_the_request_or_the_limit_that_a_quota_counts`,
  `an_eviction_for_want_of_memory_is_evidence_with_the_request` (`evicted_for_memory`, not `evicted`), `a_memory_request_is_proposed_beside_the_limit`,
  `a_memory_request_is_changed_and_reverted_apart_from_the_limit`, `another_window_hears_that_the_settings_changed`,
  `a_worker_shows_its_memory_request_beside_its_limit` and four existing ones that now expect the new rows and fields. The thirteenth,
  `the_worker_of_a_deleted_worktree_is_not_revived_by_its_session` (`daemon_unreachable`), is not of this change and passed in the next runs
- no red, they hold what stays: `what_was_stored_before_the_request_keeps_its_meaning`, `a_record_from_before_reads_as_it_was`,
  `a_changed_request_starts_no_worker_again`; the migration and its fixture came with the tests
- not seen red: the strict patch and the dry run (`kube_adapters.rs`): that suite is in the target `main`, which the red run did not name

### Cycle 5: the words for the coordinator (T022)

- red: `the_worker_tools_say_what_each_memory_value_does` (`memory_request is missing`), `a_coordinator_is_told_what_each_memory_value_does`
  (`no line about - memory`)
- green: `--lib`: `ok. 2190 passed`; `--test main`: `1825 passed; 2 failed`, the two of an unreadable settings file, as root (see part A)

### Cycle 6: both values end to end (T024)

- not seen red: `a_request_and_a_larger_limit_are_confirmed_and_the_limit_is_taken_back`, first run with the code
- changed on purpose: tests that found `model` and later settings by their position count one more row

## M1, part C

### Cycle 7: the rows, the card and the words (T026, T028)

- red: `jest workerTuning proposalBody workerSettings`: `31 failed, 76 passed`: the six cases of the next pod's values, the names of the two settings,
  the reasons and the request of a piece of evidence, the cut request, the renamed limit; the settings group did not render at all, for the source
  `memory_limit` had no text
- not seen red: `keeps the memory request beside the limit` (`packages/protocol/tests`): it holds the mock, which was written with it
- green: `306 passed`; all of the client: `3311 passed`, with `questionNotifier` changed on purpose for the new title of a proposal

### Cycle 8: in a browser (T027)

- red, on an export from before the UI: `playwright test worker-tuning`, Chromium: `10 failed, 9 passed`: the new title, `proposal-next-request-*` not found
- green: `18 passed`, and the ninth new one after a fix of the test itself (a viewer's settings have no sections)
- `a_user_confirms_and_reverts_in_the_browser`, real orchestrator and daemon: `1 passed`; not seen red apart from the names above

### Cycle 9: the twins of the kind tests (T030, T031)

T7 and T8 compile and pass clippy; they first run in CI. A fault for each twin:

- the pod is limited to what it requests: `the_pod_has_both_memory_values` (`left: "1073741824" right: "3221225472"`)
- a confirmed request is written as the limit: `a_request_and_a_larger_limit_are_confirmed_and_the_limit_is_taken_back` (the project has no request)
- the request is not in the hash of the values: `a_changed_memory_request_reaches_only_a_pod_that_is_not_placed` (`at once`: no pod is replaced)
- a wait names the limit: `a_wait_for_room_names_the_request_or_the_limit_that_a_quota_counts` (`left: 8Gi right: 6Gi`)

### Cycle 10: after review round 1

- a wait for the room of a limit goes on while no refusal is named (review A, F1). Red:
  `a_wait_for_the_room_of_a_limit_goes_on_while_no_refusal_is_named`: `left: … state: Running … resize: Starting … right: … state: Unreachable …
  resize: WaitingForRoom`. Green: `--test main -- worker_resize`: `ok. 23 passed`
- the strict patch and the dry run, which cycle 4 did not see red (review B, F1). A fault for each, seeded in the finished code of
  `worker_settings.rs`, then `cargo test -p micold-orchestrator --test main -- kube_`, `23 passed; 1 failed` both times:
  - no `validation_strict()`: `kube_worker_settings_are_read_made_patched_at_a_version_and_deleted` (`a cluster that does not know a field says
    so: …/workersettings/project-1?&fieldManager=micold-orchestrator`)
  - no dry run before the create: `a_memory_request_that_the_cluster_would_drop_is_refused` (`kube_adapters.rs:659`, the first request has no
    `dryRun=All`)
  - without the faults: `ok. 24 passed`
- `a_confirmed_and_a_reverted_request_each_end_the_wait_for_room` (review B, F4) confirms and reverts a request for a waiting worker and makes the
  next status of the stored values. It passed at first, since the code was there; with a fault, a wait that a smaller size does not end:
  `it is Starting: nothing within 20s`
- green: `--test orchestrator -- worker_`: `ok. 276 passed`, on SQLite
