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

## Cycle 4: U5 (M7, T038/T039)

- test: `crates/micold-core/tests/client_api_schema.rs` `the_schema_names_no_removed_runtime`
- red: `scripts/build-lock.sh cargo test -p micold-core --test main client_api_schema::the_schema_names_no_removed_runtime -- --exact` -> `panicked at crates/micold-core/tests/client_api_schema.rs:113:9: the client API schema still names `ssh``
- green: `DaemonDetail.kind` doc names `kubernetes` as the only runtime; the `editable` docs of `StartupScript` and `DaemonEnvAllowlist` drop "container"; `scripts/api-types.sh` regenerated the schema and TypeScript; `cargo test -p micold-core --test main client_api_` 11 passed, 0 failed
- refactor: test fixtures report `kind` `kubernetes` (messages.rs round-trip, protocol `daemons`/`enrollment` tests, the mock); protocol jest 12 passed
- notes: the full suite is left to CI (rules/gate.md); the client API tests were run instead. Inventory (T037): the client API, orchestrator, web client and protocol package carried no sandbox status, container/SSH daemon creation, image choice or remote-host message; the surface left was these doc strings and fixtures.

## Cycle 5: U6 (M7, T038/T039)

- test: `apps/client/tests/runs/RunsView.test.tsx` `names no sandbox state in the scope note: Kubernetes is the only runtime (#2492 FR-007)`
- red: `pnpm --filter @micold/client test -- tests/runs/RunsView.test.tsx -t "names no sandbox"` -> `Expected pattern: not /sandbox/i` / `Received string: "Lists the sessions the daemon is tracking now. Older sessions and sandbox state are not shown."`
- green: `runs.scope` (en, pl) drops the sandbox clause; `pnpm --filter @micold/client test` then failed only `tests/settings/daemons.test.tsx` (it expected the mock's old `host` kind from cycle 4's fixture change), updated to `kubernetes`; the two files 19 passed, client typecheck green
- refactor: the user guide's Runs note (docs/user-guide/web-client.md) says the same
- notes: the first green run was the whole client suite (2107 passed, 1 failed: the fixture above), not a filter.

## Cycle 6: M6 registry and variants (T033, T034a)

- tests: `crates/micold-core/tests/runtime_variants.rs` `kubernetes_is_the_only_kind_and_runtime` (ignored since M2, un-ignored), `a_registry_of_removed_runtimes_loads_unsupported_and_is_saved_unchanged`, `saved_settings_hold_no_retired_key`
- red: not run as a separate step. They were written with the type change (`Kind` with one variant, `DaemonRuntime::Unsupported`), against which the old source does not compile.
- green: `scripts/dev/build-lock.sh cargo test -p micold-core --test main runtime_variants` 3 passed

## Cycle 7: M6 start-up refusals (T032, mutation after)

- tests: `crates/micold-daemon/tests/config_load.rs` `the_real_binary_refuses_another_or_a_missing_runtime_with_exit_2_before_it_binds`, `the_real_binary_refuses_a_retired_settings_key_with_exit_2_naming_it_and_the_migration`
- written after the source, so proven by a mutant: in `platform/cli.rs` the result of `refuse_retired_settings` ignored and the unsupported-runtime branch disabled; `cargo test -p micold-daemon --test main config_load` -> 16 passed, 2 failed: `left: Some(1)` (exit code 1, not 2) and `the refused daemon left something in its runtime directory: it bound its socket`
- restored: `git checkout`; the same filter passes
- refactor: none

## Cycle 6, mutants added in review round 1 (T033)

Each mutant was applied alone and restored; the unmutated source passes.

- `DaemonRuntime::Unsupported` serialised as `{"kind": kind}` instead of the stored JSON (`fleet/daemons.rs`): `cargo test -p micold-core --test main runtime_variants` -> 2 passed, 1 failed: `a_registry_of_removed_runtimes_loads_unsupported_and_is_saved_unchanged` (the container's `container_name` is lost)
- `RecordKind::from(String)` maps an unknown name to `Kubernetes` (`fleet/record.rs`): `cargo test -p micold-core --lib a_record_of_a_removed_kind` -> `left: false, right: true`; `cargo test -p micold-orchestrator a_row_of_a_removed_runtime` -> `store_migrations::a_row_of_a_removed_runtime_loads_and_keeps_its_kind` failed: `left: "kubernetes", right: "host"`

## Cycle 8: M6 review round 1 fixes

The Rust tests were written with their fixes, so each is proven by putting the fault back.

- `config_load::the_real_binary_starts_on_a_retired_settings_key_when_it_is_about_to_go_stateless`: with the skip in `platform/cli.rs` disabled -> `the daemon exited instead of starting` (status 512, exit code 2)
- `platform::runtime::tests::a_file_without_a_data_dir_leaves_the_users_data_directory` (orchestrator): with the `/var/lib/micold-ai-ide` default back -> `left: Some("/var/lib/micold-ai-ide"), right: None`
- `platform::state::home_fix_tests::a_daemon_takes_the_configured_home_as_its_home` and `pod_unreachable::a_pod_runs_with_the_daemon_home_its_file_sets`: no mutant run; the image condition was the function's parameter, which is gone, so the old source does not compile against them
- `apps/client/tests/features/fleet/removedRuntime.test.tsx`: with `DaemonConnections.tsx` as before the fix -> 3 failed (`Unable to find an element with text: /^host: runtime no longer supported/`), 1 passed; with it, all pass
- the refusal's path: `config_load::the_real_binary_refuses_a_retired_settings_key_...` and `runtime_variants::saved_settings_hold_no_retired_key` expect the path in the message and the command
- `config_load::the_real_binary_refuses_a_retired_settings_key_under_daemon_home`: red with `refuse_retired_settings` before `align_home` (exit code `None`, the daemon started and was killed after 20 s, expected 2); green after moving it below

## Cycle 9: `remote` subcommands gone (T043, M9)

- test: `config_load::the_real_binary_has_no_remote_subcommand` (each of the six exits 2 with the usage line; `--help` names none)
- red: before `fleet/remote.rs` was deleted -> `remote bridge: micold-daemon remote bridge: the daemon did not start accepting on /tmp/micold-0/daemon.sock within 10s`, `left: Some(1) right: Some(2)`
- green: after deleting the module and its branch in `platform/cli.rs`
