# Quickstart: see the depth limit work

## Automated

```sh
mise run test-core                                              # depth, role, V20, stored depth
scripts/build-lock.sh cargo test -p micold-daemon --test mcp mcp_depth_limit   # refusal, neighbourhood, live edit
```

Real stack (cluster available, as the other `tokens` e2e tests):

```sh
MICOLD_E2E_SUITES=tokens mise run e2e-kind   # needs MICOLD_E2E=1, set by the kind harness; else tokens tests skip
```

Expected: a `default` session reads `neighbourhood` → `max_depth: 3`, own `depth: 0`, `role:
"bot"`; creates A, B (parent A), C (parent B); D (parent C) fails `depth_limit` naming depth 4, 3
and `session.max_depth`, and no branch or directory for D exists.

## By hand

1. Start a daemon with no `max_depth`; in a Claude session in `default`, ask it to call
   `neighbourhood`: depth 0, role bot, max 3.
2. Ask it to create worktrees A, then B with `parent: "A"`, C with `parent: "B"`, D with
   `parent: "C"`: the last fails with `depth_limit`.
3. Add `[session]\nmax_depth = 2` to `daemon.toml`; within 5 s `neighbourhood` reports max 2 and C
   as `worker`; `create_session` in C fails `depth_limit`, `start_session` of C's existing session
   does not.
4. Set `max_depth = 5`: the daemon's `config` diagnostic shows `last_error` V20; max stays 2.

See [contracts/mcp-depth.md](contracts/mcp-depth.md) for the exact fields and messages.
