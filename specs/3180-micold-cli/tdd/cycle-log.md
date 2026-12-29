# Red runs of the `micold` command

Taken at the close from the logs of the build session, which ran each named test before its code. There is no `test-list.md`; the groups are those of
[tasks.md](../tasks.md). A group that is not here has no logged red run: see [verification.md](verification.md).

| Time (UTC, 2026-12-29) | Tasks | Tests that failed | Decisive line |
|---|---|---|---|
| 11:51 | T001 | 11 of `micold-core` `platform::mcp::command` | `not yet implemented` |
| 11:53 | T003 | `a_tool_always_asks_when_an_ask_rule_covers_it`, `a_failure_without_an_override_is_its_row`, `the_commands_refusals_have_their_rows`, `the_confirming_tools_are_those_with_a_dialog_and_the_two_issue_writes` | `not yet implemented` |
| 12:01 | T005, T011 | 15 of `micold-daemon` `mcp_command`, all that there were | `tools/call whoami: left: 404, right: 200` |
| 12:05 | T011, with T006 done | `a_blocked_role_row_refuses_both_calls_alike`, `a_coordinators_tools_without_a_dialog_are_for_mcp_only`, `a_wildcard_rule_counts_for_every_tool_it_covers` | assertions on the refusal |
| 12:11 | T009, T013 (core) | `the_command_is_allowed_beside_the_tools`, `added_instructions_follow_the_role_and_give_way_to_every_other` | assertions on the arguments |
| 12:33 | T007, T013, T015 | 7 of `micold-daemon` `platform::mcp::command`, 2 of `platform::state::command_text_tests` | assertions on status and output |
| 14:04 | review A1 to A6 | `the_commands_refusals_have_their_rows`, `an_output_that_cannot_be_written_is_an_error_that_does_not_invite_a_repeat`, `a_link_that_comes_up_during_the_check_does_not_skip_the_dialog`, `a_coordinator_resumed_by_a_new_daemon_keeps_its_permission_rules` | `left: (0, 0), right: (1, 1)`; `a confirmation message within 5 s`; `left: Null, right: Array [...]` |
| 14:12 | review A | `a_copilot_session_keeps_the_instructions_directories_it_would_have` | the directories without the user's own |
| 14:19 | review B F1 | `a_session_that_is_not_connected_gets_a_clear_message`, with the removal taken out | `left: "/another/sessions/binding.json", right: "unset"` |
| 14:42 | review B F2 | `a_deletion_asks_the_user_and_follows_the_answer` | `the daemon's log` |
