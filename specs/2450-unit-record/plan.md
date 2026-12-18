# Implementation Plan: Unit record in the orchestrator store, minimal (M5 cut)

**Branch**: `feat/2450_m5-unit-record-in-the-orchestrator-store-minimal` | **Date**: 2026-12-18 | **Spec**: [spec.md](spec.md)

**Input**: Issue #2450; epic #2286 (`specs/2286-coordinator/plan.md` M5, `mvp.md` D3).

## Summary

Add a coordinator row (one implicit per tenant) and a unit row to the orchestrator's SQL store, a render-free
core model and store trait, and one hook in the orchestrator's own session start: after the daemon accepted a
structured session and the worktree has no live unit, record a `running` unit with `attempt` 1 and the daemon it
runs on. The daemon is a placement fact kept in the store, never in the serializable record. A refused start
records nothing; there is no gate and no queue on this path (M4 refuses on the daemon).

## Technical Context

**Language/Version**: Rust (workspace edition), sqlx `Any` pool already used by `db/`.

**Primary Dependencies**: none new (`serde`, `sqlx`, `tracing`, `thiserror`-free hand `Display` as in `store.rs`).

**Storage**: orchestrator SQL store, migration `0017_units.sql` in `migrations/sqlite/` and `migrations/postgres/`.

**Testing**: `cargo test -p micold-core` (model, memory store), `-p micold-daemon` (SQL store on SQLite, directory
start path, migration chain `tests/orchestrator/store_migrations.rs`); PostgreSQL through the existing dialect tests.

**Target Platform**: Linux orchestrator; no client or UI change.

**Project Type**: Rust workspace (core + daemon).

**Performance Goals**: N/A (one insert per session start).

**Constraints**: no daemon identity in any serialized form (FR-009); a recording failure must not fail a start that
the daemon already accepted.

**Scale/Scope**: one table pair, one trait, one hook.

## Constitution Check

- [x] **I. Test-First**: tasks order each behavior test before its code; see Test strategy.
- [x] **II. Multi-Session**: unit rows are per tenant, project and worktree; a concurrent second start is handled by the live-unit unique index (FR-004), no shared mutable state in memory.
- [x] **III. Worktree Integration**: a unit is keyed by its worktree; the app creates it, no user step.
- [x] **IV. Kubernetes Runtime, User-Owned Data**: state is in the orchestrator's own database; nothing leaves the cluster.
- [x] **V. TypeScript client, Rust core**: Rust only; state is an enum, the daemon-free record is a distinct type from the stored placement, so serializing a daemon is unrepresentable.
- [x] **VI. Linux Daemons, Web Client Reach**: no client change; both SQL dialects migrate.
- [x] **VII. Documentation**: no user-facing change; dev doc in `docs/` for the schema only if the schema doc lists tables (task checks `grep -rn provisioned_daemons docs`).
- [x] **VIII. Reusable UI**: N/A, no UI.

Post-design re-check: unchanged, PASS.

## Project Structure

### Documentation (this feature)

```text
specs/2450-unit-record/
├── plan.md, research.md, data-model.md, quickstart.md
├── contracts/unit-store.md
└── tasks.md   (tasks unit)
```

### Source Code

```text
crates/micold-core/src/orchestrator/
├── unit.rs                      # NEW: UnitId, CoordinatorId, UnitState, UnitRecord, StoredUnit, NewUnit, UnitError
├── store.rs                     # + UnitStore trait, MemoryUnitStore (next to RegistryStore, MemoryRegistryStore)
└── mod.rs                       # + pub mod unit; re-exports
crates/micold-daemon/
├── migrations/{sqlite,postgres}/0017_units.sql   # NEW
├── src/orchestrator/db/units.rs                  # NEW: SqlUnitStore
├── src/orchestrator/db/mod.rs                    # + pub mod units
├── src/orchestrator/directory.rs                 # InProcess.units, with_units, record in create()
├── src/orchestrator/tokens.rs                    # TokenService builds SqlUnitStore
├── src/orchestrator/mod.rs                       # pass with_units(tokens' units)
├── tests/orchestrator/ws_units.rs                # NEW: start-path integration tests
├── tests/orchestrator/main.rs                    # + mod ws_units
└── tests/fixtures/orchestrator/{sqlite,postgres}/v0017.sql, tests/orchestrator/store_migrations.rs
```

