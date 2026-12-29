# Plan drift, M1

tasks.md writes paths with the aliases `core/`, `orch/`, `orch-tests/` and `client/`, which the script does not expand: every
`MISSING core/…`, `MISSING orch/…` and `MISSING orch-tests/…` is the `UNPLANNED` file of the same name. `MISSING contracts/board.md`,
`MISSING data-model.md` and `MISSING quickstart.md` are read-only references in task text. The files below are named by no task:

| Path | Reason |
|---|---|
| `.specify/feature.json` | Points spec-kit at this feature. |
| `apps/client/src/features/coordination/useWorkerRestarts.ts` | The hook that runs the restart from the card (T033), beside the pane. |
| `apps/client/tests/support/taskMenu.ts` | Shared menu helper of the client tests: takes a card in the new state. |
| `packages/protocol/schema/client-api.schema.json`, `packages/protocol/src/generated/client-api.ts` | Generated from the client API's type of a released task (T015). |
| `packages/protocol/src/mock/index.ts` | The fake backend shows a released task and starts a worker without a pod, as the orchestrator does (T032). |
| `crates/micold-orchestrator/src/platform/runtime.rs` | Wires the new note of a daemon and a session that restarted (T028). |
| `crates/micold-orchestrator/src/fleet/list.rs` | Wires the note of a restart the orchestrator ordered (research R5 (d)). |
| `crates/micold-orchestrator/tests/orchestrator/store_migrations.rs`, `crates/micold-orchestrator/tests/fixtures/orchestrator/postgres/v0049.sql`, `crates/micold-orchestrator/tests/fixtures/orchestrator/sqlite/v0049.sql` | The migration's fill (T003, T004), and the fixture every migration needs. |
| `crates/micold-orchestrator/tests/orchestrator/auto_fix.rs`, `crates/micold-orchestrator/tests/orchestrator/merge_gate.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_pod_store.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_pods.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_tuning_e2e.rs` | The new fields of `Reads` and `Telling` in their literals; no behaviour. |
