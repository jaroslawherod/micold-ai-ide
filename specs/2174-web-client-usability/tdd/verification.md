---
feature: 2174-web-client-usability
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against
verified_at: d9d21be # short SHA audited
behaviors: 35 # cycle-log units (no test-list.md exists, so no behavior ids)
proven: 0
likely: 28
test_after: 7
no_test: 0
high_smells: 1
criteria_total: 14 # SC-001..SC-014; FR-001..FR-043 not individually traced
criteria_covered: 14
mutation_score: unmeasured # skipped on request, not feasible in this cloud container
mutants_survived: unmeasured
suite: client jest 1169 passed, 0 failed, 34s (147 suites); packages/protocol jest 212 passed, 0 failed; Rust and Playwright e2e not run
---

# TDD Verification: Web client usability (#2174)

**Verdict: FAIL.** The cycle log itself records seven units whose tests were written after, alongside, or without the code (C3 e2e, M1b review-fix tests, M3a C8 F2/F3, M3b C5 F2/F3/F8, M4a C6, M4b C7 shortcuts, M3a r2 e2e), and one new test re-implements its expectation with the code under test.

Audit independence: the auditor did not write these tests, but all evidence is cold-read from the repo. The profile `.specify/memory/tdd-profile.md` covers only the Rust stack, and no `tdd/test-list.md` exists, so the loop used tasks.md's order and the cycle log's C-units. Behavior ids do not exist; the "behaviors" above are cycle-log units.

## Test-first evidence

The entire feature landed as squash merges (`3e9ec7c` design, `42c0670` M1a, `2efb147` M1b, `aed38d8` M2, `5e93c69` M3a, `40c0eec` M3b, `4e241b2` M4a, `a40d722` M4b). Each PR is one commit, so within-PR test/source order cannot be read from history. Rubric class `PROVEN` needs both a recorded red and corroborating history, so nothing can be `PROVEN`. Units with a recorded red are `LIKELY`.

| Unit | Class | Evidence |
|---|---|---|
| M1a C1, C2, C3 (jest), C4, C5, C6 | LIKELY | red command and failure counts recorded; squash hides order |
| M1a C3 e2e (`e2e/overview.spec.ts`) | TEST_AFTER | cycle-log C3: "written after the components (test-after)" |
| M1b C1, C2, C3, C4 | LIKELY | red recorded for each |
| M1b review-fix tests | TEST_AFTER | autopilot.md follow-ups: "written with their fixes, not run red first"; F4 no test |
| M2 C1-C4 (Rust, protocol) | LIKELY | compile-error and failed-count reds recorded |
| M3a C1-C7 | LIKELY | reds recorded (module missing, counts failed) |
| M3a C8 F1 | LIKELY | red recorded; F2, F3 MINOR fixed with no test (TEST_AFTER/NO_TEST for those two) |
| M3a r2 F1 e2e | TEST_AFTER | autopilot.md: passed with the fix stashed, so it never failed |
| M3b C1, C2 | LIKELY | red recorded |
| M3b C3, C4 | LIKELY (weak) | red proved afterwards against origin/main (review B F1, F2), not before |
| M3b C5 F1, F4, F5-F7 | LIKELY | red against round-1 build recorded |
| M3b C5 F2 (Tab trap), F3, F8, slide | NO_TEST | cycle log: "Not tested automatically" |
| M4a C6 (tree, TreeView, Sidebar, sidebar.spec) | TEST_AFTER | "Red: not run first"; red inferred from imports of files that did not exist |
| M4b C7 (`shortcuts.ts`, matcher cases) | TEST_AFTER | "`shortcuts.ts` was written just before its test, so its matcher cases passed on first run" |
| M4b C7 other components | LIKELY | import-failure red recorded |

Counts in the frontmatter: 35 units listed in the cycle log; 28 LIKELY, 7 TEST_AFTER; the several NO_TEST fixes above are individual fixes inside units, not units themselves, and are Finding 3.

### Changes to tests that already existed

No `.skip`, `xit`, `.todo`, `.only` or `fixme` was added (`git diff 3e9ec7c HEAD`). No jest, playwright or coverage threshold was lowered; `eslint.config.js` gained rules only. Coverage and mutation gates do not exist for the client.

Removed or changed assertions, all found by diffing the squash commits:

