# Implementation Plan: Coordinator creation and project selection (M12a)

**Branch**: `claude/project-thread-794ikq` | **Date**: 2026-12-18 | **Spec**: [spec.md](spec.md)

**Input**: Issue #2451; epic #2286 (`specs/2286-coordinator/plan.md` M12a, `mvp.md` D5); builds on M5 (#2450, `specs/2450-unit-record`).

## Summary

Extend the existing `coordinators` table (migration 0017) with a name, an optional creator and a creation time, add a
`coordinator_projects` table (the permission), a render-free core model and `CoordinatorStore` trait, and a SQL store
`SqlCoordinatorStore`. Two user-only `/api/ws` requests, `create_coordinator` and `set_coordinator_projects`, validate the
selection against the tenant's project registry, write in one transaction and append one audit entry per change. Agents
get no route: no MCP tool and no link message kind is added. The selection is stored and audited only; nothing reads it to
refuse a worker (M12b).

## Technical Context

**Language/Version**: Rust (workspace edition), sqlx `Any` pool (`db/`).

**Primary Dependencies**: none new (`serde`, `schemars`, `sqlx`, `uuid`, `tracing`).

**Storage**: orchestrator SQL store; migration `0018_coordinators.sql` in `migrations/sqlite/` and `migrations/postgres/` (latest is 0017).

**Testing**: `cargo test -p micold-core` (model, memory store, request classification, MCP catalog), `-p micold-daemon`
(`SqlCoordinatorStore` on SQLite, migration chain via `store_migrations.rs`, new `tests/orchestrator/ws_coordinators.rs`), `scripts/api-types.sh --check`.

**Target Platform**: Linux orchestrator; no UI.

**Project Type**: Rust workspace (core + daemon).

**Performance Goals**: N/A (one transaction per request, at most 256 rows).

**Constraints**: input limits enforced in the store (FR-010); a refused or failed request writes no audit entry (FR-007); the selection is a set.

**Scale/Scope**: two tables touched, one trait, two requests, one answer variant.

## Constitution Check

- [x] **I. Test-First**: tasks order each behavior test before its code; see Test strategy.
- [x] **II. Multi-Session**: a creation is one transaction guarded by the unique `(tenant_id, name)` index (two same-name creates: one wins); a set reads the old list and replaces it in one write transaction, so two sets leave one whole list; no shared mutable state in memory.
- [x] **III. Worktree Integration**: N/A, no worktree or session is touched.
- [x] **IV. Kubernetes Runtime, User-Owned Data**: state is in the orchestrator's own database; no new service; no kind-cluster scenario (no pod, placement or daemon is involved).
- [x] **V. TypeScript client, Rust core**: Rust owns the model and rules; the TypeScript types are generated from `client_api/messages.rs`, never hand written.
- [x] **VI. Linux Daemons, Web Client Reach**: both SQL dialects migrate; no client UI change (page is M21, which adds its i18n keys).
- [x] **VII. Documentation**: no user-facing page; the generated API types are regenerated and the schema doc is updated if it lists tables (task checks `grep -rn "coordinators" docs`).
- [x] **VIII. Reusable UI**: N/A, no UI.

Post-design re-check: unchanged, PASS.

## Project Structure

### Documentation (this feature)

```text
specs/2451-coordinator-creation/
├── plan.md, research.md, data-model.md, quickstart.md
├── contracts/coordinator-api.md       # the two /api/ws requests, answer and refusals
├── contracts/coordinator-store.md     # the CoordinatorStore trait
└── tasks.md   (tasks unit)
```

### Source Code

```text
crates/micold-core/src/orchestrator/
├── coordinator.rs               # NEW: CoordinatorRecord, NewCoordinator, CoordinatorError, limits
├── store.rs                     # + CoordinatorStore trait, MemoryCoordinatorStore (next to UnitStore)
├── unit.rs                      # CoordinatorId gains no field; IMPLICIT_COORDINATOR reused as the reserved name
└── mod.rs                       # + pub mod coordinator; re-exports
crates/micold-core/src/client_api/
├── messages.rs                  # + RequestBody::{CreateCoordinator, SetCoordinatorProjects}, ServerBody::Coordinator, daemon() arms
└── classify.rs                  # both arms -> Access::Write
crates/micold-daemon/
├── migrations/{sqlite,postgres}/0018_coordinators.sql   # NEW
├── src/orchestrator/db/coordinators.rs                  # NEW: SqlCoordinatorStore
├── src/orchestrator/db/units.rs                         # insert_coordinator writes the new columns
├── src/orchestrator/db/mod.rs                           # + pub mod coordinators
├── src/orchestrator/tokens.rs                           # TokenService builds SqlCoordinatorStore; create/set methods (registry check + audit); TokenFailure::UnknownCoordinator + From<CoordinatorError>
├── src/orchestrator/ws.rs                               # two request arms
├── tests/orchestrator/ws_coordinators.rs                # NEW: e2e over /api/ws (SC-005)
├── tests/orchestrator/main.rs                           # + mod ws_coordinators
└── tests/fixtures/orchestrator/{sqlite,postgres}/v0018.sql
packages/protocol/{schema/client-api.schema.json, src/generated/client-api.ts}   # regenerated by scripts/api-types.sh
```

