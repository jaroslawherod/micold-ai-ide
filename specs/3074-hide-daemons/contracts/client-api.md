# Contract: client API and operators

No request or permission changes, and no field goes or changes its type (FR-005). One field is added:

| Where | Field | Meaning |
|---|---|---|
| `ProvisionedSummary` in the snapshot | `lost: bool`, left out when `false` | this user's daemon can never link again (data-model.md, *lost*), so it does not count as existing |

## What an operator uses instead of the section (FR-024)

| In the section | Remains |
|---|---|
| Enrollment token | `create_enrollment_token`, `list_enrollment_tokens`, `revoke_enrollment_token` |
| Revoke | `revoke_daemon` |
| Forget, Reconnect | `forget_daemon`, `reconnect_daemon` |
| Add, Edit, Start, Stop, Replace, Remove | `add_provisioned_daemon`, `edit_…`, `start_…`, `stop_…`, `replace_…`, `remove_provisioned_daemon` |
| A daemon's own settings | the requests the section sent (settings, start script, variable list) or the daemon's configuration file |
| Claude sign-in state, certificate, notice of variables | `list_daemon_details`; `dismiss_env_notice`; the message in the session |

The documentation has one complete example: signing in, opening `/api/ws` and sending `create_enrollment_token`.

## Changed meaning

- `remove_provisioned_daemon` of the only user's daemon: a new one is made (Edge Cases). `stop_provisioned_daemon` keeps its
  meaning: the daemon stays stopped, and no other is made.
- A `failed` user's daemon is tried again by itself. A stop during a try ends that; the row is then `failed` with the cause
  `cancelled`, also when the try was just failing for another cause. Between two tries there is nothing to stop.
- A `stop_provisioned_daemon` that fails leaves the row `failed` with the cause `stop_failed` (today: the cause of the step
  that failed, mostly `internal`); the reason text is the same. It is not started again by itself.
- `list_provisioned_daemons` and the snapshot: while the orchestrator tries again, a row in `starting` carries the
  `failure` of the try before. A user's row that is `failed` turns `running` when its daemon links.

## Audit entries of the orchestrator (FR-014)

| Action | Actor | Target | Detail |
|---|---|---|---|
| `provision.add` | `orchestrator` | the new id | `by itself: no user's daemon exists` |
| `provision.start` | `orchestrator` | id | `by itself`, or `by itself: failed: <cause>` |

A try with the detail last written for that daemon by this process writes none.

## Log

`info`, one line per forgotten daemon: id, name, last-seen time (FR-022).
