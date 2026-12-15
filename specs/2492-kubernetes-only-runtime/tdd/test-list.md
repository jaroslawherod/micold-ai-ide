---
feature: 2492-kubernetes-only-runtime
scope: M4 only (T025a, T025, T026, T027); other milestones are planned separately
loop: outside-in
profile: .specify/memory/tdd-profile.md
spec_criteria: 2 # FR-009, SC-003 (M4); FR-003 and US2 scenario 1 are context for why the helper exists
planned_at: 0d08fe080
updated_at: 0d08fe080
suite_baseline: green # from tdd-profile.md (5071 passed); not re-run at planning time
---

# Test List: Kubernetes is the only runtime (M4)

## Outer loop: acceptance behaviors

| id  | behavior                                                                                                                                                                                                                         | traces                  | kind    | state   | test |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------- | ------- | ------- | ---- |
| A1  | Every daemon-spawning test not about host/ssh/container kind behaviour starts its daemon with `--config <file>` whose `daemon.kind = "kubernetes"` and stays green; per-crate `cargo test -- --list` counts do not fall | US2, FR-009, SC-003, FR-003 | example | DONE    | counts in removed-tests-m4.md (no crate falls); idle_race, fatal_startup_is_logged excepted to M6 (T025a) |

Acceptance runner: integration level (whole-workspace test run plus before/after `--list` count comparison); no single entry point exists for this chore.

## Inner loop: unit behaviors

### `crates/micold-core` shared test helper (behind `test-support`) -- T025a

| id  | behavior                                                                                                                                                         | traces       | kind             | state   | test |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------ | ---------------- | ------- | ---- |
| U1  | The helper writes a daemon.toml (`schema = 1`, `[daemon] name`, `kind = "kubernetes"`) that `micold_core::daemon_config::diagnose` accepts with no error finding and kind Kubernetes | FR-003, A1   | example          | DONE    | crates/micold-core/src/daemon_config/test_file.rs `the_default_file_is_a_valid_kubernetes_daemon` |
| U2  | The helper carries the options a test asks for (data_dir, idle_stop) into the file, since a kubernetes file defaults idle_stop to "off" and ignores MICOLD_IDLE_STOP | A1           | example          | DONE    | crates/micold-core/src/daemon_config/test_file.rs `the_file_carries_the_data_dir_and_idle_stop_a_test_asks_for` |

### `crates/micold-daemon/tests/daemon_stop.rs` (exemplar spawn test) -- T025a

| id  | behavior                                                                                           | traces | kind             | state   | test |
| --- | -------------------------------------------------------------------------------------------------- | ------ | ---------------- | ------- | ---- |
| U3  | A daemon spawned with the helper's file starts and accepts a connection on its socket             | A1     | characterization | BASELINE | crates/micold-daemon/tests/daemon_stop.rs `pid_record_lifecycle`, `stop_running_daemon_ends_endpoint` |

### K1 tests through sandbox, SSH or provision -- T025, T026

| id  | behavior                                                                                                                                                                              | traces            | kind             | state   | test |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------- | ---------------- | ------- | ---- |
| U4  | The K1 tests that run through sandbox, SSH or provision are listed with `--list` counts per crate; each rewritten one runs without the removed runtime and is still green on the old one | FR-009, SC-003    | characterization | DONE    | inventory and `--list` counts in removed-tests-m4.md |
| U5  | M7 (T038): the client API JSON Schema names no removed runtime: no `sandbox`, no SSH, no `remote_host`, no `host` daemon kind and no container daemon (the startup-script value `once_per_container` stays: a pod daemon's script runs once per container) | US2, FR-007 | example | DONE | `crates/micold-core/tests/client_api_schema.rs` `the_schema_names_no_removed_runtime` |
| U6  | M7 (T038): the web client's Runs scope note says nothing about sandbox state | US2, FR-007 | example | DONE | `apps/client/tests/runs/RunsView.test.tsx` `names no sandbox state in the scope note` |

## Invariants and edge cases still to place

- Per-crate `--list` count differences before/after must each be explained (SC-003); recorded in the PR (T027), not a test.

## Out of scope

- T027 (record before/after counts in the PR): PR text only, no behavior.
- Daemon refusing non-kubernetes kinds (FR-003, US2 scenarios 1 and 3): M6.
- Removing sandbox/, ssh/, provision/ and their tests: M8 to M10.
- Tests that cover only a removed runtime: removed in M8 to M10 with a reason per file, not here.

## Verification commands

Copied from `.specify/memory/tdd-profile.md`:

- Single test: `scripts/build-lock.sh cargo test --test {file} {name} -- --exact`
- File: `scripts/build-lock.sh cargo test --test {file}`
- Full suite: `scripts/build-lock.sh cargo test --workspace`
- Fast subset: `scripts/build-lock.sh cargo test -p micold-core --all-targets`
- Acceptance: `scripts/build-lock.sh cargo test -p micold-core --features sandbox-real-runtime sandbox_real_ -- --test-threads=1`
- Coverage: `mise run coverage-diff`
- Mutation: `mise run mutants-diff`
- Counts: `cargo test -p <crate> -- --list`
