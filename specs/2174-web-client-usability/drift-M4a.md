# Plan drift, M4a

| Path | Reason |
|---|---|
| `apps/client/src/components/LocationRow.tsx` | FR-024 asks for a Changes badge on a worktree *with changes*. The snapshot carries no changed-file count, and reading every worktree's change list would cost a request per row, so the Changes icon button shows on every reachable worktree row, as the "Changes" line it replaces did (D18). The file now holds the tree's row contents (`WorktreeRowContent`, `SessionRowContent`) and their labels; `LocationRow`, `sameRow` and the "No sessions" line are gone (an empty worktree is a row with nothing to open). |
| `apps/client/src/components/TreeView.tsx` | A row's buttons are out of the tab order (SC-003's one stop). UNPLANNED keys reach them: Shift+F10 or the context-menu key moves to the row's first button, Escape back to the row. |
| `apps/client/src/components/IconAction.tsx`, `OverflowMenu.tsx` | UNPLANNED: `tabbable` (false puts the button out of the tab order) for the tree rows' buttons. |
| `apps/client/src/features/sidebar/Sidebar.tsx` | Review status is read per project by a `ReviewReader` that renders nothing, since the rows are flat. A closed or filtered-out worktree keeps a hidden `SetupTag`, so a setup failure still notifies (#2061 M6a2b). Project row: Setup and Forget items read "Setup" and "Forget"; the menu button names the project ("More actions for {name}"). The filter box is `SidebarFilter`, rendered by the home screen in the drawer header (`app/(app)/index.tsx`). |
| `apps/client/src/features/navigation/matches.ts` | Alt+Up/Down and the quick switcher follow the tree's order (`worktreesInOrder`): a worktree's sessions, then those of the worktrees made from it, whether or not the rows are open. |
| `apps/client/src/features/attention/attention.ts` | Folded M1a's follow-up: `attentionSessions` deleted, its tests use `needsYou`. |
| `apps/client/e2e/*.spec.ts`, `e2e/stack/*.spec.ts`, jest suites | Follow the tree: Setup and Forget through the project's ⋮ menu (`tests/support/sidebar.ts` `projectAction`), rows below a closed worktree opened first (`expandTree`), the tree's one tab stop is the first daemon row. |
| `apps/client/e2e/screenshots/` | Refreshed. |
| Settings route drawer (M3b follow-up) | Not folded: the Settings page still has no drawer; it needs the home screen's navigation and the filter state lifted out of `index.tsx`. Left to M4b. |
| T097-T100 | Tests were written alongside the code, not run red first against origin/main (cycle-log C6). |