| Where | Before | After | Judgment |
|---|---|---|---|
| `tests/sidebar/components.test.tsx` (`4e241b2`) | "says a worktree has no sessions" (`getByText("No sessions")`) | deleted; `sidebar.noSessions` key has no remaining use in `src` | removed behavior with no replacement test; Finding 2 |
| same | "is keyboard reachable, shows a focus ring and reports press and selection" (`focusable`, `outlineWidth` on focus, absent on blur, `onSelect` called) | deleted; `TreeView.test.tsx` covers tab stop and Enter, no test names the focus ring | focus-ring assertion dropped; Finding 2 |
| same | session row `accessible` and label asserted via `getAllByTestId("session-row")` | `sessionRowLabel(...)` string asserted directly | still a value check, weaker: no longer proves the label is on the rendered row; MED, Finding 4 |
| `tests/navigation/matches.test.ts` (`a40d722`) | `useSwitcherShortcut` and `useSessionStepShortcut` hook tests | moved to `shortcuts.test.ts` ("moved ... matchers behave as before", `useShortcuts` cases) | migrated, equivalent coverage seen at `shortcuts.test.ts:38,76,91,114`; ok |
| `tests/session/TerminalView.test.tsx` (`2efb147`) | 59 lines of inline mock | extracted to `tests/support/terminal.tsx` | refactor, no assertion lost; ok |
| `tests/settings/*.test.tsx` (`5e93c69`) | open `SettingsDialog` | `openSettings` helper over the Settings page | refactor; ok |
| `tests/attention/attention.test.tsx`, `tests/navigation/home.test.tsx`, `tests/sidebar/latency.test.tsx` | fixture and count assertions | changed with FR-002, FR-018 | cycle log C2, C4 explain each; reasoned, no loosening seen; ok |

`tests/mockContract.test.ts` dropped a hand-inverted wire round-trip (autopilot.md Review A M2 F1): a removed tautology, acceptable.

`tasks.md`: 119 tasks `[X]`, T120 and T121 open (close-unit, non-behavioral). No ticked task contradicts the cycle log, but no list exists to check "ticked while behavior not DONE". No open behavioral task has a done behavior.

## Findings

| # | Severity | Finding | Evidence |
|---|---|---|---|
| 1 | HIGH | Re-implemented expectation: the SC-001 test computes its expected counts with `needsYou()`, the same function `triage()` calls (`triage.ts:32`), so a wrong `needsYou` passes. It should pin literal counts for a fixed fixture | `apps/client/tests/attention/needsYou.test.ts:40-52` |
| 2 | HIGH | Existing tests removed with no equivalent: "No sessions" worktree notice and the row focus-ring/press behaviour. Either the behaviour was removed (then the spec or drift file must say so) or it is unguarded | `tests/sidebar/components.test.tsx` in `4e241b2`; `sidebar.noSessions` unused in `src` |
| 3 | HIGH | Behaviors fixed or shipped with no automated test: Tab trap under a dialog (M3b review A F2), narrow Changes comment open (F3), F8, drawer slide, M1b ChoiceChip focus return (F4), M3a C8 F2 and F3, RTL mirroring of rail, breadcrumb and FAB (T109), Alt+N with no daemon online, `?` and Alt+N typed into the terminal | `tdd/cycle-log.md` M3b C5, M1b notes; autopilot.md Follow-ups |
| 4 | MED | Test-after units are recorded as such (see table); the M3b and M4a "red" is inferred from missing imports, which proves a module is absent, not that the assertions fail for the right reason | cycle-log M3b C3/C4, M4a C6 |
| 5 | MED | Sleepy test: fixed 300 ms sleep before the axe and filled-button check, 56 cases (7 views, 2 schemes) | `apps/client/e2e/md3.spec.ts:44` |
| 6 | MED | Vacuous presence assertions: `expect(getBy...).toBeTruthy()`. `getBy` already throws, so the assertion adds nothing and a failure message says "received false" or an unrelated query error. Prefer `toBeOnTheScreen()`-style or `queryBy` with a value | `tests/shell/AppShell.test.tsx` (23 uses, e.g. :43,45,46,57,78,85,99,100), `tests/session/sessionHeader.test.tsx:34,58,90,96`, `tests/settings/SettingsPage.test.tsx` (9) |
| 7 | MED | Flake-prone latency bound: `tests/sidebar/latency.test.tsx` (100 ms) flaked in CI at 119 ms and 102 ms and once locally (cycle-log C5, autopilot.md); a non-deterministic safety net | `apps/client/tests/sidebar/latency.test.tsx` |
| 8 | MED | Browser claims unverified: SC-004 and SC-008 name Chromium, Firefox and Safari; local runs were Chromium only, Firefox and WebKit "left to CI" | autopilot.md Follow-ups; `playwright.config.ts:25-26` configures them |
| 9 | LOW | Conditional in a test: `if (how === "back arrow") ... else goBack()` inside a parameterised loop; each generated test asserts, so no silent skip | `e2e/phone.spec.ts:53` |
| 10 | LOW | Review-A-recorded dead code kept only for tests (`attentionSessions`, no production caller) | autopilot.md Declined; `src/features/attention/attention.ts` |

