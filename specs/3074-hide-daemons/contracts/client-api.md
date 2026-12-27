# Contract: client API and operators

No request, answer, permission or snapshot field changes (FR-005).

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

- `stop_provisioned_daemon`: holds for one hour for a user's daemon (FR-009). A `failed` daemon can be stopped too, which
  ends its tries for that hour; it was refused before.
- `remove_provisioned_daemon` of the only user's daemon: a new one is made (Edge Cases).
- `list_provisioned_daemons` and the snapshot: while the orchestrator tries again, a row in `starting` carries the
  `failure` of the try before. A row can have the causes `identity_missing`, `away`, `version_mismatch`.

## Audit entries of the orchestrator (FR-014)

| Action | Actor | Target | Detail |
|---|---|---|---|
| `provision.add` | `orchestrator` | the new id | `by itself: no user's daemon exists` |
| `provision.start` | `orchestrator` | id | `by itself: stopped`, `by itself: away`, `by itself: failed: <cause>` |
| `provision.replace` | `orchestrator` | id | `by itself: version <found> is not supported` |

A try with the reason last written for that daemon by this process writes none.

## Log

`info`, one line per forgotten daemon: id, name, last-seen time (FR-022).
