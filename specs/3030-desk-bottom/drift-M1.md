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
| `apps/client/tests/features/sessions/sessionHeader.test.tsx` | T007's `SessionContent.tsx`: the session header in very little height (review round 1, UI-F1). |
| `apps/client/tests/features/coordination/desk/deskNarrow.test.tsx` | T010's `Desk.tsx`: no row of workers in very little height (review round 2, UI-F1). |
| `apps/client/e2e/coordinator-workers.spec.ts` | They wait with `menuHasFocus` for the menu's own focus after its fade (CI round 1). |
| `apps/client/e2e/default-models.spec.ts` | They wait with `menuHasFocus` for the menu's own focus after its fade (CI round 1). |
| `apps/client/src/ui/AppChip.tsx`, `apps/client/tests/ui/AppChip.test.tsx` | T001, T002: main brought the kit's one chip with #3048; it took over what `ActionChip` had. |
| `apps/client/src/ui/AppMenu.tsx` | T002: one comment, that a menu item's choices have the check too (merge of #3043). |
| `.github/workflows/ci.yml` | The web client's e2e jobs get 30 minutes: WebKit's suite reached the limit of 20. |
| `scripts/local-stack/local-stack-session-probe.sh` | It flipped the setting that #2999 removed on main; it flips `worktree_guard` now. |
| `apps/client/src/features/sessions/transcript/QueueCard.tsx`, `apps/client/src/features/sessions/transcript/TurnStrip.tsx` | D17: main brought the waiting messages and the running turn with #3001, in the same view; they share its height and stand above the box, Stop in its row. |
| `apps/client/tests/support/turnQueue.tsx` | D17: #3001's test support; `coordinator` is the coordinator's name now. |
| `apps/client/tests/support/composer.ts` | T003: `composerMenu.ts` under the name #3048 gave its file. |

Named by a task and not touched:

| Path | Reason |
|---|---|
| `apps/client/src/features/platform/shell/useShellDrawer.tsx` | T010: `railFoot` and `waits` are fields of `ShellDrawer`, which `AppShell.tsx` declares, and only the desk's `CoordinatorList.tsx` sets them; All sessions, which this hook serves, has neither. |
| `apps/client/tests/features/coordination/coordinatorFlows.test.tsx` | T004: it opens the dialogs and never uses the pickers, so the new chip anchor changes nothing in it. The pickers' names, picks and disabled state are in `coordinatorChoices.test.tsx`. |
| `apps/client/tests/features/sessions/transcript/commandPalette.test.tsx` | T003: it types "/" and works on the list by its test ids, which stayed. Opening from "+" and the place above the box are in `composerLayout.test.tsx`, the row in view in E12 and E14. |
| `apps/client/tests/features/sessions/transcript/largeEditor.test.tsx` | T003: `composer-expand` keeps its id and name in the wide row. Opening from "+" is in `composerLayout.test.tsx` and E2. |
| `apps/client/tests/features/sessions/transcript/readOnly.test.tsx` | T003: a read-only user has no message box, as before. |
| `apps/client/e2e/composer-enter.spec.ts` | T012: the keys and the hint kept their behaviour, ids and texts; it passes as it is. |
| `apps/client/e2e/composer-history.spec.ts` | T012: the same, for the message history. |
| `eslint-suppressions.json` | T006: the composer's entries went on main too, with #3048. |
| `apps/client/src/ui/ActionChip.tsx`, `apps/client/tests/ui/ActionChip.test.tsx` | T001, T002: made and then dropped for `AppChip` in the merge of #3048 (ledger D16). |
| `apps/client/tests/support/composerMenu.ts` | T003: now `composer.ts`. |
| `apps/client/e2e/new-session-picker.spec.ts` | T012: it reads the model from `model-chip` in `composer-actions`, both kept; it passes as it is. |

Named by a task, with its short path:

| Path | Task |
|---|---|
| `apps/client/src/ui/index.ts` | T002 |
| `apps/client/src/ui/OverflowMenu.tsx` | T002 |
| `apps/client/src/ui/Tooltip.tsx` | T002 |
| `apps/client/src/ui/IconAction.tsx` | T002 |
| `apps/client/tests/features/coordination/coordinatorChoices.test.tsx` | T004 |
| `apps/client/tests/ui/OverflowMenu.test.tsx` | T001 |
| `apps/client/tests/ui/IconAction.test.tsx` | T001 |
| `apps/client/e2e/desk-bottom.spec.ts` | T011 |
| `apps/client/tests/features/sessions/transcript/TranscriptView.test.tsx` | T003 |
| `apps/client/tests/features/sessions/transcript/attachments.test.tsx` | T003 |
| `apps/client/tests/features/sessions/transcript/composerLayout.test.tsx` | T003 |
| `apps/client/tests/features/sessions/transcript/modeChip.test.tsx` | T003 |
| `apps/client/tests/features/sessions/transcript/modelChip.test.tsx` | T003 |
| `apps/client/tests/features/sessions/transcript/modelChipResolved.test.tsx` | T003 |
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
