---
feature: 2816-session-github-access
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: 6e84a42ea
behaviors: 24 # test tasks of tasks.md; there is no test-list.md
proven: 4
likely: 14
test_after: 6
no_test: 0
high_smells: 1 # finding 2
criteria_total: 30 # acceptance scenarios US1 to US5
criteria_covered: 29 # US4.3 holds on the overview only, finding 1
mutation_score: unmeasured # 16 deliberate mutants, no tool
mutants_survived: 4 # one judged equivalent
suite: "at 6e84a42ea: the feature's tests of core 90/0, daemon mcp 300/0, orchestrator 782/0, secret_mask 10/0, e2e lib 9/0"
---

# TDD verification: GitHub access and git identity for workers and coordinators

**Verdict: FAIL**, at 6e84a42ea; M3 closed findings 1 to 5 afterwards ([After M3](#after-m3)). The confirmation of a coordinator's issue write is not shown on the coordinator's own page, and no test looks there.
Three gaps in otherwise strong tests and six groups of tests written after their code come on top.

The auditor is the close unit. It did not write the code or the tests, but no second reader checked this report.

## Test-first evidence

A behaviour is a test task. Red and green runs are gates in [the ledger](../autopilot.yml); the commits are on the pull requests' heads (#2841, #2880), as main has one squash per milestone.

| Behaviour | Class | Evidence |
|---|---|---|
| T031, T032, T047, T057 (kind) | PROVEN | CI runs 51415628762 and 51428141353 failed on commits that hold the tests and not the code, each for the missing behaviour |
| T005, T006, T007, T011 | LIKELY | red by assertion in `phase-2-red`; tests and code share the commit `67e20b435` |
| T013 | LIKELY | cases (a) and (c) red in `red-run-kind-2`; (b) and (d) red in daemon tests only |
| T015, T018 | LIKELY | seen red with parts of the finished code taken out (`phase-3-red`, `phase-3-tests-2`) |
| T019, T030, T033, T036, T048, T049, T058 | LIKELY | red recorded in `phase-3-tests-2`, `T030-red-green`, `workspace-access`, `secret-mask`, `issue-tools`, `issue-confirmation-client`; tests and code share a commit. T033's code came first (D30) |
| T003, T014 (kind) | TEST_AFTER | their red runs were spoiled by the suite's own setup, as tasks.md says |
| T016, T017 | TEST_AFTER | not seen red; mutants C and D now fail T016 |
| T034, T035 | TEST_AFTER | the order slip in `T034-T035-red`; red since with code taken out, and mutants M to P |

The history cannot be improved. The mutants show that the tests can fail.

**Existing tests.** The assertions the two squashes removed were read: version pins, helpers that moved to `rig.rs`, the `several_repositories` refusal that M2 replaces, and one message reworded in `ws_session_token.rs`. None is weaker, none is skipped.

## Findings

| # | Severity | Finding | Evidence and fix |
|---|---|---|---|
| 1 | HIGH | **Behaviour is missing.** The confirmation dialog is part of the overview's shell, so on `/coordinator` (where the user talks to the coordinator) and on `/settings` it never shows. The coordinator is told *pending* and the user sees nothing until they go back; after 11 minutes the request is gone. FR-007 and US4.3, and the user guide's "every open window shows a dialog", do not hold there. The same is true of every other agent request (#2284). | `apps/client/src/features/shell/AppShell.tsx:160`, `apps/client/app/(app)/coordinator.tsx`, `settings.tsx`. Probe in Chromium on the mock: dialogs on the page 0, after Back 1, on both pages. The tests mount `ConfirmationHost` alone or stay on the overview. M3 (T061, T062) |
| 2 | HIGH | A vacuous assertion: "once it has its own the old one's is gone" also holds with the clean-up removed, because the draft it asks about was sent before and never confirmed as heard. Mutant I survived. Low risk: an approval names its session, and a session id is not used again. | `crates/micold-daemon/tests/orchestrator/issues.rs`, last assertion of `an_allow_covers_the_sessions_later_writes_to_the_repository_and_nothing_else`; ask about a draft not used before. T063 |
| 3 | MED | No test cuts a token between two masking passes of one file. Mutant F survived: a value whose first half was in the file at one turn's end, and the rest by the next, would stay readable. The code is right. | `crates/micold-daemon/src/secrets.rs`, `mask_in_place`. T063 |
| 4 | MED | No test of the 1 MiB limit on an issue's comments, which the contract and the guide state. Mutant H survived. | `crates/micold-daemon/src/orchestrator/issues.rs`, `get`. T063 |
| 5 | LOW | `a_terminal_that_hangs_up_tells_the_cli` waits without a limit: when the behaviour is broken it hangs instead of failing (mutant N). | `crates/micold-daemon/tests/orchestrator/workspace_peers.rs`. T063 |
| 6 | LOW | Fixed sleeps before a check that nothing happened (300 and 400 ms). They can hide a fault, not raise a false alarm. | `secret_mask.rs`, `workspace_peers.rs`; left |

## Mutation results

One at a time, each restored; `git status` of `crates/` was clean after the last, and the suites ran again green (orchestrator 779, `secret_mask` 10, `mcp::peer` 5, core 65).

| Mutant | Rule | Caught | By |
|---|---|---|---|
| A: an author of a daemon that cannot take the work counts | FR-022 | yes | `the_author_of_a_daemon_counts_when_…` |
| B: a repository without a token is left out of the check | FR-008 | yes | `a_start_names_the_repository_that_has_no_token` |
| C: GitHub hides the repository, read as "not verified" | FR-012 | yes | `githubs_answer_is_present_missing_or_no_verdict` |
| D: no time limit on GitHub's answers | FR-012 | yes | two tests of `access_github` |
| E: a reported file outside the CLI's directory is masked | FR-017 | yes | `a_subagents_file_is_masked_when_it_stops_…` |
| F: a value cut by two passes is missed | FR-017 | **no** | finding 3 |
| G: an unanswered draft goes out under the approval | FR-023 | yes | `a_write_whose_answer_the_daemon_never_had_asks_again` |
| H: no limit on the size of the comments | contract | **no** | finding 4 |
| I: approvals of an earlier session stay | FR-007 | **no** | finding 2 |
| J: the old refusal stays after a start | FR-010 | yes | `the_board_keeps_the_reason_of_the_last_refused_start_only` |
| K: a daemon without `workspace-access/1` gets a workspace | — | no | equivalent: placement offers no daemon of another version, and one of this version has it |
| L: an issue tool waits 20 s only | FR-012 | yes | `an_issue_tool_waits_for_githubs_answer` |
| M: a git child is not registered | FR-003 | yes | two tests of `workspace_peers` |
| N: the wrapper keeps the hang-up to itself | R7 | hangs | finding 5; stopped after 16 minutes |
| O: a CLI outlives its wrapper | R7 | yes | `a_cli_does_not_outlive_its_wrapper` |
| P: a signal becomes a clean exit | R7 | yes | `a_cli_s_exit_status_and_signal_are_the_session_s` |

C, D, L, M, N, O and P cover code whose tests the ledger lists as not seen red.

## Traceability

Kind tests are those of the suite `access`. All 13 passed on the merge commit 6e84a42ea (CI run 51538463949: 11 in the job *core*, the 2 of the full set in *tokens2*).

| Criteria | Kind test | Others |
|---|---|---|
| US1.1, US1.2; FR-001, FR-004 | `worker::a_worker_commits_merges_pushes_and_uses_gh_with_no_setup` | `access_start` |
| US1.3; FR-002 | `repos::a_worker_over_two_repositories_uses_each_ones_own_token` | `workspace_access`, `workspace_socket` |
| US1.4, US2.8; FR-022 | `refusal::with_no_author_on_the_project_every_worker_goes_to_the_daemon_that_has_one` | `access_gate`, `placement`, `git_author_fact` |
| US2.1 to US2.3, US2.5; FR-008 to FR-010 | `refusal::a_start_with_no_token_or_no_author_is_refused_until_both_are_saved` | `access_gate` |
| US2.9, US2.10; FR-012 | `refusal::a_token_github_rejects_is_refused_and_a_silent_github_is_not` | `access_github` |
| US2.4; FR-011 | the refusal tests ask it too | `access_start`, `access_placement`, `mcp_start_capacity` |
| US2.7 | none | `access_gate`, `access_placement` |
| US2.6; FR-018 | none | `board.test.tsx`, `coordinator-board.spec.ts` in three browsers |
| US3.1, US3.2; FR-013, FR-014 | `restart::a_workers_access_outlives_its_daemons_pod_and_volume` | `workspace_access` |
| US3.3 | `repos::…`, `issues::a_coordinators_commits_and_issue_tools_outlive_a_restart` | `workspace_access` |
| US4.1, US4.3, US4.4, US4.7 to US4.9; FR-006, FR-007 | the three tests of `issues` | `issues.rs`, `mcp_issue_writes`, `issueConfirmation.test.tsx`, `issue-confirmation.spec.ts`; the page is finding 1 |
| US4.2, US4.5; FR-023 | US4.5 in `issues::a_coordinator_finds_…` | `issues.rs` |
| US4.6; FR-005 | `issues::a_coordinators_commits_and_issue_tools_outlive_a_restart` | `a_session_in_a_state_area_has_the_runtimes_author_on_every_spawn` |
| US5.1, US5.3; FR-015 to FR-017 | the two record tests of `secrecy` | `secret_mask`, `secrecy.rs`, core `secret_mask` |
| US5.2; FR-003 | `secrecy::two_projects_on_one_daemon_never_get_each_others_token` | `workspace_peers`, core `socket_peers` |
| US5.4 | `issues::a_coordinator_finds_…` | `issues.rs` |
| FR-020, negative control | `refusal::a_users_session_starts_with_no_access_and_the_checks_fail_in_it` | — |
| SC-006 | none | needs a model; not shown (see quickstart) |

## What was not audited

- The full workspace suite and clippy here; CI ran them on the merge commit. No kind here.
- Smells: the daemon's and the client's test files of the feature were read; the kind tests were read in part and otherwise by their assertions.
- Mutants cover 16 rules. The client, `hooks.rs` and the event mask had none.
- Coverage, `cargo mutants` and performance.
- Nobody ran a coordinator with a signed-in Claude.

## After M3

Recorded by the close unit on 2026-12-24 from the ledger's gates and M3's reviews. The audit was not run again, so the frontmatter and the tables above describe 6e84a42ea. M3 merged as 1ddcb3079 (#2926).

| Finding | State | Evidence |
|---|---|---|
| 1, the dialog on the overview only | resolved | `ConfirmationHost` is mounted in `apps/client/app/(app)/_layout.tsx`; `issue-confirmation.spec.ts`, seen red (`M3-T061`), green in the PR's Chromium job. US4.3 and FR-007 hold on every signed-in page |
| 2, vacuous assertion | resolved | mutant I fails the test (`M3-T063`) |
| 3, a token cut between two masking passes | resolved | mutant F fails the new test (`M3-T063`) |
| 4, the comments' size limit | resolved | mutant H fails the new test (`M3-T063`) |
| 5, a test that hangs | resolved | mutant N fails after 20 s (`M3-T063`) |
| 6, fixed sleeps | left | follow-up in the ledger |

The six TEST_AFTER test tasks stay as classified: history cannot be changed, and the mutants show what their tests catch. Finding 1 was the only behaviour found unbuilt.
