---
description: "Task list for coordinator creation and project selection (M12a)"
---

# Tasks: Coordinator creation and project selection (M12a)

**Input**: `specs/2451-coordinator-creation/` (spec.md, plan.md, research.md, data-model.md, contracts/, quickstart.md)

**Tests**: mandatory (Constitution I). Each test task is written first and run to a recorded failing result before its implementation task; log each red run in the ledger.

**Documentation**: no user-facing page (no UI, Constitution VII/VIII N/A); T018 checks `docs/` and the generated API types.

**Platform**: both SQL dialects (SQLite default, PostgreSQL) migrate; no client UI change.

## Format: `[ID] [P?] [Story] Description`

## Phase 1: Foundational (model, store, migration, SQL)

- [x] T001 [US1] [US2] Write failing core unit tests for the model in `crates/micold-core/src/orchestrator/coordinator.rs` (tests module): name rules (empty, whitespace, 128 vs 129 bytes, `implicit` reserved, `Implicit` allowed), project limits (256 ok, 257 refused, duplicates once, empty id refused, empty list ok; the same limits through `validate_projects`), `ProjectChange::changed()` compares sets, serde round trip of `CoordinatorRecord` including `created_at`.
- [x] T002 [US1] [US2] Implement `CoordinatorRecord`, `NewCoordinator::new`, `ProjectChange`, `CoordinatorError`, limits in new `crates/micold-core/src/orchestrator/coordinator.rs`; `pub mod coordinator` and re-exports in `crates/micold-core/src/orchestrator/mod.rs` (reuse `IMPLICIT_COORDINATOR` from `unit.rs`).
- [x] T003 [US1] [US2] Write failing tests for `MemoryCoordinatorStore` in `crates/micold-core/src/orchestrator/store.rs`: create then get/list (record carries `created_at`), duplicate name, reserved name, `set_projects` returns before/after, unknown coordinator `NotFound`, empty selection, an over-limit or empty-id `set_projects` refused.
- [x] T004 [US1] [US2] Add the `CoordinatorStore` trait and `MemoryCoordinatorStore` (mutex, mirrors validation) in `crates/micold-core/src/orchestrator/store.rs`, per `contracts/coordinator-store.md`.
- [x] T005 [P] [US1] Write failing migration tests: fixtures `crates/micold-daemon/tests/fixtures/orchestrator/{sqlite,postgres}/v0018.sql` and cases in `crates/micold-daemon/tests/orchestrator/store_migrations.rs` (chain reaches 0018 in both dialects; an 0017 store with a unit and an `implicit` row ends with one record named `implicit`, no creator, empty selection; PostgreSQL runs when a Postgres URL is set).
- [x] T006 [US1] Add `crates/micold-daemon/migrations/{sqlite,postgres}/0018_coordinators.sql` per `data-model.md`: `ALTER TABLE coordinators ADD COLUMN name/creator/created_at`, backfill `name = id` where empty, unique index `(tenant_id, name)`, table `coordinator_projects` with FK to `coordinators` and no FK to the registry; `COLLATE "C"` on PostgreSQL text columns.
- [x] T007 [US1] [US2] Write failing SQLite store tests in `crates/micold-daemon/src/orchestrator/db/coordinators.rs` (tests module): create and read back (id, name, creator, `created_at`, selection) after reopening the file, a selected project removed from the registry keeps its id in the selection and the row is not cascaded (spec edge case), duplicate name refused with no rows, unknown coordinator `NotFound`, an over-limit `set_projects` refused with the selection unchanged, a failed selection insert rolls the coordinator row back, concurrent same-name creates yield one row, concurrent sets leave one whole list, empty selection accepted, `ensure_coordinator` names the row `implicit` with no creator and a unit start still resolves; plus the PostgreSQL-gated concurrent-set test (second `before` equals first `after`).
- [x] T008 [US1] [US2] Implement `SqlCoordinatorStore` in new `crates/micold-daemon/src/orchestrator/db/coordinators.rs` (`create` in one `begin_write` transaction; `set_projects` starting with the row-lock `UPDATE coordinators SET name = name`; unique violation read before `map_error` as `DuplicateName`); `pub mod coordinators` in `crates/micold-daemon/src/orchestrator/db/mod.rs`.
- [x] T009 [US1] Change `insert_coordinator` in `crates/micold-daemon/src/orchestrator/db/units.rs` to `INSERT (tenant_id, id, name, created_at) … ON CONFLICT DO NOTHING` with name `implicit` and no creator (FR-008).

