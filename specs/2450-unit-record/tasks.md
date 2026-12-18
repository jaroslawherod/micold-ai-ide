---

description: "Task list for the unit record in the orchestrator store (M5 cut)"
---

# Tasks: Unit record in the orchestrator store, minimal (#2450)

**Input**: `specs/2450-unit-record/` (plan.md, spec.md, data-model.md, contracts/unit-store.md, research.md, quickstart.md)

**Tests**: test tasks come before the code they cover (Constitution I).

**Documentation**: no user-facing change; no user-guide task (use the `docs-not-needed` label). T013 checks whether a schema doc lists tables.

**Format**: `[ID] [P?] [Story] Description`. `[P]` = different files, no dependency.

## Phase 1: Foundational (model and trait, core)

- [x] T001 [US1] Write failing core tests for `NewUnit` validation (empty project or worktree), `UnitState` `as_str`/`parse`, `UnitRecord` serialization has no daemon, and `MemoryUnitStore` (implicit coordinator once, `start_unit` attempt 1 running, second live refused, `set_state` to running beside a live unit refused, ended then new row, `set_pr` below 1 refused, `raise_attempt`, NotFound) in `crates/micold-core/src/orchestrator/unit.rs` and `store.rs` test modules
- [x] T002 [US1] Add `unit.rs` (`UnitId`, `CoordinatorId`, `UnitState`, `UnitRecord`, `StoredUnit`, `NewUnit`, `UnitError`) and `pub mod unit` plus re-exports in `crates/micold-core/src/orchestrator/mod.rs`
- [x] T003 [US1] Add the `UnitStore` trait and `MemoryUnitStore` in `crates/micold-core/src/orchestrator/store.rs`, per `contracts/unit-store.md`

## Phase 2: User Story 1 - a started worker has a unit row that outlives the orchestrator (P1) 🎯 MVP

