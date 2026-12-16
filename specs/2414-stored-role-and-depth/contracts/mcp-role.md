# Contract: stored role in the agent tools

Extends `specs/2286-orchestrator-bots-m1-depth/contracts/mcp-depth.md` (the `depth_limit` refusals, their order and messages are unchanged) and #2605's `neighbourhood` fields.

## `neighbourhood`

Same shape as M1a. `depth` and `role` come from storage; `role` is `"coordinator"` or `"worker"`, never `bot` or `lead`.

```json
{
  "max_depth": 3,
  "session": { "depth": 2, "role": "worker" },
  "worktree": { "ref": "B", "depth": 2, "role": "worker", "sessions": [ ... ] },
  "parent":   { "ref": "A", "depth": 1, "role": "worker", "state": "known", "recorded": true, "sessions": [ ... ] },
  "siblings": [ { "ref": "B2", "depth": 2, "role": "worker", "sessions": [ ... ] } ],
  "children": [ { "ref": "C", "depth": 3, "role": "worker", "sessions": [ ... ] } ]
}
```

- `session`: the caller's own standing, `{"depth": 2, "role": "worker"}`, read from the caller's session record by `caller_standing` (never from arguments). It is independent of `worktree.role`: a session and its worktree can differ once M12a adds coordinators. Each `sessions` row of every entry also carries `depth` and `role` from its own record (old records: `worker`, depth of the location).
- `default`: `depth 0`, `role "worker"` (the root is not stored; fixed by FR-004).
- A removed parent keeps the role and depth recorded for it (`depth` as M1a: caller depth minus 1 when nothing is stored).
- Old records: `role "worker"`, depth as M1a; never missing.
- Lowering `session.max_depth` changes `max_depth` only.

## Creation paths (who decides the role)

| Path | Role |
|---|---|
| `create_worktree`, `create_session`, `start_session` through MCP | `worker`, always, even from a coordinator caller |
| app and client API create of a worktree or session | `worker` (no coordinator path until M12a) |

Depth rules are M1a's. A refused call records nothing.

## Ignored arguments

`create_worktree`, `create_session`, `start_session` and the other tools accept no `role`, `depth`, `coordinator` or similar argument. One passed anyway is dropped by the parser: no error, no echo, the same result as the call without it. A test pins this.

## Descriptions

Tool descriptions in core `mcp/tools.rs` and the user guide say: roles are `coordinator` and `worker`, stored when the session or worktree is created, not settable by an agent; they no longer mention `bot` or `lead` as roles.
