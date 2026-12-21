# Data model: Default session renames and deletes worktrees

No new type, field, wire message or stored record. The feature changes one row set of an existing
decision table: `micold_core::mcp::policy::decide(caller, operation, facts, access) ->
PolicyDecision`.

## Entities (existing)

- **Caller** (`micold_core::mcp::policy::Caller`): `session: SessionId`, `location:
  SessionLocation` (`Default` | `Worktree(dir_name)`); `is_default()`.
- **Operation** (`Operation::RenameWorktree { worktree, display_name }`,
  `Operation::DeleteWorktree { worktree, stop_sessions, delete_branch }`).
- **PolicyDecision**: `Proceed` | `Confirm(ConfirmedOp)` | `Refuse(OpError)`.
- **ConfirmedOp::DeleteWorktree { stop_sessions, delete_branch }**: what the dialog asks.

## Decision table for the two tools

| Caller location | Operation | Before (3.0.0) | After (3.1.0) |
|---|---|---|---|
| `Default` | `RenameWorktree` | `Refuse(refused_by_policy, Principle III)` | `Proceed` |
| `Default` | `DeleteWorktree{s,b}` | `Refuse(refused_by_policy, Principle III)` | `Confirm(DeleteWorktree{s,b})` |
| `Worktree(_)` | `RenameWorktree` | `Proceed` | `Proceed` (unchanged) |
| `Worktree(_)` | `DeleteWorktree{s,b}` | `Confirm(DeleteWorktree{s,b})` | unchanged |
| any | every other operation | as today | unchanged (FR-007) |

## Request flow in the daemon (unchanged order)

`delete_worktree`: `default` target → `invalid_input` · scope and existence → `not_found` ·
`decide` → `Confirm` · live sessions without `stop_sessions` → conflict (no dialog) ·
`ask_user` → allowed / declined (`refused_by_policy`) / unanswered (`needs_confirmation`) ·
removal (sidebar's own delete) · one audit line.

`rename_worktree`: `default` target or empty name → `invalid_input` · scope and existence →
`not_found` · `decide` → `Proceed` · `ops::rename_worktree` · one audit line.

For a Default caller `is_self_targeted` is always `false`, so the deferred self-delete path is
never taken.
