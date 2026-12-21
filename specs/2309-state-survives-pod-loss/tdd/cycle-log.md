# TDD cycle log, #2309

Red output was recorded per behaviour where the test was written before the change. A behaviour
whose test passed on its first run (the code it covers had landed in the same cycle) says so.

## M1

| Task | Behaviour | Test | Red (before the change) | Green |
|---|---|---|---|---|
| T001/T009 | A discovered Claude conversation is structured Auto | `discover_claude_structured::discovered_claude_conversation_is_structured_auto` | `assertion left == right failed ... left: Terminal, right: Structured` on `origin/main` | after T009 |
| T008 | Copilot stays terminal; a second discovery changes nothing; restart keeps it idle and structured; Auto-unavailable notice | `discover_claude_structured` (4 further tests) | passed on first run: T009's change covers them (guard tests, no red) | yes |
| T010/T011 | Restart opens a structured Auto session; a failed Restart puts the row back | `ws_stateless_restart::a_running_task_is_interrupted...`, `a_failed_restart_puts_the_interrupted_task_back` | Restart opened `Provider(default)` terminal; row lost on failure | after T011 |
| T010 (review round 1) | Restart keeps the location task's hand-over note (a later replaced token reaches the session) | `a_running_task_is_interrupted...` second replacement | red against the unconditional `forget_task` (served stayed the first replacement) | after the guard `!id.is_location()` |
| T010 (round 1) | Generated-id Restart leaves one live task; token removed leaves no row; terminal provider stays terminal | `task_book_persist::restarting_a_generated_id_task_leaves_one_live_task`, `ws_stateless_restart::restarting_a_task_whose_token_was_removed_leaves_no_row`, `restart_keeps_a_terminal_provider_terminal` | written against the finished code: guard tests, no red | yes |
| T004-T007 | Task book and boot ids persist | `db/task_book.rs`, `task_book.rs` unit tests, `task_book_persist.rs` | red before the store existed (compile error: no `SqlTaskBookStore`) | yes |
| T006 (round 1) | A forgotten daemon's rows leave the store behind queued writes; a failed Restart never overwrites a live row | `task_book::tests::a_forgotten_daemon_is_dropped_behind_the_changes_already_queued`, `a_failed_restart_puts_the_row_back_but_never_over_a_live_one` | guard tests for the review's races, no red | yes |
| T013 | Both processes restart: the task is interrupted and the placements are listed once | `task_book_persist::both_processes_restart_and_the_placements_are_listed_once` | guard test over the existing first-seen rule, no red | yes |
| T015/T016 | Data lock fences a terminating process; a late write is kept | `restart::a_replacement_waits_for_the_data_lock_and_then_sees_the_late_write` | red without the lock (second became ready while the first held the store) | yes; its late write is a task-book row since round 1 |
| T017 | pod_recovery on kind | `restart/pod_recovery.rs` | CI only (no kind here) | CI |
