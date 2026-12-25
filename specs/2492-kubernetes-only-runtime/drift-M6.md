# Plan drift, M6

T032 to T036 name `daemon_config::Kind`, `daemons.rs`, `settings.rs`, `main.rs` and the user guide. The
kind and the settings block are used in all three crates and in their tests, and the restructure moved
daemon start-up out of `main.rs`. These are the other files.

| Path | Reason |
|---|---|
| .gitattributes | the 027 settings contract shows the removed `daemon` block, so it is no longer a test input but documentation (T035) |
| .github/workflows/ci.yml | the CI job, task, map row, page and Cargo targets of the deleted `sandbox_real_*` daemon suites, as PR #3002 has them; Cargo.toml also has the renamed `pod_git_setup_without_data_dir` (T034) |
| README.md | the removed `daemon` task is replaced by `local-stack` (review A round 1, F5) |
| apps/client/src/features/fleet/DaemonConnections.tsx | a removed kind is shown as "runtime no longer supported" (US5 scenario 1, review B round 1, F1) |
| apps/client/src/i18n/en.json | the text of that line (US5 scenario 1) |
| apps/client/src/i18n/pl.json | the text of that line (US5 scenario 1) |
| apps/client/tests/features/fleet/removedRuntime.test.tsx | the test of that line (US5 scenario 1) |
| crates/micold-orchestrator/tests/pod_unreachable.rs | `daemon.home` applies whatever the image (review A round 1, F3) |
| docs/user-guide/orchestrator-mode.md | the default link socket and the kinds listed (review A round 1, F4) |
| docs/user-guide/web-client.md | the "no longer supported" line (US5 scenario 1) |
| crates/micold-core/src/fleet/announce.rs | `RecordKind`: a stored or announced removed kind is kept by name, so one old row does not make the registry load fail (T033, FR-008) |
| crates/micold-core/src/fleet/endpoint.rs | branches on the removed kinds and the helper with no caller left (T034) |
| crates/micold-core/src/fleet/record.rs | `RecordKind`: a stored or announced removed kind is kept by name, so one old row does not make the registry load fail (T033, FR-008) |
| crates/micold-core/src/fleet/registry.rs | `RecordKind`: a stored or announced removed kind is kept by name, so one old row does not make the registry load fail (T033, FR-008) |
| crates/micold-core/src/fleet/sandbox/placement.rs | branches on the removed kinds and the helper with no caller left (T034) |
| crates/micold-core/src/fleet/store.rs | `RecordKind`: a stored or announced removed kind is kept by name, so one old row does not make the registry load fail (T033, FR-008) |
| crates/micold-core/src/platform/daemon_config/files.rs | `Kind` reduced, the refusal message, `daemon.image` warning and their tests (T034, T035) |
| crates/micold-core/src/platform/daemon_config/mod.rs | `Kind` reduced, the refusal message, `daemon.image` warning and their tests (T034, T035) |
| crates/micold-core/src/platform/daemon_config/resolved.rs | `Kind` reduced, the refusal message, `daemon.image` warning and their tests (T034, T035) |
| crates/micold-core/src/platform/daemon_config/tests.rs | `Kind` reduced, the refusal message, `daemon.image` warning and their tests (T034, T035) |
| crates/micold-core/src/platform/daemon_config/validate.rs | `Kind` reduced, the refusal message, `daemon.image` warning and their tests (T034, T035) |
| crates/micold-core/tests/daemon_state.rs | module list or tests on the kubernetes-only `Kind`, `DaemonRuntime` and settings (T033, T034, T034a, T035) |
| crates/micold-core/tests/daemons_bindings.rs | module list or tests on the kubernetes-only `Kind`, `DaemonRuntime` and settings (T033, T034, T034a, T035) |
| crates/micold-core/tests/daemons_isolation.rs | tests only removed runtimes of the registry, deleted (T034) |
| crates/micold-core/tests/daemons_migration.rs | module list or tests on the kubernetes-only `Kind`, `DaemonRuntime` and settings (T033, T034, T034a, T035) |
| crates/micold-core/tests/daemons_registry.rs | module list or tests on the kubernetes-only `Kind`, `DaemonRuntime` and settings (T033, T034, T034a, T035) |
| crates/micold-core/tests/daemons_ssh.rs | tests only removed runtimes of the registry, deleted (T034) |
| crates/micold-core/tests/daemons_ssh_duplicates.rs | tests only removed runtimes of the registry, deleted (T034) |
| crates/micold-core/tests/fixtures/daemon_config/container.toml | fixture of a removed runtime, deleted with its tests (T034, T035) |
| crates/micold-core/tests/fixtures/daemon_config/host.toml | fixture of a removed runtime, deleted with its tests (T034, T035) |
| crates/micold-core/tests/fixtures/daemon_config/kubernetes.toml | the example drops its ignored `image` line (T035, R5) |
| crates/micold-core/tests/fixtures/daemon_config/ssh.toml | fixture of a removed runtime, deleted with its tests (T034, T035) |
| crates/micold-core/tests/fixtures/daemons/settings_container.json | fixture of a removed runtime, deleted with its tests (T034, T035) |
| crates/micold-core/tests/fixtures/daemons/settings_container_tuned.json | fixture of a removed runtime, deleted with its tests (T034, T035) |
| crates/micold-core/tests/fixtures/daemons/settings_host.json | fixture of a removed runtime, deleted with its tests (T034, T035) |
| crates/micold-core/tests/main.rs | module list or tests on the kubernetes-only `Kind`, `DaemonRuntime` and settings (T033, T034, T034a, T035) |
| crates/micold-core/tests/runtime_variants.rs | module list or tests on the kubernetes-only `Kind`, `DaemonRuntime` and settings (T033, T034, T034a, T035) |
| crates/micold-core/tests/settings_contract_examples.rs | the 027 settings contract shows the removed `daemon` block, so it is no longer a test input but documentation (T035) |
| crates/micold-core/tests/settings_issue_mapping.rs | module list or tests on the kubernetes-only `Kind`, `DaemonRuntime` and settings (T033, T034, T034a, T035) |
| crates/micold-core/tests/settings_refuses_save_over_failed_read.rs | module list or tests on the kubernetes-only `Kind`, `DaemonRuntime` and settings (T033, T034, T034a, T035) |
| crates/micold-core/tests/settings_released_image_migration.rs | tests only the removed read path of the retired image key, deleted (T035) |
| crates/micold-core/tests/settings_retired_image_namespace.rs | tests only the removed read path of the retired image key, deleted (T035) |
| crates/micold-core/tests/settings_roundtrip.rs | module list or tests on the kubernetes-only `Kind`, `DaemonRuntime` and settings (T033, T034, T034a, T035) |
| crates/micold-daemon/Cargo.toml | the CI job, task, map row, page and Cargo targets of the deleted `sandbox_real_*` daemon suites, as PR #3002 has them; Cargo.toml also has the renamed `pod_git_setup_without_data_dir` (T034) |
| crates/micold-daemon/src/access/credential_config.rs | branches, comments or unit tests on the removed kinds; a pod's provisioned file is not edited from the web (T034) |
| crates/micold-daemon/src/access/git_credential.rs | branches, comments or unit tests on the removed kinds; a pod's provisioned file is not edited from the web (T034) |
| crates/micold-daemon/src/access/git_identity.rs | branches, comments or unit tests on the removed kinds; a pod's provisioned file is not edited from the web (T034) |
| crates/micold-daemon/src/fleet/edge/mod.rs | branches, comments or unit tests on the removed kinds; a pod's provisioned file is not edited from the web (T034) |
| crates/micold-daemon/src/fleet/orchestrator_link/mod.rs | branches, comments or unit tests on the removed kinds; a pod's provisioned file is not edited from the web (T034) |
| crates/micold-daemon/src/platform/cli.rs | start-up moved here from `main.rs` in the restructure; the refusals and exit 2 (T032, T034, T035) |
| crates/micold-daemon/src/platform/config_check.rs | start-up moved here from `main.rs` in the restructure; the refusals and exit 2 (T032, T034, T035) |
| crates/micold-daemon/src/platform/config_load.rs | start-up moved here from `main.rs` in the restructure; the refusals and exit 2 (T032, T034, T035) |
| crates/micold-daemon/src/platform/os/unix.rs | branches, comments or unit tests on the removed kinds; a pod's provisioned file is not edited from the web (T034) |
| crates/micold-daemon/src/platform/startup_edit.rs | branches, comments or unit tests on the removed kinds; a pod's provisioned file is not edited from the web (T034) |
| crates/micold-daemon/src/platform/startup_script.rs | branches, comments or unit tests on the removed kinds; a pod's provisioned file is not edited from the web (T034) |
| crates/micold-daemon/src/platform/state.rs | branches, comments or unit tests on the removed kinds; a pod's provisioned file is not edited from the web (T034) |
| crates/micold-daemon/src/sessions/session_extras/egress_tests.rs | branches, comments or unit tests on the removed kinds; a pod's provisioned file is not edited from the web (T034) |
| crates/micold-daemon/src/sessions/session_extras/mod.rs | branches, comments or unit tests on the removed kinds; a pod's provisioned file is not edited from the web (T034) |
| crates/micold-daemon/src/sessions/session_extras/tests.rs | branches, comments or unit tests on the removed kinds; a pod's provisioned file is not edited from the web (T034) |
| crates/micold-daemon/src/sessions/supervisor.rs | branches, comments or unit tests on the removed kinds; a pod's provisioned file is not edited from the web (T034) |
| crates/micold-daemon/src/workspaces/env_allowlist_edit.rs | branches, comments or unit tests on the removed kinds; a pod's provisioned file is not edited from the web (T034) |
| crates/micold-daemon/tests/ai_cli_availability.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-daemon/tests/ai_cli_config.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-daemon/tests/claude_provider_env.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-daemon/tests/config_load.rs | T032: the real binary refuses with exit 2 before it binds |
| crates/micold-daemon/tests/config_projects.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-daemon/tests/config_reload.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-daemon/tests/fatal_startup_is_logged.rs | the two tests M4 left for this milestone, now on kind `kubernetes` (T032, T025a exception) |
| crates/micold-daemon/tests/fixtures/mise-c-crate/Cargo.toml | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/fixtures/mise-c-crate/build.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/fixtures/mise-c-crate/hello.c | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/fixtures/mise-c-crate/mise.toml | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/fixtures/mise-c-crate/src/main.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/gh_shim.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-daemon/tests/git_credential_config.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-daemon/tests/idle_race.rs | the two tests M4 left for this milestone, now on kind `kubernetes` (T032, T025a exception) |
| crates/micold-daemon/tests/mcp/mcp_depth_limit.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-daemon/tests/pod_git_setup_without_data_dir.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-daemon/tests/sandbox_real_ai_cli.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_ai_cli_sessions.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_boundary.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_fingerprint.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_history.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_idle.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_limits.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_mcp.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_mise_setup.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_multi_daemon.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_multi_daemon_container.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_multi_daemon_host.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_no_user_credentials.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_parity.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_provision.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_self_install.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_session_start.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_staleness.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_startup.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_support/daemon_config_delivery.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_support/daemon_config_render.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_support/mod.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_support/standin-cli/failing/bin/cli.sh | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_support/standin-cli/failing/package.json | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_support/standin-cli/good/bin/cli.sh | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_support/standin-cli/good/package.json | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_support/standin-cli/slow/bin/cli.sh | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_support/standin-cli/slow/package.json | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sandbox_real_toolchain_path.rs | starts a daemon of kind `container`, which no longer starts, so it cannot pass; deleted whole (part of T041c pulled forward; PR #3002 for #2998 deletes the same files) |
| crates/micold-daemon/tests/sessions/diagnostics.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-daemon/tests/settings/catalog_adoption.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-daemon/tests/settings/settings_service_write_refuses_failed_read.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-daemon/tests/support/mcp.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-daemon/tests/unwrapped_client.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-orchestrator/src/access/auth_check.rs | uses `RecordKind` or the changed config API (T033, T034) |
| crates/micold-orchestrator/src/fleet/e2e_link.rs | uses `RecordKind` or the changed config API (T033, T034) |
| crates/micold-orchestrator/src/fleet/facts.rs | uses `RecordKind` or the changed config API (T033, T034) |
| crates/micold-orchestrator/src/fleet/registry_store.rs | uses `RecordKind` or the changed config API (T033, T034) |
| crates/micold-orchestrator/src/fleet/watch.rs | uses `RecordKind` or the changed config API (T033, T034) |
| crates/micold-orchestrator/src/platform/runtime.rs | uses `RecordKind` or the changed config API (T033, T034) |
| crates/micold-orchestrator/tests/config_check.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-orchestrator/tests/orchestrator/git_author_fact.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-orchestrator/tests/orchestrator/store_config.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-orchestrator/tests/orchestrator/store_migrations.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-orchestrator/tests/orchestrator/store_slow.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-orchestrator/tests/orchestrator/support.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-orchestrator/tests/orchestrator/ws_daemons.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-orchestrator/tests/orchestrator/ws_env_notice.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-orchestrator/tests/orchestrator/ws_startup.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-orchestrator/tests/orchestrator_dial/host.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-orchestrator/tests/orchestrator_dial/main.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-orchestrator/tests/orchestrator_tls/tls_support.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| crates/micold-orchestrator/tests/support/linked_daemon.rs | test configured or expected a removed kind; now `kubernetes` (T034) |
| deploy/examples/compose/daemon.toml | the orchestrator reads this file and would refuse kind `container` (T034) |
| docs/development/ci-pipeline.md | the CI job, task, map row, page and Cargo targets of the deleted `sandbox_real_*` daemon suites, as PR #3002 has them; Cargo.toml also has the renamed `pod_git_setup_without_data_dir` (T034) |
| docs/user-guide/kubernetes-daemons.md | pointer to the refusal section, or a note that the page describes a removed runtime (T036); the pages go in M12 |
| docs/user-guide/remote-daemon-tailscale.md | pointer to the refusal section, or a note that the page describes a removed runtime (T036); the pages go in M12 |
| docs/user-guide/remote-daemons.md | pointer to the refusal section, or a note that the page describes a removed runtime (T036); the pages go in M12 |
| docs/user-guide/sandboxed-daemon.md | pointer to the refusal section, or a note that the page describes a removed runtime (T036); the pages go in M12 |
| mise.toml | the CI job, task, map row, page and Cargo targets of the deleted `sandbox_real_*` daemon suites, as PR #3002 has them; Cargo.toml also has the renamed `pod_git_setup_without_data_dir` (T034) |
| scripts/ci/ci-e2e-map.txt | the CI job, task, map row, page and Cargo targets of the deleted `sandbox_real_*` daemon suites, as PR #3002 has them; Cargo.toml also has the renamed `pod_git_setup_without_data_dir` (T034) |
| scripts/tests/documentation-set.test.sh | the 027 settings contract shows the removed `daemon` block, so it is no longer a test input but documentation (T035) |
| scripts/tests/retired-env-release.test.sh | starts the release daemon, now with a kubernetes file (T034) |

The contract `contracts/daemon-startup.md` changed in review round 1 (the refusal names the file's path); its
"Subcommands" line belongs to M9.

`MISSING crates/micold-daemon/src/main.rs`: start-up is `platform/cli.rs` since the restructure.
