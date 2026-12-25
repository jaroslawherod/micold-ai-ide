# Contract: cluster and daemon

## Rights (Helm)

| Who | Added |
|---|---|
| Orchestrator | `workersettings`: get, list, create, patch, delete. Nothing on pods, claims, secrets; templates stay read-only |
| Listener | `workersettings`: get, list, watch. `pods`: patch (to open its gate) |

`crds/workersettings.yaml` is generated from the Rust types like the two others. Its objects are no part of the chart. `Chart.yaml` gets `kubeVersion: ">=1.30.0-0"`. Values: `workerLimits.memory.min|max`, `workerLimits.cpu.min|max`, rendered into the DaemonTemplate.
Helm does not upgrade files under `crds/`: the install page says which CRDs to apply, as it does for the earlier fields.

## Listener, for a worker instance

| Seen | Done |
|---|---|
| No workload | made with the values in force; the pod template has the gate and the settings hash |
| Template hash differs | rollout as today; the new pod template also has the values in force |
| Only the settings hash differs, a pod is bound to a node | nothing; `status.applied` keeps the old hash; the phase stays |
| Only the settings hash differs, the pod is not placed (gated, or no room) | config Secret and pod template replaced |
| Gated pod with the right hash | the gate is removed |
| `suspended` becomes false | the pod template is brought up to date before the scale to 1 |
| The WorkerSettings cannot be read (error, not "absent") | no pod made, no gate opened; tried again |
| `suspended`, deletion, lost volume | as today |

`PodScheduled=False` with the reason `SchedulingGated` is not `Unschedulable`.

## Link

- Daemon to orchestrator: the facts of data-model.md. A worker that starts again in the same pod reports `pod_restarted` and holds its startup resume.
- Orchestrator to daemon: `WorkerResume {go}`: the startup resume may run. `WorkerHold`: answered `held` (no turn runs and none starts until `WorkerResume` or the end of the process) or `busy`.
- Neither request has a field for a setting (FR-037). The daemon holds only when `daemon.toml` says so (`[worker] hold_resume = true`), which only the new builder writes, so an older pair does not wait.
