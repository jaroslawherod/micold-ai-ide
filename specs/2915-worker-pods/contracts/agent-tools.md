# Contract: the coordinator's tools and messages

Holds where the orchestrator makes pods from a template. Elsewhere every tool answers as before (FR-006). No text names a daemon
or a pod.

## Tools

| Tool | Now |
|---|---|
| `start_task` | Within 10 s: `{"task": id, "unit": ref, "state": "starting"}`, or a refusal. The access check (#2816) gets 5 s; a GitHub that is silent is "not verified", as today |
| `create_worktree` | The same: `{"ref": ref, "state": "starting"}` |
| `cancel_task` | Also for a task whose worker is starting. A running one stays `task_running` |
| `close_unit` | Takes the `ref` that `start_task` answers as well, starting or running. On a starting unit: cancels the start. Else as today; the answer adds that the pod is released, or kept when work is unsaved, and `lost` when its volume was found gone with what was not pushed |
| `delete_worktree` | On a starting unit: cancels the start. Else ends the session at once, checks, and answers within 10 s: `released`, `kept` with the unsaved work, or `checking`; `released` has `lost` as for `close_unit` |
| `start_capacity` | Adds `places: {limit, taken}` and, during a hold, its cause |
| every tool that needs the worker's session | `starting` until it runs |

## Refusals

| Code | When | Text says |
|---|---|---|
| `no_capacity` | no place | "all 10 places for daemons are taken" |
| `no_capacity` | FR-015 | "a coordinator is waiting for room"; for a task: "you are told when to try again" |
| `no_capacity` | template or cluster not readable | that it could not be read |
| `removed` | the coordinator is being removed; also "was" for a call already past the role check (a new call after the removal is not a coordinator's) | that it is being removed; no task stays queued |
| `no_repository_url` | a repository of the project has no URL | which one, and that the project needs it |
| `starting` | the session does not run yet | that the worker is starting |

## Messages (durable, each once)

| Event | Key | Body |
|---|---|---|
| `worker_started` | `worker_start:<start_id>` | task, ref |
| `worker_start_failed` | `worker_start:<start_id>` | task, cause, attempts; that the task is not announced again: start it again when the cause is cured |
| `worker_no_room` | `worker_start:<start_id>` | task, the cluster's reason, that it is told when to try again |
| `worker_kept` | `worker_kept:<unit>` | ref, `UnsavedWork` or that it could not be read |
| `worker_unreachable`, `worker_back` (M2) | `worker_unreachable:<unit>:<unlinked_since>` and the same with `:back` | task, ref, cause, what to do next: `worker_back` says whether the session resumed |
| `worker_lost` (M2) | `worker_lost:<unit>` | task, ref, branch, that work that was not pushed is gone, what to do next |
| `capacity_free` | `capacity_free:<coordinator>:t<told_at>` | as today: every task of that coordinator that can be started now; when it is sent: research R7 |

A message is stored in the transaction of the change it tells. The three ends of a start share one key, so a start has exactly one. A cancelled start sends none to the coordinator that cancelled
it, and `worker_start_failed` with the cause "cancelled by the user" when a user did.

## Cause keys (`worker.pod.*`)

`not_online`, `failed`, `image`, `storage`, `clone_broken_off`, `clone_timeout` count as failed attempts. `clone_refused`,
`repository_empty`, `no_template`, `retention_keep` end the start at once. `no_place`, `no_node`, `quota`,
`listener_not_running` are waits. `lost`, `unreachable` belong to a worker that has run.
