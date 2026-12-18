---
feature: 2450-unit-record
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against
verified_at: 9da32d103 # code under audit merged in 14d670d5f; branch commits ece4af572 and c821d2b6a read for ordering
behaviors: 19
proven: 0
likely: 0
test_after: 19
no_test: 0
high_smells: 0
high_findings: 2
criteria_total: 21 # 8 acceptance scenarios, FR-001 to FR-010, SC-001 to SC-003
criteria_covered: 21 # 3 only partly (US1-5, US2-2, US1-2 through the orchestrator)
mutation_score: 69 # deliberate mutants, 11 of 16 caught; cargo-mutants is not installed, so this is a sample, not a tool score
mutants_survived: 5 # 1 HIGH, 2 LOW, 1 spec-silent, 1 equivalent
suite: 526 passed, 0 failed, 1 ignored (Postgres URL), scoped runs only; about 214 s for the core and daemon lib runs including build wait, 31 s for the integration run
---

# TDD Verification: Unit record in the orchestrator store, minimal (#2450)

**Verdict: FAIL.** A deliberate mutant in FR-003 survives (`directory.rs:1524`: recording a unit for a non-structured AI CLI start), and no test-first evidence exists for any behavior (no `tdd/` artifacts, and the first branch commit carries tests together with the full implementation).

Stage that failed: question 1 (did the tests come first) and question 3 (would they catch a bug). Questions 2, 4 and 5 are mostly sound: no HIGH smells, every criterion reaches a test, the suite is fast and deterministic.

This session did not write the tests; every file was re-read cold.

## Test-first evidence

There is no `tdd/test-list.md` and no `tdd/cycle-log.md`, so there is no recorded red for any behavior. Behaviors below are derived from `tasks.md` T001, T004, T008, T009 and the test names. Fail closed: no recorded red is `TEST_AFTER`.

History read: the PR is squashed into `14d670d5f`, but the two branch commits are still reachable.

- `ece4af572` (wip, T001-T009 partial): adds tests AND the real implementation of `unit.rs`, `store.rs` (`MemoryUnitStore`), `db/units.rs` (`SqlUnitStore`, 458 lines, no `todo!()`), the migrations and fixtures, plus the start-path tests with a no-op `record_unit` stub. No test-only commit exists for the model or the stores.
- `c821d2b6a` (feat): implements `record_unit`, wires `tokens.rs` and `mod.rs`, and edits `ws_units.rs` in the same commit.

Discrepancy with `tasks.md`: T004 says the `SqlUnitStore` stub has `todo!()` bodies "so Red is a failing assertion". `git show ece4af572:crates/micold-daemon/src/orchestrator/db/units.rs` has no `todo!`/`unimplemented!`. T001-T011 were ticked `[x]` in `c821d2b6a` with no list or log behind them.

