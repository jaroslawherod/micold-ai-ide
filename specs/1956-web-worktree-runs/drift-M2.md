# Plan drift — M2

`plan-drift.sh` does not match `.ts`/`.tsx` paths, so it lists every file of the diff as `UNPLANNED`
(as in M1). The paths T016–T025 name are the planned ones. The rest of the diff, and why:

| Path | Reason |
|---|---|
| `apps/client/src/features/shell/useShellDrawer.tsx` | The sidebar is mounted only through the drawer builder; T023's `openRuns` reaches `Sidebar` through it (`onOpenRuns` in `ShellDrawerInput`). |
| `apps/client/tests/shell/useShellDrawer.test.tsx` | Its input fixture gains the now-required `onOpenRuns`. |
| `apps/client/tests/app/runs.test.tsx` | Plan *Constitution Check* I: the `index.tsx` wiring (T023) gets an `app` test: the card's count opens the Runs screen. |
| `apps/client/src/i18n/en.json`, `pl.json` | `runs.badge.count`: the badge's visible number goes through the catalog, so the pseudo-locale screen test (`tests/i18n/screens.test.tsx`) finds no untransformed text. |
