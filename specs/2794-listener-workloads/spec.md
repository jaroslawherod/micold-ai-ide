# Design: #2794 Roll out coordinator instance changes through Kubernetes workloads

Design only. No build until jaro approves. Extends #2689 (`specs/2689-crd-daemon-listener`, M7 of #1957). Builds on PR #2792 (role resources are Kubernetes requests/limits in the template).

## Problem

The listener creates a bare Pod per `DaemonInstance`. A change to a `DaemonTemplate` (resources, env, image) or a new Micold version never reaches a running instance, and a dead pod is recreated by the listener's own backoff loop instead of by Kubernetes.

## Decisions (jaro, 2026-12-21)

1. The listener creates no bare Pods. Each instance owns a Deployment or one-replica StatefulSet; resource or config changes roll out through Kubernetes.
2. The listener watches `DaemonTemplate`s and updates existing instances when one changes, whether by chart deployment or by a new Micold version.
3. Split into milestones if one shot is too much (below: two).

## Workload kind (recommendation: Deployment, 1 replica, `Recreate`)

| | Deployment + `Recreate` + existing PVC | StatefulSet + volumeClaimTemplate |
|---|---|---|
| Volume | the `-data` claim #2689 already makes; retention `delete\|keep` code unchanged | claim made by Kubernetes; retention maps to `persistentVolumeClaimRetentionPolicy`; reuse of M7 claims needs adoption |
| Rollout of an RWO volume | `Recreate`: old pod gone, then new | default `RollingUpdate` on one replica does the same |
| Pod name | `micold-<slug>-<hash>`, changes per rollout | `micold-<slug>-0`, stable |
| Suspend | `replicas: 0` | `replicas: 0` |
| Migration from M7 | pod deleted, claim reused as is | claim must be adopted or renamed |

Deployment wins on migration cost and on reuse of tested retention code. Nothing in the daemon depends on a stable pod name: identity is `daemonId` in the config Secret. Cost: `status.podName` becomes the workload name plus the current pod name; the orchestrator's `target_ref` (the instance name) is unchanged. Open check for M1: anything that uses the pod name as the daemon's address (logs, link).

## Pod identity and state loss

- Identity = `daemonId`, carried by the config Secret and labels, not by the pod name.
- Orchestrator state is never lost (SQL on its volume). Daemon state may be lost (#2309, relaxed 2026-12-18): a rollout that replaces a pod and loses the daemon volume is acceptable; the orchestrator rebuilds the daemon from its own state. The volume is still kept across rollouts by default, since it makes recovery cheaper.
- A rollout interrupts running sessions. Recovery is the existing path (#2309: recovered sessions return structured, interrupted turns are marked). Rollout never touches the orchestrator.
- The enrollment token lives in the `-enroll` Secret and is not part of the pod-template hash, so token rotation never causes a rollout.

## Reconcile changes (core `daemon_instance::reconcile`, pure)

- `Action::Create` becomes `Action::ApplyWorkload { settings, hash, replicas }`: server-side apply of one Deployment (replicas 1, or 0 when `suspended`), owner reference to the instance, labels as today. `DeletePod` goes away; suspend is `replicas: 0`.
- Pod template carries annotation `micold.dev/template-hash` = hash of everything built from the template and listener version: image, role resources, env, `allowedSecrets`, plus the pod builder's own version. Same inputs, same hash, no rollout: a listener restart or resync is a no-op.
- Observed state is the Deployment's status (`observedGeneration`, `updatedReplicas`, `readyReplicas`, conditions) plus the pod only for failure reasons. `Ready` = new template applied and ready. New phase `Updating` while a rollout is in progress.
- Crash loops and image pull failures are Kubernetes's to retry. The listener maps `ProgressDeadlineExceeded` and pod waiting reasons to `Reason`s as today, and drops its delete-and-retry loop (`attempts` stays in status for the apply-error retries).
- Template edit: the listener watches `DaemonTemplate` and enqueues every instance with that `templateRef`. Status records `templateGeneration` and `templateHash` so `kubectl get dinst` shows which instances lag.
- Rollout pacing: at most `rolloutConcurrency` instances of one template are applied at once (default 1, set on the template). The rest stay `Updating`/`RolloutPending` and are applied as earlier ones become Ready; a rollout that fails stops the queue.
- Storage fields (`size`, `className`) are not rolled out: a claim cannot change that way. A change is reported on the instance (`StorageDrift` message), not applied.
- New Micold version: the chart renders `DaemonTemplate.spec.image` from `daemons.image`, so `helm upgrade` edits the template and the same path applies. A new listener version changes the pod builder's version in the hash, so it rolls instances once, at upgrade.
- Migration: on first sight of an M7 instance with a bare pod (label without Deployment owner), the listener deletes the bare pod first and applies the Deployment only once the bare pod is gone, terminating included: the claim is RWO and one daemon identity must never run twice. The claim and Secrets are reused. Runs once per instance.

## RBAC and chart

- Listener Role (sessions namespace): add `apps/deployments` get, list, watch, create, patch, delete; `daemontemplates` add watch; `pods` drop create, keep get, list, watch, delete (delete only for the bare pod of an M7 instance, migrating or removed). Still no cluster-wide rights.
- Orchestrator Role unchanged: instances only, no workload or pod rights (#2689 FR-011 holds).
- Chart: CRD status gains `workloadName`, `templateHash`, phase `Updating`; template gains `rolloutConcurrency`; listener Deployment env unchanged. Plain Helm chart and values files, no kustomize.

## Kind e2e (`listener` shard, `scripts/e2e-kind-listener.sh`)

| Step | Proves |
|---|---|
| B1 | create instance: a Deployment exists, no bare Pod, instance Ready, daemon online |
| B2 | kill the pod: Kubernetes recreates it without a listener action; instance returns Ready |
| B3 | suspend: replicas 0, claim kept; resume reuses it |
| B4 | M7 bare-pod instance (fixture) migrates to a Deployment, claim kept |
| B5 | edit template resources: pod replaced, new requests/limits visible, instance Ready, daemon online again, orchestrator state intact |
| B6 | `helm upgrade` with a new `daemons.image` tag: instance runs the new image |
| B7 | listener restart or upgrade with unchanged inputs: pod uid unchanged (no spurious rollout) |
| B8 | two instances, `rolloutConcurrency: 1`: never both `Updating`/not-ready at once |
| B9 | change `storage.size`: no rollout, drift reported |

## Milestones (two PRs; each ships its e2e)

- **M1: instances run as Deployments.** Workload apply, status mapping, suspend as replicas 0, RBAC, migration of bare pods, CRD status fields. e2e B1-B4. Unit tests for the pure reconcile.
- **M2: template reconcile and rollout.** Template hash, watch on templates, `Updating`, pacing, storage drift, chart `daemons.image` upgrade path. e2e B5-B9.

If M1 alone is small after the build, merge both into one PR (jaro 2026-12-20: fewer, larger PRs).

## Decided (jaro, 2026-12-21)

1. Deployment, one replica, `Recreate`.
2. Rolling update, one instance at a time (`rolloutConcurrency` default 1).
3. A rollout interrupts running sessions; #2309 recovery restores them.
