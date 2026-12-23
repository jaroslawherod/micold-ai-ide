---
feature: 2814-kanban-phase-capacity
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: 304c41909 # plus the uncommitted fixes in the working tree
behaviors: 25 # test tasks of tasks.md, and the follow-up commit 304c41909
proven: 11
likely: 2
test_after: 12
no_test: 0
high_smells: 0 # smell pass partial, see "What was not audited"
criteria_total: 57 # acceptance scenarios US1 to US6
criteria_covered: 57 # by the tables below, not opened one by one
mutation_score: unmeasured # 6 deliberate mutants, no tool
mutants_survived: 1
suite: "core orchestrator 508/0; daemon orchestrator 941/0, rerun 940/1 (flake); client jest 2359/0 (protocol 426 among them)"
---

# TDD verification: workers manage work as a kanban with phase capacity

**Verdict: FAIL.** A deliberate mutant in `merge_gate.rs` survived: a merge of a commit nobody approved can be recorded
as the approved merge, and no test notices. Separately, 12 of 25 behaviours have no recorded red.

## Test-first evidence

There is no `test-list.md`; a behaviour is a test task. The red commits named exist locally on the branch history.

| Behaviour | Class | Evidence |
| --- | --- | --- |
| T003, T004 | PROVEN | red output in the log; `d99afb5ae` (tests and stubs) before `a8e99ea29`, `f7e1f9be1` |
| T005 | LIKELY | `8deba698c` is the test alone, before `e2b11fdeb`; no output kept |
| T027, T028 | PROVEN | `d152a83c3`, 31 passed and 20 failed |
| T029 to T032 | PROVEN | `afca01fc1`, `30a127927`, red output in the log |
| T033 | PROVEN | jest red at `c75f62983`; the Playwright spec was made red only afterwards |
| T043 | PROVEN | `2acc43603` before `1ac382aa9`; the BLOCKED to TODO row and the generated-board additions were not seen red |
| T047 | PROVEN | `e269170e5`; Playwright red run only after the reviews |
| Follow-ups | LIKELY | `304c41909` (red) precedes the uncommitted fixes; no cycle-log entry, red not re-run here |
| T001, T006 to T010 | TEST_AFTER | no red recorded; T006 to T009 share commits with their code (the log says so) |
| T002, T026, T042 | TEST_AFTER | K1 to K3 were never seen red (no kind locally) |
| T044, T045, T046 | TEST_AFTER | the log: written with or after the code, passed at first run |

The history cannot be improved after the fact. Mutants are what can show that these tests are able to fail.

**Existing tests.** No weakened or skipped test found. Checked the removed lines of the four squashes:
`queue.rs` lost `the_claim_wins_once_…` and `a_transition_bumps_the_version_…` with the API they tested (replacement for
"two starts, one wins": `board.rs::two_starts_at_once_…`; "a linked start is not undone" has no named successor).
`coordinator-journey.spec.ts` expects `working` where it expected `ready for review`, following the changed FR-025;
`ReadyForReview` is still asserted in `messages.rs` and `child_state.rs`. M2 dropped the "until M2" rows.

**Bookkeeping.** T002, T010, T012, T021, T022 and T024 are unticked in `tasks.md` although their files exist and CI ran
their tests green (LOW). The T022 removal of `state` and `cause` from `TaskRow` is done.

## Findings

| # | Severity | Finding | Evidence and fix |
| --- | --- | --- | --- |
| 1 | HIGH | Mutant MD survived: with the "another commit was merged" check gone, all 42 `merge_gate::` tests pass. The mutant sets the approved entry to `Merged`, audits `item.merged … approved` with a commit that was not merged, and counts it as the runtime's merge (FR-047, FR-048, SC-004). The code is correct today. | `crates/micold-daemon/src/orchestrator/merge_gate.rs:575-578`. Add a test: claim at `h1`, a person merges `h2` before the read; assert no result, no `item.merged` entry, the item marked "merged without approval". |
| 2 | MED | FR-005 "record for each move the item, both phases, cause and time": no test reads a `board_moves` row; the only query counts 0 rows after the upgrade. `an_item_goes_through_every_phase_to_done_and_each_move_is_kept` asserts no record despite its name. | `crates/micold-daemon/tests/orchestrator/board.rs:323-357`, `store_migrations.rs:1114-1117`. Assert the rows of one item's path. |
| 3 | MED | Timing-based check: the reader sleeps 500 ms and expects the old state. If the spawned `remove_dependency` has not reached its write by then, the test passes with the two-write bug too. | `crates/micold-daemon/tests/orchestrator/board.rs:1533-1542` |
| 4 | LOW | Wall-clock sleeps: `report_ms` (2 ms, orders a report after a read), and a fixed 10 s before "one question" in K2. | `board.rs:87-89`, `board_sessions.rs:307`, `crates/micold-e2e/tests/coordinator/board.rs:526` |
| 5 | LOW | Flaky, not of this feature: `coordinator_pods` "never two instances" failed in the second full run here. Already a follow-up in `autopilot.yml`, no issue filed. | `crates/micold-daemon/tests/orchestrator/coordinator_pods.rs:976` or `:995` |

