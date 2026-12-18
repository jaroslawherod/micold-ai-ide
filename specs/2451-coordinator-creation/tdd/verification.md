---
feature: 2451-coordinator-creation
verdict: PASS_WITH_GAPS
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: abdf19958 # M1 head; the audit ran in the close unit on top of it
behaviors: 11
proven: 0
likely: 10
test_after: 0
no_test: 0
not_applicable: 1
high_smells: 0
criteria_total: 17 # FR-001..FR-012, SC-001..SC-005
criteria_covered: 16 # FR-011 is a non-requirement (M12b), no test by design
mutation_score: unmeasured # no mutation tool in this environment; 7 deliberate mutants, 7 caught
mutants_survived: 0
suite: "targeted: core lib 53 passed at abdf19958 (52 after T019); daemon lib (tokens, db::coordinators) 23 passed, 1 ignored; orchestrator target (ws_coordinators, ws_viewer, store_migrations) 46 passed, 1 ignored"
---

# TDD Verification: Coordinator creation and project selection

**Verdict: PASS_WITH_GAPS.** No HIGH smell, every criterion reaches a test through `/api/ws`, and all seven deliberate mutants were caught; the gap is ordering: the feature landed in one commit with its tests (`3e58fab50`), so every red the cycle log records is `LIKELY`, not `PROVEN`.

The audit ran in the close unit, a fresh context that did not write the tests, without a separate subagent for the smell pass (none could be started in this run).

## Test-first evidence

No `tdd/test-list.md`: the behaviours are the test tasks of `tasks.md` and the review-fix tests, audited against `spec.md`.

| Behavior | Class | Evidence |
| --- | --- | --- |
| T001 model rules | LIKELY | cycle log: 8 of 9 failed against stubbed bodies (output quoted); test and source in `3e58fab50` |
| T003 memory store | LIKELY | cycle log: 6 of 7 failed against a stub; same commit |
| T005 migration 0018 | LIKELY | cycle log: `no such column: name` at `store_migrations.rs:465`; same commit |
| T007 SQL store | LIKELY | cycle log: 11 of 11 failed on `todo!()`; same commit |
| T009 `implicit` naming | LIKELY | cycle log: left `("", None)` right `("implicit", None)`; same commit |
| T010 e2e `ws_coordinators` | LIKELY | cycle log: 6 of 7 failed against stub arms; same commit |
| T011 wire and classify | LIKELY | cycle log: compile errors E0599/E0422 (no variant yet); same commit |
| T011 MCP no-tool test | NOT_APPLICABLE | passes before any code by design: it pins an absence (FR-006) |
| T013 service | LIKELY | cycle log: 5 of 5 failed against stubs; same commit |
| T016 daemon-link guard | LIKELY | cycle log: failed with a planted name in `envelope.rs`, reverted |
| Review A-F1 / A-F2 fixes | LIKELY | cycle log: reds quoted (`Err(NotFound)` vs `Err(ReservedName)`, E0609); test and fix together in `451b7b910` |

The cycle log does not record the exact command of each red, and the history cannot show order inside one commit: hence `LIKELY` throughout.

**Existing tests changed.** `crates/micold-daemon/tests/orchestrator/ws_viewer.rs:31`: the harness now allows a session burst of 1000 (was the default 100) because the test sends every request kind, two more now, in one second. Before: `..fast()` limits; after: `session_request_burst: 1000`. No assertion was removed or loosened; the test still asserts each kind's answer. Not a weakening (finding 3). `classify.rs` gained two kinds in `KINDS` and `sample`, which widens the existing `every_kind_is_classified…` test rather than narrowing it.

**Tasks against evidence.** T001-T018 are ticked and each behavioural task has a recorded red; none is unticked with its behaviour done.

## Findings

| # | Severity | Finding | Evidence | State |
| --- | --- | --- | --- | --- |
| 1 | MED | Redundant test: `the_reserved_name_cannot_reach_the_store` asserted `NewCoordinator::new("implicit")` is `ReservedName`, which `coordinator.rs::implicit_is_reserved_but_implicit_in_another_case_is_allowed` already pins at the same level; it never touched the store its name claims | `crates/micold-core/src/orchestrator/store.rs:705` (at `abdf19958`) | fixed in the close PR (T019) |
| 2 | MED | Implementation coupled: the daemon-link guard reads source text for four names; a variant carrying the request under another name would pass it | `crates/micold-daemon/tests/orchestrator/ws_coordinators.rs:294` | accepted: decision D6 (link messages are typed enums, nothing to send); the MCP side is a behavioural test (`mcp/tools.rs`) |
| 3 | LOW | Existing harness limit raised (burst 100 to 1000), assertions unchanged | `crates/micold-daemon/tests/orchestrator/ws_viewer.rs:31` | recorded, no change |
| 4 | LOW | `assert!(len() == 1)` hid the actual count on failure | `crates/micold-daemon/tests/orchestrator/ws_coordinators.rs:175` | fixed in the close PR (T020): `assert_eq!` |
| 5 | LOW | `rows[0]` assumes the store holds only the test's coordinator (no `implicit` row, since no unit starts) | `ws_coordinators.rs:183,257` | recorded; the assertion fails loudly if that changes |

