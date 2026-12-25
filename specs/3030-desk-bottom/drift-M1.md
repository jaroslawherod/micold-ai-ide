# Plan drift, M1

tasks.md writes paths under `apps/client/` with short names (`tests/`, `src/ui/`, `e2e/`, `transcript/`, `desk/`, `shell/`), which the
check does not expand. `quickstart.md` in *Verify* is this feature's own, not one at the root.

Files that no task names:

| Path | Reason |
|---|---|
| `.specify/feature.json` | spec-kit's pointer to the feature directory, written by its skills. |
| `apps/client/src/platform/reveal.ts` | T006: scrolling a row into view, moved out of `PickerRow.tsx` so that the notes and the commands use the same; it now rounds to whole pixels. |
| `apps/client/src/features/sessions/PickerRow.tsx` | It imports what was moved. |
| `apps/client/tests/features/sessions/NewSessionPicker.test.tsx` | The import of what was moved. |
| `apps/client/src/features/sessions/transcript/SplitSendButton.tsx` | T006: no margin of its own, so that the row is as high as its chips. |

Named by a task, with its short path:

| Path | Task |
|---|---|
| `apps/client/src/ui/ActionChip.tsx` | T002 |
| `apps/client/src/ui/index.ts` | T002 |
| `apps/client/src/ui/OverflowMenu.tsx` | T002 |
| `apps/client/src/ui/Tooltip.tsx` | T002 |
| `apps/client/src/ui/IconAction.tsx` | T002 |
| `apps/client/tests/ui/ActionChip.test.tsx` | T001 |
| `apps/client/tests/ui/OverflowMenu.test.tsx` | T001 |
| `apps/client/tests/ui/IconAction.test.tsx` | T001 |
| `apps/client/e2e/desk-bottom.spec.ts` | T011 |
| `apps/client/tests/features/sessions/transcript/TranscriptView.test.tsx` | T003 |
| `apps/client/tests/features/sessions/transcript/attachments.test.tsx` | T003 |
| `apps/client/tests/features/sessions/transcript/composerLayout.test.tsx` | T003 |
| `apps/client/tests/features/sessions/transcript/modeChip.test.tsx` | T003 |
| `apps/client/tests/features/sessions/transcript/modelChip.test.tsx` | T003 |
| `apps/client/tests/features/sessions/transcript/modelChipResolved.test.tsx` | T003 |
| `apps/client/tests/support/composerMenu.ts` | T003 |
| `apps/client/src/features/sessions/transcript/SessionChoiceChips.tsx` | T005 |
| `apps/client/src/features/sessions/transcript/ChoiceChip.tsx` | T005 |
| `apps/client/src/features/sessions/transcript/Composer.tsx` | T006 |
| `apps/client/src/features/sessions/transcript/CommandPalette.tsx` | T006 |
| `apps/client/src/theme/layout.ts` | T006, T007, T009 |
| `apps/client/src/features/sessions/transcript/TranscriptView.tsx` | T007 |
| `apps/client/src/features/sessions/SessionContent.tsx` | T007 |
| `apps/client/tests/features/coordination/desk/deskStatus.test.tsx` | T008 |
| `apps/client/tests/features/coordination/desk/coordinatorList.test.tsx` | T008 |
| `apps/client/tests/features/platform/shell/NavigationRail.test.tsx` | T008 |
| `apps/client/tests/features/platform/shell/TopAppBar.test.tsx` | T008 |
| `apps/client/src/features/platform/navigation/PlanUsageStatus.tsx` | T009 |
| `apps/client/src/features/coordination/desk/DeskStatus.tsx` | T009 |
| `apps/client/src/features/coordination/desk/CoordinatorList.tsx` | T010 |
| `apps/client/src/features/coordination/desk/Desk.tsx` | T010 |
| `apps/client/src/features/platform/shell/AppShell.tsx` | T010 |
| `apps/client/src/features/platform/shell/NavigationRail.tsx` | T010 |
| `apps/client/src/features/platform/shell/TopAppBar.tsx` | T010 |
| `apps/client/e2e/composer.spec.ts` | T012 |
| `apps/client/e2e/desk.spec.ts` | T012 |
| `apps/client/e2e/geometry.spec.ts` | T012 |
| `apps/client/e2e/helpers.ts` | T012 |
| `apps/client/e2e/phone.spec.ts` | T012 |
| `apps/client/e2e/pseudo.spec.ts` | T012 |
| `apps/client/e2e/rtl.spec.ts` | T012 |
| `apps/client/e2e/visual/screens.ts` | T012 |
| `scripts/e2e/e2e-desk-browser.mjs` | T012 |
