# Contract: lifecycle commands over `/api/ws` and their audit rows (#1738)

The wire format of the four requests and their success replies is unchanged. What changes is who
is refused, the order of the checks, and the audit row each request leaves.

## Refusal

A request refused by role or by daemon visibility is answered, as `refuse_drive` answers today:

```json
{"id": 7, "type": "error", "code": "refused", "reason": "not_permitted", "message": "…"}
```

Order: (1) role: viewer → refused, the daemon list is not read; (2) daemon visibility; (3) for
`create_worktree`, the in-flight limit → `reason: "busy"` as today. A refused request is not
relayed to the daemon.

| Request | viewer | operator | owner |
|---|---|---|---|
| `create_worktree` | refused `not_permitted` | relayed | relayed |
| `create_session` | refused `not_permitted` | relayed | relayed |
| `end_session` | refused `not_permitted` | relayed | relayed |
| `restart_task` | refused `not_permitted` | relayed | relayed |

Every other request keeps today's rules.

## Audit row

One row per request, written when the outcome is known (for `create_worktree`, after the daemon
answers, even if the socket closed meanwhile).

| Field | Value |
|---|---|
| `actor` | `user:<user id>`, else `client:<role>` |
| `action` | `worktree.create` \| `session.start` \| `session.stop` \| `task.restart` |
| `target` | see below |
| `detail` | `outcome=ok` \| `outcome=refused by=<role\|visibility\|busy> reason=<reason>` \| `outcome=failed reason=<reason>` |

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
actor=user:01K…  action=session.stop   target=daemon=d1 session=s-42                      detail=outcome=refused by=role reason=not_permitted
```
