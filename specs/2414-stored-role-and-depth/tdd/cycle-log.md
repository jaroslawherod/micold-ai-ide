# Cycle Log: Stored role and depth, coordinator or worker (M1b of #2286)

Append only. Newest last. Every entry's `red` block is the evidence that the test
existed and failed before the implementation.

## Baseline

- suite: not run (an autopilot unit never runs a workspace test, `tasks/gate.md`; CI is the gate)
- commit: `ae8c77f14` merged with `origin/main` at `80f2ba377`
- recorded: cycle 0, before any change

Baseline note: as in specs/2286-orchestrator-bots-m1-depth, behaviors of one source file are driven
as one batch (tests written together against `todo!()` stubs, one red run, one green run) and each
cycle's "suite" is the touched module's tests.

## Batch 1: crates/micold-core (U1-U12)

Behaviors U1-U12 (`Role`/`Standing` in `depth.rs`, `ParentLink.role` in `worktree.rs`, the store
fields in `store.rs`, the record/standing logic in `worktree_parent.rs`), driven as one batch per
source file.

- tests: `depth::tests::role_serialises_as_coordinator_and_worker_only`,
  `depth::tests::a_worker_standing_is_a_worker_at_that_depth` (U1, U2);
  `worktree::parent_link_tests::*` (U3, U4); `store::*` round-trip and load tests (U5-U7);
  `worktree_parent::tests::*` (U8-U12).
- red 1 (depth.rs, `Standing::worker` was `todo!()`):
  `scripts/build-lock.sh cargo test -p micold-core --lib depth::tests`
  -> `a_worker_standing_is_a_worker_at_that_depth ... FAILED`, `not yet implemented`;
  `test result: FAILED. 5 passed; 1 failed`. U1 passed at once (the enum serialises by its serde
  rename); no mutant check was run, noted as a gap.
- red 2 (store, link and worktree_parent against stubs):
  `scripts/build-lock.sh cargo test -p micold-core --lib`
  -> `test result: FAILED. 2268 passed; 13 failed` (store round trips, `ParentLink` round trip,
  U8-U11); e.g. `left: {..., "role": Null}` `right: {...}` on the stored form.
- green: the same command -> `test result: ok. 2281 passed; 0 failed; 1 ignored`.
- refactor: none needed beyond keeping `Standing::stored` `pub(crate)`.
- notes: the batch was committed as one unit with its tests (see the commit of this entry).

## Cycle: U13, a role, depth or coordinator argument is dropped by the parser

Not in the design plan: plan.md D6 and research.md assumed serde drops an unknown argument, but
`parse_operation` validates against the tool's schema and fails `invalid_input` ("<tool> has no
argument ..."). FR-003 and contracts/mcp-role.md ("dropped by the parser: no error") need a
drop-list, so U13 was added to the list and driven on its own.

- test: `mcp::tools::tests::a_role_depth_or_coordinator_argument_is_dropped_by_the_parser`
- red: `scripts/build-lock.sh cargo test -p micold-core --lib a_role_depth_or_coordinator`
  -> `called Result::unwrap() on an Err value: OpError { category: InvalidInput, message: "whoami has no argument \"coordinator\"" ...}`;
  `test result: FAILED. 0 passed; 1 failed`.
- green: `STANDING_ARGUMENTS = ["role", "depth", "coordinator"]` skipped by the unknown-argument check;
  `scripts/build-lock.sh cargo test -p micold-core --lib mcp::` -> `test result: ok. 16 passed; 0 failed`.
- refactor: none needed.

## Batch: daemon (A1-A12)

Behaviors A1-A12 (acceptance) driven in the daemon tests, batched per file: `tests/mcp/mcp_stored_role.rs`
(new), `mcp_depth_limit.rs`, `mcp_worktree_parent_neighbourhood.rs`, `tests/mcp_create_session.rs` (A3),
`crates/micold-e2e/tests/tokens/mcp_depth.rs` (compile-checked only: it needs a cluster).

- red: only the unknown-worktree behavior has a recorded red (scratchpad `red4.log`):
  `an_unknown_worktree_answer_carries_the_maximum ... FAILED` (the answer had no `session`); the
  code was then changed. The other daemon tests were written together with the production change
  (test-after for those, admitted here); no red output was kept for them.
- green: `scripts/build-lock.sh cargo test -p micold-daemon --test mcp` -> `test result: ok. 326 passed; 0 failed`;
  `--test mcp_create_session` -> ok.
- refactor: `rows_in` and `standing_json` shared by every entry and session row.
- notes: batched per file rather than per behavior; `tdd/test-list.md` was written after the core batch,
  not before. A11 and A12 are checks (grep, text), not tests. The daemon lib test
  `git_credential::tests::get_without_a_file_prints_nothing_and_exits_zero` fails on this host because of
  an environment token; it is unrelated and left alone.

- addendum (Review B F1): `mcp_create_session.rs a_coordinator_caller_creates_workers` added after the
  review found no coordinator-caller test (FR-002). It passed on its first run (test-after, no red kept);
  its precondition asserts the caller reads back as a coordinator, so a create that copied the caller's
  standing would fail it. `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_create_session -- a_coordinator_caller a_created_session_is_stored` -> `2 passed`.

## Retroactive red (T021)