**Checkpoint**: core model, memory and SQL stores and the migration pass their tests; nothing is reachable from `/api/ws` yet.

## Phase 2: User stories 1-4 — the user path (Priority: P1) 🎯 MVP

**Goal**: an owner or operator creates a coordinator and sets its project selection over `/api/ws`; registry check, audit, `forbidden` for a viewer, no agent route.

**Independent Test**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator -- ws_coordinators::`

- [x] T010 [US1] [US2] [US3] [US4] Write the failing end-to-end test (SC-005) in new `crates/micold-daemon/tests/orchestrator/ws_coordinators.rs` and `mod ws_coordinators;` in `crates/micold-daemon/tests/orchestrator/main.rs`, over `ws_support.rs` `Api::start_with_tokens`, restarting on the same data dir with `Api::start_tokens_in`: owner creates `{api,[a,b]}` and the answer names the id; operator creates; record and selection read back through a `SqlCoordinatorStore` on the reopened data dir after restart; unknown project, duplicate name, `implicit`, empty name and over-limit input refused with the store unchanged; `set_coordinator_projects` with unknown coordinator and unknown project refused, selection unchanged; empty list accepted; audit trail through `SqlAuditStore` has one entry for a creation, one for a changed set with added and removed ids, none for an unchanged set or a refusal; a viewer gets `forbidden` on both with store and trail unchanged; an operator is accepted; a create request carrying `template` is accepted and the field not stored; a project removed from the registry through the existing project-delete request keeps its id in the selection (spec edge case); an internal store failure, produced by renaming `coordinator_projects` in the daemon's SQLite file before the request, maps to `Internal` here (the ws.rs layer).
- [x] T011 [US4] Write failing core tests in `crates/micold-core/src/client_api/classify.rs` and `crates/micold-core/src/client_api/messages.rs` (and the MCP catalog tests in `crates/micold-core/src/mcp/`): `classify` of both requests is `Access::Write`, `daemon()` is `None`, request and `ServerBody::Coordinator` JSON shapes of `contracts/coordinator-api.md`, a `create_coordinator` JSON with a `template` field deserializes into `RequestBody::CreateCoordinator`, `catalog()` lists neither tool name and `parse_operation` of both names gives `invalid_input` "unknown tool".
- [x] T012 [US1] [US4] Add `RequestBody::{CreateCoordinator, SetCoordinatorProjects}`, `ServerBody::Coordinator`, `daemon()` arms in `crates/micold-core/src/client_api/messages.rs` and both arms to `Access::Write` in `crates/micold-core/src/client_api/classify.rs`.
- [x] T013 [US2] [US3] Write failing service tests in `crates/micold-daemon/src/orchestrator/tokens.rs` (tests module): registry check refuses an unknown project and stores nothing, `coordinator.created` and `coordinator.projects_set` audit entries after commit only, an unchanged set skips the audit, a failed audit append does not fail the request, a failing store (the test SQLite file with `coordinator_projects` dropped or renamed, the audit table likewise for the audit-failure case; stores stay concrete types per T014) gives the service's store-failure `TokenFailure` variant with no audit entry (`Internal` is assigned in ws.rs, asserted in T010), audit detail of 256 long ids keeps `added` and `removed` within 2048 bytes in total with a `… +N` tail on a char boundary.
- [x] T014 [US1] [US2] [US3] Implement in `crates/micold-daemon/src/orchestrator/tokens.rs`: `TokenService` field `coordinators: Arc<SqlCoordinatorStore>`, `create_coordinator(actor, name, projects)` and `set_coordinator_projects(actor, coordinator, projects)` (validate, registry check against `self.projects.list()`, store call, audit after commit), `TokenFailure::UnknownCoordinator` and `From<CoordinatorError> for TokenFailure` (reasons `unknown_project`, `duplicate_name`, `reserved_name`, `invalid_name`, `invalid_project`, `too_many_projects`).
- [x] T015 [US1] [US2] [US4] Add the two request arms beside `UpdateProject` in `crates/micold-daemon/src/orchestrator/ws.rs`: `self.actor()`, service call on the blocking `token_store` helper, `NotFound` for an unknown coordinator, `Refused` with a `reason` otherwise, `Internal` on store failure; the role check stays `classify`'s. T010 and T011 now pass.
- [x] T016 [US4] Write the daemon-link guard test in `crates/micold-daemon/tests/orchestrator/ws_coordinators.rs`: a source-level check over the `ClientMsg`/`DaemonMsg` variant names and the peer relay kinds finds neither `create_coordinator` nor `set_coordinator_projects` (FR-006, SC-004). Red run by temporarily naming a variant so (revert before commit); no implementation task.

**Checkpoint**: every acceptance scenario of spec.md has a passing test; T010 is the milestone's e2e.

## Phase 3: Polish (cross-cutting, same milestone)

- [x] T017 Regenerate `packages/protocol/schema/client-api.schema.json` and `packages/protocol/src/generated/client-api.ts` with `scripts/api-types.sh`; run `scripts/api-types.sh --check` and `scripts/build-lock.sh cargo test -p micold-core --test main client_api` (the `client_api_schema` module of the aggregated `tests/main.rs`; `autotests = false`) (no `PROTOCOL_VERSION` bump: `client_api/` is outside the hash).
- [x] T018 Run `grep -rn "coordinators" docs` and update any schema doc that lists orchestrator tables; confirm no user-guide page is needed (no UI, no user-facing behaviour) and say `docs-not-needed` in the PR body if the user-guide gate asks. Run `scripts/autopilot/scoped-gate.sh` (the diff-coverage gate is CI's) for `micold-core` and `micold-daemon` before the PR.

## Dependencies and order

- T001 → T002 → T003 → T004; T005 → T006; T007 needs T004 and T006; T008, T009 after T007.
- T010, T011, T013, T016 are tests written first; T012 after T011; T014 after T013 and T008; T015 after T010, T012, T014.
- T017, T018 last. `[P]`: T005 touches files disjoint from T001–T004.

## Implementation Strategy

One vertical slice: foundation first (core model, stores, migration), then the wire, service and handler behind the e2e test. A single milestone, since the user path is unobservable until every layer is wired and every story is P1.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Coordinator creation and project selection 🎯 MVP

- **Tasks**: T001–T018
- **Deliverable**: an owner or operator can create a coordinator with a project selection and replace that selection over `/api/ws`; both persist across restart on SQLite and PostgreSQL, are checked against the tenant registry, audited, refused for a viewer, and absent from every agent route.
- **Satisfies**: US1 scenarios 1–5; US2 scenarios 1–4; US3 scenarios 1–3; US4 scenarios 1–4; FR-001–FR-012; SC-001–SC-005
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator -- ws_coordinators::`, plus quickstart.md steps 1–5
- **Depends on**: —
- **Tier**: full

## Phase 4: TDD remediation

From `tdd/verification.md` (verdict PASS_WITH_GAPS); test-only, no behaviour added. Shipped in the close PR.

- [x] T019 Finding 1: remove the redundant `the_reserved_name_cannot_reach_the_store` (`crates/micold-core/src/orchestrator/store.rs:705`), which re-pins `coordinator.rs`'s reserved-name test and never reaches the store. Done when `cargo test -p micold-core --lib -- coordinator` passes.
- [x] T020 Finding 4: `assert_eq!` the audit trail length in `invalid_input_is_refused_and_leaves_the_store_unchanged` (`crates/micold-daemon/tests/orchestrator/ws_coordinators.rs:175`), so a failure prints the count. Done when `cargo test -p micold-daemon --test orchestrator -- ws_coordinators` passes.
