# Data model: memory request apart from the limit (#3110)

Extends [#2996's](../2996-coordinator-worker-tuning/data-model.md). What is not named here stays.

## In the cluster

| Object | Field | Meaning and rule |
|---|---|---|
| `DaemonTemplate` | `roles.<role>.memory.limits` | may be above `requests`; below it, or no quantity: refused with `roles.<role>.memory.limits must be a quantity not below requests`. The schema of the CRD does not change. ~~The processor's rule stays~~ (BUG-3143, below) |
| `DaemonTemplate` | `roles.<role>.cpu.limits` | BUG-3143: may be above `requests`; below it, or no quantity: refused with `roles.<role>.cpu.limits must be a quantity not below requests` |
| `DaemonInstance` | `status.applied` / `status.wanted`: `cpuRequest?` | BUG-3143: the pod's processor request; absent: the same as `cpu`, its limit |
| `WorkerSettings` | `spec.memory` | the project's memory limit |
| | `spec.memoryRequest?` | NEW: the project's request, `{value, aboveLimit?}` |
| `DaemonInstance` | `status.applied` / `status.wanted`: `memoryRequest?` | NEW: the pod's request; absent: the same as `memory`, its limit |
| | `status.lastTermination.memoryRequest?` | NEW: the same, of the pod that ended |
| | `status.lastTermination.forMemory?` | NEW: true for an eviction for want of memory (R5) |

`spec.changes[]` names the setting `memory_request`.

BUG-3143, the processor in force: the limit is the project's `cpu` (held to the allowed range), else the template's limit; `PodValues` also has the request,
`min(template request, limit)` where the template sets its limit above its request, else the limit.

## Values in force (pure, `fleet/daemon_instance/worker_settings.rs`)

```text
limit   = the project's `memory`, held to the allowed range   | the template's limit, else its request
request = the project's `memoryRequest`, held to that range   → source project
        | the template's request, when its limit is above it  → source template
        | the limit                                           → follows, no mark of its own
request > limit → request = limit, mark `cut_to_memory_limit`
```

- The mark of the last cut wins: a request that was cut to the range and then to the limit is `cut_to_memory_limit`.
- A `memoryRequest` that is no quantity is ignored with "the memory request is not a quantity like 2Gi", and the next line of the table holds.
- `PodValues` gets `memory_request_bytes`; `memory_bytes` is the limit. Every pod has `requests.memory ≤ limits.memory` (FR-004).

## In the database (migration `0045_memory_request.sql`, or the next free number at merge; SQLite and PostgreSQL)

| Table | Change |
|---|---|
| `worker_evidence` | `request_in_force TEXT NOT NULL DEFAULT ''`: the request that the worker had; empty: the same as `value_in_force`; `unknown`: not known when the record was made (R5), which equals no request in force and so supports no raise of the request. `worker_evidence_once` is made again over `(tenant_id, unit, kind, value_in_force, request_in_force)`. New kind `evicted_for_memory` |
| `worker_proposals` | `old_basis TEXT`: of a `memory_request`, what its old value comes from (R4); null for every other setting |

`worker_changes`, `worker_settings_writes` and `worker_pods` do not change: a change of the request is a row with `setting = 'memory_request'`, and `measurements` is JSON, which gets `memory_request_mib?`, and beside it `memory_request_limit_mib?`, the limit that the request was read beside (R5). `worker_pods.resize_memory` is the limit of the pod under way, and for a worker that waits for room the size of R6.

## Checks of a proposal

The order is that of #2996; the rule "each other" comes before the allowed range, so that a request above the limit is always told the limit. For the two memory settings:

| Rule | `memory` (the limit) | `memory_request` |
|---|---|---|
| no change | a value: it is the limit in force. A removal: the project has none | a value: it is the request in force after the cut. A removal: the project has none |
| allowed range | as today | the same range |
| more than double | refused, also a removal | refused; not for a removal |
| each other | refused with `below_memory_request` when the project's own request, held to the range, would be above the new limit; for a removal, above the template's | refused with `above_memory_limit` when it is above the limit in force |
| a raise needs | `out_of_memory` or `memory_use` under the limit in force, or the user's word | `out_of_memory` or `evicted_for_memory` under the request in force, or the user's word. A removal is a raise when what holds without it is larger |
| outdated | also when it would now leave the project's request above it | when `old_basis` is another one, and by the rows above. Not because the limit it follows changed. `recheck` skips "a raise needs" for a removal (R4) |

## States

No new state. A worker waits for room (`waiting_for_room`) when its next pod asks for a larger memory or processor request than the last one, or a larger limit under a quota that counts that resource's limit (BUG-3143).
