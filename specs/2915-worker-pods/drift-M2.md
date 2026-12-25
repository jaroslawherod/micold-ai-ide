# Plan drift, M2

One row for each changed file that `scripts/autopilot/plan-drift.sh` does not match to a path in tasks.md. *Task* is the task
that covers the file; `planned` means that tasks.md names it by a path from before the restructure or by a short one; `none` would
be real drift.

| Path | Task | Reason |
|---|---|---|
| `.claude/skills/coordinator/SKILL.md` | T057 | the coordinator skill says what the new messages mean (FR-031) |
| `apps/client/e2e/coordinator-workers.spec.ts` | T056 | the browser test |
| `apps/client/src/features/coordination/ChildrenPane.tsx` | T056 | the folder is `coordination`; the page of a worker's states |
| `apps/client/src/features/coordination/WorkerPod.tsx` | T056 | the folder is `coordination`; the page of a worker's states |
| `apps/client/src/features/coordination/board.ts` | T056 | the folder is `coordination`; the page of a worker's states |
| `apps/client/src/features/coordination/child.ts` | T056 | the folder is `coordination`; the page of a worker's states |
| `apps/client/src/features/coordination/worker.ts` | T056 | the folder is `coordination`; the page of a worker's states |
| `apps/client/src/i18n/en.json` | T056 | the texts, `en` and `pl` |
| `apps/client/src/i18n/pl.json` | T056 | the texts, `en` and `pl` |
| `apps/client/tests/features/coordination/board.test.tsx` | T056 | the folder is `coordination`; the page of a worker's states |
| `apps/client/tests/features/coordination/workerPod.test.tsx` | T056 | the folder is `coordination`; the page of a worker's states |
| `crates/micold-core/src/coordination/board.rs` | planned | the folder is `coordination` since the restructure; tasks.md writes `core/orchestrator/` |
| `crates/micold-core/src/coordination/board/returns.rs` | T053 | the board's unit test |
| `crates/micold-core/src/coordination/briefing.rs` | planned | the folder is `coordination` since the restructure; tasks.md writes `core/orchestrator/` |
| `crates/micold-core/src/coordination/worker_pod.rs` | planned | the folder is `coordination` since the restructure; tasks.md writes `core/orchestrator/` |
| `crates/micold-core/src/fleet/daemon_instance/reconcile.rs` | planned | tasks.md writes `core/daemon_instance/` |
| `crates/micold-core/src/platform/client_api/messages.rs` | T056 | the state `unreachable` on the wire |
| `crates/micold-core/tests/client_api_vectors.rs` | T056 | the state `unreachable` on the wire |
| `crates/micold-e2e/Cargo.toml` | T048 | a comment: the rows of the suite |
| `crates/micold-e2e/src/platform/mcp_tools.rs` | T048 | the seeded conversation of the access suite's restart test, moved to be shared |
| `crates/micold-e2e/tests/access/restart.rs` | T048 | the seeded conversation of the access suite's restart test, moved to be shared |
| `crates/micold-e2e/tests/workers/crew.rs` | T048, T049 | the Rust suite behind the script's rows |
| `crates/micold-e2e/tests/workers/main.rs` | T048, T049 | the Rust suite behind the script's rows |
| `crates/micold-e2e/tests/workers/rows.rs` | T048, T049 | the Rust suite behind the script's rows |
| `crates/micold-orchestrator/src/coordination/beside_store.rs` | T054 | the unit stops in the transaction of the row |
| `crates/micold-orchestrator/src/coordination/board.rs` | planned | tasks.md writes `orch/` |
| `crates/micold-orchestrator/src/coordination/board_sessions.rs` | planned | tasks.md writes `orch/` |
| `crates/micold-orchestrator/src/coordination/board_store.rs` | T053, T054 | the marks are read from the rows of `worker_pods` |
| `crates/micold-orchestrator/src/coordination/coordinator_hooks.rs` | T055 | reads the running units for the briefing |
| `crates/micold-orchestrator/src/coordination/messages.rs` | T053 | the watch for ended sessions leaves an absent worker to its driver |
| `crates/micold-orchestrator/src/coordination/units_store.rs` | T054 | the unit stops in the transaction of the row |
| `crates/micold-orchestrator/src/coordination/worker_calls.rs` | planned | tasks.md writes `orch/` |
| `crates/micold-orchestrator/src/coordination/worker_loss.rs` | T054 | the discard of an unreachable worker |
| `crates/micold-orchestrator/src/coordination/worker_pods.rs` | planned | tasks.md writes `orch/` |
| `crates/micold-orchestrator/src/fleet/listener/executor.rs` | T051 | tells the rule whether volumes outlive their claims (the local stack) |
| `crates/micold-orchestrator/tests/listener_reconcile.rs` | planned | tasks.md writes `crates/micold-daemon/` |
| `crates/micold-orchestrator/tests/orchestrator/worker_pods.rs` | planned | tasks.md writes `crates/micold-daemon/` |
| `crates/micold-orchestrator/tests/orchestrator/worker_pods/away.rs` | T052 | the tests of this milestone, split from `worker_pods.rs` |
| `crates/micold-orchestrator/tests/orchestrator/worker_pods/room.rs` | T052 | shares its clock with `away.rs` |
| `crates/micold-orchestrator/tests/orchestrator/ws_stateless_restart.rs` | T052 | shares the conversation it leaves on a volume |
| `deploy/environments/e2e/workers.yaml` | T048 | a comment: why nothing is told as unreachable there |
| `docs/user-guide/agent-tools.md` | T057 | the new messages |
| `crates/micold-core/src/platform/mcp/tools.rs` | T054 | review round 1, A F4: what `lost` in the answer of `close_unit` says |
| `crates/micold-orchestrator/src/coordination/coordinator_calls.rs` | T054 | review round 1, A F4: `close_unit` passes `lost` on |
| `crates/micold-orchestrator/tests/orchestrator/board_sessions.rs` | T059 | a test that said that the unit of a merged item stays open |
| `crates/micold-orchestrator/tests/orchestrator/merge_gate.rs` | T059 | planned: the script does not expand the braces of tasks.md |
| `crates/micold-orchestrator/tests/orchestrator/worker_pods/done.rs` | T059 | planned: the script does not expand the braces of tasks.md |
| `docs/user-guide/coordinators.md` | T057 | planned: the script does not expand the braces of tasks.md |
| `docs/user-guide/daemon-templates.md` | T057 | what the relink bound means for a worker |
| `docs/user-guide/provisioned-daemons.md` | T057 | planned: the script does not expand the braces of tasks.md |
| `packages/protocol/schema/client-api.schema.json` | T056 | the wire type and its generated, mocked and sample forms |
| `packages/protocol/src/generated/client-api.ts` | T056 | the wire type and its generated, mocked and sample forms |
| `packages/protocol/src/mock/index.ts` | T056 | the wire type and its generated, mocked and sample forms |
| `packages/protocol/tests/vectors/board-scenarios.json` | T056 | the wire type and its generated, mocked and sample forms |
| `scripts/ci/ci-kube-shards.json` | T048 | the text of the shard |
| `scripts/e2e/e2e-kind.sh` | T048 | a comment: the rows of the suite |