| #   | Behavior                                                     | Class      | Evidence                                                                                                       |
| --- | ------------------------------------------------------------ | ---------- | -------------------------------------------------------------------------------------------------------------- |
| B1  | `NewUnit` refuses empty project or worktree (core)           | TEST_AFTER | no red; tests and `unit.rs` source land together in `ece4af572`                                                |
| B2  | `UnitState` `as_str`/`parse` round trip                      | TEST_AFTER | same                                                                                                           |
| B3  | serialized `UnitRecord` names no daemon                      | TEST_AFTER | same                                                                                                           |
| B4  | `MemoryUnitStore` semantics (8 tests, `store.rs:590-694`)    | TEST_AFTER | same commit as the store                                                                                       |
| B5  | SQL: create, one implicit coordinator                        | TEST_AFTER | tests and `SqlUnitStore` in one commit, no stub                                                                |
| B6  | SQL: rows survive a reopen with attempt, state, PR           | TEST_AFTER | same                                                                                                           |
| B7  | SQL: second live refused; set running beside live refused    | TEST_AFTER | same                                                                                                           |
| B8  | SQL: ended unit makes room, old row unchanged                | TEST_AFTER | same                                                                                                           |
| B9  | SQL: unknown state skipped, others load                      | TEST_AFTER | same                                                                                                           |
| B10 | SQL: two concurrent raises both count                        | TEST_AFTER | same                                                                                                           |
| B11 | SQL: daemon removal keeps the row                            | TEST_AFTER | same                                                                                                           |
| B12 | SQL: NotFound, empty names, PR below 1                       | TEST_AFTER | same                                                                                                           |
| B13 | start path: worker start records a running unit keyed `.`    | TEST_AFTER | no red recorded; history shows the test with a no-op `record_unit` stub in `ece4af572`, source in `c821d2b6a`, so ordering is consistent with test-first but unproven |
| B14 | start path: start after `done` creates a second row          | TEST_AFTER | same as B13                                                                                                    |
| B15 | start path: terminal and refused start record nothing        | TEST_AFTER | same as B13                                                                                                    |
| B16 | start path: row survives an orchestrator restart             | TEST_AFTER | same as B13                                                                                                    |
| B17 | US2: start result and record name no daemon                  | TEST_AFTER | same as B13; test body changed in `c821d2b6a` (finding 5)                                                      |
| B18 | hook: store failure or lost race does not fail the start     | TEST_AFTER | `directory.rs` test and stub in `ece4af572`, hook in `c821d2b6a`; no red                                       |
| B19 | hook: start beside a live unit records nothing               | TEST_AFTER | same as B18                                                                                                    |

Pre-existing tests: none removed, loosened, skipped or excluded. `git diff 14d670d5f^ 14d670d5f -- crates` deletes only a re-export line and a constructor expression in `orchestrator/mod.rs`. No threshold or mutation scope changed. Tests added by this feature were loosened inside the branch (finding 5).

`tasks.md`: T001-T011 are `[x]` with no behavior list to check them against, so the completion claims are unverified (HIGH, finding 2). T012 and T013 are unticked and are Polish tasks, as stated there.

## Findings

Ordered by severity.

