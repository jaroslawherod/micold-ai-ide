# Contract: cluster and daemon

## Rights (Helm)

| Who | Added |
|---|---|
| Orchestrator | `workersettings`: get, list, create, patch, delete. Nothing on pods, claims, secrets; templates stay read-only |
| Listener | `workersettings`: get, list, watch. `pods`: patch (to open its gate) |

`crds/workersettings.yaml` is generated from the Rust types like the two others. Its objects are no part of the chart. `Chart.yaml` gets `kubeVersion: ">=1.30.0-0"`. Values: `workerLimits.memory.min|max`, `workerLimits.cpu.min|max`, rendered into the DaemonTemplate.
Helm does not upgrade files under `crds/`: the install page says which CRDs to apply, as it does for the earlier fields.

## Listener, for a worker instance

"The pod" is the newest pod of the instance that is not being deleted. It is *placed* when it is bound to a node and has not ended. It is *not placed* when it waits at the gate, finds no room, has ended (evicted), or does not exist
(the quota refused it, or the ReplicaSet has not made it yet). A Deployment of a worker has `RollingUpdate`, `maxSurge: 0`, `maxUnavailable: 1` (research R2). The first row that fits is done.

| Seen | Done |
|---|---|
| `suspended`, deletion, lost volume | as today |
| The WorkerSettings cannot be read (error, not "absent") | no pod made, no pod template replaced, no gate opened; tried again. A start that waits for them is `Pending` (`Creating` when its volume was made before, `Starting` after a suspension) with `Internal` and a message that says so |
| No workload | made with the values in force; the pod template has the gate and both hashes |
| `suspended` becomes false | the pod template is brought up to date before the scale to 1 |
| Template missing or invalid, the pod waits at the gate, the project's values are those it was made from (`worker-settings-source`) | the gate is removed, as the next-to-last row says: the worker comes back in the pod it had, as today |
| Template missing or invalid, the pod waits at the gate, the values are others | the gate stays; `Starting` with `TemplateMissing` or `TemplateInvalid` and a message that says what waits. Decided again when the template is repaired or the values are back. The worker's absence is reported as #2915 FR-034 has it, with that reason |
| Template missing or invalid, any other pod | as today: nothing |
| Template or settings hash differs, the pod is **not placed** | config Secret and pod template replaced at once, from the template and the values of now. No slot of `rolloutConcurrency` is needed and `RolloutPending` is not set: nothing runs that a rollout could disturb, and a failed rollout of another worker must not keep this one away |
| Template hash differs, the pod is placed | rollout as today, with its slot; the new pod template also has the values in force |
| Only the settings hash differs, the pod is placed | nothing; `status.applied` keeps the old hash; the phase stays |
| Both hashes right, the pod waits at the gate | the gate is removed once every other pod of the instance is gone, has ended, or is more than 10 s past its `deletionTimestamp`; until then looked at again every 2 s |
| Both hashes right, the pod is past the gate | as today |

A worker whose pod is not placed is `Starting` or `Updating`. It counts in `others_rolling` as `rolling()` has it today: a gated pod that is `Starting` without a reason counts, and so does an `Updating` one without `RolloutPending`; one that is `Starting` with a reason (no room, quota, template missing or invalid) does not.

`PodScheduled=False` with the reason `SchedulingGated` is not `Unschedulable`.

## Link

- Daemon to orchestrator: the facts of data-model.md. A worker that starts again in the same pod reports `pod_starts` above 1 and holds its startup resume until it gets `WorkerResume`, without a time limit (research R5). It holds only under an orchestrator whose verdict lists `worker-hold/1`: linked to one from before that, as after a rollback, it goes on at once, since nobody would release it.
- Orchestrator to daemon: `WorkerResume {go}`: the startup resume may run. `WorkerHold`: answered `held` (no turn runs and none starts until `WorkerResume` or the end of the process) or `busy`. A daemon that can do both announces `worker-hold/1` and says `resume_held` in its facts while it holds; `WorkerResume` is repeated until it does not. It is released in every state of its worker, also while that starts or is over, unless its pod is about to be suspended. While it holds, input typed into a terminal waits in its order (and is lost with the pod, of which the daemon's log warns with the count), and a text submitted to a terminal is refused. Of an older one the orchestrator goes by the sessions that it lists.
- Neither request has a field for a setting (FR-037). The daemon holds only when `worker.toml`, a second file beside `daemon.toml` in the config Secret, says so (`hold_resume = true`). Only the new builder writes it, so an older pair does not wait, and an older daemon image ignores the file (`daemon.toml` refuses unknown keys, so nothing is added there). Delivery 2 adds `settings_source` (the hash of the project's values that the pod was made with, as in `micold.dev/worker-settings-source`), `startup_script` and the table `env`, all in that one file, without the values that no worker can have. A file that cannot be read is no script and no variable, and stops nothing.
