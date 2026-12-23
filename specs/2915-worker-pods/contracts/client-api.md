# Contract: the client API

Additive. The TypeScript types are generated from `micold-core/src/client_api/messages.rs`.

## Requests

| Request | Role | Answer |
|---|---|---|
| `remove_coordinator {coordinator, accept_loss?: [unit]}` | as today | `coordinator_runtime`, or `loss_confirmation {workers: [...]}` when a worker on the list is not in `accept_loss`. Without the field (an older client) and with such a worker: refused `unsaved_work` |
| `discard_worker_pod {unit, seen: digest}` | owner, operator | `ok`, or `loss_confirmation` when the digest is not of what is unsaved now. Refused `forbidden` for a viewer, `not_kept` for a pod that is neither kept nor unreachable |
| `start_worker_session {unit}` | owner, operator | starts the session of a kept pod again; an existing session restart for a unit that is not over |

`loss_confirmation.workers[]`: `unit`, `project`, `branch`, `in_turn`, `unsaved: UnsavedWork`, `digest`.

## Views

`CoordinatorChild` (children list) and the board item gain an optional `pod`:

| Field | |
|---|---|
| `state` | `starting`, `running`, `unreachable` (M2), `checking`, `kept`, `releasing` |
| `attempt` | from the second attempt on |
| `cause` | a cause key and its detail |
| `unsaved` | `UnsavedWork` when `kept` |
| `can_discard` | by the viewer's role |

A task in TODO shows `start_cause` when its last start failed or found no room. `ProvisionedSummary.coordinator` (exists)
also names the coordinator of a worker's daemon, with `role: coordinator | worker`.

Changes are pushed by the feeds that exist; a change is shown within 5 seconds.

## Refused on a worker's daemon (FR-028)

Code `worker_daemon`, while the row is there: `stop_provisioned_daemon`, `remove_provisioned_daemon`, removing the worker's project,
adding a project, creating or deleting a worktree, creating a session. The guard sits in one function that `ws.rs` asks before it dispatches a
request that names a daemon; the driver's own calls go through `LinkDirectory` below it. A daemon that is a worker's with no row (its
unit is unknown) can be removed there, after the confirmation of its unsaved work (FR-021).

## Client

`BoardItem`, `ChildrenPane`, `CoordinatorPage` and `ProvisionedDaemons` in `apps/client/src/features/`. The list of unsaved
work is one new shared component `UnsavedWorkList` in `apps/client/src/components/`, used by the row and in the shared
`ConfirmDialog`. All strings are keys under `coordinator.worker.*` in `en.json` and `pl.json`, with plural forms.