| #   | Severity | Finding                                                                                                                                                                                                                                                                                                                  | Evidence                                                                                          |
| --- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------- |
| 1   | HIGH     | Mutant survives: dropping `structured &&` from the hook guard makes every non-terminal start record a unit, including a non-structured (PTY) AI CLI start. FR-003 limits rows to structured sessions. No test starts a provider session with `structured:false`; the terminal test only uses `kind:"terminal"`, which the earlier resolve step already maps to non-structured. Should assert that a `structured:false` provider start leaves no row. | `directory.rs:1524`; `ws_units.rs:101-120`; mutant L                                              |
| 2   | HIGH     | No test-first evidence: no test list or cycle log; the first commit adds tests with the complete model and both stores; `tasks.md` T004 describes `todo!()` stubs that the history does not contain; T001-T011 ticked without evidence. All 19 behaviors are `TEST_AFTER` under the fail-closed rule.                      | `git show ece4af572 --stat`; `db/units.rs` has no `todo!`; `tasks.md` T004                        |
| 3   | MED      | US1 scenario 5 asks that a daemon refusal such as `no_capacity` leaves no row and reaches the caller unchanged; T008 lists a fake-daemon `no_capacity` case. No test does it (`grep no_capacity` in `ws_units.rs` and the `directory.rs` tests is empty). The unknown-project case asserts only `type == "error"`, so "unchanged" is not pinned for it. The provider case does pin `reason`. | `ws_units.rs:115-118`                                                                             |
| 4   | MED      | US2 scenario 2 says "the start's result and the events it produces". Only the `create_session` reply is searched; no event or catalog message is read.                                                                                                                                                                   | `ws_units.rs:141-163`                                                                             |
| 5   | MED      | The US2 test was loosened in `c821d2b6a` (before: whole reply and `project` must not contain `d1`; after: `session`, `project` and `id` are removed first). The comments justify it (random UUID hex can hold `d1`; local project identity names its daemon by design). The check is still a substring probe on a two-character id, so a leak inside the removed fields is invisible. Prefer a daemon id that cannot occur in a UUID or hex. | `ws_units.rs:150-162`, `git diff ece4af572 c821d2b6a -- crates/micold-daemon/tests/orchestrator/ws_units.rs` |
| 6   | MED      | Bypassed test utility: `directory.rs` defines `StubUnits` (about 80 lines of fully qualified paths) although core ships `MemoryUnitStore`. The counting and failing hooks justify a stub for the failure test, but the "beside a live unit" test could seed `MemoryUnitStore` and assert on `units()` instead of a call count. | `directory.rs` test module, `StubUnits`, `a_session_beside_a_live_unit_records_nothing`           |
| 7   | LOW      | Survivor B: `project.trim().is_empty()` to `project.is_empty()` is not caught; only the worktree is tested with a blank (`" "`). Add a whitespace project case.                                                                                                                                                         | `unit.rs:147`, tests at `unit.rs:213-223`                                                         |
| 8   | LOW      | Survivor H: no test sets an already-live unit to `running`, so refusing that idempotent call would go unnoticed (`id <> $4` guard). FR-004 says "another live unit"; the self case is unpinned in both stores.                                                                                                           | `db/units.rs:188-197`, `store.rs:554-560`                                                         |
| 9   | LOW      | The same scenario list is written twice (core `MemoryUnitStore` tests and SQL tests). Different implementations, so not redundant, but a shared contract function run over both stores would stop the copies drifting.                                                                                                   | `store.rs:590-694`, `db/units.rs:291-457`                                                         |
| 10  | LOW      | `two_concurrent_raises_both_count` uses unexplained literals (5 raises per thread, expected 11) and real threads. Deterministic (final count), not flaky.                                                                                                                                                                 | `db/units.rs:391-410`                                                                             |
| 11  | LOW      | `a_unit_row_survives_an_orchestrator_restart` asserts state only. US1 scenario 2 names attempt 2 and a PR; those are covered at the store level (`rows_survive_a_reopen...`), not through an orchestrator restart.                                                                                                       | `ws_units.rs:122-138`                                                                             |

Smell pass (rubric catalogue, all new test files: `unit.rs`, `store.rs`, `db/units.rs`, `directory.rs` tests, `ws_units.rs`): no assertion-free, tautological, re-implemented, doubled-subject, vacuous, conditional, empty or skipped tests; no sleeps, no real clock in assertions, no snapshots. The two serialization tests (`unit.rs:239`, `ws_units.rs:162`) assert absence of `daemon` on a type that has no such field, so they are a guard against a future field, not a proof of behavior today; acceptable and recorded here so it is not read as more. Names state behavior. Style matches the exemplars (`#[cfg(test)]` block in the source file; integration tests under `tests/orchestrator/` in the shared `main`-style target). The orchestrator integration tests live in the `orchestrator` target, not `main`.

Properties: isolated (tempdir per test, in-process orchestrator), deterministic, fast (the new tests run in well under 6 s), failures name the behavior.

## Mutation results

Tool: none. `cargo mutants` is not installed (`error: no such command: mutants`); the profile names `mise run mutants-diff`, which needs it, and nothing was installed. Deliberate mutants instead, as the rubric allows: 16 single changes, one at a time, in the five files named in the task, each followed by `git checkout -- <file>` and a clean `git status` (verified after every mutant), then a final green re-run of all three scoped suites (293 core orchestrator lib, 198 daemon orchestrator lib, 35 integration passed with 1 ignored).

Score: 11 of 16 caught (69%), sample only, not comparable to a tool score. Not sampled: `tokens.rs` and `mod.rs` wiring, migrations, `decode` error branches, the `spawn_blocking` plumbing.

