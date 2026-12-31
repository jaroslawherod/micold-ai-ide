---
feature: 3218-send-now
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: e56044fc1
behaviors: 27 # test tasks; there is no test-list.md
proven: 14
likely: 2
test_after: 11
no_test: 0
high_smells: 1
criteria_total: 24 # acceptance scenarios of US1 to US4
criteria_covered: 24
mutation_score: "deliberate mutants 7/7 caught (core input.rs and one daemon case); cargo-mutants not installed"
mutants_survived: 0
suite: "targeted only: core lib 2617/0, core main 1943/0, daemon lib 594/1, structured_input+saved+effort green, structured_session 26/1, orchestrator ws_send_now+ws_turn_queue 26/0, jest subset 1596/0; the 2 failures are outside the feature"
---

# TDD Verification: "Send now" (#3218)

**Verdict: FAIL.** 11 of 27 behaviours are test-after, 8 of them M1's: the deviation from constitution I that the user
accepted for M1 (ledger D10, tdd/cycle-log.md). Apart from ordering, the one blocking finding is F1. Test strength on
the sampled rules is good, every acceptance scenario has a test, and no existing test was weakened.

## Test-first evidence

History keeps the branch commits, so ordering could be read.

| Behaviour (task) | Class | Evidence |
| --- | --- | --- |
| T001 | PROVEN | red for receipt and user_message logged; `662d42d5b`. The golden line was not seen red apart |
| T003, T005 | LIKELY | only a compile-error red; test and source in one commit |
| T008, T010, T013, T015, T016, T017, T019, T020 | TEST_AFTER | M1, accepted deviation D10; log and history agree |
| T022 to T028 | PROVEN | `(red)` commits `65751b058`, `d648600df`, `05e09ccec`, `b25912d4e` precede their feat commits |
| T029, T030 | TEST_AFTER | Playwright and end-to-end written after the code; the log says so for T030 only |
| T032 to T036 | PROVEN | `(red)` commits precede each feat commit |
| T037 | PROVEN | red logged; `52be3179a` |
| T038 | TEST_AFTER | logged as an end-to-end proof after the code |

Review fixes: `960fa5ec4` red logged. `d8d44c439` test written with the fix, logged, checked afterwards with the fix
removed. `2fe421012` (M2) test and fix in one commit with no red logged (F5).

Existing tests: changed lines of the three merges were read for loosened assertions, skips and lowered thresholds. None
found; the edits are new signatures, `pump` to `step`, the uuid on user lines, protocol and file versions, shared test
helpers and the queue's narrow-card locators.

## Findings

| # | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| 1 | HIGH (rubric: skipped test) | The only test from the browser press to the agent (FR-027) is `#[ignore]` and no workflow or CI script runs `client-e2e-real`. It follows the repository's `in_the_browser` convention. Run by hand in this audit: passed, on an export older than M3 | `crates/micold-orchestrator/tests/orchestrator/send_now_e2e.rs:16` |
| 2 | MED | SC-005 says 1 s; the test asserts under 5 s (`SHOWN`), so a 4 s regression passes | `crates/micold-orchestrator/tests/orchestrator/ws_send_now.rs:23,91,106` |
| 3 | MED | No daemon or `/api/ws` test of **Interrupt and send now** while a permission request or question waits (spec edge case, FR-012: it is withdrawn). The client test covers the warning only | `crates/micold-daemon/tests/structured_input.rs` (US3 cases); `QueueCard.test.tsx:605` |
| 4 | MED | Fixed sleeps set up a state or prove an absence, so a slow machine can pass without exercising the case | `structured_input.rs:2100,2231,2254`; `structured_session.rs:1290`; `ws_send_now.rs:295` |
| 5 | MED | `2fe421012` has no red on record although M2 committed to test-first | git; `tdd/cycle-log.md` M2 table |
| 6 | LOW | T025 and T036 name `TranscriptView.test.tsx`, which did not change; the view is exercised through `QueueCard.test.tsx` | tasks.md |
| 7 | LOW | Test name `says why nothing was sent, and keeps the message %#` does not say which refusal failed | `apps/client/tests/features/sessions/transcript/QueueCard.test.tsx:374` |

Suite failures, neither from the feature: `an_adopted_child_is_preferred_over_the_daemon_by_the_oom_killer`
(`platform/os/unix.rs`, untouched by the three merges; not investigated), and
`a_structured_launch_forwards_subagent_text` (the auditor's environment sets `CLAUDE_CODE_FORWARD_SUBAGENT_TEXT`, and
the assertion at `structured_session.rs:224` read a different value).

## Mutation results

Deliberate mutants, one at a time in `crates/micold-core/src/sessions/structured/input.rs`, each restored; the core
`input` tests were green afterwards (24/0) and the tree clean.

| Mutant | Caught by |
| --- | --- |
| no turn check in `interrupt_and_send` | `interrupt_and_send_checks_the_hold_then_the_turn_then_the_entry` |
| turn's opener not exempt (FR-011) | daemon `interrupt_and_send_of_the_message_that_opened_the_turn_interrupts_nothing` |
| slash command sent during a turn | `a_slash_command_waits_for_the_turns_end` |
| a returned message does not hold | 4 tests |
| return order reversed | 2 tests |
| received id not remembered | `a_repeat_is_done_already_and_a_gone_entry_is_refused` |
| interrupt does not hold | 2 tests |

## Traceability

| Criterion | Tests | End to end |
| --- | --- | --- |
| US1.1, 1.2 | core input, daemon structured_input, N1, send-now.spec | Yes (F1) |
| US1.3 to 1.5 | core input, N3, send-now.spec (mock) | Yes, `/api/ws` |
| US1.6, 1.7 | N4, daemon, queue.test | Yes, `/api/ws` |
| US2.1 to 2.6 | core input, N2, N4, QueueCard.test | Yes, `/api/ws` |
| US3.1, 3.3 | QueueCard.test, send-now.spec (mock) | Client only, as the criterion is |
| US3.2, 3.4 to 3.6 | core input, daemon, N9, QueueCard.test | Yes, `/api/ws` |
| US4.1 to 4.5 | core input, daemon and saved, N5, N6, N8, send-now.spec | Yes, `/api/ws` |

Untested criteria: none. Gap inside an edge case: F3.

## What was not audited

- Whole-workspace suite, clippy, coverage (disk and scope limits); `structured_backend` was not run.
- cargo-mutants: not installed. No mutants in the web client, the orchestrator or `turn.rs`/`saved_queue.rs`.
- The Playwright suite against the mock, and Firefox and WebKit (SC-007): not run here.
- The end-to-end run used the existing `dist-e2e` export (2026-12-30), older than M3.
- The smell pass was done by one reader, without a second subagent; `queue.test.ts` and the Playwright geometry and
  desk cases were read in part.
- T040 (manual quickstart with the real Claude Code): open, handled by the caller.