**Structure Decision**: model and trait in core (testable without a database); SQL in `db/coordinators.rs` beside
`db/units.rs`; the registry check and the audit entry live in `TokenService`, which already owns the `projects` registry
store and the audit store (`db/projects.rs` `list`, `audit(...)`), so no new wiring reaches `ws.rs` beyond the request arms.
Spec-named files that stay untouched: core `orchestrator/auth.rs` (no user store is needed, the actor is `client:<role>`),
`ops.rs` and `user_ops.rs` (owner-only user admin, not the path), `db/projects.rs` (only `list` is read).

## Design

1. **Model (core `coordinator.rs`)**: `CoordinatorRecord {id: CoordinatorId, name, creator: Option<String>, created_at: i64, projects: Vec<String>}`
   (serde; `projects` sorted, a set). `validate_projects(Vec<String>)` (at most `MAX_PROJECTS`, deduplicated, each non-empty; a bad id is `Invalid("invalid_project")`) is shared by `NewCoordinator::new(name, projects)` and `set_projects`, so the store enforces the limits on both paths (FR-010); `NewCoordinator::new` validates: `name` non-empty after trim,
   at most `MAX_NAME_BYTES` = 128, not `implicit`; at most `MAX_PROJECTS` = 256; projects deduplicated and each non-empty.
   `CoordinatorError {Invalid(&'static str), ReservedName, DuplicateName, NotFound, Store(StoreError)}`. The caller's
   registry check is not in the model: the store takes the already checked ids.
2. **Store trait (core `store.rs`)** per [contracts/coordinator-store.md](contracts/coordinator-store.md):
   `create(NewCoordinator, creator) -> CoordinatorRecord`, `set_projects(&CoordinatorId, Vec<String>) -> ProjectChange {before, after}`
   (`changed()` compares sets), `get`, `list`. `MemoryCoordinatorStore` (mutex) backs core tests and mirrors the validation.
3. **Migration 0018** ([data-model.md](data-model.md)): `ALTER TABLE coordinators ADD COLUMN name/creator/created_at`
   (defaults so existing rows load), backfill `name = id` where the name is empty (this is the `implicit` record, one per
   tenant that already has units; no tenant without units gets a row), unique index `(tenant_id, name)`, new table
   `coordinator_projects (tenant_id, coordinator_id, project)`, key all three, FK to `coordinators`, no FK to the registry.
4. **SQL (`db/coordinators.rs`)**: `SqlCoordinatorStore::new(handle, tenant)`. `create` is one `begin_write` transaction:
   insert the row with a UUID id (a unique violation on the name index is `DuplicateName`, read before `map_error` as
   `unit_error` does), insert the project rows, commit. `set_projects` is one transaction whose first statement after `begin_write` is `UPDATE coordinators SET name = name WHERE tenant_id = $1 AND id = $2`
   (0 rows affected: `NotFound`): it takes a row lock on PostgreSQL, where `begin_write` (`db/mod.rs`) locks nothing per row (its
   `DELETE FROM bootstrap WHERE 1 = 0` only serializes on SQLite), so concurrent sets of one coordinator run one after the other.
   Then read the old list, delete and insert the new rows, commit; the old list comes back for the audit entry. No load-time
   skip of orphan selection rows: the FK to `coordinators` (enforced, `PRAGMA foreign_keys=ON` in `db/mod.rs`) makes them
   unrepresentable. `db/units.rs`
   `insert_coordinator` is changed to `INSERT (tenant_id, id, name, created_at) … ON CONFLICT DO NOTHING` with name `implicit`, no creator (FR-008).
5. **Service (`tokens.rs`)**: `TokenService` gains `coordinators: Arc<SqlCoordinatorStore>`. `create_coordinator(actor, name, projects)`
   and `set_coordinator_projects(actor, coordinator, projects)` first validate the input (the model), then require every
   project in `self.projects.list()` (the tenant registry; FR-005, else `TokenFailure::ProjectRefused{reason:"unknown_project"}`
   style refusal, nothing stored), call the store, and only after a successful commit append the audit entry through the
   existing `audit(actor, action, target, detail)` helper: actions `coordinator.created` and `coordinator.projects_set`,
   target the coordinator id, detail `added=[…] removed=[…]` (project ids space separated; each half gets half of `MAX_DETAIL_BYTES`, cut on a
   char boundary with a trailing `… +N`, N the ids dropped; created lists all as added). An unchanged set skips the audit (FR-007). A failed audit append is logged and the
   request still succeeds, as every `token.*` audit does.
