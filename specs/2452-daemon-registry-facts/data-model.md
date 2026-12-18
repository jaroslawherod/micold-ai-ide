# Data model: daemon registry facts (#2452)

No table, no migration. In memory only.

## Core (`micold-core/src/orchestrator/facts.rs`)

`DaemonFacts` (serde; wire payload): `memory: Option<MemoryFigures {limit_mib, available_mib}>` (absent without cgroup files; `available <= limit`), `live_workers: u64`, `live_coordinators: u64`, `worker_cap: Option<u64>` (absent without cgroup files), `memory_floor_mib: Option<u64>`, `load_limit: f64`, `load1: Option<f64>` (finite or absent), `cores: u64`.
Derived: `weighted_thirds = workers * WORKER_THIRDS + coordinators * COORDINATOR_THIRDS`; `capacity_thirds: Option<u64> = worker_cap * WORKER_THIRDS + COORDINATOR_THIRDS` (absent when `worker_cap` is). `structural_key` = role counts, `worker_cap`, `memory_floor_mib`, `load_limit`, memory present (what triggers a send; not `available_mib`/`load1`).
Constants: `FACTS_MIN_INTERVAL` 1 s, `FACTS_INTERVAL` 10 s, `FACTS_STALE` 30 s.

## Daemon crate (`micold-daemon/src/orchestrator/facts.rs`, no serde)

- `StoredFacts { facts: DaemonFacts, received: Instant, wall_secs: u64, link: LinkToken }`.
- `FactsBook`: `Mutex<BTreeMap<daemon id, StoredFacts>>`; `store`, `clear`, `views`.
- `FactsView { daemon, facts: Option<DaemonFacts>, age: Option<Duration>, health: Health, placeable: bool }`.
- `FactsProbe`: pub handle onto the running orchestrator's book and registry; `views()`.

`placeable` = health `Online` and `Registry::link_live` and capability announced and stored link equals the confirmed link and age <= `FACTS_STALE`.
