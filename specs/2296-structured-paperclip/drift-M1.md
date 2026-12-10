# Plan drift — M1 (PR merge f0a80ed27)

Recorded at close. Every path below was changed by M1 but is not named in the plan's file list. Reason: tests, the shared protocol mock and files split out of planned components are implementation detail of the planned tasks; each serves a task of M1 in tasks.md and adds no unplanned behaviour.

```
UNPLANNED apps/client/e2e/helpers.ts
UNPLANNED apps/client/e2e/pseudo.spec.ts
UNPLANNED apps/client/e2e/rtl.spec.ts
UNPLANNED apps/client/e2e/screenshots.spec.ts
UNPLANNED apps/client/e2e/terminal.spec.ts
UNPLANNED apps/client/e2e/transcript-state.spec.ts
UNPLANNED apps/client/src/components/AvatarMark.tsx
UNPLANNED apps/client/src/components/MicoldMark.tsx
UNPLANNED apps/client/src/components/ToolCard.tsx
UNPLANNED apps/client/src/features/transcript/TranscriptView.tsx
UNPLANNED apps/client/src/features/transcript/groups.ts
UNPLANNED apps/client/src/features/transcript/toolCards.ts
UNPLANNED apps/client/tests/components/AvatarMark.test.tsx
UNPLANNED apps/client/tests/components/ToolCard.test.tsx
UNPLANNED apps/client/tests/components/noColourLiterals.test.ts
UNPLANNED apps/client/tests/i18n/catalog.test.ts
UNPLANNED apps/client/tests/transcript/TranscriptView.test.tsx
UNPLANNED apps/client/tests/transcript/groups.test.ts
UNPLANNED apps/client/tests/transcript/largeTranscript.test.tsx
UNPLANNED apps/client/tests/transcript/spawnTree.test.tsx
UNPLANNED apps/client/tests/transcript/toolCards.test.ts
UNPLANNED packages/protocol/src/mock/index.ts
UNPLANNED packages/protocol/tests/mock.test.ts
```