**Structure Decision**: model and trait in core (render-free, testable without a database); SQL in the daemon
crate beside the other `db/*` stores; the hook in the existing `InProcess::create`.

## Design

1. **Model (core `unit.rs`)**: `UnitState` {Running, Stopped, Done, Failed} with `as_str`/`parse`. `UnitRecord`
   {id, project, worktree, coordinator, attempt, state, pr} derives `Serialize`/`Deserialize`. `StoredUnit`
   {record, daemon} has no serde derive (FR-009). `NewUnit::new(project, worktree, daemon)` refuses empty
   names (FR-010). `UnitError` {Invalid(&'static str), LiveUnitExists, NotFound, Store(StoreError)}.
2. **Store trait (core `store.rs`)**: `UnitStore` per [contracts/unit-store.md](contracts/unit-store.md):
   `ensure_coordinator`, `start_unit`, `live_unit`, `units`, `set_state`, `set_pr`, `raise_attempt`.
   `MemoryUnitStore` (mutex over a vec) backs the core tests without a database.
3. **SQL (daemon `db/units.rs`)**: `SqlUnitStore::new(handle, tenant)`. Tables and the partial unique index in
   [data-model.md](data-model.md). `start_unit` creates the implicit coordinator (`INSERT … ON CONFLICT DO
   NOTHING`) and the unit in one write transaction (`begin_write`); the unique-violation maps to
   `LiveUnitExists`. `raise_attempt` is one `UPDATE … SET attempt = attempt + 1` (atomic), zero rows is `NotFound`.
   Load skips and logs a row whose state does not parse (FR-008), as `SqlTaskBookStore::load` does.
4. **Start hook (daemon `directory.rs`)**: `InProcess` gains `units: Option<Arc<dyn UnitStore>>` and
   `with_units`. In `create`, after `SessionCreated` and only when `structured` and the kind is not `Terminal`,
   call `record_unit(daemon, found.identity, dir)` (project is the daemon-independent identity, not `project_id`;
   `dir == ""` at the project root is keyed `.`), run through `tokio::task::spawn_blocking` because the store is
   sync and `StoreHandle::block_on` refuses a runtime task: if `live_unit` is none, `start_unit`; `LiveUnitExists` (a race) and
   store errors are logged at `warn` and ignored, because the session exists. A refused start returns before the
   hook, so no row (FR-003). The returned value stays the session id string; the daemon id never enters a result
   or event (FR-009).
5. **Wiring**: `TokenService::open` (`orchestrator/tokens.rs`, which owns the `StoreHandle` and builds the other `Sql*Store`s) also builds `units: Arc<SqlUnitStore>`; `serve_all` (`orchestrator/mod.rs` ~1366) passes it with `with_units` from `tokens`. With no `TokenService` `units` is `None` and nothing is recorded (the default store is SQLite).
6. **Registry removal (FR-007)**: the unit table has no foreign key to `daemons`; `daemon_id` is plain text, so
   removing the daemon leaves the row.

## Test strategy

Acceptance tests first, from the spec's scenarios: core model and `MemoryUnitStore` (validation, states, serialize
has no daemon, raise), `SqlUnitStore` on SQLite (create, restart persistence on a reopened file, second live, `set_state` to running beside a live unit refused (memory and SQLite),
refused, ended then new row, unknown state skipped, concurrent raises both count, daemon removal keeps row),
integration tests in new `tests/orchestrator/ws_units.rs` over `ws_support.rs` `Api::start_with_tokens` (the layer that exercises `create` through `/api/ws`, with the real `SqlUnitStore`): worker start records, root start records with key `.`, terminal start, beside-live start and refused start record nothing, result and events name no daemon, project column and serialized record hold no daemon id, restart reopens the same data dir and reads the row back (SC-001),
migration chain test with `v0017.sql`. PostgreSQL: dialect parity via the migration test that already runs both
dialects when a Postgres URL is set.

## Complexity Tracking

None.
