# Drift M3: the diff against the paths tasks.md names

## Written short in tasks.md

`core/` is `crates/micold-core/src/`, `client/` is `apps/client/src/features/coordination/`, `orch/` and
`orch-tests/` as in [drift-M1.md](drift-M1.md).

| Planned | Changed |
|---|---|
| core/fleet/daemon_instance/room.rs | crates/micold-core/src/fleet/daemon_instance/room.rs |
| core/coordination/{cluster_room,mod}.rs | the same under crates/micold-core/src |
| core/platform/client_api/{classify,messages}.rs | the same under crates/micold-core/src |
| orch/coordination/proposal_room.rs, orch/platform/ws.rs | the same under crates/micold-orchestrator/src |
| orch-tests/last_size.rs | crates/micold-orchestrator/tests/orchestrator/worker_pods/last_size.rs |
| research.md | read only (R5) |
| docs/user-guide/projects.md | docs/user-guide/coordinators.md |

There is no `projects.md`; proposals are described in the coordinators guide (T039).

## Named by their file name only

- `apps/client/tests/features/coordination/proposalBody.test.tsx` (T036)
- `apps/client/e2e/coordinator-workers.spec.ts` (T037)
- `ProposalRoom.tsx`, `ProposalBody.tsx` (T038), and the packages under `packages/protocol` (T035)

## Named by no task

- `orch/coordination/{holds,web,mod}.rs`: the wiring of the new request.
- `orch/coordination/worker_resize.rs`, `core/coordination/worker_resize.rs`: `Size::in_force` moved to the core, so
  that the sizes with and without the proposal are computed by one function (T035).
- `core/coordination/worker_tuning/proposal.rs`: `size_change`, beside `memory_change` (T035).
- `packages/protocol/schema/client-api.schema.json`, `src/generated/client-api.ts`: `mise run api-types`.
- `packages/protocol/tests/api.test.ts`: its fake lists every method of the client interface.

## Full paths, for `plan-drift.sh`

The same files as above, spelled out; the reasons are the ones given there.

- UNPLANNED `apps/client/src/features/coordination/ProposalBody.tsx`
- UNPLANNED `apps/client/src/features/coordination/ProposalRoom.tsx`
- UNPLANNED `crates/micold-core/src/coordination/cluster_room.rs`
- UNPLANNED `crates/micold-core/src/coordination/mod.rs`
- UNPLANNED `crates/micold-core/src/coordination/worker_resize.rs`
- UNPLANNED `crates/micold-core/src/coordination/worker_tuning/proposal.rs`
- UNPLANNED `crates/micold-core/src/platform/client_api/classify.rs`
- UNPLANNED `crates/micold-core/src/platform/client_api/messages.rs`
- UNPLANNED `crates/micold-orchestrator/src/coordination/holds.rs`
- UNPLANNED `crates/micold-orchestrator/src/coordination/mod.rs`
- UNPLANNED `crates/micold-orchestrator/src/coordination/proposal_room.rs`
- UNPLANNED `crates/micold-orchestrator/src/coordination/web.rs`
- UNPLANNED `crates/micold-orchestrator/src/coordination/worker_resize.rs`
- UNPLANNED `crates/micold-orchestrator/src/platform/ws.rs`
- UNPLANNED `packages/protocol/src/api.ts`
- UNPLANNED `packages/protocol/src/generated/client-api.ts`
- UNPLANNED `packages/protocol/src/mock/index.ts`
- UNPLANNED `packages/protocol/src/real/RealOrchestratorApi.ts`
- UNPLANNED `packages/protocol/tests/mock.test.ts`
- UNPLANNED `packages/protocol/tests/real/coordinators.test.ts`
- MISSING `core/coordination/cluster_room.rs`
- MISSING `core/coordination/mod.rs`
- MISSING `core/platform/client_api/classify.rs`
