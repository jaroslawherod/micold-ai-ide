# Plan drift, M1

One row for each path that `scripts/autopilot/plan-drift.sh` reports. *Task* is the task of tasks.md that covers the file: most name
their files by a folder, a short name or a brace list, which the script does not match.

| Path | Task | Reason |
|---|---|---|
| `apps/client/e2e/coordinator-board.spec.ts` | T039 | the column header has one more mark, so the existing specs of the board read it |
| `apps/client/e2e/coordinator-hold.spec.ts` | T039 | new: hold, resume and run first in the browser |
| `apps/client/src/features/coordination/BoardColumn.tsx` | T037 | the marks, the counts and the actions of the board |
| `apps/client/src/features/coordination/BoardItem.tsx` | T037 | the marks, the counts and the actions of the board |
| `apps/client/src/features/coordination/BoardPane.tsx` | T037 | the marks, the counts and the actions of the board |
| `apps/client/src/features/coordination/DecisionDialog.tsx` | T037 | a held task can only be rejected |
| `apps/client/src/features/coordination/RunFirstDialog.tsx` | T038 | new: the choice of tasks |
| `apps/client/src/features/coordination/board.ts` | T037 | the marks, the counts and the actions of the board |
| `apps/client/src/features/coordination/useItemText.ts` | T037 | the marks, the counts and the actions of the board |
| `apps/client/src/i18n/en.json` | T037 | the words, English and Polish |
| `apps/client/src/i18n/pl.json` | T037 | the words, English and Polish |
| `apps/client/src/platform/api/errors.ts` | T037 | the texts of the new refusals |
| `apps/client/src/ui/Choice.tsx` | T038 | a choice without a role of its own is not ticked by Space; the dialog is done with the keyboard alone |
| `apps/client/tests/features/coordination/board.test.tsx` | T037 | tests of the above; the task names the folder |
| `apps/client/tests/i18n/refusal-reasons.test.ts` | T037 | every refusal has a text |
| `crates/micold-core/src/platform/client_api/classify.rs` | T015 | the access of each new request; named by a brace path |
| `crates/micold-core/src/platform/mcp/errors.rs` | T033 | the tools of a coordinator and their refusals |
| `crates/micold-core/src/platform/mcp/tools.rs` | T033 | the tools of a coordinator and their refusals |
| `crates/micold-core/tests/client_api_vectors.rs` | T033 | the vectors and the tool catalogue list the new requests and tools |
| `crates/micold-core/tests/mcp_tools_catalog.rs` | T033 | the vectors and the tool catalogue list the new requests and tools |
| `crates/micold-daemon/tests/mcp_audit_log.rs` | T033 | the daemon lists the four new tools of a coordinator |
| `crates/micold-daemon/tests/mcp_binding_spawn.rs` | T033 | the daemon lists the four new tools of a coordinator |
| `crates/micold-orchestrator/migrations/postgres/0035_hold_and_first.sql` | T012 | the migration took number 0035, as 0034 was taken by main (D34) |
| `crates/micold-orchestrator/migrations/sqlite/0035_hold_and_first.sql` | T012 | the migration took number 0035, as 0034 was taken by main (D34) |
| `crates/micold-orchestrator/src/coordination/board_sessions_store.rs` | T019 | parks a held worker under the lock of the board, and keeps what its resume told |
| `crates/micold-orchestrator/src/coordination/coordinator_runtime.rs` | T033 | the briefing of a coordinator names its held and first tasks |
| `crates/micold-orchestrator/src/coordination/decisions_store.rs` | T021 | refuses an approval of a held task under the lock |
| `crates/micold-orchestrator/src/coordination/mod.rs` | T015 | the new modules |
| `crates/micold-orchestrator/src/coordination/pr_monitors_store.rs` | T024 | which units belong to tasks on hold: their pull requests ask nobody to act |
| `crates/micold-orchestrator/src/coordination/worker_loss.rs` | T021 | the one place in front of every request that would start a held worker |
| `crates/micold-orchestrator/tests/fixtures/orchestrator/postgres/v0035.sql` | T011 | the stored schema of migration 0035 |
| `crates/micold-orchestrator/tests/fixtures/orchestrator/sqlite/v0035.sql` | T011 | the stored schema of migration 0035 |
| `crates/micold-orchestrator/tests/orchestrator/start_flow.rs` | T017 | one more field in a literal |
| `crates/micold-orchestrator/tests/orchestrator/worker_pod_store.rs` | T031 | the column `on_node` |
| `crates/micold-orchestrator/tests/orchestrator/worker_pods/hold.rs` | T032 | the pods of held and of first tasks, in files of their own |
| `crates/micold-orchestrator/tests/orchestrator/worker_pods/room.rs` | T030 | the pods of held and of first tasks, in files of their own |
| `packages/protocol/schema/client-api.schema.json` | T015 | generated wire types, and the two clients of them; the tasks name the folder |
| `packages/protocol/src/api.ts` | T015 | generated wire types, and the two clients of them; the tasks name the folder |
| `packages/protocol/src/generated/client-api.ts` | T015 | generated wire types, and the two clients of them; the tasks name the folder |
| `packages/protocol/src/mock/index.ts` | T015 | generated wire types, and the two clients of them; the tasks name the folder |
| `packages/protocol/src/real/RealOrchestratorApi.ts` | T015 | generated wire types, and the two clients of them; the tasks name the folder |
| `packages/protocol/tests/api.test.ts` | T015 | the fake backend keeps the same rules; it runs every scenario |
| `packages/protocol/tests/mockBoardContract.test.ts` | T015 | the fake backend keeps the same rules; it runs every scenario |
| `packages/protocol/tests/questions.test.ts` | T015 | the fake backend keeps the same rules; it runs every scenario |

Planned paths that the diff does not touch:

| Path | Reason |
|---|---|
| `announce.rs` | T015 names it as a place of the orders; the orders of `holds.rs` go through `queue.rs`, so it needed no change |
| `beside_store.rs` | T015 names it as a place of the orders; they are written by the board transaction itself, so it needed no change |
| `bounce_limit.rs` | T013 names it only as the neighbour of the new test target |
| `contracts/agent-tools.md` | a document of this feature under specs/, which the script does not compare |
| `contracts/client-api.md` | the same |
| `data-model.md` | the same |
| `places.rs` | T029 names it only as a caller to look at; the room of a pod is counted in `host_room.rs` |
| `tests/orchestrator/ws_board_contract.rs` | it runs every scenario of `board-scenarios.json`, which got the new ones; its code needed no change |
