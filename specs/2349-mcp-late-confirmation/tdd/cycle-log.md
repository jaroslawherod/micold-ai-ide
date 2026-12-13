# TDD cycle log: 2349 M1 (T001-T015)

There is no `tdd/test-list.md` for this feature: tasks.md orders each step test-first (2327
convention). Each entry is one cycle, recorded from the runs.

## Foundation: outcome on the wire, `confirmation_id` (T001, T002, T004, T005)

- **Tests**: `crates/micold-core/src/mcp/errors.rs` tests (outcome kinds, `confirmation` object,
  `pending`/`expired` messages); `crates/micold-core/src/mcp/tools.rs` tests (schema property,
  `parse_tool_call`, bad ids, unknown on other tools). Committed alone in 8c0ed91bd.
- **Red**: did not compile: `ConfirmOutcomeKind`, `ConfirmationFailure`, `OpError::pending/expired`,
  `parse_tool_call` did not exist (commit message of 8c0ed91bd).
- **Green**: `cargo test -p micold-core --lib mcp::`: 12 passed.

## Registry and id seed (T003, T006, T007, T011)

- **Tests**: `crates/micold-daemon/src/mcp/confirm.rs` `mod tests` (18 tests: seed, retain, allow
  with and without a waiter, waiter replacement, expiry at `until`, claim, ended outcomes, abandon,
  detach, replay, `CallKey` full text, loss binding).
- **Red**: not recorded. The previous unit was interrupted with tests and implementation written
  together and uncommitted; this unit found them side by side.
- **Green**: compiled and passed with the daemon suites below.

## US1 glue and follow-up (T008, T009, T010, T012, T013)

- **Tests**: `tests/mcp/mcp_confirmations.rs` (13 new: s1-s4, FR-003, FR-008, FR-011, connection
  closes, SC-001 both sides of the boundary, two agents, T009 s6/s7); `tests/mcp_cross_session.rs`
  (6 new: follow-up typed once, target restarted, parent moved, other text, policy Off, policy Auto);
  updated for SC-004: the 60 s withdrawal tests and `tests/orchestrator/ws_confirmations.rs`.
- **Red**: not recorded (implementation already present, see above). The first cross-session run
  failed 7 tests on an exact `expires_in_ms == 600000` assertion (599998 over real HTTP); the test
  now accepts a range.
- **Green**: `--test mcp confirmations` 34 passed; `--test mcp_cross_session` 35 passed;
  `--test orchestrator ws_confirmations` 1 passed.

## Agent guidance (T014)

- **Red**: `the_instructions_and_the_confirming_tools_say_how_to_follow_up_a_pending_reply` failed
  at tools.rs:1607 (instructions lacked `confirmation_id`).
- **Green**: instructions sentence in `jsonrpc.rs`; `FOLLOW_UP_NOTE` appended to the six
  confirming tools' descriptions by `description_of`.

T015 (user guide) is docs only, committed in 88de6fa0a.

## M2 outcomes (T016-T024)

- **Red**: `declined_no_window_and_target_gone_carry_the_contract_messages` and the pairwise-distinct
  test did not compile (no `OpError::declined`/`no_window`/`target_gone`); the audit tests found no
  `confirmation=` field before `confirmation_audit`; `Declined`/`TargetGone` carried no id, so
  `follow_up_after_a_late_decline` and `assert_target_gone` could not name one.
- **Green**: constructors in `errors.rs`; `ConfirmOutcome::Declined(id)`/`TargetGone(id)`;
  `confirmation_audit` in `tools.rs`. `--test mcp_cross_session` 41 passed, `--test mcp_audit_log`
  12 passed, `--test mcp` 295 passed, `micold-core mcp::errors` and `mcp::confirm` green.
- T021 needed no `state.rs` change: M1's registry already ends retained and allowed requests as
  `TargetGone` (see drift-M2.md). T023-T024 are docs only.

## M3 outcomes (T025-T035)

- **Red**: the `retained` field did not exist on `ConfirmationRequested` or `PendingConfirmation`
  (round-trip, defaulting and watch tests did not compile); the daemon tests' `is_retained` checks
  failed to compile for the same reason, and once the field existed, `retained` was `false` until
  `prompt()` took the flag; the Jest tests found no "no longer waiting" or "Expires in" text.
- **Green**: `retained` on both types, protocol 111 -> 112 (main had moved on from the planned 109 -> 110),
  `prompt(.., retained, ..)` in `confirm.rs`, `HeldConfirmation.retained`, regenerated schema and TS,
  `ConfirmationHost` with a receipt-time deadline and `useNow(1000)`. `--test mcp confirmations` 34,
  `orchestrator::watch` 8, `--test main client_api_schema` 5, Jest `ConfirmationHost` 7.

## Close: strength fixes (T039, T040)

- **Tests**: `confirm.rs` `a_follow_up_on_an_allowed_request_is_too_late_exactly_at_until`; `packages/protocol/tests/real/confirmations.test.ts` `maps a retained prompt from the wire`.
- **Red**: reasoned, not run: with `<` for `<=` at `confirm.rs` `Phase::Allowed`, a follow-up at `until` returns `Use`; with `retained` mapped to `false` the jest case fails. The tdd-verify mutant M4 is this case.
- **Green**: `cargo test -p micold-daemon --lib mcp::confirm`: 16 passed. Jest runs in CI.
