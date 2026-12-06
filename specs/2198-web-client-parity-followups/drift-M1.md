# Plan drift, M1

One line per changed file the tasks of M1 do not name. Paths are repo-relative.

| Path | Reason |
|---|---|
| `apps/client/app/(app)/index.tsx` | Passes the picked worktree and `listed` set through the sidebar stores (T007-T009); task T007 names it as `app/(app)/index.tsx`. |
| `apps/client/app/app/index.tsx` | Same file as the line above: `plan-drift.sh` reads the parentheses of `(app)` as a regex group, so it only matches this spelling. |
| `apps/client/e2e/changes.spec.ts` | Selector that named the default row "main" now reads "default worktree". |
| `apps/client/e2e/drawer.spec.ts` | Selector that named the default row "main" now reads "default worktree". |
| `apps/client/e2e/navigation.spec.ts` | Selector that named the default row "main" now reads "default worktree". |
| `apps/client/e2e/pseudo.spec.ts` | Selector that named the default row "main" now reads "default worktree". |
| `apps/client/e2e/sidebar.spec.ts` | Selector that named the default row "main" now reads "default worktree". |
| `apps/client/e2e/worktree-session.spec.ts` | The failing-first e2e of T001 (worktree to session flow), placed beside the other worktree e2e files. |
| `apps/client/jest.config.js` | `setupFilesAfterEnv` resets the sidebar stores before every component test (review A F3). |
| `apps/client/src/auth/SessionProvider.tsx` | A lost session calls `resetSidebarState` (review A F2). |
| `apps/client/src/components/LocationRow.tsx` | The sidebar worktree row shows the default label and keeps its collapse state in the store. |
| `apps/client/src/components/OverviewCard.tsx` | T005 named `Overview.tsx`; the Overview card that shows the worktree name is this component. |
| `apps/client/src/features/changes/ChangesView.tsx` | Changes title names the default worktree by the label (review A F1). |
| `apps/client/src/features/navigation/QuickSwitcher.tsx` | Switcher passes `locationTitle` as the worktree-name function (review B F2). |
| `apps/client/src/features/navigation/matches.ts` | Switcher entries and the breadcrumb take a worktree-name function (review B F2). |
| `apps/client/src/features/session/NewSessionDialog.tsx` | Picker shows the label and its filter matches label and name. |
| `apps/client/src/features/session/SessionContent.tsx` | Session breadcrumb names the default worktree by the label (review A F1). |
| `apps/client/src/features/setup/ProjectSetupDialog.tsx` | Per-location setup rows name the default worktree by the label (review A round 2 F1). |
| `apps/client/src/features/setup/SetupTag.tsx` | Setup-failure notification names the default worktree by the label (review A F1). |
| `apps/client/src/features/shell/signOut.ts` | Sign-out calls `resetSidebarState`. |
| `apps/client/src/features/sidebar/Sidebar.tsx` | Sidebar reads its opened/closed state and the Changes button label from the stores and the label function. |
| `apps/client/src/features/sidebar/sidebarState.ts` | New: the module stores of data-model.md and `resetSidebarState`. |
| `apps/client/src/features/sidebar/tree.ts` | `rowNames`/`visibleRows` take the default label and match it as well as the worktree name (D8). |
| `apps/client/src/features/sidebar/worktreeLabel.ts` | New: `locationTitle`, the one function naming a worktree (FR-001). |
| `apps/client/tests/auth/AuthGate.test.tsx` | Test: a lost session resets the sidebar stores. |
| `apps/client/tests/i18n/screens.test.tsx` | Test: expectations updated to the default label. |
| `apps/client/tests/navigation/home.test.tsx` | Test: breadcrumb, Changes title and switcher query use the label. |
| `apps/client/tests/navigation/matches.test.ts` | Test: worktree-name function given to switcher entries. |
| `apps/client/tests/overview/Overview.test.tsx` | Test: Overview card shows the label. |
| `apps/client/tests/session/NewSessionDialog.test.tsx` | Test: picker shows and filters by the label. |
| `apps/client/tests/setup/setupTag.test.tsx` | Test: notification and Setup dialog rows name the default worktree by the label. |
| `apps/client/tests/sidebar/Sidebar.test.tsx` | Test: Changes label and store-backed state. |
| `apps/client/tests/sidebar/components.test.tsx` | Test: row components with the label. |
| `apps/client/tests/sidebar/sidebarState.test.ts` | Test: T002 Jest for the sidebar stores. |
| `apps/client/tests/sidebar/tree.test.ts` | Test: filter finds the label and the name. |
| `apps/client/tests/sidebar/worktreeLabel.test.ts` | Test: `locationTitle`. |
| `apps/client/tests/support/resetSidebarState.js` | New Jest setup file resetting the stores before each test (review A F3). |

`data-model.md` and `contracts/*` are spec files cited by task text, not diff targets. `apps/client/src/features/overview/Overview.tsx` is untouched.
