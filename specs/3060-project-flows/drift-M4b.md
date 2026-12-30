# Plan drift, M4b

`plan-drift.sh specs/3060-project-flows M4b`. M4a is on the same branch and in the same pull request: its paths are in `drift-M4a.md` and in the tasks T070 to T077. The tasks name `orch/` and `orch-tests/` for the folders of the crate, so the script
does not see that these are planned: `crates/micold-orchestrator/src/coordination/operations/send_session_input.rs`, `crates/micold-orchestrator/src/coordination/operations/answer_question.rs`,
`crates/micold-orchestrator/src/coordination/web.rs`, `crates/micold-orchestrator/src/coordination/units_store.rs`, `crates/micold-orchestrator/src/coordination/worker_pods.rs`, `crates/micold-orchestrator/tests/orchestrator/flow_hand_off.rs`; in the tasks
`orch/coordination/operations/send_session_input.rs`, `answer_question.rs`, `orch/coordination/web.rs`, `units_store.rs`, `worker_pods.rs`, `orch-tests/flow_hand_off.rs`. `contracts/runtime.md` and `data-model.md` are the feature's own.

What M4b adds and no task of it names:

| Path | Reason |
|---|---|
| `crates/micold-core/src/coordination/hand_off.rs`, `crates/micold-core/src/coordination/unit.rs`, `crates/micold-core/src/fleet/store.rs` | T080 and T081: where `message_to_finished` and `person_since` of the data model stand; the last one builds a unit record. |
| `crates/micold-core/src/coordination/worker_pod.rs`, `crates/micold-core/src/coordination/worker_place.rs`, `crates/micold-core/tests/worker_place.rs` | The driver of T081 asks these rules what to do with a pod; since #2968 they hold the time after which a kept pod goes. |
| `crates/micold-orchestrator/src/coordination/holds.rs`, `crates/micold-orchestrator/src/coordination/queue_store.rs`, `crates/micold-orchestrator/src/coordination/messages.rs`, `crates/micold-orchestrator/src/coordination/operations/answer_go_ahead.rs` | "Every other path that stores a message" of T080: the user's answer, the answer to a go-ahead, and the one question they ask, whose worker it is and how its hand-off stands. |
| `crates/micold-orchestrator/src/coordination/hand_offs.rs`, `crates/micold-orchestrator/src/coordination/queue.rs`, `crates/micold-core/src/platform/mcp/errors.rs` | SC-007: what the worker had not read when its hand-off ended is told, and once; the hint of `unit_ended` knows of a hand-off. |
| `crates/micold-orchestrator/src/coordination/board_sessions.rs`, `crates/micold-orchestrator/src/coordination/board_sessions_store.rs` | T081: the board parked a session of a finished task, whoever started it; and it sees when such a session ended by itself. |
| `crates/micold-orchestrator/src/coordination/worker_loss.rs`, `crates/micold-orchestrator/src/platform/ws.rs` | `web.rs` asks `worker_loss.rs` which worker a request names, as it does for a hold; the end is noted where the request is answered. |
| `crates/micold-orchestrator/src/coordination/coordinator_hooks.rs`, `crates/micold-orchestrator/tests/orchestrator/auto_fix.rs`, `crates/micold-orchestrator/tests/orchestrator/board.rs` | A unit record and the new argument of `by_user` in tests. |
| `crates/micold-orchestrator/tests/orchestrator/board_sessions/hand_off.rs` | The same rules on both stores against a played directory, for workers without a pod. |
| `crates/micold-core/prompts/coordinator.md`, `docs/user-guide/agent-tools.md`, `docs/user-guide/project-flows.md` | The coordinator reads the new refusal; the guide's tables of refusals and events. |

After the merge of main with #2968 M2, for a worker whose pod was given back before its task was Done:

| Path | Reason |
|---|---|
| `crates/micold-orchestrator/src/coordination/worker_place.rs` | New with #2968 M2: what the driver knows of a worker's task. It has the hand-off too now, and reads again whether a person has the session. |
| `crates/micold-orchestrator/tests/orchestrator/worker_pods.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_pods/done.rs`, `crates/micold-orchestrator/tests/orchestrator/flow_worker.rs`, `crates/micold-orchestrator/tests/orchestrator/user_daemon_e2e.rs` | The stand of `flow_hand_off.rs`: a wait of its own for what is unsaved, a pod that was given back before the merge, and the new argument of the listener. |

## At the close, over all of PR #3188

`plan-drift.sh` for M4a and M4b with the parent of `273fd2a47` and `273fd2a47` itself. Changed after both milestones, for the kind jobs of the pull request (cycle log, *M4, the kind jobs of PR 3188*):

| Path | Reason |
|---|---|
| `crates/micold-e2e/tests/workers/rows.rs`, `crates/micold-e2e/tests/coordinator/board.rs` | W2 and K3 expected no worker after the merge; the hand-off comes first now, and the tests report it. |
| `crates/micold-e2e/src/platform/mcp_tools.rs` | A call of a tool whose session may have ended meanwhile, for those reports. |
| `crates/micold-e2e/tests/coordinator/rig.rs` | `hands_off`: the report of the hand-off that W2 and K3 make in the place of the worker's signed-out CLI. |
| `crates/micold-e2e/tests/tokens/support.rs` | `try_tools_in`: the binding file is gone once its session ended, so `hands_off` looks again. |
