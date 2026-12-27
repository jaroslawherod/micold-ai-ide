---
feature: 2989-coordinator-desk
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: 668a81a
behaviors: 20 # test tasks of tasks.md; there is no test-list.md
proven: 0
likely: 0
test_after: 20
no_test: 0
high_smells: 3
criteria_total: 29 # acceptance scenarios US1..US6
criteria_covered: 29 # US1 s2 and US2 s4 only partly
mutation_score: "10/17 non-equivalent deliberate mutants caught (sample, by hand; no tool for TypeScript)"
mutants_survived: 8 # 1 equivalent
suite: "Jest 274 suites, 2866 passed, 0 failed, ~110-134s; Playwright desk.spec.ts (Chromium) 37 passed, 95s; 1 orchestrator test passed"
---

# TDD Verification: Coordinator desk (#2989)

**Verdict: FAIL.** A mutant inside a ticked behavior survives (T018: picking a coordinator while a worker is open keeps `worker=`, and Jest and `desk.spec.ts` stay green), and no behavior has a recorded red.

The suite is green and most sampled behavior is pinned. The failure is one of evidence and of a few specific holes. The audit was run from cold context by a session that did not write the code.

## Test-first evidence

There is no `tdd/cycle-log.md` and no `tdd/test-list.md`. The rubric would allow `BLOCKED` for the missing list; the command allows auditing against `spec.md` and `tasks.md`, which was done. The PR was squash-merged (`668a81a`); ordering comes from the PR's own commits (`pull/2990/head`).

| Behavior (task) | Class | Evidence |
| --- | --- | --- |
| T002, T003, T005 | TEST_AFTER | no red recorded; tests and source in one commit `57bd532` |
| T007, T009 | TEST_AFTER | no red recorded; `09cbaed` |
| T011, T012, T013 | TEST_AFTER | no red recorded; `815c572` |
| T017, T018, T021, T025 | TEST_AFTER | no red recorded; `08836e0`. The ledger's hand-over says US3's and US4's tests "were written beside their code" |
| T016, T020, T024 (e2e) | TEST_AFTER | no red recorded; some scenarios in `08836e0` with the source, others only in `4b9d79c`, after it |
| T027, T029 (e2e) | TEST_AFTER | the US5 and US6 scenarios first appear in `4b9d79c`, after the source in `b4c6c1c` |
| T030 | TEST_AFTER | no red recorded; `b4c6c1c` |
| T033, T034 | TEST_AFTER | no red recorded; `6c2a030`/`4b9d79c`, `d64a9bb` |

The ledger does say that 9 tests added by review 1 fail on the earlier source `c9659218`. That is a claim without output, for fix tests only. `tasks.md` states every test task "is seen red"; nothing records it. T037 is still unticked although the feature is merged.

## Changes to tests that already existed

No test was skipped, excluded or had a threshold lowered. `eslint-suppressions.json` only shrank. These lost strength:

| # | Where | Before | After |
| --- | --- | --- | --- |
| W1 | `childrenInbox.test.tsx` (deleted) | Workers tab: finished rows collapse and expand; row shows "2 repositories" | no test anywhere (M17, M18 survive) |
| W2 | `coordinatorPage.test.tsx` (deleted) | transcript of a session in the coordinator's own state area (#2778 D18) | no equivalent; the new tests use a fixture project's session |
| W3 | `apps/client/tests/features/coordination/prChip.test.tsx:89` | `/\/app #12 · merged · CI passing/` | `/#12 · merged · CI passing$/`; the repository is no longer checked for the merged state (the open state moved to `accessibilityLabel`) |
| W4 | `apps/client/e2e/coordinator-ci-loop.spec.ts:146` | `shown <= height * 0.4` | wide: `shown <= height - top`, which only says the column fits the window. Follows the new layout; the phone bound is tighter (0.35) |

Other removed cases were moved (answering, refusals, asker gone, read only, tabs, start/edit/remove) or belong to removed behavior (`inboxQuestions`, "This coordinator no longer exists").