Properties: the suite is fast (the coordinator tests run in under 6 s together), isolated (temp dirs, a fresh tenant for the PostgreSQL test), and deterministic except the two concurrency tests, whose assertions hold for any interleaving (`concurrent_creates_of_one_name_yield_one_row`, `concurrent_sets_leave_one_whole_list` in `db/coordinators.rs`).

## Mutation results

No mutation tool (`cargo mutants` is not installed here). Deliberate mutants, one at a time, each restored with `git checkout` and the suites re-run green afterwards:

| Mutant | Behavior | Survived | Judgment |
| --- | --- | --- | --- |
| `coordinator.rs:61` name limit `> 128` to `> 129` | T001 | No | caught by `a_name_of_128_bytes_is_allowed_and_129_is_not` |
| `coordinator.rs:104` drop the `implicit` set guard | A-F1 | No | caught by `set_projects_of_the_implicit_coordinator_is_refused_reserved` (memory store) |
| `classify.rs` coordinator requests `Write` to `Read` (viewer may write) | T011 | No | caught by `the_coordinator_requests_are_writes_for_no_daemon` and `every_kind_is_classified…` |
| `tokens.rs:549` registry check always passes | T013 | No | caught by two service tests |
| `tokens.rs:520` audit an unchanged set | T013 | No | caught by `a_changed_selection_is_audited_once…` |
| `db/coordinators.rs:39` unique violation not mapped to `DuplicateName` | T007 | No | caught by `a_duplicate_name_is_refused_with_no_rows` and the concurrent-create test |
| `tokens.rs:549` registry check always passes, e2e only | T010 | No | caught by two `ws_coordinators` tests through `/api/ws` |

Sampled: 7 mutants over the 6 highest-risk behaviours (permission, registry check, audit, uniqueness, reserved name, input limit). Not exhaustive.

## Traceability

| Criterion | Tests | End to end |
| --- | --- | --- |
| FR-001 record, unique name, `implicit` reserved | `coordinator.rs` tests, `db/coordinators.rs::a_duplicate_name…`, `concurrent_creates…`, e2e `invalid_input…` | Yes |
| FR-002 `coordinator_projects` | SQL store tests, migration test | Yes |
| FR-003 create, atomic, template accepted | `a_failed_selection_insert_rolls_the_coordinator_row_back`, wire tests, e2e `owner_and_operator_create…` | Yes |
| FR-004 set, atomic, unknown refused | `concurrent_sets_leave_one_whole_list`, PostgreSQL `concurrent_sets_chain…` (CI), e2e `invalid_input…` | Yes |
| FR-005 registry check | service `a_creation_is_audited_once_and_an_unknown_project…`, e2e `invalid_input…` | Yes |
| FR-006 user-only, no agent route | `classify` test, `mcp/tools.rs::no_tool_carries…`, e2e viewer and link guard | Yes |
| FR-007 audit once, bounded detail | service tests incl. `the_audit_detail_of_a_large_change…`, e2e `each_change_is_audited_once…` | Yes |
| FR-008 one `implicit` record | `ensure_coordinator_names_the_row_implicit…`, migration test, set of `implicit` refused (both stores, e2e) | Yes |
| FR-009 restart, both dialects | `a_created_coordinator_reads_back_after_reopening_the_file`, migration test (PostgreSQL in CI), e2e restart | Yes |
| FR-010 store enforces limits | memory and SQL `an_over_limit…` tests | Store level (by design) |
| FR-011 no enforcement in M12a | none: a non-requirement | n/a |
| FR-012 `Access::Write` | `classify` test, e2e viewer `forbidden` | Yes |
| SC-001 | e2e `owner_and_operator_create_coordinators_that_survive_a_restart`, `ensure_coordinator…` | Yes |
| SC-002 | e2e `invalid_input_is_refused_and_leaves_the_store_unchanged` | Yes |
| SC-003 | e2e `each_change_is_audited_once…` | Yes |
| SC-004 | e2e `a_viewer_is_forbidden…`, link guard, `mcp/tools.rs` | Yes |
| SC-005 | `ws_coordinators.rs` (in-process orchestrator; no kind-cluster scenario applies) | Yes |

Untested criteria: none (FR-011 excluded by definition). Tests tracing to nothing: none.

## What was not audited

- PostgreSQL: the migration test's PostgreSQL leg and `postgres_concurrent_sets_chain_their_before_and_after` need `MICOLD_TEST_POSTGRES_URL`; they ran in CI only, not here.
- Mutation testing by a tool: unmeasured; only the 7 deliberate mutants above.
- Coverage: not run (`mise run coverage-diff` unavailable in this environment).
- The whole workspace suite: only the targets the feature touches (CI runs the rest).
- Performance and load: no criterion, not assessed.
