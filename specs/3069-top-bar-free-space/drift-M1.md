# Plan drift, M1

tasks.md writes paths under `apps/client/` with short names (`tests/`, `src/ui/`, `e2e/`, `desk/`, `overview/`), some in
braces; the check expands neither.

Files that no task names:

| Path | Reason |
|---|---|
| `.specify/feature.json` | spec-kit's pointer to the feature directory, written by its skills. |
| `apps/client/e2e/default-models.spec.ts` | T017: an existing browser spec moved to the bar (plan.md, *Tests that change*). |
| `apps/client/e2e/desk.spec.ts` | T017: an existing browser spec moved to the bar (plan.md, *Tests that change*). |
| `apps/client/e2e/dialogs.spec.ts` | T017: an existing browser spec moved to the bar (plan.md, *Tests that change*). |
| `apps/client/e2e/drawer.spec.ts` | T017: an existing browser spec moved to the bar (plan.md, *Tests that change*). |
| `apps/client/e2e/helpers.ts` | T017: an existing browser spec moved to the bar (plan.md, *Tests that change*). |
| `apps/client/e2e/issue-confirmation.spec.ts` | T017: an existing browser spec moved to the bar (plan.md, *Tests that change*). |
| `apps/client/e2e/md3.spec.ts` | T017: an existing browser spec moved to the bar (plan.md, *Tests that change*). |
| `apps/client/e2e/new-session-picker.spec.ts` | T017: an existing browser spec moved to the bar (plan.md, *Tests that change*). |
| `apps/client/e2e/new-session-row.spec.ts` | T017: an existing browser spec moved to the bar (plan.md, *Tests that change*). |
| `apps/client/e2e/overview.spec.ts` | T017: an existing browser spec moved to the bar (plan.md, *Tests that change*). |
| `apps/client/e2e/phone.spec.ts` | T017: an existing browser spec moved to the bar (plan.md, *Tests that change*). |
| `apps/client/e2e/pseudo.spec.ts` | T017: an existing browser spec moved to the bar (plan.md, *Tests that change*). |
| `apps/client/e2e/screenshots.spec.ts` | T017: an existing browser spec moved to the bar (plan.md, *Tests that change*). |
| `apps/client/e2e/session-restart-refresh.spec.ts` | T017: an existing browser spec moved to the bar (plan.md, *Tests that change*). |
| `apps/client/e2e/settings-layout.spec.ts` | Review round 1, B1: it opened Settings by a button the bar has moved into the menu at that width. |
| `apps/client/e2e/sidebar.spec.ts` | T017: an existing browser spec moved to the bar (plan.md, *Tests that change*). |
| `apps/client/e2e/terminal.spec.ts` | T017: an existing browser spec moved to the bar (plan.md, *Tests that change*). |
| `apps/client/e2e/transcript-state.spec.ts` | T017: an existing browser spec moved to the bar (plan.md, *Tests that change*). |
| `apps/client/e2e/worktree-session.spec.ts` | T017: an existing browser spec moved to the bar (plan.md, *Tests that change*). |
| `apps/client/eslint-suppressions.json` | Pruned: the composed files lost their baseline violations (design rules, *Guards*). |
| `apps/client/src/features/platform/navigation/PlanUsageStatus.tsx` | T020: a reading carries each window, for the closed percentage and the panel. |
| `apps/client/src/features/platform/navigation/matches.ts` | T022: `filterEntries` dropped and `switcherEntries` renamed to `sessionEntries`. |
| `apps/client/src/features/platform/overview/Overview.tsx` | T013; review round 1, U4: the empty filter has an icon and a hint. |
| `apps/client/src/features/platform/shell/AppShell.tsx` | T003: renders `ContextBar`. |
| `apps/client/src/features/platform/shell/TopAppBar.tsx` | T003, T014. |
| `apps/client/src/features/platform/shell/useSessionActions.tsx` | T022: the switcher wiring goes. |
| `apps/client/src/features/sessions/TerminalPanes.tsx` | T011: side by side is an item of the bar's menu, with its dialog. |
| `apps/client/src/features/sessions/terminal/paste.tsx` | T011: Paste is an item of the bar's menu. |
| `apps/client/src/features/sessions/transcript/StatusPill.tsx` | T011: the run's state is the bar's state mark. |
| `apps/client/src/features/sessions/transcript/runStatus.ts` | T011: the run state's glyph and tone for the bar. |
| `apps/client/src/ui/StateIndicator.tsx` | T011: the session state as glyph and word, for the bar. |
| `apps/client/src/ui/StateMark.tsx` | T014: the glyph alone on a phone, the word in the accessible name. |
| `apps/client/src/ui/index.ts` | T005: exports `AppPopover`. |
| `apps/client/tests/app/index.test.tsx` | Follows its production file: a part that moved to the bar or to the details panel (plan.md, *Tests that change*). |
| `apps/client/tests/features/coordination/coordinatorChoices.test.tsx` | Follows its production file: a part that moved to the bar or to the details panel (plan.md, *Tests that change*). |
| `apps/client/tests/features/coordination/coordinatorFlows.test.tsx` | Follows its production file: a part that moved to the bar or to the details panel (plan.md, *Tests that change*). |
| `apps/client/tests/features/coordination/coordinatorModels.test.tsx` | Follows its production file: a part that moved to the bar or to the details panel (plan.md, *Tests that change*). |
| `apps/client/tests/features/coordination/desk/coordinatorList.test.tsx` | Follows its production file: a part that moved to the bar or to the details panel (plan.md, *Tests that change*). |
| `apps/client/tests/features/coordination/desk/workerList.test.tsx` | Follows its production file: a part that moved to the bar or to the details panel (plan.md, *Tests that change*). |
| `apps/client/tests/features/platform/navigation/home.test.tsx` | Follows its production file: a part that moved to the bar or to the details panel (plan.md, *Tests that change*). |
| `apps/client/tests/features/platform/navigation/matches.test.ts` | Follows its production file: a part that moved to the bar or to the details panel (plan.md, *Tests that change*). |
| `apps/client/tests/features/platform/navigation/switcher.test.tsx` | T021: deleted with the switcher. |
| `apps/client/tests/features/platform/overview/Overview.test.tsx` | Follows its production file: a part that moved to the bar or to the details panel (plan.md, *Tests that change*). |
| `apps/client/tests/features/platform/overview/triage.test.ts` | Follows its production file: a part that moved to the bar or to the details panel (plan.md, *Tests that change*). |
| `apps/client/tests/features/platform/shell/contextBar.test.tsx` | Review round 1: what the bar does with its measured widths (A1 to A4, A7). |
| `apps/client/tests/features/platform/sidebar/readOnly.test.tsx` | Follows its production file: a part that moved to the bar or to the details panel (plan.md, *Tests that change*). |
| `apps/client/tests/features/sessions/Switching.test.tsx` | Follows its production file: a part that moved to the bar or to the details panel (plan.md, *Tests that change*). |
| `apps/client/tests/features/sessions/dialogsEscape.test.tsx` | Follows its production file: a part that moved to the bar or to the details panel (plan.md, *Tests that change*). |
| `apps/client/tests/features/sessions/transcript/StatusPill.test.tsx` | Its component is gone (T011). |
| `apps/client/tests/features/sessions/transcript/readOnly.test.tsx` | Follows its production file: a part that moved to the bar or to the details panel (plan.md, *Tests that change*). |
| `apps/client/tests/support/bar.tsx` | T008: the shared harness that puts a header under the bar. |
| `apps/client/tests/ui/noColourLiterals.test.ts` | T005: the list of kit files it reads. |

