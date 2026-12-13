---
feature: 2349-mcp-late-confirmation
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against
verified_at: b73ef1249 # short SHA audited (merged M1-M3: 70bea6489, 6c26f584a, d78a8f194, c6ef19023, 46445a1fb; tests-first commit 8c0ed91bd)
behaviors: 7 # cycle groups; there is no tdd/test-list.md, see "What was not audited"
proven: 4
likely: 0
test_after: 3
no_test: 0
high_smells: 0
criteria_total: 16 # US1 s1-s8, US2 s1-s5, US3 s1-s2, plus SC-001..SC-004 and FR-017/018 listed below
criteria_covered: 16
mutation_score: 80 # scope: 5 deliberate mutants in crates/micold-daemon/src/mcp/confirm.rs, lib tests only (4 killed, 1 survived); not a tool score
mutants_survived: 1 # M4, unit tests only; integration run not completed
suite: "scoped only: micold-daemon --lib mcp::confirm 15 passed, 0 failed, 0.00s test time; integration suites not completed (see below)"
---

# TDD Verification: MCP late confirmation and outcome reporting (#2349)

**Verdict: FAIL.** Three cycle groups have no recorded red and their tests landed with or after
the code they cover (the registry and glue in `70bea6489`, the daemon `retained` assertions in
`c6ef19023`, one commit after the implementation `d78a8f194`). The tests themselves are strong:
no HIGH smell, no weakened existing test, 4 of 5 deliberate mutants killed, every criterion has a
test over the real MCP HTTP entry point.

Not independent of the feature's own tooling: this audit was run by a fresh session that did not
write the tests. Every test file cited was re-read cold, except the ones listed under "What was not
audited".

## Test-first evidence

There is no `tdd/test-list.md` (tasks.md orders tests first, 2327 convention). Behaviors are the
cycle-log groups; classes follow the rubric.

| Group (tasks) | Class | Evidence |
| --- | --- | --- |
| Foundation: `ConfirmOutcomeKind`, `confirmation_id` (T001, T002, T004, T005) | PROVEN | `8c0ed91bd` adds the tests alone, before any source; log records the compile failure |
| Registry and id seed (T003, T006, T007, T011) | TEST_AFTER | log: "Red: not recorded"; `70bea6489` adds `confirm.rs` source and its 15 tests in one commit |
| US1 glue and follow-up (T008-T010, T012, T013) | TEST_AFTER | log: "Red: not recorded"; tests and `state.rs`/`tools.rs` in `70bea6489`. Log also admits the first cross-session run failed 7 tests on an exact `expires_in_ms == 600000` (that is a post-hoc fix, not a red) |
| Agent guidance (T014) | PROVEN | red recorded at `tools.rs:1607`; same commit as the source |
| M2 outcomes (T016-T022) | PROVEN | red recorded (constructors did not compile, no `confirmation=` audit field); tests and source in `6c26f584a` |
| M3 wire flag, client dialog (T025-T027, T029-T034) | PROVEN | red recorded (field absent, no "no longer waiting" text); same commit `d78a8f194` |
| M3 daemon `retained` assertions (T028, T031) | TEST_AFTER | log claims the `is_retained` checks failed to compile before the field existed, but `d78a8f194` does not touch `tests/mcp/mcp_confirmations.rs`; those assertions arrive in `c6ef19023`, after the implementation. The log's red is contradicted by history |

Cycle-log discrepancies: it says 18 registry tests, the file has 15; it records no baseline entry.

### Existing tests changed by the feature

Diffed `5d4ed3ade..c4ef31e45` for removed or loosened assertions. None weakens a test.

- `tests/mcp/mcp_confirmations.rs`: `no_answer_within_sixty_seconds_needs_confirmation_and_withdraws` was replaced by `no_answer_within_sixty_seconds_is_pending_and_the_prompt_is_retained` (`:260`). Required by SC-004 (prompt now retained, not withdrawn); the new test asserts more (id, outcome kind, `retained`, 600 000 ms).
- `tests/mcp_cross_session.rs`: the old 60 s send-withdrawal test is replaced by `confirm_each_send_follow_up` and siblings; the withdrawal is now asserted at 10 minutes.
- `tests/mcp/mcp_lifecycle_tools.rs:885, 1104`: exact message `"declined by the user"` became `"declined by the user (request {id})"` (exact) at 885 and `starts_with(...)` plus `confirmation.outcome == "declined"` at 1104. The second is a loosening of the message check, offset by a stronger structured assertion; justified by FR-010. LOW.
- `crates/micold-core/tests/protocol_roundtrip.rs`, `schema_hash.rs`, `packages/protocol/tests/real/confirmations.test.ts`: fixtures gain `retained: false`, version pins move 109 to 112. Mechanical.
- No skip, ignore, exclusion, or threshold change found.

## Findings

| # | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| 1 | HIGH (FAIL condition) | Three groups are TEST_AFTER: no red recorded, test and source in one commit or tests after source. The registry, the follow-up glue, and the `retained` wire assertions carry the feature's core guarantees (FR-002, 004-008, 013) | `70bea6489`; `c6ef19023` vs `d78a8f194`; cycle-log.md "Registry and id seed", "US1 glue", "M3 outcomes" |
| 2 | MED | Surviving mutant M4: `*until <= now` to `*until < now` when a follow-up uses an `Allowed` request exactly at `until`. Unit tests do not pin it. The integration run (`an_allow_at_the_end_of_the_retained_period_is_too_late`, `mcp_confirmations.rs:1109`) probably kills it, since the expiry timer ends the request first, but this was not run | `confirm.rs:429` |
| 3 | MED | `RealOrchestratorApi` maps `retained: c.retained ?? false` but the only real-API test feeds a wire frame without `retained` (`confirmations.test.ts:20-30`). A mutant that always yields `false` survives there. The client Jest test uses the mock, so the real mapping of `retained: true` is untested (reasoned, not run: no jest in packages/protocol) | `packages/protocol/src/real/RealOrchestratorApi.ts` (`retained: c.retained ?? false`), `packages/protocol/tests/real/confirmations.test.ts:20,29-30` |
| 4 | MED | Sleepy and clock-dependent tests: real `thread::sleep(2ms)` to separate wall-clock-ms seeds | `crates/micold-daemon/src/mcp/confirm.rs:654, 790` |
| 5 | MED | Eager tests with several unlabelled asserts, so a failure does not say which rule broke | `confirm.rs:736` (two phases in one test), `:828`, `:799`, `:816` |
| 6 | LOW | `an_ended_request_answers_with_its_outcome` and others repeat the `retained(t0)` setup then re-bind the registry in the same test body | `confirm.rs:798-813` |
| 7 | LOW | Cycle log overstates (18 tests) and has no baseline entry; no `test-list.md` | `tdd/cycle-log.md` |

No tautological assertion, doubled subject, assertion-free test, conditional logic, self-approving snapshot, or skipped test found in the files read. Foreign style: none; the registry tests follow the `unit_src` exemplar shape (`#[cfg(test)] mod tests` with local factories); integration tests reuse `mcp_support` and the existing `window`/`next` helpers.

Properties: registry tests are fast (0.00 s) and deterministic apart from finding 4; integration tests use paused tokio time, so no real minutes wait (not measured here, see below).

## Mutation results

No mutation tool run (`mise run mutants-diff` is minutes-long and the shared build lock was held by other worktrees). Deliberate mutants, one at a time, restored with `git checkout` and verified clean (`git status` shows only the pre-existing `drift-M3.md` edit, and `--lib mcp::confirm` was 15 passed after the last restore). Sample: 5 mutants, `confirm.rs` only, unit tests (`--lib mcp::confirm`).

| Mutant | Behavior | Survived | Judgment |
| --- | --- | --- | --- |
| `:368` `until <= now` to `<` (expire boundary) | registry expiry at `until` | No | killed by `retained_and_allowed_requests_expire_at_until_and_not_before` and `a_detached_follow_up_answers_pending_and_leaves_the_prompt` |
| `:392` drop `request.caller != caller` in `claim` | FR-011 other caller's id | No | killed by `claim_tells_nothing_about_...` |
| `:346` drop `allow &&` (a decline kept as allowed) | first answer decides, FR-008 | No | killed by `an_ended_request_answers_with_its_outcome` |
| `:429` `until <= now` to `<` in `follow` (Allowed) | allow at the instant of expiry | Yes | finding 2; not equivalent, unit tests do not pin the boundary |
| `:329` `until = deadline + RETAIN_PERIOD` to `deadline` | FR-002 retained 10 min | No | killed by `the_deadline_retains_the_prompt_for_ten_minutes` |

A first attempt that also ran `--test mcp confirmations` per mutant was aborted after more than 30 minutes of lock/compile wait; the mutated file was restored from git. Score 4 of 5 killed (80 percent) is a sample of the highest-risk registry logic, not a mutation score of the feature.

## Traceability

Test existence verified by reading the files and names; only the `confirm.rs` unit tests were executed in this audit.