## Findings

| # | Severity | Finding | Evidence | Should assert |
| --- | --- | --- | --- | --- |
| 1 | HIGH | "a pick drops it" never picks while a worker is open: it closes the worker with `child-back` first | `apps/client/tests/features/coordination/desk/workerList.test.tsx:64`; M6 survives Jest and `desk.spec.ts` | with `worker=u1` open, press another row and expect `params` to be `{ id }` only |
| 2 | HIGH | Vacuous: `chat-questions` no longer exists in `src`, so the assertion cannot fail | `desk/deskChat.test.tsx:46`; M16 (questions drawn above the chat) passes this file. `deskNarrow.test.tsx` catches it (M19) | within `coordinator-chat`, no `question-q1`; exactly one card on the screen |
| 3 | HIGH | Vacuous: the title fallback is asserted only as `not.toBe("")` and `not.toBe("Task t")` | `desk/derive.test.ts:97-98`; M14 (title = unit id) survives all coordination and app tests | `toBe("App")` (US2 s4) |
| 4 | MED | A press on a question notification is never run to the desk: `openCoordinator` is mocked | `features/coordination/questionNotifier.test.tsx:16`; M20 (opens `/`) survives 1889 tests (FR-014) | let the real `openCoordinator` run and expect `router.push` with `/coordinator?id=` |
| 5 | MED | A session notification for another coordinator's own session is untested | `desk/DeskNotifiers.tsx:21`; M13 survives, branch uncovered | the press opens that coordinator's desk |
| 6 | MED | Workers tab: finished fold and repository count lost their tests (W1) | `ChildrenPane.tsx:62-80,135`; M17, M18 survive | restore both cases |
| 7 | MED | Refusal tests claim "in words" or "why" but only check the element exists | `desk/deskHeader.test.tsx:73`, `desk/deskChat.test.tsx:78-79` | the refusal's catalog text |
| 8 | MED | US1 s2 says header, chat, tabs, Needs you, Workers and Queue all switch; the test checks header and chat | `desk/desk.test.tsx:64` | seed a question, worker and task per coordinator and check none of A's remain |
| 9 | MED | The D18 state-area case was dropped (W2) | deleted `coordinatorPage.test.tsx` | the desk shows the transcript of a state-area session |
| 10 | LOW | Leaving the phone layout with the drawer open has no test | `desk/Desk.tsx:63`; M9 survives Jest | resize with `drawer=1` and expect the entry gone |
| 11 | LOW | `edit` is asserted only as called | `desk/deskHeader.test.tsx:83` | its arguments |
| 12 | LOW | The expected panel text is read from the header on screen | `desk/deskChat.test.tsx:66` | the catalog's state word |

Suite properties: isolated and reasonably fast. Jest warns that a worker failed to exit gracefully (leaked handle; not traced to this feature).

## Mutation results

By hand, one at a time, each restored; final full Jest run green (2866 passed) and `git status` showed no source change. Jest mutants ran `tests/features/coordination`, `tests/app` and, for some, more (M20: `tests/features`).

| Mutant | Behavior | Survived | Judgment |
| --- | --- | --- | --- |
| M1 `derive.ts` queue position order reversed | T003 | No | |
| M2 `derive.ts` drop `isUsers(pod)` | T003 | No | |
| M3 `selection.ts` remembered before address | T002 | No | |
| M4 `selection.ts` window choice ignored | T002 | No | |
| M5 `useDeskAddress.ts` pick from drawer pushes | T030 | No | |
| M6 `useDeskAddress.ts` pick keeps `worker` | T018 | **Yes** | finding 1 |
| M7 `ItemArea.tsx` two cards | T030 | No | |
| M8 `useCoordinatorActions.tsx` loss units not sent | T025 | No | |
| M9 `Desk.tsx` drawer entry kept when widening | T030 | **Yes** | finding 10 |
| M11 `followBottom.ts` revert the `3c2f17c` fix | fix | No | caught by existing `e2e/transcript-state.spec.ts:150`; the commit added no test |
| M12 `drafts.ts` keep empty entries | fix | Yes | equivalent |
| M13 `DeskNotifiers.tsx` drop other-coordinator open | T021 area | **Yes** | finding 5 |
| M14 `derive.ts` title fallback = unit id | T003 | **Yes** | finding 3 |
| M17 `ChildrenPane.tsx` finished never expand | T025 | **Yes** | finding 6 |
| M18 `ChildrenPane.tsx` repository count 0 | T025 | **Yes** | finding 6 |
| M19 `DeskChat.tsx` questions above chat | T013 | No | caught by 18 tests, not by T013's own (M16, finding 2) |
| M20 `address.ts` notification opens `/` | T021 | **Yes** | finding 4 |
| R1 `tokens.rs` listing keeps removed coordinators | fix `d59a6be` | No | `ws_coordinator_runtime::removing_a_coordinator_...` fails |

