# Contract: `CoordinatorStore` (internal Rust trait, core `orchestrator/store.rs`)

Synchronous like `UnitStore`; the implementation is bound to one tenant. The registry check is the caller's (`TokenService`); the store enforces the input limits (FR-010).

| method | behavior | errors |
|---|---|---|
| `create(NewCoordinator, creator: &str) -> CoordinatorRecord` | one transaction: row with a new UUID id, its selection; creator and time stored | Invalid, ReservedName, DuplicateName, Store |
| `set_projects(&CoordinatorId, Vec<String>) -> ProjectChange` | one transaction: reads the old list, replaces it; returns before and after | Invalid, NotFound, Store |
| `get(&CoordinatorId) -> Option<CoordinatorRecord>` | the record with its selection | Store |
| `list() -> Vec<CoordinatorRecord>` | all records, `implicit` included; a selection row naming no coordinator is skipped and logged | Store |

`UnitStore::ensure_coordinator` is unchanged in signature and now writes name `implicit`, no creator. No wire, MCP or event surface beyond [coordinator-api.md](coordinator-api.md).
