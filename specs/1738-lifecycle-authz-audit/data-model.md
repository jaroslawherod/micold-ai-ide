# Data model: role rules and audit of lifecycle commands (#1738)

No schema change: entries go in the existing append-only audit store
(`micold_core::orchestrator::{AuditStore, NewAuditEntry}`; columns `at`, `actor`, `action`,
`target`, `detail`). The types below are in-memory, in the new module
`crates/micold-daemon/src/orchestrator/lifecycle.rs`.

## LifecycleCommand

What one lifecycle request asks for, taken from a `RequestBody` by `LifecycleCommand::of(&body) ->
Option<LifecycleCommand>` (`None` for every other request).

| Variant | From request | Fields kept | Action |
|---|---|---|---|
| `CreateWorktree` | `create_worktree` | daemon, project, branch | `worktree.create` |
| `StartSession` | `create_session` | daemon, project, location (never `prompt`, FR-006) | `session.start` |
| `StopSession` | `end_session` | daemon, session | `session.stop` |
| `RestartTask` | `restart_task` | daemon, task | `task.restart` |

- `action() -> &'static str`.
- `target(started: Option<&str>) -> String`: see the contract. `started` is the new session id,
  given only for an `ok` start (D6).
- Required role: operator (owner included), `authz::may_change_lifecycle`.

## Outcome

| Variant | Detail written | When |
|---|---|---|
| `Ok` | `outcome=ok` | the directory call returned `Ok` |
| `Refused { by: Role }` | `outcome=refused by=role reason=not_permitted` | `may_change_lifecycle` said no (FR-001) |
| `Refused { by: Visibility }` | `outcome=refused by=visibility reason=not_permitted` | `refuse_drive` said no |
| `Refused { by: Busy }` | `outcome=refused by=busy reason=busy` | `CREATES_IN_FLIGHT` reached (create only) |
| `Failed { reason }` | `outcome=failed reason=<reason>` | the directory call returned an `ApiError` (its `reason`, else its `code` name), the daemon list failed (`internal`), or the create's outcome could not be learned (`outcome_unknown`) |

`detail(&self) -> String`. The reason is an orchestrator token, the daemon's snake_case refusal
kind (`ApiError.reason`) or an `ErrorCode` name, never `ApiError.message`; no user input reaches
the entry.

## Actor

`lifecycle::actor(user, role)`: `user:<UserId>` when the socket has a signed-in user, else
`client:<role>` (FR-008).

## LifecycleAudit

`{ tokens: Arc<TokenService>, actor: String }`, `Clone + Send + 'static`; `None` when the
directory has no token store. `async fn write(&self, cmd, started, outcome)` appends one row in
`spawn_blocking` and logs a failed append (FR-007). `guard(cmd) -> AuditGuard`: armed until
`AuditGuard::write` consumes it; dropped armed, it writes `failed reason=outcome_unknown` on a
`std::thread::spawn` thread, since a blocking append fails on a runtime thread.

## State: one create in flight (R3)

```text
request ──role/visibility/busy refused──▶ audit(refused), reply refused
   │
   ▼
detached task: create_worktree ──Ok/Err──▶ audit(ok | failed), guard disarmed, reply to sink
   │                                          (dropped if socket closed)
   └── dropped before the outcome ──▶ guard (std thread): audit(failed outcome_unknown)
socket waiter (in `creates`): awaits the JoinHandle; aborted on close, the detached task is not
```

Invariant: one entry per lifecycle request (SC-003).
