# Data model: coordinator worker tuning (#2996)

## In the cluster

### `WorkerSettings` (new kind, one per project)

Name: `project-` and the first 16 hex digits of SHA-256 over tenant and project id. Written by the orchestrator, or an administrator.

| Field | Meaning | Rule |
|---|---|---|
| `spec.project` | project id | immutable |
| `spec.memory`, `spec.cpu` | `{value, aboveLimit?}`; quantities | `aboveLimit` is the largest limit it was confirmed against (FR-018, FR-019) |
| `spec.model`, `spec.effort` | `{value}` | |
| `spec.startupScript`, `spec.instructions` | `{value}` | up to 64 KiB each, delivery 2 |
| `spec.env[]` | `{name, value}` | unique name, delivery 2 |
| `spec.skills[]`, `spec.hooks[]`, `spec.mcpServers[]` | `{name, content}` | unique name, up to 64 KiB each, delivery 2 |
| `spec.changes[]` | `{setting, id}`: the last confirmed change of each setting, also of one that has no value now | unique `setting` (list map), in the same write as the value; kept when the value is removed |
| `metadata.annotations["micold.dev/fence"]` | last fence (research R8) | |

A setting reads as "changed in the cluster" when its entry in `spec.changes` is not its newest row in `worker_changes`, or when the value (or its absence) is not what that row wrote. So a value that an administrator
adds, edits or removes shows, and a confirmed removal does not. This compares for the display only; the resource alone decides the value. All values and entries together: at most
512 KiB (FR-039), checked by the orchestrator. An invalid value written in the cluster (not a quantity, for example) is ignored for the pod and shown with that reason; the default applies.

### `DaemonInstance` (additions)

- `spec.workerSettingsRef.name?`: worker only, may be set once.
- `status.lastTermination?`: `{reason: OutOfMemory|Error|Evicted|Other, exitCode?, finishedAt, memoryLimit, podName, restartCount}`; the newest, kept over pods. The last two say which restart it explains (R5). The listener records every container end, also exit code 0 (`Other`). Only a failure (FR-002) becomes the unit's last failure and evidence. When the daemon started again and `restartCount` did not rise far enough to explain it (the kubelet lost the count, or the status is not yet written), no record explains this start: rule 3 of R5 holds until a newer status does, or the values in force are no larger than the pod's limit (rule 1).
- `status.restarts?`: container restarts and replaced pods since the instance was made.
- `status.countedPod?`: `{name, restarts, created}`: the pod that `restarts` counts now, its container restarts that are counted already, and when it was made in Unix seconds: only a pod made later is counted next. Without it a replaced pod could not be told from a restarted container.
- `status.applied?`: `{settingsHash, memory, cpu}` of the pod that was last bound to a node, kept while there is none.
- `status.wanted?`: the same, read from the Deployment's pod template, whenever no pod of the instance is bound to a node: the pod waits at the gate, finds no room, or does not exist because the quota refused it. Absent once a pod is bound, and while suspended.

"Bound" looks at the instance's newest pod that is not being deleted (R2).

No new phase. A pod that waits at the gate is `Starting` (`Updating` in a rollout) without a reason; with `TemplateMissing` or `TemplateInvalid` when it waits for the template.

### `DaemonTemplate` (addition)

`spec.workerLimits?`: `{memory: {min, max}, cpu: {min, max}}`, default 1Gi to 12Gi and 500m to 8. `refusal()` checks min ≤ max. Not in the template hash.

### Effective value (pure, `micold-core/src/fleet/daemon_instance/worker_settings.rs`)

1. No project value: the template's.
2. Within the limits: the value.
3. Below the smallest: the smallest, marked *cut*.
4. Above the largest: the value, marked *above the limit*, when `aboveLimit` is set and the largest limit now is not lower than it; else the largest, marked *cut*.

## In the database (migration `0040_worker_tuning.sql`, SQLite and PostgreSQL; all rows carry `tenant_id`)

### `worker_evidence`

