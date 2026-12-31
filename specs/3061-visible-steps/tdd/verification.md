---
feature: 3061-visible-steps
verified_at: 963900a
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verdict: PASS_WITH_GAPS
independent: false
mutation: "5 deliberate mutants, 5 killed; cargo-mutants not installed"
---

# TDD verification

**PASS_WITH_GAPS**: every behaviour sampled is held by a test, but the order (test before code) rests on the cycle log of a
squashed history, and the card's own tests (T024, T028) were written after their code.

The audit ran inline in the close unit (no subagent), so it was not independent and had no separate smell pass.

## Runs

| What | Result |
|---|---|
| `cargo test -p micold-core task_steps` | 30 passed |
| `cargo test -p micold-orchestrator --test orchestrator -- flow_steps project_flow judge_report task_steps_store`, SQLite | 47 passed, 2 ignored |
| `scripts/tests/flow.test.sh` | passed |
| jest, `tests/features/coordination` and `tests/features/workspaces` | 682 passed |
| Playwright, Chromium: `task-steps project-flow` | 27 passed, 2 skipped (those against a real orchestrator) |

## Test-first evidence

No `test-list.md`, so there is no class for each behaviour. Each PR is one commit on `main`: history cannot show the order, so
`cycle-log.md` is the only evidence (`LIKELY` at best). It records red runs for phases 2 to 6 and for the review fixes, and
says where there was none (T024 and T028: `TEST_AFTER`; "Without a red run" in phase 4, made up after review round 1). Also without a red run:
T025 (`flow_steps_e2e.rs`) and T027; the two core tests of `coordination/project_flow.rs`, `projectFlow.test.tsx`,
`protocol/tests/real/projectFlow.test.ts`; `project_flow_e2e.rs` passed on its first run.

## Deliberate mutants

| Mutant (restored afterwards) | Result |
|---|---|
| Every action's steps are required, not only `check` and `review` (FR-008) | killed, 4 tests |
| A replacing step no longer stands for the default one (FR-008) | killed, 1 test |
| A step that did not apply counts as missing (FR-008) | killed, 2 tests |
| An uncommitted result is told as one of another commit (FR-006) | killed, 1 test |
| A refused report holds nothing (FR-007) | killed, 4 tests |

## Criteria of the issue

| Criterion | Held by |
|---|---|
| The card lists each step and its result | `task-steps.spec.ts`, jest of coordination, `flow_steps_e2e.rs` (by hand, `#[ignore]`, not in CI) |
| A report is refused while a required step is missing, naming it | `flow_steps.rs`, `judge_report.rs`, core `task_steps` |
| Settings show the combined flow, layers and errors | `project_flow.rs`, `project-flow.spec.ts`, `project_flow_e2e.rs` (by hand, `#[ignore]`, not in CI) |
| End to end: a skipped review holds the task in Implement | `flow_steps.rs::a_pull_request_without_its_review_is_refused_until_the_review_passed` |

## What was not audited

Smell catalogue file by file, coverage, a criterion-by-criterion table of FR-001 to FR-027 (review B checked them per milestone),
the daemon's tests, PostgreSQL, Firefox, WebKit, the `#[ignore]` real-browser tests, the kind suites, the timings of SC-003 and SC-008.
