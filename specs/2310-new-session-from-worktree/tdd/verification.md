---
feature: 2310-new-session-from-worktree
verdict: PASS_WITH_GAPS # decisive reason: M1 and M2 each landed as one feature commit with tests and source together, so test-first rests on the cycle log (reconstructed red for M1); no HIGH smells, all criteria covered, mutants caught
standard: .claude/skills/speckit-tdd-verify/SKILL.md (no repo rubric file; smell catalogue applied by hand)
verified_at: f2b9737
behaviors: 13 # test tasks T001-T003, T007, T008, T011, T012, T021-T023 plus review-fix cases; no tdd/test-list.md exists (tasks.md carries the test tasks)
proven: 0
likely: 11 # M1 T001-T003, T007, T008, T011, T012 (red reconstructed on 0a91339) and M2 T021, T023 (red run on M1 src) and M2 review fixes
test_after: 2 # T022 NewSessionPicker.test.tsx and the M2 dialog rule tests: written with the code, exception recorded in cycle-log.md
no_test: 0
high_smells: 0
criteria_total: 23 # US1 scenarios 1-5, US2 1-6, US3 1-8, SC-001..SC-004 (FRs checked via the same tests)
criteria_covered: 23
mutation_score: not applicable # no JS mutation tool configured (no stryker in apps/client/package.json, none in the profile)
mutants_sampled: 3
mutants_survived_uncaught: 0 # 1 survived, judged equivalent (see Mutation)
suite: jest tests/session tests/components tests/sidebar tests/projects tests/shell 455 passed, 0 failed (58 suites, 25 s); Playwright chromium new-session-row, new-session-picker, dialogs, worktree-session, phone 44 passed (1.1 min)
---

# TDD Verification: New session from a worktree row, and the redesigned picker

**Verdict: PASS_WITH_GAPS.** Decisive reason: M1 (`76385ea`) and M2 (`32816c7`) each put tests and
source in one commit, so history cannot show a test before its code; the cycle log is the only
red-before-green evidence, and for M1 it was reconstructed after review B found none (a scratch
checkout of `0a91339` with the M1 tests copied in). That caps every behavior at `LIKELY`. Nothing else
holds it back: no HIGH smells, every criterion has a test through the real entry point (the dialog, the
sidebar, the picker in a browser), no existing test was weakened, and every mutant that could be caught was.

This audit is not independent of the run: the same unit family that wrote the artifacts ran it, and it
read the test files by counts, spot reads and mutants, not line by line. The review A/B rounds (fresh
subagents, ledger *Review rounds*) are the independent reads.

## Test-first evidence

| Behavior (task) | Evidence | Class |
|---|---|---|
| SegmentedChoice, SelectField, worktreeChoices live/usable (T001-T003) | cycle-log: suites fail "Cannot find module" on `0a91339` src; green after | LIKELY (red reconstructed, same commit as source) |
| Row action, keyboard route, offline (T007, T008) | cycle-log: 4 of 4 Playwright and 8 jest tests fail on pre-feature src | LIKELY |
| Two-step dialog (T011), Details fits, axe, phone (T012) | cycle-log: 23 jest tests and 5 of 5 Playwright fail on pre-feature src | LIKELY |
| worktreeChoices picker model (T021) | cycle-log: 20 of 26 fail against M1 src (new exports absent) | LIKELY |
| Picker spec `start from the picker` (T023) | cycle-log: 6 of 6 fail on M1's dist-mock | LIKELY |
| NewSessionPicker unit tests (T022) | written with the Picker; exception recorded; four behaviors named | TEST_AFTER (recorded) |
| M2 dialog rule tests, NewSessionHost tests | written with the code; exception recorded | TEST_AFTER (recorded) |
| Review-fix cases (A-F1, F2, F4; M2 A-F1, F3 to F9; round 2 minors) | each added in the fix change; recorded as not shown red | LIKELY at best |

`tdd/red-summary.txt` holds the trimmed failing names and totals; cycle-log totals (31 failed jest tests,
9 of 9 Playwright) agree with it. No log entry contradicts history.

Existing tests changed by the feature (`git diff` of the six 2310 commits, tests and e2e): the removed
lines are adapted selectors and the extra Next press, none weaker: `projects.test.tsx:162` swaps the checked
radio for the Details header plus "no Next button" (same worktree asserted, stronger step claim);
`dialogsEscape.test.tsx` adds `press("Next")`; `phone.spec.ts` and `worktree-session.spec.ts` swap the old
flat-list radio names for the grouped row's name with `checked: true`; `dialogs.spec.ts` changes a comment and
uses `startNewSession`. No `skip`/`only`, no threshold or config change, no widened tolerance.