Named by a task and not touched:

| Path | Reason |
|---|---|
| `contracts/bar-slot.md` | T003 reads it: a design file of the feature, under `specs/`, written before the milestone. |
| `scripts/e2e/e2e-kind-local.sh` | T017 names it as the runner of `e2e-desk-browser.mjs`; it needs no change. |

Named by a task, with its short path:

| Path | Task |
|---|---|
| `apps/client/app/(app)/settings.tsx` | T022 |
| `apps/client/e2e/contextbar.spec.ts` | T006 |
| `apps/client/e2e/desk-bottom.spec.ts` | T019 |
| `apps/client/e2e/shortcuts.spec.ts` | T021 |
| `apps/client/e2e/topbar.spec.ts` | T021 |
| `apps/client/e2e/visual/screens.ts` | T019 |
| `apps/client/src/features/coordination/CoordinatorModels.tsx` | T012 |
| `apps/client/src/features/coordination/desk/Desk.tsx` | T012 |
| `apps/client/src/features/coordination/desk/DeskChat.tsx` | T012 |
| `apps/client/src/features/coordination/desk/DeskHeader.tsx` | T012 |
| `apps/client/src/features/coordination/desk/DeskStatus.tsx` | T020 |
| `apps/client/src/features/coordination/desk/DeskView.tsx` | T012 |
| `apps/client/src/features/coordination/desk/WorkerTranscript.tsx` | T012 |
| `apps/client/src/features/platform/navigation/QuickSwitcher.tsx` | T022 |
| `apps/client/src/features/platform/overview/triage.ts` | T013 |
| `apps/client/src/features/platform/shell/ContextBar.tsx` | T003 |
| `apps/client/src/features/platform/shell/barFit.ts` | T003 |
| `apps/client/src/features/platform/shell/barSlot.tsx` | T003 |
| `apps/client/src/features/platform/shell/barState.ts` | T003 |
| `apps/client/src/features/platform/sidebar/sidebarState.ts` | T013 |
| `apps/client/src/features/sessions/SessionContent.tsx` | T011 |
| `apps/client/src/features/sessions/transcript/TranscriptHeader.tsx` | T011 |
| `apps/client/src/features/sessions/transcript/TranscriptView.tsx` | T011 |
| `apps/client/src/i18n/en.json` | T016, T020, T022 |
| `apps/client/src/i18n/pl.json` | T016, T020, T022 |
| `apps/client/src/platform/shortcuts.ts` | T022 |
| `apps/client/src/theme/layout.ts` | T005, T015 |
| `apps/client/src/ui/AppChip.tsx` | T013 |
| `apps/client/src/ui/AppPopover.tsx` | T005 |
| `apps/client/tests/features/coordination/desk/desk.test.tsx` | T007 |
| `apps/client/tests/features/coordination/desk/deskNarrow.test.tsx` | T007 |
| `apps/client/tests/features/coordination/desk/deskStatus.test.tsx` | T018 |
| `apps/client/tests/features/platform/shell/AppShell.test.tsx` | T021 |
| `apps/client/tests/features/platform/shell/barLogic.test.ts` | T002 |
| `apps/client/tests/features/platform/shell/barSlot.test.tsx` | T001 |
| `apps/client/tests/features/sessions/SessionContent.test.tsx` | T008 |
| `apps/client/tests/features/sessions/sessionHeader.test.tsx` | T008 |
| `apps/client/tests/features/sessions/transcript/TranscriptView.test.tsx` | T009 |
| `apps/client/tests/features/sessions/transcript/attachments.test.tsx` | T009 |
| `apps/client/tests/features/sessions/transcript/composerLayout.test.tsx` | T009 |
| `apps/client/tests/features/sessions/transcript/rawEvents.test.tsx` | T009 |
| `apps/client/tests/platform/shortcuts.test.ts` | T021 |
| `apps/client/tests/ui/AppPopover.test.tsx` | T004 |
| `apps/client/tests/ui/IconAction.test.tsx` | T021 |
| `apps/client/tests/ui/kit.test.tsx` | T004 |
| `docs/development/client.md` | T023 |
| `docs/development/ui-design-rules.md` | T023 |
| `docs/user-guide/coordinators.md` | T023 |
| `docs/user-guide/orchestrator-mode.md` | T023 |
| `docs/user-guide/web-client.md` | T023 |
| `scripts/e2e/e2e-desk-browser.mjs` | T017 |
