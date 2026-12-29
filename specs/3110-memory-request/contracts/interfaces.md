# Contracts: what #3110 adds

Extends [#2996's contracts](../../2996-coordinator-worker-tuning/contracts/). All of it is additive.

## Agent tools

- `propose_worker_setting`: `setting: "memory_request"`, with a quantity or `remove: true`. New refusal codes:
  - `above_memory_limit`: "the memory request can be at most the memory limit in force, 6Gi".
  - `below_memory_request`: "the project's memory request, 4Gi, would be above this memory limit: change the request first".
- `list_worker_settings` and `get_worker_diagnostics`: `settings[]` has `memory_request` after `memory`, with `value`, `source`, `mark?`, `allowed`, `waiting_value?`.
  - New `source`: `memory_limit`, for a request that follows the limit. It goes before `cluster`.
  - New `mark`: `cut_to_memory_limit`.
  - A request that a running pod has and the next one does not: `source` is `memory_limit` when it equals the pod's own limit and no confirmed change wrote it; else it is found as for the limit.
- `get_worker_diagnostics`: `memory` gets `request`. `waiting_for_room.memory` is the request, or the limit when a quota refused that.
- `evidence[]`: `request_in_force` for the kinds that name memory (`out_of_memory`, `evicted`, `evicted_for_memory`, `memory_use`); a record from before has the value of `value_in_force`; `"unknown"` when it was not known, which the card shows as "request not known". New kind `evicted_for_memory`. `last_failure.reason` and the `reason` of `worker_failed` and `worker_interrupted` stay `evicted`; their `cause` says "for want of memory".
- The tool descriptions (`platform/mcp/tools.rs`) and `prompts/coordinator.md` say: `memory` is the most a worker may use, and a worker above it is killed; `memory_request` is what the node reserves, and it is the limit while nobody set one. Lower the request when workers find no room and use less most of the time;
  raise it after an eviction or a kill; raise the limit after a kill or a peak near it.

## Client API

- `WorkerProposal.memory?: {now: PodMemory, next: PodMemory}` with `PodMemory {limit, request, follows}` (quantities; `follows`: the request is the limit because nobody set one). For an open proposal of `memory` or `memory_request`, once the cluster was read.
- `WorkerSettingRow`: the setting, source and mark above. `Cited.request_in_force?`.
- No new request. `answer_worker_proposal`, `worker_settings` and `revert_worker_change` take the new setting as they are.
- `KubernetesSettings` in the API schema does not change.

## Pod

`resources.requests.memory` is the request and `resources.limits.memory` the limit, both in bytes. Nothing else in the pod changes (BUG-3143: `requests.cpu` and `limits.cpu` may also differ, FR-023).

## Web client

In **Worker settings**, two rows of the same kind where one was:

```text
Memory limit     10 GiB
                 Confirmed for this project · Allowed: 1 GiB to 12 GiB
Memory request   10 GiB
                 The same as the limit · Allowed: 1 GiB to 12 GiB

Memory request   6 GiB  [Cut to the memory limit]
                 Confirmed for this project · Allowed: 1 GiB to 12 GiB
```

On the card of a proposal:

```text
Change the memory limit of the workers of shop?
Now     6 GiB          Proposed   10 GiB
…reason, evidence…
The next worker's pod
Memory limit  10 GiB   Memory request  10 GiB, the same as the limit
2 workers of this project get it with their next pod. A worker that ran out of memory starts again when its limit is raised.
```

- For the request the last sentence is "No worker is started again for it."
- "Now" is `memory.now` while the card is open, else the stored old value. A removal is proposed as "the same as the limit, 6 GiB", or as the template's value with "the administrator's default".
- In **Changes** the absence of a request is "none of its own".
- On a narrow screen the pairs and the pill wrap; nothing is cut off. The reading order is name, value, mark, source.
- A viewer sees all of it and no button.
