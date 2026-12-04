# Plan drift, M5f3

- `ListState` ready and failed carry `pr`, the source the list is of, so a drawer Open waits for its source's list and is dropped when that list failed (review A r1).
- A pending Open (`wanted`) is dropped on a manual source switch, a file pick, a drawer close or a location change; the "no longer changed" note and the card mark go with them.
- A range comment is rebuilt from the hunk as it reads at Save (`savedAt` in `DiffView.tsx`), so lines a Refresh changed are quoted as they now read.
- `STATUS` (comment status words) is exported from `LineComments.tsx` and shared with the drawer.

## Unplanned paths

- Paths below are planned: T144–T146 name them; `plan-drift.sh` does not match `ts`/`tsx`, so they are recorded here.
- `apps/client/src/features/changes/useChanges.ts` (T145): `pr` on the list state.
- `apps/client/src/components/DiffView.tsx` (T144): range comments in the hunk.
- `apps/client/src/components/LineComments.tsx` (T144): range type, `extendTo`, shared status words.
- `apps/client/src/features/changes/ChangesView.tsx`, `apps/client/src/features/review/useReview.ts`, `apps/client/src/features/review/ReviewDrawer.tsx` (T144, T145).
- `apps/client/tests/changes/ReviewDrawer.test.tsx` (T145), `apps/client/tests/changes/LineComments.test.tsx` and `apps/client/tests/review/useReview.test.tsx` (T144), `apps/client/e2e/changes.spec.ts` (T146).
