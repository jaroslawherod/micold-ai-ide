# Plan drift, M2

As in M1, tasks.md writes paths with the prefixes `core/`, `orch/`, `e2e/` and `client/`, which the check does not expand: a file that a
task names with one is listed as `UNPLANNED` and its short name as `MISSING`. The paths below are what remains once they are expanded.

Files that no task names:

| Path | Reason |
|---|---|
| `crates/micold-core/src/coordination/worker_pod.rs` | T048: the facts `TaskSeen`, the changes `PutAway` and `ComeBackFailed`, and the call of the due rules stand in the driver's step. `WorkerRecord::is_away` counts a worker without a pod, so the exit watch does not settle it (ledger, "For M2"). |
| `crates/micold-core/tests/worker_place.rs`, `crates/micold-core/src/coordination/board/room/tests.rs` | T035, T036: the crate keeps the tests of these modules here. |
| `crates/micold-orchestrator/src/coordination/worker_pods.rs`, `beside_store.rs`, `units_store.rs` | T048, T052, T053: the message of `PutAway`, and the unit that fails with the third attempt or runs again with **Start session**, in the transaction of the row. |
| `crates/micold-orchestrator/src/coordination/messages.rs` | T049: the tick reads the cluster also when a worker is without a pod, else the board knows no place. |
| `crates/micold-orchestrator/src/coordination/board.rs` | T052: the message that the task is BLOCKED says why the worker did not come back. |
| `crates/micold-orchestrator/tests/orchestrator/board.rs`, `worker_pods.rs`, `worker_pods/merged.rs` | T049: what the pool counts for a held worker; T041 to T046: the tests of tasks with a pull request, and helpers of the stand. |
| `apps/client/src/features/coordination/{worker.ts,BoardItem.tsx,ChildrenPane.tsx}` | T054: what the row and the board say of a worker of an open task; the text that a held worker's pod keeps its place is gone. |
| `apps/client/src/features/coordination/child.ts` | Review round 1, A F3: an open worker without a pod does not wait on the user; round 2, B F4: a held one is shown as on hold, not as working. |
| `apps/client/src/features/coordination/desk/{derive.ts,WorkerList.tsx}` | Round 2, B F4: the same in the list and the summary of the desk. |
| `apps/client/tests/features/coordination/desk/{derive.test.ts,workerList.test.tsx}` | The tests of both. |
| `crates/micold-daemon/src/{platform/state.rs,platform/server.rs,workspaces/unsaved_work.rs}`, `crates/micold-orchestrator/src/fleet/directory.rs`, `fleet/directory/for_coordination.rs`, `platform/{runtime.rs,ws.rs}` | Round 2, B F1: how long what is unsaved may take to be read can be set, so that a test that holds the read back does not race the bound. The values in use are the same: 7, 8 and 20 seconds. |
| `apps/client/tests/features/coordination/board.test.tsx`, `apps/client/e2e/coordinator-workers.spec.ts` | T054: the text that is gone, and the row in a real browser. |
| `packages/protocol/schema/client-api.schema.json` | T049: generated again, as the doc comment of `Outside::KeptPods` changed. |
| `crates/micold-e2e/tests/workers/rows.rs` | Review round 1, A F4: the kind row W2 asserted that a worker keeps its pod in REVIEW/SHIP; it now waits until the pod is gone and the claim stays. |
| `packages/protocol/src/mock/index.ts` | T054: the mock starts the session of an open worker without a pod too. |

Paths of a task that did not change:

| Path | Reason |
|---|---|
| `crates/micold-orchestrator/src/coordination/worker_calls.rs`, `holds.rs` | T052, T054: the views of M1 say the same of an open worker, and a hold needed no change of its own. |
| `crates/micold-orchestrator/tests/orchestrator/coordinator_calls.rs` | T054: there is no tool `list_children` (as in M1). `worker_pods/hold.rs` reads `list_queue` for a held worker and for one that waits. |
| `crates/micold-core/src/coordination/board/{holds,tests}.rs` | T036: the lines of the state table are tested in `board/room/tests.rs` and `board/returns.rs`. |
| `scripts/ci/ci-kind-checks.txt`, `scripts/e2e/e2e-kind-workers.sh` | The plan has one kind row, W3 of M1: a pod given back and brought back on its volume. M2 changes when that happens, not how. |

Names of tests that differ from tasks.md: T039 is `a_starting_worker_keeps_its_slot_without_a_free_place` beside the unchanged tests of a hold
that ends a start; T043 `waiting_for_checks_frees_the_place` is the first part of `failed_checks_bring_it_back_before_a_new_start`, and the merge
part of the old test is `a_merge_on_github_removes_the_files_of_a_worker_without_a_pod`; T044 `changes_or_conflict_bring_it_back` is the second
part of `green_checks_take_a_review_slot_without_a_pod`, with a conflict (requested changes: `an_item_without_a_pod_gets_slot_and_place_together` in core); T046 `start_session_on_a_parked_task_runs_then_goes_idle`.

Added with the merge of `main` (#3126, BUG-2899): an answer resumes a worker that is parked in CI or REVIEW/SHIP for one turn. Such a worker has
no pod now, so the board asks for it as **Start session** does (`pod_for_answer` in `board_sessions.rs`), and the pod goes again after the turn.
The state table of data-model.md has the row; the test is `an_answer_brings_a_parked_worker_back_for_its_turn`.

A deviation from the code before: a worker with a pod of its own is resumed whatever its daemon says of its room (`board_sessions.rs`). A daemon
that has just come back has not reported yet; the board took that for "no room", gave the pod back, and brought it back again without end.