Rubric items checked on all 62 new test and e2e files with greps for skips, conditionals, sleeps, truthiness and loops, plus cold reads of `needsYou.test.ts`, `phone.spec.ts`, `md3.spec.ts`, `components.test.tsx`, `shortcuts.test.ts`. Not every file was read line by line (see below). Helper reuse is good: `tests/support/{terminal,settings,sidebar,escape,mockRouter}` are shared; no hand-rolled Fake* found in the Rust-side tests sampled. The profile's Rust conventions do not describe TypeScript tests, so "Foreign style" and "Bypassed utility" were judged against the repo's existing jest tests (`renderWithApi`, `createMockApi`).

Properties: jest runs in 34 s with 0 failures (deterministic on this run). The Chromium e2e suite was not run here.

## Mutation results

Not measured. The request was to skip mutation testing because it is not feasible in this cloud container, and deliberate mutants were skipped with it. Test strength is therefore **unmeasured**, and no statement is made about whether these tests would catch a bug beyond the smell pass above. The Rust profile's `mutants-diff` covers daemon and orchestrator only; autopilot.md records that `mutants on the diff` failed on #2183 (advisory, not inspected).

## Traceability

FR-level traceability (FR-001 to FR-043) was not mechanically traced: no `traces` column exists, and an id grep over the repo is polluted by other features' FR numbers. Success criteria were traced from test headers and names.

| Criterion | Tests | End to end |
|---|---|---|
| SC-001 | `tests/attention/needsYou.test.ts` (Finding 1), `triage.test.ts`, `Overview.test.tsx`, `statusBar.test.tsx` | Yes, `e2e/overview.spec.ts` (test-after) |
| SC-002 | `e2e/phone.spec.ts`, `AppShell.test.tsx` phone levels | Yes |
| SC-003 | `tree.test.ts`, `TreeView.test.tsx` one tab stop, `e2e/sidebar.spec.ts` | Yes |
| SC-004 | `dialogsEscape.test.tsx`, `dialogStack.test.ts`, `e2e/dialogs.spec.ts` | Yes, Chromium only locally |
| SC-005 | `NewSessionDialog.test.tsx`, `e2e/dialogs.spec.ts` | Yes (asserts started kind, not radio state) |
| SC-006 | `Overview.test.tsx`, `e2e/overview.spec.ts` | Yes |
| SC-007 | `TopAppBar.test.tsx`, `e2e/topbar.spec.ts`, 48 px gate in `screenshots.spec.ts` | Yes |
| SC-008 | `preferences.test.ts`, `settings.spec.ts`, `drawer.spec.ts` | Yes, Chromium only locally |
| SC-009 | `pseudo.spec.ts` cases (Settings, top bar, Overview, tree, rail, sheet), catalog tests | Yes |
| SC-010 | `shortcuts.test.ts` (every shortcut has a label), `ShortcutSheet.test.tsx`, `shortcuts.spec.ts` | Yes |
| SC-011 | `screenshots.spec.ts` geometry gates at 1440 and 390 | Yes |
| SC-012 | `e2e/md3.spec.ts` filled and text button counts | Yes; heuristic over computed styles (autopilot.md) |
| SC-013 | `e2e/md3.spec.ts` axe `color-contrast` and "distinct tones" (no `SC-013` id in the file) | Yes; icon 3:1 not checked by the axe rule set used |
| SC-014 | `tests/lint/colourLiterals.test.ts`, `e2e/md3.spec.ts` theme switch | Yes |

Untested criteria at SC level: none. Partial: SC-013 icon contrast (3:1) has no check; RTL mirroring has no e2e (react-native-web pins `isRTL` false). Tests tracing to nothing: not assessed (no list).

## What was not audited

- Mutation testing and deliberate mutants: skipped on request (not feasible in the container). Test strength is unmeasured.
- Playwright e2e (Chromium, Firefox, WebKit) was not run; only read. Rust tests for M2 (`worktree_parent`, `protocol_roundtrip`, `schema_hash`, `catalog::parent_dir_tests`, `directory::tests`, `ws_projects`) were not run or read in depth; the cycle log's reds and `scripts/api-types.sh --check` were taken as claimed. Client jest and protocol jest were run.
- Coverage: no client coverage tool is configured; `mise run coverage-diff` is Rust-only.
- FR-001 to FR-043 were not traced one by one; only the 14 SC criteria were.
- Not every one of the 62 new test files was read line by line; the smell pass was grep-driven with targeted cold reads, so a HIGH smell may remain in an unread file. No fresh-context subagent was used.
- Test-first order inside each squashed PR: unverifiable. Pre-squash branch commits are not in this clone.
- Performance of the e2e suite and flake rate beyond the recorded latency flake: not assessed.
