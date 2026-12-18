# Contract: `CoordinatorStore` (internal Rust trait, core `orchestrator/store.rs`)

Synchronous like `UnitStore`; the implementation is bound to one tenant. The registry check is the caller's (`TokenService`); the store enforces the input limits (FR-010).

| method | behavior | errors |
|---|---|---|
| `create(NewCoordinator, creator: &str) -> CoordinatorRecord` | one transaction: row with a new UUID id, its selection; creator and `created_at` stored and returned in the record | Invalid, ReservedName, DuplicateName, Store |
| `set_projects(&CoordinatorId, Vec<String>) -> ProjectChange` | one transaction, first statement after `begin_write` a row-lock `UPDATE` of the coordinator (0 rows: NotFound), then reads the old list, replaces it; returns before and after | Invalid (over 256, empty id), NotFound, Store |
| `get(&CoordinatorId) -> Option<CoordinatorRecord>` | the record with its selection | Store |
| `list() -> Vec<CoordinatorRecord>` | all records, `implicit` included (the FK rules out a selection row naming no coordinator) | Store |

`UnitStore::ensure_coordinator` is unchanged in signature and now writes name `implicit`, no creator. No wire, MCP or event surface beyond [coordinator-api.md](coordinator-api.md).
