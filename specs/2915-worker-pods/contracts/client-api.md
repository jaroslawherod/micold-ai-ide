# Contract: the client API

Additive. The TypeScript types are generated from `micold-core/src/client_api/messages.rs`.

## Requests

| Request | Role | Answer |
|---|---|---|
| `remove_coordinator {coordinator, accept_loss?: [unit]}` | as today | `coordinator_runtime`, or `loss_confirmation {workers: [...]}` when a worker on the list is not in `accept_loss`. Without the field (an older client) and with such a worker: refused `unsaved_work` |
| `discard_worker_pod {unit, seen: digest}` (`seen` empty: ask what would be lost) | owner, operator | `ok`, or `loss_confirmation` when the digest is not of what is unsaved now. Refused `forbidden` for a viewer, `not_kept` for a pod that is neither kept nor unreachable |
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
| `can_discard` | the pod is kept; the client offers it to an owner or operator only |

`cause_detail` holds the cluster's own words. A worker that starts and has no unit yet is a child row with `state: working` and `pod.state: starting`.

A task in TODO shows `start_cause {no_room, cause}` when its last start failed or found no room. `ProvisionedSummary.coordinator` (exists)
also names the coordinator of a worker's daemon, with `role: coordinator | worker`.

Changes are pushed by the feeds that exist; a change is shown within 5 seconds.

## Refused on a worker's daemon (FR-028)

Code `worker_daemon`, while the row is there:

| | Requests |
|---|---|
| the daemon itself | `stop_provisioned_daemon`, `remove_provisioned_daemon`, `replace_provisioned_daemon`, `edit_provisioned_daemon`, `start_provisioned_daemon`, `forget_daemon`, `revoke_daemon` |
| its projects | `add_project`, `forget_project`, `update_project` when its `placements` add or remove one on that daemon |
| work by hand | `create_worktree`, `create_session`, `start_coordinator_session` |

Everything else is allowed: reading, talking to the worker's session, ending it and starting it again, `reconnect_daemon`. The guard is
one function that `ws.rs` asks before it dispatches. It classifies every request in a `match` without a wildcard; the daemon is the
one a request names in `daemon`, in `daemon_id` or in a placement. The driver's own calls, its revocation too, are made below the
guard. A daemon that is a worker's with no row (its
unit is unknown) can be removed there, after the confirmation of its unsaved work (FR-021): `confirmation_required` then
carries `unsaved`.

## Client

`BoardItem`, `ChildrenPane`, `CoordinatorPage` and `ProvisionedDaemons` in `apps/client/src/features/`. The list of unsaved
work is one new shared component `UnsavedWorkList` in `apps/client/src/components/`, used by the row and in the shared
`ConfirmDialog`. All strings are keys under `coordinator.worker.*` in `en.json` and `pl.json`, with plural forms.
