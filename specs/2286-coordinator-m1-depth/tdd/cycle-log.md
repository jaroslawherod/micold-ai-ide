# Cycle Log: Depth limit and roles on the worktree parent chain (orchestrator bots M1)

Append only. Newest last. Every entry's `red` block is the evidence that the test
existed and failed before the implementation.

## Baseline

- suite: `scripts/build-lock.sh cargo test --workspace` -> not run at planning (specs-only tasks
  unit); the first milestone records it before cycle 1
- commit: `faeb64a88`
- recorded: cycle 0, before any change

Baseline note: the workspace suite was not run (autopilot units never run a workspace-wide test,
`tasks/gate.md`; CI is the gate). Each cycle's "suite" is the touched module's tests in
`micold-core --lib` (or `--all-targets` with a filter). Behaviors of one source file were driven as
one batch (tests written together against `todo!()` stubs, one red run, one green run); the commit
holds the batch.

## Cycle 1: U1–U8 `depth.rs` (MaxDepth, Role, DepthRefusal)

- test: `crates/micold-core/src/depth.rs::tests::*` (8 new)
- red: `scripts/build-lock.sh cargo test -p micold-core --lib depth::tests`
  -> `test result: FAILED. 1 passed; 7 failed` (each `panicked at crates/micold-core/src/depth.rs:36:9`, the `todo!()` stubs)
- U7 passed on first run (the serde derive is a declaration); deliberate mutant (drop
  `rename_all`) -> `left: ["\"Bot\"", ...] right: ["\"bot\"", ...]`, FAILED; restored
- green: bodies of `get`, `Default`, `TryFrom<i64>`, `Role::of`, `message`; -> 8 passed
- refactor: none
- commit: see the `test(2286)` commit of this batch

## Cycle 2: U9 `ErrorCategory::DepthLimit`

- test: `crates/micold-core/tests/mcp_jsonrpc.rs::every_category_serialises_as_its_snake_case_name` (extended)
- red: `cargo test -p micold-core --all-targets -- every_category_serialises_as_its_snake_case_name`
  -> panicked at `tests/mcp_jsonrpc.rs:194:5` (`ALL.len()` 6, expected 7)
- green: `DepthLimit` appended to `ALL`, wire `depth_limit`; -> 1 passed
- refactor: none

## Cycle 3: U10–U11 stored `ParentLink.depth`

- test: `worktree.rs::parent_link_tests::a_link_without_depth_has_no_depth_key_and_an_older_link_reads_as_none` (new);
  `store.rs::worktree_parent_tests::{ids_and_parent_links_round_trip_through_the_store, the_stored_form_matches_the_contract}` (extended), `a_links_depth_survives_a_project_relocation` (new)
- red U10: `cargo test -p micold-core --all-targets -- parent_link_tests ...` -> FAILED at `worktree.rs:1305:9` (a `depth: null` key)
- U11 needed the field to compile (compile red); deliberate mutant `#[serde(skip)]` on `depth`
  -> 3 store tests FAILED; restored
- green: `#[serde(default, skip_serializing_if = "Option::is_none")]`; -> all pass
- refactor: none

## Cycle 4: U12–U21 `worktree_parent.rs` depth, place, backfill

- test: 10 new tests in `worktree_parent.rs::tests`; existing tests moved to a `record_under` helper (record now takes a `Placement`)
- red: `cargo test -p micold-core --lib --no-fail-fast -- worktree_parent:: parent_link_tests`
  -> `test result: FAILED. 10 passed; 15 failed` (`todo!()` in `depth_of`/`place`)
- green: `depth_by_id`, `backfill` (in `retire` and `reconcile`), `depth_of`, `place`, `parent_depth`
  on views; first green run left `a_stored_depth_wins_over_derivation` red (`left: [1] right: [3]`:
  root links ignored the stored depth); fixed; -> 33 passed
- refactor: none

## Cycle 5: U22–U24 `session.max_depth`, V20, resolved print

