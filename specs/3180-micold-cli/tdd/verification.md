---
feature: 3180-micold-cli
verdict: FAIL # test order only: the launch and the end-to-end tests have no logged red run
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: 4633ec6cd # with main merged in
independent: yes # a fresh context that wrote none of the feature
behaviors: not counted # the feature has no tdd/test-list.md
high_smells: 0
criteria_total: 18 # acceptance scenarios
criteria_untested: 0
mutants: "15 run, 15 caught" # deliberate, sampled; no mutation tool in this image; logs kept for mutants 6-12 only
suite: "core platform::mcp 60, daemon command 13, mcp_command 16, mcp_binding_spawn 31, command_e2e 6, command_real_cli 2: all passed"
---

# TDD verification: the `micold` command

**Verdict: FAIL, for test order alone.** The rubric fails a feature for one group without a logged red run, and there are two. Nothing can repair that
now. The behaviour is covered: every acceptance scenario has a test, most of those of the command itself through a real orchestrator, daemon and session (Deny, `cancel_task` and part of US2.5 are proved at the daemon's route only)
process, and no deliberate mutant survived.

## Test-first evidence

Tests and code of a story share one commit, so git cannot show their order. [cycle-log.md](cycle-log.md) has the red runs, taken from the logs of the
build session; the best class is `LIKELY`.

| Group | Class | Evidence |
|---|---|---|
| T001, T003 (core) | LIKELY | red against `todo!()` bodies |
| T005, T011 (route and rules) | LIKELY | red with 404, then on the refusals |
| T007, T013, T015 (helper mode, length rule) | LIKELY | red; the script, the Copilot file, the limits and the held-open connection were not seen red, nor was `a_call_posts_once_to_the_command_route_and_prints_the_result`. Mutant 7 shows the last can fail |
| T009, T013 (daemon launch tests in `mcp_binding_spawn`) | TEST_AFTER | no red run is logged; mutants 13 to 15 show that they can fail |
| T017, T018 (end to end, real programs) | TEST_AFTER | planned after the stories; `command_real_cli` has a control run without the permission |
| Fixes of review round 1 | LIKELY | a red run is logged for each behaviour; the new test variable of `test-env.sh` has none |

**Existing tests**: none is weaker or skipped. Three changed their expected launch arguments, for the added permission, because it is one more argument
(`mcp_binding_spawn`, `structured_session`), and `system_prompt` has a third part.

## Findings

| # | Severity | Finding | State |
|---|---|---|---|
| 1 | MED | `a_deletion_asks_the_user_and_follows_the_answer` holds the dialog, the late answer and the search for the credential, and takes 62 s, because the 60 s of the dialog are real there | kept: the wait is what is proved end to end; `mcp_command` proves the same rule on a paused clock |
| 2 | LOW | `a_command_call_takes_at_most_half_a_second_longer` measures real time (SC-006) | kept: medians of 10 calls, and a wide bound |

## Deliberate mutants

Each was made alone and taken back.

| # | Mutant | Rule | Caught by |
|---|---|---|---|
| 1 | A coordinator's `delete_worktree` counts as having a dialog | FR-013 | `a_coordinators_tools_without_a_dialog_are_for_mcp_only` |
| 2 | Nothing always asks when no rules are held | FR-013 | the same, and `a_wildcard_rule_counts_for_every_tool_it_covers` |
| 3 | The link to the orchestrator is read again after the check | FR-013 | `a_link_that_comes_up_during_the_check_does_not_skip_the_dialog` |
| 4 | An MCP-only refusal is not logged | FR-013 | `a_coordinators_tools_without_a_dialog_are_for_mcp_only` |
| 5 | The command is offered the permission prompt tool | FR-003 | `the_permission_prompt_tool_is_unknown_in_every_kind_of_session` |
| 6 | A lost answer of a call reads as not connected | FR-009 | `a_sent_call_without_a_complete_answer_has_an_unknown_outcome` |
| 7 | The connection closes before the output is written | self-stop | `the_connection_stays_open_until_the_output_is_flushed` |
| 8 | A refusal goes to standard output | FR-007 | `a_refusal_and_a_pending_request_go_to_standard_error` |
| 9 | A pending request exits with 1 | FR-008 | `an_answer_becomes_stream_and_exit_status` |
| 10 | The largest request is one byte smaller | FR-004 | `a_request_may_have_one_mebibyte_and_no_byte_more` |
| 11 | A rule for the whole server covers no tool | FR-013 | `a_tool_always_asks_when_an_ask_rule_covers_it` |
| 12 | A rule's condition is not cut off | FR-013 | the same |
| 13 | A session does not get its binding variable | FR-001 | `a_bound_claude_session_has_the_command_on_every_launch` |
| 14 | The user's own Copilot instructions directories are dropped | FR-017 | `a_copilot_session_keeps_the_instructions_directories_it_would_have` |
| 15 | A session is told of a command that is not in place | FR-015 | `a_bound_session_without_the_command_in_place_starts_as_before` |

## Traceability

| Scenarios | Tests | Real entry point |
|---|---|---|
| US1.1, 1.2, 1.5 | `a_sessions_own_process_gets_what_the_mcp_call_gives` | yes |
| US1.3 | `claude_code_runs_…`, `copilot_runs_the_command_without_a_question` | yes, the real programs with a stand-in for the model |
| US1.4 | `text_arrives_unchanged`, `a_call_posts_once_to_the_command_route_and_prints_the_result` | in two halves, the route and the command |
| US2.1 | `a_blocked_role_row_refuses_both_calls_alike`, and in `command_e2e` | yes |
| US2.2, 2.3, 2.6 | `a_deletion_asks_the_user_and_follows_the_answer`; Deny at the daemon's route: `a_workers_deletion_shows_the_dialog_and_does_what_the_user_says` | yes, Deny at the route |
| US2.4 | `a_changing_call_leaves_the_lines_of_the_mcp_call` | the daemon's route |
| US2.5 | `a_coordinators_mcp_only_tools_name_the_mcp_call`; `a_coordinators_tools_without_a_dialog_are_for_mcp_only` | yes; `cancel_task` at the route, the MCP question rests on the permission rules |
| US3.1, 3.2, 3.3 | `the_list_is_the_offer_in_order_…`, `the_documents_match_what_mcp_offers` | yes, the list; the same source as MCP covers 3.3 |
| US3.4, 3.5 | `a_bound_claude_session_…`, `a_bound_copilot_session_…`, `a_session_that_is_not_connected_finds_the_command_…` | the launch of a stand-in AI CLI |
| US4.1 | `a_session_that_is_not_connected_gets_a_clear_message` | yes |
| US4.2 | `an_unreachable_server_or_a_refused_credential_is_not_connected`, `the_limits_are_those_of_the_contract` | the command, with a server of the test |

Convergence: FR-001 to FR-020 are built, and no task is left. FR-005, FR-014 and FR-018 are text: the usage, and *From the shell: the `micold` command*
in the user guide. FR-016 is US4.1.

## What was not audited

- Mutants were a sample of 15, not a run of a tool over all changed files.
- Coverage was not measured.
- Worker pods and the kind suites did not run here; the command in a pod is left to CI.
- The whole suites of the three crates did not run on the merged head; CI runs them.
