# Cycle Log: Kubernetes is the only runtime (M4)

Append only. Newest last. Every entry's `red` block is the evidence that the test
existed and failed before the implementation.

## Baseline

- suite: `scripts/build-lock.sh cargo test --workspace` -> 5071 passed, 0 failed, 9 ignored (per tdd-profile.md; not re-run at planning)
- commit: `0d08fe080`
- recorded: cycle 0, before any change

## Cycle 1: U1

- test: `crates/micold-core/src/daemon_config/test_file.rs` `the_default_file_is_a_valid_kubernetes_daemon`
- red: `scripts/build-lock.sh cargo test -p micold-core --lib daemon_config::test_file` -> `panicked at crates/micold-core/src/daemon_config/test_file.rs:45:9` (`errors.is_empty()`: the stub wrote an empty file, `diagnose` returned error findings)
- green: `toml()` returns the fixed `schema = 1` / `[daemon] name, kind = "kubernetes"` text; `cargo test -p micold-core --lib daemon_config::` 164 passed, 0 failed
- refactor: none needed
- notes: the full-suite run is left to CI (autopilot units never run a workspace test run, rules/gate.md); the touched module's tests were run instead.

## Cycle 2: U2

- test: `crates/micold-core/src/daemon_config/test_file.rs` `the_file_carries_the_data_dir_and_idle_stop_a_test_asks_for`
- red: same command -> `left: None` / `right: Some("/tmp/a dir \"quoted\"")` at test_file.rs:70:9
- green: `toml()` writes `data_dir` and `idle_stop` through `toml::Value` (quoting); `cargo test -p micold-core --lib daemon_config::` 165 passed, 0 failed
- refactor: none needed

## Cycle 3: U3 (characterization)

- test: `crates/micold-daemon/tests/daemon_stop.rs` `pid_record_lifecycle` and `stop_running_daemon_ends_endpoint` (the daemon is started with `--config` from `KubernetesTestConfig`)
- mutant: `kind = "kubernetez"` in `KubernetesTestConfig::toml()` (crates/micold-core/src/daemon_config/test_file.rs); `scripts/build-lock.sh cargo test -p micold-daemon --test daemon_stop` -> 0 passed, 2 failed: `panicked at crates/micold-daemon/tests/daemon_stop.rs:98:9: the daemon wrote no record of its own pid to /tmp/.tmpkapvgk/micold/daemon.lock within 20s` (the daemon refuses the file and never starts)
- restored: `git checkout` of test_file.rs, `git diff` empty for it; same command -> 2 passed, 0 failed
- refactor: none (characterization)

## Review A fix: the client-spawn guard (test after)

- test: `crates/micold-core/src/daemon_config/test_file.rs` `a_client_spawn_file_is_never_written_outside_the_test_root` (`should_panic`)
- written with the fix, not before it: review A found that a client-spawned test could write `daemon.toml` into the user's real data dir. A red run would need the guard removed, and then the test itself would overwrite the real file, so no red run was made; the test pins the refusal.
