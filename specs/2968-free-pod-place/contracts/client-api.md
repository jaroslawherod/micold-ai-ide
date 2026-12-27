# Contract: client API and agent tools (#2968)

## `WorkerPodView` (additive; `mise run api-types` regenerates the schema and TypeScript)

| Field | Type | Meaning |
|---|---|---|
| `without_pod` | `Option<WithoutPod>` | present when the worker's pod is given back or coming back |
| `WithoutPod.since` | `i64` | FR-012 |
| `WithoutPod.last_active` | `Option<i64>` | |
| `WithoutPod.checked_at` | `Option<i64>` | when `unsaved` was read |
| `WithoutPod.coming_back` | `Option<ComingBack>` | `WaitingForRoom` or `Starting`; absent while nobody wants it |

`state` stays (`kept`, `running`, ...). `cause`/`cause_detail` carry why it did not come back. `unsaved` is also filled for a parked or
held worker without a pod. `can_discard` stays true only when the unit is over. `start_worker_session` is accepted for a worker without a
pod (finished or parked) and answers `Ok` before the pod exists; refused while on hold, as today.

## Agent tools (FR-012, FR-015)

`list_children` and the board tools give the same row: `pod: "kept files, no place"`, `unsaved`, `waits`/`cause`. No tool says that such a worker
holds a place or cannot be reached, and none names a pod or daemon (#2778 FR-013). New message only: the mark of a worker that was told
unreachable cleared because its workspace was put away (FR-004).
