---
feature: 1814-supervisor-watch-recovery
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against
verified_at: 5b864b8d8
behaviors: 13 # no tdd/test-list.md exists; test-bearing tasks of tasks.md used as the behavior list (see "What was not audited")
proven: 2
likely: 6
test_after: 5
no_test: 0
high_smells: 1 # one finding, two locations
criteria_total: 23 # FR-001..FR-016 incl. FR-001a (17) + SC-001..SC-006
criteria_covered: 23 # some test each; 6 only through skill-text greps or fakes, none through real MCP effects
mutation_score: unmeasured # no mutation tool for shell; 10 deliberate mutants on scripts/autopilot/supervisor-recover.sh: 8 caught, 2 survived
mutants_survived: 2 # both boundary mutants, in behaviors marked done (T005, T010)
suite: 445 cases passed, 0 failed, 31s (supervisor-recover 152 + supervisor 293); cargo suite not run (cloud, no mise)
---

# TDD Verification: Supervisor watch loop with recovery (1814)

**Verdict: FAIL.** The M2 behaviors (T009-T016) and the T019 fixture have no recorded red (the cycle log says so itself: one commit, `088525a5c`), and the T019/SC-004 check compares two lists built from the same variable.

This audit was run from a cold subagent-less read of every cited file; the session did not write these tests. The feature has no `tdd/test-list.md`, so the rubric's BLOCKED condition ("no test list") applies in the letter; the audit went ahead against `spec.md` and `tasks.md` as Phase 0 allows, with a weaker ordering verdict.

## Test-first evidence

Behavior list = the tasks that write tests. Evidence from the cycle log, `git log --stat` and a replay.

| Behavior | Class | Evidence |
| --- | --- | --- |
| T001, T003-T007 (M1 classifier cases) | LIKELY | `8aeeb0188` adds only the test file; its message records red "73 of 73 fail"; `c31aa13e0` adds the source. The cycle log has no M1 entry, so the red is not in the log. Not replayed. |
| T009-T012 (M2 record, ladder, deaths, escalation) | TEST_AFTER | Cycle log: "failing cases and implementation landed in one commit (088525a5c), so no separate red commit exists". `088525a5c` touches test, source and ledger together; no red command or output anywhere. |
| T017, T018 (M3 skill cases, narrowed case) | PROVEN | `33dfaa6ef` is test-only; log records 152 cases / 21 failures and 293 / 2. Replayed on a detached worktree of `33dfaa6ef`: 21 and 2, matching. `22930b12f` makes them green. |
| T019 (multi-wake fixture) | TEST_AFTER | Log: "passed at once". Never red, so it pins existing behavior rather than driving new behavior. |

Tasks T002, T008, T013-T016, T020, T021 are implementation; T022 is docs, T023 a run.

What the change did to tests that already existed (`git diff 14c50d2ef..HEAD`, `supervisor.test.sh`, 4 lines):

- `scripts/tests/supervisor.test.sh:176`: case "skill does not unblock or restart a reported run" renamed "skill does not unblock a reported run"; the grep `Never unblock` is unchanged, and two cases are added (`:177-178`) forbidding the old sentence and requiring `*Recover*`. Not weakened: the dropped "restart" prohibition is the intent of FR-001a and has positive replacements. Reported because the name left the old wording.
- Test edits inside green commits: `c31aa13e0` changed two M1 stdin cases (`supervisor-recover.test.sh:67,72`, `bash -c '"$0" < f'` to `'"$0" "$@" < f'`): the red versions could not pass for the right reason; the case was fixed when going green. `22930b12f` changed `:290` expected output `failure` to `Failure` to match the skill text. Both are corrections, not loosening, but the first means those two cases were never red for the intended reason.
- No skipped, excluded or renamed-out-of-filter tests; no threshold or scope lowered.

`tasks.md`: T001-T023 all `[x]`; with no test list there is no `DONE` state to cross-check, so ticks are unverifiable against the list (gap, not a finding).

## Findings

| # | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| 1 | HIGH | SC-004 check is tautological. `wake()` appends `<branch> <action>` to `$ACTS` from the same `${out%% *}` it passes to `recover record`, so "rows equal actions" holds whatever `classify` returns, and `wake()` is a hand copy of the skill's procedure: if `SKILL.md` drifts, this fixture still passes. Should assert literal expected rows per wake (for example sc1 `restart`, sc2 `nudge, interrupt-resume, escalate`), independent of the code path. | `scripts/tests/supervisor-recover.test.sh:307-330, 372-373` |
| 2 | HIGH-class gap (TEST_AFTER) | M2 behaviors T009-T016 were never observed failing; test-after fails the rubric on its own. | `tdd/cycle-log.md` (M2 entry), `088525a5c` |
| 3 | MED | Surviving mutant: grace boundary `-le` to `-lt` not caught; no case at age == Grace. | `scripts/autopilot/supervisor-recover.sh:121`; cases `:105-107` |
| 4 | MED | Surviving mutant: reaction window `last - 60` to `last - 59` not caught; cases sit at 30 s (`:210`) and 1070 s (`:212`), the 60 s edge is unpinned. | `supervisor-recover.sh:144`; cases `supervisor-recover.test.sh:209-213` |
| 5 | MED | Skill behavior (effects, ownership check, watcher, re-read) is graded only by regexes over prose (`has`/`in_order`): implementation coupled to wording (`Failure` vs `failure` already broke once), and it proves the text mentions an effect, not that the skill performs it. Inherent to a markdown skill; the risk is recorded, not fixable in shell. | `supervisor-recover.test.sh:268-298` |
| 6 | MED | Cycle log has no M1 entry and no red command/output for M1. | `tdd/cycle-log.md` |
| 7 | LOW | Duplicated setup: `rs` and `rss` differ only by the default `since`; `cb` wraps `cls` by overriding `--branch`. Command substitutions that run `iv` for its side effect (`:158-159, 238-241`) hide setup inside arguments. | `supervisor-recover.test.sh:16,167,37,166` |

