# Drift M2: the diff against the paths tasks.md names

## Written short in tasks.md

`client/` is `apps/client/src/features/coordination/`, `orch/` and `orch-tests/` as in [drift-M1.md](drift-M1.md).

| Planned | Changed |
|---|---|
| client/WorkerPod.tsx | apps/client/src/features/coordination/WorkerPod.tsx |
| client/worker.ts | apps/client/src/features/coordination/worker.ts |
| orch-tests/last_size.rs | crates/micold-orchestrator/tests/orchestrator/worker_pods/last_size.rs |
| orch/coordination/worker_calls.rs | crates/micold-orchestrator/src/coordination/worker_resize.rs |

The `next` text of `worker_waiting_for_room` is written by `waits_for_room` in `worker_resize.rs`, not in
`worker_calls.rs` as T030 says.

## Named by their file name only

- `apps/client/tests/features/coordination/workerPod.test.tsx` (T026)
- `apps/client/e2e/coordinator-workers.spec.ts` (T027)

## Named by no task

- `apps/client/src/platform/api/errors.ts`, `apps/client/tests/i18n/refusal-reasons.test.ts`: the texts of the
  refusals of the choice (T028, FR-023); every reason has one, and the test lists them.
- `packages/protocol/src/api.ts`: exports `LastSizeView` and `PodSize` for the client (T028).
- `packages/protocol/src/mock/index.ts`: the mock states, which T028 names by their directory only; a chosen worker
  is `running` there, as the server sends it.
