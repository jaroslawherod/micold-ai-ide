# Data model: #2689

API group `micold.dev`, version `v1alpha1`, namespaced, in the sessions namespace (`provisioner.namespace`). Types live in `micold_core::daemon_instance` (new). Field names are camelCase in the CRs.

## DaemonTemplate (`daemontemplates`, short `dtpl`)

| Field | Type | Rule |
|---|---|---|
| `spec.image` | string | required; non-empty; the daemon image (FR-001) |
| `spec.roles.coordinator` | `Resources` | required: `cpuMilli` (int, 50..64000), `memoryBytes` (int, >= 64 MiB) |
| `spec.roles.worker` | `Resources` | required, unused for pods in this version (FR-008); same bounds |
| `spec.storage.size` | quantity string | required; e.g. `5Gi` |
| `spec.storage.className` | string | optional |
| `spec.storage.retention` | `delete` \| `keep` | default `delete`; what release does to the volume claim |
| `spec.allowedSecrets` | list of `{signIn: <cli>}` | credentials an instance's pod may mount (maps to `AllowedSecret::SignIn`); default none |
| `spec.maxInstances` | int >= 1 | default 4 |
| `status.observedGeneration`, `status.instances` | int | written by the listener: how many instances count against `maxInstances` |

Validation beyond the schema (`DaemonTemplateSpec::refusal`, core): resource bounds, quantity parse, duplicate `allowedSecrets`. An invalid template gives instances `Pending/TemplateInvalid`.

## DaemonInstance (`daemoninstances`, short `dinst`)

`metadata.name` = `pod::names(daemonId).pod` (`micold-<slug>`), so a crashed orchestrator re-finds it (spec edge case). Finalizer `micold.dev/daemon-instance`.

| Field | Type | Rule |
|---|---|---|
| `spec.templateRef.name` | string | required; DNS-1123 |
| `spec.role` | `coordinator` \| `worker` | required |
| `spec.parent` | `{name}` | required when `role: worker`, forbidden for `coordinator` |
| `spec.daemonId` | string | required; the orchestrator's daemon id (pod names, labels, link registration); 1..64, `[A-Za-z0-9_.-]` |
| `spec.displayName` | string | required; 1..80 chars, no control characters |
| `spec.suspended` | bool | default `false`; D8: delete the pod, keep the volume |
| `status.phase` | `Pending` \| `Creating` \| `Starting` \| `Ready` \| `Suspended` \| `Failed` \| `Terminating` | FR-002 plus `Suspended` |
| `status.reason` | string (CamelCase code) + `status.message` plain words | see Reasons |
| `status.podName` | string | the pod, once created |
| `status.templateGeneration` | int | template `metadata.generation` the pod was built from |
| `status.attempts` | int | listener retries so far (FR-017) |
| `status.lastTransitionTime` | RFC 3339 | |
| `status.observedGeneration` | int | instance generation last reconciled |

Nothing else is accepted: no image, command, env, volume, host path, privilege, service account (FR-005). The structural schema prunes or rejects; the listener builds pods only from the template.

### Phases and transitions

```
Pending --(template valid, below maxInstances, role coordinator)--> Creating
Creating --(Secrets, PVC, Pod created)--> Starting
Starting --(pod Running, init containers done)--> Ready      (daemon online is the orchestrator's, FR-014)
Ready --(pod gone)--> Creating                                (repair, FR-003, US4)
any except Terminating and Failed --(suspended=true)--> Suspended --(suspended=false)--> Creating   (volume claim kept; same claim reused)
Starting|Creating --(attempts > 5 or fatal cluster error)--> Failed   (terminal until replaced, FR-017)
any --(deletionTimestamp)--> Terminating --(all owned objects gone)--> finalizer removed   (Terminating beats Suspended: a suspended instance that is deleted follows the retention setting)
Failed --(suspended flips)--> Failed   (no Suspended->Creating without replacement; attempts are not reset, FR-017)
role worker --> Pending reason Unsupported   (FR-008, never creates anything)
```

### Reasons

`TemplateMissing`, `TemplateInvalid`, `TemplateFull` (maxInstances), `Unsupported` (worker), `ImagePull`, `Unschedulable`, `QuotaExceeded`, `CrashLoop`, `StorageFailed`, `EnrollmentTokenUnavailable` (orchestrator endpoint unreachable or refusing; retried inside the bound), `NameClash` (a pod, Secret or claim of the daemon's name exists without this instance's label; never adopted or overwritten), `Internal`. Messages are plain words and never carry a secret value or the token (FR-012; a core test scans every reason message and event string for the token pattern).

## Objects the listener creates per instance

By `pod::build`: Pod `micold-<slug>`, Secret `-config`, Secret `-enroll` (only when the orchestrator returned a token), PVC `-data`; labels `pod::labels(daemonId)` plus `micold.dev/instance=<name>`; `ownerReferences` to the instance. Listener also owns a `Lease` `<release>-listener` (D5).

## Orchestrator side

No new SQL table. The #1957 row (`provisioned_daemons`, `provision_attempts`) holds the daemon; `target_ref` = pod name from `status.podName`. The `Ledger` of created resources records `instance <name>` as the one resource the orchestrator created (the listener's objects are not the orchestrator's to roll back; deleting the instance is the rollback).

## Core types (new, pure)

`daemon_instance::{DaemonTemplateSpec, DaemonInstanceSpec, DaemonInstanceStatus, Phase, Reason, Role}`, `crd::{template_manifest(), instance_manifest()}`, `reconcile::{Observed, Action, plan()}`, `retry::{backoff(attempt)}`, `names::{instance_name(daemon_id)}`.