6. **Wire (core `client_api`)**: [contracts/coordinator-api.md](contracts/coordinator-api.md). `RequestBody::CreateCoordinator
   {name, projects, template: Option<String>}` and `SetCoordinatorProjects {coordinator, projects}`; answer `ServerBody::Coordinator
   {id, name, projects}`; `classify` returns `Access::Write` (FR-012), so `ws.rs` refuses a viewer as `forbidden` before the handler.
   `daemon()` returns `None` for both. Regenerate the schema and TypeScript with `scripts/api-types.sh`.
7. **Handler (`ws.rs`)**: two arms beside `UpdateProject`: take `self.actor()`, run the service call on a blocking thread
   through the existing `token_store` helper, map failures through `TokenFailure` (new variant `UnknownCoordinator`, `NotFound`, "no such coordinator"; `From<CoordinatorError> for TokenFailure` sends the refusal reasons through `ProjectRefused{reason, names: vec![]}`, a store failure to the existing internal case): unknown coordinator `ErrorCode::NotFound`; everything else
   `Refused` with a `reason` (`unknown_project`, `duplicate_name`, `reserved_name`, `invalid_name`, `invalid_project`, `too_many_projects`);
   a store failure `Internal`. The role check is `classify`'s, not the handler's.
8. **Agent path (FR-006)**: nothing is added to `mcp/tools.rs` or the link messages; `parse_operation` already answers an
   unlisted name with `unknown_tool` (`invalid_input`). Tests assert it rather than build it.
9. **Protocol version**: `PROTOCOL_VERSION` and `SCHEMA_HASH` cover only the daemon link (`protocol/{messages,grid,envelope,routing}.rs`,
   `build.rs`); `client_api/` is not in the hash and has no version constant (`grep -n client_api crates/micold-core/build.rs` is empty). No bump. The browser
   contract is guarded by the generated schema and the drift check instead. A task re-runs `scripts/api-types.sh --check`
   and `cargo test -p micold-core --test main client_api`.

## Test strategy

Acceptance tests first, from the spec's scenarios:

- **Core unit** (`coordinator.rs`, `store.rs` memory store): name rules (empty, whitespace, 129 bytes, `implicit`, `Implicit` allowed), project limits (256, duplicates once, set compare), serialization, `classify` of both requests is `Write`, `catalog()` lists neither tool name and `parse_operation` of both gives `invalid_input` "unknown tool" (US4.1, US4.2, FR-006, FR-012).
- **SQL store on SQLite** (`db/coordinators.rs`, `db/units.rs`): create and read back after reopening the file, duplicate name refused with no rows, unknown coordinator `NotFound`, a failed selection insert rolls the coordinator row back, concurrent same-name creates yield one row, concurrent sets leave one whole list, empty selection accepted, `ensure_coordinator` names the row `implicit` with no creator and a unit start still resolves (US1.4, US1.5, FR-008, FR-010).
- **Concurrency and audit detail** (PostgreSQL-gated dialect tests, as the other dialect tests): two concurrent `set_projects` of one coordinator end with one of the two lists whole and the returned `before` of the second equal to the `after` of the first; a unit test of the audit detail with 256 long ids keeps both `added` and `removed` within 2048 bytes in total with a `… +N` tail.
- **Migration chain**: `v0018.sql` fixture in both dialects through `store_migrations.rs`; one case seeds an 0017 store with a unit and an `implicit` row and checks it is named `implicit` once after migrating. PostgreSQL runs when a Postgres URL is set, as the other dialect tests.
- **End to end, SC-005**: new `crates/micold-daemon/tests/orchestrator/ws_coordinators.rs`, over `ws_support.rs` `Api::start_with_tokens` (the in-process orchestrator behind `/api/ws`, as `ws_units.rs` does, real SQLite store under the temp data dir). Cases: owner creates `{api,[a,b]}` and the answer names the id; operator creates; the record and selection read back through a `SqlCoordinatorStore` on a reopened data dir after the orchestrator restarts (US1.1, US1.2); unknown project, duplicate name, `implicit`, empty name and over-limit input refused with the store unchanged (US1.3, US2.1, SC-002); `set_coordinator_projects` with an unknown coordinator and an unknown project refused, the selection unchanged (US2.2, US2.3); an empty list accepted (US2.4); the audit trail through `SqlAuditStore` has one entry for a creation, one for a changed set with its added and removed ids, none for an unchanged set or a refusal (US3, SC-003); a viewer gets `forbidden` on both with the store and trail unchanged (US4.3, SC-004); an operator is accepted (US4.4). It would fail without the feature: the request types are unknown and nothing is stored.
- **Agent path**: the MCP enumeration and unknown-tool answer in core (above), plus a daemon-link check that no message kind carries the names (a source-level test over the `ClientMsg`/`DaemonMsg` variant names and the peer relay kinds, since no variant exists to send).
- **Kind e2e**: not needed. No pod, placement, daemon or session is touched (Principle IV), so `micold-e2e` kind scenarios do not apply; the in-process test is the milestone's e2e.
- **Drift**: `scripts/api-types.sh --check` and `cargo test -p micold-core --test main client_api` after the wire change.

## Complexity Tracking

None.
