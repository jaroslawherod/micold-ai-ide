# TDD cycle log: 2310 M1 (T001-T020)

Review B round 1 (F1) found no red-before-green evidence: the M1 tests and source landed in one commit.
This log records the red run reconstructed after the fact, and the green run, so the evidence exists.

**Red run.** A scratch worktree at `0a91339` (the last commit before M1's source; `apps/client/src` is
the pre-feature tree) with the M1 test files copied in from this branch. `pnpm exec jest` for the six
files below, and Playwright (chromium, mock build of the pre-feature source) for the row spec.
**Green run.** This branch at the round 1 fix commit: full `pnpm exec jest` and full Playwright (chromium).

| Task | Test | Red on `0a91339` src (reason) | Green |
|---|---|---|---|
| T001 | tests/components/SegmentedChoice.test.tsx | suite fails: `Cannot find module '../../src/components/SegmentedChoice'` | passes |
| T002 | tests/components/SelectField.test.tsx | suite fails: `Cannot find module '../../src/components/SelectField'` | passes |
| T003 | tests/session/worktreeChoices.test.ts | suite fails: `Cannot find module '../../src/features/session/worktreeChoices'` | passes |
| T007 | e2e/new-session-row.spec.ts (row action, keyboard route, offline) | 4 of 4 fail: `location-new-session` not found / not focused | passes |
| T008 | tests/sidebar/Sidebar.test.tsx, tests/sidebar/components.test.tsx | 8 tests fail: no `location-new-session` button on any row, dialog never opens on Details | passes |
| T011 | tests/session/NewSessionDialog.test.tsx | 23 tests fail (steps, Next / Change, Details, mode picked from a dropdown, Bypass confirm); the old dialog has one step and a radio mode list | passes (44 tests) |
| T012 | e2e/new-session-row.spec.ts (fits 1280x720, agent row, axe light and dark) | 5 of 5 fail: Details step not found (timeout) | passes |

Red totals: jest 31 failed tests, 44 passed, in 7 suite runs (two jest projects): 6 suite files failed
(SegmentedChoice, SelectField and worktreeChoices fail to load: 3 "Cannot find module" suite failures, no
test counted; sidebar/components 2 + Sidebar 6 = 8 failed tests; NewSessionDialog 23 failed tests), 1 suite run
passed (the one already satisfied by the pre-feature code). 8 + 23 = 31. Playwright 9 failed of 9 on the row spec.
The failing test names and totals are committed in `red-summary.txt` beside this log (trimmed from the raw runs).

Green totals at the fix commit: jest 1617 passed, 1 failed (`tests/settings/daemons.test.tsx` reconnect, a
timing flake under full-suite load: passes alone, three times, with and without this branch's changes);
Playwright 236 passed, 0 failed (mock specs). The stack specs (`e2e/stack/`) need the daemon and cannot
run in the cloud session.

Round 1 review A also added tests that failed before their fix: A-F1 (a template that renders late must not
reach another worktree), A-F2 (picking the new worktree again restores its prompt) and A-F4 (Bypass picked
while it is the mode does not ask again) in tests/session/NewSessionDialog.test.tsx. They were written
with the fix, not shown red separately: the exception is recorded here.

## M2 (T021-T031)

| Task | Test | Red (against M1 src) | Green |
|---|---|---|---|
| T021 | tests/session/worktreeChoices.test.ts (preselection, filterChoices, pickerModel, moveSelection, newWorktreeProject) | 20 of 26 fail: the new exports do not exist (`is not a function`) | passes (26) |
| T022 | tests/session/NewSessionPicker.test.tsx | written with the Picker (M1's list has no Recent, rows, arrows or link); not shown red separately | passes (16) |
| T023 | e2e/new-session-picker.spec.ts | 6 of 6 fail on M1's dist-mock: Details shows `project-11 / main` after Down (no arrows), no `Recent`, no `build-box` group, no `Unavailable`, no `new-session-new-worktree` | 6 of 6 pass |

Green: jest 1665 passed (197 suites); Playwright chromium full suite 238 passed after updating phone.spec
and worktree-session.spec (radio names of the old flat list). Dialog tests for M2 rules (unusable
preselection, no-worktree message, link) and NewSessionHost tests were added with the code. T022 and the
dialog rule tests are the recorded exception to red-first. The T022 behaviours not shown red: arrow keys through the rows, Enter in the search box calling `onSubmit` (the dialog's Next guard ignores it for a pinned pick), the link hidden without the prop, and the pinned row; all four are new in M2 (M1's Picker has none of them).

Round 1 review fixes (A-F1, F3 to F9, B) each came with a jest case written in the same change, not shown red separately: the accessible name's project, Recent stable under a query, Start disabled for an unusable worktree, Down from a non-matching pick, the link's project fallback and label, status colour, and `reveal` scrolling only the list.

Round 2 minors (no-usable text chosen by the link, reveal limited to overflow auto/scroll ancestors) each came with a jest case written in the same change; jest tests/session and tests/components 329 passed, e2e new-session-picker, dialogs, worktree-session, phone 35 passed.
