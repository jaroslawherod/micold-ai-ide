# #3512 hand-over notes (delete this file before the PR is ready)

Task af6ddad8, branch task-af6ddad8, phase IMPLEMENT. No PR yet. Plan recorded with record_plan.

## Done
- Migration 0060 (sqlite, postgres): `message_state.rev` stamped by triggers; indexes for the direct queries.
- `messages_store.rs`: listings read only rows changed since the last look; `rows_read()` for tests.
- `board_store.rs`: question and done queries limited to units of open items.
- Tests in `tests/orchestrator/messages.rs`.
- `--lib` and `--test main`, bounce_limit, hold_and_first, main_ci pass.

## Left
- `--test orchestrator` failures to look at: `store_scan::key_scan::sqlite_tables_carry_tenant_and_owner`
  (the new `message_clock` table has no tenant column), `store_migrations::every_shipped_version_upgrades_...`
  (data compare and the new column, probably), `settings::overrides::ten_thousand_tasks_load_within_the_boards_budget`
  (check: board query change or index), `token_use_store::sc005_...` (timing; check whether it fails on main).
- Then push, `gh pr create`, `report_pr`.

## PR text
- Coordinator's answer: test-based numbers; say the local stack was not measured (worker has no docker/PostgreSQL).
- Dominating callers (from code, not measured): `directory.list()` snapshot (`question_views` + `child_views`,
  each reads every coordinator's mailbox; feed 1 s, wake watch 1 s, exit watch, board tick), unit supervision
  per session observation, wake watch (`withdraw_silences`, `judge`), `judge_offers`, parked pointers.
- Before: each read = whole history (~1700 rows, ~46/s in the issue). After: 0 rows when nothing changed (test).
- Queries outside the store (token_facts waiting_messages, unit-lost checks) were not changed.

## Last run
The `--test orchestrator` run was stopped at the 1 h background limit before it finished. Several
`worker_pods::flow_steps` tests ran for over 60 s (some then passed): check whether one hangs, or is
slower because of the listing lock, by running that module alone on this branch. Log: /tmp/claude-65532/t3512b.log.
Run single failing tests, not the whole target.
