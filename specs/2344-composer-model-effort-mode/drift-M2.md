# Plan drift, M2

`plan-drift.sh` does not match `.ts`/`.tsx`, so TypeScript files the M2 tasks name show as `UNPLANNED`.

| Path | Task(s) | Reason |
|---|---|---|
| apps/client/e2e/composer.spec.ts | T023 | named; `.ts` not matched by the script |
| apps/client/e2e/helpers.ts | T023 | named; `.ts` not matched |
| apps/client/e2e/phone.spec.ts | T023 | named; `.ts` not matched |
| apps/client/e2e/stack/structured.spec.ts | T023 | named; `.ts` not matched |
| apps/client/src/features/transcript/Composer.tsx | T024 | named; `.tsx` not matched |
| apps/client/tests/support/composerMenu.ts | T022 | named; `.ts` not matched |
| apps/client/tests/transcript/composerLayout.test.tsx | T022 | named; `.tsx` not matched |
| apps/client/tests/transcript/modeChip.test.tsx | T022 | named; `.tsx` not matched |
| apps/client/tests/transcript/TranscriptView.test.tsx | T022 | named; `.tsx` not matched |
| apps/client/e2e/pseudo.spec.ts | follow-through | named by no M2 task: its `pickFromComposerMenu(page, "effort")` step goes with the menu entry |
| apps/client/tests/transcript/modelChip.test.tsx | follow-through | named by no M2 task: its `revealChips()` call goes with the helper (T022) |
