# Contract: `GET /metrics` on the ops listener

- Served only by the ops listener (`--ops-addr`, `MICOLD_ORCHESTRATOR_OPS_ADDR`). Never on the
  client API, link or enrollment listeners, which are the ports gateways route (FR-001). Those
  answer `/metrics` as they answer any unknown path today.
- No ops address configured: nothing is served, nothing else changes.
- `GET` → `200`, `Content-Type: text/plain; version=0.0.4; charset=utf-8`. Other methods → `405`,
  as `/healthz` does today.
- Served while draining (operators can watch a shutdown).

## Families

```text
# HELP micold_orchestrator_linked_daemons Daemon links currently welcomed.
# TYPE micold_orchestrator_linked_daemons gauge
micold_orchestrator_linked_daemons 1
# HELP micold_orchestrator_connected_clients Authenticated client API connections.
# TYPE micold_orchestrator_connected_clients gauge
micold_orchestrator_connected_clients 2
# HELP micold_orchestrator_bytes_total Bytes moved, as seen from the orchestrator.
# TYPE micold_orchestrator_bytes_total counter
micold_orchestrator_bytes_total{channel="link",direction="in"} 0
micold_orchestrator_bytes_total{channel="link",direction="out"} 0
micold_orchestrator_bytes_total{channel="client",direction="in"} 0
micold_orchestrator_bytes_total{channel="client",direction="out"} 0
# HELP micold_orchestrator_refusals_total Requests refused, by reason.
# TYPE micold_orchestrator_refusals_total counter
micold_orchestrator_refusals_total{reason="session_rate"} 0
micold_orchestrator_refusals_total{reason="upgrade_rate"} 0
micold_orchestrator_refusals_total{reason="sign_in_rate"} 0
micold_orchestrator_refusals_total{reason="shutting_down"} 0
# HELP micold_orchestrator_shutting_down 1 from SIGTERM until exit.
# TYPE micold_orchestrator_shutting_down gauge
micold_orchestrator_shutting_down 0
```

- These label sets are the complete set: no label carries a client, session, user or daemon
  identifier (FR-010).
- Bytes are WebSocket/frame payload bytes, not TLS bytes.
