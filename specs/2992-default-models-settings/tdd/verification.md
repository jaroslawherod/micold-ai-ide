---
feature: 2992-default-models-settings
verdict: PASS_WITH_GAPS
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against
verified_at: 449275c67 # short SHA audited; its tree is that of main at 1535de499 (PR 3035)
behaviors: 47
proven: 24
likely: 23
test_after: 0
no_test: 0
high_smells: 0
criteria_total: 21
criteria_covered: 21
mutation_score: unmeasured # no tool run; 8 deliberate mutants, 8 caught (2 of them by tests added at the close)
mutants_survived: 0
suite: scoped only; orchestrator `default_models` 4 lib and 13 integration, Jest 31 in 4 files (client 28 in 3, protocol 3 in 1), Playwright Chromium 8, 0 failed; the full suite is CI's
---

# TDD Verification: Default models for coordinators and workers in Settings

**Verdict: PASS_WITH_GAPS.** Every criterion has a test through a real entry point and every sampled
mutant is caught; for 23 of 47 behaviors the red is weaker than one failing test per behavior.

Independence: the audit ran in a fresh context that did not write the milestone, but the same unit then
wrote the two test changes of findings 1 and 2. A separate reviewer checks those.

## Test-first evidence

The feature commits are on the branch (`112b132e7`, `722937592`, `87bb653b9`, `2057f67a0`, `dfc0269ec`), each
with its tests and its source together; PR 3035 squashed them on `main`.

| Behaviors | Class | Evidence |
| --- | --- | --- |
| A1 to A3, A5, A9 to A16, U17 to U21 | PROVEN | cycle 4: 8 tests failed on the model a start was given, with the start paths untouched |
| U8 | PROVEN | cycle 5: the assertion failed first |
| U16, U26 | PROVEN | cycle 3: 17 failures in the client package |
| U22 to U25 | PROVEN | cycles 6 to 8: Jest tests failed on the value shown |
| U1 to U7 | LIKELY | cycle 1: the red is a compile error that names the missing items |
| U9 to U15, A6 to A8 | LIKELY | cycle 2: a compile error; the log says they were not seen failing one by one |
| A4, A17 to A21 | LIKELY | the Jest tests of the same behaviors failed first; the browser spec was written after the code, and was seen red later against the sources of `origin/main` (cycle 8) |

Existing tests: none was removed, loosened or skipped. The lists of Settings sections grew by one entry
(`SettingsPage.test.tsx`, `settings-layout.spec.ts`, `pseudo.spec.ts`), and the fake of `board_sessions.rs` keeps more.

## Findings

| # | Severity | Finding | Evidence | State |
| --- | --- | --- | --- | --- |
| 1 | HIGH | No test reached the line that hands the service's model to the look at the sessions: the test of the replacement passes a model of its own, and the test of the service does not start anything. U20 could break unseen. | `crates/micold-orchestrator/src/coordination/queue.rs:1100` | fixed, T033 |
| 2 | MED | "picked by keyboard from its chip and the focus comes back" set the focus on the item by script and never checked the focus afterwards | `apps/client/e2e/default-models.spec.ts:121` | fixed, T034 |
| 3 | LOW | Two changes of the same default at once: the store locks the row, and no test runs two at once | `crates/micold-orchestrator/src/coordination/default_models_store.rs`, `set` | left: a race only affects the "before" value of an audit entry |

## Mutation results

`cargo mutants` was not run (the container's disk and time). Deliberate mutants, one at a time, each
restored; the tests were green again afterwards.

| Mutant | Behavior | Caught by |
| --- | --- | --- |
| `queue.rs`: `worker_model` answers "Default" | U20 | the test of finding 1 (nothing before it) |
| `tokens.rs`: an unchanged value is audited and wakes the feed | U12 | both service tests |
| `directory.rs`: a failed read drops the last pair | U15 | `a_failing_store_answers_internal_and_the_feed_keeps_the_pair` |
| `CoordinatorModels.tsx`: a stopped session still counts as running | U25 | `coordinatorModels.test.tsx` |
| `CoordinatorModels.tsx`: a running session is named by the Settings default | A21 | `coordinatorModels.test.tsx` |
| `NewCoordinatorDialog.tsx`: the workers' chip names the coordinators' default | A17 | `coordinatorModels.test.tsx` |
| `DefaultModelsSettings.tsx`: enabled before the pair was read | U22 | `defaultModels.test.tsx` |
| `useMenuOverlay.ts`: no refocus | A4 | the browser test of finding 2 (nothing of this feature before it) |

The start paths were not mutated again: cycle 4's red is that mutant.

## Traceability

| Criterion | Behaviors | End to end |
| --- | --- | --- |
| US1-1 to US1-3, US1-5 | A1, A2, A3, A5 | Yes: real orchestrator and daemon over sockets |
| US1-4 | A4 | Yes: browser |
| US1-6 to US1-8 | A6, A7, A8 | Yes: real orchestrator over its socket |
| US2-1 to US2-4 | A9 to A12 | Yes: real orchestrator and daemon |
| US3-1 to US3-4 | A13 to A16 | Yes: real orchestrator and daemon |
| US4-1 to US4-5 | A17 to A21 | Yes: browser on the mock; the mock is held to the orchestrator by shared vectors |

Row L26 of the kind stack joins the two halves: it picks both defaults in the real web client and sees them in the
desk's header, on the real orchestrator. Untested criteria: none. Tests tracing to no row of `test-list.md`: the
keyboard test and the three 390 px tests of `default-models.spec.ts`, which cover the edge case *Browsers and
phones* of the spec.

## What was not audited

- No whole-workspace run and no coverage here; CI ran both the workspace tests and the three browser engines on PR 3035.
- Mutants were a sample of 8, none in `micold-core` or in the client package's decoding.
- The store tests ran on SQLite only here; CI runs them on PostgreSQL too.
- SC-005's 30 seconds was not timed on a person; the browser test sets both defaults in under 7 seconds.
- An AI CLI that refuses a default at the start is #2811's path and has no test of its own here.
