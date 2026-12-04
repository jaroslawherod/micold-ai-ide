# Plan drift, M5f2

- The source switch follows the location's review row as last read: a Refresh, or a status re-read that fails, keeps the pull request shown (review A r1). The switch falls back to the working tree once a read shows the row with no pull request, or with another number.
- The header's PR and CI badge re-read counter (`generation`) moved from `useChanges` to `ChangesView`, which now reads the review status once for both the header and the switch.
- A new comment's editor keeps the pull request head of the diff it was opened on, so a Refresh that reads a later head leaves the comment anchored where its line and quote came from (review A r1, r2). The editor is held per location, file and source.
- `github_disabled` on a pull request read is worded "pull request status is turned off" (`changes.reason.prOff`): the shared `refusal.githubDisabled` speaks of GitHub issues.
- `review.comment.noHead`: a pull request `add` with no head from the diff is not sent and says why (review A r1).
- `ReviewBar.tsx`'s `workingTreeComments` and `workingTreeMarks` became `commentsOf` and `marksOf` with the source.

## Unplanned paths

- Paths below are planned: T139–T142 name them in full. `plan-drift.sh` only matches the extensions it lists (no `ts`/`tsx`), so it cannot see them as planned and they are recorded here.
- `apps/client/src/features/changes/useChanges.ts` (T139): the pull request as a source.
- `apps/client/tests/changes/PrSource.test.tsx` (T139, T140): the source and the switch.
- `apps/client/src/features/changes/ChangesView.tsx` (T140, T141): the switch, the pull request header, the editor's head.
- `apps/client/src/features/review/useReview.ts` (T141): writes with `pr`.
- `apps/client/src/features/review/ReviewBar.tsx` (T141): the bar and toggle per source.
- `apps/client/tests/changes/PrReview.test.tsx` (T141): the review tools on a pull request.
- `apps/client/e2e/changes.spec.ts` (T142): the mock e2e.
- `apps/client/tests/review/useReview.test.tsx`: not named by a task; the hook's pull request cases (review A r2, r3) sit beside its M5f1 tests.
