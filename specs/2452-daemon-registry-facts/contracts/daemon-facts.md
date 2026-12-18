# Contract: `daemon-facts/1` (link control, daemon to orchestrator)

| item | rule |
|---|---|
| Capability | `daemon-facts/1`: announced by a daemon in `LinkAnnouncement.capabilities`; listed by the orchestrator in `LinkVerdict::Accepted.capabilities` (`ORCHESTRATOR_CAPABILITIES`). |
| Frame | link-control `ClientMsg::DaemonFacts { facts: DaemonFacts }` (JSON, tagged like its siblings). |
| Send rule | only when the verdict listed the capability; once at confirm; then when the structural key (role counts, worker cap, memory floor, load limit, memory present) changes, at most once per 1 s; at least every 10 s. `available_mib` and `load1` change every second and never trigger a send; the periodic report refreshes them. |
| Receive rule | stored only from a daemon that announced the capability, else ignored (link stays); replaces the earlier entry; cleared at the daemon's next link confirm and when forgotten. |
| Old peers | an orchestrator without the capability never receives the frame (its `inbound()` would end the link); a daemon without it sends none and reads unknown. |
| Version | `PROTOCOL_VERSION` 117; `MIN_COMPATIBLE_PROTOCOL_VERSION` 97. |
| Read | in-process `FactsProbe::views() -> Vec<FactsView>`; no HTTP, MCP or event surface; no daemon id in a tool result. |

`DaemonFacts.worker_cap` and `memory_floor_mib` are absent when the daemon has no cgroup files.

`start_gate.rs` additions (pure, additive): `memory_floor_mib(limit_mib, &StartGate) -> u64`, `load_limit(cores, &StartGate) -> f64`.
`Registry::link_live(&WireDaemonId) -> bool`.
