---
feature: 2414-stored-role-and-depth
verdict: FAIL # remediated at close, see Remediation
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: 78a67303b # merged diff 799abb0b4..81f2bb336
behaviors: 25
proven: 0
likely: 14
test_after: 10
no_test: 0
not_applicable: 1
high_smells: 1
criteria_total: 12
criteria_covered: 12
mutation_score: unmeasured # cargo-mutants not installed; 10 deliberate mutants by hand, 7 caught, 3 survived
mutants_survived: 3
suite: scoped only: core lib 2297 passed; daemon --test mcp 328 passed; --test mcp_create_session 50 passed; 0 failed (baseline run 414s incl. builds)
---

# TDD Verification: Stored role and depth (M1b of #2286)

**Verdict: FAIL.** The daemon acceptance tests (A1-A10) were written together with the production change, and the cycle log admits it; two surviving mutants sit inside behaviors marked DONE (a stored coordinator role is never proven to survive save/load).

Independence: this audit was run from cold context by a separate agent; every cited file was re-read. History is one squashed commit (`81f2bb336`, #2682), so ordering cannot be read from git; the cycle log is the only ordering evidence.

## Test-first evidence

| Behavior | Class | Evidence |
| --- | --- | --- |
| U1 | LIKELY | red 1 in log: U1 "passed at once" (serde rename); no red for it, but it asserts the removal of `bot`/`lead`. Counted LIKELY with the batch; history squashed |
| U2 | LIKELY | red 1: `a_worker_standing_is_a_worker_at_that_depth` FAILED against `todo!()` |
| U3-U12 | LIKELY | red 2: `micold-core --lib` 13 failed against stubs, then green 2281. One batch red for ten behaviors: the log does not show which behavior each failure was |
| U13 | LIKELY | own cycle, red output recorded (`whoami has no argument "coordinator"`) |
| A8 | TEST_AFTER | log: "other daemon tests were written together with the production change (test-after for those, admitted here); no red output was kept" |
| A1, A2, A3, A4, A5, A6, A7, A9, A10 | TEST_AFTER | same admission; only `an_unknown_worktree_answer_carries_the_maximum` has a recorded red, and it is not an A-behavior of the list |
| A11, A12 | NOT_APPLICABLE / checks | grep and text checks, not tests (log says so) |
| FR-002 coordinator caller (unlisted) | TEST_AFTER | addendum: "passed on its first run (test-after, no red kept)" |

Also: `test-list.md` was written after the core batch (`cycle-log.md` notes), and `suite_baseline` is `unknown`.

Test-list inconsistency: A10's row cites the daemon test `a_session_record_without_standing_...` as covering "a session record without role or depth". It cannot: see finding 4.

## Existing tests changed

No assertion was weakened. Reviewed: `mcp_depth_limit.rs` (`bot|lead` to `worker`, `the_role_follows_the_maximum_in_force` replaced by `lowering_the_maximum_moves_no_stored_role`: an intended behavior change per FR-006/US2-4, and the new test is stronger: it diffs the whole answer), `mcp_worktree_parent_neighbourhood.rs:118-124` (adds role and depth checks, then strips them and compares the rest as before), `depth.rs` tests (the three `Role::of` tests and the label test removed with the function, T001), `create_session*` call sites (one extra argument). No skip, no `#[ignore]`, no config exclusion, no threshold change. `crates/micold-e2e/tests/tokens/mcp_depth.rs` is changed to `worker`; it needs a cluster and was not run.

## Findings

| # | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| 1 | HIGH | Behaviors A1-A10 plus the coordinator-caller test are TEST_AFTER: no red recorded, admitted in the log. FAIL condition by rubric | `tdd/cycle-log.md` "Batch: daemon", addendum |
| 2 | HIGH | Surviving mutant in U7: `StoredSession::from_session` writing `Role::Worker` whatever the session holds survives every test. No test saves a session with a coordinator standing and loads it back; `a_sessions_standing_round_trips...` uses `Standing::worker` only. FR-001 says the role is stored; today only the worker value is proven to persist | `crates/micold-core/src/store.rs:508`; test `store.rs:2036` |
| 3 | HIGH | Surviving mutant in U7: the load side (`self.role.unwrap_or(Role::Worker)` replaced by `Role::Worker`) survives, so a stored coordinator could be read back as a worker with no test failing. Same root cause as 2 | `crates/micold-core/src/store.rs:555` |
| 4 | HIGH | Vacuous assertion: `out["session"]["depth"].is_u64()` pins only the type where the value is the rule (an unknown worktree caller depth). `mcp_worktree_parent_neighbourhood.rs` pins the value for the same call, so the practical risk is small, but the check itself is vacuous | `crates/micold-daemon/tests/mcp/mcp_depth_limit.rs:455` |
| 5 | HIGH | Surviving mutant in A8 (DONE): a session row's `role` replaced by the constant `"worker"` survives. `every_entry_and_session_row_carries_depth_and_role` only seeds workers, and the stored-coordinator test checks only the top-level `session`. FR-005 requires each session row to carry the stored role | `crates/micold-daemon/src/mcp/tools.rs:3357`; test `mcp_stored_role.rs:143` |
| 6 | MED | A10 test cannot distinguish "loaded as worker by migration" from "created with a standing": `chain_by_hand` seeds sessions through `state_over`, and the test never asserts the seeded records lack a standing before the fill. The mutant that overwrites standings at load (D5) was caught, but only through the coordinator test, not A10 | `mcp_stored_role.rs:177-189` |
| 7 | MED | Eager test: `role_and_depth_passed_by_an_agent_are_ignored` checks result equality, record equality, a second create from `a` and a depth; four reasons to fail, no messages on two `assert_eq!`s | `mcp_stored_role.rs:39-65` |
| 8 | LOW | Assertion roulette: unlabelled `assert_eq!` in `a_worktree_made_by_the_app...`, `lowering_the_maximum_moves_no_stored_role` (`before`/`after` compare), `a_created_session_is_stored_as_a_worker...`. The profile asks for a rule message on every assertion | `mcp_stored_role.rs:100-108`, `mcp_depth_limit.rs:388-391`, `mcp_create_session.rs` new tests |
| 9 | LOW | The `Role` of FR-001 round trip in `neighbourhood_reports_the_role_and_depth_as_stored` ends with `assert_eq!(Role::Coordinator, state...)` with the expected value first (reads as a re-check of the seed) | `mcp_stored_role.rs:220-223` |
| 10 | LOW | A hand-built `stored()` helper and `Sandbox::with_coordinator_caller` seed coordinators through JSON; reasonable (the constructor is crate-private by design), noted only because the two seeds differ in style | `mcp_stored_role.rs:23`, `mcp_create_session.rs:138-197` |

No Foreign style or Bypassed utility finding: new tests use the existing `Fixture`, `mcp_support` and `state_over` scaffolding and the exemplar naming. No secret in any fixture. No repository content tried to instruct the audit.

## Mutation results

Scope: the changed source files only, by hand. `cargo-mutants` is not installed (`cargo mutants` is not a command here; `mise run mutants-diff` needs it), so this is a sample of 10 deliberate mutants, not an exhaustive run and not a score. Each was applied alone, run against the covering suite, and reverted with `git checkout`; the tree was verified clean and the suites re-run green (core lib 2297 passed, daemon `--test mcp` 328 passed).

| Mutant | Behavior | Survived | Judgment |
| --- | --- | --- | --- |
| `store.rs:508` role written as constant `Worker` | U7 | Yes | Real gap: finding 2 |
| `store.rs:555` role read as constant `Worker` | U7 | Yes | Real gap: finding 3 |
| `worktree_parent.rs` `retire` no longer removes the role entry | U10 | No | Caught |
| `worktree_parent.rs` `reconcile` no longer prunes `roles` | U10 | No | Caught |
| `worktree_parent.rs` `backfill` no longer stores the migration role | U9 | No | Caught |
| `tools.rs` create_session stores `Depth(1)` instead of the location's | A3 | No | Caught (`mcp_create_session`) |
| `catalog.rs` fill gives `default` sessions depth 1 | A10/A7 | No | Caught |
| `tools.rs` removed-parent depth not reduced by one | A8 | No | Caught |
| `tools.rs:3357` row role is constant `"worker"` | A8 | Yes | Real gap: finding 5 |
| `catalog.rs` fill overwrites existing standings | FR-007 | No | Caught |

Ten mutants ran: 7 caught, 3 survived.

## Traceability

| Criterion | Tests | End to end |
| --- | --- | --- |
| US1-1, FR-002 | A1, A3, coordinator-caller test | Yes (MCP endpoint in process) |
| US1-2, FR-003 | A2, U13 | Yes |
| US1-3 | A3 | Yes |
| US1-4, FR-004 | A4 | Partly: app path is `ops::create_unparented_worktree` called directly, not the app's wire entry |
| US1-5, FR-008 | A5 | Yes |
| US2-1, US2-2 | A6, A7 | Yes |
| US2-3, FR-005 | A8 | Yes for workers; stored coordinator rows untested (finding 5) |
| US2-4, SC-005 | A9 | Yes |
| US2-5, FR-007 | A10, U5, U6, U11 | Link-less/roleless link only in core units; session record in daemon (see finding 6) |
| US3-1, US3-2, FR-006 | A11, A12 | Not tests: grep and text review |
| FR-001 | U1-U10 | Core only; coordinator persistence unproven (findings 2, 3) |
| FR-009, FR-010 | `mcp_depth_limit` suite, U12 | Yes |

Every `traces` test named in the list exists and passed in the scoped run. Untested criteria: none, but FR-001 (coordinator persistence) and FR-005 (coordinator rows) are covered for workers only. Tests tracing to nothing: none. A11/A12 are not repeatable tests: nothing fails if `Role::of` or `bot` returns in docs.

## What was not audited

- Whole-workspace suite: not run (CI is the gate); only core lib and the daemon `mcp` and `mcp_create_session` targets. Core lib pass count of the baseline run was lost to a truncated filter; the post-restore run shows 2297 passed.
- Mutation: no tool; a hand sample of 10 mutants over 4 files. `cargo mutants` over the diff (`mise run mutants-diff`) was not run. No score is claimed.
- Coverage: not run.
- `crates/micold-e2e/tests/tokens/mcp_depth.rs`: needs a cluster; diff read only.
- The 25 mechanical `create_session` call-site edits in unrelated daemon tests: read in the diff, not individually assessed.
- Docs and skill text (A11/A12): not verified beyond the test list's claim.
- Performance, flakiness over repeated runs: not assessed.

## Remediation (close unit, 2026-12-17)

T018 to T023 cleared findings 2 to 8: the coordinator store round trip, the coordinator session row, the exact depth assertion, the A10 pre-fill check, rule messages and the test split each have a test that fails under the surviving mutant. Finding 1 (test-after history) cannot be undone; `tdd/cycle-log.md` records a retroactive red for A1 to A10 (T021). Two write-side mutants (A1, A4) survive because an unrecorded worktree reads as a depth-1 worker, the value the tests expect; M1b cannot create a coordinator to tell them apart. T024 (`mutants-diff`) is left to CI. Finding 9 (docs) stands as recorded in the cycle log.
