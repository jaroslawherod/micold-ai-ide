# Drift of M1 from its task list

`plan-drift.sh` compares whole paths. The task list writes `core/`, `daemon/`, `orch/`, `orch-tests/` and `client/` for the folders that its
first paragraph names, so it finds neither side of such a path. These are the changed paths that no task names in any form.

| Path | Why |
|---|---|
| `.specify/feature.json` | the feature under work |
| `apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json` | the texts of T028, which names them together |
| `crates/micold-core/src/coordination/board/refused.rs`, `crates/micold-core/src/coordination/board/tests.rs` | the tests of T015; the hold of T018 |
| `crates/micold-core/src/coordination/task_steps/tests.rs`, `crates/micold-core/src/coordination/task_steps/words.rs` | the tests of T003; the words of T017, a file of their own for its size |
| `crates/micold-core/src/coordination/task_flow.rs` | its reader of a JSON document is shared with `task_steps.rs` (T004) |
| `crates/micold-core/tests/protocol_roundtrip.rs`, `crates/micold-core/tests/schema_hash.rs` | the protocol version (T007) |
| `crates/micold-daemon/src/coordination/task_flows/tests.rs`, `crates/micold-daemon/tests/task_flows.rs` | the tests of T005 |
| `crates/micold-daemon/src/fleet/orchestrator_link/dial.rs`, `crates/micold-daemon/src/fleet/orchestrator_link/mod.rs`, `crates/micold-daemon/src/platform/state.rs` | start the push of T009 and give it the flows in use |
| `crates/micold-e2e/src/bin/micold-fake-github.rs`, `crates/micold-e2e/tests/workers/flow.rs` | the fake GitHub of the kind suite skips the review, and its walk reports the pushed commit (T022, D21) |
| `crates/micold-orchestrator/migrations/postgres/0053_task_steps.sql`, `crates/micold-orchestrator/migrations/sqlite/0053_task_steps.sql`, `crates/micold-orchestrator/tests/fixtures/orchestrator/postgres/v0053.sql`, `crates/micold-orchestrator/tests/fixtures/orchestrator/sqlite/v0053.sql` | T010; numbers 50, 51 and 52 went to #2904, #3160 and #2905 on `main` |
| `crates/micold-orchestrator/src/coordination/holds.rs` | its list of all requests has the new one (T012) |
| `crates/micold-orchestrator/src/coordination/messages.rs` | reads the pull requests of a `report_done` before it is stored (T020) |
| `crates/micold-orchestrator/src/coordination/merge_gate.rs`, `crates/micold-orchestrator/src/platform/runtime.rs` | use cases that judge no report say so to the environment they share with those that do (T019) |
| `crates/micold-orchestrator/src/coordination/service.rs`, `crates/micold-orchestrator/src/coordination/queue_store.rs`, `crates/micold-orchestrator/src/coordination/mod.rs`, `crates/micold-orchestrator/src/coordination/operations/mod.rs` | hold and list the new store and the new use cases (T010, T011, T019) |
| `crates/micold-orchestrator/src/coordination/task_flows_store.rs` | the flow without steps that tests start by can be read (T016) |
| `crates/micold-orchestrator/src/fleet/directory.rs`, `crates/micold-orchestrator/src/fleet/link.rs` | the wiring of T011, which names them together |
| `crates/micold-orchestrator/src/coordination/operations/parts_tests.rs`, `crates/micold-orchestrator/tests/orchestrator/board_sessions.rs`, `crates/micold-orchestrator/tests/orchestrator/merge_gate.rs`, `crates/micold-orchestrator/tests/orchestrator/pr_monitors.rs`, `crates/micold-orchestrator/tests/orchestrator/ws_session_token.rs` | existing tests that build a changed type (T018, T019) or a store of flows (T009) |
| `crates/micold-orchestrator/tests/orchestrator/main.rs` | lists the new test files |
| `crates/micold-orchestrator/tests/support/linked_daemon.rs` | the relay can play a daemon without `task-steps/1` and hold a push back (T014) |
| `flow/tests/runner/test_formats.py` | its stand is shared with `test_results.py` (T001) |
| `packages/protocol/schema/client-api.schema.json`, `packages/protocol/src/generated/client-api.ts` | generated (T012, T027) |
| `packages/protocol/tests/vectors/board-scenarios.json` | a started task has `steps` on the board, so the rows of the shared contract have it (T027) |
| `packages/protocol/src/mock/index.ts`, `packages/protocol/tests/api.test.ts`, `packages/protocol/tests/real/taskSteps.test.ts` | the mock of T012 and T027, and the tests of the new request |

## Named in the short form, and changed

