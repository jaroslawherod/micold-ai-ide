# Tests removed and added by M8, M9 and M10

FR-009, SC-003. Made from `git diff` of `#[test]` and `#[tokio::test]` functions against `main`; a file
with no change in its test names is not listed. Tests before and after in these files: 733 and 183.

What a removed test covered goes with the removed runtime, except where the kept behaviour has a test
in the "Added" column or here:

- pod sign-in relink (K2): `ai_cli_sign_in.rs`, from `sandbox_credentials.rs` and `kube/credentials.rs`
- clone failure wording (K2): `clone_failure.rs`, from `kube/clone.rs`
- the image reference: `image_ref.rs`, from `sandbox/image.rs`
- a setup run that is stopped, deleted, interrupted, fails or panics: `setup.rs`, without the turn
- `status.json` and its `link` object: `orchestrator_dial/status.rs` and `runtime_status.rs`

| File | Before | After | Removed | Added |
|---|---|---|---|---|
| crates/micold-core/src/fleet/basic_image.rs | 4 | 1 | `a_released_repository_is_released_under_any_tag_or_digest_or_none`, `the_basic_image_a_local_build_and_another_image_are_not_released`, `the_released_repositories_are_the_published_and_the_retired_one` | - |
| crates/micold-core/src/fleet/image_ref.rs | 0 | 6 | - | `a_registry_reference_round_trips`, `a_registry_port_is_not_mistaken_for_a_tag`, `a_bare_name_has_no_registry`, `a_first_segment_without_a_dot_is_part_of_the_repository`, `a_digest_pins_the_reference`, `unparseable_references_are_classified_not_panicked` |
| crates/micold-core/src/fleet/kube/access.rs | 6 | 0 | whole file | - |
| crates/micold-core/src/fleet/kube/classify.rs | 8 | 0 | whole file | - |
| crates/micold-core/src/fleet/kube/clone.rs | 4 | 0 | whole file | - |
| crates/micold-core/src/fleet/kube/credentials.rs | 7 | 0 | whole file | - |
| crates/micold-core/src/fleet/kube/manifest.rs | 25 | 0 | whole file | - |
| crates/micold-core/src/fleet/kube/mod.rs | 1 | 0 | whole file | - |
| crates/micold-core/src/fleet/kube/names.rs | 6 | 0 | whole file | - |
| crates/micold-core/src/fleet/kube/start_tests.rs | 62 | 0 | whole file | - |
| crates/micold-core/src/fleet/kube/test_doubles/cluster.rs | 7 | 0 | whole file | - |
| crates/micold-core/src/fleet/kube_settings.rs | 19 | 17 | `the_default_pod_image_is_the_pinned_basic_image_and_a_given_one_wins`, `a_moving_image_tag_is_flagged_as_the_sandbox_flags_it` | - |
| crates/micold-core/src/fleet/provision/ai_cli.rs | 15 | 0 | whole file | - |
| crates/micold-core/src/fleet/provision/attempt.rs | 3 | 0 | whole file | - |
| crates/micold-core/src/fleet/provision/failure.rs | 6 | 0 | whole file | - |
| crates/micold-core/src/fleet/provision/keys.rs | 6 | 0 | whole file | - |
| crates/micold-core/src/fleet/provision/mod.rs | 32 | 0 | whole file | - |
| crates/micold-core/src/fleet/provision/relay.rs | 4 | 0 | whole file | - |
| crates/micold-core/src/fleet/sandbox/agent_guide.rs | 9 | 0 | whole file | - |
| crates/micold-core/src/fleet/sandbox/dialect/mod.rs | 3 | 0 | whole file | - |
| crates/micold-core/src/fleet/sandbox/dialect/podman.rs | 1 | 0 | whole file | - |
| crates/micold-core/src/fleet/sandbox/exec.rs | 10 | 0 | whole file | - |
| crates/micold-core/src/fleet/sandbox/image.rs | 20 | 0 | whole file | - |
| crates/micold-core/src/fleet/sandbox/mod.rs | 18 | 0 | whole file | - |
| crates/micold-core/src/fleet/sandbox/parse.rs | 14 | 0 | whole file | - |
| crates/micold-core/src/fleet/sandbox/pathmap.rs | 16 | 0 | whole file | - |
| crates/micold-core/src/fleet/sandbox/placement.rs | 10 | 0 | whole file | - |
| crates/micold-core/src/fleet/sandbox/runtime.rs | 11 | 0 | whole file | - |
| crates/micold-core/src/fleet/ssh/argv.rs | 26 | 0 | whole file | - |
| crates/micold-core/src/fleet/ssh/classify.rs | 10 | 0 | whole file | - |
| crates/micold-core/src/fleet/ssh/config_hosts.rs | 8 | 0 | whole file | - |
| crates/micold-core/src/fleet/ssh/mismatch.rs | 12 | 0 | whole file | - |
| crates/micold-core/src/fleet/ssh/provision.rs | 13 | 0 | whole file | - |
| crates/micold-core/src/fleet/ssh/remote_path.rs | 10 | 0 | whole file | - |
| crates/micold-core/src/fleet/ssh/status.rs | 12 | 0 | whole file | - |
| crates/micold-core/src/fleet/ssh/stdio.rs | 1 | 0 | whole file | - |
| crates/micold-core/src/fleet/ssh/target.rs | 8 | 0 | whole file | - |
| crates/micold-core/src/platform/daemon_config/ai_cli.rs | 18 | 14 | `host_config_dir_is_data_dir_ai_id_except_opencodes_data_level`, `host_config_dir_variable_and_sign_in_file_name_cover_only_the_clis_with_a_sign_in`, `preparing_a_host_config_dir_links_the_sign_in_and_leaves_the_original_untouched`, `opencodes_sign_in_lands_one_level_below_the_variable` | - |
| crates/micold-core/src/platform/daemon_config/ai_cli_expiry.rs | 0 | 1 | - | `a_sign_ins_expiry_is_read_per_cli` |
| crates/micold-core/src/platform/daemon_config/ai_cli_seed.rs | 10 | 0 | whole file | - |
| crates/micold-core/src/sessions/ai_cli_sign_in.rs | 1 | 4 | `present_under_names_the_shared_files_found_in_a_home_and_never_their_contents` | `relink_links_the_live_path_to_the_delivered_file`, `relink_run_twice_is_a_no_op`, `relink_skips_a_cli_with_no_delivered_file`, `the_pod_relink_targets_claudes_own_sign_in_directory` |
| crates/micold-core/src/sessions/link/resolve.rs | 13 | 7 | `a_sandboxed_file_link_is_accepted_from_every_name_the_container_answers_to`, `a_sandboxed_path_under_a_shared_location_opens_its_host_path_after_a_confirmation`, `in_a_sandboxed_session_this_machines_names_still_translate`, `a_denied_or_unmounted_sandboxed_path_is_not_reachable`, `a_sandboxed_file_link_outside_every_shared_location_is_not_reachable`, `a_containers_names_are_its_prefix_its_full_id_and_the_name_it_was_created_with` | - |
| crates/micold-core/src/sessions/path_insert/mod.rs | 15 | 4 | `a_project_file_is_inserted_as_its_container_path`, `a_backslash_name_is_quoted_in_bash_form_for_a_sandbox_under_fish`, `the_innermost_project_wins_when_one_sits_inside_another`, `a_windows_mapping_writes_container_separators`, `a_file_outside_every_project_is_refused_and_named`, `a_project_the_container_started_without_is_not_mounted`, `a_symlink_that_leaves_the_project_is_refused`, `a_missing_file_is_judged_by_its_parent`, `a_missing_file_under_a_mapped_project_gets_its_container_path`, `only_the_pasted_folder_of_the_state_directory_is_offered`, `a_mixed_drop_inserts_the_visible_ones_and_names_the_rest` | - |
| crates/micold-core/src/workspaces/clone_failure.rs | 0 | 1 | - | `git_stderr_classifies_as_the_contract_says` |
| crates/micold-core/src/workspaces/project.rs | 3 | 0 | `a_remote_identity_is_kept_verbatim`, `a_remote_identity_is_not_resolved_on_the_local_filesystem`, `a_local_path_is_still_normalised` | - |
| crates/micold-core/tests/daemons_bindings.rs | 14 | 13 | `a_remote_project_is_bound_to_its_own_daemon_whatever_is_stored_or_defaulted` | - |
| crates/micold-core/tests/daemons_kube.rs | 6 | 6 | `the_runtime_is_labelled_startable_and_shows_context_namespace_pod` | `the_runtime_is_labelled_and_startable` |
| crates/micold-core/tests/pod_identity_path_map.rs | 2 | 1 | `a_pod_project_path_maps_to_itself` | - |
| crates/micold-core/tests/protocol_auth.rs | 10 | 10 | `a_fingerprint_mismatch_refuses_a_local_build_and_accepts_a_released_one` | `a_fingerprint_mismatch_is_refused_only_when_a_match_is_required` |
| crates/micold-core/tests/provision_rollback.rs | 4 | 0 | whole file | - |
| crates/micold-core/tests/sandbox_argv.rs | 2 | 0 | whole file | - |
| crates/micold-core/tests/sandbox_capabilities.rs | 7 | 0 | whole file | - |
| crates/micold-core/tests/sandbox_credentials.rs | 31 | 0 | whole file | - |
| crates/micold-core/tests/sandbox_needs_no_runtime.rs | 3 | 0 | whole file | - |
| crates/micold-core/tests/sandbox_parity.rs | 2 | 0 | whole file | - |
| crates/micold-core/tests/sandbox_runtime.rs | 1 | 0 | whole file | - |
| crates/micold-core/tests/sandbox_unmountable.rs | 2 | 0 | whole file | - |
| crates/micold-core/tests/toolchain_path.rs | 21 | 0 | whole file | - |
| crates/micold-daemon/src/fleet/remote.rs | 6 | 0 | whole file | - |
| crates/micold-daemon/src/fleet/runtime_status.rs | 3 | 2 | `a_file_is_believed_only_while_the_endpoint_accepts_and_the_pid_matches` | - |
| crates/micold-daemon/src/platform/state.rs | 43 | 26 | `the_listed_cli_is_offered_and_its_bin_leads_the_spawn_path`, `exactly_the_listed_clis_are_offered_even_when_another_resolves_on_the_path`, `a_missing_or_malformed_file_changes_nothing`, `the_file_is_read_on_each_query`, `a_sandbox_spawn_path_puts_the_home_folders_after_the_offered_bins`, `setup_turn_only_on_a_sandbox_daemon_with_an_offer_of_its_own`, `an_empty_offer_still_adds_the_home_folders`, `install_env_defaults_reach_a_sandbox_spawn_under_the_resolved_home`, `install_env_keeps_a_value_set_by_environment_include`, `install_env_does_not_override_the_daemons_own_environment`, `install_env_none_without_an_offer`, `agent_guide_written_on_a_sandbox_daemon_and_kept_idempotent`, `agent_guide_only_for_offered_clis_and_nothing_without_one`, `agent_guide_a_failed_write_is_not_fatal`, `without_an_offer_the_resolved_path_is_unchanged`, `a_home_copy_of_a_cli_is_not_offered_ahead_and_a_shim_resolves`, `an_offered_cli_missing_from_its_bin_is_not_offered_through_a_home_copy`, `another_daemons_offer_in_a_shared_state_directory_changes_nothing` | `the_resolved_path_is_unchanged_behind_the_gh_shim` |
| crates/micold-daemon/src/sessions/supervisor.rs | 27 | 26 | `env_hygiene_wires_the_git_file_into_every_spawn_whatever_the_data_dir`, `a_container_session_gets_a_utf8_locale_and_a_host_session_does_not`, `a_container_data_dir_sets_lang_and_leaves_tz_and_session_env_to_win` | `env_hygiene_wires_the_git_file_into_every_spawn_of_a_pod`, `hygiene_leaves_the_locale_and_the_time_zone_alone` |
| crates/micold-daemon/src/workspaces/setup.rs | 24 | 19 | `setup_turn_the_waiting_line_goes_to_the_buffer_the_log_and_the_watchers`, `setup_turn_on_a_sandbox_daemon_runs_take_turns_in_the_order_they_asked`, `setup_turn_on_a_host_daemon_runs_overlap`, `setup_turn_stop_setup_on_a_waiting_run_ends_it_at_once_and_it_never_spawns`, `setup_turn_stopping_the_holder_lets_the_first_waiting_run_spawn`, `setup_turn_a_delete_or_a_daemon_stop_ends_a_waiting_run_at_once`, `setup_turn_the_turn_is_released_after_a_failed_a_not_started_and_a_panicking_run`, `setup_turn_is_let_go_when_a_still_running_run_is_forgotten` | `setup_runs_overlap`, `a_stop_a_delete_and_a_daemon_stop_each_end_a_running_run`, `a_failed_a_not_started_and_a_panicking_run_each_write_their_end` |
| crates/micold-daemon/tests/config_load.rs | 20 | 21 | - | `the_real_binary_has_no_remote_subcommand` |
| crates/micold-daemon/tests/remote_hold_link.rs | 1 | 0 | whole file | - |
| crates/micold-daemon/tests/remote_prepare_link.rs | 9 | 0 | whole file | - |
| crates/micold-orchestrator/tests/orchestrator_dial/status.rs | 4 | 2 | `status_json_and_remote_status_carry_the_link_state_and_the_refusal_reason`, `a_daemon_with_no_link_writes_no_link_object` | - |
| crates/micold-orchestrator/tests/pod_home.rs | 0 | 2 | - | `a_pod_keeps_its_home_when_its_file_sets_none_or_the_same`, `a_pod_runs_with_the_daemon_home_its_file_sets` |
| crates/micold-orchestrator/tests/pod_unreachable.rs | 4 | 0 | whole file | - |
