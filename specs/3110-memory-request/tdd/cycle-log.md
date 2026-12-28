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
