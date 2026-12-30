# Contracts: 3079

## Client API

**`continue_at_last_size { unit }`** — write; owner and operator; a user's request, no agent tool. Answer `ok`, also when the choice is already made.

| Refusal | When | Changes |
|---|---|---|
| `not_waiting_for_room` | another state, no such worker, given back or coming back (#2968), or the value in force no longer asks for more | nothing |
| `has_room` | its larger pod is on a node | nothing |
| `last_size_unknown` | `status.applied` is not there or not readable | nothing |
| `cluster_unavailable` | the instance could not be read | nothing |
| `not_stored` | the API server definitely refused the flag, or the installation's CRD does not know it. An unclear answer is `ok`: the driver goes on | the worker waits as before |

An older orchestrator refuses the unknown request as today; the client shows that it did not work.

**`get_proposal_room { proposal }`** — read, viewers too. Answer `proposal_room { proposal, answer, at }` with `answer` one of `room`, `no_room`, `unknown`, and `at` in Unix seconds. What cannot be read within 5 s is `unknown`,
not an error. Refused `not_open` for a proposal that is not open, `not_a_larger_size` for any other than a larger memory or processor, request or limit. This version does not answer `room`.

**`WorkerPodView.last_size`** (optional; absent from an older orchestrator):

| Field | Meaning |
|---|---|
| `stage` | `waits`, `starting` or `had_room` |
| `size` | `{ memory, memory_request, cpu, cpu_request }`, quantities; absent: not known, no choice |
| `waits_for` | the size of the next pod while `waits`, the same form |
| `not_stored` | the last choice was not stored; the worker waits and can be chosen for again |
| `out_of_memory` | it ran out of memory at `size` |
| `can_choose` | the choice is offered, to who may change a coordinator |

## Custom resource

`DaemonInstance.spec.keepLastSize: boolean`, default false. Written by the orchestrator with a merge patch; the patched object must have the value, else the CRD is older. Read by the listener. No change of any `Role`.

| Flag | `status.applied` | Pod | The listener |
|---|---|---|---|
| set | there | not placed | makes the pod from the last sizes, cut to a limit that was lowered since (plan, design 1); other values as in force |
| set | there | placed | leaves it |
| set | none | any | as without the flag |
| dropped | any | not placed | makes the pod from the values in force |
| dropped | any | placed | leaves it |

## Agent tools and messages

- `worker_back` after a choice that ended *back*: `cause` says that the workspace is up again with its last size, and which, because a user chose that in the app; `next` adds that the larger value waits for its next workspace. One message with the key of the absence, as today. After *had room* the message is today's, without the last size.
- `get_worker_diagnostics`, `list_queue`: while the choice is asked `state: "starting"` and `last_size: true`; after *had room* `last_size` is absent. Afterwards the diagnostics show the size it runs with and the larger value in force that waits for its next pod.
- `worker_waiting_for_room`: `next` adds that a user can let it go on at its last size in the app. No tool does that.
