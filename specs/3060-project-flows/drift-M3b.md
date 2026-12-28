# Plan drift, M3b

`plan-drift.sh specs/3060-project-flows M3b ac813ae` (the base is the end of M3a on the branch). What M3b adds and no task of it names:

| Path | Reason |
|---|---|
| `orch/coordination/board_store.rs`, `units_store.rs` | The move to To do, the unit's end and the reason of the card are one change of the board. |
| `orch/coordination/queue.rs`, `host_room.rs`, `merge_gate.rs`, `board_sessions.rs` | No attempt is counted, so an attempt can have several starts: each has a branch of its own (D68), and what looks for the worker of an earlier start finds it, to stop its session and to close its unit. |
| `orch/coordination/worker_pods.rs` | It makes the first message by the same function as a start on a shared daemon. |
| `orch/coordination/coordinator_calls.rs`, `operations/mod.rs` | The tool's call, and the module. |
| `core/platform/mcp/errors.rs` | The refusal `coordinator_not_ready`: a coordinator does not have the tool. |
| `crates/micold-core/prompts/coordinator.md` | It lists the events of the inbox; `not_ready` is a new one. |
| `daemon/coordination/task_flows.rs` | It fills in the program's full path (T061). |
| `docs/user-guide/agent-tools.md`, `docs/development/session-operations.md` | Their tables have each tool, event, refusal and operation (Principle VII). |
| `orch-tests/merge_gate.rs`, `board_sessions.rs` | A task that was not ready and is sent back later, and the end of the first worker's session. |
| `orch-tests/board.rs`, `flow_start.rs`, `ws_default_models.rs` | Helpers: the branch of a start, what the store has, a call as the worker on a machine. |
| `core/tests/mcp_tools_catalog.rs`, `crates/micold-daemon/tests/mcp_audit_log.rs`, `mcp_binding_spawn.rs` | Their lists of the tools. |
| `flow/tests/support.py`, `test_cli.py`, `test_mistakes.py`, `runner/test_next.py`, `mistakes/hand-off-changed/`, `mistakes/minutes-hand-off/` | T062: the new mistake, and the tests that need steps on `hand-off`. |

Added by the fixes of review round 1:

| Path | Reason |
|---|---|
| `flow/micold_flow/runner.py`, `contracts/runner.md` | `at plan` on the fast path gives the actions of Plan (D75). |
| `orch/coordination/operations/auto_start.rs` | The event of a second start in one attempt is told too. |
| `orch/coordination/board.rs`, `task_flows_store.rs`, `queue_store.rs` | What the events `returned` and `resumed` call `next` sends a worker by a flow to the program. |
| `docs/user-guide/daemon-configuration.md` | It says which tasks `capacity_free` leaves out. |

The check resolves no short name of tasks.md (`core/…`, `daemon/…`, `orch/…`, `orch-tests/…`, `worker.md`), so it lists such a file as `MISSING` and as `UNPLANNED` at
once; each of them is in the diff. `research.md` is a reference of T061; its R11 has one sentence more (D70).

`.micold/prompts/worker.md` is a new top-level folder. `ci-plan.sh` does not know it, so a change there runs everything, which is safe.
