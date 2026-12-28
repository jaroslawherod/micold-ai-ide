# Cycle log, M1

## The milestone itself (T001-T024)

No red run is claimed for it: the unit's runs were not logged, and they cannot be rebuilt from here. Its
commits mix tests and code. The full audit is left to `speckit-tdd-verify` at close.

## Review round 1 fixes

Red: the new tests over the reviewed `src/` (`23a5fb8`), before any fix was written; browser tests on a mock
export of that source, Chromium. Green: the same tests after the fixes. Jest: `npx jest`; browser:
`playwright test --project=chromium --workers=4`.

| Finding | Red | Green |
|---|---|---|
| A1, a dropped path | `contextBar`: no `bar-details`; `contextbar.spec` A1: no `bar-path` | both pass |
| A2, a count closes the filter menu | `contextBar`: `session-filters` was back (the first form of the test passed on the old code and was tightened) | passes |
| A3, collapsed control with no matching view | `contextBar`, both rows: "Chat" for "Queue" and "Views" | pass |
| A4, state announced from a new node | `contextBar`: another node after the label changed | passes |
| A5, what a drop really frees | `barLogic`: "brings the overflow button" and "details button a dropped path lead brings" failed, run again with the old `barFit.ts` (2 failed) after the case's width was corrected | pass |
| A6, popover and resize | `contextbar.spec` A6: the panel stayed. Its first form, resizing before the panel had faded in, passed on the old build and was tightened | passes |
| A6, popover whose content grows | `desk-bottom.spec` A6: foot at 1039 of 900 | passes; the first fix still failed it (1113), the anchor was measured before Paper remounted it |
| A7, needs badge measured again | `contextBar`: no `onLayout` while the word is dropped | passes |
| B1, Settings at 599 px | none: the spec was the fault (`settings-open` is in the menu there); not run before the change | `settings-layout.spec` passes |
| B2, phone's desk views | `deskNarrow`, four views: no state, no details; `contextbar.spec` B2 at 320 and 390: not found | pass. The first fix overflowed 320 px (a target 71% in view); the phone's row lost its gaps |
| B3, chosen view's fill | `contextbar.spec` B3, light and dark: `surfaceContainer`'s colour | pass |
| B6, "Workers 1" | none: it held before; the assertion was missing | `contextbar.spec` B6 |
| U4, empty filter | `Overview.test`: "Nothing here." alone | passes |
| Round 2: filter lists what its chip counts (3075's workers) | `triage.test`: failed, run again with the old call | passes; `needs-you-workers.spec` passes |
| Round 2: status panel stands on its line; collapsed control on Queue | none: not run before the change (panel), it held before (control) | `desk-bottom.spec` A6, `deskNarrow` pass |

U3 and U5 are words and captures: no test.

# Cycle log, M2 (US4, US5, US8)

Red: each story's tests over `9062562`'s `src/`, before any of it was written (Jest: `npx jest`; browser:
a mock export of that source, Chromium). Green: the same tests after the story's change.

| Story | Red | Green |
|---|---|---|
| US4, wide blocks (T025, T026) | `Markdown.test` widths (2 failed), `TranscriptView.test` column; `markdown.spec` SC-201: content 720, wanted over 1000. The 40-column table test passed before: a guard | all pass |
| US5, side column (T027, T028) | `preferences.test` (2), `desk.test` (3): no `desk-side-toggle`; `desk.spec`: no toggle to click | all pass. `decisionDialog.test`, `coordinator-approval`, `coordinator-ci-loop` and `desk.spec` cases that read the column on the board now open it first |
| US8, waiting list (T033, T034) | `attention.test`: five rows, not three; `sidebar.spec`: 45 rows, wanted 3 | all pass. `tests/i18n/screens.test` caught the bare count on the way; it is a message now |
| US6, fluid board (T029, T030) | `board.test` widths and menu (2 failed: `task-menu-a` missing, fixed column width); `coordinator-board.spec` SC-202 over `083aad4`'s columns: last column 77 px past the pane | all pass. The first implementation failed SC-202 too (604 px past: the row was as wide as its longest line); the row is now the pane's width. The first form of the browser test passed on the old code (it did not bound the right edge from below) and was tightened. Specs that pressed a card's button open its menu first |
| US7, packed cards and sidebar status (T031, T032) | `masonry.test` (suite failed: no module), `Overview.test` positions, `useShellDrawer.test` (no `desk-status`), `home.test` and `planUsage.test` over the sidebar (10 failed); `overview.spec` over `HEAD`'s `src/`: cards `relative`, a `status-bar`, no status in the drawer (3 failed) | all pass. `statusBar.test` is deleted with the bar; `planUsage.test` reads the sidebar's status instead |
| US9, Workers table (T035, T036) | `AppTable.test` and `workersTable.test` over `HEAD`'s sources (6 failed: no `AppTable`, no `table` role); `coordinator-workers.spec`'s kept pod on a phone failed on the first implementation (1009 px in 390: cells sized to their content). The table's own browser test was written after the code | all pass. `rtl.spec` now expects the Project column after State |

## M2 review round 1 fixes

Red: the new tests over the reviewed `src/` (`a349f0d`), before any fix was written (Jest: `npx jest`; browser: a mock
export of that source, Chromium). Green: the same tests after the fixes.

| Finding | Red | Green |
|---|---|---|
| A1, a view outlives the shown column | `deskSide.test`, both: `desk-view` still there after hiding again | pass |
| A2, an old press takes the keyboard | `desk.spec` "once gone to": the Chat tab is inactive | passes |
| A3, a held card and its refusal | `deskSide.test`, both: no `question-failure-q1` | pass |
| A4, chip and repository | `board.test`, one and two repositories: the whole label | pass |
| A5, packed grid drops back | `Overview.test`: the new idle header is not `absolute` | passes |
| A6, sign-in notice width | `TranscriptView.test`: no `transcript-sign-in` | passes |
| B1, the count on Coordinators | `useShellDrawer.test`: no `coordinators-badge` | passes |
| B1, the way to a question | `Overview.test`, All and Needs you: held before (a guard) | passes |
| U1, stacking width | `AppTable.test`, `workersTable.test`: `table` under 800; `coordinator-workers.spec`: no list at 1280 | pass |
| U2, state mark | `workersTable.test`, both widths: no `state-glyph` | pass |
| U3, opener | `workersTable.test`, both widths: no `minHeight`. The browser assertion at 390 comes after the 1280 one, which failed first, so it had no red run of its own | pass |
| U4, heading role | `workersTable.test`: no `heading` role | passes |
| U5, empty stacked value | `AppTable.test`: the name of a null value | passes |
| U6, card values | `Overview.test`: highest surface, no border. `overview.spec` FR-206 then measured the border as spare height; it now measures inside it | passes |

B3, the US9 browser table test over the source before US9 (`6f5939b`), run after the fact: it failed at its first
table assertion, 0 column headers under `role=table` "Workers" (there was no table). Nothing after that line ran.

U6 also turned `md3.spec` "distinct tones" red in the full suite (2 failed): it asked for three tones, which held only
while the Overview card was on the highest surface. It now asks what R-CARD-1 says (the card has the drawer's tone and
a 1 px border, both off the content) and that menus and dialogs take the card surface.


## M2 review round 2 fixes

Red (Jest, `npx jest`): the new tests over `5730a44`'s `src/`, before any fix was written. The browser assertions for
R5 were written after it and run afterwards over that `src/` (stashed, mock export, Chromium). Green: the same tests
after the fixes.

| Finding | Red | Green |
|---|---|---|
| R1, a refusal outlives a retry | `cardRequests.test`, proposal Confirm and Dismiss: `question-failure-*` still there | pass |
| R2, an answer while the card is gone | `cardRequests.test`, each over a hidden column and the Board: no refusal and no outcome, buttons live again, a proposal's card held after its answer was taken (10 failed). The two cases of a question's taken answer passed before: guards | pass |
| R3, a view under a worker | `deskSide.test`: no `child-transcript` after showing the column | passes |
| R4, the chip in table mode | A guard: `coordinator-workers.spec` checks it at 1920, at a table of about 804 and at 1280; it was not red | passes |
| R5, Workers without the column | `desk.test` (2), `preferences.test` (2): the column shown on Workers, no `desk-view`; `coordinator-workers.spec` and `desk.spec` over the old source: `desk-side` 1, wanted 0 | pass. `deskHeader.test`, `rtl.spec`'s helper now show the column before reading it |
| R6, the Workers title | `workersTable.test`: font size not 16 | passes |

R5 renames the board's preference to `wideSideShown` (not released, so no migration).

The full Chromium suite after these fixes: 603 passed, 1 skipped, 1 failed: M1's `shortcuts.spec` "there is no Go
to" timed out, its key arriving before its listener (1 of 20 runs alone). The listener is now installed first; the
assertions are the same.

M2 review round 3, a write that failed while the card was gone: `cardRequests.test`, two cases failed ("being stored" stayed), then passed.
