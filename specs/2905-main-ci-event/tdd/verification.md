---
feature: 2905-main-ci-event
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against; no override exists
verified_at: c5fe28a64
behaviors: 11
proven: 8
likely: 2
test_after: 1
no_test: 0
high_smells: 0
criteria_total: 22 # acceptance scenarios of spec.md; FRs are listed separately
criteria_covered: 22
mutation_score: unmeasured # 8 of 8 deliberate mutants caught, core/main_ci.rs only
mutants_survived: 0
suite: 70 passed, 0 failed (four feature suites; full workspace is CI's)
---

# TDD Verification: The coordinator is told when CI on main fails

**Verdict: FAIL.** U2 (the fake GitHub) is test-after: the cycle log records no red before the code
(`tdd/cycle-log.md:15`). Besides that, the FR-008 rule for a changed default branch has no test.

Short paths: `core` = `crates/micold-core/src/coordination/main_ci.rs`, `watch` =
`crates/micold-orchestrator/src/coordination/main_ci_watch.rs`, `orch-tests` =
`crates/micold-orchestrator/tests/orchestrator/main_ci.rs`, `e2e` = `crates/micold-orchestrator/tests/main_ci.rs`,
`fake` = `crates/micold-e2e/src/trackers/fake_github_runs.rs`.

The runs used here (suites and mutants) were made by an earlier auditor session at the same HEAD; this session read
their output and ran nothing.

## Test-first evidence

| Behavior | Class      | Evidence                                                                                            |
| -------- | ---------- | --------------------------------------------------------------------------------------------------- |
| A1       | PROVEN     | cycle 5 red; `2ef800f96` adds `e2e`, `f8965a99f` starts `watch`                                     |
| A2       | PROVEN     | cycle 6 red (2 events instead of 1); tests in `f8965a99f`, source in `ad3066fce`                    |
| A3       | PROVEN     | cycle 6 red; same commits                                                                           |
| U1       | PROVEN     | cycle 1 red (`no such table: main_ci`); test and store in `47bb30a69`                               |
| U2       | TEST_AFTER | cycle 2: tests and fake written together; only a later unwiring of the routes made one test fail    |
| U3       | PROVEN     | cycle 3 red (`next` asks nothing); test and source in `47bb30a69`                                   |
| U4       | LIKELY     | cycle 4 red; tests and watcher both enter in the merge commit `03ae0d355`                           |
| U5       | LIKELY     | cycle 4 red; same merge commit                                                                      |
| U6       | PROVEN     | cycle 6 red (21 passed, 10 failed); tests in `f8965a99f`, source in `ad3066fce`                     |
| U7       | PROVEN     | cycle 6 red (17 passed, 5 failed); same commits (see finding 8)                                     |
| U8       | PROVEN     | cycle 6 red; same commits                                                                           |

No test that existed before the feature was weakened or skipped: the only change to one is a visibility change of
`LogBuffer` in `tests/orchestrator/ws_settings.rs`. Within the feature, `ad3066fce` and `cc9ec7ff5` changed
expectations in `core` together with the code (no second event for a told failure; a run whose job list is gone stays
seen). Both follow a stated behavior and assert at least as much as before.

`tasks.md` against `tdd/test-list.md`: every test task (T002, T006, T007, T009, T010, T012, T014, T015, T016, T018,
T019) has a behavior id marked `DONE`. All of them have tests, except one item of T007 (finding 2).

## Findings

| #   | Severity | Finding | Evidence |
| --- | -------- | ------- | -------- |
| 1   | HIGH     | U2 is test-after. The fake is a double that every orchestrator and end-to-end test stands on | `tdd/cycle-log.md:15` |
| 2   | HIGH     | Untested requirement: "When another branch becomes the default branch, what is known of the repository MUST begin anew" (FR-008, and its edge case). The scripted GitHub only ever answers `main`, and no core test changes the branch, although T007 lists "a changed default branch" and is ticked. By reading the tests, removing the reset would pass them all (not run as a mutant) | `watch:283-286`, `orch-tests:232-234`, `tasks.md:53` |
| 3   | MED      | FR-011 "wake" is not asserted. `orch-tests` checks that `cycle_once` returns a pointer and the end-to-end test only reads the inbox. Nothing would fail if the delivery of the pointers were dropped (by reading, not run) | `watch:534`, `orch-tests:426-435`, `e2e:181-184` |
| 4   | MED      | Behavior from review A has no red: the clock-set-back guard has no test at all; the workflow's file name and the no-second-request for a gone job list got their tests in the same commit, with no red logged (cycle 7 covers only the later ref case) | `cc9ec7ff5`; `watch:583-584`; `core:1421-1429`, `core:1565-1591` |
| 5   | MED      | Several scenarios reach no real entry point, only the pure state machine over a hand-built GitHub: US1.5, US1.8, US2.7, US3.3 to US3.7 (US3.2 too). The fake also gives no `display_title` or `path`, so the naming by file is never exercised above `core`. T007 speaks of recorded answers; the answers are all hand-built | `core:951-1054`, `fake:114-121` |
| 6   | MED      | Core tests assert internal state (`seen`, `live`, `unread`), so a refactoring of the state breaks them | `core:1216`, `core:1241`, `core:1314-1315`, `core:1393-1394`, `core:1408`, `core:1427`, `core:1434` |
| 7   | MED      | Eager tests: several behaviors in one test, so one failure hides the later ones | `core:1777-1800`, `orch-tests:565-601`, `orch-tests:707-730` |
| 8   | LOW      | The log gives pass and fail counts for cycles 3, 4 and most of 6, not why each test failed. `pointer_again` was already called before the red of cycle 6, so the two pointer tests of U7 may have failed for the duplicate event, not for the pointer behavior | `tdd/cycle-log.md:21,27,40-41` |
| 9   | LOW      | About 550 lines of the watcher and 580 of its tests were committed inside a merge commit, where a review of the non-merge commits does not see them | `03ae0d355` |
| 10  | LOW      | An assertion of the test helper (`assert!(stored \|\| new.is_empty())`) was removed while the feature was built; nothing now ties `stored` to the pointers | `f8965a99f`; `orch-tests:381` |
| 11  | LOW      | The 60 seconds of FR-004 and SC-001 rest on the 40 s cadence test; the end-to-end test runs with 1 s cycles and waits up to 60 s | `e2e:56`, `e2e:162`, `orch-tests:814-837` |

No HIGH smell from the catalogue was found. The loops and branches in the tests are tables or guarded walks in which
every run asserts.

## Mutation results

No mutation tool was run. 8 deliberate mutants, one at a time, in `core` only, each with
`cargo test -p micold-core --lib coordination::main_ci`; the file was restored after each and the restored run was
32 passed. Sample: U3, U6, U8.

| Mutant | Behavior | Survived | Judgment |
| ------ | -------- | -------- | -------- |
| M1 told jobs replaced, not united | U6 | No | 4 fail, among them `a_told_job_that_fails_again_before_the_recovery_is_not_told` |
| M2 recovery on any passed told job | U8 | No | 4 fail, among them `all_broken_jobs_have_to_pass_in_whatever_run` |
| M3 `cancelled` run counts as failed | U3 | No | `runs_that_are_none_of_the_branch_or_have_no_result_change_nothing` and 2 more |
| M4 older run overwrites a newer result | U3 | No | `an_older_run_that_ends_later_counts_for_what_the_newer_one_did_not_run` and 5 more |
| M5 passed runs' jobs not on the spare share | U3, U5 | No | `nothing_is_told_before_the_lists_and_the_jobs_that_matter_are_read` |
| M6 settled ignores unread urgent jobs | U3 | No | the same test, which is the one for this rule |
| M7 same attempt taken again | U3 | No | `a_deleted_run_is_forgotten_and_its_job_stays_broken` and 3 more |
| M8 old broken job pruned | U6 | No | `results_that_no_event_needs_are_dropped_after_thirty_days` |

## Traceability

The test list has no `traces` column; the mapping is this audit's.

| Criterion | Tests | End to end |
| --------- | ----- | ---------- |
| US1.1 | A1; `one_cycle_tells_the_coordinator_of_a_failed_run_and_wakes_it`; `a_failed_run_is_told_with_its_run_commit_and_jobs` | Yes (waking: finding 3) |
| US1.2 | `one_cycle_...` (first cycle), `the_first_read_...` (core) | Yes (A1's first read) |
| US1.3 | `another_workflow_has_its_own_event`; A2 (CI and Docs) | Yes |
| US1.4 | `runs_that_are_none_of_the_branch_...`, `a_failed_run_is_told_...` (waits, runs) | No |
| US1.5 | `runs_that_are_none_of_the_branch_...` (a `pull_request` run); PR events: the existing PR tests, not run here | No |
| US1.6 | `each_coordinator_with_the_project_is_told_and_no_other` | cycle level |
| US1.7 | `a_stopped_coordinator_is_told_when_it_runs_again` | cycle level |
| US1.8 | `an_older_run_that_ends_later_...` | No |
| US2.1 | `the_same_failure_is_told_once`, `a_restart_tells_nothing_again_...` | Yes |
| US2.2 | `a_restart_tells_nothing_again_and_still_tells_the_recovery` | cycle level |
| US2.3 | `the_same_failure_is_told_once`; A2 | Yes |
| US2.4 | `the_same_failure_is_told_once` (newer runs), `the_same_failure_after_an_outage_...` | cycle level |
| US2.5 | `the_same_failure_after_an_outage_is_not_told_again` | cycle level |
| US2.6 | `a_job_that_newly_breaks_...`; `a_run_that_breaks_more_when_started_again_has_two_events` | cycle level |
| US2.7 | `a_told_job_that_fails_again_before_the_recovery_is_not_told` | No |
| US3.1 | `a_newer_run_that_passes_ends_the_failure`; A3 | Yes |
| US3.2 | `the_failed_run_that_passes_when_started_again_ends_the_failure` | No |
| US3.3 | `what_does_not_pass_the_broken_job_ends_nothing` | No |
| US3.4 | `the_failed_run_that_passes_when_started_again_...` (the older run) | No |
| US3.5 | `what_does_not_pass_the_broken_job_ends_nothing` | No |
| US3.6 | `a_newer_run_that_passes_ends_the_failure` (later failure) | No |
| US3.7 | `a_failure_that_was_not_told_has_no_end_to_tell` | No |

| FR | Tests | Note |
| -- | ----- | ---- |
| 001 | A1, `a_project_that_is_not_selected_any_more_gives_nothing` | covered |
| 002, 003 | U3, U6, U8, A1, A3 | covered |
| 004 | `the_distances_hold_over_a_restart` | finding 11 |
| 005 | `a_failed_run_is_told_...`, `an_event_names_twenty_jobs_...`, `a_newer_run_that_passes_...` | covered |
| 006, 007 | U6, U7, A2 | covered |
| 008 | U3 core tests | changed default branch untested (finding 2) |
| 009 | `a_repository_that_cannot_be_read_...`, `a_state_that_cannot_be_read_...` | covered |
| 010 | U4 tests | covered |
| 011 | `one_cycle_...` | waking partly (finding 3) |
| 012 | the `meaning` assertions in core | covered |
| 013 | `at_most_300_requests_...`, `a_time_is_saved_before_...`, `jobs_of_passed_runs_...`, the two-token tests | covered |
| 014 | existing `pr_monitors` and `merge_gate` tests | not run here; CI |
| 015 | none; `docs/user-guide/{agent-tools,coordinators,projects}.md` name both events and the permissions (read) | documentation |

Untested criteria: none among the 22 scenarios; one clause of FR-008. Tests tracing to nothing: none.

## What was not audited

- No mutant on the store and watch code (`main_ci_store.rs`, `main_ci_watch.rs`) or on the fake. Their test strength is
  unmeasured.
- The full workspace suite is CI's. Only these ran: core `coordination::main_ci` 32, orchestrator `main_ci::` 22,
  orchestrator `--test main_ci` 1, e2e `fake_github` 15.
- PostgreSQL was not run (`MICOLD_TEST_POSTGRES_URL` unset): the dialect tests ran on SQLite only.
- No coverage measurement.
- The known open item: the ledger's `escalation` (review A F1), a run that a job's time limit ends as `cancelled`.
  It is with the user and is not a finding here.
- `tasks.md` was not changed (`--no-tasks`): no remediation tasks were appended.

## After the audit

Written by the close unit, not by the auditor; the verdict above stays as it was given.

- **Finding 2**: closed. `a_new_default_branch_begins_anew` (`orch-tests`) fails when `read_branch` keeps the old state.
- **Finding 4**: closed for a cycle. `a_clock_that_was_set_back_does_not_stop_the_reading` fails without the
  `last > now` of `due`. The guard of the same kind in the loop of `watch` (`watch:583-584`) still has no test.
  The file name of a workflow and the gone job list have their tests in `core`; their missing red cannot be made good.
- **Finding 1** cannot be made good: a red run that was not made before the code cannot be added. The two routes of
  the fake were unwired afterwards and one test failed (cycle 2). It alone keeps the verdict at FAIL.
- **Finding 3** is open: the session of the end-to-end test has no process, so nothing can be typed into it. The
  pointers go through `deliver_or_park`, as those of the other events do.
- **Findings 5 to 11** are left as they are: they are about how the tests are built, not about a behavior without one.
