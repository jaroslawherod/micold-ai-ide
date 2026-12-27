# Plan drift, M6

One row for each file that `scripts/autopilot/plan-drift.sh <feature-dir> M6 <base>` does not match to a path in tasks.md. `planned`:
tasks.md names it by a short path (`core/`, `orch/`); the `MISSING` lines are those short paths.

| Path | Task | Reason |
|---|---|---|
| `crates/micold-core/src/coordination/worker_tuning/proposal.rs`, `worker_settings_view.rs` | T045, T046 | the second check of a proposal and the patch are pure and share the first check |
| `crates/micold-core/src/platform/client_api/messages.rs`, `packages/protocol/schema/client-api.schema.json`, `packages/protocol/src/generated/client-api.ts` | T046 | the answer `confirm` and its outcomes; two are generated |
| `crates/micold-orchestrator/src/coordination/worker_settings.rs` | T046 | the write and its settling, which the revert of M7 (T051) uses too; tasks.md has the file as new in M7 |
| `crates/micold-orchestrator/src/coordination/{worker_proposals,worker_settings_store}.rs`, `src/fleet/provisioning/worker_settings.rs`, `src/workspaces/projects_store.rs` | T046 | planned |
| `crates/micold-orchestrator/src/coordination/worker_proposals_store.rs` | T045 | the ends `outdated` and `confirmed` of a proposal |
| `crates/micold-orchestrator/src/coordination/{worker_pods,worker_diagnostics,mod}.rs`, `src/platform/ws.rs`, `src/trackers/tokens.rs` | T044, T046 | the pass at the start and every 30 seconds; the version of the values that were read; the request; the store's place |
| `crates/micold-orchestrator/migrations/{sqlite,postgres}/0040_worker_tuning.sql`, `tests/fixtures/orchestrator/{sqlite,postgres}/v0040.sql` | T046 | what the change of a settled write says (ledger D57); 0040 is not shipped |
| `crates/micold-orchestrator/src/fleet/provisioning/fake_instances.rs` | T044 | the faults around a write |
| `crates/micold-orchestrator/tests/orchestrator/{worker_tuning_write,worker_tuning_e2e}.rs` | T044 to T048 | planned |
| `crates/micold-orchestrator/tests/orchestrator/{worker_pod_store,worker_pods,worker_tuning_proposals}.rs`, `tests/kube_adapters.rs` | T044 to T046 | the store on both databases, shared parts of the tests, the requests to the API server |
