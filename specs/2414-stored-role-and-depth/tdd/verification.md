---
feature: 2414-stored-role-and-depth
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against
verified_at: 1ed88f8b4 # HEAD audited; change under audit is 81f2bb336 (PR #2682)
behaviors: 25
proven: 0
likely: 12
test_after: 11
no_test: 2
high_smells: 0
criteria_total: 12 # acceptance scenarios US1-1..5, US2-1..5, US3-1..2
criteria_covered: 8 # end to end; US1-4 and US2-5 partial, US3-1 and US3-2 have no test
mutation_score: unmeasured # cargo-mutants absent; 5 deliberate mutants sampled, 2 caught
mutants_survived: 3 # M1 and M4 real, M5 equivalent as tested (unreachable defensive path)
suite: core lib 2297 passed 0 failed 5s; daemon --test mcp 328 passed 29s; --test mcp_create_session 50 passed 39s (targeted, not the workspace suite)
---

# TDD Verification: Stored role and depth, coordinator or worker (M1b of #2286)

**Verdict: FAIL.** Eleven behaviors have no recorded red (test-after, admitted in the cycle log), two have no test at all, and a deliberate mutant that changes the stored standing of an app-created session passes the whole suite.

Independence: this audit was run from cold context by a different session than the one that wrote the tests. The mutation tool is absent, so strength is a 5-mutant sample, not a score.

## Test-first evidence

The change landed as one squashed commit (`81f2bb336`, parent `799abb0b4`): tests and source share it, so git history cannot show ordering. Per the rubric a recorded red is therefore `LIKELY` at best, never `PROVEN`.

| Behavior | Class | Evidence |
| --- | --- | --- |
| U1 | TEST_AFTER | cycle-log "red 1": "U1 passed at once"; no red, no mutant check (the log records it as a gap) |
| U2 | LIKELY | red 1: `a_worker_standing_is_a_worker_at_that_depth ... FAILED`, `not yet implemented` |
| U3-U12 | LIKELY | red 2: `2268 passed; 13 failed` against stubs; the log does not say which 13 failed, so per-behavior reds are not individually shown |
| U13 | LIKELY | own cycle with red output (`whoami has no argument "coordinator"`) and green |
| A1-A10 | TEST_AFTER | cycle-log: "written together with the production change (test-after for those, admitted here); no red output was kept". The one recorded red is the pre-existing `an_unknown_worktree_answer_carries_the_maximum`, which is not an A-behavior of its own |
| A11 | NO_TEST | a `grep` check, no test |
| A12 | NO_TEST | a text check of descriptions, guide and skill, no test |
| (unlisted) `a_coordinator_caller_creates_workers` | TEST_AFTER | FR-002; added after review, "passed on its first run (test-after, no red kept)" |

Log versus history: no claimed red is contradicted (history is a single commit, so none can be checked). `tdd/test-list.md` was written after the core batch, per the log, and the log's baseline is "not run".

### Tests that already existed

Checked `mcp_depth_limit.rs`, `mcp_worktree_parent_neighbourhood.rs`, `crates/micold-e2e/tests/tokens/mcp_depth.rs`, `depth.rs` and every `standing: None` mechanical edit in the daemon test files.

- Removed: `depth_zero_is_the_bot_for_every_maximum`, `role_is_lead_below_the_maximum_and_worker_at_it`, `depth_one_is_a_worker_under_maximum_one`, `role_serialises_in_snake_case` (`depth.rs`), and `the_role_follows_the_maximum_in_force` (`mcp_depth_limit.rs`, replaced by `lowering_the_maximum_moves_no_stored_role`). All test the removed `Role::of` (FR-006), so the removal is required, not a weakening. The replacement pins the stronger property (answers identical apart from `max_depth`).
- `mcp_worktree_parent_neighbourhood.rs:~118`: the row comparison now strips `role` and `depth` before `assert_eq!(shown, row)`, after asserting both explicitly. Not weakened.
- `"bot"/"lead"` expectations changed to `"worker"` (`mcp_depth_limit.rs`, e2e `mcp_depth.rs:34`): value changes dictated by FR-006, same strength.
- No `#[ignore]`, `should_panic`, filter rename, config exclusion or threshold change in the diff.

No weakened existing test.

## Findings

| # | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| 1 | HIGH | 11 behaviors (U1, A1-A10) are test-after, plus the coordinator-caller test; this is a `FAIL` condition on its own | `tdd/cycle-log.md` "Batch: daemon" red and notes; "red 1" for U1 |
| 2 | HIGH | Mutant M1 survives: an app-created session's standing is untested. A4 and US1-4/FR-004 say "a worktree and a session made by the app are stored as worker", but A4 only creates a worktree and reads `location_standing`; no test starts a session through the app path and checks what is stored | `crates/micold-daemon/src/server.rs:1889` (also `ops.rs`, `runs.rs` callers); test `mcp_stored_role.rs:86` |
| 3 | HIGH | Mutant M4 survives: a stored record with a depth and no role loads as `worker` by `unwrap_or(Role::Worker)`; changing it to `Coordinator` passes the 2297 core tests. FR-007 says the daemon "never infers coordinator", so the one line that promotes is unpinned. U5 and U7 only cover "neither" and "both" | `crates/micold-core/src/store.rs:555` |
| 4 | HIGH | A11 and A12 are `NO_TEST`: the rule "no `Role::of`, `lead` or `bot` in code, descriptions, guide, skill" and "descriptions say coordinator and worker, not settable" is a one-off grep. The repo's guard-test convention (`crates/micold-core/tests/<rule>.rs`, text scan) exists for exactly this. As is, `lead` can return and nothing fails. (A grep at audit time found no remaining hit.) | `tdd/test-list.md` rows A11, A12 |
| 5 | MED | US2-5 is covered on only one side through the entry point: a session record without standing reports `worker` via `neighbourhood`, but a link without a role is covered only in core (`worktree_parent::tests::standing_of_reads_the_link_then_the_role_entry_then_the_worker_default`). Test list admits it. Related: mutant M5 (`mcp/tools.rs:3385`, fallback depth) is not caught, because the catalog fills the standing after load (`catalog.rs:1973`), so that fallback is unreachable in the tests; it is defensive code, not a behavior gap, but nothing pins which layer owns FR-007 for sessions | `mcp_stored_role.rs:177`; `mcp/tools.rs:3385` |
| 6 | MED | Implementation coupled: A1, A2, A3, A5, A9 assert through `DaemonState::worktree_standings`, `session_standings` and `location_standing`, not through what an agent can read. A refactor that moves storage breaks them; a bug in what `neighbourhood` or the create answers say would not break A1-A3 | `mcp_stored_role.rs:33,49-64,79,101-108,168,181`; `mcp_create_session.rs:1031-1034,1061,1071` |
| 7 | MED | Foreign style: the profile requires every assertion to carry a message stating the rule. Many new assertions have none, so a failure prints only `left`/`right`. Also eager: `role_and_depth_passed_by_an_agent_are_ignored` checks two creates and three properties, and the `worktree_roles_round_trip_...` test (store.rs) covers a round trip, a load and an omit rule | `mcp_stored_role.rs:46-64,79,101-108,168,181`; `mcp_create_session.rs:1031,1034`; `store.rs` `worktree_roles_round_trip_and_a_file_without_them_loads_an_empty_map` |
| 8 | LOW | Vacuous assertion: `is_u64()` where a value is known (the value is pinned in `mcp_worktree_parent_neighbourhood.rs`, so the gap is covered; still brittle as written) | `crates/micold-daemon/tests/mcp/mcp_depth_limit.rs:457` |
| 9 | LOW | Magic values: `depth: 9`, `coordinator` depth `2` and `1` repeated without a name | `mcp_stored_role.rs:44,58,199`; `tools.rs` U13 |

Properties: the touched tests are deterministic and fast (core lib 5s, `mcp` 29s, `mcp_create_session` 39s); no sleeps, no real clock. `mcp_create_session` holds a global `ENV` lock, so those tests are serialised; this is pre-existing. Doubled subject and over-mocking were not found: the daemon tests drive the real MCP endpoint over a real repository fixture.

No credentials in any touched test or fixture.

## Mutation results

Tool: `cargo-mutants` not installed, so no score. Deliberate mutants instead: 5 sampled across the 5 riskiest behaviors (FR-003 argument drop, FR-007 load default, FR-004 app path, FR-002 stored depth, FR-007 daemon fallback). Not exhaustive. Each was restored byte for byte (`git diff --quiet` on the file) and the suites re-run green afterwards (core lib 2297 passed; `mcp` 328; `mcp_create_session` 50); the tree is clean.

