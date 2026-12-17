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