- test: 3 new in `daemon_config/tests.rs`
- red: `cargo test -p micold-core --lib -- session_max_depth v20_ the_resolved_view_prints_the_maximum`
  -> 3 FAILED (`todo!()` at `daemon_config/mod.rs:612:9`; no V20 error; no print line)
- green: raw `Option<toml::Value>`, `Session::max_depth`, V20 in `validate.rs`, print in `resolved.rs`;
  `daemon_config::` -> 162 passed
- refactor: none

## Cycle 6: A1–A5, U25–U27 `depth_limit` in `create_worktree` and `create_session`

- T010 first (no behaviour change): `DaemonState::{max_depth, place_worktree}`, `record_worktree_parent`
  takes `Option<&Placement>`; the tools placed with `.ok().flatten()` until T013
- test: 7 new in `crates/micold-daemon/tests/mcp/mcp_depth_limit.rs`
- red: `cargo test -p micold-daemon --test mcp mcp_depth_limit` -> `2 passed; 5 failed`: the four
  worktree refusals failed with `create_worktree succeeded`, A5 with `left: "conflict" right:
  "depth_limit"` (occupancy answered first); A4 and U27 already held (guards for the order of checks)
- green: `admit` (place + `DepthRefusal::naming` -> `ErrorCategory::DepthLimit`) after `parent_choice`
  and, in the literal form, after the `dir_name` check, moved ahead of the repository check
  (contract order); `create_session` refuses by `depth_of` after the scope check; -> 7 passed, and
  `--lib --test mcp --test mcp_create_session --test mcp_cross_session` green
- refactor: none

## Cycle 7: A6–A10, U28–U30 `neighbourhood` depth, role and `max_depth` (M2)

- test: 9 new in `crates/micold-daemon/tests/mcp/mcp_depth_limit.rs` (chain fixture for A6–A9 and
  the FR-007 boundary; spec 1945's neighbourhood fixture for the removed parent, unparented,
  named-`default` and unknown-worktree cases, and the scope check)
- red: `cargo test -p micold-daemon --test mcp mcp_depth_limit` -> `8 passed; 9 failed`: `left: Null
  right: 3` (no `max_depth`), `no depth: {"ref":"default","sessions":[...]}` (no `depth` on entries);
  `the_role_follows_the_maximum_in_force` failed for the wrong reason (`DepthRefusal` from
  `chain_by_hand` under maximum 2): fixed the test to lower the maximum after the chain, before any
  implementation
- green: `Context::neighbourhood(max)` with `max_depth` at the top (unknown answer too), `depth`/`role`
  on every entry by `depth_of` and `Role::of`, a removed parent at caller depth − 1; `read_call`
  passes `state.max_depth()`. Two spec 1945 tests compared whole objects and failed on the added
  fields (`a_removed_parent_has_no_sessions_and_no_siblings`, `an_unknown_worktree_gets_empty_lists_and_a_note`):
  their expected objects gain the new fields (contract `mcp-depth.md`), nothing removed
- refactor: none
- A11 (skill prose): no runnable test; checked by review of `.claude/skills/orchestrator-bot/SKILL.md`
- notes: grouped as one cycle like cycle 6 (one behaviour family, one function)

## Cycle 8 (M3: live edit of `session.max_depth`, A12-A17, T022-T024, T030)

- tests: `config_reload::a_max_depth_edit_is_applied_live_and_an_invalid_one_keeps_the_last_value`,
  `config_load::max_depth_outside_one_to_four_stops_startup_and_the_rest_loads`,
  `config_check::the_resolved_view_prints_the_max_depth`, and in `mcp_depth_limit.rs` the two `Live`
  tests (real file and watcher through `set_config`)
- red: none possible. V20 and the live `[session]` table shipped in M1, and `restart_keys` names no
  `session` key, so the behaviour already held; T024 is confirm-only and changed no production code
- red substitute (mutation): adding `("session.max_depth", ...)` to `restart_keys` makes
  `a_max_depth_edit_is_applied_live...` fail (`restart_needed`); reverted
- green: A12-A17 pass first run (`--test main max_depth` 3 passed, `--test mcp max_depth` 2 passed)
- refactor: none
