# Plan drift, M2

tasks.md writes paths under `apps/client/` with short names (`tests/`, `src/ui/`, `e2e/`, `desk/`, `overview/`), some in
braces, and `scripts/autopilot/plan-drift.sh` reads no `.ts` or `.tsx` path (it says the tasks name no file). This
compares `da51f44..HEAD` (both parts of M2) with the paths T025 to T038 name.

Files that no task names:

| Path | Reason |
|---|---|
| `apps/client/app/(app)/sessions.tsx` | T032: the page no longer draws the status bar. |
| `apps/client/e2e/coordinator-approval.spec.ts` | T029, T030: it pressed a card's buttons, which are in the card's menu. |
| `apps/client/e2e/coordinator-ci-loop.spec.ts` | T029, T030: it pressed a card's buttons, which are in the card's menu. |
| `apps/client/e2e/coordinator-hold.spec.ts` | T029, T030: it pressed a card's buttons, which are in the card's menu. |
| `apps/client/e2e/desk-bottom.spec.ts` | T031: All sessions had the status bar this spec expected. |
| `apps/client/e2e/drawer.spec.ts` | T032: the rail's tab order includes the status mark. |
| `apps/client/e2e/geometry.spec.ts` | T025: the conversation spans the pane instead of a centred 720 px column. |
| `apps/client/e2e/helpers.ts` | T029: `taskAction` opens a card's menu for the specs. |
| `apps/client/e2e/navigation.spec.ts` | T031: its status-bar assertion reads the sidebar status. |
| `apps/client/e2e/needs-you-workers.spec.ts` | T031: the status bar's Need you button is gone. |
| `apps/client/e2e/pseudo.spec.ts` | T031: its status-bar assertions read the sidebar status. |
| `apps/client/e2e/rtl.spec.ts` | T030, T036: the card's menu and the table's column order mirror. |
| `apps/client/eslint-suppressions.json` | Pruned: the rewritten files lost baseline violations (design rules, *Guards*). |
| `apps/client/src/features/coordination/desk/DeskHeader.tsx` | T028: the bar toggle of the side column. |
| `apps/client/src/features/coordination/desk/WorkerList.tsx` | T036: `child.open` takes a name, task or project. |
| `apps/client/src/features/platform/navigation/PlanUsageStatus.tsx` | T032: the status bar's element and its headline reading go with the bar. |
| `apps/client/src/features/platform/overview/OverviewCard.tsx` | T032: a card takes its place in the packed grid and reports its height. |
| `apps/client/src/features/platform/overview/masonry.ts` | T032: `masonry()`, in its own file beside `Overview.tsx`. |
| `apps/client/src/features/platform/shell/ContextBar.tsx` | T028: the column toggle in the bar. |
| `apps/client/src/features/platform/shell/barSlot.tsx` | T028: the column toggle in the bar. |
| `apps/client/src/features/sessions/attention/attention.ts` | T032: a comment named the status bar. |
| `apps/client/src/features/sessions/transcript/markdown/Markdown.tsx` | T026: the markdown blocks. |
| `apps/client/src/features/sessions/transcript/markdown/blocks.tsx` | T026: the markdown blocks. |
| `apps/client/src/theme/layout.ts` | T026, T030, T036: the prose, board column and table column widths. |
| `apps/client/src/ui/index.ts` | T036: exports `AppTable`. |
| `apps/client/tests/features/platform/navigation/home.test.tsx` | Follows its production file (plan.md, *Tests that change*). |
| `apps/client/tests/features/platform/navigation/planUsage.test.tsx` | Follows its production file (plan.md, *Tests that change*). |
| `apps/client/tests/features/platform/navigation/statusBar.test.tsx` | T031 names it for deletion: deleted with the status bar. |
| `apps/client/tests/features/platform/shell/useShellDrawer.test.tsx` | Follows its production file (plan.md, *Tests that change*). |
| `apps/client/tests/features/sessions/transcript/TranscriptView.test.tsx` | Follows its production file (plan.md, *Tests that change*). |
| `apps/client/tests/features/sessions/transcript/markdown/Markdown.test.tsx` | Follows its production file (plan.md, *Tests that change*). |
| `apps/client/tests/platform/preferences.test.ts` | Follows its production file (plan.md, *Tests that change*). |
| `apps/client/tests/support/taskMenu.ts` | T029: opens a card's menu for the Jest tests. |
| `apps/client/tests/ui/kit.test.tsx` | T036: the kit gallery has `AppTable`. |
| `docs/development/client.md` | T037: docs and design rules for Part 2. |
| `docs/development/ui-design-rules.md` | T037: docs and design rules for Part 2. |
| `docs/user-guide/coordinators.md` | T037: docs and design rules for Part 2. |
| `docs/user-guide/web-client.md` | T037: docs and design rules for Part 2. |

