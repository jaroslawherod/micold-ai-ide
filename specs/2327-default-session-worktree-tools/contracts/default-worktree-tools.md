# Contract: `rename_worktree` and `delete_worktree` from a Default caller

Amends feature 034's `contracts/mcp-tools.md` for one caller kind: a session whose location is the
project root (`default`). Tool names, input schemas, results and error categories are unchanged.

## `rename_worktree`

| Input | Result for a Default caller |
|---|---|
| existing worktree `W`, non-empty `display_name` | success, the worktree row with the new display name; no dialog; folder and branch unchanged; every window receives the rename |
| `worktree: "default"` | `invalid_input` ("... cannot be renamed"), as for every caller |
| empty or whitespace `display_name` | `invalid_input`, as for every caller |
| unknown worktree, or one of another project | `not_found`, as for every caller |

Never `refused_by_policy` because the caller is a Default session; no message cites Principle III.

## `delete_worktree`

| Input / state | Result for a Default caller |
|---|---|
| existing `W`, no live sessions, user allows | success; `W` removed as the sidebar removes it; branch deleted unless `delete_branch: false` |
| same, user declines | `refused_by_policy` (declined by the user); `W` untouched |
| same, no window or no answer in 60 s | `needs_confirmation`; `W` untouched |
| `W` with live sessions, no `stop_sessions` | conflict naming the live sessions; no dialog; `W` untouched |
| `W` with live sessions, `stop_sessions: true`, user allows | sessions stopped, then `W` removed, as for a worktree caller |
| `worktree: "default"` | `invalid_input` ("... cannot be deleted"); no dialog |
| unknown worktree, or one of another project | `not_found`; no dialog |
| `W` deleted meanwhile by another request | `not_found`; the pending dialog is withdrawn |

The dialog identifies the caller by session id and label (the session sits in `default`) and lists
the worktree's loss summary; `self_targeted` is `false`. Every outcome writes one audit line.
Targets: every worktree of the project, whatever its recorded parent (FR-016).
