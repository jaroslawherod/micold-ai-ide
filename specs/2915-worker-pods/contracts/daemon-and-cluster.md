# Contract: the daemon link and the instance resource

## Daemon request `CheckUnsavedWork` (capability `unsaved-work/1`)

Request: `req`, `repositories: [{label, project}]`, `saved: [commit id]` (pull request heads the orchestrator has seen, up to 200).
Answer: `UnsavedWork` ([data-model.md](../data-model.md)). It changes nothing in a worktree or index
(`GIT_OPTIONAL_LOCKS=0`); it only updates `refs/micold/saved/*`. It answers within 8 s or says `unknown`.
It reads every worktree of the repository, not only the unit's, and the project root.

The protocol version rises by one; `MIN_COMPATIBLE_PROTOCOL_VERSION` stays. A daemon without the capability gives
`unknown: not supported`: its pod is kept.

## Clone failures

The project-add failure gains `reason`: `refused` (authentication, not found, forbidden), `empty` (no commit), `broken_off`
(everything else). Missing means `broken_off`.

## `DaemonInstance` with role `worker`

| Field | Value |
|---|---|
| `templateRef` | the install's template |
| `role` | `worker` |
| `parent.name` | `coordinator-<coordinator id>`; not looked up (R3) |
| `daemonId`, `displayName` | as for a coordinator; "worker <coordinator's name> <8 hex>" |

The listener treats it as it treats a coordinator's, with `settings_for(template, Role::Worker)`: finalizer, claim, secrets,
Deployment, rollouts, release. Different is only:

- a claim that is being deleted, or gone while the workload exists: `DeleteWorkload` and status `Failed`, `IdentityMissing`,
  message "the volume is gone". The instance is not made again on an empty claim (R12, M2). Until M2 it behaves as a coordinator's.

An instance of role `worker` that an older version left as `Pending/Unsupported` is made like any other. `Reason::Unsupported` stays
in the enum and is written by nobody.

## Status reasons (all instances)

| Reason | Meaning now |
|---|---|
| `Unschedulable` | the scheduler found no node (`PodScheduled=False`), with its message, at once |
| `QuotaExceeded` | also when the ReplicaSet could not create the pod |
| `StorageFailed` | also when the pod waits for a claim that cannot be bound |

These three rules are pure functions in `micold-core/src/daemon_instance/`, tested on recorded status objects of the
Kubernetes version the kind stack uses.

## Chart

`daemonTemplate.maxInstances` 10 (local 4). No new object and no new permission: the listener may already read, create and delete
what a worker needs. Reading `ReplicaFailure` is part of the Deployment's status.