## Mutation results

No mutation tool used; deliberate mutants, one at a time, against `micold-core --lib orchestrator::` or `merge_gate::`.

| Mutant | Rule | Caught | By |
| --- | --- | --- | --- |
| MA `decision.rs`: gate ignores a missing slot | FR-019, FR-043 | yes | `a_merge_waits_for_the_dependency_the_slot_and_the_marks` |
| MB `board.rs`: no hold while a merge is under way | FR-042 | yes | `nothing_moves_ends_or_voids_an_item_while_a_merge_is_under_way` |
| MC `board.rs`: order by position before waiting time | FR-008 | yes | `a_slot_goes_to_each_coordinators_best_position_…` |
| MD `merge_gate.rs`: another merged head accepted | FR-047, SC-004 | **no** | finding 1 |
| ME `merge_gate.rs`: no fresh read before the claim | FR-043 | yes | 7 tests of `merge_gate::` |
| MF `board.rs`: a move does not void the approval | FR-042 | yes | `an_approval_is_void_once_the_item_has_to_leave` (core only; `merge_gate::` stayed green) |

Restore: undoing MF my script first put the line back in the wrong one of two `void: None` places. Corrected by hand;
the hash of `git diff` equals the one taken before the first mutant, and the suites ran again afterwards.

## Traceability

| Criteria | Tests | Level |
| --- | --- | --- |
| US1 1 to 8 | core `board/tests.rs`; daemon `board.rs`, `queue.rs`; K1 | service and end to end |
| US2 1 to 7 | `board.test.tsx`, `coordinator-board.spec.ts`, `rtl`, `pseudo`, K1 (5 s) | page against the fake backend, plus the contract |
| US3 1 to 9 | `board/returns.rs`, `board.rs`, `board_sessions.rs`, `coordinator-ci-loop.spec.ts`, K2 | service, page, end to end |
| US4 1 to 22 | `board/approval.rs`, `merge_gate.rs`, `ws_viewer.rs`, `messages.rs`, `coordinator-approval.spec.ts`, K3 | service, page, end to end |
| US5 1 to 5 | `board.rs` plan and label tests, K1 | service; comment-failure retry has no end-to-end test |
| US6 1 to 6 | `kanban.rs`, `validate.rs`, `projectKanbanGroup.test.tsx`, `ws_viewer.rs`, board specs | service and page |
| SC-001, SC-008 | seeded generated boards in `returns.rs` | pure rules |
| SC-010, SC-011 | `store_migrations.rs` (both dialects); three contract readers | service |
| FR-005 (record of moves) | none for the content | finding 2 |

The end-to-end and browser levels do not run the uncommitted fixes. CI evidence read for the merged PRs 2821, 2832, 2847
and 2858: the kind suite `coordinator` passed (K1; K2 from 2832; K3 from 2847), and `web client e2e` passed in Chromium,
Firefox and WebKit on each.

## What was not audited

- The full workspace suite, clippy, and all of `micold-client` and `micold-e2e` in Rust.
- No kind or Playwright run here; their results are CI's, at the PR heads, not at this tree.
- The smell pass was a pattern search (sleeps, weak assertions, conditionals) over the feature's main test files and
  reading of selected tests, not the whole catalogue over about 9,000 lines; `high_smells: 0` covers only that. No
  fresh-context reviewer was available.
- Traceability maps scenarios to files and suites; most single claims were not opened and verified.
- Mutation covers 6 rules in 3 files. `board_sessions.rs`, `db/board.rs`, `queue.rs`, `pr_monitor.rs` and the client had none.
- Coverage (`mise run coverage-diff`) and `cargo mutants` were not run; performance was not assessed.
- No remediation tasks were appended (`--no-tasks`).

## After the audit

Written by the close-out unit, not by the auditor; the verdict above stays, as history cannot be written again.

- Finding 1: closed, `a_merge_of_another_commit_under_the_claim_is_not_the_approved_one`. The mutant MD fails it.
- Finding 2: closed, the path of an item is asserted row by row; a mutant of the stored time fails it.
- Finding 3: reduced, not closed: the two threads start together, and the reader still waits 500 ms.
- Findings 4 and 5: left. The flaky test of `coordinator_pods` is in the ledger's follow-ups.
- Bookkeeping: the six tasks are ticked with the CI runs that prove them in `autopilot.yml`; the cycle log has the follow-ups.
- The fixes that were uncommitted during the audit are committed on this branch as they were audited.
