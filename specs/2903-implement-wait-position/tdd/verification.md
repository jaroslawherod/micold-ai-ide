---
feature: 2903-implement-wait-position
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: 85ee91e89
behaviors: 7 # test tasks of tasks.md; there is no test list
proven: 0
likely: 2
test_after: 1
order_unverifiable: 4
no_test: 0
high_smells: 0
criteria: 16 scenarios, 13 FRs, 4 SCs
mutation_score: not measured; 13 deliberate mutants, 10 killed, 3 judged equivalent
suite: quoted from the ledger, not rerun
---

# TDD Verification: wait for IMPLEMENT, its position and the go-on event

**Verdict: FAIL.** The end-to-end test T021 landed after the code it covers (`8dd6eefa2`, after `4def62f15`
and `95ca2afc1`), although tasks.md asks for it failing before T006-T010. No HIGH smell and no weakened test.
Editing tests cannot change the order; accepting it is a decision for the user.

## Basis and limits

- There is no `tdd/test-list.md` and no `tdd/cycle-log.md`. The rubric would answer `BLOCKED` for the missing
  list; on the dispatcher's instruction the audit uses the test tasks of tasks.md and `git log --stat`.
- With no cycle log no red output exists. A strict reading of the rubric (no red recorded = `TEST_AFTER`) would
  cover every behavior. Here a test committed together with its source is called `order_unverifiable`.
- `quick` and `--no-tasks`: no mutation, no remediation tasks, tasks.md untouched.
- Files were read with `git show HEAD:` and `git diff origin/main...HEAD`. No build or test was run.

## Suite (ledger autopilot.yml, task M1, `gates`)

- Rust, scoped: "RED on 4 tests, all in code the diff does not touch and not compared with origin/main"
  (`the_directory_is_0700`, `an_adopted_child`, `history_damaged a24`,
  `a_structured_launch_forwards_subagent_text`); clippy and all other tests of core, daemon and orchestrator
  pass (orchestrator 1475).
- Client: "3523 tests in 295 suites passed before the reviews" (Jest ended by hand); board and i18n again: 270.
- e2e: only the 8 new shots of T020, Chromium.

## Test-first evidence

| Behavior | Class | Evidence |
| --- | --- | --- |
| T004, T005 go-on look | LIKELY | `05b4be981` has the tests and a stub `go_on.rs`, message "15+ still failing"; code in `4def62f15` |
| T001 position | order unverifiable | `54c22f6fb`, tests and source together |
| T022, T011 vectors and card text | order unverifiable | `54c22f6fb`, `7763f436a`, together with source |
| T014, T015 plan answer and `whoami` | order unverifiable | `95ca2afc1`, together with source |
| T021 end to end | TEST_AFTER | `8dd6eefa2`, after all the source it covers |
| T020 screenshots | NOT_APPLICABLE | visual check, `b770324d4` |

`4def62f15` also edited the new tests of `05b4be981` (`cancel_task` became `ends` in `go_on.rs`), see finding 3.

## Weakened existing tests

None. Changed assertions in existing tests add `position`; other edits are visibility, shared helpers and one
extracted function (`queue.rs` `retried`). `worker_news.rs` now starts an input driver for every crew.

## Findings

No HIGH.

| # | Severity | Finding | Should assert |
| --- | --- | --- | --- |
| 1 | MED | `go_on_e2e.rs:91-99` waits with `until`, which allows 90 s (`worker_news.rs:47`); SC-001 and US1-1 say 60 s | the line typed and the worker in a turn within 60 s of the close |
| 2 | MED | No test has a window see a position change: `go_on_e2e.rs` has one waiter, the client test pushes a fixed row (`board.test.tsx:589`) (US2-2, FR-004) | with two waiters, after the place frees the subscribed window gets the second row with `position: 1` within 5 s |
| 3 | MED | `go_on.rs:480-494` covers a place left by a held or reported task; none by a cancelled one (spec edge case, T005) | after `cancel_task` of the implementing task, the waiter gets the place and one line |
| 4 | MED | `go_on.rs:198-225` `Rig::second` re-implements the delivery of parked lines (parked unit, deaf, unreachable), so the FR-010 cases pass against that copy; only `queue.rs` and the e2e test run the real one, on the plain path | drive the real `deliver_parked` over the fake directory |
| 5 | LOW | `go_on.rs:490` `contains` accepts repeated lines | `assert_eq!` of the typed list |
| 6 | LOW | `go_on_e2e.rs:103` `assert_ne!(first, next)` proves nothing about the feature | remove |

