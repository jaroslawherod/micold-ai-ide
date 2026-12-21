# Contract: audit rows of lifecycle commands over `/api/ws` (#1738)

Nothing on the wire changes. What changes is the audit row each of the four requests leaves.

## Refusals (unchanged, #1736)

The wire format of the four requests, their success replies and their refusals is unchanged and not
this feature's. For reference: a viewer gets `{"id": 7, "type": "error", "code": "forbidden",
"message": "a viewer may not change sessions"}`; an operator or owner naming a daemon they cannot
see gets `refused`/`not_permitted` from `refuse_drive`; a third create in flight gets `busy`. Order:
role, daemon visibility, in-flight limit. This feature adds only an audit row for each.

## Audit row

One row per request, written when the outcome is known (for `create_worktree`, after the daemon
answers, even if the socket closed meanwhile).

| Field | Value |
|---|---|
| `actor` | `user:<user id>`, else `client:<role>` |
| `action` | `worktree.create` \| `session.start` \| `session.stop` \| `task.restart` |
| `target` | see below |
| `detail` | `outcome=ok` \| `outcome=refused by=<role\|visibility\|busy> reason=<forbidden\|not_permitted\|busy>` \| `outcome=failed reason=<reason>` |

Target, space-separated `key=value` pairs in this order:

- `worktree.create`: `daemon=<d> project=<p> branch=<b>`
- `session.start`: `daemon=<d> project=<p> location=<l>`, plus ` session=<id>` when `ok`
- `session.stop`: `daemon=<d> session=<s>`
- `task.restart`: `daemon=<d> task=<t>`

Never in any field: the `prompt` of `create_session`, or any message text.

A failed append is logged at `warn` and changes neither the reply nor the command.

## Example

```text
actor=user:01J…  action=session.start  target=daemon=d1 project=p location=l session=s-42  detail=outcome=ok
actor=user:01K…  action=session.stop   target=daemon=d1 session=s-42                      detail=outcome=refused by=role reason=forbidden
```
