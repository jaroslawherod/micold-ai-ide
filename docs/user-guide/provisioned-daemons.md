# Provisioned daemons: the orchestrator creates the daemon for you

A provisioned daemon is one the orchestrator creates, starts and links itself, instead of you
installing a daemon by hand and enrolling it. This page covers the **container** kind: a container
on the orchestrator's own host. Adding and starting is done through the orchestrator's client API;
the Settings screen for it is not part of this release.

Only an **owner** can add, edit or start a provisioned daemon. Any other role gets a `forbidden`
reply, and the refusal is written to the audit trail. A viewer or operator can still read the list.

## Which kinds are offered

Ask with `list_provisioners`. Each kind is listed with whether it is offered and, when it is not,
why. The container kind is offered only when the orchestrator has a container runtime it can use.
When no kind is offered, adding a daemon is refused with the reason `kind_unavailable`, and the
orchestrator works as it did before.

## Adding one

Send `add_provisioned_daemon` with a name and the container settings:

```json
{"id": 1, "type": "add_provisioned_daemon", "name": "build box",
 "settings": {"kind": "container", "image": {"kind": "basic"}}}
```

The reply is the new row, in the state `stopped`. A name already in use is answered with
`name_in_use` and the id of the existing daemon; an invalid setting is answered with
`invalid_settings` and the fields at fault. `edit_provisioned_daemon` changes the settings, only
while the daemon is stopped (otherwise `not_stopped`).

### Image

- **Basic** (`{"kind": "basic"}`): the app's basic image, pinned by content hash.
- **Reference** (`{"kind": "reference", "reference": "registry/name:tag"}`): an image the runtime
  pulls. An empty reference is refused, and so is the released daemon image, which runs its own
  daemon.
- **Archive** (`{"kind": "archive", "sha256": "..."}`): an image you uploaded, see below.

### Resources

`limits` is optional: `cpu_milli`, `memory_bytes`, `pids` and `storage_bytes`. A limit left out
keeps the container runtime's default.

### Uploading an image archive

`PUT /api/provision/image-archive/<daemon-id>` on the orchestrator's HTTP listener, with your
session's bearer token and the archive as the body. The reply is `{"bytes": ..., "sha256": ...}`;
use that `sha256` in the archive image setting. The archive is stored in an owner-only file. A body
over `[provisioning] max_archive_bytes` (8 GiB by default) is refused with 413, a non-owner with 403,
and an upload cut short leaves the earlier archive as it was.

## Starting one

`start_provisioned_daemon` replies `ok` at once; the start runs in the background. The row goes
through its steps to `running`, and the daemon links to the orchestrator and shows online. Every
connected client is told of each change, so a second browser sees the daemon appear and its state
move without reloading. `get_start_attempt` returns the steps of the last attempt and how far it got.

## When a start fails

A failed start rolls back what it created: the container, process and secrets of that attempt are
removed, and the enrollment token minted for it is revoked. The daemon is left `failed` and wanted
stopped, with the step that failed and the cause on its row; nothing is retried by itself. Fix the
cause (an unreachable image reference, for example) and start it again. If a rollback cannot remove
something, the row names what is left over.

Secret values never appear in replies, logs or the audit trail.

## Not yet available

Stopping and removing a provisioned daemon, and the SSH and Kubernetes kinds, are refused with
`not_yet_supported` or reported as not offered.
