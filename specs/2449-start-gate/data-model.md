# Data model: Start gate and cap (2449)

Types in `crates/micold-core/src/start_gate.rs` (existing ones from M1 marked).

| Type | Fields | Notes |
|---|---|---|
| `StartGate` (M1) | `mode: RuleMode` (`mcp::policy`; `warn` default until M5 of #2286 switches it to `block` (D7); `block`), `reserve_mib`, `per_unit_mib` (1536), `min_available_mib` (default `max(1536, 15% of limit)`), `max_load` (default core count) | the `[session.start_gate]` table; defaults apply to a missing or bad config |
| `MemoryFigures` (M1) | `limit_mib`, `available_mib` | the daemon's own cgroup sample |
| `Readings` (M1) | `memory: Option<MemoryFigures>`, `load1: Option<f64>`, `cores`, `live_workers`, `live_coordinators` | `None` skips that check |
| `Check` / `Refusal` (M1) | which check failed (cap, memory, load) and a reason with the figures | order: cap, memory, load |
| `Capacity` (new, FR-007) | `mode`, `cap: Option<u64>`, `live_workers`, `live_coordinators`, `free_workers: Option<u64>`, `verdict: Result<(), Refusal>` | `capacity(readings, gate, role)`; `None` without a cgroup limit; the tool passes `Role::Worker`; `decide(..)` is `capacity(..).verdict` |

Rules: `cap = max(1, (limit - reserve) / per_unit)`; weights in thirds (worker 3, coordinator 1); capacity is `3 * cap + 1` thirds; `free_workers = cap - live_workers` clamped at 0, after the coordinators' thirds beyond the one added on top. No persisted state.
