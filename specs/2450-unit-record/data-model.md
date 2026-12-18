# Data model: unit record (#2450)

## coordinators

| column | type | note |
|---|---|---|
| tenant_id | TEXT | PK part |
| id | TEXT | PK part; `implicit` until M12a |

## units

| column | type | note |
|---|---|---|
| tenant_id | TEXT | PK part |
| id | TEXT | PK part, UUID |
| project | TEXT NOT NULL | the project's daemon-independent identity (`found.identity`) |
| worktree | TEXT NOT NULL | worktree dir; `.` for the project root |
| coordinator_id | TEXT NOT NULL | with tenant_id references `coordinators` |
| attempt | BIGINT NOT NULL | starts 1, raised by one |
| state | TEXT NOT NULL | `running` \| `stopped` \| `done` \| `failed` |
| pr | BIGINT | null until known; at least 1 |
| daemon_id | TEXT NOT NULL | placement; no foreign key to `daemons` (FR-007) |
| created_at | BIGINT NOT NULL | unix seconds |

Unique index: `(tenant_id, project, worktree) WHERE state = 'running'` (FR-004). PostgreSQL columns use `COLLATE "C"` like 0016.

## Rust types (core `orchestrator/unit.rs`)

- `UnitState`: Running (created), Stopped, Done, Failed. Only the set and a store update are fixed (M7/M9 drive transitions).
- `UnitRecord` (serde): id, project, worktree, coordinator, attempt, state, pr. No daemon.
- `StoredUnit`: `record: UnitRecord`, `daemon: String`. Not serializable.
- `NewUnit`: project, worktree, daemon; non-empty project and worktree (FR-010).

Validation: empty project or worktree, PR below 1 refused with `UnitError::Invalid`. Unknown state on load: row skipped and logged (FR-008).
