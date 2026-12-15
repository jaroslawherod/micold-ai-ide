# Tests that run through sandbox, SSH or provision (M4, T025/T026)

FR-009, SC-003, research R7. Inventory of every test that reaches a runtime this feature removes
(`sandbox/`, `ssh/` with `remote.rs`, `provision/`, `kube/`), found with `grep` for `sandbox_real`,
`ssh_real`, `sandbox::`, `ssh::`, `provision::`, `kube::`, `remote::`, `hostile_host`,
`FakeRuntime`/fake docker/podman, `kube-fake`, `Kind::Container`, `Kind::Ssh` over `crates/*/tests`
and over the `#[cfg(test)]` modules of `crates/*/src` (matches after the module's `cfg(test)`).

Columns: "covers only removed runtime?" is **yes** (a: the file goes with the runtime, reason given)
or **no** (b: a K1/K2 behaviour is in it, named). "action in M4" says what this milestone did: a
test rewritten to run without the runtime, the kept test that already covers the K1 part, or
nothing because no test in the file runs a removed runtime (it only names a removed kind or
imports a kept type through an old path). Counts are `#[test]`/`#[tokio::test]` in the file.

Core integration files are modules of one binary (`crates/micold-core/tests/main.rs`); the daemon's
`config_load`, `pod_unreachable` and `remote_prepare_link` are modules of `crates/micold-daemon/tests/main.rs`.
`sandbox_real_*` and `ssh_real*` targets compile with zero tests unless their feature
(`sandbox-real-runtime`, `ssh-real-runtime`) is on, so they are not in the `--list` counts below.

## micold-core: integration tests

| file | tests (count) | crate | covers only removed runtime? | K1 behaviour covered | action in M4 | reason |
|---|---|---|---|---|---|---|
| tests/sandbox_argv.rs | 12 | micold-core | yes | - | none; removed in M8 | container `run` argument vectors and the container path map |
| tests/sandbox_capabilities.rs | 7 | micold-core | yes | - | none; M8 | container runtime capability detection |
| tests/sandbox_credentials.rs | 32 | micold-core | yes | - | none; M8 | container secret mounts; the K2 sign-in relink it touches is tested in `src/ai_cli_sign_in.rs` (moved in M1) |
| tests/sandbox_detect.rs | 7 | micold-core | yes | - | none; M8 | docker/podman detection |
| tests/sandbox_needs_no_runtime.rs | 3 | micold-core | yes | - | none; M8 | guards that only `sandbox_real_*` targets reach a container runtime |
| tests/sandbox_parity.rs | 11 | micold-core | yes | - | none; M8 | docker vs podman dialect parity |
| tests/sandbox_runtime.rs | 19 | micold-core | yes | - | none; M8 | `CliRuntime` against a recording runner |
| tests/sandbox_state.rs | 23 | micold-core | yes | - | none; M8 | container lifecycle state |
| tests/sandbox_unmountable.rs | 3 | micold-core | yes | - | none; M8 | container bring-up refusing unmountable paths |
| tests/sandbox_real_basic_image.rs | 3 | micold-core | yes | - | none; M8 (feature-gated) | the basic container image's contents |
| tests/sandbox_real_enable.rs | 1 | micold-core | yes | - | none; M8 (feature-gated) | first container enable timing |
| tests/sandbox_real_handshake.rs | 3 | micold-core | yes | - | none; M8 (feature-gated) | client to container over SSH |
| tests/sandbox_real_lifecycle.rs | 8 | micold-core | yes | - | none; M8 (feature-gated) | container network posture and failure lifecycle |
| tests/sandbox_real_storage.rs | 1 | micold-core | yes | - | none; M8 (feature-gated) | container storage capability |
| tests/daemons_isolation.rs | 3 | micold-core | yes | - | none; M8 | two container daemons share nothing; a container placement |
| tests/daemons_ssh.rs | 6 | micold-core | yes | - | none; M9 | SSH daemon registry entries |
| tests/daemons_ssh_duplicates.rs | 5 | micold-core | yes | - | none; M9 | duplicate SSH hosts (`ssh::config_hosts`) |
| tests/toolchain_path.rs | 21 | micold-core | yes | - | none; M8 | `sandbox::toolchain_path`: the `PATH` of an app-owned sandbox; daemon `state.rs` `with_sandbox_env` calls it only when provisioning's `offered.json` exists (provision/, M10). Not in K2: M8/M10 must drop that call site |
| tests/settings_released_image_migration.rs | 11 | micold-core | yes | - | none; M8 | container profile `image` read rules |
| tests/settings_retired_image_namespace.rs | 3 | micold-core | yes | - | none; M8 | container image namespace repair |
| tests/daemons_registry.rs | 22 | micold-core | no | settings: registry name rules (trimmed, case-insensitive unique, ids never reused, rename keeps id) | **rewritten**: those 4 tests now add a `DaemonRuntime::Kubernetes` daemon | the 11 container-only tests (container name/port in use, container fields, `container_ports`, container name length) go in M8; host-singleton and port-picker tests are runtime-free |
| tests/daemons_bindings.rs | 14 | micold-core | no | settings/workspace: a worktree's daemon binding survives registry changes | **rewritten**: the 4 tests that added a container daemon add a kubernetes one; unused container fixture dropped | `a_remote_project_is_bound_to_its_own_daemon...` (SSH `RemoteLocation`) goes in M9 |
| tests/daemons_migration.rs | 7 | micold-core | no | settings migration, removed-git-credential notice (K2 `KubeSettings`) | **rewritten**: `KubeSettings` imported from `kube_settings` (K2 home) | the container-document migration test goes in M8 |
| tests/daemons_kube.rs | 6 | micold-core | no | registry with the kept `DaemonRuntime::Kubernetes` | **rewritten**: `KubeSettings`, `Namespace` imported from `kube_settings` | still imports `kube::names::ResourceNames` and `sandbox::image::ImageRef`: R4 follow-ups (ImageRef moves in M8; ResourceNames with `KubeSettings::endpoint` before M10) |
| tests/protocol_auth.rs | 11 | micold-core | no | protocol: token authentication (`protocol::auth`, handshake refusals) | none needed: the token tests call `protocol::auth` directly | the fingerprint-vs-image-source and argv tests (sandbox image, `sandbox::argv`) go in M8 |
| tests/settings_roundtrip.rs | 46 | micold-core | no | settings persistence | none needed: no test runs a runtime; ~6 tests write the container block (`PlacementKind::LocalSandbox`, budgets, `CredentialShare`) | those reduce to reading old files in M8 (FR-008, K2 `PlacementKind`) |
| tests/settings_refuses_save_over_failed_read.rs | 3 | micold-core | no | settings: no save over a failed read | none needed: `PlacementKind::LocalSandbox` is only the user's distinctive value | import repointed when M8 moves `PlacementKind` (K2) |
| tests/pod_identity_path_map.rs | 2 | micold-core | no | link: a pod's file link opens the path it names | none: written in M1 as the pod identity proof | `sandbox::pathmap::map_for` call replaced when M8 simplifies the path map to the identity (R4) |
| tests/runtime_variants.rs | 2 | micold-core | no | daemon_config: kubernetes is the only kind (FR-005) | none: lists `Kind` variants, runs nothing | one test ignored until M6 |

## micold-core: `#[cfg(test)]` modules

| file | tests (count) | crate | covers only removed runtime? | K1 behaviour covered | action in M4 | reason |
|---|---|---|---|---|---|---|
| src/sandbox/ (14 files) | 175 | micold-core | yes | - | none; M8 | unit tests of the container module; K2 items' tests moved in M1 (`daemon_resources.rs`, `ai_cli_sign_in.rs`) |
| src/ssh/ (10 files) | 108 | micold-core | yes | - | none; M9 | unit tests of the SSH module; K2 tests moved in M1 (`backoff.rs`, `link_status.rs`) |
| src/provision/ (7 files) | 79 | micold-core | yes | - | none; M10 | unit tests of provisioning; `CancelToken` tested in `cancel.rs` (M1) |
| src/kube/ (11 files) | 139 | micold-core | yes | - | none; M10 | client-side kube launching (Q1); `KubeSettings` and `sign_in_dir`/`POD_ENV` tested in `kube_settings.rs`, `pod_env.rs` (M1) |
| src/orchestrator/store.rs | 14 | micold-core | no | orchestrator: daemon store snapshots | **rewritten**: the record fixture's kind `Ssh` -> `Kubernetes` | - |
| src/orchestrator/announce.rs | 15 | micold-core | no | orchestrator: an old announcement still decodes | none: a protocol-70 wire fixture whose kind is `"container"`, no runtime | M6 decides when that kind reads as unsupported (FR-008) |
| src/settings.rs | 31 | micold-core | no | settings | none needed | `an_ssh_entry_leaves_the_block_untouched` is SSH-only: M9 |
| src/endpoint.rs | 10 | micold-core | no | endpoint resolution | none: both loops already include `Kind::Kubernetes` | removed kinds leave the loops in M6 |
| src/path_insert/mod.rs | 15 | micold-core | no | path insertion into a terminal | none needed | `an_unrepresentable_name_is_refused_with_the_file_named` uses `MountSet` (container insert target): M8 (R4) |
| src/kube_settings.rs | 19 | micold-core | no | K2 `KubeSettings` | none | test imports `sandbox::image::ImageRef`: follows the ImageRef move in M8 (R4) |

## micold-daemon: integration tests

| file | tests (count) | crate | covers only removed runtime? | K1 behaviour covered | action in M4 | reason |
|---|---|---|---|---|---|---|
| tests/container_over_ssh_without_data_dir.rs | 1 | micold-daemon | yes | - | none; M8 | a container daemon over SSH |
| tests/remote_prepare_link.rs | 9 | micold-daemon | yes | - | none; M9 | `remote::prepare_link_at` (`remote.rs`) |
| tests/ssh_real/ (6 modules + ssh_real_support/) | 21 | micold-daemon | yes | link dial and reconnect backoff (`ssh_real_link`, `ssh_real_reconnect`) only through an SSH forward | covered by existing tests: `orchestrator_dial` (`refused::a_daemon_refused_every_time_tries_at_most_once_per_capped_delay`, `refused::the_first_redial_after_a_lost_link_comes_after_one_second`), `backoff.rs` `delays_double_from_one_second_and_stop_at_fifteen`, `orchestrator_tls`, `link_renew` | M9 (feature-gated) |
| tests/sandbox_real_provision.rs, _ai_cli.rs, _fingerprint.rs, _boundary.rs, _limits.rs, _staleness.rs, _toolchain_path.rs, _no_user_credentials.rs, _session_start.rs, _mise_setup.rs, _self_install.rs | 13+1+1+1+3+4+1+1+1+1+1 = 28 | micold-daemon | yes | - | none; M8 (feature-gated) | provisioning, image, fingerprint, container boundary/limits/mounts, sandbox `PATH`, hostile-host credentials, container start timing, basic-image toolchains |
| tests/sandbox_real_history.rs | 6 | micold-daemon | no | terminal_history: saved history across a service restart | covered by existing: `history_service_restart` (`a1_a2_after_a_service_restart_a_start_shows_the_lines_one_separator_and_the_new_output` and 2 more), `history_restart_in_run`, `history_periodic_save` | M8 (feature-gated) |
| tests/sandbox_real_idle.rs | 2 | micold-daemon | no | idle.rs: the idle rule | covered by existing: `idle_stop` (`a_daemon_with_nobody_connected_exits_by_itself`, `a_daemon_with_one_client_connected_never_exits`), `idle_teardown`, `idle_race` (still host-kind: its 150 ms window is not a whole-second file window; decided in M6, T032) | M8 |
| tests/sandbox_real_mcp.rs | 1 | micold-daemon | no | mcp: the tool-server binding for a session | covered by existing: `mcp_binding_spawn` `a_claude_session_is_bound_and_answers_whoami_with_its_own_credential` | M8 |
| tests/sandbox_real_ai_cli_sessions.rs | 2 | micold-daemon | no | session records: a conversation survives the service | covered by existing: `auto_resume` `three_running_sessions_resume_with_the_same_ids_after_a_kill`, `session_records_restore` | M8 |
| tests/sandbox_real_parity.rs | 1 | micold-daemon | no | terminal: a session's terminal behaves as unsandboxed | covered by existing: `osc8_passthrough`, `connection` (terminal suite) | M8 |
| tests/sandbox_real_multi_daemon_container.rs, _multi_daemon_host.rs | 2+1 | micold-daemon | no | session start: a session produces output and accepts input | covered by existing: `session_start` `session_start_spawns_and_registers_a_durable_session`, `codex_opencode_start` | M8 |
| tests/sandbox_real_multi_daemon.rs | 1 | micold-daemon | no | a daemon's loss is reported as that daemon's | covered by existing: `orchestrator` (`a_daemon_gone_before_it_reads_welcome_frees_its_id_at_once`, heartbeat suite) | M8 |
| tests/sandbox_real_startup.rs | 2 | micold-daemon | no | startup_script: the start script runs as the daemon's user in its data dir | covered by existing: `startup_script` `nothing_is_accepted_until_the_script_ends_and_it_runs_in_the_data_dir` and 2 more | M8 |
| tests/sandbox_real_support/mod.rs | 1 | micold-daemon | yes | - | none; M8 | container harness self-test |
| tests/config_load.rs (module of tests/main.rs) | 19 | micold-daemon | no | config_load: the file beats the variables | **rewritten**: `every_value_the_file_sets_beats_the_variable_for_it` runs for a `kubernetes` file as well as `container` | `without_a_kind_the_first_default_location...` and the per-kind default-location tests cover host/ssh/sandbox locations only: M6 |
| tests/pod_unreachable.rs (module of tests/main.rs) | 4 | micold-daemon | no | FR-014: container-only paths are unreachable in a pod | none: M2's proof test; imports `STATE_CONTAINER_DIR` to name what must be unreachable | M8 replaces the constant with a literal or drops the case with it (R4) |
| tests/orchestrator/support.rs, link_and_list.rs, version_mismatch.rs | fixture (619 in the binary) | micold-daemon | no | orchestrator: linking, listing, version refusal | **rewritten**: the fake daemon announces `Kind::Kubernetes`; `record["kind"]` and the old-format preamble say `kubernetes` | - |
| tests/orchestrator/no_outbound.rs | 5 | micold-daemon | no | orchestrator: the no-outbound rule | none: `crate::remote::x` is a string fed to the checker | - |
| tests/orchestrator_dial/refused.rs | 5 | micold-daemon | no | link dial backoff (K2 `MAX_DELAY`) | **rewritten**: `MAX_DELAY` from `micold_core::backoff`; the duplicate-link test asserts the first link's kind `kubernetes` and its name | - |
| tests/orchestrator_dial/status.rs | 2 (+2) | micold-daemon | no | link status in `status.json` (K2 `LinkStatusReport`) | **rewritten as twins**: `status_json_carries_the_link_state_and_the_refusal_reason`, `a_daemon_with_no_link_writes_no_link_object_to_status_json` read the file without `remote status`/`RemoteStatus` | the 2 originals also check `remote status` output: M9 |
| tests/settings/catalog_adoption.rs | 23 | micold-daemon | no | settings service leaves client-owned fields alone | none needed: `PlacementKind`, `CredentialShare` are values of the client's fields | import repointed in M8 (K2) |
| tests/settings/settings_service_write_refuses_failed_read.rs | 1 | micold-daemon | no | settings service: no write over a failed read | none needed: `PlacementKind::LocalSandbox` is the marker value | import repointed in M8 (K2) |
| tests/edge_controller.rs | 13 | micold-daemon | no | edge controller | none: false positive, `kube::` is the `kube` client crate, not `micold_core::kube` | - |

## micold-daemon: `#[cfg(test)]` modules

| file | tests (count) | crate | covers only removed runtime? | K1 behaviour covered | action in M4 | reason |
|---|---|---|---|---|---|---|
| src/remote.rs | 6 | micold-daemon | yes | - | none; M9 | `remote` subcommands |
| src/supervisor.rs | 29 | micold-daemon | no | supervisor: a pod session reads the configured git file | none: `a_container_or_pod_session_reads_the_configured_git_file` loops over `Container` and `Kubernetes` | `host_ssh_and_a_daemon_with_no_file_get_nothing...` covers removed kinds: M6/M8 |
| src/state.rs | 38 | micold-daemon | no | gh shim on every daemon kind | none: `the_gh_shim_reaches_every_configured_daemon_kind` includes `Kubernetes` | `agent_guide_written_on_a_sandbox_daemon_and_kept_idempotent` (app-owned sandbox only): M8 |

## Summary

- (a) covers only a removed runtime: 30 table rows (core: 20 integration files incl. 5 `sandbox_real_*`, the `sandbox/`, `ssh/`, `provision/`, `kube/` source modules; daemon: `container_over_ssh_without_data_dir`, `remote_prepare_link`, `ssh_real/`, 11 `sandbox_real_*` files in one row, the harness self-test, `remote.rs`).
- (b) also covers K1/K2: 34 table rows. Rewritten in M4: `daemons_registry`, `daemons_bindings`, `daemons_migration`, `daemons_kube`, `orchestrator/store.rs`, daemon `config_load`, `orchestrator/{support,link_and_list,version_mismatch}`, `orchestrator_dial/refused`, `orchestrator_dial/status` (2 twins). Covered by an existing kept test: 9 `sandbox_real_*` daemon files and the `ssh_real/` link/reconnect part (named above). No change needed (no runtime runs, only a removed kind named or a kept type imported through an old path): the rest.
- No test was deleted.

## Counts

Before: commit `4c27a098f` (already has the 2 `test_file` helper tests), `/tmp/m4-2492/counts-before.txt`.
After: commit `0c7953d30`, `/tmp/m4-2492/counts-after.txt`. Both: `cargo test -p <crate> -- --list`, default features.

| crate | before (TOTAL) | after (TOTAL) | difference |
|---|---|---|---|
| micold-core | 4660 | 4660 | 0 |
| micold-daemon | 3129 | 3131 | +2 |
| micold-e2e | 87 | 87 | 0 |

Per-binary differences (`diff counts-before.txt counts-after.txt`), each with its reason:

| crate | binary | before | after | reason |
|---|---|---|---|---|
| micold-daemon | tests/orchestrator_dial/main.rs | 25 | 27 | the 2 `status.rs` twins (`status_json_carries_the_link_state_and_the_refusal_reason`, `a_daemon_with_no_link_writes_no_link_object_to_status_json`) |

Every other binary is unchanged: the rewrites changed tests in place (same names, same count).
