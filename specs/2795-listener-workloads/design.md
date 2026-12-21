# Design: listener workloads that roll out template changes (#2795)

Status: design only. Builds on the #2689 listener (`specs/2689-crd-daemon-listener`) and on PR #2792
(local stack 8Gi, template roles with k8s requests/limits), which must merge before M1 starts.
Spec, plan and tasks are written by the autopilot at M1 start from this document.

## Asks (jaro, 2026-12-21)

1. The listener must not create bare Pods. It creates a workload per instance, so a change of
   resources or config is rolled out by Kubernetes.
2. The listener watches `DaemonTemplate`s and updates the instances when a template changes, whether
   by a chart deployment or by a new Micold version.
3. Split if it is too much for one shot: it is, see Milestones.

## Decisions

| # | Decision | Rejected |
|---|---|---|
| D1 | **Deployment, `replicas: 1`, `strategy: Recreate`**, one per instance, named like the instance (`micold-<slug>`). The PVC stays a separate object made by the listener (as today), mounted by the pod template. | StatefulSet: its `volumeClaimTemplates` bring their own retention rules and would replace the `retention: keep/delete` logic that already works. Rolling update: the volume is RWO and two daemons with one id would race on enrolment and the link. |
| D2 | **Pod identity.** The stable identity is the workload name plus `spec.daemonId` (labels, link registration, the PVC); pod names become `micold-<slug>-<hash>-<rand>` and are not an identity. `status.podName` is informational; the orchestrator's `target_ref` becomes the workload name. | Keeping pod names stable (needs a StatefulSet). |
| D3 | **What rolls a pod.** The pod template carries annotations `micold.dev/template-generation` and `micold.dev/config-hash` (hash of the `-config` Secret content and of the template `env`). Any change to image, resources, env, the config Secret or the generation edits the pod template, so Kubernetes rolls it. The listener never deletes a pod to roll it. | Deleting the pod on change (invisible to `rollout status`, no history, no rollback). |
| D4 | **Template watch.** The listener adds a watcher on `DaemonTemplate`; an event maps to every instance with `templateRef.name` and enqueues it. `plan()` already compares `status.templateGeneration`; it now emits `UpdateWorkload` (server-side apply of the Deployment) instead of leaving a running pod untouched. Pod and Deployment events (owner refs) also enqueue the instance. Resync stays 30 s. | A periodic list only. |
| D5 | **Chart and Micold version.** A `helm upgrade` renders the `DaemonTemplate` again (it is a chart template; `image` defaults to the chart's daemon image, so a new Micold version changes it). CRDs are not upgraded by Helm; the documented `kubectl apply -f crds/` step stays and the e2e does it. No new mechanism: the chart edits the template, the listener does D4. | A chart hook that rolls instances. |
| D6 | **State rules** (jaro 2026-12-18). Orchestrator state is never lost and lives on its volumes. A daemon pod may lose its state: on a rollout the PVC survives (retention rules unchanged), but if it is lost the daemon is rebuilt from orchestrator state (instance spec, sessions, handover notes, #2309/#2460). Enrolment after PVC loss: the init script skips enrolling only when `enrollment/ca.crt` exists; otherwise the listener asks the token endpoint for a new token. The orchestrator mints one when the daemon is offline (revoking the previous), and still answers 409 when it is online. This is the only orchestrator change. | Re-enrolling an online daemon. |
| D7 | **Rolling out a coordinator interrupts its sessions.** They come back from orchestrator state (#2309 M2/M3 handover notes). Default is automatic rollout. A template field `rollout: auto \| manual` is **not** added now; open question Q1. | Pausing on active turns (needs a daemon signal that does not exist). |
| D8 | **Migration of existing bare pods.** An instance whose pod lacks a Deployment owner is migrated once: the listener creates the Deployment, which fails to adopt the pod (selector includes `micold.dev/workload=<name>`), so the listener deletes the bare pod first, status reason `Migrating`, PVC kept. Daemon state may be lost by D6, so this is allowed. | Adopting the pod (labels differ, hash unknown). |
| D9 | **Status.** `status.workload {kind,name}`, `status.observedTemplateGeneration`, `status.upToDate` (workload `updatedReplicas == replicas == availableReplicas` and generation observed). Phase `Starting` with reason `RollingOut` while a rollout runs; `Ready` only when `upToDate`. Failure causes (image pull, crash loop, unschedulable) are read from the Deployment's pods as today and from the Deployment's `ProgressDeadlineExceeded` condition. `progressDeadlineSeconds` = 300. | A new phase (wire change). |

## RBAC and chart

- Listener Role (`listener-rbac.yaml`) adds `apps/deployments`: get, list, watch, create, patch, delete. `pods` loses `create`: get, list, watch, delete (delete only for the D8 migration and `NameClash` cleanup). `daemontemplates` already allows watch.
- Orchestrator Role is unchanged: instances only, no workload, pod or secret right (FR-004).
- `listener-deployment.yaml` unchanged except that a new Micold version rolls the listener itself; its Lease handover already covers that.
- `daemontemplate.yaml`: no schema change in M1; M2 adds nothing user-visible either. `values.yaml`: `listener.progressDeadlineSeconds` (default 300).
- Plain Helm and values files only; the `ci/*.yaml` overlays are values files.

## Core and daemon changes (names for orientation, not binding)

- `micold_core::daemon_instance::reconcile`: `Observed` gains `workload: WorkloadState {Absent, LegacyPod, RollingOut, UpToDate, Failing(Reason)}`; `Action::Create` becomes `ApplyWorkload`, plus `DeleteLegacyPod`. `plan()` stays pure and table-tested.
- `provisioning::pod::build` is split: pod spec (as now) and `workload::deployment(pod)` that wraps it with the selector, strategy, annotations and owner reference.
- `listener::executor` applies with server-side apply, field manager `micold-listener`, force off (a clash is `NameClash`).
- `listener::store` adds the Deployment and DaemonTemplate watchers.

## Milestones (two PRs, each with its e2e)

**M1: workload per instance** (one PR). Deployment wrapping, D1/D2, D8 migration, status D9 minus template watch, RBAC, `FakeCluster` supports Deployments, docs. Kind `listener` shard: A3 asserts a Deployment and no bare pod; A7 becomes "delete the pod, Kubernetes recreates it, never two pods"; new **A11** migration: apply a legacy-shaped labelled bare pod plus its instance while the listener is scaled to 0, scale up, assert the pod is replaced by a Deployment pod, PVC unchanged, daemon online. Also `coordinator` shard C4-C9 pass unchanged.

**M2: template and version rollout** (one PR, depends on M1). D3 hashes, D4 template watcher, D5 chart/version path, D6 enrolment after PVC loss, status `upToDate`, docs (`daemon-templates.md` rollout section). Kind steps:
- **A12** edit the template's coordinator `memoryBytes` (`kubectl patch dtpl`): pod replaced, new limit visible, never two pods, instance `upToDate`, daemon back online, `status.observedTemplateGeneration` equals the template generation.
- **A13** `install_chart` again with a second image tag (the harness tags the loaded daemon image twice): the instance's pod runs the new tag with no manual step; a second instance of another template is untouched.
- **A14** a coordinator with a running session is rolled (A12 again): the session is restored from orchestrator state after the rollout (reuses the `coordinator` shard helpers).
- **A15** delete the PVC and the pod: the daemon enrols again with a new token and comes back (D6).
Both PRs follow jaro's 2026-12-20 rule: few, larger PRs. M1 and M2 are not merged into one because M2's e2e needs M1's workload in place and a failed M2 should not block the safe M1.

## e2e coverage answer

"Is it covered by e2e?": yes, per milestone as above, against the real listener, orchestrator and daemon images in kind. Not covered by e2e: a real `claude` sign-in (kind uses the fake, as before), and the human-visible web client during a rollout (not in scope).

## Risks

- Deployment `Recreate` leaves the instance down for the pull plus start time during a rollout (SC-001 allows 120 s). Image pre-pull is out of scope.
- A template edit that breaks the image takes every instance down at once. `progressDeadlineSeconds` plus `Failing(Reason)` surface it; Kubernetes keeps the old ReplicaSet scaled to 0 under `Recreate`, so rollback is `helm rollback`. Q1 asks whether a staged rollout is wanted.
- Server-side apply and a user's manual `kubectl edit` of the Deployment: edits are reverted at the next resync; documented.

## Open questions for jaro

- **Q1** Roll all instances of a template at once (recommended, simplest), or one at a time with a pause field?
- **Q2** Is it fine that D8 deletes existing bare pods on first upgrade (daemon state lost, PVC and orchestrator state kept)?
