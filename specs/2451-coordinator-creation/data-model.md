# Data model: coordinator creation (#2451)

## coordinators (extended, migration 0018)

| column | type | note |
|---|---|---|
| tenant_id | TEXT | PK part (0017) |
| id | TEXT | PK part (0017); UUID, or `implicit` for M5's record |
| name | TEXT NOT NULL DEFAULT '' | unique per tenant; the backfill sets `name = id` for existing rows; 0017 only ever wrote id `implicit` (`IMPLICIT_COORDINATOR`), so the name is `implicit` |
| creator | TEXT | null for `implicit`; else the creating actor (`client:<role>`) |
| created_at | BIGINT NOT NULL DEFAULT 0 | unix seconds |

Unique index `coordinators_name (tenant_id, name)`. No project column (no owner project). PostgreSQL text columns use `COLLATE "C"` like 0016/0017. `units` keeps its foreign key `(tenant_id, coordinator_id)`.

## coordinator_projects (new)

| column | type | note |
|---|---|---|
| tenant_id | TEXT | PK part |
| coordinator_id | TEXT | PK part; FK `(tenant_id, coordinator_id)` to `coordinators` |
| project | TEXT | PK part; project identity, no FK to the registry (a removed project keeps its row) |

## Rust types (core `orchestrator/coordinator.rs`)

- `CoordinatorRecord` (serde): id, name, creator, created_at (unix seconds), projects (sorted set).
- `NewCoordinator`: name, projects; `new` enforces FR-010 (name non-blank, at most 128 bytes, not `implicit`; at most 256 projects, deduplicated).
- `ProjectChange {before, after}`: `changed()` compares as sets.
- `CoordinatorError`: Invalid(&'static str), ReservedName, DuplicateName, NotFound, Store(StoreError).

## Audit entries (existing `AuditStore`)

| action | target | detail |
|---|---|---|
| `coordinator.created` | coordinator id | `added=[<projects>] removed=[]` |
| `coordinator.projects_set` | coordinator id | `added=[<projects>] removed=[<projects>]` |

Actor `client:<role>`; detail budget 2048 bytes, half per list, each cut on a char boundary with `… +N` (N ids dropped), so neither list is lost.
