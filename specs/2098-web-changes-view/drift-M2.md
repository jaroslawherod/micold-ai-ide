# Plan drift, M2

`plan-drift.sh` reports every `.ts`/`.tsx` path below as UNPLANNED: the script does not parse those paths where tasks.md names them (T020–T031), so they are planned edits, not drift.

| Path | Reason |
|---|---|
| `apps/client/app/(app)/index.tsx` | Switches the content pane to the Changes view (T026); clears it when `history.open` changes (review A3). Named in T026. |
| `apps/client/e2e/stack/changes.spec.ts` | Stack e2e (T031). |
| `apps/client/src/components/ChangedFileList.tsx` | T023. |
| `apps/client/src/components/DiffView.tsx` | T029. |
| `apps/client/src/components/LocationRow.tsx` | The "Changes" action (T026). |
| `apps/client/src/features/changes/ChangesView.tsx` | T024, T030. |
| `apps/client/src/features/changes/useChanges.ts` | T024, T030. |
| `apps/client/src/features/sidebar/Sidebar.tsx` | Passes `onOpenChanges` from the row to the page (T026). |
| `apps/client/tests/changes/ChangedFileList.test.tsx` | T020. |
| `apps/client/tests/changes/ChangesView.test.tsx` | T021, T025, T028 (one file; tasks.md names it since review B2). |
| `apps/client/tests/changes/DiffView.test.tsx` | T027. |
| `apps/client/tests/navigation/home.test.tsx` | Review A3: the switcher replaces the Changes view. |
