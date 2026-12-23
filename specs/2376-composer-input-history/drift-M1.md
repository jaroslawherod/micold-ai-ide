# Plan drift of M1

`scripts/autopilot/plan-drift.sh` does not read `.ts` and `.tsx` paths, so it lists every client file as
unplanned. Each is named by a task of M1:

| File | Task |
|---|---|
| `apps/client/tests/transcript/inputHistory.test.ts` | T001 |
| `apps/client/src/features/transcript/inputHistory.ts` | T002 |
| `apps/client/tests/platform/caretLines.test.ts` | T003 |
| `packages/protocol/tests/mock.test.ts` | T004 |
| `packages/protocol/src/mock/index.ts` | T005 |
| `apps/client/e2e/composer-history.spec.ts` | T006 |
| `apps/client/src/platform/caretLines.ts` | T007 |
| `apps/client/tests/transcript/composerHistory.test.tsx` | T008 to T010 |
| `apps/client/src/features/transcript/useInputHistory.ts` | T011, T014, T015 |
| `apps/client/src/features/transcript/Composer.tsx` | T012, T014, T015 |
| `apps/client/src/features/transcript/TranscriptView.tsx` | T013 |
| `apps/client/tests/navigation/shortcuts.test.ts`, `apps/client/e2e/shortcuts.spec.ts` | T016 |
| `apps/client/src/features/navigation/shortcuts.ts` | T017 |

Not in a task: `.specify/feature.json`, the Spec Kit pointer to the current feature directory.

Listed as missing, but only cited by the tasks as sources: `data-model.md`, `quickstart.md`, `research.md`
of this directory.
