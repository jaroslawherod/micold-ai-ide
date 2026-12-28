# Plan drift, M4

One row for each file that `scripts/autopilot/plan-drift.sh <feature-dir> M4 <base>` does not match to a path in tasks.md. `planned`:
tasks.md names it by a short path (`core/`, `orch/`); the `MISSING` lines are those short paths.

| Path | Task | Reason |
|---|---|---|
| `crates/micold-core/src/platform/mcp/tools.rs`, `crates/micold-core/src/coordination/coordinator_permissions.rs` | T029 | planned |
| `crates/micold-daemon/src/platform/mcp/tools.rs`, `crates/micold-daemon/tests/mcp_{audit_log,binding_spawn,read_latency}.rs` | T029 | the daemon has a list of the tools that the orchestrator serves, and its suites one of all tools |
| `crates/micold-core/src/coordination/worker_settings_view.rs`, `mod.rs` | T030 to T032 | source, mark and waiting value are pure; `worker_tuning.rs` is long already |
| `crates/micold-core/src/coordination/worker_tuning.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_pod_store.rs` | T031 | a failure keeps what kept its pod off (the cause of FR-002), and a reader takes a report that is newer than the stored one |
| `crates/micold-core/src/fleet/daemon_instance/{mod,spec}.rs` | T031 | visibility of `SizeRange` and `parse_cpu_milli` only |
| `crates/micold-orchestrator/src/coordination/{worker_diagnostics,coordinator_calls,mod}.rs` | T031, T032 | planned |
| `crates/micold-orchestrator/src/coordination/worker_state.rs` | T031 | the seam of research R13 (ledger D42) |
| `crates/micold-orchestrator/src/coordination/worker_calls.rs` | T031 | the search for a named worker takes the name, not the arguments of one tool |
| `crates/micold-orchestrator/src/coordination/worker_pods.rs` | T031 | the words for the cause of a start are shared |
| `crates/micold-orchestrator/src/coordination/worker_evidence{,_store}.rs` | T031 | `absence_from` is shared; the newest change of each setting is read for its source |
| `crates/micold-orchestrator/tests/orchestrator/{worker_pods,worker_news}.rs` | T030 | the first names the new test file; the second has the orchestrator without worker pods |
| `crates/micold-core/prompts/coordinator.md`, `crates/micold-core/tests/role_prompt_contract.rs` | T033 | a coordinator that the runtime starts reads this prompt, not the skill |
| `specs/2996-coordinator-worker-tuning/{spec,research,plan,contracts/agent-tools}.md` | T054, T031 | `plan.md` (reason D46); the two MINORs of M3's review A, round 3; what the answers are in detail |
| `crates/micold-core/src/sessions/secret_mask.rs`, `crates/micold-orchestrator/src/access/audit_store.rs` (not touched) | T030 to T032 | found at close: used as they are |
