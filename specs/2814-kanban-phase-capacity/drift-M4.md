# Plan drift, M4

As in [drift-M2.md](drift-M2.md): one row for each changed file that the script does not match to a path in tasks.md.

| Path | Task | Reason |
|---|---|---|
| `apps/client/e2e/coordinator-approval.spec.ts` | T047 | named there |
| `apps/client/e2e/helpers.ts` | T047 | a pull request and an open decision dialog for four specs |
| `apps/client/e2e/pseudo.spec.ts` | T047 | named there as a group |
| `apps/client/e2e/rtl.spec.ts` | T047 | named there as a group |
| `apps/client/e2e/screenshots.spec.ts` | T047 | named there as a group |
| `apps/client/tests/coordinators/decisionDialog.test.tsx` | T047 | named there |
| `apps/client/tests/settings/projectKanbanGroup.test.tsx` | T047 | named there; the path is corrected |
| `apps/client/src/features/coordinators/DecisionDialog.tsx` | T053 | named there |
| `apps/client/src/features/settings/ProjectKanbanGroup.tsx` | T053 | named there |
| `apps/client/src/features/coordinators/BoardItem.tsx` | T053 | named there without its path |
| `apps/client/src/features/coordinators/BoardPane.tsx` | T053 | named there without its path |
| `apps/client/src/features/coordinators/InboxPane.tsx` | T053 | "Needs you" with the overdue items |
| `apps/client/src/features/coordinators/board.ts` | T053 | which item can be decided about, its commits, the overdue ones |
| `apps/client/src/features/coordinators/child.ts` | T053 | the badge counts the overdue items too |
| `apps/client/src/features/coordinators/useItemText.ts` | T053 | the words of a wait, a decision and an error, for the board and "Needs you" |
| `apps/client/src/i18n/en.json` | T053 | named there as a group |
| `apps/client/src/i18n/pl.json` | T053 | named there as a group |
| `packages/protocol/src/mock/index.ts` | T053 | an operator cannot approve or switch the setting, and earlier changes do not refuse a decision, as in the orchestrator (D74) |
| `docs/user-guide/coordinators.md` | T056 | named there as a group |
| `docs/user-guide/web-client.md` | T056 | named there as a group |
| `docs/user-guide/projects.md` | T056 | where the setting is |
| `packages/protocol/tests/vectors/board-scenarios.json` | T053 | the scenario that review A asked for: a replaced pull request, and changes that wait |
| `crates/micold-daemon/tests/orchestrator/ws_board_contract.rs` | T053 | its seed takes several pull requests of one item |
