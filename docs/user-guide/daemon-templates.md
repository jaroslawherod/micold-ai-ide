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
- From #2794 each instance runs as a Deployment (`micold-<id>`, one replica, strategy `Recreate`; a worker's has another one since #2996),
  and the listener may no longer create or delete pods. On upgrade the listener moves an instance
  that still has a bare pod `micold-<id>` once: it deletes that pod first (so two pods never share
  the daemon's identity or its `ReadWriteOnce` claim), then applies the Deployment on the same claim
  and Secrets. The daemon is offline for that restart. Re-apply the CRDs (step 1) first: the status
  gains `workloadName`.
- From #2794 M2 a template change rolls out to running daemons (see [Template changes](#template-changes)).
  The first listener of that version rolls every instance once, since earlier Deployments carry no
  template hash. Re-apply the CRDs (step 1) first: the template gains `rolloutConcurrency`, the
  status `templateHash` and the phase `Updating`.
- From #2996 the chart needs Kubernetes 1.30 and a new CRD, `workersettings.micold.dev`, and a `DaemonInstance` of a
  worker names its project's `WorkerSettings`. Re-apply the CRDs (step 1) before the upgrade: with the old ones the
  cluster drops the new fields, and the workers' instances get no name of their project's values. If you applied the CRDs
  after the upgrade, restart the orchestrator: it adds the name to the instances that lack it when it starts.
- From #2996 a worker's Deployment has the strategy `RollingUpdate` with no surge and one pod unavailable, not `Recreate`: a
  pod that hangs on a lost node does not hold up the next one. The new pod waits at its scheduling gate until the old one is gone from the
  volume and the project's values are in it. The other Deployments stay `Recreate`.
- From #2968 a finished worker with unsaved work gives its pod back and keeps its volume. Re-apply the CRDs (step 1)
  before the upgrade: the `DaemonInstance` status gains `podLeft`, which says that the pod is gone. With the old ones the cluster drops
  it, and the worker's place does not come free. Finished workers that were kept before the upgrade give their pod back after it.

- From #3110 a role's `memory.limits` may be above its `memory.requests`, and a project has a memory request of its own beside its
  memory limit. Re-apply the CRDs (step 1) before the upgrade: with the old ones the cluster drops the new field, and the first memory
  request that a user confirms is refused with that reason. The upgrade itself changes no pod: both numbers of the chart's roles are equal.

## Values

The templates come from the chart's values. A field that you changed with `kubectl edit` makes the next
`helm upgrade` fail with a conflict that names `kubectl-edit`: put the same value in your values file
before you upgrade. (The local stack does this itself, see
[web client](web-client.md#change-what-a-daemon-pod-gets).)

| Value | Default | Meaning |
|---|---|---|
| `provisioner.backend` | `crd` | `crd` (listener) or `pod` (the orchestrator creates pods itself) |
| `provisioner.crd.template` | `default` | the `DaemonTemplate` the orchestrator's daemons use |
| `provisioner.crd.enrolSeconds` | `120` | seconds from an instance's first status until its daemon must be online |
| `provisioner.crd.relinkSeconds` | `180` | seconds a coordinator's daemon may stay unlinked before its pod counts as lost ([Coordinators](coordinators.md#when-its-pod-is-lost)), and a worker's before the worker is marked as one that cannot be reached ([A pod for each worker](coordinators.md#a-pod-for-each-worker)) |
| `provisioner.crd.onUnlinked` | `replace` | what follows `relinkSeconds`: `replace` makes the coordinator a new pod, `keep` waits for the same one however long it takes (the local stack sets `keep`); a worker's pod is always waited for |
| `listener.enabled` | `true` | the daemon listener Deployment; `crd` needs it |
| `listener.replicas` | `2` | a Lease picks the one replica that reconciles |
| `listener.caSecret` | `""` | Secret with `ca.crt`; empty uses `orchestrator.ca.secret` |
| `daemonTemplates.<name>` | `default` | one `DaemonTemplate` per entry |
| `workerLimits.memory.min` / `max` | `1Gi` / `12Gi` | the smallest and the largest memory a project's own values, the limit and the request, may give its workers, at least `64Mi`; in every template. A `min` above its `max` is refused. A changed limit restarts nothing |
| `workerLimits.cpu.min` / `max` | `500m` / `8` | the same for the processor, between `50m` and `64` |

A template sets the image, the CPU and memory of each role (`coordinator`, `worker`), the
volume (`storage.size`, `storage.className`, `storage.retention`), the sign-in Secrets a pod may
mount (`allowedSecrets`), `maxInstances`, the number of running daemons it allows, and
`rolloutConcurrency` (default 1), how many of its daemons take a template change at once.

The memory of a role has two numbers. `memory.requests` is what a node keeps free for the pod: it says where the pod finds room.
`memory.limits` is the most that the pod may use: above it, it is killed. Without `limits` both are the same.

The processor has the same two numbers. `cpu.requests` is what a node keeps free for the pod, and `cpu.limits` is the most
that it may use: above it, it is slowed down, not killed. Without `limits` both are the same.

```yaml
daemonTemplates:
  default:
    roles:
      worker: {cpu: {requests: "1", limits: "4"}, memory: {requests: 2Gi, limits: 6Gi}}
```

A `limits` below `requests`, or one that is no quantity, is refused: the template is marked invalid with
`roles.worker.memory.limits must be a quantity not below requests` (`cpu` for the processor), and no daemon is made from it. With `limits` above
`requests` more workers fit on a node, and a node on which they need more than it has evicts some of them:
[Room for coordinators and workers](kubernetes-install.md#room-for-coordinators-and-workers).

A coordinator's own daemon ([Coordinators](coordinators.md#a-daemon-of-its-own)) is made from the
template `provisioner.crd.template` with its `coordinator` entry, and counts toward `maxInstances`. So does the
daemon of each worker, made with the `worker` entry
([A pod for each worker](coordinators.md#a-pod-for-each-worker)). A template without a `worker` entry starts no
worker.

## Places

`maxInstances` (10 by default) is the number of places: each coordinator, each worker, [the daemon that is made
by itself](provisioned-daemons.md#the-daemon-that-is-made-by-itself) and each daemon you add from the template takes one, from its start until its pod is gone. A worker's pod that is kept for its unsaved work and a
daemon that is stopped or waits for a node hold theirs too. Coordinators go first: while one waits for a
place or for room in the cluster, no worker is started. Set it to what your cluster has memory for
([Room for coordinators and workers](kubernetes-install.md#room-for-coordinators-and-workers)). An upgrade raises
the default from 4 to 10; a value of your own stays.

## A sign-in for the pods

Every worker starts in a new pod, where no AI CLI is signed in. Put the sign-in into a Secret of the sessions
namespace and allow it in the template, and each new pod has it:

```sh
claude setup-token   # prints a long-lived token
kubectl -n <sessions namespace> create secret generic micold-signin-claude --from-file=token=./claude-token
```

```yaml
daemonTemplates:
  default:
    allowedSecrets: [{signIn: claude}]
```

Without it a worker's session shows that it needs a sign-in, and its pod waits for you. A sign-in by hand holds for
that one pod, and the next worker asks again.

## A project's own values

A template says what every worker gets. A project can have a value of its own for the memory and CPU of its workers, and
for their model and effort. It comes from a coordinator's proposal that a user confirmed
([When a worker needs more](coordinators.md#when-a-worker-needs-more)), and is kept in the cluster, in the `WorkerSettings` of the
project.

| | Template | Project value |
|---|---|---|
| Who sets it | the administrator, in the chart's values | a user, by confirming a proposal |
| Whom it reaches | every daemon made from the template | the workers of one project |
| When | at once, by a rollout that restarts daemons | with a worker's next pod; no rollout |
| Bounds | none | `workerLimits` of the template |

The project's value goes before the template's. A setting without one follows the template, also when you change it later.

A project's processor value is the limit of its workers' pods. Their request is the template's, cut to that value, where the
template sets its limit above its request; else it is that value too. A project has no processor request of its own.

A project has two memory values, `memory` for the limit and `memoryRequest` for the request, and each changes alone:

| The project has | Its workers' limit | Their request |
|---|---|---|
| neither | the template's | the template's |
| only a limit | the project's | the template's, when that is set below the template's limit; else the project's limit |
| only a request | the template's | the project's |
| both | the project's | the project's |

A request that would be above the limit in force is cut to the limit. `workerLimits.memory` bounds both.
`kubectl get workersettings` lists them; change them in the web client, so that the change is in the project's list.

## Template changes

The listener watches templates. When a template's image, role resources, `env` or `allowedSecrets`
change, it replaces each running daemon's pod template; Kubernetes stops the old pod, then starts
the new one on the same volume claim. The daemon is offline for that restart, and its running
sessions are interrupted and recovered as after any daemon restart. At most `rolloutConcurrency`
daemons of a template roll at once; the others are `Updating` with reason `RolloutPending` until
an earlier one is `Ready`. A rollout whose pod never runs (`ImagePull`, `CrashLoop`) holds the rest:
fix the template and the queue moves on.

A new Micold version reaches the daemons the same way: the chart renders each template's `image`
from `daemons.image` (when the template sets none), so `helm upgrade` edits the templates. A
pinned `daemons.image` or template `image` has to be changed to the new version in that upgrade. A
listener restart, or an upgrade that changes none of these inputs, replaces no pod.

`storage.size` and `storage.className` are not rolled out: a volume claim keeps what it was made
with. A daemon whose claim differs from its template stays as it is and shows reason `StorageDrift`
with the difference; remove and add the daemon to get the new volume.

An enrolled daemon whose volume holds no certificate (the volume is new or was emptied) stays `Starting` with reason
`IdentityMissing`: it cannot link, so its pod does not start it. A coordinator's is replaced after `relinkSeconds`; remove any
other and add it again.

## Retention

`storage.retention: delete` (the default) deletes a daemon's volume claim when you remove the
daemon; `keep` leaves it for an administrator to inspect or delete. Stopping a daemon always keeps
the claim.

The daemons of coordinators and workers need `delete`: each is made new and never used again, so a kept
claim would only pile up. With `keep` no coordinator daemon is made and the coordinator is `failed` with
the cause `coordinator.pod.retention_keep`, and the start of a worker is refused. A worker's unsaved work is not
lost by this: its volume is kept until the work is saved or discarded.

## Watching it

```sh
kubectl get daemoninstances -n <sessions namespace>
```

lists each instance with its role, phase, reason and current pod; `status.workloadName` names its
Deployment, and `status.templateGeneration` and `status.templateHash` the template it runs, so an
instance that lags its template shows there. Stopping a daemon scales the Deployment to 0 replicas; a pod that crashes or cannot
pull its image is retried by Kubernetes, and the instance stays `Starting` with the reason
(`CrashLoop`, `ImagePull`) until it runs. `TemplateFull` means the template's
`maxInstances` is reached, `Unschedulable` that no node has room for the pod, and `QuotaExceeded`
that the namespace's quota refuses it: the instance waits, with the cluster's own words in
`status.message`. A start while no listener runs fails with the cause `ListenerNotRunning` and uses up no
attempt.
