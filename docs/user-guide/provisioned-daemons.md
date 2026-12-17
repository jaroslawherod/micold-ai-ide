# Provisioned daemons: the orchestrator creates the daemon for you

A provisioned daemon is one the orchestrator creates, starts and links itself, instead of you
installing a daemon by hand and enrolling it. The only kind is the **Kubernetes pod**: a pod, a
volume and Secrets in the orchestrator's own cluster. Adding and starting is done through the
orchestrator's client API; the Settings screen for it is not part of this release.

Provisioning is **off by default**. It is switched on by the orchestrator's `[provisioning]` table
(`enabled`, `advertise_url`, `pod_namespace`, `pod_image`) and needs an orchestrator with a CA and a
SQL store.

Only an **owner** can add, edit or start a provisioned daemon. Any other role gets a `forbidden`
reply, and the refusal is written to the audit trail. A viewer or operator can still read the list.

## Which kinds are offered

Ask with `list_provisioners`. Each kind is listed with whether it is offered and, when it is not,
why. **The pod kind is offered** when the chart switched the provisioner on
(`provisioner.enabled`, which gives the orchestrator the sessions namespace and its in-cluster
URL) and the orchestrator pod has a ServiceAccount token. Otherwise every add and start is refused
with the reason `kind_unavailable`, and the orchestrator works as it did before.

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

A failed start rolls back what it created, and the enrollment token minted for it is revoked. The
daemon is left `failed` and wanted stopped, with the step that failed and the cause on its row;
nothing is retried by itself. Fix the cause and start it again. If a rollback cannot remove
something, the row names what is left over.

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
sign-in `git`: its Secret needs a `credentials` key in git-credential-store format.

Secret values never appear in replies, logs or the audit trail.

## Not yet available

Stopping and removing a provisioned daemon is refused with `not_yet_supported`. Egress from the
orchestrator pod to the Kubernetes API is not covered by the chart's network policy yet: on a
cluster that enforces one, allow it yourself.
