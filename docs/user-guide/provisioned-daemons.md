# Provisioned daemons: the orchestrator creates the daemon for you

A provisioned daemon is one the orchestrator creates, starts and links itself, instead of you
installing a daemon by hand and enrolling it. The only kind is the **Kubernetes pod**: a pod, a
volume and Secrets in the orchestrator's own cluster. You manage them in the web client under **Settings > Daemons > Provisioned daemons** (see below), or
through the orchestrator's client API.

The orchestrator makes the first one by itself: see [The daemon that is made by itself](#the-daemon-that-is-made-by-itself).

Provisioning is **off by default**. It is switched on by the orchestrator's `[provisioning]` table
(`enabled`, `advertise_url`, `pod_namespace`, `pod_image`) and needs an orchestrator with a CA and a
SQL store. `pod_image` is the image of the daemons that the orchestrator makes by itself on the pod
backend; `MICOLD_PROVISION_POD_IMAGE`, which the chart sets, does the same, and the file wins.

Only an **owner** can add, edit or start a provisioned daemon. Any other role gets a `forbidden`
reply, and the refusal is written to the audit trail. A viewer or operator can still read the list.

## In the web client

**Settings > Daemons** has a **Provisioned daemons** card below **Connections**. Each row shows the
daemon's name and state (Stopped, Starting, Running, Failed, Version mismatch). Only an **owner**
sees the controls; an operator reads the rows, and a viewer sees the read-only notice that replaces
every Settings section. Daemons you installed yourself stay in **Connections** with Reconnect,
Forget and Revoke, and get no Start or Stop.

- **Add provisioned daemon** opens a dialog with the **Kind** (shown only when more than one kind is
  offered), **Name**, **Image**, **CPU (millicores)**, **Memory (MiB)**, **Storage size**,
  **Storage class**, an optional **Project repository** and the **Allowed secrets**, one per line
  as `sign_in:CLI` or `registry_pull:NAME`. A bad field or a name already in use shows beside the
  field; the dialog stays open. A saved daemon appears in the list **Stopped**.
- **Start** shows the steps (create secrets, create volume, create pod, wait for the pod, wait for
  the daemon to link, check the version) with the one in progress marked. The progress is read from
  the orchestrator, so a reload, another tab or another person's browser shows the same steps.
- A failed start shows the failed step and the cause under the row; **Start** tries again.
- **Edit** (the pencil, on a Stopped or Failed daemon) opens the same form with the name locked. The
  API does not return the saved settings, so the form starts empty and says so: enter every field
  again. The new values apply at the next start.
- **Stop** asks first when the daemon has sessions, naming them; confirming ends them and deletes
  the pod, keeping the volume.
- **Remove** (in the row's **More actions** menu) always asks, naming what it deletes (pod, volume,
  Secrets). When something could not be cleaned up, the row says what is left.
- **Replace** shows on a daemon in Version mismatch.
- When the orchestrator does not offer provisioning (or the pod kind), the card says so and has no
  Add button.

## The daemon that is made by itself

Where provisioning is offered, a new install needs no daemon added to it. The orchestrator looks every few
seconds. When no daemon exists for the users, it makes one and starts it, and people work as soon as it is online.

- **What counts as existing**: any provisioned daemon that is not a coordinator's or a worker's, in whatever state,
  also failed or stopped, and any daemon you run yourself that was seen in the last 30 days. A daemon whose
  access was revoked or whose volume is gone can never link again, so it does not count.
- **Its settings** are the install's: on the `crd` backend those of the template `provisioner.crd.template`, with its
  `coordinator` entry; on the pod backend the image above, 2 CPU, 4 GiB of memory and a volume of 10 GiB in the
  cluster's default storage class. Its name is `daemon-` and four characters of its id. It takes one of the
  template's [places](daemon-templates.md#places).
- **A failed start is tried again**, after 15 seconds, then after pauses that double up to 15 minutes, until a daemon is
  online. Its row shows the cause meanwhile. Correct the image or the storage class in the install's configuration and a
  later try takes it. This holds for a daemon that you added as well, with the settings you gave it: edit or remove it when they
  cannot work. When several failed, one of them is tried.
- **To end the tries**, send `stop_provisioned_daemon` while one is under way (the row is `starting`). The row then shows
  the cause `cancelled` and stays so. Between two tries the row is `failed` and there is nothing to stop.
- **A try never deletes what a daemon holds.** Once the daemon got its certificate, a failed or a cancelled try leaves its
  volume, with the projects and the conversations on it, and the next one uses it.
- **A stopped daemon stays stopped**, also over a restart of the orchestrator, and no other is made in its place. Start it
  with `start_provisioned_daemon`: its projects and conversations are there.
- **A removed daemon is made again**: when you remove the only one, the orchestrator makes a new, empty one.
- **To have none**, stop the one there is and leave it, or turn provisioning off (`provisioner.enabled: false`).

A daemon that ran and is not linked now, for instance because its node is down, is waited for. On the `crd` backend Kubernetes
makes its pod again. On the pod backend nothing does: when the pod is gone for good, stop the daemon and start it, and
the new pod uses the same volume.

The audit trail records what the orchestrator did as `provision.add` and `provision.start` with the actor `orchestrator`.

## Which kinds are offered

Ask with `list_provisioners`. Each kind is listed with whether it is offered and, when it is not,
why. **The pod kind is offered** when the chart switched the provisioner on
(`provisioner.enabled`, which gives the orchestrator the sessions namespace and its in-cluster
URL) and the orchestrator pod has a ServiceAccount token. Otherwise every add and start is refused
with the reason `kind_unavailable`, and the orchestrator works as it did before.

From #2689 the provisioner is on by default when its prerequisites are set, and its default
backend is `crd`: the orchestrator writes `DaemonInstance` objects and the daemon listener creates
the pods from an administrator's `DaemonTemplate`, whose settings win over the ones below. See
[Daemon templates and the daemon listener](daemon-templates.md) for the CRD step, the values and
the upgrade notes (pin `provisioner.backend: pod` to keep this page's pod backend; opt out with
`provisioner.enabled: false`).

## Adding one

Send `add_provisioned_daemon` with a name and the pod settings:

```json
{"id": 1, "type": "add_provisioned_daemon", "name": "build box",
 "settings": {"kind": "kubernetes", "image": "registry.example/daemon:1",
              "storage_size": "10Gi", "cpu_milli": 2000, "memory_bytes": 4294967296}}
```

The reply is the new row, in the state `stopped`. A name already in use is answered with
`name_in_use` and the id of the existing daemon; an invalid setting is answered with
`invalid_settings` and the fields at fault. `edit_provisioned_daemon` changes the settings, only
while the daemon is stopped (otherwise `not_stopped`).

### Settings

- `image`: the daemon image the pod runs; must not be empty.
- `storage_size`: the volume size, a Kubernetes quantity such as `10Gi`.
- `storage_class`: optional; the cluster default when left out.
- `cpu_milli`, `memory_bytes`: the pod's requests, positive numbers.
- `allowed_secrets`: optional list of credentials the pod may receive.
- `project_repo`: optional repository to clone into the pod.

The namespace is never a setting: it is the one the orchestrator was configured with.

## Starting one

`start_provisioned_daemon` replies `ok` at once; the start runs in the background. The row goes
through its steps (`create_secrets`, `create_volume`, `create_pod`, `await_pod`, `await_link`,
`version_check`) to `running`, and the daemon links to the orchestrator and shows online. Every
connected client is told of each change, so a second browser sees the daemon appear and its state
move without reloading. `get_start_attempt` returns the steps of the last attempt and how far it got.

## When a start fails

A start that you asked for rolls back what it created when it fails, and the enrollment token minted for it is
revoked. The daemon is left `failed`, with the step that failed and the cause on its row. While no other
daemon of the users is online, the orchestrator [tries it again by itself](#the-daemon-that-is-made-by-itself);
otherwise fix the cause and start it again. If a rollback cannot remove something, the row names what is left over.

### What a start creates

All objects are in the one sessions namespace, are named from the daemon's id (`micold-<id>`) and
carry the labels `app.kubernetes.io/managed-by` and `micold.dev/daemon`:

- a Secret `micold-<id>-enroll` holding the one-time enrollment token, and a second Secret
  `micold-<id>-config` holding the daemon's configuration (it dials the orchestrator's in-cluster
  URL);
- a volume claim `micold-<id>-data` of the requested size and storage class;
- the pod `micold-<id>`, with init containers that seed the configuration and, when
  `project_repo` is set, clone the repository.

Each step has a time limit. A pod that cannot be scheduled, a missing storage class, an exceeded
quota, a name already in use, a refused Kubernetes permission, a failed clone, a link that does
not arrive in time and a daemon of another version than the orchestrator each fail the start with
their own cause on the row.

An allowed secret is a sign-in secret `micold-signin-<cli>` that already exists in the sessions
namespace; it is mounted at `/etc/micold/signin/<cli>`. The clone's credential is the allowed
sign-in `git`: its Secret needs a `credentials` key in git-credential-store format. The allowed
sign-in `claude` is Claude Code's long-lived token (`claude setup-token`): its Secret
`micold-signin-claude` needs a `token` key, which the daemon hands to Claude Code as
`CLAUDE_CODE_OAUTH_TOKEN` at each session start.

With the listener (backend `crd`), every pod of a template also gets the template's `env`, a list of
`{name, value}` (`daemonTemplates.<name>.env`; empty takes `daemons.env`, so a provisioned pod has
the environment the other daemons have). `HOME` and `MICOLD_LOG_STDERR` are the pod's own and are
refused. A DaemonInstance cannot set any variable.

Secret values never appear in replies, logs or the audit trail.

## Failed starts

A start that fails shows the **step** that failed (`create_volume`, `await_pod`, `await_link`, and
so on) and the **cause** on the daemon's row, and the daemon is `failed`. When a person started it, everything the
attempt created is rolled back, so nothing is left behind: no pod, volume or Secret, and the enrollment token
is revoked. If a rollback cannot remove something, the row names it. A try that the orchestrator makes by itself
keeps the volume of a daemon that got its certificate. A stop that fails leaves the daemon `failed` with the cause
`stop_failed`; it is not started again by itself.

## Version mismatch and Replace

A daemon whose version differs from the orchestrator's fails at `version_check` and is shown as
`version_mismatch`. `replace_provisioned_daemon` rebuilds it on the orchestrator's image. It is
refused with `has_sessions` while the daemon has sessions: end or move them first. On the `crd` backend you
rarely need it: the listener [rolls the configured image out](daemon-templates.md#template-changes) on the same volume, and the
daemon links again by itself. On the pod backend nothing changes the image of a daemon that ran, so ask for a Replace.

## Editing a daemon

`edit_provisioned_daemon` changes the name and the settings (image, storage, limits: `cpu_milli`,
`memory_bytes`), only while the daemon is stopped (otherwise `not_stopped`). The new limits apply
at the next start. A name in use is refused with `name_in_use`.

## Stopping one

`stop_provisioned_daemon` deletes the pod and keeps the volume, so the daemon's data is there at
the next start. It stays stopped until you start it, and the orchestrator makes no other in its place. When the
daemon has active sessions, the first call answers
`confirmation_required` with the list; repeat the call with that list in `confirm_sessions` to stop
anyway.

## Removing one

`remove_provisioned_daemon` always asks first: the first call answers `confirmation_required` with
`will_delete`, the pod, volume and Secrets to be deleted. Repeat it with `confirm: true` to go
ahead. The reply is `removed` with `leftovers`: when the cluster is unreachable, the daemon's record
is still removed and each object that could not be deleted is listed there, to delete by hand
(select with the label `micold.dev/daemon=<id>`). Its projects and conversations go with its volume. When it was the only
daemon of the users, the orchestrator [makes a new one](#the-daemon-that-is-made-by-itself).

## A coordinator's daemon

A coordinator created on the `crd` backend gets a provisioned daemon of its own
([Coordinators](coordinators.md#a-daemon-of-its-own)). Its row in `list_provisioned_daemons` carries
`coordinator {id, name, state, cause}`, and the web client shows "Dedicated daemon of coordinator
<name>" with the coordinator's state instead of the owner's actions. The coordinator manages that
daemon: stop, remove, replace, edit and start of it are refused `coordinator_owned`, naming the
coordinator, for every role. Once the coordinator is removed, the daemon is the owner's again: it keeps
running until you stop or remove it.

## A worker's daemon

A worker of such a coordinator has a daemon of its own as well
([A pod for each worker](coordinators.md#a-pod-for-each-worker)). Its row carries `role: worker` and names the
coordinator; the web client shows "Daemon of a worker of coordinator <name>". It serves that one worker:
start, stop, edit, replace and remove of it are refused `worker_daemon` for every role, and so is every other
request that would change it, such as a new session, a project or a setting. Closing the worker releases it.

When its pod is deleted, Kubernetes makes it again on the same volume and the worker goes on. Do not delete its volume
claim: the listener makes no empty one in its place but sets the instance to `Failed` with the reason `IdentityMissing`
and the message `the volume is gone`, and the worker is lost ([A pod for each worker](coordinators.md#a-pod-for-each-worker)).

A worker's daemon that no worker belongs to any more, for instance after the orchestrator's database was restored
from a backup, is looked at when the orchestrator starts. It is removed when nothing in it is unsaved. Else it stays
in this list for an owner to remove, and the confirmation shows the work that is lost with it.

## Not yet available

Egress from the orchestrator pod to the Kubernetes API is not covered by the chart's network policy
yet: on a cluster that enforces one, allow it yourself.
