# Daemon templates and the daemon listener

From #2689 the chart runs provisioned daemons through Kubernetes objects by default (the `crd`
backend): the orchestrator writes a `DaemonInstance` for each daemon you start, and the **daemon
listener**, a small Deployment in your release, turns it into a one-replica Deployment (whose pod
Kubernetes makes and restarts), volume claim and Secrets.
What a pod may be is set by the cluster administrator in a `DaemonTemplate`, never by the owner's
settings.

## Install and upgrade

1. Apply the CRDs first, on every install and upgrade: Helm installs `crds/` only on the first
   install and never upgrades them.

   ```sh
   kubectl apply --server-side -f deploy/helm/micold/crds/
   ```

2. Install or upgrade the chart. The provisioner is on by default (`provisioner.enabled` unset)
   whenever its prerequisites are set: `state.mode: postgres`, `orchestrator.enroll.enabled`,
   `link.enabled`, and for the `crd` backend `listener.enabled` and a CA Secret the listener trusts
   on the enroll Service (`orchestrator.ca.secret`, or `listener.caSecret` with a `ca.crt` key; a CA
   the orchestrator generates itself never leaves its data volume). When one is missing the
   provisioner is skipped and the install notes say which. Set `provisioner.enabled: true` to make
   a missing prerequisite fail the install instead, or `false` to turn it off.

**Upgrade notes.**

- Existing installs that meet the prerequisites get the provisioner on after the upgrade. Opt out
  with `provisioner.enabled: false`.
- Installs that used #1957's pod provisioner must pin `provisioner.backend: pod` before upgrading;
  the default backend is now `crd`. The two backends are never mixed.
- From #2794 each instance runs as a Deployment (`micold-<id>`, one replica, strategy `Recreate`),
  and the listener may no longer create or delete pods. On upgrade the listener moves an instance
  that still has a bare pod `micold-<id>` once: it deletes that pod first (so two pods never share
  the daemon's identity or its `ReadWriteOnce` claim), then applies the Deployment on the same claim
  and Secrets. The daemon is offline for that restart. Re-apply the CRDs (step 1) first: the status
  gains `workloadName`.

## Values

| Value | Default | Meaning |
|---|---|---|
| `provisioner.backend` | `crd` | `crd` (listener) or `pod` (the orchestrator creates pods itself) |
| `provisioner.crd.template` | `default` | the `DaemonTemplate` the orchestrator's daemons use |
| `provisioner.crd.enrolSeconds` | `120` | seconds from an instance's first status until its daemon must be online |
| `provisioner.crd.relinkSeconds` | `180` | seconds a coordinator's daemon may stay unlinked before its pod counts as lost ([Coordinators](coordinators.md#when-its-pod-is-lost)) |
| `listener.enabled` | `true` | the daemon listener Deployment; `crd` needs it |
| `listener.replicas` | `2` | a Lease picks the one replica that reconciles |
| `listener.caSecret` | `""` | Secret with `ca.crt`; empty uses `orchestrator.ca.secret` |
| `daemonTemplates.<name>` | `default` | one `DaemonTemplate` per entry |

A template sets the image, the CPU and memory of each role (`coordinator`, `worker`), the
volume (`storage.size`, `storage.className`, `storage.retention`), the sign-in Secrets a pod may
mount (`allowedSecrets`) and `maxInstances`, the number of running daemons it allows.

A coordinator's own daemon ([Coordinators](coordinators.md#a-daemon-of-its-own)) is made from the
template `provisioner.crd.template` with its `coordinator` entry, and counts toward `maxInstances`.

## Retention

`storage.retention: delete` (the default) deletes a daemon's volume claim when you remove the
daemon; `keep` leaves it for an administrator to inspect or delete. Stopping a daemon always keeps
the claim.

Coordinators' daemons need `delete`: a coordinator whose daemon is lost starts over in a new one, so
a kept claim would only pile up. With `keep` no coordinator daemon is made and the coordinator is
`failed` with the cause `coordinator.pod.retention_keep`.

## Watching it

```sh
kubectl get daemoninstances -n <sessions namespace>
```

lists each instance with its role, phase, reason and current pod; `status.workloadName` names its
Deployment. Stopping a daemon scales the Deployment to 0 replicas; a pod that crashes or cannot
pull its image is retried by Kubernetes, and the instance stays `Starting` with the reason
(`CrashLoop`, `ImagePull`) until it runs. `TemplateFull` means the template's
`maxInstances` is reached; `Unsupported` is a worker instance (workers run inside a coordinator's
pod). A start while no listener runs fails with the cause `ListenerNotRunning` and uses up no
attempt.
