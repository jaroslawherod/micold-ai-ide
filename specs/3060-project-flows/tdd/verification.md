---
feature: 3060-project-flows
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: bc27a3096
behaviors: 14 # behaviour groups taken from the cycle log; there is no test-list.md
proven: 7
likely: 0
test_after: 7
no_test: 0
high_smells: 1
criteria_total: 48 # acceptance scenarios of spec.md
criteria_covered: 48 # by test name and comment; not each body read
mutation_score: null # no mutation tool run; 8 of 8 deliberate mutants caught
mutants_survived: 0
suite: "flow 193 run, 1 skipped, 0 failed, 119s; orchestrator flow_ and merge_gate::the_unit_of_every 54 passed, 1 ignored, 133s"
---

# TDD Verification: Other projects can use the flow

**Verdict: FAIL.** Seven of 14 behaviour groups have no red from before their code (start, card, launch, hand-off driver
and most of M4b among them). Nothing sampled shows the tests to be weak: all 8 deliberate mutants were caught.

This is the weaker audit: there is no `tdd/test-list.md`, so behaviour groups come from `cycle-log.md` and criteria from
`spec.md`.

## Test-first evidence

Order was checked against the branch heads of PRs 3077, 3134 and 3188, fetched from GitHub. Tests and code mostly share a
commit, so where a group is PROVEN the red itself rests on the log.

| Group (tasks) | Class | Evidence |
| --- | --- | --- |
| M1a images and CI (T001-T011) | TEST_AFTER | log: reds "re-observed"; T008 has none |
| M1b files, combine, commands (T013-T020) | PROVEN | import errors recorded; `e49b7fde1` |
| M1c runner (T022-T028) | PROVEN | red against a stub; `ac25c01e1` |
| M1d pack, action, release (T030-T034) | PROVEN | red recorded; `ece7acd24` |
| M2a start (T036-T045) | TEST_AFTER | log: written after most of the program; `c19b0251e` |
| M2b card (T047-T050) | TEST_AFTER | T049 built in M2a, reds made by removing code; `1a647623a` |
| M3a launch (T052-T057) | TEST_AFTER | log: all reds after the program; `8dcbfffd7` |
| M3b words (T059-T063) | PROVEN | T059, T060, T062 red first; the unit tests of T063 are partly after |
| M3c end to end (T066-T068) | TEST_AFTER | tests of behaviour already built |
| M4a hand-off rules (T070) | PROVEN | 8 of 10 red on a stub |
| M4a hand-off driver (T071-T074) | TEST_AFTER | log says so; `9b8f23631` |
| M4b rules (T078, pod rules of T081) | PROVEN | compile failure and 3 red core tests |
| M4b messages, person's session (T079, T080, rest of T081) | TEST_AFTER | D102; `2142e030c` |
| Review fixes of M1 to M4 | PROVEN | M4b and M4 reds have commits of their own: `f1e271a46`, `fa9da5f95`, `269f73f58`, `2cb7d3fd2` |

D102 discloses the M4b case. The cycle log discloses M2a, M3a and M4a; no ledger decision was found for them.

## Findings

| # | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| 1 | HIGH (TDD order) | The seven TEST_AFTER groups above. History cannot supply the red now | table above |
| 2 | HIGH (vacuous assertion) | Asserts the worker's prompt holds the tool command **or** the word `tool`, so it passes without the command. It should assert the one text the prompt really carries for that step. Later asserts in the same test still run the step | `crates/micold-orchestrator/tests/orchestrator/flow_worker.rs:375` |
| 3 | MED (existing tests loosened) | `assert_eq!(bindings(&cluster), others)` became `bindings(&cluster).is_subset(&others)`, also in two waits. A lost binding of another worker now passes. The reason given (an earlier case's worker may still stop) is sound, and no new binding is still required | `crates/micold-e2e/tests/coordinator/board.rs` (`273fd2a47`) |
| 4 | LOW (existing test loosened) | `next.starts_with(method)` became `next.contains(method)`; the text is now part of a step | `crates/micold-orchestrator/tests/hold_and_first/auto_fix_e2e.rs` (`37e10c28d`) |
| 5 | MED (sleepy) | Fixed sleeps before asserting that nothing happened, or to wait for a look. A slow machine can pass them without the look having happened | `flow_hand_off.rs:127`, `:278`, `:492`; `flow_start.rs:750` |

Other changes to existing tests follow the spec and are not counted as weakening: a silent GitHub now refuses a start
(FR-023), a Done unit stays until its hand-off (FR-030), the Handoff section left the worker prompts (T075), and the
temporary `hand-off cannot be changed yet` cases went with the rule (T062). The `gh` assert moved to
`crates/micold-e2e/src/trackers/gh.rs`. No added skip was found in the flow tests beyond the browser case
(`#[ignore]`, `test.skip` without a real orchestrator) and two platform or root conditions in `flow/tests`.

`tasks.md` has T001 to T082 ticked. There are no behaviour ids to check the ticks against.

## Mutation results

Deliberate mutants, one at a time, each restored; `git status` was clean afterwards and the orchestrator tests passed
again (54 passed, 1 ignored). No `cargo-mutants` run.

| Mutant | Caught by |
| --- | --- |
| `combine.py`: a skip of an unskippable action accepted | `test_mistakes` rows |
| `runner.py`: a step stops after the 4th failure, not the 3rd | 7 tests |
| `runner.py`: a review's verdict counts although files changed | 8 tests |
| `runner.py`: uncommitted files do not revoke a passed check | `test_a_file_that_is_not_committed` |
| `runner.py`: label condition ignored | 2 tests of `Conditions` |
| `runner.py`: no stop after 3 changes after passing | `test_the_third_time` |
| `merge_gate.rs` `clear_away`: a Done unit closed despite its hand-off | `the_unit_of_every_item_that_is_done_is_closed`, `the_worker_settles_the_issue_...` |
| `start_task.rs` `fixed_flow`: first repository read instead of the harness | `only_the_files_of_the_harness_repository_make_the_flow` |

## Traceability

### Acceptance lines of issue #3060

| Line | End-to-end test | Note |
| --- | --- | --- |
| Own review with model, effort, tools, instructions; replaced check; added step | `flow_worker::a_project_with_its_own_steps_runs_them_in_the_order_of_its_files`; kind `flow::f1_...` | the first compares all four on `--agents` with a scripted worker |
| Branch edit of flow, step or skill changes nothing | `flow_worker::nothing_on_the_branch_or_merged_later_changes_the_flow_of_a_worker_that_runs` | |
| Running task keeps its rules | the same; `flow_worker::another_harness_repository_leaves_a_running_worker_its_flow` | |
| No files, still issue to merged PR | `flow_worker::a_project_without_files_goes_from_its_issue_to_the_merge_by_the_preset` | |
| Mistake or missing MCP server stops the start, card says where and why | `flow_start::every_mistake_refuses_a_start_with_the_text_of_the_check`, `a_client_has_the_reason_of_a_refused_start_until_one_succeeds`; `flow_refusal_e2e::a_refused_start_shows_its_mistakes_in_the_browser` | the browser case was not run here |
| Same check on a developer machine and in CI | `scripts/tests/flow.test.sh` (packed file, and the steps of `flow/action.yml`) | not run here; no run in a foreign project's CI |
| Harness repository's files apply | `flow_start::only_the_files_of_the_harness_repository_make_the_flow` | |
| Worker checks acceptance lines and closes the issue | `flow_hand_off::the_worker_settles_the_issue_after_the_merge_and_then_its_pod_goes`; kind `flow::f1_...` | in the first, the test itself marks the issue closed; only `f1` shows a comment and close by the worker's tools, and it was not run here |
| Tests: non-Rust project, branch edit, no files | the three `flow_worker` tests above; kind `flow::f1_...` | |

No acceptance line is without an end-to-end test.

### Acceptance scenarios of spec.md

| Scenarios | Tests |
| --- | --- |
| US1.1-1.6 | `flow_worker` (preset run, not-ready) |
| US2.1-2.12 | `flow_worker` (own steps, told once), `flow/tests/runner`, `test_combine.py`, `flow_hand_off` (2.11) |
| US3.1-3.4 | `flow_worker` (branch edit), `flow_hand_off` (3.4) |
| US4.1-4.6 | `flow_start`, `test_mistakes.py` |
| US5.1-5.5 | `test_cli.py`, `flow.test.sh` |
| US6.1-6.11 | `flow_hand_off`, `board_sessions::hand_off`, core `hand_off.rs` |
| US7.1-7.4 | `flow_start` (harness), `flow_worker` (harness chosen while running) |

Every scenario has a test. The functional requirements were not mapped one by one. No direct test was looked for or
found for FR-010 (files cannot change approval or merge; only unknown keys being mistakes guards it) or FR-037 (guide
content).

## What was not audited

- The whole workspace suite, `scripts/tests/*.test.sh`, core, daemon and client tests, Playwright, and every kind case
  (`f1` included). Kind results in the ledger (run 52617806052) were not verified.
- The smell pass was targeted (patterns and selected tests out of about 7,500 lines), by one reader with no subagent.
  `high_smells: 1` is a lower bound.
- Mutation: no tool; 8 hand mutants, none in the daemon, core, client or card.
- Coverage, performance beyond SC-008's test, and the T047 visual pass.
- Test-to-scenario mapping rests on names and comments except for the tests quoted above.

## After the audit (close unit)

The report above is as the audit wrote it. What became of its findings:

| # | Outcome |
|---|---|
| 1 | Stands, as decision D110: history cannot supply the red. The cycle log has reds made after the fact for these groups, by switching the behaviour off (T008 has none); the close PR says so |
| 2 | Fixed: the assertion is removed. A prompt never holds the command, for `micold-flow next` gives it. The same test asserts the frozen `tool.sh` and what the step printed (`tool: first`) |
| 3 | Kept: a worker that an earlier case left may stop meanwhile. The rule that no new worker runs is still asserted. The finding's "also in two waits" is wrong: the change is in two assertions (`coordinator/board.rs:426`, `:517`) and one wait (`:650`) |
| 4 | Kept: the text is part of a step now, and the test also asserts that a step is given (`micold-flow`) |
| 5 | Kept: three of the four waits precede an assertion that nothing happened, which no condition can replace; the fourth (`flow_hand_off.rs:492`) is a poll with a bound |

`scripts/tests/flow.test.sh` ran after the audit and passed. The kind case `flow::f1_…` passed in CI run 52617806052 on `adf131e90`, the merged head of PR #3188, and with it the comment and the
closing of the issue by the worker's own tools.