## Test strength

Deliberate mutants, run by the close unit after the audit; not a full mutation run (`mise run mutants-diff` was not run).
Each was one change, the named suite, then the file restored. Suites: `go_on::` of the orchestrator's integration
tests, `coordination::board` of the core, `coordination::` of the orchestrator's unit tests.

| Mutant | Result |
| --- | --- |
| `unread_go_ons` without `s.acked_at IS NULL` | survived at first (also with `board` and `worker_news`); killed since `a_worker_that_read_its_event_is_told_nothing` has its second case |
| `unread_go_ons` without `t.on_hold_at IS NULL` | survived, judged equivalent: a hold leaves a note with `told` empty, and `covers_move` drops the row for it |
| `unread_go_ons` without `m.to_session = u.session_id` | survived, judged equivalent: `replace_session` moves the unread messages to the new session |
| `unread_go_ons` without `b.cause = $5` | survived, judged equivalent, by reading only: a `phase_open` event carries the number of a planned move |
| `covers_move` never holds | killed |
| `resumed` marks nothing | killed |
| moves made at once are kept | killed |
| a second reminder is allowed | killed |
| a line at the first look | killed |
| position counted from 0 | killed |
| the line of all projects | killed |
| an ask of either step counts | killed |
| `task_state` of a closed task | killed |

## Traceability

| Criterion | Tests | End to end |
| --- | --- | --- |
| US1-1 | `go_on_e2e` | yes (60 s bound not asserted) |
| US1-2 to US1-6 | `go_on.rs` | no, stores and fake directory |
| US2-1 | core `board/tests.rs`, orchestrator `board.rs`, `board.test.tsx` | partly (position 1 only) |
| US2-2 | core `the_next_place_goes_to_the_first`, `board.rs` `plan_answer_names_the_place...` | partly, see finding 2 |
| US2-3, US2-4 | core `board/tests.rs`, `board.test.tsx` | no |
| US3-1, US3-2 | `board.rs`, `mcp_read_tools.rs`, `go_on_e2e` | yes |
| US3-3 to US3-6 | `board.rs`, `coordinator_calls.rs`, `mcp_read_tools.rs` | no |
| FR-001 to FR-003 | core position tests (FR-003 also the existing board tests), `board.rs` | FR-002 yes |
| FR-004, FR-005 | `board.test.tsx`, `screenshots.spec.ts` | partly, see finding 2 |
| FR-006 to FR-008 | `board.rs` (both), `coordinator_calls.rs`, `mcp_read_tools.rs` | FR-006, FR-007 yes |
| FR-009 to FR-012 | `go_on.rs`, `queue.rs`, `go_on_e2e` | FR-009 yes |
| FR-013 | none (user guide text) | no |
| SC-001 to SC-004 | `go_on.rs`, core position tests, `board.rs` | SC-001 partly, see finding 1 |

FR-013 is documentation and is not counted as an untested requirement.

## After the audit

The verdict above is the audit's and stays: the order of the commits cannot change. What the close unit did:

| # | Outcome |
| --- | --- |
| 1 | fixed: `go_on_e2e.rs` asserts 60 s from the close of the first worker to the turn of the next |
| 2 | fixed: `go_on_e2e.rs` has two waiters; a second window gets position 1 for the last one within 5 s |
| 3 | declined: `cancel_task` refuses a started task (`task_running`), so IMPLEMENT has no cancel case; end, hold and report are covered, a plan reported invalid has no go-on case |
| 4 | declined: the real delivery runs in `queue.rs` and `go_on_e2e.rs`; the copy lets the other cases move the clock |
| 5 | fixed: exactly one line for the next worker |
| 6 | fixed: removed |

## What was not audited

- A full mutation run; coverage; Postgres behaviour; quickstart part B.
- Whether the new tests pass at `85ee91e89`: the quoted run predates the later commits.
