# Contract: depth and role in the agent tools

Extends `specs/1945-mcp-parent-sibling-view/contracts/mcp-neighbourhood.md` and
`specs/1857-worktree-parent/contracts/mcp-parent.md`. Everything they say still holds.

## `neighbourhood` additions

```json
{
  "max_depth": 3,
  "worktree": { "ref": "B", "depth": 2, "role": "lead", "sessions": [ ... ] },
  "parent":   { "ref": "A", "depth": 1, "role": "lead", "state": "known", "recorded": true, "sessions": [ ... ] },
  "siblings": [ { "ref": "B2", "depth": 2, "role": "lead", "sessions": [ ... ] } ],
  "children": [ { "ref": "C", "depth": 3, "role": "worker", "sessions": [ ... ] } ]
}
```

- `max_depth`: the maximum in force, in every answer (the unknown-worktree answer too).
- `depth`, `role` on every entry object. The caller in `default`: `"worktree": {"ref": "default",
  "depth": 0, "role": "bot", ...}`, `parent` stays `null`.
- Removed parent: `{ "ref": <last name>, "depth": <caller depth − 1>, "role": ..., "state":
  "removed", "recorded": true, "sessions": [] }`.
- `role`: `bot` (depth 0), `worker` (depth ≥ `max_depth`), `lead` otherwise.

## `depth_limit` refusals

Category `depth_limit` (seventh category; text `depth_limit: <message>`, `structuredContent.error`
as for every category). Nothing is created.

| Call | When | Message (exact form) |
|---|---|---|
| `create_worktree` (literal, `name` or branch-derived dir known) | parent depth + 1 > max | `creating worktree "<dir>" would put it at depth <d>, deeper than the maximum depth <max> set by session.max_depth; do not create it: hand this work to your parent session (send_parent_input)` |
| `create_worktree` (derived form) | same | same, with `a new worktree` in place of `worktree "<dir>"` |
| `create_session` | target worktree depth > max | `worktree "<dir>" is at depth <d>, deeper than the maximum depth <max> set by session.max_depth; no new session may be created there: hand this work to your parent session (send_parent_input)` |

Order of checks in `create_worktree`: arguments → caller and scope (`parent_choice`: a hidden or
unknown parent is still `invalid_input`) → literal form only: `dir_name` (an invalid name is
`invalid_input` and wins) → **depth** → repository, policy, derived naming, git. Every check runs
before any git, file or record change. In
`create_session`: caller and scope → **depth** → policy, mode, occupancy, CLI.

Not refused for depth: `start_session`, resuming, any other tool, and every action in the app.
