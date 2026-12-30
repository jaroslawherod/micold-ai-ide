# Plan drift, M4a

`plan-drift.sh specs/3060-project-flows M4a`. The tasks name `core/`, `orch/`, `orch-tests/` and `daemon/` for the folders of the crates, so the script does not see that these are planned:
`crates/micold-core/src/coordination/hand_off.rs`, `crates/micold-core/src/platform/mcp/tools.rs`, `crates/micold-daemon/src/platform/mcp/tools.rs`,
`crates/micold-orchestrator/src/coordination/board_sessions.rs`, `crates/micold-orchestrator/src/coordination/hand_offs_store.rs`, `crates/micold-orchestrator/src/coordination/operations/report_hand_off.rs`,
`crates/micold-orchestrator/tests/orchestrator/flow_hand_off.rs`; in the tasks `core/coordination/hand_off.rs`, `core/platform/mcp/tools.rs`, `daemon/platform/mcp/tools.rs`, `orch/coordination/board_sessions.rs`,
`orch/coordination/hand_offs_store.rs`, `orch/coordination/operations/report_hand_off.rs`, `orch-tests/flow_hand_off.rs`. `data-model.md` is the feature's own.

What M4a adds and no task of it names:

| Path | Reason |
|---|---|
| `crates/micold-orchestrator/src/coordination/hand_offs.rs` | The driver of T074 and the look at the issue: a file of its own beside `board_sessions.rs`, which would else hold two state machines. |
| `crates/micold-orchestrator/src/coordination/board_store.rs`, `queue.rs`, `service.rs`, `coordinator_calls.rs`, `crates/micold-orchestrator/src/coordination/mod.rs`, `crates/micold-orchestrator/src/coordination/operations/mod.rs`, `crates/micold-core/src/coordination/mod.rs` | The row begins in the transaction that makes the task Done; the look runs in the board's tick; the tool is served. `service.rs` also has the comment that named the wrong migration. `crates/micold-orchestrator/src/coordination/board_store.rs`, `crates/micold-orchestrator/src/coordination/queue.rs`, `crates/micold-orchestrator/src/coordination/service.rs`, `crates/micold-orchestrator/src/coordination/coordinator_calls.rs`. |
| `worker_pods.rs` of the driver | Named by T074 and not changed: it waits for the unit, and the unit stays open. |
| `crates/micold-daemon/src/coordination/task_flows.rs`, `crates/micold-daemon/src/coordination/task_flows/tests.rs`, `crates/micold-daemon/tests/task_flows.rs`, `crates/micold-daemon/tests/mcp_audit_log.rs`, `crates/micold-daemon/tests/mcp_binding_spawn.rs` | `MICOLD_FLOW_PROGRAM` (D85), and the lists of tools that tests keep. |
| `crates/micold-core/prompts/coordinator.md`, `crates/micold-core/tests/role_prompt_contract.rs`, `crates/micold-core/tests/mcp_tools_catalog.rs` | The two events in the coordinator's text; the contracts of the prompts and the tools. |
| `crates/micold-orchestrator/tests/orchestrator/board_sessions.rs`, `crates/micold-orchestrator/tests/orchestrator/board_sessions/hand_off.rs`, `crates/micold-orchestrator/tests/orchestrator/flow_worker.rs`, `crates/micold-orchestrator/tests/orchestrator/merge_gate.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_pods.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_pods/done.rs` | The tries and waits of T071 against a played directory, where time is the test's; tests that ended with Done now end with the hand-off. |
| `crates/micold-e2e/src/trackers/fake_github.rs`, `crates/micold-e2e/src/trackers/gh.rs`, `crates/micold-e2e/src/trackers/gh_forward.py`, `crates/micold-e2e/src/trackers/mod.rs`, `crates/micold-e2e/tests/access/gh.rs`, `crates/micold-e2e/tests/access/gh_forward.py` | The fake GitHub closes issues. The way of `gh` to it moves from the suite `access` into the crate, since the worker of `f1` needs it too. |
| `crates/micold-e2e/tests/workers/flow.rs`, `crates/micold-e2e/tests/workers/flow/rules.json`, `scripts/ci/ci-kind-checks.txt`, `scripts/ci/ci-e2e-map.txt` | T076 and its declarations. |
| `flow/micold_flow/runner.py`, `flow/skills/run-flow/SKILL.md`, `flow/tests/support.py`, `flow/tests/runner/test_next.py`, `flow/tests/test_cli.py`, `flow/tests/test_combine.py`, `flow/tests/test_mistakes.py`, `flow/tests/mistakes/hand-off-changed/expected.txt`, `flow/tests/mistakes/hand-off-changed/.micold/flow/flow.toml`, `flow/tests/mistakes/minutes-hand-off/expected.txt` | T075: what stood for the temporary rule. |
| `docs/user-guide/agent-tools.md`, `docs/development/role-prompts.md`, `docs/development/session-operations.md` | The new tool and the changed prompt. |
