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
| T011 | tests/session/NewSessionDialog.test.tsx | 15 tests fail (steps, Next / Change, Details, mode picked from a dropdown, Bypass confirm); the old dialog has one step and a radio mode list | passes (44 tests) |
| T012 | e2e/new-session-row.spec.ts (fits 1280x720, agent row, axe light and dark) | 5 of 5 fail: Details step not found (timeout) | passes |

Red totals: jest 31 failed, 44 passed (6 of 7 suites failed; the one passing suite holds tests the
pre-feature dialog already satisfied); Playwright 9 failed of 9 on the row spec. Full output of the runs is in
the cloud session scratchpad (`red-jest.txt`, `red-e2e.txt`); the failing reasons above are from them.

Green totals at the fix commit: jest 1617 passed, 1 failed (`tests/settings/daemons.test.tsx` reconnect, a
timing flake under full-suite load: passes alone, three times, with and without this branch's changes);
Playwright 236 passed, 0 failed (mock specs). The stack specs (`e2e/stack/`) need the daemon and cannot
run in the cloud session.

Round 1 review A also added tests that failed before their fix: A-F1 (a template that renders late must not
reach another worktree), A-F2 (picking the new worktree again restores its prompt) and A-F4 (Bypass picked
while it is the mode does not ask again) in tests/session/NewSessionDialog.test.tsx. They were written
with the fix, not shown red separately: the exception is recorded here.
