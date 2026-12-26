# Tasks: Bottom of the Main Screen

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md),
[contracts/desk-bottom-ui.md](contracts/desk-bottom-ui.md), [quickstart.md](quickstart.md), [design/approved.md](design/approved.md).

**Tests**: mandatory and first (Constitution I): each test task is seen failing before the task it covers. Paths are under
`apps/client/` unless they start with `scripts/` or `docs/`. `transcript/` is `src/features/sessions/transcript/`, `desk/` is
`src/features/coordination/desk/`, `shell/` is `src/features/platform/shell/`.

## Phase 1: Foundational (kit)

- [x] T001 [P] Failing tests in `tests/ui/`: new `ActionChip.test.tsx` (short `text` against full accessible name, tooltip, 40 px target); `OverflowMenu.test.tsx` (choices in place of the items, two presses, `repick`, Escape, focus back to the button); `IconAction.test.tsx` (`tone="danger"`, `tipOnPress`: press, second press, press elsewhere, Escape, tip placed by its measured height)
- [x] T002 `src/ui/ActionChip.tsx` (new, exported from `src/ui/index.ts`), `choices` in `src/ui/OverflowMenu.tsx`, `press` in `src/ui/Tooltip.tsx`, `tone="danger"` and `tipOnPress` in `src/ui/IconAction.tsx` (plan *Message box*, *Collapsed list*)

## Phase 2: End to end, first

