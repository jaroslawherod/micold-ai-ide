# Drift in M16 (credential relay for MCP tools)

What M16 built differs from plan.md and contracts here; M17 and later read this.

- **Own messages.** `ClientMsg::UpstreamUpdate`/`UpstreamRevoke` (protocol 105 to 106), not a field of
  `TokenUpdate`; the daemon handles them in `server.rs` via `task_tokens().upstreams()`.
- **`HeldTokens.kind` was not added.** Upstream holdings are listed by `UpstreamHoldings::rows()`
  (names only) and are not part of `DaemonMsg::HeldTokens`; nothing in the client reads them.
- **`upstream.used` is not audited.** The daemon counts nothing back to the orchestrator; only
  `upstream.added|replaced|removed|mapped|handed` are written. `upstream.removed` is the removal row.
- **Relay entries need the tool server binding.** `with_relay_servers` runs inside
  `tool_server_binding`, so a session whose tool server is disabled, unsupported for its provider or
  unbound gets no relay entry either. A task with credentials but no bound relay logs
  `SkipReason::RelayUnavailable` and starts without them; no session notice is shown yet.
- **A worktree order holds its upstreams for the create only.** The orchestrator starts no session from
  an order yet (`session: None`), so a credential reaches a daemon in the worktree order and is ended
  with the order (`EndTask`); the relay is exercised by the daemon-level `mcp_relay` tests, and the
  update/revoke tell path (`Handovers::upstream_holders`) by unit tests. The daemon now holds a task for
  an order that carries upstreams even when it has no token and is not a session order.
- **`upstream_unsupported`** is raised when the work order is built (a project with credentials mapped,
  a daemon without `mcp-relay/1`), as `refused` with that reason, not when the mapping is saved: a
  project has no single daemon at mapping time.
- **A mapping change applies to the next order**; work in hand keeps what it was handed.
- **Wire shape**: `auth` is `{header, scheme?}` on the client API (`UpstreamAuthSpec`), the stored JSON
  of `UpstreamAuth` in the table.
- **The mapping control is in `OrchestratorUpstreams.tsx`**, not `OrchestratorProjects`: a project is mapped to credentials from the upstream credentials list.