Named by a task and not touched:

| Path | Reason |
|---|---|
| `scripts/e2e/e2e-kind-local.sh` | T038 runs `e2e-desk-browser.mjs` through it (milestone Verify); it needs no change. |

Named by a task, with its short path:

| Path | Task |
|---|---|
| `apps/client/e2e/coordinator-board.spec.ts` | T029 |
| `apps/client/e2e/coordinator-workers.spec.ts` | T035 |
| `apps/client/e2e/desk.spec.ts` | T027 |
| `apps/client/e2e/markdown.spec.ts` | T025 |
| `apps/client/e2e/overview.spec.ts` | T031 |
| `apps/client/e2e/sidebar.spec.ts` | T033 |
| `apps/client/src/features/coordination/BoardColumn.tsx` | T030 |
| `apps/client/src/features/coordination/BoardItem.tsx` | T030 |
| `apps/client/src/features/coordination/BoardPane.tsx` | T030 |
| `apps/client/src/features/coordination/ChildrenPane.tsx` | T036 |
| `apps/client/src/features/coordination/desk/Desk.tsx` | T028 |
| `apps/client/src/features/platform/navigation/StatusBar.tsx` | T032 |
| `apps/client/src/features/platform/overview/Overview.tsx` | T032 |
| `apps/client/src/features/platform/shell/useShellDrawer.tsx` | T032 |
| `apps/client/src/features/sessions/attention/AttentionList.tsx` | T034 |
| `apps/client/src/features/sessions/transcript/TranscriptView.tsx` | T026 |
| `apps/client/src/i18n/en.json` | T034 |
| `apps/client/src/i18n/pl.json` | T034 |
| `apps/client/src/platform/preferences.ts` | T028 |
| `apps/client/src/ui/AppTable.tsx` | T036 |
| `apps/client/tests/features/coordination/board.test.tsx` | T029, T035 |
| `apps/client/tests/features/coordination/decisionDialog.test.tsx` | T035 |
| `apps/client/tests/features/coordination/desk/desk.test.tsx` | T027, T035 |
| `apps/client/tests/features/coordination/desk/deskStatus.test.tsx` | T035 |
| `apps/client/tests/features/coordination/desk/workersTable.test.tsx` | T035 |
| `apps/client/tests/features/platform/overview/Overview.test.tsx` | T031 |
| `apps/client/tests/features/platform/overview/masonry.test.ts` | T031 |
| `apps/client/tests/features/sessions/attention/attention.test.tsx` | T033 |
| `apps/client/tests/ui/AppTable.test.tsx` | T035 |
| `scripts/e2e/e2e-desk-browser.mjs` | T038 |

## Named by a task and only partly done

| Task | Gap |
|---|---|
| T038 | `scripts/e2e/e2e-desk-browser.mjs` checks the Workers view on the real stack only as far as its empty state: that stack starts no worker. The table (columns, names, stacking) is covered by `coordinator-workers.spec` on the mock and `workersTable.test`. |

## Review round 1 fixes

Production files the fixes add to the list above:

| Path | Finding |
|---|---|
| `apps/client/src/features/coordination/QuestionCard.tsx`, `desk/NeedsYou.tsx` | A2, A3 |
| `apps/client/src/features/coordination/child.ts`, `desk/WorkerList.tsx` | U2: the shared state mark |
| `apps/client/src/features/platform/shell/useShellDrawer.tsx` | B1: the count on Coordinators |
| `apps/client/src/ui/AppText.tsx`, `src/ui/index.ts` | U4, U3 |
| `apps/client/e2e/md3.spec.ts` | U6: the card takes the card surface (R-CARD-1) |

