# Contract: `session.max_depth` and the stored depth

## `daemon.toml`

```toml
[session]
max_depth = 3   # optional; whole number 1 to 4; default 3; live
```

- Rule **V20**: present and not an integer from 1 to 4 (including `0`, `5`, `-1`, `"3"`, `2.5`) →
  error at `session.max_depth`: `` `session.max_depth` must be a whole number from 1 to 4 ``.
- At start-up a V20 error stops the daemon like any rule. At live reload the whole edit is ignored,
  the last good config stays in force, `last_error` carries the V20 error.
- `micold-daemon config check` and the `config` diagnostic section print `session.max_depth: <n>`,
  the value in force (3 when absent).

## Project state (`worktree_parents`)

```json
{ "<child-uuid>": { "parent": "default" | { "worktree": "<uuid>" }, "removed": false,
                    "last_name": "feat-1812-y", "depth": 2 } }
```

`depth` is optional and omitted when unknown; older builds ignore it. A newer build reading a link
without it derives and writes it at the next catalog refresh.
