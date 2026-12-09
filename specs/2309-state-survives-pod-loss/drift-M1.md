# Plan drift, M1

Recorded for `scripts/autopilot/plan-drift.sh specs/2309-state-survives-pod-loss M1`.

## Changed, not named by a task

- `crates/micold-daemon/Cargo.toml`: a `[[test]]` target for `discover_claude_structured` (T001): the test sets `CLAUDE_CONFIG_DIR`, so it is its own binary, as `every_test_file_is_wired.rs` requires.
- `crates/micold-daemon/migrations/{sqlite,postgres}/0013_task_book.sql` and `tests/fixtures/orchestrator/{sqlite,postgres}/v0013.sql`: the `0013_task_book.sql` files are T003 and the fixtures T002 (the task text writes them as `{sqlite,postgres}/...` braces, which the drift script does not expand).
- `crates/micold-daemon/src/orchestrator/tokens.rs`: the `TokenService` owns the SQL stores, so T014's store attachment adds `task_book` there (the `OnceLock` pattern of `env_notice_store` reaches the book through it).
- `crates/micold-daemon/tests/orchestrator/ws_stateless_restart.rs`: T010 asserts Restart's structured session in the existing Restart test file of the stateless daemon, and shares its helpers with the new `task_book_persist.rs` (T013).
- `scripts/e2e-kind.sh`: the `pod_recovery` test (T017) needs the release with real daemons (`ci/tokens.yaml`), so the script runs the restart suite's `pod_recovery` there with `MICOLD_E2E_DAEMONS=1`; on the plain e2e release it skips.

## Named, not changed

- `ci/no-persistence.yaml`, `contracts/state-files.md`, `db/env_notices.rs`, `singleton.rs`, `secret_scan.rs`, `config.rs`, `ops.rs`, `every_test_file_is_wired.rs`: read as the pattern or reference, no edit.
- `crates/micold-daemon/tests/orchestrator/store_migrations.rs`: its chain test already requires a fixture per migration (T002), so the new `v0013.sql` fixtures are the test; no edit.
- `link.rs`, `ws_registry_sync.rs`: T014 checked the overlap with PR #2300: `observe_restart` in `task_book.rs` holds the first-seen rule, `link.rs` needed no edit, and `ws_registry_sync.rs` is covered by the existing suite passing.
- `orchestrator.lock`: a runtime file, created by `data_lock.rs`.