- [x] T011 [US1] [US2] [US3] New `e2e/desk-bottom.spec.ts` with E1 to E15 of plan.md (three engines), committed and seen failing before T005 to T010 (E15 and E14's low windows came with review round 1, the worker in them with round 2; their red runs are in the cycle log); T012's row L26 assertions too. **Not met for row L26**: its new assertions were written after the code and have never run (no Docker or kind here); CI runs them first

## Phase 3: US1 - one message box (P1)

- [x] T003 [P] [US1] Failing tests in `tests/features/sessions/transcript/`: `composerLayout.test.tsx` (both forms by measured width, the field kept across a change of form, notes above the box in the contract's order, coordinator's prompt); `modeChip`, `modelChip`, `modelChipResolved`, `attachments`, `commandPalette`, `largeEditor`, `readOnly` tests and `tests/support/composerMenu.ts` adapted, each choice also from "+"; notes' least height, one whole notice or command where the box leaves less, the transcript's least height 0 whenever notes or `transcript-banner` show at any view height and, in a low view, also at rest; `transcript-header` not drawn in a low view, with or without notes; `transcript-banner` not drawn there while `connection-banner` says the same; the jump button not drawn when there is no room for it; `TranscriptView.test.tsx` "centres the conversation at a readable width and gives the composer the whole width"
- [x] T004 [P] [US1] `tests/features/coordination/coordinatorChoices.test.tsx` and `coordinatorFlows.test.tsx` (unchanged, it still passes): the dialogs' model and effort pickers keep names, options, disabled state, picks and full labels with the new chip anchor
- [x] T005 [US1] Hooks `useModeChoice`, `useEffortChoice`, `useModelChoice` in `transcript/SessionChoiceChips.tsx`; `transcript/ChoiceChip.tsx` draws its anchor with `ActionChip`
- [x] T006 [US1] `transcript/Composer.tsx`: notes and box, control row in both forms with "+", status line, `onNotes`, notices scrolled into view; `transcript/CommandPalette.tsx` keeps the highlighted row in view; `COMPOSER_ROW_MIN`, `COMPOSER_NOTES_MIN` in `src/theme/layout.ts`; new `composer.*` texts in `src/i18n/en.json` and `pl.json`, `composer.menuMode`/`menuEffort` removed; prune `eslint-suppressions.json`
- [x] T007 [US1] `transcript/TranscriptView.tsx`: composer as wide as the pane, `COLUMN` on the conversation only, the two scroll areas, transcript's least height 0 with notes, the banner or a low view, header hidden below `TRANSCRIPT_LOW_HEIGHT` by the view's height alone, the banner hidden there while `connection-banner` says it, jump button hidden without room, `coordinator` passed through; `src/features/sessions/SessionContent.tsx` finds the coordinator's name; `COMPOSER_NOTES_MAX_SHARE`, `TRANSCRIPT_LOW_HEIGHT` and `DESK_CHAT_HEIGHT` in `src/theme/layout.ts`, `MIN_SESSION_HEIGHT` in `app/(app)/sessions.tsx`, all confirmed by measuring the built heights

## Phase 4: US2 and US3 - status under the list, what waits (P1)

- [x] T008 [P] [US2] Failing tests: new `tests/features/coordination/desk/deskStatus.test.tsx` (every row of data-model's situations, the same status for a read-only user, several daemons, warning, failed reading, reconnect, `usePlanUsages` adding and removing ids); `coordinatorList.test.tsx` (footer, rail badge, `waits` rule); `tests/features/platform/shell/NavigationRail.test.tsx` (foot) and `TopAppBar.test.tsx` (mark and name)
- [x] T009 [US2] `usePlanUsages(ids)` and `planReading` in `src/features/platform/navigation/PlanUsageStatus.tsx` (strip unchanged); new `desk/DeskStatus.tsx` (`useDeskStatus`, status with capped plan area, rail mark); `DESK_PLAN_MAX_HEIGHT`, `DESK_PLAN_MAX_SHARE` in `src/theme/layout.ts`; `status`/`desk.*` texts in `en.json` and `pl.json`
- [x] T010 [US2] [US3] `desk/CoordinatorList.tsx` footer, waiting count and rail badge; `shell/NavigationRail.tsx` `foot`, `shell/useShellDrawer.tsx` `railFoot` and `waits`, `shell/AppShell.tsx` and `shell/TopAppBar.tsx` menu mark with `shell.nav.openWaits`; `desk/Desk.tsx` stops rendering `StatusBar`

## Phase 5: Adapted end-to-end tests and documentation

- [x] T012 Adapt `e2e/composer.spec.ts`, `composer-enter.spec.ts`, `composer-history.spec.ts`, `phone.spec.ts`, `new-session-picker.spec.ts`, `helpers.ts`, `geometry.spec.ts`; extend `rtl.spec.ts`, `pseudo.spec.ts`, `desk.spec.ts`; screens in `e2e/visual/screens.ts`; row L26 in `scripts/e2e/e2e-desk-browser.mjs`
- [x] T013 [P] [US1] [US2] [US3] User guide `docs/user-guide/web-client.md` and `coordinators.md` (plan.md *Documentation*)
- [x] T014 [P] `docs/development/client.md` and `docs/development/ui-design-rules.md` (R-COMP-1, intro, *Coordinator desk*, kit table)
- [x] T015 Run quickstart.md §B at the four sizes and fix what it shows

## Dependencies

T001 to T002 first. In US1: T003 and T004, then T005, T006, T007. US2/US3: T008, then T009, T010; independent of US1 except
`layout.ts` and the catalogues. T011 comes after T002 and before T005: it is seen failing first, and passes after T010; then T012 to T015.

## Implementation Strategy

One PR (ledger D2): the strip can only go when the box and the status both hold, so all three P1 stories ship together.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — One message box, status under the list 🎯 MVP

- **Tasks**: T001–T015
- **Deliverable**: the main screen ends in one full-width message box, and the connection, daemons, plan usage and what waits are read from the coordinator list and its marks instead of a status strip.
- **Satisfies**: US1, US2 and US3 acceptance scenarios; FR-001 to FR-017; SC-001 to SC-007
- **Verify**: `pnpm --filter @micold/client test`; `pnpm --filter @micold/client web:export:mock && pnpm --filter @micold/client e2e desk-bottom.spec.ts`; quickstart.md §B
- **Depends on**: —
- **Tier**: full
