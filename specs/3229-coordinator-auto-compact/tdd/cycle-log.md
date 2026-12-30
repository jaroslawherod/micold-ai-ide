# Cycle Log: auto-compact threshold for coordinator sessions

Append only. Newest last.

## Baseline

- commit: 53981092e
- suite: not run whole; the workspace suite is left to CI (CLAUDE.md)
- core: `cargo test -p micold-core --lib auto_compact`: 7 passed; 0 failed

## B1 to B5: the default of a coordinator (T001 to T011)

One cycle for US1, since the batches share the build: all tests first, then all red runs, then the code.

- test: `auto_compact.rs` (`a_threshold_in_tokens_…`, `a_coordinator_table_without_a_threshold_…`), `role_prompt_contract.rs`
  (`…_read_the_notes_again_after_a_compaction`), `mcp_binding_spawn.rs` (`a_coordinator_in_a_terminal_…`), `respawn_backoff_ladder.rs`
  (`a_structured_coordinator_…`), `ws_coordinator_runtime.rs` (`a_started_coordinator_…`)
- red, core, with the types and without the behavior: `cargo test -p micold-core --lib auto_compact`: 7 passed, 2 failed:
  `left: [] right: [("CLAUDE_CODE_AUTO_COMPACT_WINDOW", "180000")]`, `left: Ok(Default) right: Ok(On { threshold: Some(Tokens(180000)) })`
- red, prompt: `cargo test -p micold-core --test main role_prompt_contract::`: 18 passed, 1 failed:
  `` `again after your context was compacted` is missing``
- red, terminal: `cargo test -p micold-daemon --test mcp_binding_spawn`: 31 passed, 1 failed: `left: [] right: ["CLAUDE_CODE_AUTO_COMPACT_WINDOW=180000"]`
- red, structured: `cargo test -p micold-daemon --test respawn_backoff_ladder`: 1 passed, 1 failed: `the start: … CLAUDE_CODE_AUTO_COMPACT_WINDOW` (unset)
- red, end to end: `cargo test -p micold-orchestrator --test orchestrator -- ws_coordinator_runtime`: 13 passed, 1 failed
- green: 9, 19, 32, 2 and 14 passed, 0 failed
- the terminal test was changed after its red: it crashed a run that had begun as a resume, which the daemon does not respawn when the
  conversation is gone (#1459), and the stand-in keeps none. It now crashes the fresh run, then resumes. What it asserts is the same
- refactor: none
- note: `setting()` of the coordinator's table answers the default whatever the table says, until B6 and B7
- note: `role_prompt_contract` is a module of the `main` test target; the command in quickstart.md and test-list.md is corrected

## B6 to B9: modes, refusals, what wins, and nothing else (T012 to T017)

One cycle for US2 and the guards of US3, since the batches share the build: tests first, with `AutoCompactError::WindowTokens` and an
`apply_unless_set` that only called `apply` so that they compile, then the red runs, then the code.

- test: `auto_compact.rs` (`a_coordinator_table_says_a_setting_or_is_refused`, `apply_unless_set_…`), `daemon_config/tests.rs` (three `v21_…`),
  `mcp_binding_spawn.rs` (`a_coordinator_is_started_with_what_its_table_says`, `a_compaction_variable_of_the_user_…`, `a_changed_setting_…`,
  `the_coordinator_setting_reaches_no_other_session`, `a_coordinator_in_a_task_worktree_…`, `a_copilot_coordinator_…`)
- red, core: `cargo test -p micold-core --lib auto_compact`: 11 passed, 3 failed: `left: Ok(On { threshold: Some(Tokens(180000)) }) right:
  Ok(On { threshold: Some(Tokens(100000)) })`; `left: [("CLAUDE_CODE_AUTO_COMPACT_WINDOW", "70"), ("DISABLE_AUTO_COMPACT", "1")]`; the
  refusals: `expected errors for: …`
- red, daemon: `cargo test -p micold-daemon --test mcp_binding_spawn`: 33 passed, 5 failed: `left: ["CLAUDE_CODE_AUTO_COMPACT_WINDOW=180000"]
  right: ["CLAUDE_CODE_AUTO_COMPACT_WINDOW=250000"]`; `left: ["CLAUDE_CODE_AUTO_COMPACT_WINDOW=180000", "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE=70"]`.
  The fifth, `the_coordinator_setting_reaches_no_other_session`, was a fault of the test: a killed session counts as running and refused the
  next one in its worktree. The helper now quits it
- green: core 14, `mcp_binding_spawn` 38, `respawn_backoff_ladder` 2 passed, 0 failed
- guards broken once, each restored after: `deny_unknown_fields` off the coordinator's table, then off the workers' (`v21_neither_…` fails each
  time); the field renamed (`v21_the_two_…` fails); role ignored and the task looked at first (`the_coordinator_setting_…` and
  `a_coordinator_in_a_task_worktree_…` fail); the window given to Copilot (`a_copilot_…` fails); the workers' setting applied at a respawn
  (`the_coordinator_setting_…` fails)
- refactor: the modes are read in `AutoCompact::of_mode` for both tables; the test of US1 uses the helper of the new ones
