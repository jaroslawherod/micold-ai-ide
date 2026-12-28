# Plan drift, M7

One row for each file that `scripts/autopilot/plan-drift.sh <feature-dir> M7 <base>` does not match to a path in tasks.md. `planned`:
tasks.md names it by a short path (`core/`, `orch/`); the `MISSING` lines are those short paths, and `tests/orchestrator/coordinator_calls.rs` (see below).

| Path | Task | Reason |
|---|---|---|
| `crates/micold-core/src/fleet/daemon_instance/worker_settings.rs`, `platform/client_api/{messages,classify}.rs`, `platform/mcp/tools.rs` | T049, T053, T054 | planned |
| `crates/micold-core/src/platform/client_api/diff.rs` | T049 | the mark of a project's settings in the feed |
| `crates/micold-core/src/coordination/{coordinator,worker_settings_view}.rs`, `worker_tuning/proposal.rs` | T049, T053 | whether a pick is the project's; whether a change is in force; which efforts can be proposed |
| `crates/micold-orchestrator/src/coordination/{worker_settings,coordinator_calls}.rs` | T049, T051, T052, T054 | planned |
| `crates/micold-orchestrator/src/coordination/{worker_settings_store,worker_proposals_store,worker_pods_store}.rs` | T049 to T052, T054 | the changes, the begin of a revert, the projects with an open proposal, the two columns |
| `crates/micold-orchestrator/src/coordination/{worker_diagnostics,worker_pods,holds,mod}.rs`, `src/fleet/directory.rs`, `src/platform/ws.rs`, `src/trackers/tokens.rs` | T049, T051, T052, T054 | the source `project`; the look every 30 seconds; the requests; the feed; what was seen of the cluster |
| `crates/micold-orchestrator/migrations/{sqlite,postgres}/0040_worker_tuning.sql`, `tests/fixtures/orchestrator/{sqlite,postgres}/v0040.sql` | T054 | the two columns of `worker_pods`; 0040 is not shipped |
| `crates/micold-orchestrator/tests/orchestrator/{worker_tuning_changes,worker_tuning_choice}.rs` | T049, T052, T054 | new; the choice needs the played cluster of `worker_pods.rs`, which `coordinator_calls.rs` has not, so its tests are here |
| `crates/micold-orchestrator/tests/orchestrator/{worker_pods,worker_pod_store,messages}.rs` | T049, T050 | the modules; the store on both databases; the viewer |
| `packages/protocol/{schema,src/generated,tests/vectors}` | T056 | generated |
| `packages/protocol/src/{order,types,wire}.ts`, `tests/queue.test.ts` | T049, T056 | the client keeps the mark; nothing is shown before M9 |
| `crates/micold-orchestrator/src/coordination/board_sessions.rs` | T058 | found at close: a session whose model is not known any more takes what its worker was started on, the project's values among it (FR-020) |
| `packages/protocol/tests/vectors/sidebar-order.json` | T049 | found at close: the feed has the list `worker_settings` |