These tests (A1, A2, A3, A4, A5, A6, A7, A9, A10) were written after the production change (test-after,
admitted above). The red below is retroactive: each was obtained afterwards by a temporary mutant of the
production behavior, run alone, and reverted (`git diff` shows no production source change). Core was not
mutated. Each command is `scripts/build-lock.sh cargo test -p micold-daemon --test <target> <test>`.

| Behavior | Mutant (temporary) | Test, target | Failing output |
| --- | --- | --- | --- |
| A1 | `DaemonState::worktree_standings` (`state.rs`) reads every depth one deeper | `a_worktree_created_from_default_is_stored_as_a_worker_at_depth_one`, `mcp` | `mcp_stored_role.rs:33` `left: Some(Standing { role: Worker, depth: Depth(2) })`, `right: Some(Standing { role: Worker, depth: Depth(1) })` |
| A2 | `Catalog::record_worktree_parent` (`catalog.rs`) records the worktree with no placement | `a_depth_passed_by_an_agent_does_not_change_the_stored_depth`, `mcp` | `mcp_stored_role.rs:70` "the depth is the location's (2), not the argument's (0)": `left: Some(Standing { role: Worker, depth: Depth(1) })` |
| A3 | `create_session` (`mcp/tools.rs`) stores `Standing::worker(Depth(depth.0 + 1))` | `a_created_session_is_stored_as_a_worker_at_its_locations_depth`, `mcp_create_session` | `mcp_create_session.rs:1031` `left: Some(Standing { role: Worker, depth: Depth(1) })`, `right: Some(Standing { role: Worker, depth: Depth(0) })` |
| A4 | `Catalog::location_standing` (`catalog.rs`) gives a recorded worktree one more depth | `a_worktree_made_by_the_app_is_stored_as_a_worker`, `mcp` | `mcp_stored_role.rs:118` "a session started in the app-made worktree is a worker at depth 1": `left: ... Depth(2)`, `right: ... Depth(1)` |
| A5 | `admit` (`mcp/tools.rs`) swallows a depth refusal (`.or(Ok(None))`) | `a_refused_create_records_no_standing`, `mcp` | `support/mcp.rs:265` `create_worktree succeeded: {...}` (the refused create went through) |
| A6 | `Context::caller_standing` (`mcp/tools.rs`) reports `Standing::worker(Depth(0))` | `neighbourhood_reports_the_stored_standing_of_a_created_worktree`, `mcp` | `mcp_stored_role.rs:138` `left: {"depth": 0, "role": "worker"}`, `right: {"depth": 1, "role": "worker"}` |
| A7 | `fill_session_standings` (`catalog.rs`) fills a `default` session at depth 1 | `a_session_in_default_reports_depth_zero_and_worker`, `mcp` | `mcp_stored_role.rs:151` `left: {"depth": 1, "role": "worker"}`, `right: {"depth": 0, "role": "worker"}` |
| A9 | `DaemonState::worktree_standings` (`state.rs`) clamps each depth to `max_depth` | `lowering_the_maximum_moves_no_stored_standing`, `mcp` | `mcp_stored_role.rs:187` `left: {"a": ..Depth(1), "b": ..Depth(1), "c": ..Depth(1)}`, `right: {.. "b": ..Depth(2), "c": ..Depth(3)}` |
| A10 | `fill_session_standings` (`catalog.rs`) fills a worktree session at depth 0 | `a_session_record_without_standing_is_loaded_as_a_worker_at_its_locations_depth`, `mcp` | `mcp_stored_role.rs:207` `left: Some(Standing { role: Worker, depth: Depth(0) })`, `right: Some(Standing { role: Worker, depth: Depth(1) })` |

Mutants that did not fail the test (reported, not hidden):

- A1, A4: a mutant that removes the write (`wp::record` in `Catalog::record_worktree_parent`; the
  `record_worktree_parent(.., None)` call in `ops::create_unparented_worktree`) does NOT fail
  `a_worktree_created_from_default_...` or `a_worktree_made_by_the_app_...` (exit 0, 1 passed). An
  unrecorded worktree reads as a worker at depth 1, the same value, so a depth-1 worker cannot tell the
  stored record from the read default. The red above is therefore on the read side, not the write side.
- A2: the dropping of `role`/`depth` arguments lives in core (`STANDING_ARGUMENTS`, U13), which was not
  mutated. The daemon-side mutant above fails the depth part of A2; the red for the argument drop itself
  is the U13 cycle (`whoami has no argument "coordinator"`).

Also (T019): a mutant making the session-row `role` a constant `"worker"` (`mcp/tools.rs` `rows_in`) fails the new
`a_stored_coordinator_appears_in_a_session_row_as_a_coordinator`: `mcp_stored_role.rs:281` "the row reports the
stored role" `left: String("worker")`, `right: "coordinator"`.

Also (T018): `a_coordinator_standing_round_trips_with_its_role_and_depth` (micold-core `store::attention_seq_tests`) fails under both mutants, run one at a time and reverted: `store.rs:508` writing `Role::Worker` fails at the `"role":"coordinator"` JSON assert; `store.rs:555` reading `Role::Worker` fails with `role survives`, left `Worker`, right `Coordinator`. T020 pins the exact `{"depth": 1, "role": "worker"}` value; no mutant was run for it.
