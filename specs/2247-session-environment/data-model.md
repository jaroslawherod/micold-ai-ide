# Data model: #2247

No new stored entity.

## Git identity (existing)

`micold_core::project_registry::GitIdentity { name, email }`, validated by `GitIdentity::new` (trimmed, one line, email has `@` and no whitespace). Stored on `ProjectEntry.git_identity`, carried in `WorkOrder.git_identity`.

## Session git environment (new, in memory)

Derived, never stored: `GitIdentity::env_pairs()` returns, in order,

| Name | Value |
|---|---|
| `GIT_AUTHOR_NAME` | `name` |
| `GIT_AUTHOR_EMAIL` | `email` |
| `GIT_COMMITTER_NAME` | `name` |
| `GIT_COMMITTER_EMAIL` | `email` |

Held in `DaemonState::task_session_env[cwd]` with the task's git credential environment, dropped with the task. Reserved names: the four are added to `session_env::ALSO_RESERVED`, so an allowlist cannot name them.

State: absent identity or an identity that fails `GitIdentity::new` revalidation gives no pairs (never half applied).

## Tool list row (extended)

`<binary> <image> [session] [# comment]`; `image` is `daemon` or `host`; `session` marks tools the preflight and `scripts/autopilot/*.sh` need.
