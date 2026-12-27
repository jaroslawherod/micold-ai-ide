---
feature: 2376-composer-input-history
verdict: PASS_WITH_GAPS
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against
verified_at: f57d4fd5f # short SHA audited
behaviors: 10
proven: 10
likely: 0
test_after: 0
no_test: 0
high_smells: 0
criteria_total: 23 # the acceptance scenarios of US1 to US3
criteria_covered: 23
mutation_score: unmeasured # no mutation tool for TypeScript; 19 deliberate mutants, scope: the feature's client files
mutants_survived: 0
suite: Jest 2470 passed, 0 failed, 105 s; Chromium 43 passed, 0 failed, 48 s
---

# TDD Verification: Arrow keys step through the composer's input history

**Verdict: PASS_WITH_GAPS.** Every behavior has a recorded red and every scenario a browser test, but those ran in
Chromium only, and no browser test can show the history surviving a real reload (finding 1).

Audit independence: partial. The close session ran the audit inline, with no fresh-context subagent for the smell pass.
It did not write the tests of cycles 1 to 7; it wrote the test and the fix of cycle 8. The TDD profile covers Rust only,
so style was compared with the neighbouring client tests.

## Test-first evidence

| Behavior | Class | Evidence |
|---|---|---|
| A1, A2, A3 | PROVEN | cycle 3 red (21 of 21) and cycle 5 red (23 of 27); `c9725e618` adds the browser spec before the composer change in `09d257767` |
| U1, U2, U3, U4 | PROVEN | cycle 1 red (34 of 37); `c9725e618` holds test and source. U2 also cycles 7 (`b49601fad`) and 8 (`f57d4fd5f`) |
| U5 | PROVEN | cycle 4 red; the test is in `c9725e618`, the source in `09d257767` |
| U6 | PROVEN | cycle 2 red; `c9725e618`, and `clearTranscript` in `09d257767` |
| U7 | PROVEN | cycle 6 red; `09d257767` |

The red of U1 to U4, U6 and U7 is the cycle log's own report: test and source share a commit. Existing tests were only added
to: `shortcuts.test.ts` and `shortcuts.spec.ts` list two more ids. None was loosened, skipped or removed. Every ticked task
T001 to T019 has its behavior `DONE`.

## Findings

| # | Severity | Finding | Evidence |
|---|---|---|---|
| 1 | MED | US1-4 in the browser gives the mock the same prompts again after the reload, so it shows that a loaded transcript fills the history, not that the transcript survives. Accepted in the plan (D8, *Complexity Tracking*): there is no real-stack web e2e, and the daemon's saved transcript has its own tests | `apps/client/e2e/composer-history.spec.ts`, US1 "4" |
| 2 | MED | The SC-004 test reads a real clock. It is the criterion itself; the limit is 100 ms and the whole file runs in under a second | `apps/client/tests/transcript/inputHistory.test.ts`, last test |
| 3 | LOW | Some tests hold several scenarios ("1, 3", "3, 6"), so a failure names the group first and the step by its line | `composerHistory.test.tsx` US3, `composer-history.spec.ts` US2 |

No remediation task: 1 and 2 are accepted as said, 3 is readability.

## Mutation results

No tool. One change at a time, each restored; the suites were green afterwards. 18 ran against `inputHistory`, `composerHistory`
and `caretLines` tests, the last against the browser spec on a fresh export.

| Mutant | Behavior | Survived |
|---|---|---|
| truncated entries kept; equal neighbours not merged | U1 | No, No |
| size limit `>` to `>=`; `after` ignored; `seq` `>` to `>=` | U2 | No, No, No |
| lost send not dropped when sent again; every earlier equal send dropped | U2 | No, No |
| edit forgotten; a step keeps `untouched` false | U3 | No, No |
| Down restores an empty text; refused send kept; accepted send keeps browsing; arrows act while sending | A2 | No, No, No, No |
| selection ignored; Shift ignored; recalled command opens the list; caret line ignored | A3 | No, No, No, No |
| first-line search off by one | U5 | No |
| wrapped lines never measured | A3 | No: exactly the 3 wrapped-text tests fail |

Jest covers 89% of the lines of the three new source files. All uncovered lines are the measuring in `caretLines.ts`, which
jsdom cannot run and the browser spec does.

## Traceability

| Criterion | Tests | End to end |
|---|---|---|
| US1-1 to US1-8 | `A1`, `U1`, `U2`, `U3` | Yes (US1-4: finding 1) |
| US2-1 to US2-8 | `A2`, `U3`, `U6` | Yes |
| US3-1 to US3-7 | `A3`, `U5` | Yes |
| SC-004 | `U4` | No, the rules only |
| FR-013 | `U7` | Yes, `shortcuts.spec.ts` |

Untested criteria: none. Tests tracing to nothing: none; the Alt+Enter, CR LF and lost-prompt tests come from review round 1 and 2
and trace to FR-002, FR-003 and US1-3.

## What was not audited

- Firefox and WebKit (SC-003): not run before the PR was opened. CI's Firefox run then found a real fault, fixed in cycle 9; the four
  composer specs now pass in Firefox, WebKit and Chromium.
- A real daemon: quickstart.md §C was not run.
- Mutants were a sample; `useInputHistory.ts` ordering of key and selection events was not mutated.
