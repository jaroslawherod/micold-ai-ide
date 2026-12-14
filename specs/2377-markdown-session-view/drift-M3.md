# Plan drift, M3

- T039 puts the memo `Block` in `Markdown.tsx`, not `blocks.tsx`: it calls `blocks.renderBlock` across
  the module boundary so `reuse.test.tsx` can spy on it.
- T042 is two files, `perf.test.tsx` and `perfLarge.test.tsx`, sharing `tests/support/updateCost.tsx`:
  each case needs its own jest process to fit a 768 MB heap. Both measure updates, not first mount (D13).
- T043's deferred-highlight fallback was tried and reverted (D13); `CodeBlock.tsx` is unchanged from M2.
- `apps/client/src/components/useCopyOutcome.ts` and `CodeBlock.test.tsx`: review A M2's carry-in, a
  pending copy dropped when the text changes during the press.
- `apps/client/tests/support/renderWithApi.tsx`: one theme per call, as in the app, so rerenders do not
  re-render every theme consumer.
- T039's memo `Block` takes `token`, `index` and `refs` (the message's `refsKey`), not `token` and
  `refsKey`; the comparator also compares `index`, since blocks are keyed by index.
- `Markdown` gains a `final` prop (review A M3 F1; contract updated): `TranscriptView` sets it for
  messages not written by the agent and `PermissionCard` for a plan, so their last line is not trimmed
  as a streaming tail. `TranscriptView.tsx` and `PermissionCard.tsx` change for it.
