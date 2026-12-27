---
feature: 3030-desk-bottom
verdict: PASS_WITH_GAPS
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: fcf2a8b24
behaviors: 6 # groups of the cycle log; there is no test-list.md
proven: 0
likely: 5
test_after: 1 # row L26, a second proof of behaviour that E1 and E4 cover
no_test: 0
high_smells: 0
criteria_total: 17 # acceptance scenarios US1 to US3
criteria_covered: 17
mutation_score: "12/13 deliberate mutants caught (sample, by hand; no tool for TypeScript); 13/13 after the added test"
mutants_survived: 1 # closed in the same change
suite: "Jest 280 suites, 2973 passed, 0 failed, 123 s"
---

# TDD verification: bottom of the main screen (#3030)

**Verdict: PASS_WITH_GAPS.** Every scenario has an end-to-end test and tests came before the code, but the red runs are recorded without their output, and row L26 was written after the code.

As found the verdict was `FAIL`: mutant M1 survived. The test that closes it is part of the same change, and the mutant now fails it.
The audit read the files afresh in a session that did not write the feature. No second reader checked the smell pass.

## Test-first evidence

The order comes from the branch's own commits, which are not squashed yet.

| Behaviour | Class | Evidence |
| --- | --- | --- |
| Kit (T001) | LIKELY | tests alone in `31c5e4ffc`, code in `923df39e9`; the log has no failure output |
| E1 to E14 (T011) | LIKELY | `31c5e4ffc` before `b79387cba` and `57548fa47`; red counted (22 failed, 3 passed), no output kept. E8 held before the change |
| US1, the message box (T003, T004) | LIKELY | tests alone in `8e222353f`, code in `b79387cba`; that commit also corrects six test files |
| US2 and US3, status and marks (T008) | LIKELY | tests alone in `dd2b7d2ba`, code in `57548fa47`; that commit also corrects two test files |
| Low windows, tips (review rounds 1 and 2; E14, E15) | LIKELY | red measured on the reviewed builds, per finding in the cycle log; tests and fixes share a commit |
| Row L26 on the real stack (T012) | TEST_AFTER | written after the code, never seen failing; CI runs it first |

L26 does not make the verdict `FAIL`: what it asserts (Connected, a daemon counted, no strip, the box names the coordinator) is
E1's, E2's and E4's, which were seen failing.

## Tests that already existed

None was skipped or excluded; `eslint-suppressions.json` only shrank.

| Where | Before | After |
| --- | --- | --- |
| `e2e/geometry.spec.ts` | composer 720 px wide and centred | as wide as its pane and at its start (FR-017); the conversation keeps 720 px, centred |
| `e2e/desk.spec.ts` | the field wholly in view | the whole box in view: stronger |
| `composerLayout.test.tsx` | the old bar's sizes, the model chip first under it | removed with the bar; the order of the whole row, in both forms |
| `modeChip`, `modelChip`, `attachments`, `TranscriptView` tests | exact text of a notice | a pattern with the same sentences, as title and reason are one text now |

## Findings

| # | Severity | Finding | Outcome |
| --- | --- | --- | --- |
| 1 | HIGH | No test had a plan exactly at its warning level; "at or over" (FR-009) could become "over" unseen (M1) | closed: `deskStatus.test.tsx` "at 799" and "at 800 tenths of a percent" |
| 2 | MED | Row L26's new assertions have never been seen failing | open; its first run is the pull request's CI |
| 3 | LOW | The cycle log names red commits and counts, not the failure output | open; cannot be recovered |
| 4 | LOW | Jest reports that a worker did not exit gracefully; #2989's audit saw it too | not traced here |

No vacuous or tautological assertion was found. Heights in the low-window tests are written as sums, which show where they come from.

## Mutation results

One at a time, each restored. Run against `tests/features/{coordination,platform,sessions}` and `tests/ui`.

| Mutant | Caught by |
| --- | --- |
| M1 warning over the level only | **survived**; now `deskStatus` |
| M2 a failed reading keeps the old value | `deskStatus` |
| M3 daemons counted while not connected | `deskStatus` |
| M4 a plan never names its daemon | `deskStatus` |
| M5 the selected coordinator sets the phone's mark | `coordinatorList` |
| M6 waiting sessions do not set the mark | `coordinatorList` |
| M7 the wide form starts one pixel later | `composerLayout` |
| M8 the notes have no least height | `composerLayout` |
| M9 no effort chip in the wide row | `composerLayout` and others |
| M10 a failed send without its reason | `composerLayout`, `TranscriptView` |
| M11 the row of workers stays in very little height | `deskNarrow` |
| M12 a late reply of a daemon that went lands | `deskStatus` |
| M13 the plan area has no cap | `deskStatus` |

## Traceability

| Criterion | Tests |
| --- | --- |
| US1 s1, s2 | E1, E2, the seven controls at 1280x800; `composerLayout` |
| US1 s3 | E2, E3, E15; `composerLayout`, `modeChip`, `attachments` |
| US1 s4 | E12, E14; `composerLayout` |
| US1 s5 | E13 (a worker's transcript, a session from All sessions) |
| US1 s6 | E2; `composerLayout` |
| US1 s7 | E13, E11; `geometry.spec.ts`, `TranscriptView` |
| US2 s1 | E1; `deskStatus` |
| US2 s2, s3, s4 | E4, E5; `deskStatus` |
| US2 s5 | E6; `deskStatus` |
| US2 s6 | E7; `deskStatus`, `IconAction` |
| US3 s1, s3 | E8 |
| US3 s2 | E7, E8; `coordinatorList` |
| US3 s4 | E9; `coordinatorList` |

## What was not audited

- Playwright was not run for this audit: the last runs are those of M1 (ledger, *tasks*), in Chromium. Firefox, WebKit, the pixel
  screens and row L26 are left to CI.
- Coverage was not measured, and the mutants are a sample: layout that only a browser shows (tips, revealing a notice) was not mutated.
- Performance was not assessed.