- `apps/client/e2e/pseudo.spec.ts`
- `apps/client/e2e/task-steps.spec.ts`
- `apps/client/e2e/visual/screens.ts`
- `apps/client/playwright.real.config.ts`
- `apps/client/src/features/coordination/BoardItem.tsx`
- `apps/client/src/features/coordination/BoardPane.tsx`
- `apps/client/src/features/coordination/RefusedReports.tsx`
- `apps/client/src/features/coordination/StartRefusal.tsx`
- `apps/client/src/features/coordination/TaskSteps.tsx`
- `apps/client/src/features/coordination/stepTexts.tsx`
- `crates/micold-core/src/coordination/board.rs`
- `crates/micold-core/src/coordination/mod.rs`
- `crates/micold-core/src/coordination/pr_monitor.rs`
- `crates/micold-core/src/coordination/task_steps.rs`
- `crates/micold-core/src/coordination/work_order.rs`
- `crates/micold-core/src/platform/client_api/messages.rs`
- `crates/micold-core/src/platform/mcp/errors.rs`
- `crates/micold-core/src/platform/protocol/messages.rs`
- `crates/micold-daemon/src/coordination/task_flows.rs`
- `crates/micold-daemon/src/fleet/orchestrator_link/task_steps.rs`
- `crates/micold-daemon/src/platform/server.rs`
- `crates/micold-daemon/src/platform/task_flows.rs`
- `crates/micold-orchestrator/src/coordination/board.rs`
- `crates/micold-orchestrator/src/coordination/daemons.rs`
- `crates/micold-orchestrator/src/coordination/operations/judge_report.rs`
- `crates/micold-orchestrator/src/coordination/operations/record_steps.rs`
- `crates/micold-orchestrator/src/coordination/operations/report_done.rs`
- `crates/micold-orchestrator/src/coordination/pr_watch.rs`
- `crates/micold-orchestrator/src/coordination/unit_supervision.rs`
- `crates/micold-orchestrator/src/fleet/directory/for_coordination.rs`
- `crates/micold-orchestrator/src/platform/ws.rs`
- `crates/micold-orchestrator/tests/orchestrator/board.rs`
- `crates/micold-orchestrator/tests/orchestrator/flow_steps.rs`
- `crates/micold-orchestrator/tests/orchestrator/flow_steps_e2e.rs`
- `crates/micold-orchestrator/tests/orchestrator/judge_report.rs`
- `packages/protocol/src/api.ts`
- `packages/protocol/src/real/RealOrchestratorApi.ts`

The journals of T001, one for each kind of result: `flow/tests/steps/back-to-plan.json`, `flow/tests/steps/before-results.json`, `flow/tests/steps/did-not-apply-replaced.json`, `flow/tests/steps/did-not-apply.json`, `flow/tests/steps/failed-changes.json`, `flow/tests/steps/failed-cut-off-with-its-session.json`, `flow/tests/steps/failed-cut-off.json`, `flow/tests/steps/failed-exit.json`, `flow/tests/steps/failed-own-words.json`, `flow/tests/steps/failed-review-changed.json`, `flow/tests/steps/passed-uncommitted.json`, `flow/tests/steps/passed.json`, `flow/tests/steps/returned.json`, `flow/tests/steps/stopped-commit-changed.json`, `flow/tests/steps/stopped-could-not-run.json`, `flow/tests/steps/stopped-signal.json`, `flow/tests/steps/stopped-third-failure.json`, `flow/tests/steps/stopped-time-limit.json`, `flow/tests/steps/under-way.json`.

The short forms that the script calls missing: `orch-tests/flow_worker.rs`, `core/coordination/board.rs`, `core/coordination/mod.rs`, `core/coordination/pr_monitor.rs`, `core/coordination/task_steps.rs`, `core/coordination/work_order.rs`, `core/platform/client_api/messages.rs`, `core/platform/mcp/errors.rs`, `core/platform/protocol/messages.rs`, `daemon/coordination/task_flows.rs`, `daemon/fleet/orchestrator_link/task_steps.rs`, `daemon/platform/server.rs`, `daemon/platform/task_flows.rs`, `orch-tests/flow_steps.rs`, `orch-tests/flow_steps_e2e.rs`, `orch-tests/judge_report.rs`, `orch-tests/task_steps_store.rs`, `orch/coordination/board.rs`, `orch/coordination/daemons.rs`, `orch/coordination/operations/judge_report.rs`, `orch/coordination/operations/record_steps.rs`, `orch/coordination/operations/report_done.rs`, `orch/coordination/pr_watch.rs`, `orch/coordination/task_steps_store.rs`, `orch/coordination/unit_supervision.rs`, `orch/fleet/directory/for_coordination.rs`, `orch/platform/ws.rs`, `report_hand_off.rs`, `report_not_ready.rs`.

## Named, and not changed

- `bounce_limit.rs`, `hold_and_first/auto_fix_e2e.rs`, `token_use_e2e.rs`, `worker_pods/done.rs`, `worker_pods/merged.rs` (T022): they get the flow
  that skips the review from the fake GitHub or the stand that they share with the files that changed.
- `crates/micold-e2e/tests/workers/flow/rules.json` (T022): its walk reports after the review already.
- `flow_refusal_e2e.rs`, `data-model.md`, `contracts/steps.md`, `contracts/tools-and-client.md`: a task refers to them.

Found at close (`plan-drift.sh` against `551f5da0d`):

| Path | Why |
|---|---|
| `apps/client/tests/features/coordination/board.test.tsx`, `apps/client/tests/support/taskMenu.ts` | the card's menu has **Steps** (T028): existing tests open it |
| `crates/micold-core/src/platform/client_api/mod.rs`, `crates/micold-core/src/platform/client_api/task_steps.rs` | the types of the new request (T012) |