`id`, `project`, `coordinator`, `unit`, `task`, `kind` (`out_of_memory`, `error`, `evicted`, `no_room`, `script_failed`, `could_not_start`, `unknown`, `memory_use`, `cpu_use`), `measured`, `value_in_force`,
`exit_code?`, `count`, `first_at`, `last_at`, `last_source`. Unique on `(tenant_id, unit, kind, value_in_force)`: a repeat raises `count` and `last_at`. `last_source` (the end's time, or daemon start and kill counter) makes the same event count once.
Deleted 30 days after `last_at`, or with the project (FR-040). `value_in_force` is in whole MiB (`worker_tuning::memory_value`), which is all a daemon can tell of its limit, so that the listener and the daemon name one limit alike.

### `worker_proposals`

`id` (also the id of its question), `project`, `setting` (`memory`, `cpu`, `model`, `effort`, `startup_script`, `instructions`, `env:<name>`, `skill:<name>`, `hook:<name>`, `mcp_server:<name>`), `old_value?`, `new_value?` (none: remove), `reason`, `evidence` (JSON copy),
`user_asked`, `above_limit?`, `limits` (at creation), `coordinator`, `replaces?`, `state`, `answered_by?`, `answered_at?`, `note?`, `created_at`.
Unique partial index on `(tenant_id, project, setting)` where the state is `open` or `applying` (FR-011).

```text
open ──confirm──▶ applying ──value is in the resource──▶ confirmed
  ▲                  │
  └──not written─────┘
open ──▶ declined | withdrawn | outdated | replaced      (all final; so is confirmed)
```

- A newer proposal in the same transaction sets the old one to `replaced`, closes its question and inserts its own. While the old one is `applying`, the call waits up to 10 seconds for the outcome and then checks itself
  against the new value; after that it is refused with "a confirmation is being stored, try again".
- `applying` exists exactly while the proposal has its row in `worker_settings_writes`.
- `outdated` (its `note` says why): at a confirmation, and when a change, a revert, or a new limit or template value is seen (FR-016).

### `worker_changes`

`id`, `project`, `setting`, `old_value?`, `old_above_limit?`, `new_value?`, `new_above_limit?`, `proposal?`, `reverts?`, `coordinator?`, `by_user`, `reason`, `at`. `old_value` and `new_value` are empty for "no value". `at` rises within a project, so that it orders its changes. A revert has no `proposal` and no `coordinator`, and the reason `Takes back the change from X to Y.`
Never read to decide a value in force (FR-026). A change can be reverted when `spec.changes` still names it for its setting and the resource has what it wrote. This holds for a removal too: its revert puts `old_value` back,
and the revert of a first value removes it. Else the answer is `not_in_force`.

### `worker_settings_writes`

The write that is under way (R8), of a confirmation or a revert: `project`, `setting`, `change_id`, `proposal?`, `reverts?`, `by_user`, `by_name`, `at`, `old_value?`, `old_above_limit?`, `new_value?`, `new_above_limit?`: all that the row of
`worker_changes` gets, because after a crash the cluster no longer has the value before. `by_user` is the id for the audit; `by_user` of `worker_changes` and `answered_by` of a proposal are the name. Primary key `(tenant_id, project, setting)`: a second one is refused with
`settling`. The row goes in the transaction that stores the change, or that gives the write up.

### Columns

- `worker_pods`: `model_of_project`, `effort_of_project` (0 or 1: the pick of the start was the project's value; the diagnostics say so while the session still has it), `resize` (`none`, `held`: its daemon holds and nobody can say yet whether it may resume, `holding`, `suspending`, `starting`, `waiting_for_room`), `resize_memory?`, `resize_cpu?`, `failure` (last failure, JSON), `memory_peak?`, `memory_peak_at?`, `measurements?` (the last measured values with their time, JSON, so that a gone or unreachable worker still shows them, FR-003). Delivery 2, migration `0041`: `script_result?`, `not_in_effect?` (this worker's last report, JSON, for its diagnostics; the second with the source hash of its pod).
- Delivery 2, migration `0042`, two tables that outlive `worker_pods`, whose row goes when a unit is released; their rows go with the project:
  - `worker_script_told`: `project`, `coordinator`, `script_hash`, `told_at`; primary key `(tenant_id, project, coordinator, script_hash)`. A row means this failure was told (FR-021). A confirmed change of the script or a revert deletes the project's rows; each look at the project's values deletes the rows of any script but the one in the cluster, which needs no memory of the one before. So an earlier script taken again is told again. Only a failure of the script in force is told.
  - `worker_setting_reports`: `project`, `setting`, `unit`, `value_hash` (of the value it is about: a row about another value than the one in force is not shown, so an edit in the cluster needs no deletion), `reported_at`, `script_result?`, `because?`; primary key `(tenant_id, project, setting)`: the newest report of the project's workers, which the project's worker settings show. Only a report from a pod built with the value in force writes or deletes a row (its `micold.dev/worker-settings-source`, R3, is that of the values in force: the script or setting it reports on is the current one); a report from an older pod changes only that worker's `worker_pods` columns. A newer such report that no longer lists the setting, or a change of that setting, deletes the row.
- `coordinators`: `last_user_prompt_at` (R11).

## On the link (`DaemonFacts`, all optional, additive)

`memory_peak_mib`, `memory_peak_at`, `oom_kills`, `cpu_use_milli`, `cpu_limit_milli`, `cpu_high_since?`, `disk_free_mib`, `process_started_at`, `pod_starts` (starts of the daemon in this pod, R5), `resume_held?` (true while it keeps its sessions from working, sent at once when it changes), `script` (`{hash, result: ok|failed|timed_out, exit_code?, duration_ms, tail}`; masked, 4 KiB; delivery 2), `not_in_effect[]` (`{setting, because}`; delivery 2).

## Checks of a proposal (pure, `micold-core/src/coordination/worker_tuning.rs`), in order

1. The project is registered and in the coordinator's selection, and the coordinator is not being removed (all three read again in the transaction that stores the proposal, under the lock of the board, which a deletion takes too); the orchestrator makes worker pods here.
2. The setting can be changed (FR-025) and is supported by this delivery.
3. Form of the value: quantity, a model of `MODEL_SHORTCUTS` (`sonnet`, `opus`, `haiku`: what every picker of a worker's model offers; the orchestrator has no list of what a worker's CLI reports), an effort level, size, total size, name; no credential, no reserved variable, no permission rule (FR-020 to FR-024, FR-039).
4. It differs from the value in force.
5. Memory and CPU: not below the smallest limit, at most double the value in force; above the largest: marked (FR-018).
6. Same value, reason and evidence as the coordinator's own open one: answered with that one (FR-011).
7. After a decline, for the same value, or for memory and CPU a value in the same direction: newer evidence or `user_asked` (FR-012); for a raise the newer record is itself one that rule 8 takes. Another value passes. For settings other than memory and CPU, evidence is any failure record.
8. A raise: evidence under the value in force (FR-013) or `user_asked` (FR-014).