Smell catalogue otherwise clean: every `check` asserts exit code and an anchored output pattern; no empty or skipped tests; no real clock (`--now` injected), network or sleep; no `if`-driven assertions outside the `wake()` fixture helper. Repository style: tests use the shared `scripts/tests/lib/autopilot-fixtures.sh` (`check`, `$S`, `$tmp`), matching `supervisor.test.sh`; the profile's Rust exemplars do not apply to shell tests and the profile's "Shell-script tests" note is followed.

Properties: both suites run in about 15 s each, isolated in a temp dir, deterministic. Failure messages name the case; the `check` helper prints the output pattern.

## Mutation results

No mutation tool applies to shell (the profile's `mutants-diff` is cargo-mutants, Rust only), and cargo/mise are absent in this cloud run, so no tool run. Ten deliberate mutants on `scripts/autopilot/supervisor-recover.sh`, one at a time, each restored byte-for-byte (`cmp` and `git status` clean) and the suites re-run green at the end. This is a sample of 10 decision points, not an exhaustive run.

| Mutant | Behavior | Survived | Judgment |
| --- | --- | --- | --- |
| `:143` idle `-gt DWELL` to `-ge` | T007 | No (1 failure) | Boundary pinned |
| `:131` restart `-lt CAP` to `-le` | T011 | No (4) | Caught |
| `:116` foreign guard dropped | T005 | No (4) | Caught |
| `:58` ladder dwell `-lt` to `-le` | T010 | No (3) | Caught |
| `:148` context cap `-gt` to `-ge` | T007 | No (1) | Boundary pinned |
| `:121` grace `-le` to `-lt` | T005 | Yes | Real gap, finding 3 |
| `:144` window 60 to 59 | T010 | Yes | Real gap (a 1 s boundary, low impact), finding 4 |
| `:31` drop `interrupted_resumable` from dead list | T006 | No (1) | Caught |
| `:115` done guard dropped | T005 | No (3) | Caught |
| `:134` escalate dedup dropped | T011 | No (1) | Caught |

Both survivors are inside behaviors marked done, so the rubric counts them against `FAIL`.

## Traceability

No test-list `traces` column exists; mapping by FR/SC to the test sections of `scripts/tests/supervisor-recover.test.sh` (T = that file).

| Criterion | Tests | End to end |
| --- | --- | --- |
| FR-001, FR-002, FR-008, FR-009 | T `:90-161` | Yes (real `supervisor.sh recover classify`) |
| FR-001a, FR-012, FR-013 (ownership check), FR-016 | T `:268-298` text greps; T `:307-330` fake wake | No: prose greps and a copy of the procedure |
| FR-003, FR-004, FR-007 effects (create_session, nudge, `/clear`) | T `:279-285` text greps | No: effects never exercised |
| FR-004, FR-005, FR-006, FR-007, FR-011 decisions | T `:189-232` | Yes |
| FR-010, FR-014, FR-015 | T `:169-187, 46-56, 57-88` | Yes |
| SC-001..SC-006 | T `:333-373` | Partly: classifier and ledger real, MCP effects faked, SC-004 tautological (finding 1) |

Untested criteria: none by count; the effect half of FR-003/004/007/012/016 has no behavioral test. Tests tracing to nothing: none. The 22 Given/When/Then scenarios of the user stories were not mapped one by one.

## What was not audited

- No `tdd/test-list.md`: behaviors are the 13 test-bearing tasks, not a curated list; `tasks.md` ticks could not be compared with behavior states.
- `cargo test`, coverage and `mise run gate` not run (cloud: no mise, no cargo-nextest); only the two shell suites were run. Other `scripts/tests/*.test.sh` listed in the M3 log (`supervisor-ownership`, `agent-tools-parent-docs`, `documentation-set`, `autopilot`) were not re-run.
- Mutation: no tool; 10 hand mutants on `supervisor-recover.sh` only. `supervisor-ledger.sh` (`sl_intervention_add`), `supervisor.sh` and `SKILL.md` were not mutated.
- The M1 red claim ("73 of 73") was not replayed; the M3 claim was replayed and matches.
- Individual acceptance scenarios (22) and the Edge Cases section not mapped one by one.
- `docs` changes (T022) and `supervisor-watch.sh` not assessed. Performance beyond suite wall time: no criterion.