| Mutant                                                           | Behavior | Survived | Judgment                                                                                          |
| ---------------------------------------------------------------- | -------- | -------- | ------------------------------------------------------------------------------------------------- |
| A `unit.rs` parse `"done"` to `Stopped`                          | B2       | No       | Caught by the round-trip test                                                                     |
| B `unit.rs:147` project `trim` dropped                           | B1       | Yes      | LOW, finding 7; real but narrow                                                                   |
| C `store.rs:566` `pr < 1` to `pr < 0`                            | B4       | No       | Caught, boundary pinned                                                                           |
| D `store.rs` attempt `+1` to `+2`                                | B4       | No       | Caught                                                                                            |
| E `store.rs:554` running guard to `Stopped`                      | B4       | No       | Caught                                                                                            |
| F `db/units.rs:150` `live_unit` drops `state = 'running'`        | B13/B14  | No       | Caught only by `ws_units::an_ended_unit_makes_room_for_a_second_row`; the SQL tests never call `live_unit` on an ended row (single-layer coverage, worth a SQL-level case) |
| G `db/units.rs:235` raise `+1` to `+2`                           | B10      | No       | Caught by three tests                                                                             |
| H `db/units.rs:190` `id <> $4` made always true                  | B7       | Yes      | LOW, finding 8                                                                                    |
| I `db/units.rs:225` set_pr missing row not NotFound              | B12      | No       | Caught                                                                                            |
| J `db/units.rs:166` `units()` order reversed                     | B5       | Yes      | Spec is silent on order; not a finding                                                            |
| K `db/units.rs:40` unique violation not mapped to `LiveUnitExists` | B7    | No       | Caught                                                                                            |
| L `directory.rs:1524` drop `structured &&`                       | B13/B15  | Yes      | HIGH, finding 1: FR-003 behavior marked done, no test                                             |
| M `directory.rs:1051` root keyed `""` not `.`                    | B13/B18  | No       | Caught by the hook unit test (the daemon-lib run stops at the first failing binary, so the integration test was not run for this mutant) |
| O `directory.rs:1059` live-unit check skipped                    | B19      | No       | Caught by the stub test only; with the real store the unique index hides it (equivalent end to end) |
| P `directory.rs:1524` drop `*kind != Terminal`                   | B15      | Yes      | Equivalent: a terminal kind already resolves to non-structured at `directory.rs:1399-1409`        |
| Q `db/units.rs:119` starting attempt `1` to `2`                  | B5       | No       | Caught by four tests                                                                              |

## Traceability

Real entry point = `/api/ws` `create_session` through the in-process orchestrator (`ws_units.rs`). The store operations (raise, set state, set PR) have no orchestrator entry point in this milestone, so the store trait is their entry point.

