# Plan drift, M2

`scripts/autopilot/plan-drift.sh specs/2377-markdown-session-view M2` reports `UNPLANNED` paths (13 before this file, 10 with it).
Most are the false positive of M1 (the script's path pattern does not match `.ts`, `.tsx` or `.js`).

- Named by a task of T026-T034: `tests/markdown/highlight.test.ts` T026,
  `tests/markdown/CodeBlock.test.tsx` and `tests/components/noColourLiterals.test.ts` T027,
  `e2e/markdown.spec.ts` T028, `highlight.ts` and `lex.ts` T030, `CodeBlock.tsx` and `blocks.tsx`
  T032, `tests/markdown/Markdown.test.tsx` T010's per-instance copy case, moved to M2 (T027).
- `pnpm-lock.yaml`: written by `pnpm install` in T029.
- `apps/client/metro.config.js`: needed for T034's 75 KB budget. `lowlight`'s only export re-exports
  every highlight.js grammar (+327 KB gzip); the file resolves `lowlight` to its `lib/index.js`
  (ledger D12, `tdd/cycle-log.md` *Bundle growth (T034)*).
- `apps/client/src/components/useCopyOutcome.ts` and `CopyField.tsx`: review A M2 found `CodeBlock`
  copying `CopyField`'s copy-outcome logic (CLAUDE.md, *Search for an existing helper*); the shared
  part moved to `useCopyOutcome`, used by both.
