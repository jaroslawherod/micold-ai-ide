# Drift of M1 from its task list

Changed, and `plan-drift.sh` finds no task that names it. The first rows are named in a task by one of the short paths of
`tasks.md` (`core/`, `orch/`, `orch-tests/`) or with braces, which the script does not read.

| Path | Why |
|---|---|
| `crates/micold-core/src/coordination/main_ci.rs`, `crates/micold-core/src/coordination/mod.rs` | `core/main_ci.rs` and `core/mod.rs` |
| `crates/micold-orchestrator/src/coordination/main_ci_store.rs`, `crates/micold-orchestrator/src/coordination/main_ci_watch.rs`, `crates/micold-orchestrator/src/coordination/mod.rs`, `crates/micold-orchestrator/src/coordination/pr_watch.rs`, `crates/micold-orchestrator/src/coordination/service.rs` | `orch/main_ci_store.rs`, `orch/main_ci_watch.rs`, `orch/mod.rs`, `orch/pr_watch.rs` and `orch/service.rs` |
| `crates/micold-orchestrator/tests/main_ci.rs`, `crates/micold-orchestrator/tests/orchestrator/main.rs`, `crates/micold-orchestrator/tests/orchestrator/main_ci.rs` | `orch-tests/main_ci.rs`, `orch-tests/orchestrator/main.rs` and `orch-tests/orchestrator/main_ci.rs` |
| `crates/micold-orchestrator/migrations/postgres/0048_main_ci.sql`, `crates/micold-orchestrator/migrations/sqlite/0048_main_ci.sql`, `crates/micold-orchestrator/tests/fixtures/orchestrator/postgres/v0048.sql`, `crates/micold-orchestrator/tests/fixtures/orchestrator/sqlite/v0048.sql` | T003 |
| `crates/micold-core/src/coordination/message.rs`, `crates/micold-orchestrator/src/coordination/messages.rs`, `crates/micold-orchestrator/src/coordination/auto_fix.rs`, `crates/micold-orchestrator/src/coordination/board.rs`, `crates/micold-orchestrator/src/coordination/go_ahead_store.rs`, `crates/micold-orchestrator/src/coordination/operations/auto_start.rs`, `crates/micold-orchestrator/src/coordination/operations/record_parent_input.rs` | `clipped` moved into the core, which cuts the names of an event with it (research R8); the others only import it from there |
| `crates/micold-core/src/review/pull_request.rs` | `percent_encoded` is `pub(crate)` now, for the branch in a query |
| `crates/micold-e2e/src/trackers/fake_github_runs.rs`, `crates/micold-e2e/src/trackers/mod.rs` | the scripted runs of T006 in a file of their own, beside `fake_github.rs` |
| `crates/micold-orchestrator/tests/orchestrator/ws_settings.rs` | its `LogBuffer` is `pub(crate)` now: the tests of the log lines use it |
| `.specify/feature.json` | the feature under work |

Named and not changed: `contracts/events.md`, `data-model.md`, `quickstart.md` and `research.md` (references),
`orch-tests/orchestrator/pr_monitors.rs` and `merge_gate.rs` (they pass as they are, T005), `store_suite.rs` and
`unreported_pr.rs` (patterns to copy).