| Criterion                                          | Tests                                                                                              | End to end                                  |
| -------------------------------------------------- | -------------------------------------------------------------------------------------------------- | ------------------------------------------- |
| US1-1 worker start, coordinator and unit row       | `a_worker_start_records_a_running_unit_keyed_by_the_root`                                          | Yes                                         |
| US1-2 restart keeps attempt, state, PR             | `a_unit_row_survives_an_orchestrator_restart` (state only), `rows_survive_a_reopen_with_attempt_state_and_pr` | Partly: attempt and PR not through restart (finding 11) |
| US1-3 ended unit, new row at attempt 1             | `an_ended_unit_makes_room_for_a_second_row`, SQL and memory equivalents                            | Yes                                         |
| US1-4 terminal and beside-live record nothing      | `a_terminal_and_a_refused_start_record_nothing`, `a_worker_start_records...` (beside), `a_session_beside_a_live_unit_records_nothing` | Yes; non-structured provider start untested (finding 1) |
| US1-5 daemon refusal: no row, refusal unchanged    | `a_terminal_and_a_refused_start_record_nothing` (unknown project, unknown provider)                | Partly: no `no_capacity` case (finding 3)   |
| US1-6 raise attempt keeps state and PR             | `raising_the_attempt_keeps_state_and_pr`, SQL reopen and concurrent tests                          | Store level only (no entry point by design) |
| US2-1 serialized record has no daemon              | `the_serialized_record_names_no_daemon`, `nothing_the_start_returns_or_stores_names_the_daemon`    | Yes                                         |
| US2-2 start result and events name no daemon       | `nothing_the_start_returns_or_stores_names_the_daemon` (reply only)                                | Partly: events not read (finding 4)         |
| FR-001 one implicit coordinator                    | `the_implicit_coordinator_is_created_once`, `a_started_unit_is_stored_with_one_implicit_coordinator` | Store level                                 |
| FR-002 unit fields                                 | `a_started_unit_is_running_at_attempt_one_without_a_pr`, `a_started_unit_is_stored...`             | Yes via US1-1                               |
| FR-003 start path records structured sessions only | `a_worker_start_records...`, `a_terminal_and_a_refused...`                                         | Partly: mutant L survives (finding 1)       |
| FR-004 one live unit per worktree                  | `a_second_live_unit_on_a_worktree_is_refused`, `setting_running_beside_a_live_unit_is_refused`     | Store level plus beside-live start          |
| FR-005 update state, PR, raise; NotFound           | `an_unknown_unit_is_not_found`, `a_pr_below_one...`, `two_concurrent_raises_both_count`            | Store level                                 |
| FR-006 survives restart, both dialects             | `rows_survive_a_reopen...`, restart test, `store_migrations` chain over `v0017.sql` fixtures       | SQLite yes; PostgreSQL chain only, test ignored here (no URL) |
| FR-007 daemon kept on removal                      | `removing_the_daemon_keeps_the_row`                                                                | Store level                                 |
| FR-008 unknown state skipped                       | `a_row_with_an_unknown_state_is_skipped_and_the_others_load`                                       | Store level                                 |
| FR-009 no daemon in any serialized form           | see US2-1, US2-2                                                                                   | Partly                                      |
| FR-010 empty names, PR below 1 refused             | `a_new_unit_refuses_an_empty_project_or_worktree`, `empty_names_and_a_pr_below_one_are_refused`    | Store level (survivor B, finding 7)         |
| SC-001, SC-002, SC-003                             | as above                                                                                           | SC-002 `no_capacity` and SC-003 events are the partial cases |

Untested criteria: none outright. Tests tracing to nothing: none. There is no test list, so no `traces` claim could be checked for a lie; claims in `tasks.md` T008 that are not met: the fake-daemon `no_capacity` case and "stub's `start_unit` is called once" for the live race beyond the failing-store test (the latter is present).

## What was not audited

- No cycle log or test list exists, so no red output, no `traces` column and no `DONE` states were available.
- Mutation: `cargo-mutants` not installed; only 16 hand-picked mutants in `unit.rs`, `store.rs`, `db/units.rs`, `directory.rs`. `tokens.rs`, `mod.rs`, migrations and most error paths were not mutated.
- The PostgreSQL migration chain test and PostgreSQL behavior of `SqlUnitStore` (shared `Any` SQL, `COLLATE "C"`): not run, no `MICOLD_TEST_POSTGRES_URL`.
- The workspace-wide suite, clippy and the `scripts/tests` suites: not run, by instruction. Only `micold-core --lib orchestrator::`, `micold-daemon --lib orchestrator::`, and `micold-daemon --test orchestrator -- ws_units:: store_migrations` were run.
- Coverage (`mise run coverage-diff`): not run.
- The sandbox real-runtime acceptance suite: not run; nothing in this feature targets it.
- T012 (quickstart run) and T013 (schema doc) are unticked Polish tasks and were not assessed.
- Performance and load behavior: no criterion, no test, not assessed. A fresh-context subagent was not used for the smell pass.

## Resolution (close PR)

Findings 1, 3 to 8 were answered by tests (T014, T016 to T019); the `structured &&` mutant now fails `ws_units::a_non_structured_provider_start_records_nothing`. Finding 2 (test-first gap) is accepted for the merged M1 and recorded in tasks.md T015. `no_capacity` is not reachable over ws (the start gate lives in the MCP layer), so T016 asserts the `not_ready` refusal instead. Findings 9 to 11 (T020) are deferred, optional. The verdict above is the audit as run, before these fixes.
