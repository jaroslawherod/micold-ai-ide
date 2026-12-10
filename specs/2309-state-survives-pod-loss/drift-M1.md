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

## Round 1 review: exemptions and changes

- `crates/micold-daemon/src/orchestrator/task_book.rs`: `Write::Forget` and `restore_interrupted` (review A F3, F4); `interrupted_again` stays for the existing unit tests.
- T008, earlier messages shown on the recovered session (US1 AS1, FR-008): not a daemon-level test. The daemon keeps no transcript of a conversation it never ran (the CLI owns it), and the history it saves for a session it did run is covered by `structured_saved_history.rs` (#938 M7). `pod_recovery.rs` asserts the messages through `open_transcript` after every step, on the real stack.
- T010, `welcomed()` of `None` (warning, default provider): exempt. Every `Welcome` a daemon sends carries its settings, so the branch cannot be reached on the wire; the test would need a daemon that breaks the protocol.
- T010, the old note forgotten for a generated id and for `hold_location` returning `Ok(None)`: the handover notes are in memory in `HandoverNotes` and not reachable from the test stack's API; the book side (one live row, none pending, none left) is asserted through the store. M3 moves the notes to the store and asserts them there.
- T013: `both_processes_restart_and_the_placements_are_listed_once` in `task_book_persist.rs`.
- T017 late write: a task handed to the daemon after the orchestrator was replaced is asserted listed after the daemon restarts; the mid-turn kill (`kill -TERM 1` on the daemon container while a turn runs; a container's init takes no SIGKILL from inside) and the follow-up prompt check (`--resume <conversation>` in the daemon's processes and the transcript) are CI only (no kind here).
