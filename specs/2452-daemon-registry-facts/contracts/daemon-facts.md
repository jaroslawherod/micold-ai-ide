# Contract: `daemon-facts/1` (link control, daemon to orchestrator)

| item | rule |
|---|---|
| Capability | `daemon-facts/1`: announced by a daemon in `LinkAnnouncement.capabilities`; listed by the orchestrator in `LinkVerdict::Accepted.capabilities` (`ORCHESTRATOR_CAPABILITIES`). |
| Frame | link-control `ClientMsg::DaemonFacts { facts: DaemonFacts }` (JSON, tagged like its siblings). |
| Send rule | only when the verdict listed the capability; once at confirm, on change at most once per 1 s, at least every 10 s. |
| Receive rule | stored only from a daemon that announced the capability, else ignored (link stays); replaces the earlier entry; cleared at the daemon's next link confirm and when forgotten. |
| Old peers | an orchestrator without the capability never receives the frame (its `inbound()` would end the link); a daemon without it sends none and reads unknown. |
| Version | `PROTOCOL_VERSION` 117; `MIN_COMPATIBLE_PROTOCOL_VERSION` 97. |
| Read | in-process `FactsProbe::views() -> Vec<FactsView>`; no HTTP, MCP or event surface; no daemon id in a tool result. |

`start_gate.rs` additions (pure, additive): `memory_floor_mib(limit_mib, &StartGate) -> u64`, `load_limit(cores, &StartGate) -> f64`.
`Registry::link_live(&WireDaemonId) -> bool`.
