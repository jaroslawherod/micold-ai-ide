# Plan drift, M1

Paths are relative to `apps/client/` unless they start with `specs/` or `docs/`.

| Path | Reason |
|---|---|
| `src/components/OverviewCard.tsx` | T005 named `src/features/overview/Overview.tsx`; the Overview card that shows the worktree name is this component, so the label lives here. `Overview.tsx` is untouched. |
| `src/features/sidebar/worktreeLabel.ts` | New: `locationTitle`, the one function every place uses to name a worktree (FR-001). |
| `src/features/sidebar/sidebarState.ts` | New: the module stores of data-model.md (opened/closed/revealed, picked worktree, seen sessions) and `resetSidebarState`. |
| `src/features/sidebar/tree.ts` | `rowNames`/`visibleRows` take the default label and match it as well as the worktree's own name (D8 revised: the filter finds both). |
| `src/features/navigation/matches.ts`, `src/features/navigation/QuickSwitcher.tsx` | Switcher entries and the breadcrumb take a worktree-name function; the switcher passes `locationTitle`, so the default row reads and filters as "default worktree" (orchestrator decision, review B F2). |
| `src/features/session/SessionContent.tsx`, `src/features/changes/ChangesView.tsx`, `src/features/setup/SetupTag.tsx` | Session breadcrumb, Changes title and the setup-failure notification name the default worktree by the label (review A F1; all places of D1). |
| `src/features/session/NewSessionDialog.tsx` | Picker shows the label and its filter matches label and name. |
| `src/features/shell/signOut.ts`, `src/auth/SessionProvider.tsx` | Sign-out and a lost session both call `resetSidebarState` (review A F2). |
| `app/(app)/index.tsx` | Passes the picked worktree and `listed` set through the stores (T007-T009). |
| `tests/support/resetSidebarState.js`, `jest.config.js` | `setupFilesAfterEnv` resets the stores before every component test (review A F3). |
| `e2e/{changes,drawer,navigation,pseudo,sidebar}.spec.ts` | Selectors that named the default row "main" now read "default worktree". |
| `docs/user-guide/web-client.md` | T009 user-guide note. |

`data-model.md` and `contracts/*` are spec files cited by task text, not diff targets; `src/features/sidebar/tree.ts` is now touched after all, `src/features/overview/Overview.tsx` is not.
