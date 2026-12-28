# Plan drift, M8

One row for each file that `scripts/autopilot/plan-drift.sh <feature-dir> M8 <base>` does not match to a path in tasks.md. `planned`: tasks.md names it by a short path (`core/`,
`daemon/`, `orch/`); the `MISSING` lines are those short paths.

| Path | Task | Reason |
|---|---|---|
| `crates/micold-core/src/coordination/{board,board/returns}.rs`, `platform/protocol/messages.rs`, `crates/micold-daemon/src/platform/{config_load,server}.rs`, `src/sessions/resume.rs`, `crates/micold-orchestrator/src/coordination/{worker_pods,worker_resize}.rs`, the tests that tasks.md names | T058 to T064 | planned |
| `crates/micold-core/src/coordination/{worker_resize,worker_pod,mod}.rs`, `tests/{worker_resize,main}.rs` | T060 to T062 | the rules are a part of the pure step of a worker's pod (D69), so they are in the core with tests of their own |
| `crates/micold-core/src/coordination/{work_order,worker_tuning}.rs`, `fleet/facts.rs`, `platform/memory.rs` | T059, T060 | the capability `worker-hold/1`, the fact `resume_held`, whole MiB of a quantity |
| `crates/micold-core/src/platform/protocol/{routing,version}.rs`, `tests/{protocol_roundtrip,schema_hash,client_api_vectors}.rs` | T059, T062 | only the link may send the two messages; version 133; the new cause |
| `crates/micold-core/src/platform/mcp/tools.rs`, `.claude/skills/coordinator/SKILL.md`, `docs/user-guide/agent-tools.md` | T062, T063 | what an agent reads of the new state, event and fields |
| `crates/micold-daemon/src/{sessions/resume_hold,sessions/mod,platform/state,platform/memory,fleet/orchestrator_link/mod}.rs`, `Cargo.toml` | T058, T059 | the hold itself, the announcement, the test's own target |
| `crates/micold-orchestrator/src/coordination/{worker_pods_store,worker_evidence,worker_state,worker_diagnostics,worker_proposals,board,board_store,queue,mod}.rs`, `src/fleet/directory.rs` | T060 to T063 | the three columns of 0040, one read of the status per look, the state, the fields, the count of restarts, the mark with its size, the two calls to a daemon |
| `crates/micold-orchestrator/tests/orchestrator/{worker_pods,worker_pod_store,worker_tuning_diagnostics,worker_tuning_proposals,ws_stateless_restart}.rs` | T060 to T064 | the modules and shared helpers; the columns; the count of restarts |
| `apps/client/src/features/coordination/{board,worker}.ts`, `BoardItem.tsx`, `src/i18n/{en,pl}.json`, `tests/features/coordination/{board,workerPod}.test.tsx` | T063 | the causes of a block and of a pod have their words here; `coordinatorCauseKey.ts` has those of a coordinator's own pod and `useItemText.ts` those of a wait, so neither changed |
| `packages/protocol/{schema,src/generated}`, `tests/vectors/board-scenarios.json` | T063 | generated; the new cause in a scenario |
| `crates/micold-daemon/tests/hold_terminal.rs` | T058 | found at close: the hold of a terminal session (review A, round 1, A3) |
