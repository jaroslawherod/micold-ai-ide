# Plan drift, M5f1

- The review read is polled every 2 s while the entry is `sending` (`useReview`, `SENDING_POLL_MS`): the web relay has no review push, and without it the bar stayed on "Sending…" (review A r1).
- A Refresh keeps the open file's diff on screen until the re-read answers (`useChanges` `read(..., keep)`), and the one open comment editor lives in `ChangesView` per file, so a re-read never throws typed text away (review A r1–r3). An editor whose line a re-read moved or removed is shown under "Comments on lines not in this diff" and saves on the line as it read when it opened.
- A comment is shown under its line only while the line still reads as its quote (CRLF-insensitive, as the daemon's `anchor::bare`); otherwise it is listed off the diff (review A r1, r2). This is display only: the client still judges nothing outdated for the send.
- "Mark reviewed again" for a mark the file changed since is shown beside **Unmark reviewed** (plan: one toggle).
- The progress count uses the list's `total` and counts current marks past the listed files, up to it.
- The draft count with none uses its own string (`review.send.noDrafts`): the catalog test allows only the CLDR plural categories, not `=0`.

## Unplanned paths

- `apps/client/src/features/changes/useChanges.ts`: `keep` on a Refresh's diff re-read.
- `apps/client/src/components/LineComments.tsx`: the comment button, editor, card and the `Editing` state type.
- `apps/client/src/features/review/ReviewBar.tsx`: the review bar and the mark toggle.
