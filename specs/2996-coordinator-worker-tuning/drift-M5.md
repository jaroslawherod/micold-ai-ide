# Plan drift, M5

One row for each file that `scripts/autopilot/plan-drift.sh <feature-dir> M5 <base>` does not match to a path in tasks.md. `planned`:
tasks.md names it by a short path (`core/`, `orch/`); the `MISSING` lines are those short paths.

| Path | Task | Reason |
|---|---|---|
| `crates/micold-core/src/coordination/worker_tuning/proposal.rs`, `worker_tuning.rs` | T035, T036 | a submodule of the planned file, which is long already |
| `crates/micold-core/src/coordination/worker_settings_view.rs` | T036 | the names and the forms of the settings are shared with the checks |
| `crates/micold-core/src/platform/mcp/{tools,errors}.rs`, `crates/micold-core/src/coordination/coordinator_permissions.rs` | T039 | planned; each refusal code has its row in `errors.rs` |
| `crates/micold-core/src/platform/client_api/{messages,classify}.rs` | T040, T041 | planned; `permission.rs` and `schema.rs` take the new request from these without a change |
| `crates/micold-core/prompts/coordinator.md`, `.claude/skills/coordinator/SKILL.md`, `crates/micold-core/tests/{role_prompt_contract,mcp_tools_catalog}.rs` | T039 | a coordinator has to know the tools and their event |
| `crates/micold-daemon/src/platform/mcp/tools.rs`, `crates/micold-daemon/tests/mcp_{audit_log,binding_spawn}.rs` | T039 | the daemon has a list of the tools that the orchestrator serves, and its suites one of all tools |
| `crates/micold-orchestrator/src/coordination/{worker_proposals,worker_proposals_store,coordinator_calls,messages,mod}.rs`, `src/platform/ws.rs`, `src/workspaces/projects_store.rs` | T037 to T041 | planned |
| `crates/micold-orchestrator/src/coordination/worker_diagnostics.rs` | T039 | the open proposals in `list_worker_settings`; its read of the cluster is shared |
| `crates/micold-orchestrator/src/coordination/coordinator_runtime.rs`, `src/trackers/tokens.rs` | T038 | a coordinator that is removed or loses the project has its proposals withdrawn; the store's place |
| `crates/micold-orchestrator/src/coordination/holds.rs` | T041 | its list of every client request |
| `crates/micold-orchestrator/tests/orchestrator/worker_pod_store.rs` | T037 | the store tests stand beside those of the evidence, which run on both databases, not in `store_suite.rs` |
| `crates/micold-orchestrator/tests/orchestrator/{worker_pods,worker_pods/room,worker_news,messages}.rs` | T038 to T041 | shared parts of the tests; the refusals without worker pods and of a viewer |
| `packages/protocol/schema/client-api.schema.json`, `packages/protocol/src/generated/client-api.ts` | T042 | generated |
| `specs/2996-coordinator-worker-tuning/data-model.md`, `docs/development/api-types.md` | T035, T042 | references only: the tasks name them as what to follow, not as files to change. The review of M5 corrected `data-model.md` |
