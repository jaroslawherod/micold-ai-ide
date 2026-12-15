# Plan drift, M4

T025a names its work by role ("every daemon-spawning test", "the orchestrator test stores that use
`Kind::Host`") rather than by path; these are the files it covers.

| Path | Reason |
|---|---|
| crates/micold-core/src/daemon_config/test_file.rs | T025a's shared helper (`KubernetesTestConfig`), with its own unit tests (U1, U2) and the review A guard `write_for_client_spawn` |
| crates/micold-core/src/daemon_config/mod.rs | declares the helper module behind `cfg(any(test, feature = "test-support"))` (T025a) |
| crates/micold-core/src/orchestrator/store.rs | test stores that recorded `Kind::Host` now record `Kind::Kubernetes` (T025a) |
| crates/micold-core/tests/daemons_bindings.rs | core K1 tests rewritten off the removed runtimes (T026; inventory in removed-tests-m4.md) |
| crates/micold-core/tests/daemons_kube.rs | core K1 tests rewritten off the removed runtimes (T026; inventory in removed-tests-m4.md) |
| crates/micold-core/tests/daemons_migration.rs | core K1 tests rewritten off the removed runtimes (T026; inventory in removed-tests-m4.md) |
| crates/micold-core/tests/daemons_registry.rs | core K1 tests rewritten off the removed runtimes (T026; inventory in removed-tests-m4.md) |
| crates/micold-daemon/tests/autospawn.rs | client-spawned daemons find a kubernetes `daemon.toml` in their isolated data dir (T025a) |
| crates/micold-daemon/tests/client_restart_input.rs | client-spawned daemons find a kubernetes `daemon.toml` in their isolated data dir (T025a) |
| crates/micold-daemon/tests/spawn_fd_hygiene.rs | client-spawned daemons find a kubernetes `daemon.toml` in their isolated data dir (T025a) |
| crates/micold-daemon/tests/version_mismatch_resolves.rs | client-spawned daemons find a kubernetes `daemon.toml` in their isolated data dir (T025a) |
| crates/micold-daemon/tests/config_wiring.rs | spawn the daemon with `--config` on a kubernetes file (T025a) |
| crates/micold-daemon/tests/daemon_stop.rs | spawn the daemon with `--config` on a kubernetes file (T025a) |
| crates/micold-daemon/tests/history_stop_request.rs | spawn the daemon with `--config` on a kubernetes file (T025a) |
| crates/micold-daemon/tests/idle_stop.rs | spawn the daemon with `--config` on a kubernetes file (T025a) |
| crates/micold-daemon/tests/idle_teardown.rs | spawn the daemon with `--config` on a kubernetes file (T025a) |
| crates/micold-daemon/tests/second_daemon_exits.rs | spawn the daemon with `--config` on a kubernetes file (T025a) |
| crates/micold-daemon/tests/startup_script.rs | spawn the daemon with `--config` on a kubernetes file (T025a) |
| crates/micold-daemon/tests/connection/logging_sink.rs | spawn the daemon with `--config` on a kubernetes file (T025a) |
| crates/micold-daemon/tests/orchestrator/link_and_list.rs | orchestrator test stores and spawned daemons on `kind = "kubernetes"` (T025a) |
| crates/micold-daemon/tests/orchestrator/store_config.rs | orchestrator test stores and spawned daemons on `kind = "kubernetes"` (T025a) |
| crates/micold-daemon/tests/orchestrator/store_suite.rs | orchestrator test stores and spawned daemons on `kind = "kubernetes"` (T025a) |
| crates/micold-daemon/tests/orchestrator/support.rs | orchestrator test stores and spawned daemons on `kind = "kubernetes"` (T025a) |
| crates/micold-daemon/tests/orchestrator/version_mismatch.rs | orchestrator test stores and spawned daemons on `kind = "kubernetes"` (T025a) |
| crates/micold-daemon/tests/orchestrator_dial/process.rs | dial tests' spawned daemons on kubernetes files; K1 SSH-dial coverage moved here (T026) |
| crates/micold-daemon/tests/orchestrator_dial/refused.rs | dial tests' spawned daemons on kubernetes files; K1 SSH-dial coverage moved here (T026) |
| crates/micold-daemon/tests/orchestrator_dial/status.rs | dial tests' spawned daemons on kubernetes files; K1 SSH-dial coverage moved here (T026) |
