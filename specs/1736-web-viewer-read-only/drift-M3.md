# Plan drift — M3 (T025–T031)

Paths `scripts/autopilot/plan-drift.sh specs/1736-web-viewer-read-only M3` reports, each with its reason.

## UNPLANNED (changed, named by no M3 task line)

The script's extension list has no `ts`/`tsx`/`json`, so it matches none of the client paths below
even where a task line names them. Each is listed with the task that names or needs it.

| Path | Reason |
|---|---|
| `apps/client/tests/sidebar/readOnly.test.tsx` | T025 |
| `apps/client/e2e/stack/viewer.spec.ts` | T026 |
| `apps/client/src/features/sidebar/Sidebar.tsx` | T027 |
| `apps/client/src/features/shell/AppShell.tsx`, `useShellDrawer.tsx` | T028 |
| `apps/client/app/(app)/index.tsx` | T028 extension: the home page's own floating New session FAB (`fab("floating")`, narrow layout) is a New session entry point (FR-004) no task line named; gated with `WhenMayChange` |
| `apps/client/src/features/overview/Overview.tsx` | T028 extension: the Overview's empty state offers **New session** and **Add project** buttons (FR-004), no task line named them |
| `apps/client/src/features/runs/RunsView.tsx` | T028 extension: the Runs screen's empty state **New session** button (`runs-new-session`) opens `NewSessionDialog` (FR-004) |
| `apps/client/src/features/changes/ChangesView.tsx` | T029 |
| `apps/client/src/features/settings/SettingsPage.tsx` | T030 |
| `apps/client/app/(app)/settings.tsx` | T028 extension (review F1): the Settings route registers its own Alt+N and mounts `NewSessionHost` outside the shell; gated with `useMayChange` |
| `apps/client/src/api/useMayChange.ts` | T028 extension (review F2-F4): `useChangingState` (a dialog's state reads idle and resets when the role drops) and `useCallerRole` (Settings shows the notice for a viewer only) |
| `apps/client/src/components/ReadOnlyNotice.tsx`, `apps/client/src/i18n/en.json`, `pl.json` | T030: the `settings` reason and its `readOnly.settings` string |

`apps/client/src/components/LocationRow.tsx` and `NewSessionFab.tsx` (named by T027, T028) are not
touched: their setup tag, new-session action and FAB are removed by the callers (`Sidebar`,
`useShellDrawer`, `Overview`), which stop passing the props or mounting the component, so the
components keep one behaviour for every caller.

## MISSING (planned, not touched)

| Path | Reason |
|---|---|
| `apps/client/src/components/LocationRow.tsx` | T027: no code change needed, `Sidebar` passes no `onOpenSetup` or `onNewSession` for a viewer, so `LocationRow` mounts no `SetupTag` and no new-session action |
| `apps/client/src/components/NewSessionFab.tsx` | T028: no code change needed, `useShellDrawer` and the home page wrap it in `WhenMayChange` |

## Full paths the script reports (close unit)

The tables above name these by basename or in a group; the script matches the full path.

- `apps/client/app/(app)/index.tsx`: T028 extension (home page FAB), see above.
- `apps/client/app/(app)/settings.tsx`: T028 extension (review F1), see above.
- `apps/client/src/features/shell/useShellDrawer.tsx`: T028.
- `apps/client/src/i18n/pl.json`: T030 (the `readOnly.settings` string).