- [x] T004 [US1] Write failing `SqlUnitStore` tests on SQLite (create, restart persistence on a reopened file, second live refused, `set_state` running beside live refused, ended then new row, unknown state skipped, concurrent raises both count, daemon removal keeps the row; NotFound for `set_state`/`set_pr`/`raise_attempt`; empty names and PR below 1 refused) in `crates/micold-daemon/src/orchestrator/db/units.rs` test module, with `pub mod units` in `db/mod.rs` and a `SqlUnitStore` stub (`todo!()` bodies) so Red is a failing assertion, not a compile error (Correction: no `todo!()` stub existed and Red was not recorded; see T015.)
- [x] T005 [US1] Add `crates/micold-daemon/migrations/sqlite/0017_units.sql` and `migrations/postgres/0017_units.sql` (tables and partial unique index of `data-model.md`; `COLLATE "C"` on PostgreSQL)
- [x] T006 [P] [US1] Add fixtures `crates/micold-daemon/tests/fixtures/orchestrator/{sqlite,postgres}/v0017.sql` that seed `coordinators` and `units`, so the existing chain test in `store_migrations.rs` covers them
- [x] T007 [US1] Add `SqlUnitStore` (`start_unit` in one write transaction, unique violation to `LiveUnitExists`, atomic `raise_attempt`, skip-and-log load) in `crates/micold-daemon/src/orchestrator/db/units.rs`; replace the T004 stub
- [x] T008 [US1] Write failing start-path integration tests (worker start records; root start keyed `.`; a start after the unit is `done` creates a second row; terminal, beside-live and refused start record nothing and the refusal reaches the caller unchanged, both for an unknown project and for a daemon refusal such as `no_capacity` from a fake daemon; restart reads the row back; a failing store or a `LiveUnitExists` race leaves the started session intact and the stub's `start_unit` is called once, as unit tests in the `directory.rs` test module on `InProcess::new(..).with_units(stub store)`) in `crates/micold-daemon/tests/orchestrator/ws_units.rs`, `mod ws_units` in `tests/orchestrator/main.rs`; add `InProcess.units`, `with_units` and a no-op `record_unit` stub in `directory.rs` so Red is a failing assertion, not a compile error
- [x] T009 [US2] Write failing tests that the start result and events name no daemon, and that the stored project column and serialized record hold no daemon id, in `crates/micold-daemon/tests/orchestrator/ws_units.rs`
- [x] T010 [US1] Implement the `record_unit` hook (replacing the T008 stub; via `spawn_blocking`, errors logged at `warn`) in `crates/micold-daemon/src/orchestrator/directory.rs`
- [x] T011 [US1] (turns the `ws_units.rs` tests Green; T010 the `directory.rs` unit tests) Build `SqlUnitStore` in `TokenService::open` (`crates/micold-daemon/src/orchestrator/tokens.rs`) and pass `with_units` in `serve_all` (`crates/micold-daemon/src/orchestrator/mod.rs`)

## Phase 3: Polish

- [x] T012 Run quickstart steps 1 to 3 and record results in `specs/2450-unit-record/quickstart.md`
- [x] T013 `grep -rn provisioned_daemons docs`; if a schema doc lists tables, add `coordinators` and `units` there — `grep -rn provisioned_daemons docs` finds nothing: no schema doc lists tables, nothing to add

## Dependencies

T001 -> T002 -> T003 -> T004 -> T005 -> T006/T007 -> T008 -> T009 -> T010 -> T011. T006 (fixtures) is parallel with T007.

## Implementation Strategy

One milestone: US1 (MVP) and US2 share the same hook and test file, and US2 adds almost no code.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 - Unit record in the orchestrator store 🎯 MVP

- **Tasks**: T001–T011
- **Deliverable**: a structured session started through the orchestrator leaves a persistent `running` unit row (one implicit coordinator, attempt 1, daemon kept as placement only) that survives an orchestrator restart, with no daemon id in any result, event or serialized record.
- **Satisfies**: US1 acceptance scenarios 1–6, US2 acceptance scenarios 1–2; FR-001–FR-010; SC-001–SC-003
- **Verify**: `mise run test-core`; `scripts/build-lock.sh cargo test -p micold-daemon units`; `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator store_migrations` (quickstart steps 1 to 3)
- **Depends on**: —
- **Tier**: full

(T012 and T013 are Polish tasks that change no code in the common case: left to the close unit, which does them in the close PR; a schema-doc edit there is a docs change.)

## Phase 4: TDD remediation

Verdict of `specs/2450-unit-record/tdd/verification.md` is FAIL. T014 and T015 are cleared in the close PR (T015 by accepting the gap, below). Finding numbers refer to that report.

- [x] T014 [US1] (finding 1, HIGH) Add a start-path test for a non-structured provider start (`structured:false`, a provider kind) that records no unit, in `crates/micold-daemon/tests/orchestrator/ws_units.rs`; it must fail when `crates/micold-daemon/src/orchestrator/directory.rs:1524` drops `structured &&`. Proof: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator -- ws_units::`, then re-apply the mutant and see it fail, then restore
- [x] T015 (finding 2, HIGH) Record the test-first gap: no red exists for B1-B19. Either rerun the loop for the behaviors with a recorded red (`/speckit.tdd.run` against a `tdd/test-list.md` from `/speckit.tdd.plan`) or, for this merged milestone, accept the gap in the PR or ledger and correct the T004 `todo!()` claim. Proof: `specs/2450-unit-record/tdd/test-list.md` and `cycle-log.md` exist, or `tasks.md` T004 matches the history — Accepted for the merged M1: all 19 behaviors are TEST_AFTER, no `tdd/test-list.md` or `cycle-log.md` exists (M1 followed tasks.md order), and T004 above wrongly says it wrote failing tests first: the first commit (ece4af572) added tests with the model and both stores, no `todo!()` stubs. Recorded here instead of re-running the loop.
- [x] T016 [US1] (finding 3, MED) Add a fake-daemon refusal case (`no_capacity`) to `ws_units.rs` asserting no row and the refusal's `reason` unchanged; also assert the reason for the unknown-project case (`ws_units.rs:115-118`). Proof: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator -- ws_units::` (Done as a `not_ready` refusal: `no_capacity` is not reachable over ws, its start gate is in the MCP layer.)
- [x] T017 [US2] (findings 4, 5, MED) In `ws_units.rs:141-163`, read the events and catalog the start produces and assert none names the daemon; use a daemon id that cannot occur in a UUID instead of removing `session`, `project` and `id` before the search. Proof: same command as T016
- [x] T018 (finding 6, MED) Replace the `a_session_beside_a_live_unit_records_nothing` stub with a seeded `MemoryUnitStore` in the `directory.rs` test module. Proof: `scripts/build-lock.sh cargo test -p micold-daemon --lib -- orchestrator::directory`
- [x] T019 (findings 7, 8, LOW) Add tests: a whitespace-only project is refused (`unit.rs:213`); setting a live unit to `running` again succeeds in both `MemoryUnitStore` and `SqlUnitStore`; `live_unit` returns `None` for an ended row at the SQL level (mutant F is caught only by `ws_units`). Proof: `mise run test-core` and `scripts/build-lock.sh cargo test -p micold-daemon --lib -- orchestrator::db::units`
- [ ] T020 (findings 9, 10, 11, LOW) Optional: one shared contract function run over both unit stores; name the literals in `two_concurrent_raises_both_count`; assert attempt and PR after the restart in `a_unit_row_survives_an_orchestrator_restart`. Proof: the commands of T019 plus `ws_units::` — Deferred: optional LOW findings, no behaviour gap
