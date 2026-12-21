# Contract: `UnitStore` (internal Rust trait, core `orchestrator/store.rs`)

Synchronous like `RegistryStore`; every method is per tenant (the implementation is bound to one).

| method | behavior | errors |
|---|---|---|
| `ensure_coordinator() -> CoordinatorId` | creates the implicit row once, returns its id | Store |
| `start_unit(NewUnit) -> StoredUnit` | ensures the coordinator, inserts a `running` unit, attempt 1, pr none | Invalid, LiveUnitExists, Store |
| `live_unit(project, worktree) -> Option<StoredUnit>` | the `running` row of the worktree | Store |
| `units() -> Vec<StoredUnit>` | all rows; a row with an unknown state skipped and logged | Store |
| `set_state(UnitId, UnitState)` | updates state; setting `running` while the worktree has another live unit is refused (unique violation checked before `map_error`; the memory store mirrors it) | NotFound, LiveUnitExists, Store |
| `set_pr(UnitId, u64)` | pr at least 1 | Invalid, NotFound, Store |
| `raise_attempt(UnitId) -> u32` | atomic +1, returns the new value; state and pr kept | NotFound, Store |

No wire, HTTP, MCP or event surface is added; no result or event carries `StoredUnit.daemon`.
