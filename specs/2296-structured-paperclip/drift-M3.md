# Plan drift — M3 (PR merge 9dd7c8a)

Recorded at close. Every path below was changed by M3 but is not named in the plan's file list. Reason: tests, the shared protocol mock and files split out of planned components are implementation detail of the planned tasks; each serves a task of M3 in tasks.md and adds no unplanned behaviour.

```
UNPLANNED .github/workflows/ci.yml
UNPLANNED apps/client/e2e/composer-enter.spec.ts
UNPLANNED apps/client/e2e/composer.spec.ts
UNPLANNED apps/client/e2e/helpers.ts
UNPLANNED apps/client/e2e/phone.spec.ts
UNPLANNED apps/client/e2e/pseudo.spec.ts
UNPLANNED apps/client/e2e/stack/structured.spec.ts
UNPLANNED apps/client/e2e/transcript-state.spec.ts
UNPLANNED apps/client/src/components/SplitSendButton.tsx
UNPLANNED apps/client/src/features/transcript/Composer.tsx
UNPLANNED apps/client/tests/components/SplitSendButton.test.tsx
UNPLANNED apps/client/tests/support/composerMenu.ts
UNPLANNED apps/client/tests/transcript/TranscriptView.test.tsx
UNPLANNED apps/client/tests/transcript/composerLayout.test.tsx
UNPLANNED apps/client/tests/transcript/modeChip.test.tsx
UNPLANNED packages/protocol/src/mock/index.ts
```
