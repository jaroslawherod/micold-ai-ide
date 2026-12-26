# Plan drift, M8 to M10

One PR holds M8, M9 and M10, so this file (and its links `drift-M9.md`, `drift-M10.md`) covers all three.
The tasks name directories at their paths before the restructure (`src/sandbox/` is now
`src/fleet/sandbox/`); every changed file is listed.

Not done as the tasks say:

- T042 and T042a: the feature `sandbox-real-runtime`, the CI jobs `real-runtime-build` and
  `sandbox-runtime`, and `mise run image` and `test-sandbox` stay. Since #2998 they run only
  `sandbox_real_basic_image`, a check of the basic image, which is still published. They go with the
  image in M11 (T050a, T050b).
- T045 and T045a: the feature `ssh-real-runtime`, its job and `test-ssh` were already gone (#2826, #2998).
- T047b: `tests/daemons_kube.rs` stays (see its row).
- So `CLAUDE.md`, `.specify/memory/tdd-profile.md` and `docs/development/ci-pipeline.md` do not change.
- T040 and T048: `check-removed-paths.sh` and `drift-M8.md` are run or cited, not changed.
- `docs/user-guide/sandboxed-daemon.md`, `remote-daemons.md`: what still holds moved to other pages.

| Path | Reason |
|---|---|
| .github/workflows/basic-image.yml | path of `basic_image.rs` |
| .github/workflows/ci.yml | the required-pages check named the deleted guide pages (T041d, T044d) |
| .github/workflows/release.yml | the version step read `sandbox/image.rs`: a release would have failed |
| CONTRIBUTING.md | link to a deleted page (T041d) |
| README.md | link to a deleted page (T041d) |
| crates/micold-core/src/fleet/backoff.rs | comment named `ssh::reconnect` |
| crates/micold-core/src/fleet/basic_image.rs | moved from `sandbox/`: the basic image is still published and checked in CI (T041a) |
| crates/micold-core/src/fleet/connect.rs | `Transport::Ssh`, `DialAddress::Ssh`, `connect_or_start` and `Placement` go; `Loopback` stays, `connect.rs` tests pin the handshake timeout with it (T044a) |
| crates/micold-core/src/fleet/daemons.rs | persisted types that named the removed modules (T041a, T044a) |
| crates/micold-core/src/fleet/endpoint.rs | `guard_runtime_dir` had only `remote prepare-link` as a caller (T044b) |
| crates/micold-core/src/fleet/image_ref.rs | `ImageRef` only, a field of `KubeSettings` (T041a) |
| crates/micold-core/src/fleet/kube/access.rs | deleted with `kube/` (T047b) |
| crates/micold-core/src/fleet/kube/classify.rs | deleted with `kube/` (T047b) |
| crates/micold-core/src/fleet/kube/clone.rs | deleted with `kube/` (T047b) |
| crates/micold-core/src/fleet/kube/credentials.rs | deleted with `kube/` (T047b) |
| crates/micold-core/src/fleet/kube/manifest.rs | deleted with `kube/` (T047b) |
| crates/micold-core/src/fleet/kube/mod.rs | deleted with `kube/` (T047b) |
| crates/micold-core/src/fleet/kube/names.rs | deleted with `kube/` (T047b) |
| crates/micold-core/src/fleet/kube/settings.rs | deleted with `kube/` (T047b) |
| crates/micold-core/src/fleet/kube/start.rs | deleted with `kube/` (T047b) |
| crates/micold-core/src/fleet/kube/start_tests.rs | deleted with `kube/` (T047b) |
| crates/micold-core/src/fleet/kube/test_doubles/cluster.rs | deleted with `kube/` (T047b) |
| crates/micold-core/src/fleet/kube/test_doubles/host.rs | deleted with `kube/` (T047b) |
| crates/micold-core/src/fleet/kube/test_doubles/hostile_host.rs | deleted with `kube/` (T047b) |
| crates/micold-core/src/fleet/kube/test_doubles/mod.rs | deleted with `kube/` (T047b) |
| crates/micold-core/src/fleet/kube_credential.rs | `KubeCredential` and its raw forms, persisted in `KubeSettings` (T047b) |
| crates/micold-core/src/fleet/kube_settings.rs | imports the two files above; `pod_image`, `image_is_moving` and `endpoint` had no caller (T047b) |
| crates/micold-core/src/fleet/link_status.rs | `RemoteStatus` moved here from `ssh/status.rs` as `DaemonStatus`: the daemon still writes `status.json` (T044a) |
| crates/micold-core/src/fleet/mod.rs | module list |
| crates/micold-core/src/fleet/pod_env.rs | comment named `kube::credentials` |
| crates/micold-core/src/fleet/provision/ai_cli.rs | deleted with `provision/` (T047a) |
| crates/micold-core/src/fleet/provision/attempt.rs | deleted with `provision/` (T047a) |
| crates/micold-core/src/fleet/provision/failure.rs | deleted with `provision/` (T047a) |
| crates/micold-core/src/fleet/provision/keys.rs | deleted with `provision/` (T047a) |
| crates/micold-core/src/fleet/provision/mod.rs | deleted with `provision/` (T047a) |
| crates/micold-core/src/fleet/provision/relay.rs | deleted with `provision/` (T047a) |
| crates/micold-core/src/fleet/sandbox/agent_guide.rs | deleted with `sandbox/` (T041a) |
| crates/micold-core/src/fleet/sandbox/dialect/docker.rs | deleted with `sandbox/` (T041a) |
| crates/micold-core/src/fleet/sandbox/dialect/mod.rs | deleted with `sandbox/` (T041a) |
| crates/micold-core/src/fleet/sandbox/dialect/podman.rs | deleted with `sandbox/` (T041a) |
| crates/micold-core/src/fleet/sandbox/exec.rs | deleted with `sandbox/` (T041a) |
| crates/micold-core/src/fleet/sandbox/image.rs | deleted with `sandbox/` (T041a) |
| crates/micold-core/src/fleet/sandbox/mod.rs | deleted with `sandbox/` (T041a) |
| crates/micold-core/src/fleet/sandbox/parse.rs | deleted with `sandbox/` (T041a) |
| crates/micold-core/src/fleet/sandbox/pathmap.rs | deleted with `sandbox/` (T041a) |
| crates/micold-core/src/fleet/sandbox/placement.rs | deleted with `sandbox/` (T041a) |
| crates/micold-core/src/fleet/sandbox/runtime.rs | deleted with `sandbox/` (T041a) |
| crates/micold-core/src/fleet/sandbox/toolchain_path.rs | deleted with `sandbox/` (T041a) |
| crates/micold-core/src/fleet/spawn.rs | comment named `sandbox::argv` |
| crates/micold-core/src/fleet/ssh/argv.rs | deleted with `ssh/` (T044a) |
| crates/micold-core/src/fleet/ssh/classify.rs | deleted with `ssh/` (T044a) |
| crates/micold-core/src/fleet/ssh/config_hosts.rs | deleted with `ssh/` (T044a) |
| crates/micold-core/src/fleet/ssh/mismatch.rs | deleted with `ssh/` (T044a) |
| crates/micold-core/src/fleet/ssh/mod.rs | deleted with `ssh/` (T044a) |
| crates/micold-core/src/fleet/ssh/provision.rs | deleted with `ssh/` (T044a) |
| crates/micold-core/src/fleet/ssh/remote_path.rs | deleted with `ssh/` (T044a) |
| crates/micold-core/src/fleet/ssh/status.rs | deleted with `ssh/` (T044a) |
| crates/micold-core/src/fleet/ssh/stdio.rs | deleted with `ssh/` (T044a) |
| crates/micold-core/src/fleet/ssh/target.rs | deleted with `ssh/` (T044a) |
| crates/micold-core/src/platform/cancel.rs | comment named `provision::attempt` |
| crates/micold-core/src/platform/daemon_config/ai_cli.rs | `prepare_host_config_dir` and its helpers: the host and SSH config dir, no caller since M6 (ledger follow-up) |
| crates/micold-core/src/platform/daemon_config/ai_cli_expiry.rs | `sign_in_expires_at_secs`, the one used function of `ai_cli_seed.rs` |
| crates/micold-core/src/platform/daemon_config/ai_cli_seed.rs | the host and SSH seeding, no caller since M6 (ledger follow-up) |
| crates/micold-core/src/platform/daemon_config/mod.rs | module list |
| crates/micold-core/src/platform/daemon_config/validate.rs | `version_ok` had its other caller in `provision/` |
| crates/micold-core/src/platform/protocol/messages.rs | doc of `CloneFailureWire` named `kube::clone` |
| crates/micold-core/src/platform/protocol/version.rs | comment named `sandbox::image` |
| crates/micold-core/src/sessions/ai_cli_sign_in.rs | `SecretsBase` and `CredentialLayout` go, the pod relink and its tests stay (K2, FR-009) |
| crates/micold-core/src/sessions/link/mod.rs | path map to identity (R4) |
| crates/micold-core/src/sessions/link/resolve.rs | path map to identity (R4) |
| crates/micold-core/src/sessions/path_insert/mod.rs | path map to identity (R4) |
| crates/micold-core/src/workspaces/clone_failure.rs | `CloneFailureWire::classify`, used by the daemon's clone, moved from `kube/clone.rs` (K2, T047b) |
| crates/micold-core/src/workspaces/mod.rs | module list |
| crates/micold-core/src/workspaces/project.rs | `host:path` handling (T044a, FR-017) |
| crates/micold-core/src/workspaces/workspace.rs | `host:path` handling (T044a, FR-017) |
| crates/micold-core/tests/daemons_bindings.rs | the `host:path` binding test goes (T044c) |
| crates/micold-core/tests/daemons_kube.rs | kept although T047b deletes it: it covers the persisted `KubeSettings` entry, which stays |
| crates/micold-core/tests/documentation_is_not_read.rs | allow-list entry of the deleted `agent_guide.rs` |
| crates/micold-core/tests/fixtures/runtime/README.md | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/docker_info.json | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/docker_inspect_container.json | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/docker_inspect_image.json | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/docker_version.json | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/err_daemon_down.txt | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/err_image_not_found.txt | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/err_mount_rejected.txt | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/err_not_installed.txt | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/err_permission_denied.txt | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/err_port_unavailable.txt | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/err_pull_failed.txt | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/err_truncated.json | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/podman_err_mount_rejected.txt | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/podman_err_no_subuid.txt | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/podman_err_permission_denied.txt | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/podman_err_port_unavailable.txt | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/podman_err_service_down.txt | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/podman_err_subuid_range_too_small.txt | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/podman_info.json | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/podman_info_4.9_rootful.json | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/podman_info_4.9_rootless.json | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/podman_info_netavark_1.10_rootful.json | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/podman_inspect_container.json | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/fixtures/runtime/podman_version.json | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/golden/kube/config_map.json | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/golden/kube/pod_spec.json | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/main.rs | module list |
| crates/micold-core/tests/pod_identity_path_map.rs | the path map is identity (R4) |
| crates/micold-core/tests/protocol_auth.rs | `ImageSource` goes; the mismatch rule is tested without it (T041b) |
| crates/micold-core/tests/provision_rollback.rs | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/sandbox_argv.rs | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/sandbox_capabilities.rs | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/sandbox_credentials.rs | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/sandbox_needs_no_runtime.rs | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/sandbox_parity.rs | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/sandbox_real_basic_image.rs | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/sandbox_real_support/mod.rs | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/sandbox_runtime.rs | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/sandbox_unmountable.rs | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-core/tests/toolchain_path.rs | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-daemon/Cargo.toml | test target `remote_hold_link` (T044c) |
| crates/micold-daemon/src/fleet/mod.rs | module list |
| crates/micold-daemon/src/fleet/remote.rs | deleted (T044b) |
| crates/micold-daemon/src/fleet/runtime_status.rs | keeps the writer, loses `read` (T044b) |
| crates/micold-daemon/src/platform/cli.rs | the `remote` branch (T044b) |
| crates/micold-daemon/src/platform/config_watch.rs | import path of `sign_in_expires_at_secs` |
| crates/micold-daemon/src/platform/server.rs | container branches (T041c) |
| crates/micold-daemon/src/platform/state.rs | container branches (T041c) |
| crates/micold-daemon/src/sessions/supervisor.rs | the container `LANG` branch (T041c) |
| crates/micold-daemon/src/workspaces/setup.rs | the setup turn (T041c) |
| crates/micold-daemon/tests/config_load.rs | T043, `the_real_binary_has_no_remote_subcommand` |
| crates/micold-daemon/tests/main.rs | module list |
| crates/micold-daemon/tests/remote_hold_link.rs | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-daemon/tests/remote_prepare_link.rs | deleted: tests and fixtures of a removed module (T041b, T044c, T047b) |
| crates/micold-orchestrator/tests/main.rs | module list |
| crates/micold-orchestrator/tests/orchestrator/no_outbound.rs | its lists named the deleted modules |
| crates/micold-orchestrator/tests/orchestrator_dial/status.rs | the two tests of `remote status` go; the `status.json` tests stay (T044c) |
| crates/micold-orchestrator/tests/orchestrator_tls/main.rs | comment named `remote status` |
| crates/micold-orchestrator/tests/pod_home.rs | the `daemon.home` half of `pod_unreachable.rs`, kept |
| crates/micold-orchestrator/tests/pod_unreachable.rs | proved the container paths unreachable in a pod (T015); the paths are gone |
| docs/README.md | link to a deleted page (T041d) |
| docs/SUMMARY.md | the deleted pages (T041d, T044d) and `enrolling-daemons.md` |
| docs/daemon.md | the sections on the container and SSH daemons and `remote` (T041d, T044d) |
| docs/user-guide/agent-tools.md | links to a deleted page (T041d) |
| docs/user-guide/daemon-configuration.md | links and the SSH forward (T044d) |
| docs/user-guide/enrolling-daemons.md | enrollment, renewal and revoking, kept from `remote-daemons.md` |
| docs/user-guide/kubernetes-daemons.md | "Building projects in the basic image", kept from `sandboxed-daemon.md` |
| docs/user-guide/orchestrator-ca.md | link to `enrolling-daemons.md` |
| docs/user-guide/orchestrator-mode.md | "Work orders from an orchestrator", kept from `remote-daemons.md` |
| docs/user-guide/remote-daemon-tailscale.md | deleted (T044d) |
| docs/user-guide/remote-daemons.md | deleted (T044d) |
| docs/user-guide/sandboxed-daemon.md | deleted (T041d) |
| scripts/basic-image-hash.sh | path of `basic_image.rs` |
| scripts/checks/check-guide-own-image.sh | the own-image example moved to the Kubernetes page |
| scripts/ci/ci-e2e-map.txt | entries of deleted paths; `basic_image.rs` maps to `sandbox` |
| scripts/dev/remote-daemon-tailscale-setup.sh | comment named a deleted page (the script goes in T050b) |
| scripts/tests/basic-image-hash.test.sh | path of `basic_image.rs` |
| scripts/tests/ci-plan.test.sh | case of a deleted path |
| scripts/tests/classify-change.test.sh | case of a deleted path |
| scripts/tests/guide-own-image.test.sh | the own-image example moved to the Kubernetes page |
| scripts/tests/image-smoke.test.sh | one of its three Claude Code pins was in `provision/ai_cli.rs` |
| crates/micold-core/src/fleet/daemon_instance/workload.rs | review fix: the pod gained `LANG`, so `POD_BUILDER_VERSION` is 2 |
| crates/micold-core/src/fleet/provisioning/pod.rs | review fix: pods keep the `LANG=C.UTF-8` default the daemon no longer sets |
| crates/micold-orchestrator/src/fleet/listener/executor.rs | review fix: a template's `LANG` replaces the pod's |
| packaging/sandbox/README.md | review fix: named the deleted `sandbox/image.rs` and its release check |
