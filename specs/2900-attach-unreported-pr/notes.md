# #2900 working notes

- Workspace limit 2 GiB: `micold-core` does not even type-check here. Do NOT build locally; `rustfmt` only, CI compiles and tests.
- No subagent while anything builds. Unreported PRs are monitored only (user decision, ledger D10).

## Done
- T001, T003 failing tests (commit 5c91ea2c2)
- T002, T004 (newest_open, lookup step), T005-T007 (store, migration 0042, fixtures): written, not compiled

## Left
- T008-T020, review A and B, push, PR, report_pr, CI, handoff
