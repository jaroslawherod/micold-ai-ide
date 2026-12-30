# Agent tools and cluster: 3247

## Tools

No tool gets an argument, and no tool is new (FR-007).

- `list_queue`: each task gets `settings: { <setting>: { in_force, source } }`; each board of a project gets the same for the settings with a coordinator level, resolved for the coordinator that asks. `auto_fix` stays as it is beside it.
- `list_worker_settings`: model and effort name the coordinators whose value goes first.
- `propose_worker_setting` for the model or effort: the answer and the user's question name these coordinators.
- Refusal of a named model or effort (code as today): `the {setting} {value} is in force here, set for {this task | this coordinator | the project and confirmed by a user}, so nothing was started on {named}: leave {setting} out`. The hint at `propose_worker_setting` follows only when the project is the source.
- `capacity_free`: as today, for the tasks that do not start by themselves with their coordinator's value.

## `DaemonInstance`

`spec.taskSizes: { memory?: string, cpu?: string }`, optional, quantities as in `WorkerSettings`. For a worker only (a new validation rule); it may change and be removed at any time, by a merge patch. The operator lays them over the project's values before the cut to the template's limits. The hashes on the pod and `settings_source` in `worker.toml` are those of the values with the task's.

`status.taskSizes`, optional: the `spec.taskSizes` that the operator read at `observedGeneration`. The task shows `not_applied` when the answer to the patch or the created resource has no `taskSizes` (old CRD), or when `observedGeneration` is current and `status.taskSizes` is not the one of the spec (old operator).
