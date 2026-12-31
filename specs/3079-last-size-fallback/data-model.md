# Data model: 3079

## `DaemonInstance.spec.keepLastSize` (custom resource)

Boolean, default false, left out when false. Worker only: `refusal()` and the CRD's validation refuse it for a coordinator. The next pod takes the sizes of `status.applied`. It holds no size.

## `worker_pods.last_size` (nullable text, JSON), `WorkerRecord.last_size: Option<LastSize>`

| Field | Meaning |
|---|---|
| `size: Option<Size>` | the last size while the worker waits; `None`: not readable any more |
| `out_of_memory: bool` | its last failure is a kill for want of memory under at most this size |
| `choice: Option<Choice>` | the last choice made |

`Choice`: `by` (user), `at` (Unix seconds), `size` (last size), `in_force` (size in force then), `counted` (limits that the refusing quota counted), `stage`, `flag_may_be_set: bool`, `ended_at`.

`Stage`:

```text
Asked ──`Change::Back`: session up, pod of `size`──▶ Back
  ├────the bound pod asks for more than `size`────▶ HadRoom   (judged first)
  ├────value in force asks for no more / held, parked, discarded, unit over──▶ Over
  └────the flag was definitely refused────────────▶ NotStored
```

- At most one is `Asked` per row. A new choice replaces an ended one.
- `flag_may_be_set` is true from `Asked` until the flag is seen gone after the end, and at least 120 s after the end (a patch still on its way may land), unless the instance is gone.
- The kill rule (FR-013) reads `at` and `in_force.memory_mib` of a choice in each stage but `NotStored`.
- The app shows `Asked` and `HadRoom` until the worker is back, and `NotStored` while it waits; the others show nothing.
- The row is deleted with the pod, and the choice with it.

With `Asked`: `state = running`, `resize = starting`, no cause, `unlinked_since` = the time of the choice, `resize_memory` and `resize_cpu` = the last limits.

## Audit

`worker.last_size_chosen` and `worker.last_size_not_stored`: user, unit, project, last size, size in force.

## Room answer (not stored)

`proposal`, `answer: room | no_room | unknown`, `at`.

`Lack { resource, request }`: a pod of an instance that no node takes, and a resource that each open node lacks for it. From `status.reason = Unschedulable`, `status.message` and `status.wanted`.
