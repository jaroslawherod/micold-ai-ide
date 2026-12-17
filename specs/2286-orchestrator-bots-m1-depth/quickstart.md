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

## Result (close, 2026-12-17, at 770869294)

- `mise run test-core`: every core test binary green up to `tests/terminal_history_store.rs`, which
  fails one test (`unix::the_directory_is_0700_and_the_file_0600`), the host-only red already
  recorded at M1 (ledger, *Follow-ups not done*). The feature does not touch that code; CI runs the
  full suite.
- `cargo test -p micold-daemon --test mcp -- mcp_depth_limit mcp_worktree_parent max_depth`: 62
  passed, 0 failed (refusal, neighbourhood depth and role, live edit, and the spec 1857/1945 parent
  tests). This run predates the close unit's test edits below.
- After the close unit strengthened `mcp_depth_limit.rs` and `config_load.rs`: `--test mcp
  mcp_depth_limit` 19 passed, 0 failed; `--test main config_load` 20 passed, 0 failed;
  `cargo fmt --check` and `cargo clippy -p micold-daemon --tests -D warnings` clean.
- Real stack (`e2e-kind`): not run locally, no kind cluster on this host; CI's `run-e2e` covers
  `tokens/mcp_depth.rs`.
- By hand: not run. The in-process tests drive the same MCP tools, `daemon.toml` file watcher and
  `config` diagnostic as steps 1 to 4 (`mcp_depth_limit.rs`, `config_reload.rs`).

SC-005 (T027): the spec 1857 and 1945 parent tests pass. Two kinds of change, no assertion
loosened: M1 (#2535) moved the fixtures of `mcp_worktree_parent.rs`,
`mcp_worktree_parent_neighbourhood.rs`, `mcp_worktree_parent_visibility.rs` and the
`worktree_parent.rs` unit tests from `record_worktree_parent(.., Some(&choice))` to
`place_worktree` then `record_worktree_parent(.., placed.as_ref())` (signature change), and M2
(#2605) added `depth`, `role` and `max_depth` to two whole-object expectations in
`mcp_worktree_parent_neighbourhood.rs` (`a_removed_parent_has_no_sessions_and_no_siblings`,
`an_unknown_worktree_gets_empty_lists_and_a_note`).