`tasks.md`: every ticked task (T001-T031) maps to a test or code present on the branch; no unticked
behavioral task. No tdd/test-list.md exists: this run used the test tasks in `tasks.md` as the list.

## Findings

- **F1 [LOW]** Existence-only assertions: `getByText(...)` wrapped in `toBeTruthy()` (`getBy*` already throws),
  e.g. `tests/session/NewSessionPicker.test.tsx:40,45,71,102,109`, and 31 in `NewSessionDialog.test.tsx`.
  Each sits beside value assertions on the same behavior (accessible name, `accessibilityState`, call
  counts), so none stands alone. No action.
- **F2 [LOW]** Test-first is `LIKELY`, not `PROVEN`, for all behaviors (single feature commits). Process, not
  a test defect; the cycle log states the exception and the reconstructed red.
- **F3 [INFO]** The stack specs (`e2e/stack/projects.spec.ts`, `terminal.spec.ts`, `structured.spec.ts`,
  `structured-default.spec.ts`) were edited for the Next step and the agent row but could not run in the
  cloud session. See *What was not audited*.

Smell pass over the eight new test files: no sleeps (`waitForTimeout`/`setTimeout`: 0), no snapshots, no
doubled subject, no re-implemented expectations seen in the sampled reads; helpers reused
(`startNewSession` in `e2e/helpers.ts`, `tests/support/composerMenu.ts` untouched by this feature).

## Mutation

No mutation tool: `apps/client/package.json` has no Stryker and the profile lists none for this stack, so
the score is not measured. Three deliberate mutants, one at a time, each restored and the suite re-run green
(`git status` clean):

| Mutant | Result |
|---|---|
| `worktreeChoices.ts` `isUsable`: a prunable worktree counts as usable | caught (3 jest failures) |
| `worktreeChoices.ts` `moveSelection`: wrap index shifted by one | caught (3 jest failures) |
| `Sidebar.tsx` drop the `live &&` guard on `onNewSession` | survived; equivalent: `LocationRow.tsx:171` already hides the action when `stale`, and a not-live daemon's rows are stale, so the guard is defence in depth; the offline case is tested through the row (Sidebar.test.tsx:118-121, new-session-row.spec.ts:46-48) |

Sampled 3 behaviors (usability, keyboard navigation, row-action gating); not exhaustive.

## Traceability

| Criterion | Covered by |
|---|---|
| US1 1-2 (action on live usable rows, absent otherwise) | Sidebar.test.tsx:96-121; components.test.tsx:102,113; new-session-row.spec.ts |
| US1 3-4 (opens on Details, Start creates one session in it) | Sidebar.test.tsx:126,136; NewSessionDialog.test.tsx; new-session-row.spec.ts:54,67 |
| US1 5 (Shift+F10, Enter, ContextMenu) | Sidebar.test.tsx; new-session-row.spec.ts:31,41 |
| US2 1-6 (header, Change, agent row, mode dropdown, Terminal, first prompt) | NewSessionDialog.test.tsx (50 tests), SegmentedChoice/SelectField tests, new-session-row.spec.ts (fits 1280x720, axe light and dark, phone) |
| US3 1-8 (Recent, groups, filter, arrows, offline, link, pinned, unusable) | worktreeChoices.test.ts (29), NewSessionPicker.test.tsx (20), NewSessionHost.test.tsx (3), new-session-picker.spec.ts (6) |
| SC-001 to SC-004 | new-session-row.spec.ts (two interactions, no scroll), new-session-picker.spec.ts (branch fragment, Enter) |
| FR-017 (catalogue, both locales) | `tests/i18n/catalog.test.ts` (existing: pl keys all in en, ids used) and `e2e/pseudo.spec.ts` (edited here to use `startNewSession`); no 2310-specific key test |

Tests tracing to nothing: none found. A `traces` mismatch cannot occur (no test-list).

## What was not audited

- Stack specs (`apps/client/e2e/stack/*`): edited, not run; they need the daemon and the real stack
  (CI job `client-e2e-stack`).
- Firefox and webkit Playwright projects, and the full jest and Playwright suites in this unit (the cycle log
  records the full runs at the M1 and M2 fix commits: jest 1665 passed, Playwright chromium 238 passed). This
  unit re-ran the feature subsets only.
- Mutation score (no tool), coverage percentage, test speed beyond the wall times above, line-by-line read
  of every test (review A/B did that per milestone).
- The `screenshots.spec.ts` additions (T030): excluded from firefox and webkit, not re-run here.
- The Rust crates: this feature changes only `apps/client` and `docs/`.