| Criterion | Tests | Real entry point |
| --- | --- | --- |
| US1 s1 (pending after 60 s, retained) | `no_answer_within_sixty_seconds_is_pending_and_the_prompt_is_retained`, `an_unanswered_call_is_pending_with_its_id_and_the_prompt_stays` | Yes (MCP HTTP, `mcp_confirmations.rs:870`) |
| US1 s2 (windows told, replay) | `a_window_that_connects_after_sixty_seconds_is_shown_the_retained_prompt`, `a_window_that_connects_while_a_prompt_is_pending_receives_it_with_the_time_left` | Yes (daemon wire) |
| US1 s3 (late allow, follow-up performs once) | `a_late_allow_changes_nothing_until_the_follow_up_uses_it_once`, `confirm_each_send_follow_up` | Yes |
| US1 s4 (follow-up while unanswered) | `a_follow_up_while_unanswered_waits_for_the_answer`, `a_follow_up_nobody_answers_is_pending_again_with_the_same_id` | Yes |
| US1 s5 (call without id opens a new prompt, id of another call) | `a_call_without_the_id_after_a_timeout_opens_a_new_prompt`, `a_follow_up_with_an_id_not_issued_for_this_call_is_invalid_input` | Yes |
| US1 s6-s7 (`delete_worktree` args, worktree changed; FR-017) | `delete_worktree_follow_up_with_another_delete_branch_is_invalid_input`, `delete_worktree_follow_up_after_the_worktree_changed_is_a_conflict` | Yes |
| US1 s8 (target restarted, FR-018) | `follow_up_target_restarted`, `follow_up_parent_moved`, `follow_up_other_text`, `follow_up_policy_off`, `follow_up_policy_auto` | Yes |
| US2 s1-s2 (decline, late decline) | `a_decline_is_refused_by_policy_as_declined_by_the_user`, `follow_up_after_a_late_decline` | Yes |
| US2 s3 (retained period ends) | `a_retained_prompt_nobody_answers_is_withdrawn_after_ten_minutes_and_expires`, `follow_up_after_the_retained_period`, `an_allow_at_the_end_of_the_retained_period_is_too_late` | Yes |
| US2 s4 (no window) | `with_no_window_connected_it_needs_confirmation_at_once_with_nothing_broadcast`, `declined_no_window_and_target_gone_carry_the_contract_messages` | Yes |
| US2 s5 (target or caller goes away) | `a_target_session_that_goes_away_while_pending_is_not_found`, `a_retained_prompts_target_goes_away`, `a_retained_prompts_caller_is_stopped`, `a_waiting_follow_up_is_woken_when_the_target_goes_away` | Yes |
| US3 s1 (dialog shows retained and time left) | `ConfirmationHost.test.tsx` "says a retained prompt is no longer waited on and counts down", `a_retained_prompt_round_trips` | Client over the mock API only (finding 3) |
| US3 s2 (answer in one window withdraws all) | `the_first_allow_decides_and_every_window_is_withdrawn`, `a_retained_re_announcement_replaces_the_held_prompt_in_place` (`watch.rs`) | Daemon level |
| SC-001 (allow up to 11 min later) | `an_allow_just_before_the_retained_period_ends_is_applied_by_the_follow_up`, `..._is_too_late` | Yes |
| SC-002 (five outcomes distinct) | `the_five_outcome_messages_are_pairwise_distinct`, audit tests in `mcp_audit_log.rs` | Yes |
| SC-004 / FR-015, FR-016 (old tests updated; audit line) | `mcp_lifecycle_tools.rs:885,1104`, `a_late_confirmation_is_audited_with_its_request_id_and_outcome` | Yes (FR-015 is a doc change, no test) |

Untested criteria: none. Tests tracing to nothing: none found among those read.

## What was not audited

- Only `crates/micold-daemon/src/mcp/confirm.rs` `mod tests` was run (15 passed). The integration suites (`--test mcp confirmations`, `--test mcp_cross_session`, `--test mcp_audit_log`, `--test orchestrator ws_confirmations`), `micold-core` unit tests, and Jest `ConfirmationHost` were not executed: the shared build lock was held by other worktrees and one attempt exceeded 30 minutes. Whole-workspace runs were skipped by instruction.
- Known environment failure not examined: `terminal_history_store::unix::the_directory_is_0700_and_the_file_0600` fails in the sandbox. `packages/protocol` has no jest, so finding 3 is reasoned, not run.
- No mutation tool (`mutants-diff`) and no coverage run; mutation was 5 hand mutants in one file, unit tests only. `mcp/tools.rs`, `state.rs`, `errors.rs`, `watch.rs`, `ConfirmationHost.tsx` were not mutated.
- Test files read in full: `confirm.rs` tests; read in part: `mcp_confirmations.rs` (lines 255-345, 1100-1132 and test names), the diff of `ConfirmationHost.test.tsx`, `confirmations.test.ts`. Names-only for `mcp_cross_session.rs`, `mcp_audit_log.rs`, `errors.rs`, `tools.rs`, `watch.rs`; the full smell catalogue was not applied to them line by line.
- No fresh-context subagent was used for the smell pass.
- The kind (Kubernetes) end-to-end test is #2354 and out of scope; the real browser behavior of the countdown is not exercised. Performance of the integration suites and flakiness over repeated runs were not assessed.
- `drift-M3.md` has an uncommitted edit that this audit did not make.

## Close-unit disposition

Finding 2 fixed (T039: `a_follow_up_on_an_allowed_request_is_too_late_exactly_at_until`, 16/16 lib tests pass). Finding 3 fixed (T040: `maps a retained prompt from the wire`; jest is not available in the close sandbox, CI runs it). Finding 1 (no recorded red, history cannot be rewritten), findings 4 and 5 declined with reasons in tasks.md Phase 7. Findings 6 and 7 are LOW, no task.

The FAIL verdict (finding 1) is accepted, not cleared: the spec closes with it deliberately (T038 declined).