| Mutant | Behavior | Survived | Judgment |
| --- | --- | --- | --- |
| `core/src/mcp/tools.rs` `STANDING_ARGUMENTS` drops `"depth"` for a second `"coordinator"` | U13 / FR-003 | No | Caught by `a_role_depth_or_coordinator_argument_is_dropped_by_the_parser` |
| `daemon/src/mcp/tools.rs:2894` stored depth `depth` to `depth + 1` | A3 / FR-002 | No | Caught by `a_created_session_is_stored_as_a_worker_at_its_locations_depth` and `a_coordinator_caller_creates_workers` |
| `daemon/src/server.rs:1889` app session standing to `worker(Depth(0))` | A4 / FR-004 | **Yes** | Real survivor: no test covers an app-created session's stored standing (finding 2). Run against `mcp`, `mcp_create_session`, `session_start`, `structured_default`, `restore_keeps_kind`, `session_records_restore` |
| `core/src/store.rs:555` `unwrap_or(Role::Worker)` to `Role::Coordinator` | U5 / FR-007 | **Yes** | Real survivor, security relevant (finding 3) |
| `daemon/src/mcp/tools.rs:3385` fallback depth to `Depth(0)` | A10 / FR-007 | Yes | Unreachable in tests because the catalog fills standing after load; equivalent as tested, defensive code (finding 5) |

Coverage: not run (`coverage-diff` needs `mise` and `cargo-llvm-cov`, neither available).

## Traceability

Claimed test names in the test list all exist and pass (A1-A10 and the A10 core test were opened; U1-U13 map to tests named in the cycle log, but the test list's `test` column for U1-U13 is empty, so the list does not itself prove it).

| Criterion | Tests | End to end |
| --- | --- | --- |
| US1-1 (worktree from `default` is worker, depth 1) | A1 | Yes, but asserts state, not the answer (finding 6) |
| US1-2 / FR-003 (role passed is ignored) | A2, U13 | Yes |
| US1-3 (session from depth-1 worktree) | A3 | Yes |
| US1-4 / FR-004 (app worktree and session are worker) | A4 | Partial: worktree only; session path untested (finding 2) |
| US1-5 / FR-008 (refused create records nothing) | A5 | Yes |
| US2-1, US2-2 | A6, A7 | Yes |
| US2-3 / FR-005 | A8 | Yes |
| US2-4 / SC-005 | A9, `lowering_the_maximum_moves_no_stored_role` | Yes |
| US2-5 / FR-007 | A10 + core `standing_of` test | Partial: link half core only (finding 5); depth-only record unpinned (finding 3) |
| US3-1 (no `Role::of`, `lead`, `bot`) | A11 | No test (finding 4) |
| US3-2 (descriptions say coordinator/worker) | A12 | No test (finding 4) |

Untested criteria: US3-1, US3-2 (no test), US1-4 session half. FR-002 coordinator-caller is covered by an unlisted test. FR-009 (daemon test of refusal and report together, core test of link role and old record): covered. Tests tracing to nothing: none found.

## What was not audited

- Mutation was not measured with a tool (`cargo-mutants` absent); only 5 hand-picked mutants ran, none on `worktree_parent.rs` record/retire/reconcile/prune (U8-U10) or `catalog.rs` save and load.
- The full workspace suite, clippy and `scripts/tests/*.test.sh` were not run; only core lib and the daemon `mcp` and `mcp_create_session` targets (plus the five other daemon targets in the M1 run). The PR notes host-only failures (`git_credential`, `gh_shim`, `history_damaged`, `orchestrator`, `structured_session`, `terminal_history_store`) which were not re-checked.
- `crates/micold-e2e/tests/tokens/mcp_depth.rs` needs a cluster and was not run (the PR says it was compile-checked only). The A6/A8 end-to-end check against a real token session is unverified.
- Coverage was not run (`mise` and `cargo-llvm-cov` unavailable). No `cargo-nextest`.
- Git ordering of test versus source is unverifiable: one squashed commit.
- Smell pass was done by one reader, not a fresh-context subagent; the daemon files other than `mcp_stored_role.rs`, `mcp_create_session.rs`, `mcp_depth_limit.rs` and `mcp_worktree_parent_neighbourhood.rs` were only checked for mechanical `standing: None` edits.
- Performance, load and concurrency (the spec's "several sessions create at once" edge case): no test, not assessed.