M16 is M19 run against `deskChat.test.tsx` alone and is not counted twice.

Jest coverage of `desk/`: 98% lines, 94% branches. Low spots: `address.ts` (`openCoordinator` never runs), `DeskNotifiers.tsx` (50% branches).

## Traceability

| Criterion | Tests | Through the desk |
| --- | --- | --- |
| US1 s1, s3, s4, s6 | `desk.spec.ts`, `desk.test.tsx`, `selection.test.ts`, `coordinatorList.test.tsx` | Yes |
| US1 s2 | `desk.test.tsx`, `desk.spec.ts` | Partly (finding 8) |
| US1 s5 | `coordinatorList.test.tsx` | Yes (component) |
| US2 s1, s2, s3, s5, s6 | `desk.spec.ts`, `needsYou`, `workerList`, `queueList` tests, `coordinator-ci-loop.spec.ts` | Yes |
| US2 s4 | `workerList.test.tsx`, `derive.test.ts` | Partly: project-name fallback not pinned (finding 3) |
| US2 s7 | `needsYou`, `deskHeader`, `deskChat` tests, `screenshots.spec.ts` | Yes |
| US3 s1-s5 | `desk.spec.ts`, `coordinatorList.test.tsx`, `tests/app/*` | Yes |
| US4 s1-s3 | `desk.spec.ts`, `deskHeader.test.tsx` | Yes |
| US5 s1-s4 | `desk.spec.ts`, `deskChat.test.tsx`, `desk.test.tsx` | Yes (s4 component only) |
| US6 s1-s4 | `desk.spec.ts`, `deskNarrow.test.tsx` | Yes |

Untested acceptance scenarios: none. FR-014's "opening the desk on that coordinator" has no executing test (finding 4).

## What was not audited

- Playwright: only `desk.spec.ts`, plus the specs matching scroll/jump for M11, in Chromium (the installed headless shell is build 1243, not the pinned 1255). Firefox, WebKit, screenshots, visual, RTL, pseudo-locale and the rest of the suite were not run, so SC-005 is unverified here.
- Row L26 (`scripts/e2e/e2e-desk-browser.mjs`) and `scripts/tests/*.test.sh` were not run.
- Rust: one test run; no clippy, no other orchestrator tests.
- Smell pass: the new `desk/`, app, kit and notifier tests and the diffs of changed tests. `AppShell`, drawer and e2e diffs were read in part (tool output was truncated); no fresh-context reviewer was available.
- Mutation is a hand sample, not every file.
- Performance: not assessed.

## After the audit (2026-12-25)

T038 to T045 and LOW findings 10 to 12 are done in the close-out: every mutant they name now fails a test, and T037 is
ticked (see its note). W3 (`prChip.test.tsx`: the merged state no longer checks the repository) stays open. T041's click-through is in `e2e/desk.spec.ts`
(Jest cannot run the `import()`). Jest 274 suites, 2872 tests and `desk.spec.ts` in Chromium (38) pass. The verdict above stays:
there is no red-phase evidence for the original test tasks, and it cannot be produced after the fact.