One row for each path in tasks.md that the script does not match to a changed file.

| Path | Reason |
|---|---|
| `core/daemon_instance/reconcile.rs` | changed: tasks.md writes a path from before the restructure, or a short one |
| `core/orchestrator/board.rs` | changed: tasks.md writes a path from before the restructure, or a short one |
| `core/orchestrator/briefing.rs` | changed: tasks.md writes a path from before the restructure, or a short one |
| `core/orchestrator/worker_pod.rs` | changed: tasks.md writes a path from before the restructure, or a short one |
| `crates/micold-daemon/tests/listener_reconcile.rs` | changed: tasks.md writes a path from before the restructure, or a short one |
| `crates/micold-daemon/tests/orchestrator/worker_pods.rs` | changed: tasks.md writes a path from before the restructure, or a short one |
| `orch/board.rs` | changed: tasks.md writes a path from before the restructure, or a short one |
| `orch/board_sessions.rs` | changed: tasks.md writes a path from before the restructure, or a short one |
| `orch/worker_calls.rs` | changed: tasks.md writes a path from before the restructure, or a short one |
| `orch/worker_pods.rs` | changed: tasks.md writes a path from before the restructure, or a short one |
| `scripts/ci/ci-kind-checks.txt` | changed: tasks.md writes a path from before the restructure, or a short one |

## At the close, against the squash

Run again as `plan-drift.sh specs/2915-worker-pods M2 168355d7a^ 168355d7a`. Three files more, from the merges of main with #2956
(tasks on hold), reviewed clean by fresh reviewers:

| Path | Task | Reason |
|---|---|---|
| `crates/micold-orchestrator/src/coordination/host_room.rs` | T053 | a worker that cannot be reached keeps its place where rooms are counted |
| `crates/micold-orchestrator/src/coordination/queue.rs` | T054 | a lost worker of a held task has nothing left to stop |
| `crates/micold-orchestrator/tests/orchestrator/worker_pods/hold.rs` | T052 | a held worker that is unreachable or lost |
